use std::{sync::Arc, time::Duration};

use futures_lite::StreamExt;
use lapin::{
    Consumer,
    options::{
        BasicAckOptions, BasicConsumeOptions, BasicNackOptions, BasicQosOptions,
        ConfirmSelectOptions,
    },
    types::ShortString,
};
use serde::{Deserialize, Serialize};

use crate::{
    asset_storage::AssetStorage,
    database::{CatalogDb, playlists::PlaylistsDb, tracks::TracksDb, users::UsersDb},
};

pub struct DeletionsPublisher {
    channel: lapin::Channel,
    exchange_name: ShortString,
}

impl DeletionsPublisher {
    pub async fn build(
        conn: &lapin::Connection,
        exchange_name: ShortString,
    ) -> anyhow::Result<Self> {
        let channel = conn.create_channel().await?;

        channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;

        channel
            .exchange_declare(
                exchange_name.clone(),
                lapin::ExchangeKind::Fanout,
                lapin::options::ExchangeDeclareOptions {
                    durable: true,
                    ..Default::default()
                },
                Default::default(),
            )
            .await?;

        Ok(DeletionsPublisher {
            channel,
            exchange_name,
        })
    }

    pub async fn send_deletion(&self, message: DeletionMessage) -> anyhow::Result<()> {
        let payload = serde_json::to_vec(&message)?;

        let res = self
            .channel
            .basic_publish(
                self.exchange_name.clone(),
                "".into(),
                lapin::options::BasicPublishOptions::default(),
                &payload,
                lapin::BasicProperties::default().with_delivery_mode(2),
            )
            .await?
            .await?;

        if res.is_nack() {
            anyhow::bail!("failed to publish message");
        }

        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum DeletionMessage {
    User(i64),
    Admin(String),
    Tracks(Vec<i64>),
    Playlists(Vec<i64>),
}

pub async fn build_deletions_consumer(
    conn: &lapin::Connection,
    exchange_name: ShortString,
    queue_name: ShortString,
) -> anyhow::Result<Consumer> {
    let channel = conn.create_channel().await?;
    channel
        .exchange_declare(
            exchange_name.clone(),
            lapin::ExchangeKind::Fanout,
            lapin::options::ExchangeDeclareOptions {
                durable: true,
                ..Default::default()
            },
            Default::default(),
        )
        .await?;
    channel
        .queue_declare(
            queue_name.clone(),
            lapin::options::QueueDeclareOptions::durable(),
            Default::default(),
        )
        .await?;
    channel
        .queue_bind(
            queue_name.clone(),
            exchange_name,
            "".into(),
            lapin::options::QueueBindOptions::default(),
            Default::default(),
        )
        .await?;

    channel.basic_qos(1, BasicQosOptions::default()).await?;

    let consumer = channel
        .basic_consume(
            queue_name,
            "".into(),
            BasicConsumeOptions::default(),
            Default::default(),
        )
        .await?;

    Ok(consumer)
}

async fn delete_tracks(
    track_ids: &[i64],
    catalog_db: &CatalogDb,
    thumbnail_storage: &AssetStorage,
    raw_audio_storage: &AssetStorage,
    hls_storage: &AssetStorage,
) -> anyhow::Result<()> {
    for assets in catalog_db.get_tracks_assets(track_ids).await? {
        if let Some(thumbnail_id) = assets.thumbnail_id {
            thumbnail_storage.remove_asset(&thumbnail_id).await?;
        }
        if let Some(raw_audio_id) = assets.raw_audio_id {
            raw_audio_storage.remove_asset(&raw_audio_id).await?;
        }
    }

    catalog_db.delete_tracks(track_ids).await?;

    for track_id in track_ids {
        hls_storage
            .remove_objects_with_prefix(format!("{track_id}/"))
            .await?;
    }

    Ok(())
}

async fn delete_user(
    user_id: i64,
    catalog_db: &CatalogDb,
    deletions_publisher: &DeletionsPublisher,
) -> anyhow::Result<()> {
    let track_ids = catalog_db.get_user_track_ids(user_id).await?;
    if !track_ids.is_empty() {
        deletions_publisher
            .send_deletion(DeletionMessage::Tracks(track_ids))
            .await?;
    }

    let playlist_ids = catalog_db.get_user_playlist_ids(user_id).await?;
    if !playlist_ids.is_empty() {
        deletions_publisher
            .send_deletion(DeletionMessage::Playlists(playlist_ids))
            .await?;
    }

    catalog_db.delete_user_data(user_id).await?;

    Ok(())
}

pub async fn handle_deletions(
    mut consumer: Consumer,
    deletions_publisher: Arc<DeletionsPublisher>,
    catalog_db: Arc<CatalogDb>,
    thumbnail_storage: Arc<AssetStorage>,
    raw_audio_storage: Arc<AssetStorage>,
    hls_storage: Arc<AssetStorage>,
) {
    while let Some(message) = consumer.next().await {
        let message = match message {
            Ok(v) => v,
            Err(_) => {
                tracing::error!("failed to get deletions queue message");
                continue;
            }
        };

        let parsed_message = match serde_json::from_slice::<DeletionMessage>(&message.data) {
            Ok(v) => v,
            Err(_) => {
                tracing::error!("failed to parse deletions queue message");
                message
                    .nack(BasicNackOptions::default())
                    .await
                    .expect("failed to send nack to deletions queue");
                continue;
            }
        };

        let res = match parsed_message {
            DeletionMessage::User(user_id) => {
                delete_user(user_id, &catalog_db, &deletions_publisher).await
            }
            DeletionMessage::Admin(_) => Ok(()),
            DeletionMessage::Tracks(track_ids) => {
                delete_tracks(
                    &track_ids,
                    &catalog_db,
                    &thumbnail_storage,
                    &raw_audio_storage,
                    &hls_storage,
                )
                .await
            }
            DeletionMessage::Playlists(playlist_ids) => catalog_db
                .delete_playlists(&playlist_ids)
                .await
                .map_err(anyhow::Error::from),
        };
        if let Err(e) = res {
            tracing::error!("failed to handle deletion: {e}");
            tokio::time::sleep(Duration::from_secs(1)).await;
            message
                .nack(BasicNackOptions {
                    requeue: true,
                    ..Default::default()
                })
                .await
                .expect("failed to send nack to deletions queue");
            continue;
        }

        message
            .ack(BasicAckOptions::default())
            .await
            .expect("failed to send ack to deletions queue");
    }
}
