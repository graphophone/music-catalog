use sqlx::types::time::OffsetDateTime;

use crate::database::CatalogDb;

pub trait ReportsDb {
    async fn create_report(&self, track_id: i64, user_id: i64, category: &str) -> sqlx::Result<()>;
    async fn cancel_report(&self, report_id: i64, user_id: i64) -> sqlx::Result<()>;
    async fn dismiss_report(
        &self,
        report_id: i64,
        admin_email: &str,
        reason: &str,
    ) -> sqlx::Result<()>;
    async fn approve_report(
        &self,
        report_id: i64,
        admin_email: &str,
        reason: &str,
    ) -> sqlx::Result<()>;
    async fn get_ban_reason(&self, track_id: i64, user_id: i64) -> sqlx::Result<BanReasonData>;
    async fn get_user_reports(
        &self,
        user_id: i64,
        status: Option<&str>,
        page: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<ReportData>>;
    async fn get_user_reports_count(&self, user_id: i64, status: Option<&str>)
    -> sqlx::Result<i64>;
    async fn get_reports(
        &self,
        status: Option<&str>,
        search_token: Option<&str>,
        page: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<ReportData>>;
    async fn get_reports_count(
        &self,
        status: Option<&str>,
        search_token: Option<&str>,
    ) -> sqlx::Result<i64>;
}

impl ReportsDb for CatalogDb {
    async fn create_report(&self, track_id: i64, user_id: i64, category: &str) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            INSERT INTO reports (track_id, reported_by, category)
            SELECT id, $2, $3
            FROM tracks
            WHERE id = $1
                  AND uploader_id != $2
                  AND is_listed
                  AND upload_status = 'uploaded';",
            track_id,
            user_id,
            category,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn cancel_report(&self, report_id: i64, user_id: i64) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            UPDATE reports
            SET cancelled_at = NOW()
            WHERE id IN (
                SELECT id
                FROM reports_with_status
                WHERE id = $1
                      AND reported_by = $2
                      AND status = 'pending'
            );",
            report_id,
            user_id,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn dismiss_report(
        &self,
        report_id: i64,
        admin_email: &str,
        reason: &str,
    ) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            INSERT INTO report_decisions (report_id, admin_email, decision, reason)
            SELECT id, $2, 'dismissed', $3
            FROM reports_with_status
            WHERE id = $1 AND status = 'pending';",
            report_id,
            admin_email,
            reason,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn approve_report(
        &self,
        report_id: i64,
        admin_email: &str,
        reason: &str,
    ) -> sqlx::Result<()> {
        let res = sqlx::query!(
            r"
            WITH reported_track AS (
                SELECT track_id
                FROM reports_with_status
                WHERE id = $1 AND status = 'pending'
            ), inserted AS (
                INSERT INTO report_decisions (report_id, admin_email, decision, reason)
                SELECT R.id, $2, 'approved', $3
                FROM reports_with_status R
                JOIN reported_track RT
                ON R.track_id = RT.track_id
                WHERE R.status = 'pending'
            )
            UPDATE tracks
            SET banned_by_report_id = COALESCE(banned_by_report_id, $1)
            WHERE id IN (SELECT track_id FROM reported_track);",
            report_id,
            admin_email,
            reason,
        )
        .execute(&self.pool)
        .await?;

        if res.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }

        Ok(())
    }

    async fn get_ban_reason(&self, track_id: i64, user_id: i64) -> sqlx::Result<BanReasonData> {
        sqlx::query_as!(
            BanReasonData,
            r#"
            SELECT
                R.category "category!",
                R.reason "reason!"
            FROM tracks T
            JOIN reports_with_status R
            ON R.id = T.banned_by_report_id
            WHERE T.id = $1 AND T.uploader_id = $2;"#,
            track_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_user_reports(
        &self,
        user_id: i64,
        status: Option<&str>,
        page: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<ReportData>> {
        sqlx::query_as!(
            ReportData,
            r#"
            SELECT
                R.id "report_id!",
                R.track_id "track_id!",
                T.title track_title,
                R.category "category!",
                R.status "status!",
                NULL admin_email,
                CASE WHEN R.status = 'dismissed' THEN R.reason END reason,
                CASE WHEN R.status = 'dismissed' THEN R.decided_at END decided_at,
                R.created_at "created_at!"
            FROM reports_with_status R
            JOIN tracks T
            ON T.id = R.track_id
            WHERE R.reported_by = $1
                  AND T.is_visible
                  AND ($2::text IS NULL OR R.status = $2)
            ORDER BY R.id DESC
            LIMIT $3
            OFFSET $4;"#,
            user_id,
            status,
            limit,
            (page - 1) * limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_user_reports_count(
        &self,
        user_id: i64,
        status: Option<&str>,
    ) -> sqlx::Result<i64> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) "reports_count!"
            FROM reports_with_status R
            JOIN tracks T
            ON T.id = R.track_id
            WHERE R.reported_by = $1
                  AND T.is_visible
                  AND ($2::text IS NULL OR R.status = $2);"#,
            user_id,
            status,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn get_reports(
        &self,
        status: Option<&str>,
        search_token: Option<&str>,
        page: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<ReportData>> {
        sqlx::query_as!(
            ReportData,
            r#"
            SELECT
                R.id "report_id!",
                R.track_id "track_id!",
                T.title track_title,
                R.category "category!",
                R.status "status!",
                R.admin_email,
                R.reason,
                R.decided_at,
                R.created_at "created_at!"
            FROM reports_with_status R
            JOIN tracks T
            ON T.id = R.track_id
            WHERE R.status != 'cancelled'
                  AND ($1::text IS NULL OR R.status = $1)
                  AND ($2::text IS NULL OR T.title ILIKE CONCAT('%', $2::text, '%'))
            ORDER BY R.id DESC
            LIMIT $3
            OFFSET $4;"#,
            status,
            search_token,
            limit,
            (page - 1) * limit,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get_reports_count(
        &self,
        status: Option<&str>,
        search_token: Option<&str>,
    ) -> sqlx::Result<i64> {
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) "reports_count!"
            FROM reports_with_status R
            JOIN tracks T
            ON T.id = R.track_id
            WHERE R.status != 'cancelled'
                  AND ($1::text IS NULL OR R.status = $1)
                  AND ($2::text IS NULL OR T.title ILIKE CONCAT('%', $2::text, '%'));"#,
            status,
            search_token,
        )
        .fetch_one(&self.pool)
        .await
    }
}

pub struct BanReasonData {
    pub category: String,
    pub reason: String,
}

pub struct ReportData {
    pub report_id: i64,
    pub track_id: i64,
    pub track_title: String,
    pub category: String,
    pub status: String,
    pub admin_email: Option<String>,
    pub reason: Option<String>,
    pub decided_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}
