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
            is_visible: track.is_visible,
            is_banned: track.is_banned,
            created_at: track.created_at.unix_timestamp(),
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
            tracks_count: playlist.tracks_count,
            total_duration_seconds: playlist.total_duration_seconds,
            like_count: playlist.like_count,
            is_liked: playlist.is_liked,
            uploader_id: playlist.uploader_id,
            thumbnail_url: playlist
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            is_visible: playlist.is_visible,
            created_at: playlist.created_at.unix_timestamp(),
            play_count: playlist.play_count,
        }
    }
}

impl LikedTrackData {
    pub fn from_db(
        liked_track: database::likes::LikedTrackData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        LikedTrackData {
            like_id: liked_track.like_id,
            liked_at: liked_track.liked_at.unix_timestamp(),
            track: Some(BasicTrackData::from_db(
                liked_track.track,
                thumbnail_storage,
            )),
        }
    }
}

impl LikedPlaylistData {
    pub fn from_db(
        liked_playlist: database::likes::LikedPlaylistData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        LikedPlaylistData {
            like_id: liked_playlist.like_id,
            liked_at: liked_playlist.liked_at.unix_timestamp(),
            playlist: Some(BasicPlaylistData::from_db(
                liked_playlist.playlist,
                thumbnail_storage,
            )),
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
            is_visible: track.is_visible,
            is_banned: track.is_banned,
        }
    }
}

impl PlaylistForTrackData {
    pub fn from_db(
        playlist: database::playlists::PlaylistForTrackData,
        thumbnail_storage: &AssetStorage,
    ) -> Self {
        PlaylistForTrackData {
            id: playlist.id,
            name: playlist.name,
            thumbnail_url: playlist
                .thumbnail_id
                .map(|v| thumbnail_storage.prepare_asset_url(&v)),
            is_visible: playlist.is_visible,
            is_added: playlist.is_added,
        }
    }
}

impl From<database::reports::BanReasonData> for BanReasonData {
    fn from(ban_reason: database::reports::BanReasonData) -> Self {
        BanReasonData {
            category: ban_reason.category,
            reason: ban_reason.reason,
        }
    }
}

impl From<database::reports::ReportData> for ReportData {
    fn from(report: database::reports::ReportData) -> Self {
        ReportData {
            report_id: report.report_id,
            track_id: report.track_id,
            track_title: report.track_title,
            category: report.category,
            status: report.status,
            decision: report
                .reason
                .zip(report.decided_at)
                .map(|(reason, decided_at)| ReportDecisionData {
                    admin_email: report.admin_email,
                    reason,
                    created_at: decided_at.unix_timestamp(),
                }),
            created_at: report.created_at.unix_timestamp(),
        }
    }
}
