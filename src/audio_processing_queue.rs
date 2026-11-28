use lapin::options::ConfirmSelectOptions;

use crate::config;

pub struct AudioProcessingQueue {
    channel: lapin::Channel,
    queue: lapin::types::ShortString,
}

impl AudioProcessingQueue {
    pub async fn build(conf: &config::RabbitmqConfig) -> anyhow::Result<Self> {
        let connection = lapin::Connection::connect(
            &conf.addr,
            lapin::ConnectionProperties::default().enable_auto_recover(),
        )
        .await?;

        let queue = lapin::types::ShortString::from(conf.queue.as_ref());
        let channel = connection.create_channel().await?;

        channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;

        channel
            .queue_declare(
                queue.clone(),
                lapin::options::QueueDeclareOptions::durable(),
                Default::default(),
            )
            .await?;

        Ok(AudioProcessingQueue { channel, queue })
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
                self.queue.clone(),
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
