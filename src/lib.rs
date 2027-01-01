use std::{error::Error, net::SocketAddr, sync::Arc};

use tokio::net::TcpListener;
use tonic::transport::Server;
use tower_http::trace::TraceLayer;

use crate::{
    asset_storage::AssetStorage,
    database::CatalogDb,
    http::create_router,
    message_queue::{
        deletions::{DeletionsPublisher, build_deletions_consumer, handle_deletions},
        notifications::NotificationsPublisher,
        processing::{
            ProcessingRequestsPublisher, build_processing_finished_consumer,
            handle_processing_finished,
        },
    },
    proto::{
        categories_server::CategoriesServer, likes_server::LikesServer,
        playlists_server::PlaylistsServer, reports_server::ReportsServer,
        tracks_server::TracksServer,
    },
    services::{
        categories_service::CategoriesService, likes_service::LikesService,
        playlists_service::PlaylistsService, reports_service::ReportsService,
        tracks_service::TracksService,
    },
};

mod asset_storage;
pub mod config;
mod database;
mod http;
pub mod message_queue;
mod proto;
pub mod services;

pub async fn run(conf: &config::Config) -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_max_level(if cfg!(debug_assertions) {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .init();

    let rabbitmq_conn = lapin::Connection::connect(
        &conf.rabbitmq.addr,
        lapin::ConnectionProperties::default().enable_auto_recover(),
    )
    .await
    .expect("failed to connect to rabbitmq");
    let processing_requests_publisher = Arc::new(
        ProcessingRequestsPublisher::build(
            &rabbitmq_conn,
            conf.rabbitmq.processing_requests_queue.clone().into(),
        )
        .await?,
    );
    let notifications_publisher = Arc::new(
        NotificationsPublisher::build(
            &rabbitmq_conn,
            conf.rabbitmq.notifications_queue.clone().into(),
        )
        .await?,
    );
    let deletions_publisher = Arc::new(
        DeletionsPublisher::build(
            &rabbitmq_conn,
            conf.rabbitmq.deletions_exchange.clone().into(),
        )
        .await?,
    );

    let catalog_db = Arc::new(CatalogDb::build(&conf).await?);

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

    let processing_finished_db = Arc::clone(&catalog_db);
    let processing_finished_raw_audio_storage = Arc::clone(&raw_audio_storage);
    let processing_finished_hls_storage = Arc::clone(&hls_storage);
    let processing_finished_consumer = build_processing_finished_consumer(
        &rabbitmq_conn,
        conf.rabbitmq.processing_finished_queue.clone().into(),
    )
    .await?;
    tokio::spawn(async move {
        handle_processing_finished(
            processing_finished_consumer,
            processing_finished_db,
            processing_finished_raw_audio_storage,
            processing_finished_hls_storage,
        )
        .await
    });

    let deletions_consumer = build_deletions_consumer(
        &rabbitmq_conn,
        conf.rabbitmq.deletions_exchange.clone().into(),
        conf.rabbitmq.deletions_queue.clone().into(),
    )
    .await?;
    tokio::spawn(handle_deletions(
        deletions_consumer,
        Arc::clone(&deletions_publisher),
        Arc::clone(&catalog_db),
        Arc::clone(&thumbnail_storage),
        Arc::clone(&raw_audio_storage),
        Arc::clone(&hls_storage),
    ));

    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    let tracks_service = TracksService::build(
        Arc::clone(&catalog_db),
        Arc::clone(&thumbnail_storage),
        Arc::clone(&raw_audio_storage),
        Arc::clone(&hls_storage),
        processing_requests_publisher,
        Arc::clone(&deletions_publisher),
    )
    .await?;
    let categories_service = CategoriesService::new(Arc::clone(&catalog_db));
    let likes_service = LikesService::new(
        Arc::clone(&catalog_db),
        Arc::clone(&thumbnail_storage),
        notifications_publisher,
    );
    let playlists_service = PlaylistsService::new(
        Arc::clone(&catalog_db),
        Arc::clone(&thumbnail_storage),
        deletions_publisher,
    );
    let reports_service = ReportsService::new(Arc::clone(&catalog_db));

    let http_listener = TcpListener::bind("0.0.0.0:8081").await?;
    tokio::spawn(async move { axum::serve(http_listener, create_router(catalog_db)).await });

    println!("serving catalog grpc api: {}", &addr);
    Server::builder()
        .layer(TraceLayer::new_for_grpc())
        .add_service(TracksServer::new(tracks_service))
        .add_service(CategoriesServer::new(categories_service))
        .add_service(LikesServer::new(likes_service))
        .add_service(PlaylistsServer::new(playlists_service))
        .add_service(ReportsServer::new(reports_service))
        .serve(addr)
        .await?;
    println!("catalog server is down");
    Ok(())
}
