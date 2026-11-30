//! AD-4: the structured-output schema Ember answers with when it proposes facts.
//!
//! The schema is derived from [`Fact`] with schemars. A generated schema leaves failures to the
//! client's structural check alone, so the contract here is the answer's envelope only: one
//! object of fact objects. The worker's gate judges each fact — vocabulary, unit, qualifier scope
//! and excerpt — and reports every drop, so one unfit proposal never voids the facts beside it.

use crate::fact_schema::Fact;
use crate::vocabulary::Predicate;
use schemars::schema_for;
use serde_json::{Value, json};

/// `{ "facts": [...] }`: the envelope, with the generated definitions for schema readers.
///
/// A typed `items` schema (one branch per offered predicate) reads better in a prompt, but it
/// makes the client reject the whole answer when one fact is off, losing the good facts with it;
/// a partial answer handled fact by fact is worth more than a strict one.
pub fn proposal_schema_for(_predicates: &[Predicate]) -> Value {
    let generated = serde_json::to_value(schema_for!(Fact)).expect("the fact schema serializes");
    let mut definitions = generated["$defs"].clone();
    // The predicate catalogue the call offers is the call's own: a covered predicate is not
    // proposed again.
    if let Some(predicate) = definitions.get_mut("Predicate") {
        predicate["enum"] = json!(
            _predicates
                .iter()
                .map(|predicate| predicate.as_str())
                .collect::<Vec<_>>()
        );
    }
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Facts proposed from one document, each with the stored excerpt that states it.",
        "$defs": definitions,
        "type": "object",
        "properties": {
            "facts": { "type": "array", "items": { "type": "object" }, "maxItems": 24 },
        },
        "required": ["facts"],
        "additionalProperties": false,
    })
}

/// [`proposal_schema_for`] with every catalogue predicate offered.
pub fn proposal_schema() -> Value {
    proposal_schema_for(&ALL_PREDICATES)
}

/// The closed camera vocabulary; `Fact`'s own schema keeps every predicate it may carry.
const ALL_PREDICATES: [Predicate; 11] = [
    Predicate::Weight,
    Predicate::BatteryShotsCipa,
    Predicate::SensorMegapixels,
    Predicate::MaxVideoFps4k,
    Predicate::MaxVideoFps1080,
    Predicate::ContinuousFps,
    Predicate::IbisStops,
    Predicate::ScreenSize,
    Predicate::LensMount,
    Predicate::WeatherSealed,
    Predicate::SensorFormat,
];
