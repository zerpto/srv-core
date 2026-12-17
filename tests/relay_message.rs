//! The relay job is a wire contract: old and new senders and the relay worker
//! must read each other's jobs.
#![cfg(feature = "relay")]

use serde_json::json;
use uuid::Uuid;
use zerpto_core::relay::message::RelayMessage;

#[test]
fn a_job_without_the_new_fields_still_parses() {
    let message: RelayMessage = serde_json::from_value(json!({
        "channel": "email",
        "recipient": "budi@example.co.id",
        "template": "auth.reset_password",
        "tenant_id": null,
        "data": { "name": "Budi" },
    }))
    .unwrap();
    assert_eq!(message.id, None);
    assert_eq!(message.source_service, None);
}

#[test]
fn unset_fields_are_left_out_of_the_job() {
    let value = serde_json::to_value(RelayMessage {
        channel: "email".to_string(),
        ..Default::default()
    })
    .unwrap();
    assert!(value.get("id").is_none());
    assert!(value.get("source_service").is_none());
}

#[test]
fn the_id_survives_the_queue() {
    let id = Uuid::now_v7();
    let message = RelayMessage {
        id: Some(id),
        source_service: Some("iam".to_string()),
        ..Default::default()
    };
    let back: RelayMessage =
        serde_json::from_value(serde_json::to_value(&message).unwrap()).unwrap();
    assert_eq!(back.id, Some(id));
    assert_eq!(back.source_service.as_deref(), Some("iam"));
}
