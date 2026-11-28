use std::sync::Arc;

use tonic::{Request, Response, Status};

use crate::{
    asset_storage::AssetStorage,
    database::{
        CatalogDb,
        tracks::{LinkAudioData, TracksDb},
    },
    proto::{
        Empty, NotifyAudioProcessingFinishedReq, TrackId, audio_processing_server::AudioProcessing,
    },
};

pub struct AudioProcessingService {
    catalog_db: Arc<CatalogDb>,
    raw_audio_storage: Arc<AssetStorage>,
}

impl AudioProcessingService {
    pub fn new(catalog_db: Arc<CatalogDb>, raw_audio_storage: Arc<AssetStorage>) -> Self {
        AudioProcessingService {
            catalog_db,
            raw_audio_storage,
        }
    }
}

#[tonic::async_trait]
impl AudioProcessing for AudioProcessingService {
    async fn notify_audio_processing_failed(
        &self,
        req: Request<TrackId>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .update_upload_status(req.track_id, "upload_failed")
            .await
            .map_err(|_| Status::internal("fail"))?;

        Ok(Response::new(Empty {}))
    }

    async fn notify_audio_processing_started(
        &self,
        req: Request<TrackId>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .update_upload_status(req.track_id, "processing_started")
            .await
            .map_err(|_| Status::internal("fail"))?;

        Ok(Response::new(Empty {}))
    }

    async fn notify_audio_processing_finished(
        &self,
        req: Request<NotifyAudioProcessingFinishedReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        let raw_audio_id = self
            .catalog_db
            .link_track_audio(
                req.track_id,
                &LinkAudioData {
                    audio_id: req.hls_id,
                    duration_seconds: req.duration_seconds,
                },
            )
            .await
            .map_err(|_| Status::internal("failed to link audio"))?;

        if let Some(raw_audio_id) = raw_audio_id {
            let _ = self.raw_audio_storage.remove_asset(&raw_audio_id).await;
        }

        Ok(Response::new(Empty {}))
    }
}
