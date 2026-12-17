use loco_rs::{
    app::AppContext,
    bgworker::{redis, Queue},
    config::RedisQueueConfig,
    Result,
};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;
use uuid::Uuid;

use super::relay_settings::RelaySettings;
use crate::settings::CoreSettings;

static QUEUE: OnceCell<Queue> = OnceCell::const_new();

/// The job argument the relay service's worker takes. Its shape is that
/// service's contract: keep it identical to the worker's args and only add
/// optional fields.
///
/// Build it with `..Default::default()` so fields added later do not break
/// your code.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelayMessage {
    /// The message's id: the relay service records the message under it,
    /// reports its status with it (`zerpto.relay.message.updated`) and sends
    /// a repeated id only once. `send` sets a new `UUIDv7` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    /// The service that queues it. `send` fills it from `settings.service`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_service: Option<String>,
    /// How to deliver it: `email`, `whatsapp`, `sms`, `push`, ...
    pub channel: String,
    /// Where to: an address, phone number or user id, depending on `channel`.
    pub recipient: String,
    /// The message template in the relay service, e.g. `rfq.invited`.
    pub template: String,
    pub tenant_id: Option<String>,
    /// Values the template renders. Relay never stores them once the message
    /// is sent or has failed.
    #[serde(default)]
    pub data: serde_json::Value,
}

impl RelayMessage {
    /// Queues this message for the relay service and returns its id (`id`,
    /// or a new one). Returns as soon as the job is in its Redis queue;
    /// delivery, retries and templates are that service's. A no-op unless
    /// `settings.relay.enabled` is true (the id is still returned).
    ///
    /// Call it after your own transaction has committed, never inside one, so
    /// a rolled-back change does not send a message.
    ///
    /// # Errors
    ///
    /// When the relay queue cannot be reached.
    pub async fn send(&self, ctx: &AppContext) -> Result<Uuid> {
        let mut message = self.clone();
        let id = *message.id.get_or_insert_with(Uuid::now_v7);
        if message.source_service.is_none() {
            message.source_service = Some(CoreSettings::load(ctx)?.service);
        }
        let settings = RelaySettings::load(ctx)?;
        if !settings.enabled {
            // Relay is off (the relay service may not exist
            // yet): show the full payload so it can be checked. It can hold
            // links with tokens, so this is only logged while disabled.
            tracing::info!(
                channel = %message.channel,
                recipient = %message.recipient,
                template = %message.template,
                tenant_id = ?message.tenant_id,
                data = %message.data,
                "relay message not sent (relay disabled)"
            );
            return Ok(id);
        }
        tracing::debug!(
            channel = %message.channel,
            template = %message.template,
            queue = %settings.queue,
            message_id = %id,
            "queueing relay message"
        );
        let queue = QUEUE
            .get_or_try_init(|| async {
                redis::create_provider(&RedisQueueConfig {
                    uri: settings.redis_url.clone(),
                    dangerously_flush: false,
                    queues: None,
                    num_workers: 1,
                    reaper: None,
                })
                .await
            })
            .await?;
        queue
            .enqueue(
                settings.worker_class,
                Some(settings.queue),
                &message,
                None,
                None,
            )
            .await?;
        Ok(id)
    }
}
