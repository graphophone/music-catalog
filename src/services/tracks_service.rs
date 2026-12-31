use std::sync::Arc;

use crate::asset_storage::AssetStorage;
use crate::database;
use crate::database::CatalogDb;
use crate::database::tracks::TracksDb;
use crate::message_queue::{DeletionMessage, DeletionsPublisher, ProcessingRequestsPublisher};
use crate::proto::tracks_server::Tracks;
use crate::proto::*;
use crate::services::get_page_last_id;
use tonic::{Request, Response, Status};

const ALLOWED_AUDIO_TYPES: [&'static str; 3] = ["audio/mpeg", "audio/wav", "audio/flac"];

fn check_upload_owner(image_id: &str, user_id: i64) -> Result<(), Status> {
    let owner_id = image_id.split("/").next().map(|v| v.parse::<i64>());
    let owner_id = match owner_id {
        Some(v) => {
            if let Ok(id) = v {
                id
            } else {
                return Err(Status::invalid_argument("invalid arg"));
            }
        }
        None => return Err(Status::invalid_argument("invalid arg")),
    };
    if user_id != owner_id {
        return Err(Status::unauthenticated("not owner"));
    }
    Ok(())
}

pub struct TracksService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
    raw_audio_storage: Arc<AssetStorage>,
    hls_storage: Arc<AssetStorage>,
    processing_requests_publisher: Arc<ProcessingRequestsPublisher>,
    deletions_publisher: Arc<DeletionsPublisher>,
}

impl TracksService {
    pub async fn build(
        catalog_db: Arc<CatalogDb>,
        thumbnail_storage: Arc<AssetStorage>,
        raw_audio_storage: Arc<AssetStorage>,
        hls_storage: Arc<AssetStorage>,
        processing_requests_publisher: Arc<ProcessingRequestsPublisher>,
        deletions_publisher: Arc<DeletionsPublisher>,
    ) -> anyhow::Result<TracksService> {
        Ok(TracksService {
            catalog_db,
            thumbnail_storage,
            raw_audio_storage,
            hls_storage,
            processing_requests_publisher,
            deletions_publisher,
        })
    }
}

#[tonic::async_trait]
impl Tracks for TracksService {
    async fn get_full_track(
        &self,
        req: Request<GetFullTrackReq>,
    ) -> Result<Response<FullTrackData>, Status> {
        let req = req.into_inner();

        let track = match self
            .catalog_db
            .get_full_track(req.track_id, req.requester_id)
            .await
        {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("track not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(FullTrackData::from_db(
            track,
            &self.thumbnail_storage,
        )))
    }

    async fn create_track(
        &self,
        req: Request<CreateTrackReq>,
    ) -> Result<Response<TrackId>, Status> {
        let req = req.into_inner();

        let data = database::tracks::CreateTrackData {
            title: req.title,
            description: req.description,
            uploader_id: req.uploader_id,
            is_visible: req.is_visible,
            categories_ids: req.categories_ids,
        };

        match self.catalog_db.create_track(&data).await {
            Ok(track_id) => Ok(Response::new(TrackId { track_id })),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn update_track(&self, req: Request<UpdateTrackReq>) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        let data = database::tracks::UpdateTrackData {
            title: req.title,
            description: req.description,
            categories_ids: req.categories_ids,
            is_visible: req.is_visible,
        };

        match self.catalog_db.update_track(req.track_id, &data).await {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("track not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn upload_thumbnail(
        &self,
        req: Request<UploadAssetReq>,
    ) -> Result<Response<UploadAssetData>, Status> {
        let req = req.into_inner();

        let (upload_url, id) = self
            .thumbnail_storage
            .get_upload_url(&req.mime_type, req.user_id)
            .await
            .map_err(|_| Status::internal("failed to upload thumbnail"))?;

        Ok(Response::new(UploadAssetData {
            upload_url,
            asset_id: id,
        }))
    }

    async fn notify_upload_thumbnail(
        &self,
        req: Request<NotifyUploadAssetReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();
        check_upload_owner(&req.asset_id, req.user_id)?;

        let old_thumbnail_id = self
            .catalog_db
            .update_thumbnail(req.track_id, Some(req.asset_id))
            .await
            .map_err(|e| Status::from_error(Box::new(e)))?;

        if let Some(old_thumbnail_id) = old_thumbnail_id {
            let thumbnail_storage = Arc::clone(&self.thumbnail_storage);
            tokio::spawn(async move {
                let old_id = old_thumbnail_id;
                let _ = thumbnail_storage.remove_asset(&old_id).await;
            });
        }

        Ok(Response::new(Empty {}))
    }

    async fn remove_thumbnail(
        &self,
        req: Request<RemoveThumbnailReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        let old_thumbnail_id = self
            .catalog_db
            .update_thumbnail(req.track_id, None)
            .await
            .map_err(|e| Status::from_error(Box::new(e)))?;

        if let Some(old_thumbnail_id) = old_thumbnail_id {
            let thumbnail_storage = Arc::clone(&self.thumbnail_storage);
            tokio::spawn(async move {
                let old_id = old_thumbnail_id;
                let _ = thumbnail_storage.remove_asset(&old_id).await;
            });
        }

        Ok(Response::new(Empty {}))
    }

    async fn delete_track(&self, req: Request<TrackId>) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self.catalog_db.check_can_delete(req.track_id).await {
            Ok(_) => (),
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("track not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        }

        self.deletions_publisher
            .send_deletion(DeletionMessage::Tracks(vec![req.track_id]))
            .await
            .map_err(|_| Status::internal("failed to send track deletion"))?;

        let assets = match self.catalog_db.delete_track(req.track_id).await {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("track not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        if let Some(thumbnail_id) = assets.thumbnail_id {
            let thumbnail_storage = Arc::clone(&self.thumbnail_storage);
            tokio::spawn(async move {
                let thumbnail_id = thumbnail_id;
                let _ = thumbnail_storage.remove_asset(&thumbnail_id).await;
            });
        }

        if let Some(raw_audio_id) = assets.raw_audio_id {
            let raw_audio_storage = Arc::clone(&self.raw_audio_storage);
            tokio::spawn(async move {
                let raw_audio_id = raw_audio_id;
                let _ = raw_audio_storage.remove_asset(&raw_audio_id).await;
            });
        }

        if let Some(_) = assets.audio_id {
            let hls_storage = Arc::clone(&self.hls_storage);
            tokio::spawn(async move {
                let _ = hls_storage
                    .remove_objects_with_prefix(format!("{}/", req.track_id))
                    .await;
            });
        };

        Ok(Response::new(Empty {}))
    }

    async fn request_track_play(
        &self,
        req: Request<TrackPlayReq>,
    ) -> Result<Response<TrackPlayData>, Status> {
        let req = req.into_inner();

        let hls_id = match self
            .catalog_db
            .register_play(req.track_id, req.requester_id)
            .await
        {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("track not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(TrackPlayData {
            hls_master_url: self.hls_storage.prepare_asset_url(&hls_id),
        }))
    }

    async fn upload_track_audio(
        &self,
        req: Request<UploadAssetReq>,
    ) -> Result<Response<UploadAssetData>, Status> {
        let req = req.into_inner();

        if !ALLOWED_AUDIO_TYPES.contains(&req.mime_type.as_ref()) {
            return Err(Status::invalid_argument("Invalid file type"));
        }

        let (upload_url, id) = self
            .raw_audio_storage
            .get_upload_url(&req.mime_type, req.user_id)
            .await
            .map_err(|_| Status::internal("failed to get audio upload url"))?;

        Ok(Response::new(UploadAssetData {
            upload_url,
            asset_id: id,
        }))
    }

    async fn notify_upload_track_audio(
        &self,
        req: Request<NotifyUploadAssetReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();
        check_upload_owner(&req.asset_id, req.user_id)?;

        self.catalog_db
            .update_raw_audio(req.track_id, &req.asset_id)
            .await
            .map_err(|_| Status::internal("failed to set raw audio"))?;

        let res = self
            .processing_requests_publisher
            .send_audio_processing_request(req.track_id, &req.asset_id)
            .await
            .map_err(|e| {
                Status::internal(format!(
                    "failed to send audio processing request: {}",
                    e.to_string()
                ))
            });

        if let Err(e) = res {
            let _ = self
                .catalog_db
                .update_upload_status(req.track_id, "upload_failed")
                .await;
            return Err(e);
        }

        Ok(Response::new(Empty {}))
    }

    async fn check_owner(
        &self,
        req: Request<CheckTrackOwnerReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self.catalog_db.check_owner(req.track_id, req.user_id).await {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(_) => Err(Status::unauthenticated("not authenticated")),
        }
    }

    async fn get_user_tracks(
        &self,
        req: Request<GetUserTracksReq>,
    ) -> Result<Response<BasicTrackPage>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_user_tracks(req.user_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get user tracks"))?;
        let last_id = get_page_last_id(tracks.len(), req.limit, tracks.last().map(|v| v.id));

        Ok(Response::new(BasicTrackPage {
            tracks: tracks
                .into_iter()
                .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
                .collect(),
            last_id,
        }))
    }

    async fn get_basic_tracks(
        &self,
        req: Request<GetBasicTracksReq>,
    ) -> Result<Response<BasicTracksData>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_basic_tracks(&req.track_ids, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get tracks"))?
            .into_iter()
            .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTracksData { tracks }))
    }

    async fn get_listening_history(
        &self,
        req: Request<GetListeningHistoryReq>,
    ) -> Result<Response<BasicTrackPage>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_listening_history(req.user_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get listening history"))?;
        let last_id =
            get_page_last_id(tracks.len(), req.limit, tracks.last().map(|v| v.history_id));

        let tracks = tracks
            .into_iter()
            .map(|v| BasicTrackData::from_db(v.track, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTrackPage { last_id, tracks }))
    }

    async fn search_tracks(
        &self,
        req: Request<SearchReq>,
    ) -> Result<Response<BasicTrackPage>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .search_tracks(&req.search_token, req.limit, req.last_id, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to search tracks"))?;

        let last_id =
            get_page_last_id(tracks.len(), req.limit, tracks.last().map(|v| v.ranking_id));
        let tracks = tracks
            .into_iter()
            .map(|item| BasicTrackData::from_db(item.track, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTrackPage { last_id, tracks }))
    }

    async fn clear_listening_history(
        &self,
        req: Request<ClearListeningHistoryReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .clear_listening_history(req.user_id)
            .await
            .map_err(|_| Status::internal("failed to clear listening history"))?;

        Ok(Response::new(Empty {}))
    }

    async fn get_recent_tracks(
        &self,
        req: Request<RecentActionsReq>,
    ) -> Result<Response<BasicTrackPage>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_recent_tracks(&req.user_ids, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get recent tracks"))?;
        let last_id = get_page_last_id(tracks.len(), req.limit, tracks.last().map(|v| v.id));
        let tracks = tracks
            .into_iter()
            .map(|item| BasicTrackData::from_db(item, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTrackPage { last_id, tracks }))
    }

    async fn get_trending_tracks(
        &self,
        req: Request<TrendingReq>,
    ) -> Result<Response<BasicTracksData>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_trending_tracks(req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get trending tracks"))?
            .into_iter()
            .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTracksData { tracks }))
    }

    async fn get_recommended_tracks(
        &self,
        req: Request<GetRecommendedTracksReq>,
    ) -> Result<Response<BasicTracksData>, Status> {
        let req = req.into_inner();

        let tracks = self
            .catalog_db
            .get_recommended_tracks(req.user_id, req.limit)
            .await
            .map_err(|_| Status::internal("failed to get recommended tracks"))?
            .into_iter()
            .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicTracksData { tracks }))
    }
}
