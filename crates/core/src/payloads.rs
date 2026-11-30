use serde_json::{Map, Value};

/// One validated domain event type: its schema version and payload validator.
pub(crate) struct EventType {
    pub name: &'static str,
    pub schema_version: i64,
    pub valid: fn(&Map<String, Value>) -> Result<(), String>,
}

macro_rules! event_types {
    ($($name:literal => $valid:path),* $(,)?) => {
        pub(crate) const EVENT_TYPES: &[EventType] = &[$(EventType { name: $name, schema_version: 1, valid: $valid }),*];
    };
}

// Only the event types this story can produce end to end are registered. AD-2's other v1
// types are added by the story that produces them; the store rejects unregistered types.
event_types! {
    "snapshot_retrieved" => snapshot::valid,
    "claim_observed" => claim::valid,
    "evidence_linked" => evidence::valid,
    "claim_assertion_reverted" => assertion::valid,
    "guide_created" => guide::valid,
    "guide_version_published" => guide_version::valid,
    "research_build_requested" => build_request::valid,
    "exploration_planned" => exploration::valid,
    "exploration_sources_retrieved" => sources_retrieved::valid,
    "challenge_decided" => challenge::valid,
    "points_awarded" => points::valid,
    "points_revoked" => points::valid,
}

mod build_request {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        text(payload, "guide_id")?;
        Ok(())
    }
}

mod exploration {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in ["exploration_id", "query", "created_at", "request_hash"] {
            text(payload, field)?;
        }
        if int(payload, "version")? < 1 {
            return Err("version must be positive".into());
        }
        if !payload.get("synthetic").is_some_and(Value::is_boolean) {
            return Err("synthetic must be a boolean".into());
        }
        for field in ["plan", "ember", "limits", "local_offers"] {
            if !payload.get(field).is_some_and(Value::is_object) {
                return Err(format!("{field} must be an object"));
            }
        }
        if !payload.get("sources").is_some_and(Value::is_array) {
            return Err("sources must be an array".into());
        }
        Ok(())
    }
}

mod sources_retrieved {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in ["exploration_id", "created_at"] {
            text(payload, field)?;
        }
        if int(payload, "research_version")? < 1 {
            return Err("research_version must be positive".into());
        }
        match text(payload, "status")? {
            "complete" | "partial" | "empty" => {}
            _ => return Err("status must be complete, partial or empty".into()),
        }
        if !payload.get("synthetic").is_some_and(Value::is_boolean) {
            return Err("synthetic must be a boolean".into());
        }
        if !payload.get("limits").is_some_and(Value::is_object) {
            return Err("limits must be an object".into());
        }
        if int(payload, "search_requests")? < 0 {
            return Err("search_requests cannot be negative".into());
        }
        for field in ["queries", "sources", "errors"] {
            if !payload.get(field).is_some_and(Value::is_array) {
                return Err(format!("{field} must be an array"));
            }
        }
        for source in payload["sources"].as_array().into_iter().flatten() {
            let Some(source) = source.as_object() else {
                return Err("each source must be an object".into());
            };
            for field in [
                "source_id",
                "kind",
                "query",
                "title",
                "url",
                "excerpt",
                "observed_at",
            ] {
                text(source, field)?;
            }
            if !matches!(
                text(source, "kind")?,
                "category_metadata" | "product_evidence"
            ) {
                return Err("source kind must be category_metadata or product_evidence".into());
            }
            if !text(source, "url")?.starts_with("https://") {
                return Err("source url must be https".into());
            }
            if source.get("unverified") != Some(&Value::Bool(true)) {
                return Err("source leads must be marked unverified".into());
            }
            if !source.get("synthetic").is_some_and(Value::is_boolean) {
                return Err("source synthetic must be a boolean".into());
            }
        }
        for query in payload["queries"].as_array().into_iter().flatten() {
            let Some(query) = query.as_object() else {
                return Err("each query must be an object".into());
            };
            for field in ["kind", "query", "outcome"] {
                text(query, field)?;
            }
            if int(query, "returned")? < 0 {
                return Err("returned cannot be negative".into());
            }
        }
        for error in payload["errors"].as_array().into_iter().flatten() {
            let Some(error) = error.as_object() else {
                return Err("each error must be an object".into());
            };
            for field in ["kind", "query"] {
                text(error, field)?;
            }
        }
        Ok(())
    }
}

mod challenge {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in [
            "guide_id",
            "request_hash",
            "subject_id",
            "predicate",
            "source_url",
        ] {
            text(payload, field)?;
        }
        if int(payload, "expected_version")? < 1 {
            return Err("expected_version must be positive".into());
        }
        match text(payload, "decision")? {
            "unsupported" | "disputed" | "human_review" | "accepted" => {}
            _ => return Err("decision is not a publication policy result".into()),
        }
        if !payload.get("ember").is_some_and(Value::is_object) {
            return Err("ember assessment metadata is required".into());
        }
        Ok(())
    }
}

mod snapshot {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in [
            "snapshot_id",
            "url",
            "publisher",
            "origin_cluster",
            "content_hash",
            "retrieved_at",
        ] {
            text(payload, field)?;
        }
        match text(payload, "rights")? {
            "excerpt_only" | "snapshot_ok" => Ok(()),
            other => Err(format!(
                "rights must be excerpt_only or snapshot_ok, got {other:?}"
            )),
        }
    }
}

mod claim {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in ["claim_id", "subject", "predicate"] {
            text(payload, field)?;
        }
        if payload.get("value").is_none_or(Value::is_null) {
            return Err("value is required".into());
        }
        if payload.contains_key("unit") {
            text(payload, "unit")?;
        }
        for field in ["qualifiers", "assertion"] {
            if let Some(value) = payload.get(field)
                && !value.is_object()
            {
                return Err(format!("{field} must be an object"));
            }
        }
        Ok(())
    }
}

mod evidence {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in ["claim_id", "snapshot_id", "excerpt", "origin_cluster"] {
            text(payload, field)?;
        }
        if !matches!(text(payload, "relation")?, "support" | "refute" | "context") {
            return Err("relation must be support, refute or context".into());
        }
        let (start, end) = (int(payload, "start")?, int(payload, "end")?);
        if start < 0 || end <= start {
            return Err(format!(
                "excerpt locator must satisfy 0 <= start < end, got {start}..{end}"
            ));
        }
        Ok(())
    }
}

mod assertion {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        for field in ["assertion_key", "claim_id", "compensates"] {
            text(payload, field)?;
        }
        Ok(())
    }
}

mod guide {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        text(payload, "guide_id")?;
        text(payload, "requested_by")?;
        if let Some(constraints) = payload.get("constraints")
            && !constraints.is_object()
        {
            return Err("constraints must be an object".into());
        }
        Ok(())
    }
}

mod guide_version {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        text(payload, "guide_id")?;
        text(payload, "reason")?;
        if int(payload, "version")? < 1 {
            return Err("version must be positive".into());
        }
        let view = payload.get("view").ok_or("view is required")?;
        if text(payload, "render_hash")? != crate::hash_json(view) {
            return Err("render_hash must match the canonical view hash".into());
        }
        Ok(())
    }
}

mod points {
    use super::*;

    pub(super) fn valid(payload: &Map<String, Value>) -> Result<(), String> {
        text(payload, "actor_ref")?;
        text(payload, "reason")?;
        if let Some(points) = payload.get("points")
            && points.as_i64().is_none_or(|points| points <= 0)
        {
            return Err("points must be a positive integer".into());
        }
        for field in ["claim_id", "decision_id", "award_id"] {
            if let Some(value) = payload.get(field)
                && !value.is_string()
            {
                return Err(format!("{field} must be a string"));
            }
        }
        Ok(())
    }
}

fn text<'a>(payload: &'a Map<String, Value>, field: &str) -> Result<&'a str, String> {
    match payload.get(field) {
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(value),
        Some(_) => Err(format!("{field} must be a non-empty string")),
        None => Err(format!("{field} is required")),
    }
}

fn int(payload: &Map<String, Value>, field: &str) -> Result<i64, String> {
    payload
        .get(field)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("{field} must be an integer"))
}

/// A domain event proposed for an append. The store validates it and assigns identity, time and sequence.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    event_type: String,
    payload: Value,
}

impl NewEvent {
    pub fn new(event_type: impl Into<String>, payload: Value) -> Self {
        Self {
            event_type: event_type.into(),
            payload,
        }
    }

    pub fn event_type(&self) -> &str {
        &self.event_type
    }

    pub fn payload(&self) -> &Value {
        &self.payload
    }

    /// The registered type for `event_type`, or `None` when no story produces it yet.
    pub(crate) fn spec(&self) -> Option<&'static EventType> {
        EVENT_TYPES.iter().find(|spec| spec.name == self.event_type)
    }
}
