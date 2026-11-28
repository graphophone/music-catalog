use crate::database::{CatalogDb, music::BasicMusicData};

pub trait LikesDb {
    async fn toggle_music_like(&self, user_id: i64, music_id: i64) -> Result<bool, sqlx::Error>;
    async fn get_user_liked_music(
        &self,
        user_id: i64,
        page_number: i32,
        page_size: i32,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicMusicData>, sqlx::Error>;
    async fn get_user_liked_music_count(&self, user_id: i64) -> Result<i64, sqlx::Error>;
}

impl LikesDb for CatalogDb {
    async fn toggle_music_like(&self, user_id: i64, music_id: i64) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            WITH deleted AS (
                DELETE FROM music_likes
                WHERE user_id = $1 AND music_id = $2
                RETURNING 1
            ), inserted AS (
                INSERT INTO music_likes (user_id, music_id)
                SELECT $1, $2
                WHERE NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT (user_id, music_id) DO NOTHING
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_liked!";"#,
            user_id,
            music_id
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_user_liked_music(
        &self,
        user_id: i64,
        page_number: i32,
        page_size: i32,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicMusicData>, sqlx::Error> {
        let offset: i32 = (page_number - 1) * page_size;
        let liked_music: Vec<BasicMusicData> = sqlx::query_as!(
            BasicMusicData,
            r#"
            SELECT
                M.id,
                M.title,
                M.thumbnail_id,
                M.duration_seconds,
                M.play_count,
                COUNT(ML.user_id) AS "like_count!",
                COALESCE(BOOL_OR(ML.user_id = $4), FALSE) AS "is_liked!",
                M.upload_status,
                M.uploader_id
            FROM music_likes UL
            JOIN music M
            ON UL.music_id = M.id
            LEFT JOIN music_likes ML
            ON ML.music_id = M.id
            WHERE UL.user_id = $1
            GROUP BY M.id, UL.created_at
            ORDER BY UL.created_at DESC
            LIMIT $2 OFFSET $3;"#,
            user_id,
            page_size as i64,
            offset as i64,
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(liked_music)
    }

    async fn get_user_liked_music_count(&self, user_id: i64) -> Result<i64, sqlx::Error> {
        let count = sqlx::query_scalar!(
            r"
            SELECT COUNT(*)
            FROM music_likes
            WHERE user_id = $1;",
            user_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(count.unwrap_or_default())
    }
}
