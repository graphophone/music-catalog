use crate::database::{CatalogDb, tracks::BasicTrackData};

pub trait PlaylistsDb {
    async fn get_basic_playlist(&self, playlist_id: i64) -> sqlx::Result<BasicPlaylistData>;
    async fn create_playlist(&self, name: &str, uploader_id: i64) -> sqlx::Result<i64>;
    async fn delete_playlist(&self, playlist_id: i64) -> sqlx::Result<()>;
    async fn check_owner(&self, playlist_id: i64, uploader_id: i64) -> sqlx::Result<()>;
    async fn update_playlist(&self, playlist_id: i64, new_name: &str) -> sqlx::Result<()>;
    async fn get_user_playlists(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>>;
    async fn get_playlist_tracks(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicTrackData>, Option<i64>)>;
    async fn toggle_playlist_track(&self, playlist_id: i64, track_id: i64) -> sqlx::Result<bool>;
}

impl PlaylistsDb for CatalogDb {
    async fn get_basic_playlist(&self, playlist_id: i64) -> sqlx::Result<BasicPlaylistData> {
        sqlx::query_as!(
            BasicPlaylistData,
            r"
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                (
                    SELECT T.thumbnail_id
                    FROM playlist_tracks PT
                    JOIN tracks T
                    ON PT.track_id = T.id
                    WHERE PT.playlist_id = $1
                        AND T.thumbnail_id IS NOT NULL
                    ORDER BY PT.id
                    LIMIT 1
                ) thumbnail_id
            FROM playlists P
            WHERE id = $1;",
            playlist_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn create_playlist(&self, name: &str, uploader_id: i64) -> sqlx::Result<i64> {
        let id = sqlx::query_scalar!(
            r"
            INSERT INTO playlists (name, uploader_id)
            VALUES ($1, $2)
            RETURNING id;",
            name,
            uploader_id,
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    async fn delete_playlist(&self, playlist_id: i64) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            DELETE FROM playlists
            WHERE id = $1",
            playlist_id
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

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

    async fn update_playlist(&self, playlist_id: i64, new_name: &str) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            UPDATE playlists SET name = $2
            WHERE id = $1;",
            playlist_id,
            new_name,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn get_user_playlists(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicPlaylistData>> {
        sqlx::query_as!(
            BasicPlaylistData,
            r"
            WITH cte AS (
                SELECT
                    P.id,
                    P.name,
                    P.uploader_id
                FROM playlists P
                WHERE P.uploader_id = $1 AND P.id < $2
                ORDER BY P.id DESC
                LIMIT 10
            ), thumbnails AS (
                SELECT DISTINCT ON (P.id) P.id, T.thumbnail_id
                FROM cte P
                LEFT JOIN playlist_tracks PT
                ON PT.playlist_id = P.id
                LEFT JOIN tracks T
                ON PT.track_id = T.id
                WHERE T.thumbnail_id IS NOT NULL
                ORDER BY P.id, PT.id
            )
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                TH.thumbnail_id
            FROM cte P
            LEFT JOIN thumbnails TH
            ON P.id = TH.id
            ORDER BY P.id DESC;",
            uploader_id,
            last_id.unwrap_or(i64::MAX),
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_playlist_tracks(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicTrackData>, Option<i64>)> {
        let rows = sqlx::query!(
            r#"
            SELECT
                PT.id playlist_track_id,
                T.id track_id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $3), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id
            FROM playlist_tracks PT
            LEFT JOIN tracks T
            ON PT.track_id = T.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            WHERE PT.playlist_id = $1
                AND PT.id > $2
            GROUP BY T.id, PT.id
            ORDER BY PT.id
            LIMIT 10;"#,
            playlist_id,
            last_id.unwrap_or(i64::MIN),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        let last_id = rows.last().map(|v| v.playlist_track_id);
        let tracks = rows
            .into_iter()
            .map(|v| BasicTrackData {
                id: v.track_id,
                title: v.title,
                thumbnail_id: v.thumbnail_id,
                duration_seconds: v.duration_seconds,
                play_count: v.play_count,
                like_count: v.like_count,
                is_liked: v.is_liked,
                upload_status: v.upload_status,
                uploader_id: v.uploader_id,
            })
            .collect();

        Ok((tracks, last_id))
    }

    async fn toggle_playlist_track(&self, playlist_id: i64, track_id: i64) -> sqlx::Result<bool> {
        sqlx::query_scalar!(
            r#"
            WITH deleted AS (
                DELETE FROM playlist_tracks
                WHERE playlist_id = $1 AND track_id = $2
                RETURNING 1
            ), inserted AS (
                INSERT INTO playlist_tracks (playlist_id, track_id)
                SELECT $1, $2
                WHERE NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT DO NOTHING
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_added!";"#,
            playlist_id,
            track_id,
        )
        .fetch_one(&self.pool)
        .await
    }
}

pub struct BasicPlaylistData {
    pub id: i64,
    pub name: String,
    pub uploader_id: i64,
    pub thumbnail_id: Option<String>,
}
