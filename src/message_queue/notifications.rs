use lapin::{options::ConfirmSelectOptions, types::ShortString};
use serde::Serialize;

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
