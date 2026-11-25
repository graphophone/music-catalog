use std::{error::Error, net::SocketAddr, sync::Arc};

use tonic::transport::Server;
use tower_http::trace::TraceLayer;

use crate::{
    asset_storage::AssetStorage,
    audio_processing_queue::AudioProcessingQueue,
    database::CatalogDb,
    services::{
        audio_processing_service::{
            AudioProcessingService,
            audio_processing::audio_processing_server::AudioProcessingServer,
        },
        categories_service::{CategoriesServer, CategoriesService},
        likes_service::{LikesService, likes::likes_server::LikesServer},
        music_service::{MusicServer, MusicService},
        playlists_service::{PlaylistsService, playlists::playlists_server::PlaylistsServer},
    },
};

mod asset_storage;
pub mod audio_processing_queue;
pub mod config;
mod database;
pub mod services;

pub async fn run(conf: &config::Config) -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .init();

    let catalog_db = Arc::new(CatalogDb::build(&conf).await?);
    let audio_processing_queue = Arc::new(AudioProcessingQueue::build(&conf.rabbitmq).await?);
    let (thumbnail_storage, raw_audio_storage, hls_storage) = tokio::try_join!(
        AssetStorage::build(conf.rustfs.thumbnail_bucket.clone(), &conf.rustfs),
        AssetStorage::build(conf.rustfs.raw_audio_bucket.clone(), &conf.rustfs),
        AssetStorage::build(conf.rustfs.hls_audio_bucket.clone(), &conf.rustfs),
    )?;
    let (thumbnail_storage, raw_audio_storage, hls_storage) = (
        Arc::new(thumbnail_storage),
        Arc::new(raw_audio_storage),
        Arc::new(hls_storage),
    );

    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    let music_service = MusicService::build(
        Arc::clone(&catalog_db),
        Arc::clone(&thumbnail_storage),
        Arc::clone(&raw_audio_storage),
        Arc::clone(&hls_storage),
        audio_processing_queue,
    )
    .await?;
    let categories_service = CategoriesService::new(Arc::clone(&catalog_db));
    let likes_service = LikesService::new(Arc::clone(&catalog_db));
    let playlists_service =
        PlaylistsService::new(Arc::clone(&catalog_db), Arc::clone(&thumbnail_storage));
    let audio_processing_service =
        AudioProcessingService::new(Arc::clone(&catalog_db), Arc::clone(&raw_audio_storage));

    println!("serving music catalog grpc api: {}", &addr);
    Server::builder()
        .layer(TraceLayer::new_for_grpc())
        .add_service(MusicServer::new(music_service))
        .add_service(CategoriesServer::new(categories_service))
        .add_service(LikesServer::new(likes_service))
        .add_service(AudioProcessingServer::new(audio_processing_service))
        .add_service(PlaylistsServer::new(playlists_service))
        .serve(addr)
        .await?;
    println!("music catalog server is down");
    Ok(())
}
