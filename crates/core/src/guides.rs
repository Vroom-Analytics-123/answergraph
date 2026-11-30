//! Saved, caller-validated guide views. Publication policy and ranking belong to the caller.

use crate::{AppendError, Envelope, EventStore, NewEvent, StoreError, hash_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuideVersion {
    pub guide_id: String,
    pub version: i64,
    pub view: Value,
    pub render_hash: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Value>,
}

/// Create version 1. Keys share the EventStore's global idempotency namespace.
pub fn create(
    store: &EventStore,
    id: &str,
    view: Value,
    idem_key: &str,
) -> Result<GuideVersion, AppendError> {
    publish(store, id, 0, view, "created", None, idem_key)
}

/// Publish exactly the next version, or replay the original result of this request.
#[allow(clippy::too_many_arguments)]
pub fn revise(
    store: &EventStore,
    id: &str,
    expected_version: i64,
    view: Value,
    reason: &str,
    decision: Option<Value>,
    idem_key: &str,
) -> Result<GuideVersion, AppendError> {
    if expected_version < 1 {
        return Err(AppendError::Schema {
            index: 0,
            message: "expected_version must be positive; use create for version 1".into(),
        });
    }
    publish(
        store,
        id,
        expected_version,
        view,
        reason,
        decision,
        idem_key,
    )
}

#[allow(clippy::too_many_arguments)]
fn publish(
    store: &EventStore,
    id: &str,
    expected: i64,
    view: Value,
    reason: &str,
    decision: Option<Value>,
    idem_key: &str,
) -> Result<GuideVersion, AppendError> {
    let version = expected.checked_add(1).ok_or_else(|| AppendError::Schema {
        index: 0,
        message: "version overflow".into(),
    })?;
    let mut payload = json!({
        "guide_id": id,
        "version": version,
        "render_hash": hash_json(&view),
        "view": view,
        "reason": reason,
    });
    if let Some(decision) = decision {
        payload["decision"] = decision;
    }
    let events = match store.append(
        &format!("guide:{id}"),
        Some(expected),
        vec![NewEvent::new("guide_version_published", payload)],
        idem_key,
    ) {
        Ok(events) | Err(AppendError::Replayed(events)) => events,
        Err(error) => return Err(error),
    };
    decode(&events[0]).map_err(AppendError::Store)
}

/// Read the most recent saved view, never a recomputed ranking.
pub fn latest(store: &EventStore, id: &str) -> Result<Option<GuideVersion>, StoreError> {
    store
        .read_all()?
        .iter()
        .rev()
        .find(|event| is_guide(event, id))
        .map(decode)
        .transpose()
}

pub fn version(
    store: &EventStore,
    id: &str,
    version: i64,
) -> Result<Option<GuideVersion>, StoreError> {
    store
        .read_all()?
        .iter()
        .find(|event| is_guide(event, id) && event.payload["version"].as_i64() == Some(version))
        .map(decode)
        .transpose()
}

/// Latest versions ordered by opaque guide id.
pub fn list(store: &EventStore) -> Result<Vec<GuideVersion>, StoreError> {
    let mut guides = BTreeMap::new();
    for event in store.read_all()? {
        if event.event_type == "guide_version_published" {
            let guide = decode(&event)?;
            if event.stream == format!("guide:{}", guide.guide_id) {
                guides.insert(guide.guide_id.clone(), guide);
            }
        }
    }
    Ok(guides.into_values().collect())
}

fn is_guide(event: &Envelope, id: &str) -> bool {
    event.event_type == "guide_version_published"
        && event.stream == format!("guide:{id}")
        && event.payload["guide_id"].as_str() == Some(id)
}

fn decode(event: &Envelope) -> Result<GuideVersion, StoreError> {
    serde_json::from_value(event.payload.clone()).map_err(|error| StoreError(error.to_string()))
}
