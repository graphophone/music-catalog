use std::sync::Arc;

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, likes::LikesDb},
    proto::{
        BasicTrackData, GetUserLikedTracksReq, LikedTrackPage, ToggleTrackLikeReq, TrackLikeData,
        likes_server::Likes,
    },
};
use tonic::{Request, Response, Status, async_trait};

pub struct LikesService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
}

impl LikesService {
    pub fn new(catalog_db: Arc<CatalogDb>, thumbnail_storage: Arc<AssetStorage>) -> Self {
        LikesService {
            catalog_db,
            thumbnail_storage,
        }
    }
}

#[async_trait]
impl Likes for LikesService {
    async fn toggle_track_like(
        &self,
        req: Request<ToggleTrackLikeReq>,
    ) -> Result<Response<TrackLikeData>, Status> {
        let req = req.into_inner();
        match self
            .catalog_db
            .toggle_track_like(req.user_id, req.track_id)
            .await
        {
            Ok(is_liked) => Ok(Response::new(TrackLikeData { is_liked })),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn get_user_liked_tracks(
        &self,
        req: Request<GetUserLikedTracksReq>,
    ) -> Result<Response<LikedTrackPage>, Status> {
        let req = req.into_inner();
        let liked_tracks = self.catalog_db.get_user_liked_tracks(
            req.user_id,
            req.page_number,
            req.page_size,
            req.requester_id,
        );
        let total_count = self.catalog_db.get_user_liked_tracks_count(req.user_id);

        let (liked_tracks, total_count) = match tokio::try_join!(liked_tracks, total_count) {
            Ok(v) => v,
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(LikedTrackPage {
            tracks: liked_tracks
                .into_iter()
                .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
                .collect(),
            total_count,
        }))
    }
}
