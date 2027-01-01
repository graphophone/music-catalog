use crate::database::CatalogDb;

pub trait UsersDb {
    async fn get_user_track_ids(&self, user_id: i64) -> sqlx::Result<Vec<i64>>;
    async fn get_user_playlist_ids(&self, user_id: i64) -> sqlx::Result<Vec<i64>>;
    async fn delete_user_data(&self, user_id: i64) -> sqlx::Result<()>;
}

impl UsersDb for CatalogDb {
    async fn get_user_track_ids(&self, user_id: i64) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar!(
            r"
            SELECT id
            FROM tracks
            WHERE uploader_id = $1;",
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_user_playlist_ids(&self, user_id: i64) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar!(
            r"
            SELECT id
            FROM playlists
            WHERE uploader_id = $1;",
            user_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn delete_user_data(&self, user_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            WITH deleted_track_likes AS (
                DELETE FROM track_likes
                WHERE user_id = $1
            ), deleted_playlist_likes AS (
                DELETE FROM playlist_likes
                WHERE user_id = $1
            ), deleted_listening_history AS (
                DELETE FROM listening_history
                WHERE user_id = $1
            )
            UPDATE reports SET reported_by = NULL
            WHERE reported_by = $1;",
            user_id,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
