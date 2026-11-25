use serde::Deserialize;

use crate::database::{CatalogDb, music};

pub trait PlaylistsDb {
    async fn create_playlist(&self, name: &str, uploader_id: i64) -> sqlx::Result<()>;
    async fn remove_playlist(&self, playlist_id: i64) -> sqlx::Result<()>;
    async fn check_uploader(&self, playlist_id: i64, uploader_id: i64) -> sqlx::Result<()>;
    async fn update_playlist(&self, playlist_id: i64, new_name: &str) -> sqlx::Result<()>;
    async fn get_playlists_for_user(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
    ) -> sqlx::Result<Vec<PlaylistEntry>>;
    async fn get_playlist_music(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<music::MusicEntry>>;
    async fn toggle_playlist_music(&self, playlist_id: i64, music_id: i64) -> sqlx::Result<()>;
}

impl PlaylistsDb for CatalogDb {
    async fn create_playlist(&self, name: &str, uploader_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            INSERT INTO playlists (name, uploader_id)
            VALUES ($1, $2);",
            name,
            uploader_id,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn remove_playlist(&self, playlist_id: i64) -> sqlx::Result<()> {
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

    async fn check_uploader(&self, playlist_id: i64, uploader_id: i64) -> sqlx::Result<()> {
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

    async fn get_playlists_for_user(
        &self,
        uploader_id: i64,
        last_id: Option<i64>,
    ) -> sqlx::Result<Vec<PlaylistEntry>> {
        sqlx::query_as!(
            PlaylistEntry,
            r"
            WITH cte AS (
                SELECT P.id playlist_id, M.thumbnail_id
                FROM playlists P
                LEFT JOIN playlist_music PM
                ON PM.playlist_id = P.id
                LEFT JOIN music M
                ON PM.music_id = M.id
                WHERE P.uploader_id = $1
                    AND M.thumbnail_id IS NOT NULL
                ORDER BY PM.created_at
                LIMIT 1
            )
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                PT.thumbnail_id
            FROM playlists P
            LEFT JOIN cte PT
            ON PT.playlist_id = P.id
            WHERE P.uploader_id = $1 AND P.id > $2
            ORDER BY P.created_at
            LIMIT 10;",
            uploader_id,
            last_id.unwrap_or(-1),
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_playlist_music(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<music::MusicEntry>> {
        sqlx::query_as!(
            music::MusicEntry,
            r#"
            SELECT
                M.id,
                M.title,
                M.thumbnail_id,
                M.duration_seconds,
                M.play_count,
                COUNT(ML.user_id) AS "like_count!",
                COALESCE(BOOL_OR(ML.user_id = $3), FALSE) AS "is_liked!",
                M.upload_status,
                M.uploader_id
            FROM playlist_music PM
            LEFT JOIN music M
            ON PM.music_id = M.id
            LEFT JOIN music_likes ML
            ON ML.music_id = M.id
            WHERE PM.playlist_id = $1
                AND PM.id > $2
            GROUP BY M.id, PM.created_at
            ORDER BY PM.created_at;"#,
            playlist_id,
            last_id.unwrap_or(-1),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn toggle_playlist_music(&self, playlist_id: i64, music_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            WITH cte AS (
                DELETE FROM playlist_music
                WHERE playlist_id = $1 AND music_id = $2
                RETURNING 1
            )
            INSERT INTO playlist_music (playlist_id, music_id)
            SELECT $1, $2
            WHERE NOT EXISTS (SELECT 1 FROM cte)
            ON CONFLICT DO NOTHING;",
            playlist_id,
            music_id,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

#[derive(Deserialize)]
pub struct PlaylistEntry {
    pub id: i64,
    pub name: String,
    pub uploader_id: i64,
    pub thumbnail_id: Option<String>,
}
