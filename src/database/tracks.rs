use sqlx::types::time;

use crate::database::{
    CatalogDb,
    categories::{CategoriesDb, CategoryData},
};

pub trait TracksDb {
    async fn check_owner(&self, track_id: i64, uploader_id: i64) -> sqlx::Result<()>;
    async fn check_can_listen(&self, track_id: i64, requester_id: Option<i64>) -> sqlx::Result<()>;
    async fn get_full_track(
        &self,
        track_id: i64,
        requester_id: Option<i64>,
    ) -> Result<FullTrackData, sqlx::Error>;
    async fn create_track(&self, track: &CreateTrackData) -> Result<i64, sqlx::Error>;
    async fn update_track(
        &self,
        track_id: i64,
        user_id: i64,
        data: &UpdateTrackData,
    ) -> Result<(), sqlx::Error>;
    async fn update_thumbnail(
        &self,
        track_id: i64,
        user_id: i64,
        thumbnail_id: Option<String>,
    ) -> Result<Option<String>, sqlx::Error>;
    async fn track_exists(&self, track_id: i64) -> sqlx::Result<bool>;
    async fn get_tracks_assets(&self, track_ids: &[i64]) -> sqlx::Result<Vec<TrackAssetsData>>;
    async fn delete_tracks(&self, track_ids: &[i64]) -> sqlx::Result<()>;
    async fn link_track_audio(
        &self,
        track_id: i64,
        data: &LinkAudioData,
    ) -> sqlx::Result<Option<String>>;
    async fn register_play(
        &self,
        track_id: i64,
        requester_id: Option<i64>,
    ) -> Result<String, sqlx::Error>;
    async fn update_upload_status(&self, track_id: i64, new_status: &str) -> sqlx::Result<()>;
    async fn update_raw_audio(
        &self,
        track_id: i64,
        user_id: i64,
        raw_audio_id: &str,
    ) -> Result<(), sqlx::Error>;
    async fn get_user_tracks(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicTrackData>, sqlx::Error>;
    async fn get_basic_tracks(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>>;
    async fn get_listening_history(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<ListeningHistoryData>>;
    async fn search_tracks(
        &self,
        search_token: &str,
        limit: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<TrackSearchData>>;
    async fn clear_listening_history(&self, user_id: i64) -> sqlx::Result<()>;
    async fn get_recent_tracks(
        &self,
        user_ids: &[i64],
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>>;
    async fn get_trending_tracks(
        &self,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>>;
    async fn get_recommended_tracks(
        &self,
        user_id: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<BasicTrackData>>;
}

impl TracksDb for CatalogDb {
    async fn get_basic_tracks(
        &self,
        ids: &[i64],
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>> {
        sqlx::query_as!(
            BasicTrackData,
            r#"
            SELECT
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $2), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.created_at,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM tracks T
            LEFT JOIN track_likes TL
            ON T.id = TL.track_id
            WHERE
                T.id IN (SELECT * FROM UNNEST($1::bigint[]))
                AND (
                    T.uploader_id = $2
                    OR (T.is_listed AND T.upload_status = 'uploaded')
                )
            GROUP BY T.id;"#,
            ids,
            requester_id,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_user_tracks(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> Result<Vec<BasicTrackData>, sqlx::Error> {
        sqlx::query_as!(
            BasicTrackData,
            r#"
            SELECT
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
            FROM tracks T
            LEFT JOIN track_likes TL
                ON T.id = TL.track_id
            WHERE T.id < $2
                  AND T.uploader_id = $1
                  AND (
                      T.uploader_id = $3
                      OR (T.is_listed AND T.upload_status = 'uploaded')
                  )
            GROUP BY T.id
            ORDER BY T.id DESC
            LIMIT $4;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_full_track(
        &self,
        track_id: i64,
        requester_id: Option<i64>,
    ) -> Result<FullTrackData, sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let track = sqlx::query!(
            r#"
            SELECT
                T.id,
                T.title,
                T.description,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $2), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.created_at,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM tracks T
            LEFT JOIN track_likes TL
                ON T.id = TL.track_id
            WHERE T.id = $1
                  AND (
                      T.uploader_id = $2
                      OR (T.is_listed AND T.upload_status = 'uploaded')
                  )
            GROUP BY T.id;"#,
            track_id,
            requester_id,
        )
        .fetch_one(&mut *tx)
        .await?;

        let track_categories =
            CatalogDb::get_categories_for_track_with_transaction(&mut *tx, track_id).await?;

        tx.commit().await?;

        let res = FullTrackData {
            id: track.id,
            title: track.title,
            description: track.description,
            thumbnail_id: track.thumbnail_id,
            duration_seconds: track.duration_seconds,
            play_count: track.play_count,
            like_count: track.like_count,
            uploader_id: track.uploader_id,
            categories: track_categories,
            upload_status: track.upload_status,
            created_at: track.created_at,
            is_liked: track.is_liked,
            is_visible: track.is_visible,
            is_banned: track.is_banned,
        };
        Ok(res)
    }

    async fn create_track(&self, track: &CreateTrackData) -> Result<i64, sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let id: i64 = sqlx::query_scalar!(
            r"
            INSERT INTO tracks (
                title, description, is_visible, uploader_id
            ) VALUES ($1, $2, $3, $4)
            RETURNING id;",
            &track.title,
            track.description,
            track.is_visible,
            track.uploader_id,
        )
        .fetch_one(&mut *tx)
        .await?;

        Self::link_track_categories_with_transaction(&mut *tx, id, &track.categories_ids).await?;

        tx.commit().await?;
        Ok(id)
    }

    async fn update_track(
        &self,
        track_id: i64,
        user_id: i64,
        data: &UpdateTrackData,
    ) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;

        let res = sqlx::query!(
            r"
            UPDATE tracks SET
                title = $3,
                description = $4,
                is_visible = $5
            WHERE id = $1 AND uploader_id = $2;",
            track_id,
            user_id,
            &data.title,
            data.description,
            data.is_visible,
        )
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Self::link_track_categories_with_transaction(&mut *tx, track_id, &data.categories_ids)
            .await?;

        Self::unlink_track_categories_with_transaction(&mut *tx, track_id, &data.categories_ids)
            .await?;

        tx.commit().await?;
        Ok(())
    }

    async fn update_thumbnail(
        &self,
        track_id: i64,
        user_id: i64,
        thumbnail_id: Option<String>,
    ) -> Result<Option<String>, sqlx::Error> {
        let old_thumbnail_id = sqlx::query_scalar!(
            r"
            UPDATE tracks SET thumbnail_id = $1
            WHERE id = $2 AND uploader_id = $3
            RETURNING OLD.thumbnail_id;",
            thumbnail_id,
            track_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(old_thumbnail_id)
    }

    async fn track_exists(&self, track_id: i64) -> sqlx::Result<bool> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM tracks
                WHERE id = $1
            ) "track_exists!";"#,
            track_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_tracks_assets(&self, track_ids: &[i64]) -> sqlx::Result<Vec<TrackAssetsData>> {
        sqlx::query_as!(
            TrackAssetsData,
            r"
            SELECT thumbnail_id, raw_audio_id
            FROM tracks
            WHERE id IN (SELECT * FROM UNNEST($1::bigint[]));",
            track_ids,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn delete_tracks(&self, track_ids: &[i64]) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            DELETE FROM tracks
            WHERE id IN (SELECT * FROM UNNEST($1::bigint[]));",
            track_ids,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn link_track_audio(
        &self,
        track_id: i64,
        data: &LinkAudioData,
    ) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar!(
            r"
            UPDATE tracks SET
                audio_id = $2,
                duration_seconds = $3,
                upload_status = 'uploaded',
                raw_audio_id = NULL
            WHERE id = $1
            RETURNING OLD.raw_audio_id",
            track_id,
            &data.audio_id,
            data.duration_seconds,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn register_play(
        &self,
        track_id: i64,
        requester_id: Option<i64>,
    ) -> Result<String, sqlx::Error> {
        let audio_id = sqlx::query_scalar!(
            r"
            UPDATE tracks SET play_count = play_count + 1
            WHERE id = $1
                  AND upload_status = 'uploaded'
                  AND (uploader_id = $2 OR is_listed)
            RETURNING audio_id;",
            track_id,
            requester_id,
        )
        .fetch_one(&self.pool)
        .await?;

        let audio_id = match audio_id {
            Some(v) => v,
            None => return Err(sqlx::Error::RowNotFound),
        };

        if let Some(requester_id) = requester_id {
            let _ = sqlx::query!(
                r"
                WITH user_history AS (
                    SELECT id, track_id
                    FROM listening_history
                    WHERE user_id = $1
                ), to_delete AS (
                    SELECT id
                    FROM user_history
                    WHERE track_id = $2
                    UNION ALL
                    SELECT MIN(id)
                    FROM user_history
                    WHERE NOT EXISTS (
                        SELECT 1 FROM user_history WHERE track_id = $2
                    )
                    HAVING COUNT(*) >= 50
                ), deleted AS (
                    DELETE FROM listening_history
                    WHERE id IN (SELECT id FROM to_delete)
                )
                INSERT INTO listening_history (user_id, track_id)
                VALUES ($1, $2);",
                requester_id,
                track_id,
            )
            .execute(&self.pool)
            .await;
        }

        Ok(audio_id)
    }

    async fn update_upload_status(&self, track_id: i64, new_status: &str) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            UPDATE tracks SET upload_status = $2
            WHERE id = $1 AND
            ($2 != 'upload_failed' OR upload_status = 'waiting_for_processing');",
            track_id,
            new_status,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn update_raw_audio(
        &self,
        track_id: i64,
        user_id: i64,
        raw_audio_id: &str,
    ) -> Result<(), sqlx::Error> {
        let res = sqlx::query!(
            r"
            UPDATE tracks SET
                upload_status = 'waiting_for_processing',
                raw_audio_id = $3
            WHERE id = $1 AND uploader_id = $2 AND
                (upload_status = 'audio_not_uploaded' OR upload_status = 'upload_failed');",
            track_id,
            user_id,
            raw_audio_id
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn check_owner(&self, track_id: i64, uploader_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            SELECT id
            FROM tracks
            WHERE id = $1 AND uploader_id = $2;",
            track_id,
            uploader_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(())
    }

    async fn check_can_listen(&self, track_id: i64, requester_id: Option<i64>) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            SELECT id
            FROM tracks
            WHERE id = $1
                  AND upload_status = 'uploaded'
                  AND (uploader_id = $2 OR is_listed);",
            track_id,
            requester_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_listening_history(
        &self,
        user_id: i64,
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<ListeningHistoryData>> {
        let records = sqlx::query!(
            r#"
            SELECT
                LH.id history_id,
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
            FROM tracks T
            LEFT JOIN track_likes TL
            ON T.id = TL.track_id
            LEFT JOIN listening_history LH
            ON LH.track_id = T.id
            WHERE
                LH.user_id = $1 AND LH.id < $2
                AND (T.uploader_id = $3 OR T.is_listed)
            GROUP BY T.id, LH.id
            ORDER BY LH.id DESC
            LIMIT $4;"#,
            user_id,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records
            .into_iter()
            .map(|v| ListeningHistoryData {
                history_id: v.history_id,
                track: basic_track_data!(v),
            })
            .collect())
    }

    async fn search_tracks(
        &self,
        search_token: &str,
        limit: i64,
        last_id: Option<i64>,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<TrackSearchData>> {
        let records = sqlx::query!(
            r#"
            WITH ranked AS (
                SELECT
                    T.id,
                    ROW_NUMBER() OVER (
                        ORDER BY
                            word_similarity($1, T.title) DESC,
                            similarity($1, T.title) DESC,
                            T.play_count DESC,
                            T.id DESC
                    ) ranking_id
                FROM tracks T
                WHERE $1 <% T.title
                      AND (
                          T.uploader_id = $4
                          OR (T.is_listed AND T.upload_status = 'uploaded')
                      )
            ), page AS (
                SELECT R.id, R.ranking_id
                FROM ranked R
                WHERE R.ranking_id > $3
                ORDER BY R.ranking_id
                LIMIT $2
            )
            SELECT
                P.ranking_id "ranking_id!",
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $4), FALSE) AS "is_liked!",
                T.upload_status,
                T.created_at,
                T.uploader_id,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM page P
            JOIN tracks T
            ON T.id = P.id
            LEFT JOIN track_likes TL
            ON TL.track_id = T.id
            GROUP BY T.id, P.ranking_id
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
            .map(|record| TrackSearchData {
                ranking_id: record.ranking_id,
                track: basic_track_data!(record),
            })
            .collect())
    }

    async fn clear_listening_history(&self, user_id: i64) -> sqlx::Result<()> {
        sqlx::query!(
            r"
            DELETE FROM listening_history
            WHERE user_id = $1;",
            user_id
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn get_recent_tracks(
        &self,
        user_ids: &[i64],
        last_id: Option<i64>,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>> {
        sqlx::query_as!(
            BasicTrackData,
            r#"
            SELECT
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
            FROM tracks T
            LEFT JOIN track_likes TL
            ON T.id = TL.track_id
            WHERE T.uploader_id IN (SELECT * FROM UNNEST($1::bigint[]))
                  AND T.id < $2
                  AND (
                      T.uploader_id = $3
                      OR (T.is_listed AND T.upload_status = 'uploaded')
                  )
            GROUP BY T.id
            ORDER BY T.id DESC
            LIMIT $4;"#,
            user_ids,
            last_id.unwrap_or(i64::MAX),
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_trending_tracks(
        &self,
        limit: i64,
        requester_id: Option<i64>,
    ) -> sqlx::Result<Vec<BasicTrackData>> {
        sqlx::query_as!(
            BasicTrackData,
            r#"
            SELECT
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $1), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.created_at,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM tracks T
            LEFT JOIN track_likes TL
            ON T.id = TL.track_id
            WHERE T.is_listed AND T.upload_status = 'uploaded'
            GROUP BY T.id
            ORDER BY
                COUNT(TL.user_id) FILTER (
                    WHERE TL.created_at > NOW() - INTERVAL '7 days'
                ) DESC,
                T.play_count DESC,
                T.id DESC
            LIMIT $2;"#,
            requester_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_recommended_tracks(
        &self,
        user_id: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<BasicTrackData>> {
        sqlx::query_as!(
            BasicTrackData,
            r#"
            WITH top_categories AS (
                SELECT TC.category_id
                FROM listening_history LH
                JOIN track_categories TC
                ON TC.track_id = LH.track_id
                WHERE LH.user_id = $1
                GROUP BY TC.category_id
                ORDER BY COUNT(*) DESC, TC.category_id
                LIMIT 5
            )
            SELECT
                T.id,
                T.title,
                T.thumbnail_id,
                T.duration_seconds,
                T.play_count,
                COUNT(TL.user_id) AS "like_count!",
                COALESCE(BOOL_OR(TL.user_id = $1), FALSE) AS "is_liked!",
                T.upload_status,
                T.uploader_id,
                T.created_at,
                T.is_visible,
                T.banned_by_report_id IS NOT NULL AS "is_banned!"
            FROM tracks T
            LEFT JOIN track_likes TL
            ON T.id = TL.track_id
            WHERE T.is_listed
                  AND T.upload_status = 'uploaded'
                  AND T.id IN (
                      SELECT TC.track_id
                      FROM track_categories TC
                      JOIN top_categories C
                      ON C.category_id = TC.category_id
                  )
            GROUP BY T.id
            ORDER BY
                COUNT(TL.user_id) FILTER (
                    WHERE TL.created_at > NOW() - INTERVAL '7 days'
                ) DESC,
                T.play_count DESC,
                T.id DESC
            LIMIT $2;"#,
            user_id,
            limit,
        )
        .fetch_all(&self.pool)
        .await
    }
}

#[derive(Debug, PartialEq)]
pub struct FullTrackData {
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
    pub is_visible: bool,
    pub is_banned: bool,
}

pub struct BasicTrackData {
    pub id: i64,
    pub title: String,
    pub thumbnail_id: Option<String>,
    pub duration_seconds: Option<i64>,
    pub play_count: i64,
    pub like_count: i64,
    pub is_liked: bool,
    pub upload_status: String,
    pub uploader_id: i64,
    pub is_visible: bool,
    pub is_banned: bool,
    pub created_at: time::OffsetDateTime,
}

macro_rules! basic_track_data {
    ($record:ident) => {
        $crate::database::tracks::BasicTrackData {
            id: $record.id,
            title: $record.title,
            thumbnail_id: $record.thumbnail_id,
            duration_seconds: $record.duration_seconds,
            play_count: $record.play_count,
            like_count: $record.like_count,
            is_liked: $record.is_liked,
            upload_status: $record.upload_status,
            uploader_id: $record.uploader_id,
            is_visible: $record.is_visible,
            is_banned: $record.is_banned,
            created_at: $record.created_at,
        }
    };
}

pub(crate) use basic_track_data;

pub struct TrackAssetsData {
    pub thumbnail_id: Option<String>,
    pub raw_audio_id: Option<String>,
}

pub struct CreateTrackData {
    pub title: String,
    pub description: Option<String>,
    pub categories_ids: Vec<i64>,
    pub is_visible: bool,
    pub uploader_id: i64,
}

pub struct UpdateTrackData {
    pub title: String,
    pub description: Option<String>,
    pub categories_ids: Vec<i64>,
    pub is_visible: bool,
}

pub struct LinkAudioData {
    pub audio_id: String,
    pub duration_seconds: i64,
}

pub struct ListeningHistoryData {
    pub history_id: i64,
    pub track: BasicTrackData,
}

pub struct TrackSearchData {
    pub ranking_id: i64,
    pub track: BasicTrackData,
}
