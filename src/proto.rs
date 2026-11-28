use crate::{asset_storage::AssetStorage, database};

tonic::include_proto!("catalog");

impl From<database::categories::CategoryData> for CategoryData {
    fn from(category: database::categories::CategoryData) -> Self {
        CategoryData {
            id: category.id,
            name: category.name,
        }
    }
}

impl BasicTrackData {
    pub fn from_db(
        track: database::tracks::BasicTrackData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        BasicTrackData {
            id: track.id,
            title: track.title,
            thumbnail_url: track
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            duration_seconds: track.duration_seconds,
            play_count: track.play_count,
            like_count: track.like_count,
            is_liked: track.is_liked,
            upload_status: track.upload_status,
            uploader_id: track.uploader_id,
        }
    }
}

impl FullTrackData {
    pub fn from_db(
        track: database::tracks::FullTrackData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        FullTrackData {
            id: track.id,
            title: track.title,
            description: track.description,
            thumbnail_url: track
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            duration_seconds: track.duration_seconds,
            play_count: track.play_count,
            like_count: track.like_count,
            uploader_id: track.uploader_id,
            categories: track
                .categories
                .into_iter()
                .map(CategoryData::from)
                .collect(),
            upload_status: track.upload_status,
            created_at: track.created_at.unix_timestamp(),
            is_liked: track.is_liked,
        }
    }
}

impl BasicPlaylistData {
    pub fn from_db(
        playlist: database::playlists::BasicPlaylistData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        BasicPlaylistData {
            id: playlist.id,
            name: playlist.name,
            uploader_id: playlist.uploader_id,
            thumbnail_url: playlist
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
        }
    }
}
