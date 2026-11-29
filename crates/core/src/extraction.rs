//! AD-4: the structured-output schema Ember answers with when it proposes facts.
//!
//! The schema is derived from [`Fact`] with schemars, then narrowed to one branch per predicate.
//! A generated schema leaves failures to the client's structural check alone, and a predicate and
//! its qualifier scope are only correct together: each branch fixes the predicate and its own
//! qualifier set. The unit stays a closed spelling enum, and `Fact::validate` checks its dimension.

use crate::fact_schema::Fact;
use crate::vocabulary::{Predicate, PredicateSpec, ValueType};
use schemars::schema_for;
use serde_json::{Map, Value, json};

/// `{ "facts": [...] }`, restricted to `predicates` in that order.
///
/// The width bound grows with the gaps: each branch carries its own copy of the shared
/// definitions, and Ember reads the schema as input.
pub fn proposal_schema_for(predicates: &[Predicate]) -> Value {
    let generated = serde_json::to_value(schema_for!(Fact))
        .expect("the fact schema serializes");
    let mut definitions = generated["$defs"].clone();
    // Each branch fixes the predicate, unit and qualifier properties itself.
    if let Some(object) = definitions.as_object_mut() {
        for name in ["Predicate", "Unit", "Qualifiers"] {
            object.remove(name);
        }
    }
    let branches: Vec<Value> = predicates
        .iter()
        .map(|predicate| branch(*predicate, &generated))
        .collect();
    let item = match branches.as_slice() {
        [only] => only.clone(),
        _ => json!({ "oneOf": branches }),
    };
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Facts proposed from one document, each with the stored excerpt that states it.",
        "$defs": definitions,
        "type": "object",
        "properties": {
            "facts": { "type": "array", "items": item, "maxItems": 24 },
        },
        "required": ["facts"],
        "additionalProperties": false,
    })
}

/// `{ "facts": [...] }` over every predicate the camera vocabulary accepts.
pub fn proposal_schema() -> Value {
    proposal_schema_for(&ALL_PREDICATES)
}

/// The closed catalogue, listed by hand so a new `Predicate` variant must be added here too.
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

fn branch(predicate: Predicate, generated: &Value) -> Value {
    let spec = predicate.spec();
    let mut properties = Map::new();
    properties.insert("subject_id".into(), json!({ "$ref": "#/$defs/VariantId" }));
    properties.insert("predicate".into(), json!({ "const": predicate.as_str() }));
    properties.insert("value".into(), value_schema(spec.value_type));
    properties.insert("unit".into(), unit_schema(spec.value_type));
    properties.insert("qualifiers".into(), qualifiers(spec, generated));
    properties.insert("source_id".into(), json!({ "type": "string", "minLength": 1 }));
    // The excerpt is what the validator locates in the stored text, so it cannot be empty.
    properties.insert(
        "source_excerpt".into(),
        json!({ "type": "string", "minLength": 1 }),
    );
    properties.insert("observed_at".into(), json!({ "$ref": "#/$defs/Timestamp" }));
    json!({
        "type": "object",
        "properties": properties,
        "required": [
            "subject_id",
            "predicate",
            "value",
            "unit",
            "qualifiers",
            "source_id",
            "source_excerpt",
            "observed_at",
        ],
        "additionalProperties": false,
    })
}

fn value_schema(value_type: ValueType) -> Value {
    match value_type {
        ValueType::Number => json!({ "type": "number", "minimum": 0 }),
        ValueType::Bool => json!({ "type": "boolean" }),
        ValueType::Text => json!({ "type": "string", "minLength": 1 }),
    }
}

/// The catalogue's own unit spellings; a unit outside it is malformed before validation runs.
fn unit_schema(value_type: ValueType) -> Value {
    let names: Vec<&str> = if value_type == ValueType::Number {
        [
            "g", "mg", "kg", "oz", "lb", "mm", "cm", "m", "in", "ft", "shots", "mp", "fps", "stops",
        ]
        .to_vec()
    } else {
        vec!["none"]
    };
    json!({ "enum": names })
}

/// Only the predicate's own qualifiers, at the types the generated schema gives them.
fn qualifiers(spec: PredicateSpec, generated: &Value) -> Value {
    let mut properties = Map::new();
    for key in spec.allowed_qualifiers {
        let name = key.as_str();
        let schema = generated
            .pointer(&format!("/$defs/Qualifiers/properties/{name}"))
            .cloned()
            .unwrap_or_else(|| json!({ "type": ["string", "null"] }));
        properties.insert(name.to_owned(), schema);
    }
    json!({ "type": "object", "properties": properties, "additionalProperties": false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_lists_every_predicate() {
        let spelled = ALL_PREDICATES.map(Predicate::as_str);
        let schema = proposal_schema();
        let items = &schema["properties"]["facts"]["items"]["oneOf"];
        let branches: Vec<&str> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|branch| branch["properties"]["predicate"]["const"].as_str().unwrap())
            .collect();
        assert_eq!(branches, spelled);
    }
}