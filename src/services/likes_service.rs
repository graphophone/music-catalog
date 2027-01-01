use std::sync::Arc;

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, likes::LikesDb},
    message_queue::notifications::{NotificationMessage, NotificationsPublisher},
    proto::{
        GetUserLikedReq, LikeData, LikedPlaylistData, LikedPlaylistsPage, LikedTrackData,
        LikedTracksPage, TogglePlaylistLikeReq, ToggleTrackLikeReq, likes_server::Likes,
    },
    services::get_page_last_id,
};
use tonic::{Request, Response, Status, async_trait};

pub struct LikesService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
    notifications_publisher: Arc<NotificationsPublisher>,
}

impl LikesService {
    pub fn new(
        catalog_db: Arc<CatalogDb>,
        thumbnail_storage: Arc<AssetStorage>,
        notifications_publisher: Arc<NotificationsPublisher>,
    ) -> Self {
        LikesService {
            catalog_db,
            thumbnail_storage,
            notifications_publisher,
        }
    }
}

#[async_trait]
impl Likes for LikesService {
    async fn toggle_track_like(
        &self,
        req: Request<ToggleTrackLikeReq>,
    ) -> Result<Response<LikeData>, Status> {
        let req = req.into_inner();
        let like = self
            .catalog_db
            .toggle_track_like(req.user_id, req.track_id)
            .await
            .map_err(|e| Status::from_error(Box::new(e)))?;

        if like.is_liked {
            let res = self
                .notifications_publisher
                .send_notification(NotificationMessage {
                    recipient_id: like.uploader_id,
                    actor_id: req.user_id,
                    notification_type: "track_like".to_string(),
                    entity_id: req.track_id,
                })
                .await;
            if let Err(e) = res {
                tracing::error!("failed to send track like notification: {e}");
            }
        }

        Ok(Response::new(LikeData {
            is_liked: like.is_liked,
        }))
    }

    async fn get_user_liked_tracks(
        &self,
        req: Request<GetUserLikedReq>,
    ) -> Result<Response<LikedTracksPage>, Status> {
        let req = req.into_inner();
        let liked_tracks = self
            .catalog_db
            .get_user_liked_tracks(req.user_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get user liked tracks"))?;
        let last_id = get_page_last_id(
            liked_tracks.len(),
            req.limit,
            liked_tracks.last().map(|v| v.like_id),
        );

        Ok(Response::new(LikedTracksPage {
            tracks: liked_tracks
                .into_iter()
                .map(|v| LikedTrackData::from_db(v, &self.thumbnail_storage))
                .collect(),
            last_id,
        }))
    }

    async fn toggle_playlist_like(
        &self,
        req: Request<TogglePlaylistLikeReq>,
    ) -> Result<Response<LikeData>, Status> {
        let req = req.into_inner();

        let like = self
            .catalog_db
            .toggle_playlist_like(req.user_id, req.playlist_id)
            .await
            .map_err(|_| Status::internal("failed to toggle playlist like"))?;

        if like.is_liked {
            let res = self
                .notifications_publisher
                .send_notification(NotificationMessage {
                    recipient_id: like.uploader_id,
                    actor_id: req.user_id,
                    notification_type: "playlist_like".to_string(),
                    entity_id: req.playlist_id,
                })
                .await;
            if let Err(e) = res {
                tracing::error!("failed to send playlist like notification: {e}");
            }
        }

        Ok(Response::new(LikeData {
            is_liked: like.is_liked,
        }))
    }

    async fn get_user_liked_playlists(
        &self,
        req: Request<GetUserLikedReq>,
    ) -> Result<Response<LikedPlaylistsPage>, Status> {
        let req = req.into_inner();

        let liked_playlists = self
            .catalog_db
            .get_user_liked_playlists(req.user_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get user liked playlists"))?;
        let last_id = get_page_last_id(
            liked_playlists.len(),
            req.limit,
            liked_playlists.last().map(|v| v.like_id),
        );

        Ok(Response::new(LikedPlaylistsPage {
            last_id,
            playlists: liked_playlists
                .into_iter()
                .map(|v| LikedPlaylistData::from_db(v, &self.thumbnail_storage))
                .collect(),
        }))
    }
}
