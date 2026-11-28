use std::sync::Arc;

use crate::asset_storage::AssetStorage;
use crate::audio_processing_queue::AudioProcessingQueue;
use crate::database;
use crate::database::CatalogDb;
use crate::database::music::MusicDb;
use crate::proto::music_server::Music;
use crate::proto::*;
use tonic::{Request, Response, Status};

const ALLOWED_AUDIO_TYPES: [&'static str; 3] = ["audio/mpeg", "audio/wav", "audio/flac"];

pub struct MusicService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
    raw_audio_storage: Arc<AssetStorage>,
    hls_storage: Arc<AssetStorage>,
    audio_processing_queue: Arc<AudioProcessingQueue>,
}

impl MusicService {
    pub async fn build(
        music_db: Arc<CatalogDb>,
        thumbnail_storage: Arc<AssetStorage>,
        raw_audio_storage: Arc<AssetStorage>,
        hls_storage: Arc<AssetStorage>,
        audio_processing_queue: Arc<AudioProcessingQueue>,
    ) -> anyhow::Result<MusicService> {
        Ok(MusicService {
            catalog_db: music_db,
            thumbnail_storage,
            raw_audio_storage,
            hls_storage,
            audio_processing_queue,
        })
    }
}

#[tonic::async_trait]
impl Music for MusicService {
    async fn get_full_music(
        &self,
        req: Request<GetFullMusicReq>,
    ) -> Result<Response<FullMusicData>, Status> {
        let req = req.into_inner();

        let music = match self
            .catalog_db
            .get_full_music(req.music_id, req.requester_id)
            .await
        {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("music not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(FullMusicData::from_db(
            music,
            &self.thumbnail_storage,
        )))
    }

    async fn create_music(
        &self,
        req: Request<CreateMusicReq>,
    ) -> Result<Response<MusicId>, Status> {
        let req = req.into_inner();

        let data = database::music::CreateMusicData {
            title: req.title,
            description: req.description,
            uploader_id: req.uploader_id,
            categories_ids: req.categories_ids,
        };

        match self.catalog_db.create_music(&data).await {
            Ok(music_id) => Ok(Response::new(MusicId { music_id })),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn update_music(&self, req: Request<UpdateMusicReq>) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        let data = database::music::UpdateMusicData {
            title: req.title,
            description: req.description,
            categories_ids: req.categories_ids,
        };

        match self.catalog_db.update_music(req.music_id, &data).await {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("music not found")),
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
            .get_upload_url(&req.mime_type)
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

        let old_thumbnail_id = self
            .catalog_db
            .update_thumbnail(req.music_id, Some(req.asset_id))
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
            .update_thumbnail(req.music_id, None)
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

    async fn delete_music(&self, req: Request<MusicId>) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        let assets = match self.catalog_db.delete_music(req.music_id).await {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("music not found")),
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
                    .remove_objects_with_prefix(format!("{}/", req.music_id))
                    .await;
            });
        };

        Ok(Response::new(Empty {}))
    }

    async fn request_music_play(
        &self,
        req: Request<MusicId>,
    ) -> Result<Response<MusicPlayData>, Status> {
        let req = req.into_inner();

        let hls_id = match self.catalog_db.register_play(req.music_id).await {
            Ok(v) => v,
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("music not found")),
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(MusicPlayData {
            hls_master_url: self.hls_storage.prepare_asset_url(&hls_id),
        }))
    }

    async fn upload_music_audio(
        &self,
        req: Request<UploadAssetReq>,
    ) -> Result<Response<UploadAssetData>, Status> {
        let req = req.into_inner();

        if !ALLOWED_AUDIO_TYPES.contains(&req.mime_type.as_ref()) {
            return Err(Status::invalid_argument("Invalid file type"));
        }

        let (upload_url, id) = self
            .raw_audio_storage
            .get_upload_url(&req.mime_type)
            .await
            .map_err(|_| Status::internal("failed to upload thumbnail"))?;

        Ok(Response::new(UploadAssetData {
            upload_url,
            asset_id: id,
        }))
    }

    async fn notify_upload_music_audio(
        &self,
        req: Request<NotifyUploadAssetReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .update_raw_audio(req.music_id, &req.asset_id)
            .await
            .map_err(|_| Status::internal("failed to set raw audio"))?;

        let res = self
            .audio_processing_queue
            .send_audio_processing_request(req.music_id, &req.asset_id)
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
                .update_upload_status(req.music_id, "upload_failed")
                .await;
            return Err(e);
        }

        Ok(Response::new(Empty {}))
    }

    async fn check_owner(
        &self,
        req: Request<CheckMusicOwnerReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self.catalog_db.check_owner(req.music_id, req.user_id).await {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(_) => Err(Status::unauthenticated("not authenticated")),
        }
    }

    async fn get_user_music(
        &self,
        req: Request<GetUserMusicReq>,
    ) -> Result<Response<BasicMusicPage>, Status> {
        let req = req.into_inner();

        let (music, total_pages) = match self
            .catalog_db
            .get_user_music(req.user_id, req.page_number, req.requester_id)
            .await
        {
            Ok(v) => v,
            Err(_) => return Err(Status::internal("failed to get user music")),
        };

        Ok(Response::new(BasicMusicPage {
            music: music
                .into_iter()
                .map(|v| BasicMusicData::from_db(v, &self.thumbnail_storage))
                .collect(),
            total_pages,
        }))
    }

    async fn get_basic_music(
        &self,
        req: Request<GetBasicMusicReq>,
    ) -> Result<Response<BasicMusicListData>, Status> {
        let req = req.into_inner();

        let music = self
            .catalog_db
            .get_basic_music(&req.music_ids, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get music"))?
            .into_iter()
            .map(|v| BasicMusicData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicMusicListData { music }))
    }
}
