use std::sync::Arc;

use tonic::{Request, Response, Status, async_trait};

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, playlists::PlaylistsDb},
    message_queue::deletions::{DeletionMessage, DeletionsPublisher},
    proto::{
        BasicPlaylistData, BasicPlaylistPage, BasicPlaylistsData, BasicTrackData,
        CreatePlaylistReq, DeletePlaylistReq, Empty, GetBasicPlaylistsReq, GetPlaylistReq,
        GetPlaylistTracksReq, GetUserPlaylistsReq, PlaylistForTrackData, PlaylistId,
        PlaylistMembershipData, PlaylistPlayReq, PlaylistTrackPage, PlaylistsForTrackPage,
        PlaylistsForTrackReq, RecentActionsReq, SearchReq, TogglePlaylistTrackReq, TrendingReq,
        UpdatePlaylistReq, playlists_server::Playlists,
    },
    services::get_page_last_id,
};

pub struct PlaylistsService {
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
    deletions_publisher: Arc<DeletionsPublisher>,
}

impl PlaylistsService {
    pub fn new(
        catalog_db: Arc<CatalogDb>,
        thumbnail_storage: Arc<AssetStorage>,
        deletions_publisher: Arc<DeletionsPublisher>,
    ) -> Self {
        PlaylistsService {
            catalog_db,
            thumbnail_storage,
            deletions_publisher,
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

        let playlist_id = self
            .catalog_db
            .create_playlist(&req.name, req.is_visible, req.uploader_id)
            .await
            .map_err(|_| Status::internal("failed to create playlist"))?;

        Ok(Response::new(PlaylistId { playlist_id }))
    }

    async fn get_basic_playlist(
        &self,
        req: Request<GetPlaylistReq>,
    ) -> Result<Response<BasicPlaylistData>, Status> {
        let req = req.into_inner();

        let playlist = self
            .catalog_db
            .get_basic_playlist(req.playlist_id, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get playlist"))?;

        Ok(Response::new(BasicPlaylistData::from_db(
            playlist,
            &self.thumbnail_storage,
        )))
    }

    async fn get_basic_playlists(
        &self,
        req: Request<GetBasicPlaylistsReq>,
    ) -> Result<Response<BasicPlaylistsData>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .get_basic_playlists(&req.playlist_ids, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get playlists"))?
            .into_iter()
            .map(|v| BasicPlaylistData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicPlaylistsData { playlists }))
    }

    async fn delete_playlist(
        &self,
        req: Request<DeletePlaylistReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .check_owner(req.playlist_id, req.user_id)
            .await
        {
            Ok(_) => {}
            Err(sqlx::Error::RowNotFound) => return Err(Status::not_found("playlist not found")),
            Err(_) => return Err(Status::internal("failed to check playlist owner")),
        }

        self.deletions_publisher
            .send_deletion(DeletionMessage::Playlists(vec![req.playlist_id]))
            .await
            .map_err(|_| Status::internal("failed to send playlist deletion"))?;

        Ok(Response::new(Empty {}))
    }

    async fn update_playlist(
        &self,
        req: Request<UpdatePlaylistReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .update_playlist(req.playlist_id, req.user_id, &req.new_name, req.is_visible)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("playlist not found")),
            Err(_) => Err(Status::internal("failed to update playlist")),
        }
    }

    async fn get_user_playlists(
        &self,
        req: Request<GetUserPlaylistsReq>,
    ) -> Result<Response<BasicPlaylistPage>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .get_user_playlists(req.user_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get playlists for user"))?;
        let last_id = get_page_last_id(playlists.len(), req.limit, playlists.last().map(|v| v.id));

        Ok(Response::new(BasicPlaylistPage {
            last_id,
            playlists: playlists
                .into_iter()
                .map(|v| BasicPlaylistData::from_db(v, &self.thumbnail_storage))
                .collect(),
        }))
    }

    async fn get_playlist_tracks(
        &self,
        req: Request<GetPlaylistTracksReq>,
    ) -> Result<Response<PlaylistTrackPage>, Status> {
        let req = req.into_inner();

        let (tracks, last_id) = self
            .catalog_db
            .get_playlist_tracks(req.playlist_id, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get playlist tracks"))?;
        let last_id = get_page_last_id(tracks.len(), req.limit, last_id);

        Ok(Response::new(PlaylistTrackPage {
            tracks: tracks
                .into_iter()
                .map(|v| BasicTrackData::from_db(v, &self.thumbnail_storage))
                .collect(),
            last_id,
        }))
    }

    async fn toggle_playlist_track(
        &self,
        req: Request<TogglePlaylistTrackReq>,
    ) -> Result<Response<PlaylistMembershipData>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .toggle_playlist_track(req.playlist_id, req.track_id, req.user_id)
            .await
        {
            Ok(is_added) => Ok(Response::new(PlaylistMembershipData { is_added })),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("playlist or track not found")),
            Err(_) => Err(Status::internal("failed to toggle playlist track")),
        }
    }

    async fn get_playlists_for_track(
        &self,
        req: Request<PlaylistsForTrackReq>,
    ) -> Result<Response<PlaylistsForTrackPage>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .get_playlists_for_track(req.track_id, &req.search_token, req.user_id)
            .await
            .map_err(|_| Status::internal("failed to get playlists for tracks"))?
            .into_iter()
            .map(|v| PlaylistForTrackData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(PlaylistsForTrackPage { playlists }))
    }

    async fn search_playlists(
        &self,
        req: Request<SearchReq>,
    ) -> Result<Response<BasicPlaylistPage>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .search_playlists(&req.search_token, req.limit, req.last_id, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to search playlists"))?;

        let last_id = get_page_last_id(
            playlists.len(),
            req.limit,
            playlists.last().map(|v| v.ranking_id),
        );
        let playlists = playlists
            .into_iter()
            .map(|item| BasicPlaylistData::from_db(item.playlist, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicPlaylistPage { last_id, playlists }))
    }

    async fn get_recent_playlists(
        &self,
        req: Request<RecentActionsReq>,
    ) -> Result<Response<BasicPlaylistPage>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .get_recent_playlists(&req.user_ids, req.last_id, req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get recent playlists"))?;

        let last_id = get_page_last_id(playlists.len(), req.limit, playlists.last().map(|v| v.id));
        let playlists = playlists
            .into_iter()
            .map(|v| BasicPlaylistData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicPlaylistPage { last_id, playlists }))
    }

    async fn get_trending_playlists(
        &self,
        req: Request<TrendingReq>,
    ) -> Result<Response<BasicPlaylistsData>, Status> {
        let req = req.into_inner();

        let playlists = self
            .catalog_db
            .get_trending_playlists(req.limit, req.requester_id)
            .await
            .map_err(|_| Status::internal("failed to get trending playlists"))?
            .into_iter()
            .map(|v| BasicPlaylistData::from_db(v, &self.thumbnail_storage))
            .collect();

        Ok(Response::new(BasicPlaylistsData { playlists }))
    }

    async fn register_playlist_play(
        &self,
        req: Request<PlaylistPlayReq>,
    ) -> Result<Response<Empty>, Status> {
        let req = req.into_inner();

        match self
            .catalog_db
            .register_playlist_play(req.playlist_id, req.requester_id)
            .await
        {
            Ok(_) => Ok(Response::new(Empty {})),
            Err(sqlx::Error::RowNotFound) => Err(Status::not_found("playlist not found")),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }
}
