use sqlx::types::time::OffsetDateTime;

use crate::database::{
    CatalogDb,
    playlists::{BasicPlaylistData, basic_playlist_data},
    tracks::{BasicTrackData, basic_track_data},
};

pub trait LikesDb {
    async fn toggle_track_like(
        &self,
        user_id: i64,
        track_id: i64,
    ) -> Result<ToggleLikeData, sqlx::Error>;
    async fn get_user_liked_tracks(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<LikedTrackData>, sqlx::Error>;
    async fn toggle_playlist_like(
        &self,
        user_id: i64,
        playlist_id: i64,
    ) -> Result<ToggleLikeData, sqlx::Error>;
    async fn get_user_liked_playlists(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<LikedPlaylistData>, sqlx::Error>;
}

impl LikesDb for CatalogDb {
    async fn toggle_track_like(
        &self,
        user_id: i64,
        track_id: i64,
    ) -> Result<ToggleLikeData, sqlx::Error> {
        sqlx::query_as!(
            ToggleLikeData,
            r#"
            WITH visible AS (
                SELECT uploader_id
                FROM tracks
                WHERE id = $2
                      AND (
                          uploader_id = $1
                          OR (is_listed AND upload_status = 'uploaded')
                      )
            ), deleted AS (
                DELETE FROM track_likes
                WHERE user_id = $1
                      AND track_id = $2
                      AND EXISTS (SELECT 1 FROM visible)
                RETURNING 1
            ), inserted AS (
                INSERT INTO track_likes (user_id, track_id)
                SELECT $1, $2
                WHERE EXISTS (SELECT 1 FROM visible)
                      AND NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT (track_id, user_id) DO NOTHING
            )
            SELECT
                NOT EXISTS (SELECT 1 FROM deleted) AS "is_liked!",
                uploader_id AS "uploader_id!"
            FROM visible;"#,
            user_id,
            track_id
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_user_liked_tracks(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<LikedTrackData>, sqlx::Error> {
        let records = sqlx::query!(
            r#"
            SELECT
                UL.id like_id,
                UL.created_at liked_at,
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $3), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.created_at,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM track_likes UL
            JOIN tracks T
            ON UL.track_id = T.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            WHERE UL.user_id = $1
                  AND UL.id < $2
                  AND (
                      T.uploader_id = $3
                      OR (T.is_listed AND T.upload_status = 'uploaded')
                  )
            GROUP BY T.id, UL.id
            ORDER BY UL.id DESC
            LIMIT $4;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records
            .into_iter()
            .map(|item| LikedTrackData {
                like_id: item.like_id,
                liked_at: item.liked_at,
                track: basic_track_data!(item),
            })
            .collect())
    }

    async fn toggle_playlist_like(
        &self,
        user_id: i64,
        playlist_id: i64,
    ) -> Result<ToggleLikeData, sqlx::Error> {
        sqlx::query_as!(
            ToggleLikeData,
            r#"
            WITH visible AS (
                SELECT uploader_id
                FROM playlists
                WHERE id = $2 AND (uploader_id = $1 OR is_visible)
            ), deleted AS (
                DELETE FROM playlist_likes
                WHERE user_id = $1
                      AND playlist_id = $2
                      AND EXISTS (SELECT 1 FROM visible)
                RETURNING 1
            ), inserted AS (
                INSERT INTO playlist_likes (user_id, playlist_id)
                SELECT $1, $2
                WHERE EXISTS (SELECT 1 FROM visible)
                      AND NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT (playlist_id, user_id) DO NOTHING
            )
            SELECT
                NOT EXISTS (SELECT 1 FROM deleted) AS "is_liked!",
                uploader_id AS "uploader_id!"
            FROM visible;"#,
            user_id,
            playlist_id
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_user_liked_playlists(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<LikedPlaylistData>, sqlx::Error> {
        let records = sqlx::query!(
            r#"
            WITH page AS (
                SELECT
                    UL.id like_id,
                    UL.created_at liked_at,
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.play_count,
                    P.is_visible,
                    P.created_at
                FROM playlist_likes UL
                JOIN playlists P
                ON P.id = UL.playlist_id
                WHERE UL.user_id = $1
                      AND UL.id < $2
                      AND (P.uploader_id = $3 OR P.is_visible)
                ORDER BY UL.id DESC
                LIMIT $4
            ), stats AS (
                SELECT
                    P.id,
                    COUNT(T.id) tracks_count,
                    COALESCE(SUM(T.duration_seconds), 0)::bigint total_duration_seconds
                FROM page P
                LEFT JOIN playlist_tracks PT
                ON PT.playlist_id = P.id
                LEFT JOIN tracks T
                ON PT.track_id = T.id
                   AND T.upload_status = 'uploaded'
                   AND (T.uploader_id = $3 OR T.is_listed)
                GROUP BY P.id
            ), thumbnails AS (
                SELECT DISTINCT ON (P.id) P.id, T.thumbnail_id
                FROM page P
                JOIN playlist_tracks PT
                ON PT.playlist_id = P.id
                JOIN tracks T
                ON PT.track_id = T.id
                   AND T.upload_status = 'uploaded'
                   AND T.is_listed
                WHERE T.thumbnail_id IS NOT NULL
                ORDER BY P.id, PT.id
            ), likes AS (
                SELECT
                    P.id,
                    COUNT(PL.user_id) like_count,
                    COALESCE(BOOL_OR(PL.user_id = $3), FALSE) is_liked
                FROM page P
                LEFT JOIN playlist_likes PL
                ON PL.playlist_id = P.id
                GROUP BY P.id
            )
            SELECT
                P.like_id "like_id!",
                P.liked_at "liked_at!",
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                P.play_count "play_count!",
                L.like_count "like_count!",
                L.is_liked "is_liked!",
                TH.thumbnail_id "thumbnail_id?",
                P.is_visible,
                P.created_at
            FROM page P
            JOIN stats S
            ON S.id = P.id
            JOIN likes L
            ON L.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.like_id DESC;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records
            .into_iter()
            .map(|item| LikedPlaylistData {
                like_id: item.like_id,
                liked_at: item.liked_at,
                playlist: basic_playlist_data!(item),
            })
            .collect())
    }
}

pub struct LikedTrackData {
    pub like_id: i64,
    pub liked_at: OffsetDateTime,
    pub track: BasicTrackData,
}

pub struct LikedPlaylistData {
    pub like_id: i64,
    pub liked_at: OffsetDateTime,
    pub playlist: BasicPlaylistData,
}

pub struct ToggleLikeData {
    pub is_liked: bool,
    pub uploader_id: i64,
}
