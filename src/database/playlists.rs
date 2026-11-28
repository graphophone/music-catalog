use crate::database::{CatalogDb, music::BasicMusicData};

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
    async fn get_playlist_music(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicMusicData>, Option<i64>)>;
    async fn toggle_playlist_music(&self, playlist_id: i64, music_id: i64) -> sqlx::Result<bool>;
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
                    SELECT M.thumbnail_id
                    FROM playlist_music PM
                    JOIN music M
                    ON PM.music_id = M.id
                    WHERE PM.playlist_id = $1
                        AND M.thumbnail_id IS NOT NULL
                    ORDER BY PM.id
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
                SELECT DISTINCT ON (P.id) P.id, M.thumbnail_id
                FROM cte P
                LEFT JOIN playlist_music PM
                ON PM.playlist_id = P.id
                LEFT JOIN music M
                ON PM.music_id = M.id
                WHERE M.thumbnail_id IS NOT NULL
                ORDER BY P.id, PM.id
            )
            SELECT
                P.id,
                P.name,
                P.uploader_id,
                PT.thumbnail_id
            FROM cte P
            LEFT JOIN thumbnails PT
            ON P.id = PT.id
            ORDER BY P.id DESC;",
            uploader_id,
            last_id.unwrap_or(i64::MAX),
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_playlist_music(
        &self,
        playlist_id: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<(Vec<BasicMusicData>, Option<i64>)> {
        let rows = sqlx::query!(
            r#"
            SELECT
                PM.id playlist_music_id,
                M.id music_id,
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
            GROUP BY M.id, PM.id
            ORDER BY PM.id
            LIMIT 10;"#,
            playlist_id,
            last_id.unwrap_or(i64::MIN),
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        let last_id = rows.last().map(|v| v.playlist_music_id);
        let music = rows
            .into_iter()
            .map(|v| BasicMusicData {
                id: v.music_id,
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

        Ok((music, last_id))
    }

    async fn toggle_playlist_music(&self, playlist_id: i64, music_id: i64) -> sqlx::Result<bool> {
        sqlx::query_scalar!(
            r#"
            WITH deleted AS (
                DELETE FROM playlist_music
                WHERE playlist_id = $1 AND music_id = $2
                RETURNING 1
            ), inserted AS (
                INSERT INTO playlist_music (playlist_id, music_id)
                SELECT $1, $2
                WHERE NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT DO NOTHING
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_added!";"#,
            playlist_id,
            music_id,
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
