pub mod audio_processing_service;
pub mod categories_service;
pub mod likes_service;
pub mod playlists_service;
pub mod tracks_service;

fn get_page_last_id(items_count: usize, limit: i64, last_id: Option<i64>) -> Option<i64> {
    last_id.filter(|_| items_count as i64 >= limit)
}
