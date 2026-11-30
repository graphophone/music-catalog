use crate::database::{CatalogDb, playlists::BasicPlaylistData, tracks::BasicTrackData};

pub trait LikesDb {
    async fn toggle_track_like(&self, user_id: i64, track_id: i64) -> Result<bool, sqlx::Error>;
    async fn get_user_liked_tracks(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> Result<(Vec<BasicTrackData>, i64), sqlx::Error>;
    async fn toggle_playlist_like(
        &self,
        user_id: i64,
        playlist_id: i64,
    ) -> Result<bool, sqlx::Error>;
    async fn get_user_liked_playlists(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> Result<(Vec<BasicPlaylistData>, i64), sqlx::Error>;
}

impl LikesDb for CatalogDb {
    async fn toggle_track_like(&self, user_id: i64, track_id: i64) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            WITH visible AS (
                SELECT 1
                FROM tracks
                WHERE id = $2 AND (uploader_id = $1 OR is_visible)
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
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_liked!"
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
        requester_id: Option<i64>,
    ) -> Result<(Vec<BasicTrackData>, i64), sqlx::Error> {
        let records = sqlx::query!(
            r#"
            SELECT
                UL.id user_like_id,
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $3), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.is_visible
            FROM track_likes UL
            JOIN tracks T
            ON UL.track_id = T.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            WHERE UL.user_id = $1
                  AND UL.id < $2
                  AND (T.uploader_id = $3 OR T.is_visible)
            GROUP BY T.id, UL.id
            ORDER BY UL.id DESC
            LIMIT 10;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        let last_id = records.last().map(|v| v.user_like_id).unwrap_or(i64::MIN);
        let tracks = records
            .into_iter()
            .map(|item| BasicTrackData {
                id: item.id,
                title: item.title,
                thumbnail_id: item.thumbnail_id,
                duration_seconds: item.duration_seconds,
                play_count: item.play_count,
                like_count: item.like_count,
                is_liked: item.is_liked,
                upload_status: item.upload_status,
                uploader_id: item.uploader_id,
                is_visible: item.is_visible,
            })
            .collect();
        Ok((tracks, last_id))
    }

    async fn toggle_playlist_like(
        &self,
        user_id: i64,
        playlist_id: i64,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            WITH visible AS (
                SELECT 1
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
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_liked!"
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
        requester_id: Option<i64>,
    ) -> Result<(Vec<BasicPlaylistData>, i64), sqlx::Error> {
        let records = sqlx::query!(
            r#"
            WITH page AS (
                SELECT
                    UL.id user_like_id,
                    P.id,
                    P.name,
                    P.uploader_id,
                    P.is_visible
                FROM playlist_likes UL
                JOIN playlists P
                ON P.id = UL.playlist_id
                WHERE UL.user_id = $1
                      AND UL.id < $2
                      AND (P.uploader_id = $3 OR P.is_visible)
                ORDER BY UL.id DESC
                LIMIT 10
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
                   AND (T.uploader_id = $3 OR T.is_visible)
                GROUP BY P.id
            ), thumbnails AS (
                SELECT DISTINCT ON (P.id) P.id, T.thumbnail_id
                FROM page P
                JOIN playlist_tracks PT
                ON PT.playlist_id = P.id
                JOIN tracks T
                ON PT.track_id = T.id
                   AND T.upload_status = 'uploaded'
                   AND T.is_visible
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
                P.user_like_id "user_like_id!",
                P.id "id!",
                P.name "name!",
                P.uploader_id "uploader_id!",
                S.tracks_count "tracks_count!",
                S.total_duration_seconds "total_duration_seconds!",
                L.like_count "like_count!",
                L.is_liked "is_liked!",
                TH.thumbnail_id "thumbnail_id?",
                P.is_visible
            FROM page P
            JOIN stats S
            ON S.id = P.id
            JOIN likes L
            ON L.id = P.id
            LEFT JOIN thumbnails TH
            ON TH.id = P.id
            ORDER BY P.user_like_id DESC;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        let last_id = records.last().map(|v| v.user_like_id).unwrap_or(i64::MIN);
        let playlists = records
            .into_iter()
            .map(|item| BasicPlaylistData {
                id: item.id,
                name: item.name,
                uploader_id: item.uploader_id,
                thumbnail_id: item.thumbnail_id,
                tracks_count: item.tracks_count,
                total_duration_seconds: item.total_duration_seconds,
                like_count: item.like_count,
                is_liked: item.is_liked,
                is_visible: item.is_visible,
            })
            .collect();
        Ok((playlists, last_id))
    }
}
