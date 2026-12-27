use std::sync::Arc;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::get,
};

use crate::database::{CatalogDb, tracks::TracksDb};

const FORWARDED_URI_HEADER: &str = "X-Forwarded-Uri";
const USER_ID_HEADER: &str = "X-User-Id";

fn extract_track_id(headers: &HeaderMap) -> Option<i64> {
    let uri = headers.get(FORWARDED_URI_HEADER)?.to_str().ok()?;
    uri.split('/').nth(2)?.parse().ok()
}

fn extract_user_id(headers: &HeaderMap) -> Option<i64> {
    headers.get(USER_ID_HEADER)?.to_str().ok()?.parse().ok()
}

async fn can_listen(State(catalog_db): State<Arc<CatalogDb>>, headers: HeaderMap) -> StatusCode {
    let track_id = match extract_track_id(&headers) {
        Some(v) => v,
        None => return StatusCode::FORBIDDEN,
    };

    match catalog_db
        .check_can_listen(track_id, extract_user_id(&headers))
        .await
    {
        Ok(_) => StatusCode::OK,
        Err(sqlx::Error::RowNotFound) => StatusCode::FORBIDDEN,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub fn create_router(catalog_db: Arc<CatalogDb>) -> Router {
    Router::new()
        .route("/can-listen", get(can_listen))
        .with_state(catalog_db)
}
