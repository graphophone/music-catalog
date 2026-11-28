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

impl BasicMusicData {
    pub fn from_db(
        music: database::music::BasicMusicData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        BasicMusicData {
            id: music.id,
            title: music.title,
            thumbnail_url: music
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            duration_seconds: music.duration_seconds,
            play_count: music.play_count,
            like_count: music.like_count,
            is_liked: music.is_liked,
            upload_status: music.upload_status,
            uploader_id: music.uploader_id,
        }
    }
}

impl FullMusicData {
    pub fn from_db(
        music: database::music::FullMusicData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        FullMusicData {
            id: music.id,
            title: music.title,
            description: music.description,
            thumbnail_url: music
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            duration_seconds: music.duration_seconds,
            play_count: music.play_count,
            like_count: music.like_count,
            uploader_id: music.uploader_id,
            categories: music
                .categories
                .into_iter()
                .map(CategoryData::from)
                .collect(),
            upload_status: music.upload_status,
            created_at: music.created_at.unix_timestamp(),
            is_liked: music.is_liked,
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
