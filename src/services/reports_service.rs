use std::sync::Arc;

use crate::{
    database::{CatalogDb, reports::ReportsDb},
    proto::{
        BanReasonData, CancelReportReq, CreateReportReq, Empty, GetBanReasonReq, GetReportsReq,
        GetUserReportsReq, ReportData, ReportDecisionReq, ReportsPage, reports_server::Reports,
    },
};
use tonic::{Request, Response, Status, async_trait};

pub struct ReportsService {
    catalog_db: Arc<CatalogDb>,
}

impl ReportsService {
    pub fn new(catalog_db: Arc<CatalogDb>) -> Self {
        ReportsService { catalog_db }
    }
}

#[async_trait]
impl Reports for ReportsService {
    async fn create_report(
        &self,
        req: Request<CreateReportReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .create_report(req.track_id, req.user_id, &req.category)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("track not found")),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                Err(Status::already_exists("track already reported"))
            }
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn cancel_report(
        &self,
        req: Request<CancelReportReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .cancel_report(req.report_id, req.user_id)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("pending report not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn get_user_reports(
        &self,
        req: Request<GetUserReportsReq>,
    ) -> Result<Response<ReportsPage>, Status> {
        let req = req.into_inner();
        let status = req.status.as_deref();

        let (reports, total_count) = tokio::try_join!(
            self.catalog_db
                .get_user_reports(req.user_id, status, req.page, req.limit),
            self.catalog_db.get_user_reports_count(req.user_id, status),
        )
        .map_err(|_| Status::internal("failed to get user reports"))?;

        Ok(Response::new(ReportsPage {
            total_count,
            reports: reports.into_iter().map(ReportData::from).collect(),
        }))
    }

    async fn get_ban_reason(
        &self,
        req: Request<GetBanReasonReq>,
    ) -> Result<Response<BanReasonData>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .get_ban_reason(req.track_id, req.user_id)
            .await
        {
            Ok(v) => Ok(Response::new(BanReasonData::from(v))),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("banned track not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn get_reports(
        &self,
        req: Request<GetReportsReq>,
    ) -> Result<Response<ReportsPage>, Status> {
        let req = req.into_inner();
        let status = req.status.as_deref();
        let search_token = req.search_token.as_deref();

        let (reports, total_count) = tokio::try_join!(
            self.catalog_db
                .get_reports(status, search_token, req.page, req.limit),
            self.catalog_db.get_reports_count(status, search_token),
        )
        .map_err(|_| Status::internal("failed to get reports"))?;

        Ok(Response::new(ReportsPage {
            total_count,
            reports: reports.into_iter().map(ReportData::from).collect(),
        }))
    }

    async fn approve_report(
        &self,
        req: Request<ReportDecisionReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .approve_report(req.report_id, &req.admin_email, &req.reason)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("pending report not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn dismiss_report(
        &self,
        req: Request<ReportDecisionReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .dismiss_report(req.report_id, &req.admin_email, &req.reason)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("pending report not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }
}
