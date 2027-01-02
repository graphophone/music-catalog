use serde::Deserialize;
use sqlx::types::time::OffsetDateTime;

use crate::database::{
    CatalogDb,
    tracks::{BasicTrackData, basic_track_data},
};

pub trait PlaylistsDb {
    async fn get_basic_playlist(
        &self,
        playlist_id: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<BasicPlaylistData>;
    async fn get_basic_playlists(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>>;
    async fn create_playlist(
        &self,
        name: &str,
        is_visible: bool,
        uploader_id: i64,
    ) -> sqlx::Result<i64>;
    async fn delete_playlists(&self, playlist_ids: &[i64]) -> sqlx::Result<()>;
    async fn check_owner(&self, playlist_id: i64, uploader_id: i64) -> sqlx::Result<()>;
    async fn update_playlist(
        &self,
        playlist_id: i64,
        user_id: i64,
        new_name: &str,
        is_visible: bool,
    ) -> sqlx::Result<()>;
    async fn get_user_playlists(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>>;
    async fn get_playlist_tracks(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicTrackData>, Option<i64>)>;
    async fn get_playlists_for_track(
        &self,
        track_id: i64,
        search_token: &str,
        user_id: i64,
    ) -> sqlx::Result<Vec<PlaylistForTrackData>>;
    async fn toggle_playlist_track(
        &self,
        playlist_id: i64,
        track_id: i64,
        user_id: i64,
    ) -> sqlx::Result<bool>;
    async fn search_playlists(
        &self,
        search_token: &str,
        limit: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<PlaylistSearchData>>;
    async fn get_recent_playlists(
        &self,
        user_ids: &[i64],
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>>;
    async fn get_trending_playlists(
        &self,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>>;
    async fn register_playlist_play(
        &self,
        playlist_id: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<()>;
}

impl PlaylistsDb for CatalogDb {
    async fn get_basic_playlist(
        &self,
        playlist_id: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<BasicPlaylistData> {
        sqlx::query_as!(
            BasicPlaylistData,
            r#"
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                (
                    SELECT T.thumbnail_id
                    FROM playlist_tracks PT
                    JOIN tracks T
                    ON PT.track_id = T.id
                    WHERE PT.playlist_id = P.id
                          AND T.upload_status = 'uploaded'
                          AND T.is_listed
                          AND T.thumbnail_id IS NOT NULL
                    ORDER BY PT.id
                    LIMIT 1
                ) thumbnail_id,
                COUNT(T.id) "tracks_count!",
                COALESCE(SUM(T.duration_seconds), 0)::bigint "total_duration_seconds!",
                P.play_count,
                (
                    SELECT COUNT(*)
                    FROM playlist_likes PL
                    WHERE PL.playlist_id = P.id
                ) "like_count!",
                EXISTS (
                    SELECT 1
                    FROM playlist_likes PL
                    WHERE PL.playlist_id = P.id AND PL.user_id = $2
                ) "is_liked!",
                P.is_visible,
                P.created_at
            FROM playlists P
            LEFT JOIN playlist_tracks PT
            ON PT.playlist_id = P.id
            LEFT JOIN tracks T
            ON PT.track_id = T.id
               AND T.upload_status = 'uploaded'
               AND (T.uploader_id = $2 OR T.is_listed)
            WHERE P.id = $1
                  AND (P.uploader_id = $2 OR P.is_visible)
            GROUP BY P.id;"#,
            playlist_id,
            requester_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_basic_playlists(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>> {
        sqlx::query_as!(
            BasicPlaylistData,
            r#"
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                (
                    SELECT T.thumbnail_id
                    FROM playlist_tracks PT
                    JOIN tracks T
                    ON PT.track_id = T.id
                    WHERE PT.playlist_id = P.id
                          AND T.upload_status = 'uploaded'
                          AND T.is_listed
                          AND T.thumbnail_id IS NOT NULL
                    ORDER BY PT.id
                    LIMIT 1
                ) thumbnail_id,
                COUNT(T.id) "tracks_count!",
                COALESCE(SUM(T.duration_seconds), 0)::bigint "total_duration_seconds!",
                P.play_count,
                (
                    SELECT COUNT(*)
                    FROM playlist_likes PL
                    WHERE PL.playlist_id = P.id
                ) "like_count!",
                EXISTS (
                    SELECT 1
                    FROM playlist_likes PL
                    WHERE PL.playlist_id = P.id AND PL.user_id = $2
                ) "is_liked!",
                P.is_visible,
                P.created_at
            FROM playlists P
            LEFT JOIN playlist_tracks PT
            ON PT.playlist_id = P.id
            LEFT JOIN tracks T
            ON PT.track_id = T.id
               AND T.upload_status = 'uploaded'
               AND (T.uploader_id = $2 OR T.is_listed)
            WHERE P.id IN (SELECT * FROM UNNEST($1::bigint[]))
                  AND (P.uploader_id = $2 OR P.is_visible)
            GROUP BY P.id;"#,
            ids,
            requester_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn create_playlist(
        &self,
        name: &str,
        is_visible: bool,
        uploader_id: i64,
    ) -> sqlx::Result<i64> {
        let id = sqlx::query_scalar!(
            r"
            INSERT INTO playlists (name, is_visible, uploader_id)
            VALUES ($1, $2, $3)
            RETURNING id;",
            name,
            is_visible,
            uploader_id,
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    async fn delete_playlists(&self, playlist_ids: &[i64]) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            DELETE FROM playlists
            WHERE id IN (SELECT * FROM UNNEST($1::bigint[]));",
            playlist_ids,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn check_owner(&self, playlist_id: i64, uploader_id: i64) -> sqlx::Result<()> {
        let stored_uploader = sqlx::query_scalar!(
            r"
            SELECT uploader_id FROM playlists
            WHERE id = $1",
            playlist_id
        )
        .fetch_one(&self.pool)
        .await?;

        if stored_uploader != uploader_id {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn update_playlist(
        &self,
        playlist_id: i64,
        user_id: i64,
        new_name: &str,
        is_visible: bool,
    ) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            UPDATE playlists SET name = $3, is_visible = $4
            WHERE id = $1 AND uploader_id = $2;",
            playlist_id,
            user_id,
            new_name,
            is_visible,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn get_user_playlists(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>> {
        sqlx::query_as!(
            BasicPlaylistData,
            r#"
            WITH page AS (
                SELECT
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.play_count,
                    P.created_at,
                    P.is_visible
                FROM playlists P
                WHERE P.uploader_id = $1
                      AND P.id < $2
                      AND (P.uploader_id = $3 OR P.is_visible)
                ORDER BY P.id DESC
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
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                TH.thumbnail_id "thumbnail_id?",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                P.play_count "play_count!",
                L.like_count "like_count!",
                L.is_liked "is_liked!",
                P.is_visible,
                P.created_at
            FROM page P
            JOIN stats S
            ON S.id = P.id
            JOIN likes L
            ON L.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.id DESC;"#,
            uploader_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_playlist_tracks(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicTrackData>, Option<i64>)> {
        let records = sqlx::query!(
            r#"
            SELECT
                PT.id playlist_track_id,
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
            FROM playlists P
            LEFT JOIN playlist_tracks PT
            ON PT.playlist_id = P.id
            LEFT JOIN tracks T
            ON PT.track_id = T.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            WHERE P.id = $1
                  AND (P.uploader_id = $3 OR P.is_visible)
                  AND (
                      T.uploader_id = $3
                      OR (T.is_listed AND T.upload_status = 'uploaded')
                  )
                  AND PT.id > $2
            GROUP BY T.id, PT.id
            ORDER BY PT.id
            LIMIT $4;"#,
            playlist_id,
            last_id.unwrap_or(i64::MIN),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;

        let last_id = records.last().map(|v| v.playlist_track_id);
        let tracks = records.into_iter().map(|v| basic_track_data!(v)).collect();

        Ok((tracks, last_id))
    }

    async fn toggle_playlist_track(
        &self,
        playlist_id: i64,
        track_id: i64,
        user_id: i64,
    ) -> sqlx::Result<bool> {
        sqlx::query_scalar!(
            r#"
            WITH visible AS (
                SELECT 1
                FROM playlists P
                JOIN tracks T
                ON T.id = $2
                WHERE P.id = $1
                      AND P.uploader_id = $3
                      AND (
                          T.uploader_id = P.uploader_id
                          OR (T.is_listed AND T.upload_status = 'uploaded')
                      )
            ), deleted AS (
                DELETE FROM playlist_tracks
                WHERE playlist_id = $1
                      AND track_id = $2
                      AND EXISTS (SELECT 1 FROM visible)
                RETURNING 1
            ), inserted AS (
                INSERT INTO playlist_tracks (playlist_id, track_id)
                SELECT $1, $2
                WHERE EXISTS (SELECT 1 FROM visible)
                      AND NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT DO NOTHING
            )
            SELECT NOT EXISTS (SELECT 1 FROM deleted) AS "is_added!"
            FROM visible;"#,
            playlist_id,
            track_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_playlists_for_track(
        &self,
        track_id: i64,
        search_token: &str,
        user_id: i64,
    ) -> sqlx::Result<Vec<PlaylistForTrackData>> {
        sqlx::query_as!(
            PlaylistForTrackData,
            r#"
            WITH cte AS (
                SELECT
                    P.id,
                    P.name,
                    P.is_visible,
                    (SELECT EXISTS (
                        SELECT 1
                        FROM playlist_tracks PT
                        WHERE PT.playlist_id = P.id AND PT.track_id = $1)
                    ) is_added
                FROM playlists P
                WHERE P.uploader_id = $3
                ORDER BY similarity(P.name, $2) DESC
                LIMIT 10
            ), thumbnails AS (
                SELECT
                    DISTINCT ON (P.id) P.id,
                    T.thumbnail_id
                FROM cte P
                LEFT JOIN playlist_tracks PT
                ON PT.playlist_id = P.id
                LEFT JOIN tracks T
                ON PT.track_id = T.id
                WHERE T.thumbnail_id IS NOT NULL
                      AND T.is_listed
                      AND T.upload_status = 'uploaded'
                ORDER BY P.id, PT.id
            )
            SELECT
                P.id,
                P.name,
                P.is_visible,
                P.is_added "is_added!",
                PT.thumbnail_id
            FROM cte P
            LEFT JOIN thumbnails PT
            ON P.id = PT.id;"#,
            track_id,
            search_token,
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn search_playlists(
        &self,
        search_token: &str,
        limit: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<PlaylistSearchData>> {
        let records = sqlx::query!(
            r#"
            WITH ranked AS (
                SELECT
                    P.id,
                    ROW_NUMBER() OVER (
                        ORDER BY
                            word_similarity($1, P.name) DESC,
                            similarity($1, P.name) DESC,
                            P.play_count DESC,
                            P.id DESC
                    ) ranking_id
                FROM playlists P
                WHERE $1 <% P.name
                      AND (P.uploader_id = $4 OR P.is_visible)
            ), page AS (
                SELECT
                    R.ranking_id,
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.play_count,
                    P.created_at,
                    P.is_visible
                FROM ranked R
                JOIN playlists P
                ON P.id = R.id
                WHERE R.ranking_id > $3
                ORDER BY R.ranking_id
                LIMIT $2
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
                   AND (T.uploader_id = $4 OR T.is_listed)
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
                    COALESCE(BOOL_OR(PL.user_id = $4), FALSE) is_liked
                FROM page P
                LEFT JOIN playlist_likes PL
                ON PL.playlist_id = P.id
                GROUP BY P.id
            )
            SELECT
                P.ranking_id "ranking_id!",
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                TH.thumbnail_id "thumbnail_id?",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                P.play_count "play_count!",
                L.like_count "like_count!",
                L.is_liked "is_liked!",
                P.is_visible,
                P.created_at
            FROM page P
            JOIN stats S
            ON S.id = P.id
            JOIN likes L
            ON L.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.ranking_id;"#,
            search_token,
            limit,
            last_id.unwrap_or(i64::MIN),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records
            .into_iter()
            .map(|record| PlaylistSearchData {
                ranking_id: record.ranking_id,
                playlist: basic_playlist_data!(record),
            })
            .collect())
    }

    async fn get_recent_playlists(
        &self,
        user_ids: &[i64],
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>> {
        sqlx::query_as!(
            BasicPlaylistData,
            r#"
            WITH page AS (
                SELECT
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.play_count,
                    P.created_at,
                    P.is_visible
                FROM playlists P
                WHERE P.uploader_id IN (SELECT * FROM UNNEST($1::bigint[]))
                      AND P.id < $2
                      AND (P.uploader_id = $3 OR P.is_visible)
                ORDER BY P.id DESC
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
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                TH.thumbnail_id "thumbnail_id?",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                P.play_count "play_count!",
                L.like_count "like_count!",
                L.is_liked "is_liked!",
                P.is_visible,
                P.created_at
            FROM page P
            JOIN stats S
            ON S.id = P.id
            JOIN likes L
            ON L.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.id DESC;"#,
            user_ids,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_trending_playlists(
        &self,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>> {
        sqlx::query_as!(
            BasicPlaylistData,
            r#"
            WITH page AS (
                SELECT
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.play_count,
                    P.created_at,
                    P.is_visible,
                    COUNT(PL.user_id) like_count,
                    COALESCE(BOOL_OR(PL.user_id = $1), FALSE) is_liked,
                    ROW_NUMBER() OVER (
                        ORDER BY
                            COUNT(PL.user_id) FILTER (
                                WHERE PL.created_at > NOW() - INTERVAL '7 days'
                            ) DESC,
                            P.play_count DESC,
                            P.id DESC
                    ) ranking_id
                FROM playlists P
                LEFT JOIN playlist_likes PL
                ON PL.playlist_id = P.id
                WHERE P.is_visible
                GROUP BY P.id
                ORDER BY ranking_id
                LIMIT $2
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
                   AND (T.uploader_id = $1 OR T.is_listed)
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
            )
            SELECT
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                TH.thumbnail_id "thumbnail_id?",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                P.play_count "play_count!",
                P.like_count "like_count!",
                P.is_liked "is_liked!",
                P.is_visible,
                P.created_at
            FROM page P
            JOIN stats S
            ON S.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.ranking_id;"#,
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn register_playlist_play(
        &self,
        playlist_id: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            UPDATE playlists SET play_count = play_count + 1
            WHERE id = $1 AND (uploader_id = $2 OR is_visible);",
            playlist_id,
            requester_id,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }
}

pub struct BasicPlaylistData {
    pub id: i64,
    pub name: String,
    pub uploader_id: i64,
    pub thumbnail_id: Option<String>,
    pub tracks_count: i64,
    pub total_duration_seconds: i64,
    pub play_count: i64,
    pub like_count: i64,
    pub is_liked: bool,
    pub is_visible: bool,
    pub created_at: OffsetDateTime,
}

macro_rules! basic_playlist_data {
    ($record:ident) => {
        $crate::database::playlists::BasicPlaylistData {
            id: $record.id,
            name: $record.name,
            uploader_id: $record.uploader_id,
            thumbnail_id: $record.thumbnail_id,
            tracks_count: $record.tracks_count,
            total_duration_seconds: $record.total_duration_seconds,
            play_count: $record.play_count,
            like_count: $record.like_count,
            is_liked: $record.is_liked,
            is_visible: $record.is_visible,
            created_at: $record.created_at,
        }
    };
}

pub(crate) use basic_playlist_data;

#[derive(Deserialize)]
pub struct PlaylistForTrackData {
    pub id: i64,
    pub name: String,
    pub is_visible: bool,
    pub is_added: bool,
    pub thumbnail_id: Option<String>,
}

pub struct PlaylistSearchData {
    pub ranking_id: i64,
    pub playlist: BasicPlaylistData,
}
