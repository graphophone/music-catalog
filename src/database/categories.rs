use sqlx::PgConnection;

use crate::database::CatalogDb;

pub trait CategoriesDb {
    async fn get_categories_for_music_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
    ) -> Result<Vec<CategoryData>, sqlx::Error>;
    async fn create_category(&self, category_name: String) -> Result<CategoryData, sqlx::Error>;
    async fn get_categories(
        &self,
        search_token: &str,
        page_number: i32,
        page_size: i32,
    ) -> Result<Vec<CategoryData>, sqlx::Error>;
    async fn get_categories_count(&self) -> Result<i64, sqlx::Error>;
    async fn link_music_categories_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
        categories_ids: &[i64],
    ) -> Result<(), sqlx::Error>;
    async fn unlink_music_categories_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
        categories_ids: &[i64],
    ) -> Result<(), sqlx::Error>;
}

impl CategoriesDb for CatalogDb {
    async fn get_categories_for_music_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
    ) -> Result<Vec<CategoryData>, sqlx::Error> {
        let categories = sqlx::query_as!(
            CategoryData,
            r"SELECT c.*
            FROM categories c
            JOIN music_categories tc
            ON tc.category_id = c.id
            WHERE tc.music_id = $1;",
            music_id
        )
        .fetch_all(&mut *tx)
        .await?;
        Ok(categories)
    }

    async fn create_category(&self, category_name: String) -> Result<CategoryData, sqlx::Error> {
        let category = sqlx::query_as!(
            CategoryData,
            r"INSERT INTO categories (name)
            VALUES ($1)
            RETURNING *;",
            category_name
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(category)
    }

    async fn get_categories(
        &self,
        search_token: &str,
        page_number: i32,
        page_size: i32,
    ) -> Result<Vec<CategoryData>, sqlx::Error> {
        let offset = (page_number - 1) * page_size;
        let categories = sqlx::query_as!(
            CategoryData,
            r"SELECT *
            FROM categories
            WHERE name ILIKE CONCAT('%', $1::text, '%')
            ORDER BY id
            LIMIT $2 OFFSET $3;",
            search_token,
            page_size as i64,
            offset as i64
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(categories)
    }

    async fn link_music_categories_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
        categories_ids: &[i64],
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r"
            INSERT INTO music_categories (music_id, category_id)
            SELECT $1, *
            FROM (
                SELECT * FROM UNNEST($2::bigint[])
            )
            ON CONFLICT DO NOTHING;",
            music_id,
            &categories_ids
        )
        .execute(tx)
        .await?;
        Ok(())
    }

    async fn unlink_music_categories_with_transaction(
        tx: &mut PgConnection,
        music_id: i64,
        categories_ids: &[i64],
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r"
            DELETE FROM music_categories 
            WHERE
                music_id = $1 AND
                category_id NOT IN (SELECT * FROM UNNEST($2::bigint[]));",
            music_id,
            &categories_ids
        )
        .execute(tx)
        .await?;
        Ok(())
    }

    async fn get_categories_count(&self) -> Result<i64, sqlx::Error> {
        let count = sqlx::query_scalar!(
            r"
            SELECT COUNT(*)
            FROM categories;"
        )
        .fetch_one(&self.pool)
        .await?
        .unwrap_or(0);
        Ok(count)
    }
}

#[derive(sqlx::FromRow, Debug, PartialEq, Clone)]
pub struct CategoryData {
    pub id: i64,
    pub name: String,
}
