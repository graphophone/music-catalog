use crate::database::{CatalogDb, tracks::BasicTrackData};

pub trait LikesDb {
    async fn toggle_track_like(&self, user_id: i64, track_id: i64) -> Result<bool, sqlx::Error>;
    async fn get_user_liked_tracks(
        &self,
        user_id: i64,
        page_number: i32,
        page_size: i32,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicTrackData>, sqlx::Error>;
    async fn get_user_liked_tracks_count(&self, user_id: i64) -> Result<i64, sqlx::Error>;
}

impl LikesDb for CatalogDb {
    async fn toggle_track_like(&self, user_id: i64, track_id: i64) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            WITH deleted AS (
                DELETE FROM track_likes
                WHERE user_id = $1 AND track_id = $2
                RETURNING 1
            ), inserted AS (
                INSERT INTO track_likes (user_id, track_id)
                SELECT $1, $2
                WHERE NOT EXISTS (SELECT 1 FROM deleted)
                ON CONFLICT (user_id, track_id) DO NOTHING
                RETURNING 1
            )
            SELECT EXISTS (SELECT 1 FROM inserted) AS "is_liked!";"#,
            user_id,
            track_id
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_user_liked_tracks(
        &self,
        user_id: i64,
        page_number: i32,
        page_size: i32,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicTrackData>, sqlx::Error> {
        let offset: i32 = (page_number - 1) * page_size;
        let liked_tracks: Vec<BasicTrackData> = sqlx::query_as!(
            BasicTrackData,
            r#"
            SELECT
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $4), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id
            FROM track_likes UL
            JOIN tracks T
            ON UL.track_id = T.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            WHERE UL.user_id = $1
            GROUP BY T.id, UL.created_at
            ORDER BY UL.created_at DESC
            LIMIT $2 OFFSET $3;"#,
            user_id,
            page_size as i64,
            offset as i64,
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(liked_tracks)
    }

    async fn get_user_liked_tracks_count(&self, user_id: i64) -> Result<i64, sqlx::Error> {
        let count = sqlx::query_scalar!(
            r"
            SELECT COUNT(*)
            FROM track_likes
            WHERE user_id = $1;",
            user_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(count.unwrap_or_default())
    }
}
