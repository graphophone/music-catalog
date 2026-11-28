use std::sync::Arc;

use tonic::{Request, Response, Status, async_trait};

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, playlists::PlaylistsDb},
    services::playlists_service::playlists::{
        CheckUploaderReq, CreatePlaylistReq, Empty, MusicPage, PlaylistEntry, PlaylistId,
        PlaylistMusicEntry, PlaylistMusicReq, PlaylistsPage, TogglePlaylistMusicReq,
        UpdatePlaylistReq, UserPlaylistsReq, playlists_server::Playlists,
    },
};

pub mod playlists {
    tonic::include_proto!("playlists");
}

pub struct PlaylistsService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
}

impl PlaylistsService {
    pub fn new(catalog_db: Arc<CatalogDb>, thumbnail_storage: Arc<AssetStorage>) -> Self {
        PlaylistsService {
            catalog_db,
            thumbnail_storage,
        }
    }
}

#[async_trait]
impl Playlists for PlaylistsService {
    async fn create_playlist(
        &self,
        req: Request<CreatePlaylistReq>,
    ) -> Result<Response<PlaylistId>, Status> {
        let req = req.into_inner();

        let id = self
            .catalog_db
            .create_playlist(&req.name, req.uploader_id)
            .await
            .map_err(|_| Status::internal("failed to create playlist"))?;

        Ok(Response::new(PlaylistId { playlist_id: id }))
    }

    async fn get_playlist(
        &self,
        req: Request<PlaylistId>,
    ) -> Result<Response<PlaylistEntry>, Status> {
        let req = req.into_inner();

        let playlist = self
            .catalog_db
            .get_playlist(req.playlist_id)
            .await
            .map_err(|_| Status::internal("failed to get playlist"))?;

        Ok(Response::new(PlaylistEntry {
            id: playlist.id,
            name: playlist.name,
            uploader_id: playlist.uploader_id,
            thumbnail_id: playlist
                .thumbnail_id
                .map(|v| self.thumbnail_storage.prepare_asset_id(&v)),
        }))
    }

    async fn remove_playlist(&self, req: Request<PlaylistId>) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .remove_playlist(req.playlist_id)
            .await
            .map_err(|_| Status::internal("failed to remove_playlist"))?;

        Ok(Response::new(Empty {}))
    }

    async fn check_uploader(
        &self,
        req: Request<CheckUploaderReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .check_uploader(req.playlist_id, req.uploader_id)
            .await
            .map_err(|_| Status::unauthenticated("not uploader"))?;

        Ok(Response::new(Empty {}))
    }

    async fn update_playlist(
        &self,
        req: Request<UpdatePlaylistReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .update_playlist(req.playlist_id, &req.new_name)
            .await
            .map_err(|_| Status::internal("failed to update playlist"))?;

        Ok(Response::new(Empty {}))
    }

    async fn get_playlists_for_user(
        &self,
        req: Request<UserPlaylistsReq>,
    ) -> Result<Response<PlaylistsPage>, Status> {
        let req = req.into_inner();

        let res = self
            .catalog_db
            .get_playlists_for_user(req.uploader_id, req.last_id)
            .await
            .map_err(|_| Status::internal("failed to get playlists for user"))?;

        Ok(Response::new(PlaylistsPage {
            playlist_entries: res
                .into_iter()
                .map(|v| PlaylistEntry {
                    id: v.id,
                    name: v.name,
                    uploader_id: v.uploader_id,
                    thumbnail_id: v
                        .thumbnail_id
                        .map(|t| self.thumbnail_storage.prepare_asset_id(&t)),
                })
                .collect(),
        }))
    }

    async fn get_playlist_music(
        &self,
        req: Request<PlaylistMusicReq>,
    ) -> Result<Response<MusicPage>, Status> {
        let req = req.into_inner();

        let entries = self
            .catalog_db
            .get_playlist_music(req.playlist_id, req.last_id, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get playlist music"))?;

        Ok(Response::new(MusicPage {
            music_entries: entries
                .into_iter()
                .map(|v| PlaylistMusicEntry {
                    playlist_music_id: v.playlist_music_id,
                    music_id: v.music_id,
                    title: v.title,
                    thumbnail_id: v
                        .thumbnail_id
                        .map(|t| self.thumbnail_storage.prepare_asset_id(&t)),
                    duration_seconds: v.duration_seconds,
                    play_count: v.play_count,
                    like_count: v.like_count,
                    is_liked: v.is_liked,
                    upload_status: v.upload_status,
                    uploader_id: v.uploader_id,
                })
                .collect(),
        }))
    }

    async fn toggle_playlist_music(
        &self,
        req: Request<TogglePlaylistMusicReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        self.catalog_db
            .toggle_playlist_music(req.playlist_id, req.music_id)
            .await
            .map_err(|_| Status::internal("failed to toggle playlist music"))?;

        Ok(Response::new(Empty {}))
    }
}
