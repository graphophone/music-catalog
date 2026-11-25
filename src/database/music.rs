use sqlx::types::time;

use crate::database::{
    CatalogDb,
    categories::{CategoriesDb, CategoryData},
};

pub trait MusicDb {
    async fn check_uploader(&self, music_id: i64, uploader_id: i64) -> sqlx::Result<()>;
    async fn get_full_music(
        &self,
        music_id: i64,
        user_id: Option<i64>,
    ) -> Result<FullMusicEntry, sqlx::Error>;
    async fn save_music(&self, music: &UploadMusic) -> Result<i64, sqlx::Error>;
    async fn update_music(&self, music_id: i64, data: &UpdateMusic) -> Result<(), sqlx::Error>;
    async fn update_thumbnail(
        &self,
        music_id: i64,
        thumbnail_id: Option<String>,
    ) -> Result<Option<String>, sqlx::Error>;
    async fn remove_music(&self, music_id: i64) -> Result<MusicAssets, sqlx::Error>;
    async fn link_music_audio(
        &self,
        music_id: i64,
        data: &LinkAudio,
    ) -> Result<Option<String>, sqlx::Error>;
    async fn register_play(&self, music_id: i64) -> Result<String, sqlx::Error>;
    async fn update_upload_status(
        &self,
        music_id: i64,
        new_status: &str,
    ) -> Result<(), sqlx::Error>;
    async fn set_raw_audio(&self, music_id: i64, raw_audio_id: &str) -> Result<(), sqlx::Error>;
    async fn get_user_music(
        &self,
        user_id: i64,
        page_number: i32,
        requester_id: Option<i64>,
    ) -> Result<(Vec<MusicEntry>, i64), sqlx::Error>;
    async fn get_music_by_ids(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<MusicEntry>>;
}

impl MusicDb for CatalogDb {
    async fn get_music_by_ids(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<MusicEntry>> {
        let res = sqlx::query_as!(
            MusicEntry,
            r#"
            SELECT
                M.id,
                M.title,
                M.thumbnail_id,
                M.duration_seconds,
                M.play_count,
                COUNT(ML.user_id) AS "like_count!",
                COALESCE(BOOL_OR(ML.user_id = $2), FALSE) AS "is_liked!",
                M.upload_status,
                M.uploader_id
            FROM music M
            LEFT JOIN music_likes ML
            ON M.id = ML.music_id
            WHERE M.id IN (SELECT * FROM UNNEST($1::bigint[]))
            GROUP BY M.id;"#,
            ids,
            requester_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(res)
    }

    async fn get_user_music(
        &self,
        user_id: i64,
        page_number: i32,
        requester_id: Option<i64>,
    ) -> Result<(Vec<MusicEntry>, i64), sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let entries = sqlx::query_as!(
            MusicEntry,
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
            FROM music M
            LEFT JOIN music_likes ML
                ON M.id = ML.music_id
            WHERE M.uploader_id = $1
            GROUP BY M.id
            ORDER BY M.created_at DESC
            LIMIT 10 OFFSET $2;"#,
            user_id,
            (page_number as i64 - 1) * 10,
            requester_id,
        )
        .fetch_all(&mut *tx)
        .await?;

        let count = sqlx::query_scalar!(
            r"
            SELECT COUNT(*)
            FROM music
            WHERE uploader_id = $1;",
            user_id
        )
        .fetch_one(&mut *tx)
        .await?;

        let count = (count.unwrap_or(0) as f64 / 10.0).ceil() as i64;

        tx.commit().await?;
        Ok((entries, count))
    }

    async fn get_full_music(
        &self,
        music_id: i64,
        user_id: Option<i64>,
    ) -> Result<FullMusicEntry, sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let music = sqlx::query!(
            r#"
            SELECT
                M.id,
                M.title,
                M.description,
                M.thumbnail_id,
                M.duration_seconds,
                M.play_count,
                COUNT(ML.user_id) AS "like_count!",
                COALESCE(BOOL_OR(ML.user_id = $2), FALSE) AS "is_liked!",
                M.upload_status,
                M.uploader_id,
                M.created_at
            FROM music M
            LEFT JOIN music_likes ML
                ON M.id = ML.music_id
            WHERE M.id = $1
            GROUP BY M.id;"#,
            music_id,
            user_id,
        )
        .fetch_one(&mut *tx)
        .await?;

        let music_categories =
            CatalogDb::get_categories_for_music_with_transaction(&mut *tx, music_id).await?;

        tx.commit().await?;

        let res = FullMusicEntry {
            id: music.id,
            title: music.title,
            description: music.description,
            thumbnail_id: music.thumbnail_id,
            duration_seconds: music.duration_seconds,
            play_count: music.play_count,
            like_count: music.like_count,
            uploader_id: music.uploader_id,
            categories: music_categories,
            upload_status: music.upload_status,
            created_at: music.created_at,
            is_liked: music.is_liked,
        };
        Ok(res)
    }

    async fn save_music(&self, music: &UploadMusic) -> Result<i64, sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let id: i64 = sqlx::query_scalar!(
            r"
            INSERT INTO music (
                title, description, uploader_id
            ) VALUES ($1, $2, $3)
            RETURNING id;",
            &music.title,
            music.description,
            music.uploader_id,
        )
        .fetch_one(&mut *tx)
        .await?;

        Self::link_music_categories_with_transaction(&mut *tx, id, &music.categories_ids).await?;

        tx.commit().await?;
        Ok(id)
    }

    async fn update_music(&self, music_id: i64, data: &UpdateMusic) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let res = sqlx::query!(
            r"
            UPDATE music SET title = $1, description = $2
            WHERE id = $3;",
            &data.title,
            data.description,
            music_id,
        )
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Self::link_music_categories_with_transaction(&mut *tx, music_id, &data.categories_ids)
            .await?;

        Self::unlink_music_categories_with_transaction(&mut *tx, music_id, &data.categories_ids)
            .await?;

        tx.commit().await?;
        Ok(())
    }

    async fn update_thumbnail(
        &self,
        music_id: i64,
        thumbnail_id: Option<String>,
    ) -> Result<Option<String>, sqlx::Error> {
        let old_thumbnail_id = sqlx::query_scalar!(
            r"
            UPDATE music SET thumbnail_id = $1
            WHERE id = $2
            RETURNING OLD.thumbnail_id;",
            thumbnail_id,
            music_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(old_thumbnail_id)
    }

    async fn remove_music(&self, music_id: i64) -> Result<MusicAssets, sqlx::Error> {
        let res = sqlx::query!(
            r"
            DELETE FROM music
            WHERE id = $1 AND (upload_status = 'uploaded' OR upload_status = 'upload_failed')
            RETURNING id, thumbnail_id, audio_id, raw_audio_id;",
            music_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        if let Some(rec) = res {
            return Ok(MusicAssets {
                thumbnail_id: rec.thumbnail_id,
                audio_id: rec.audio_id,
                raw_audio_id: rec.raw_audio_id,
            });
        } else {
            return Err(sqlx::Error::RowNotFound);
        }
    }

    async fn link_music_audio(
        &self,
        music_id: i64,
        data: &LinkAudio,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            r"
            UPDATE music SET
                audio_id = $2,
                duration_seconds = $3,
                upload_status = 'uploaded',
                raw_audio_id = NULL
            WHERE id = $1
            RETURNING OLD.raw_audio_id",
            music_id,
            &data.audio_id,
            data.duration_seconds,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn register_play(&self, music_id: i64) -> Result<String, sqlx::Error> {
        let audio_id = sqlx::query_scalar!(
            r"
            UPDATE music SET play_count = play_count + 1
            WHERE id = $1
            RETURNING audio_id;",
            music_id,
        )
        .fetch_one(&self.pool)
        .await?;

        match audio_id {
            Some(v) => Ok(v),
            None => Err(sqlx::Error::RowNotFound),
        }
    }

    async fn update_upload_status(
        &self,
        music_id: i64,
        new_status: &str,
    ) -> Result<(), sqlx::Error> {
        let res = sqlx::query!(
            r"
            UPDATE music SET upload_status = $2
            WHERE id = $1;",
            music_id,
            new_status,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn set_raw_audio(&self, music_id: i64, raw_audio_id: &str) -> Result<(), sqlx::Error> {
        let res = sqlx::query!(
            r"
            UPDATE music SET
                upload_status = 'waiting_for_processing',
                raw_audio_id = $2
            WHERE id = $1 AND
                (upload_status = 'audio_not_uploaded' OR upload_status = 'upload_failed');",
            music_id,
            raw_audio_id
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn check_uploader(&self, music_id: i64, uploader_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            SELECT id
            FROM music
            WHERE id = $1 AND uploader_id = $2;
        ",
            music_id,
            uploader_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
pub struct FullMusicEntry {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub thumbnail_id: Option<String>,
    pub duration_seconds: Option<i64>,
    pub play_count: i64,
    pub like_count: i64,
    pub uploader_id: i64,
    pub is_liked: bool,
    pub categories: Vec<CategoryData>,
    pub upload_status: String,
    pub created_at: time::OffsetDateTime,
}

pub struct MusicEntry {
    pub id: i64,
    pub title: String,
    pub thumbnail_id: Option<String>,
    pub duration_seconds: Option<i64>,
    pub play_count: i64,
    pub like_count: i64,
    pub is_liked: bool,
    pub upload_status: String,
    pub uploader_id: i64,
}

pub struct MusicAssets {
    pub thumbnail_id: Option<String>,
    pub audio_id: Option<String>,
    pub raw_audio_id: Option<String>,
}

pub struct UploadMusic {
    pub title: String,
    pub description: Option<String>,
    pub categories_ids: Vec<i64>,
    pub uploader_id: i64,
}

pub struct UpdateMusic {
    pub title: String,
    pub description: Option<String>,
    pub categories_ids: Vec<i64>,
}

pub struct LinkAudio {
    pub audio_id: String,
    pub duration_seconds: i64,
}

#[cfg(test)]
mod tests {
    use crate::database::CatalogDb;

    use super::*;
    use anyhow::Result;

    #[sqlx::test]
    async fn test_save_music(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let c1 = db.create_category("Category 1".to_string()).await?;
        let c2 = db.create_category("Category 2".to_string()).await?;
        let c3 = db.create_category("Category 3".to_string()).await?;
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: None,
            uploader_id: 1,
            categories_ids: vec![c1.id, c2.id, c3.id],
        };

        db.save_music(&music_data1).await?;
        Ok(())
    }

    #[sqlx::test]
    async fn test_get_full_music(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: Some("test description 1".to_string()),
            uploader_id: 1,
            categories_ids: vec![],
        };

        let id1 = db.save_music(&music_data1).await?;
        let full_data = db.get_full_music(id1, None).await?;

        assert_eq!(
            full_data,
            FullMusicEntry {
                id: id1,
                title: music_data1.title,
                thumbnail_id: None,
                duration_seconds: None,
                play_count: 0,
                like_count: 0,
                uploader_id: music_data1.uploader_id,
                description: music_data1.description,
                categories: vec![],
                upload_status: "audio not uploaded".to_string(),
                created_at: full_data.created_at,
                is_liked: false,
            }
        );
        Ok(())
    }

    #[sqlx::test]
    async fn test_update_music(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let c1 = db.create_category("Category 1".to_string()).await?;
        let c2 = db.create_category("Category 2".to_string()).await?;
        let c3 = db.create_category("Category 3".to_string()).await?;
        let c4 = db.create_category("Category 4".to_string()).await?;
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: None,
            uploader_id: 1,
            categories_ids: vec![c1.id, c2.id, c3.id],
        };
        let update_music1 = UpdateMusic {
            title: "new title 1".to_string(),
            description: Some("new description".to_string()),
            categories_ids: vec![c2.id, c4.id],
        };
        let thumbnail_id = "test url".to_string();

        let id1 = db.save_music(&music_data1).await?;
        db.update_music(id1, &update_music1).await?;
        db.update_thumbnail(id1, Some("test".to_string())).await?;
        let full_data = db.get_full_music(id1, None).await?;

        assert_eq!(
            full_data,
            FullMusicEntry {
                id: id1,
                title: update_music1.title,
                thumbnail_id: Some(thumbnail_id),
                duration_seconds: None,
                play_count: 0,
                like_count: 0,
                uploader_id: music_data1.uploader_id,
                description: update_music1.description,
                categories: vec![c2, c4],
                upload_status: "audio not uploaded".to_string(),
                created_at: full_data.created_at,
                is_liked: false,
            }
        );
        Ok(())
    }

    #[sqlx::test]
    async fn test_remove_music(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: Some("test description 1".to_string()),
            uploader_id: 1,
            categories_ids: vec![],
        };

        let id1 = db.save_music(&music_data1).await?;
        db.remove_music(id1).await?;
        let full_data = db.get_full_music(id1, None).await;

        match full_data {
            Ok(_) => panic!("music was not deleted"),
            Err(_) => Ok(()),
        }
    }

    #[sqlx::test]
    async fn test_link_audio(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: Some("test description 1".to_string()),
            uploader_id: 1,
            categories_ids: vec![],
        };
        let audio_ = LinkAudio {
            audio_id: "some uri".to_string(),
            duration_seconds: 123,
        };

        let id1 = db.save_music(&music_data1).await?;
        db.link_music_audio(id1, &audio_).await?;
        let full_data = db.get_full_music(id1, None).await?;

        assert_eq!(
            full_data,
            FullMusicEntry {
                id: id1,
                title: music_data1.title,
                thumbnail_id: None,
                duration_seconds: Some(audio_.duration_seconds),
                play_count: 0,
                like_count: 0,
                uploader_id: music_data1.uploader_id,
                description: music_data1.description,
                categories: vec![],
                upload_status: "audio not uploaded".to_string(),
                created_at: full_data.created_at,
                is_liked: false,
            }
        );
        Ok(())
    }

    #[sqlx::test]
    async fn test_register_play(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: Some("test description 1".to_string()),
            uploader_id: 1,
            categories_ids: vec![],
        };
        let audio_ = LinkAudio {
            audio_id: "some uri".to_string(),
            duration_seconds: 123,
        };

        let id1 = db.save_music(&music_data1).await?;
        db.link_music_audio(id1, &audio_).await?;
        let audio_id = db.register_play(id1).await?;

        assert_eq!(audio_id, audio_.audio_id);
        Ok(())
    }

    #[sqlx::test]
    async fn test_register_play_without_audio(pool: sqlx::PgPool) -> Result<()> {
        let db = CatalogDb { pool };
        let music_data1 = UploadMusic {
            title: "test song 1".to_string(),
            description: Some("test description 1".to_string()),
            uploader_id: 1,
            categories_ids: vec![],
        };

        let id1 = db.save_music(&music_data1).await?;
        match db.register_play(id1).await {
            Ok(_) => panic!("play was registered when audio was not linked"),
            Err(_) => Ok(()),
        }
    }
}
