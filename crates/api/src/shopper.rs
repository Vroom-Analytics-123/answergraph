//! Curated manufacturer facts: source-linked numeric summaries, not copied excerpts.

use answergraph_core::clarify::{IntentRequest, IntentStatus, resolve_intent};
use answergraph_core::fact_schema::{Assertion, Claim, EvidenceState, ValidityInterval};
use answergraph_core::normalize::Currency;
use answergraph_core::offers::OfferCondition;
use answergraph_core::ranking::{OfferPrice, PoolAssertion, RankingRequest, rank};
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use std::sync::Arc;

pub async fn compare(
    State(state): State<Arc<super::Operator>>,
    Json(input): Json<IntentRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let resolution = resolve_intent(&input).map_err(|error| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error": error.to_string()})),
        )
    })?;
    if resolution.status != IntentStatus::Ready {
        return Ok(Json(json!({"resolution": resolution})));
    }
    let at = Timestamp::from_millis((state.clock)() as i64 * 1000);
    let observed = Timestamp::parse("2026-11-29T23:39:31Z").unwrap();
    let mut claims = Vec::new();
    let mut assertions = Vec::new();
    let mut offers = Vec::new();
    let mut catalog = serde_json::Map::new();
    for (id, name, description, cents, grams, ibis, mp, fps, source, stabilization, video_note) in [
        (
            "canon-eos-r50-black",
            "Canon EOS R50",
            "The lightest body in this three-camera comparison.",
            None,
            375.,
            None,
            24.2,
            29.97,
            "https://support.usa.canon.com/kb/s/article/ART182823",
            "No comparable IBIS rating verified in this source. Unknown does not mean zero.",
            "4K UHD at up to 29.97 fps; the high-frame-rate 119.88 fps mode is Full HD, not 4K.",
        ),
        (
            "sony-a6700-body",
            "Sony a6700",
            "The highest 4K frame rate here, with a crop at 120p.",
            Some(149_999),
            493.,
            Some(5.),
            26.,
            119.88,
            "https://www.sony.co.uk/interchangeable-lens-cameras/products/ilce-6700/spec",
            "CIPA pitch/yaw, FE 50mm F1.2 GM lens, long-exposure noise reduction off.",
            "119.88 fps (marketed as 120p); approximately 38% image crop. Active stabilization unavailable at 120p. See Sony's US listing footnotes 15–16 and 21.",
        ),
        (
            "fujifilm-x-t5-black",
            "Fujifilm X-T5",
            "The most sensor detail here, and the heaviest body.",
            None,
            557.,
            Some(7.),
            40.2,
            59.94,
            "https://www.fujifilm-x.com/en-us/products/cameras/x-t5/specifications",
            "CIPA pitch/yaw, XF35mmF1.4 R lens. Different lens/test setup from Sony.",
            "59.94 fps (marketed as 60p); 1.14× crop at 59.94/50p, versus 1.0× at up to 30p with digital stabilization off.",
        ),
    ] {
        let subject = VariantId::new(id).unwrap();
        let mut evidence = Vec::new();
        for (predicate, value, unit, label) in [
            (
                Predicate::Weight,
                Some(grams),
                Unit::Gram,
                format!("{grams} g · battery and memory card included; lens excluded"),
            ),
            (
                Predicate::IbisStops,
                ibis,
                Unit::Stop,
                stabilization.to_string(),
            ),
            (
                Predicate::SensorMegapixels,
                Some(mp),
                Unit::Megapixel,
                format!("{mp} effective megapixels for still images"),
            ),
            (
                Predicate::MaxVideoFps4k,
                Some(fps),
                Unit::Fps,
                video_note.to_string(),
            ),
        ] {
            let Some(value) = value else { continue };
            let qualifiers = if predicate == Predicate::Weight {
                Qualifiers {
                    includes_battery: Some(true),
                    includes_lens: Some(false),
                    measurement_standard: None,
                }
            } else if predicate == Predicate::IbisStops {
                // Different lens-dependent tests must not enter the same comparison scope.
                Qualifiers {
                    measurement_standard: Some(stabilization.into()),
                    ..Default::default()
                }
            } else {
                Qualifiers::default()
            };
            let claim = Claim {
                subject_id: subject.clone(),
                predicate,
                value: Scalar::Number(value),
                unit,
                qualifiers: qualifiers.clone(),
                validity: ValidityInterval {
                    from: observed,
                    to: None,
                },
            };
            // Manual source selection, not automated extraction or corroboration.
            assertions.push(PoolAssertion {
                assertion: Assertion {
                    subject_id: subject.clone(),
                    predicate,
                    qualifiers,
                    claim_id: claim.identity(),
                    state: EvidenceState::Sourced,
                },
                last_accepted: None,
            });
            claims.push(claim);
            evidence.push(json!({"predicate": predicate, "summary": label}));
        }
        if let Some(cents) = cents {
            offers.push(OfferPrice {
                subject_id: subject,
                price_cents: cents,
                currency: Currency::Usd,
                condition: OfferCondition::New,
                observed_at: observed,
            });
        }
        let price_current = at >= observed && at <= observed.checked_add_hours(48).unwrap();
        catalog.insert(id.into(), json!({"name": name, "description": description, "price_cents": cents,
            "price_current": price_current && cents.is_some(),
            "price_source": cents.map(|_| "https://electronics.sony.com/imaging/interchangeable-lens-cameras/aps-c/p/ilce6700-b"),
            "spec_source": source, "stabilization_note": stabilization, "video_note": video_note,
            "weight_g": grams, "megapixels": mp, "fps_4k": fps, "ibis_stops": ibis, "evidence": evidence}));
    }
    let ranking = rank(&RankingRequest::new(
        resolution.constraints.clone().unwrap(),
        None,
        0,
        at,
        claims,
        assertions,
        offers,
    ));
    Ok(Json(
        json!({"resolution": resolution, "ranking": ranking, "catalog": catalog,
        "demo": true, "model_calls": 0, "evaluated_at": at, "source_checked_at": observed}),
    ))
}
