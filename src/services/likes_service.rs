use std::sync::Arc;

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, likes::LikesDb},
    proto::{
        BasicMusicData, GetUserLikedMusicReq, LikedMusicPage, MusicLikeData, ToggleMusicLikeReq,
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
    async fn toggle_music_like(
        &self,
        req: Request<ToggleMusicLikeReq>,
    ) -> Result<Response<MusicLikeData>, Status> {
        let req = req.into_inner();
        match self
            .catalog_db
            .toggle_music_like(req.user_id, req.music_id)
            .await
        {
            Ok(is_liked) => Ok(Response::new(MusicLikeData { is_liked })),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn get_user_liked_music(
        &self,
        req: Request<GetUserLikedMusicReq>,
    ) -> Result<Response<LikedMusicPage>, Status> {
        let req = req.into_inner();
        let liked_music = self.catalog_db.get_user_liked_music(
            req.user_id,
            req.page_number,
            req.page_size,
            req.requester_id,
        );
        let total_count = self.catalog_db.get_user_liked_music_count(req.user_id);

        let (liked_music, total_count) = match tokio::try_join!(liked_music, total_count) {
            Ok(v) => v,
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };

        Ok(Response::new(LikedMusicPage {
            music: liked_music
                .into_iter()
                .map(|v| BasicMusicData::from_db(v, &self.thumbnail_storage))
                .collect(),
            total_count,
        }))
    }
}
