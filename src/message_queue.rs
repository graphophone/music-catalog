use std::sync::Arc;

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
    database::{
        CatalogDb,
        tracks::{LinkAudioData, TracksDb},
    },
};

#[derive(Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ProcessingFinishedMessage {
    Fail(i64),
    Success(i64, i64, String),
}

pub async fn build_processing_finished_consumer(
    conn: &lapin::Connection,
    queue_name: ShortString,
) -> anyhow::Result<Consumer> {
    let channel = conn.create_channel().await?;
    channel
        .queue_declare(
            queue_name.clone(),
            lapin::options::QueueDeclareOptions::durable(),
            Default::default(),
        )
        .await?;

    channel.basic_qos(1, BasicQosOptions::default()).await?;

    let consumer = channel
        .basic_consume(
            queue_name.clone(),
            "".into(),
            BasicConsumeOptions::default(),
            Default::default(),
        )
        .await?;

    Ok(consumer)
}

pub async fn handle_processing_finished(
    consumer: Consumer,
    catalog_db: Arc<CatalogDb>,
    raw_audio_storage: Arc<AssetStorage>,
) {
    let mut consumer = consumer;
    while let Some(message) = consumer.next().await {
        let message = match message {
            Ok(v) => v,
            Err(_) => {
                tracing::error!("failed to get audio queue message");
                continue;
            }
        };

        let parse_res = serde_json::from_slice::<ProcessingFinishedMessage>(&message.data);
        let parsed_message = match parse_res {
            Ok(v) => v,
            Err(_) => {
                tracing::error!("failed to parse processing finished queue message");
                message
                    .nack(BasicNackOptions::default())
                    .await
                    .expect("failed to send nack to processing queue");
                continue;
            }
        };
        let res = match parsed_message {
            ProcessingFinishedMessage::Fail(track_id) => catalog_db
                .update_upload_status(track_id, "upload_failed")
                .await
                .map(|_| None),
            ProcessingFinishedMessage::Success(track_id, duration_seconds, hls_key) => {
                catalog_db
                    .link_track_audio(
                        track_id,
                        &LinkAudioData {
                            audio_id: hls_key,
                            duration_seconds,
                        },
                    )
                    .await
            }
        };

        if let Ok(Some(old_id)) = res {
            let _ = raw_audio_storage.remove_asset(&old_id).await;
        } else if let Err(sqlx::Error::RowNotFound) = res {
        } else if let Err(_) = res {
            tracing::error!("failed to handle processing finished message");
            message
                .nack(BasicNackOptions {
                    requeue: true,
                    ..Default::default()
                })
                .await
                .expect("failed to send nack to processing queue");
            continue;
        }
        message
            .ack(BasicAckOptions::default())
            .await
            .expect("failed to send ack to processing queue");
    }
}

pub struct ProcessingRequestsPublisher {
    channel: lapin::Channel,
    queue_name: ShortString,
}

impl ProcessingRequestsPublisher {
    pub async fn build(conn: &lapin::Connection, queue_name: ShortString) -> anyhow::Result<Self> {
        let channel = conn.create_channel().await?;

        channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;

        channel
            .queue_declare(
                queue_name.clone(),
                lapin::options::QueueDeclareOptions::durable(),
                Default::default(),
            )
            .await?;

        Ok(ProcessingRequestsPublisher {
            channel,
            queue_name,
        })
    }

    pub async fn send_audio_processing_request(
        &self,
        track_id: i64,
        audio_id: &str,
    ) -> anyhow::Result<()> {
        let req = serde_json::json!({
            "track_id": track_id,
            "audio_id": audio_id,
        });

        let res = self
            .channel
            .basic_publish(
                "".into(),
                self.queue_name.clone(),
                lapin::options::BasicPublishOptions::default(),
                req.to_string().as_bytes(),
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

pub struct NotificationsPublisher {
    channel: lapin::Channel,
    queue_name: ShortString,
}

impl NotificationsPublisher {
    pub async fn build(conn: &lapin::Connection, queue_name: ShortString) -> anyhow::Result<Self> {
        let channel = conn.create_channel().await?;

        channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;

        channel
            .queue_declare(
                queue_name.clone(),
                lapin::options::QueueDeclareOptions::durable(),
                Default::default(),
            )
            .await?;

        Ok(NotificationsPublisher {
            channel,
            queue_name,
        })
    }

    pub async fn send_notification(&self, message: NotificationMessage) -> anyhow::Result<()> {
        let payload = serde_json::to_vec(&message)?;

        let res = self
            .channel
            .basic_publish(
                "".into(),
                self.queue_name.clone(),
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

#[derive(Serialize)]
pub struct NotificationMessage {
    pub recipient_id: i64,
    pub actor_id: i64,
    pub notification_type: String,
    pub entity_id: i64,
}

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

#[derive(Serialize)]
#[serde(tag = "type", content = "data")]
pub enum DeletionMessage {
    Tracks(Vec<i64>),
    Playlists(Vec<i64>),
}
