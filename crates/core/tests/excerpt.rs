//! Story 2.3: excerpt validation against a stored snapshot.
//!
//! Presence is necessary but not truth: a valid excerpt still needs claim-type authority (AD-5).
//! These cases read a fixture labeled SYNTHETIC, never a licensed source snapshot (AD-9).

use answergraph_core::excerpt::{
    ExcerptError, SubjectAttribution, normalize_text, validate_excerpt, validate_excerpt_under,
};
use answergraph_core::fact_schema::Fact;
use answergraph_core::normalize::normalize_quantity;
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use proptest::prelude::*;

const SNAPSHOT: &str =
    include_str!("../../../fixtures/synthetic/SYNTHETIC-sony-a6700-spec-snapshot.txt");
const CANON: &str =
    include_str!("../../../fixtures/synthetic/SYNTHETIC-canon-eos-r6-spec-snapshot.txt");

fn fact(
    predicate: Predicate,
    value: Scalar,
    unit: Unit,
    qualifiers: Qualifiers,
    excerpt: &str,
) -> Fact {
    Fact {
        subject_id: VariantId::new("sony-a6700").unwrap(),
        predicate,
        value,
        unit,
        qualifiers,
        source_id: "synthetic-sony-a6700-spec-snapshot".into(),
        source_excerpt: excerpt.into(),
        observed_at: Timestamp::parse("2026-11-28").unwrap(),
    }
}

fn weight_fact(grams: f64, includes_battery: Option<bool>, excerpt: &str) -> Fact {
    fact(
        Predicate::Weight,
        Scalar::Number(grams),
        Unit::Gram,
        Qualifiers {
            includes_battery,
            includes_lens: None,
            measurement_standard: None,
        },
        excerpt,
    )
}

#[test]
fn accepts_an_exact_excerpt_from_the_synthetic_spec_snapshot() {
    let excerpt = "Body weight (including battery and memory card): 493 g (17.4 oz)";
    let validated = validate_excerpt(&weight_fact(493.0, Some(true), excerpt), SNAPSHOT)
        .expect("an excerpt that occurs verbatim must validate");

    assert_eq!(validated.excerpt, excerpt);
    assert_eq!(validated.matched, "493 g");
}

#[test]
fn accepts_the_same_excerpt_with_different_whitespace_case_and_curly_quotes() {
    let excerpt = "\"Body weight\" (INCLUDING BATTERY AND MEMORY CARD):\n\t493 G";
    let validated = validate_excerpt(&weight_fact(493.0, Some(true), excerpt), SNAPSHOT)
        .expect("whitespace, case and curly quotes must not change an occurrence");

    assert_eq!(normalize_text(&validated.excerpt), normalize_text(excerpt));
    assert!(
        validated.excerpt.starts_with('“'),
        "the locator must keep the stored curly quote, got {}",
        validated.excerpt
    );
    assert_eq!(validated.matched, "493 g");
}

#[test]
fn rejects_a_fabricated_excerpt_not_in_the_document() {
    let excerpt = "Weight (including battery and memory card): 480 g";
    let error = validate_excerpt(&weight_fact(480.0, Some(true), excerpt), SNAPSHOT)
        .expect_err("an excerpt that does not occur must be rejected");

    assert!(
        matches!(error, ExcerptError::ExcerptNotFound),
        "a fabricated excerpt is not a value problem, got {error:?}"
    );
    assert!(error.to_string().contains("does not occur"), "{error}");
}

#[test]
fn rejects_a_real_excerpt_that_does_not_contain_the_facts_value() {
    let excerpt = "Shipping weight (packaging included): 449 g";
    let error = validate_excerpt(&weight_fact(493.0, Some(true), excerpt), SNAPSHOT)
        .expect_err("a real excerpt with another value must be rejected");

    assert!(
        matches!(error, ExcerptError::ValueMissing { .. }),
        "the excerpt occurs but states 449 g, not 493 g, got {error:?}"
    );
    assert!(error.to_string().contains("493 g"), "{error}");
}

#[test]
fn accepts_when_the_excerpt_states_the_value_in_another_unit() {
    let excerpt = "Body weight in imperial units: 17.4 oz";
    let validated = validate_excerpt(&weight_fact(493.0, Some(true), excerpt), SNAPSHOT)
        .expect("17.4 oz is the same physical weight as 493 g");

    assert_eq!(validated.matched, "17.4 oz");
}

#[test]
fn preserves_the_snapshot_locator_and_rejects_wrong_model_or_qualifier_scope() {
    let excerpt = "Weight (without battery or memory card): 410 g";
    let validated = validate_excerpt(&weight_fact(410.0, Some(false), excerpt), SNAPSHOT)
        .expect("the exact excerpt must validate");
    let sliced: String = SNAPSHOT
        .chars()
        .skip(validated.locator.start as usize)
        .take((validated.locator.end - validated.locator.start) as usize)
        .collect();
    assert_eq!(sliced, excerpt, "the locator must slice the stored text");
    assert!(
        validated.locator.start > 0,
        "the excerpt is not at offset 0"
    );

    let wrong_model = weight_fact(
        493.0,
        Some(true),
        "Sony a6600 body weight (including battery and memory card): 493 g",
    );
    let error = validate_excerpt(&wrong_model, SNAPSHOT)
        .expect_err("a value match for another model must be rejected");
    assert!(
        matches!(error, ExcerptError::WrongSubject { .. }),
        "the excerpt names the a6600, not the a6700, got {error:?}"
    );
    assert!(error.to_string().contains("a6600"), "{error}");

    let ambiguous_model = weight_fact(
        493.0,
        Some(true),
        "Sony a6700 and Sony a6600 body weight comparison: 493 g",
    );
    let error = validate_excerpt(&ambiguous_model, SNAPSHOT)
        .expect_err("a value shared by two models cannot be attributed to the subject");
    assert!(
        matches!(error, ExcerptError::WrongSubject { .. }),
        "an excerpt naming another model must not pass on a coincidental value, got {error:?}"
    );

    let wrong_scope = weight_fact(
        410.0,
        Some(false),
        "Body weight (including battery and memory card): 410 g",
    );
    let error = validate_excerpt(&wrong_scope, SNAPSHOT)
        .expect_err("the same value under the wrong qualifier scope must be rejected");
    assert!(
        matches!(error, ExcerptError::WrongQualifierScope { .. }),
        "the fact says without battery but the excerpt says including battery, got {error:?}"
    );
    assert!(error.to_string().contains("includes_battery"), "{error}");

    let spanning = weight_fact(
        410.0,
        Some(true),
        "Weight (including battery and memory card): 493 g\nWeight (without battery or memory card): 410 g",
    );
    let error = validate_excerpt(&spanning, SNAPSHOT)
        .expect_err("a value under two scopes cannot be attributed to the declared one");
    assert!(
        matches!(error, ExcerptError::WrongQualifierScope { .. }),
        "a two-row excerpt must not pass as one scope, got {error:?}"
    );
}

#[test]
fn validates_text_and_boolean_values_from_their_evidence_phrases() {
    let mount = fact(
        Predicate::LensMount,
        Scalar::Text("Sony E".into()),
        Unit::None,
        Qualifiers::default(),
        "Lens mount: Sony E",
    );
    let validated = validate_excerpt(&mount, SNAPSHOT).expect("the lens mount text occurs");
    assert_eq!(validated.matched, "sony e");

    let sealed = fact(
        Predicate::WeatherSealed,
        Scalar::Bool(true),
        Unit::None,
        Qualifiers::default(),
        "Weather-sealed: Yes",
    );
    validate_excerpt(&sealed, SNAPSHOT).expect("the synthetic sheet states weather sealing");

    let not_sealed = fact(
        Predicate::WeatherSealed,
        Scalar::Bool(false),
        Unit::None,
        Qualifiers::default(),
        "Weather-sealed: No",
    );
    validate_excerpt(&not_sealed, "Weather-sealed: No").expect("a negated phrase states false");
}

fn subject_fact(
    subject: &str,
    source: &str,
    predicate: Predicate,
    value: Scalar,
    unit: Unit,
    excerpt: &str,
) -> Fact {
    Fact {
        subject_id: VariantId::new(subject).unwrap(),
        predicate,
        value,
        unit,
        qualifiers: Qualifiers::default(),
        source_id: source.into(),
        source_excerpt: excerpt.into(),
        observed_at: Timestamp::parse("2026-11-28").unwrap(),
    }
}

fn canon_fact(predicate: Predicate, value: Scalar, unit: Unit, excerpt: &str) -> Fact {
    subject_fact(
        "canon-eos-r6",
        "synthetic-canon-eos-r6-spec-snapshot",
        predicate,
        value,
        unit,
        excerpt,
    )
}

fn a6700_fact(predicate: Predicate, value: Scalar, unit: Unit, excerpt: &str) -> Fact {
    subject_fact(
        "sony-a6700",
        "synthetic-sony-a6700-spec-snapshot",
        predicate,
        value,
        unit,
        excerpt,
    )
}

#[test]
fn rejects_a_wrong_subject_when_the_fact_is_not_a_sony_alpha_model() {
    let fujifilm = "Fujifilm X-T5 body weight (including battery and memory card): 680 g";
    let error = validate_excerpt(
        &canon_fact(
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            fujifilm,
        ),
        CANON,
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a matching value on another brand's row must not verify a Canon fact, got {error:?}"
    );
    assert!(
        error.is_some_and(|error| error.to_string().contains("fujifilm")),
        "the rejection must name the brand the excerpt states"
    );

    let sony = "Sony a6700 body weight (including battery and memory card): 680 g";
    let error = validate_excerpt(
        &canon_fact(Predicate::Weight, Scalar::Number(680.0), Unit::Gram, sony),
        CANON,
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a Sony row must not verify a Canon fact, got {error:?}"
    );

    let nikon = subject_fact(
        "nikon-zf",
        "synthetic-canon-eos-r6-spec-snapshot",
        Predicate::Weight,
        Scalar::Number(680.0),
        Unit::Gram,
        sony,
    );
    let error = validate_excerpt(&nikon, CANON).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a subject id without model digits must not borrow another brand's fact, got {error:?}"
    );
}

#[test]
fn rejects_a_matching_value_from_another_predicates_clause() {
    let both = "SYNTHETIC.\nContinuous shooting: 12 fps\n4K video: 60 fps";
    let burst = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(12.0),
        Unit::Fps,
        "Continuous shooting: 12 fps",
    );
    validate_excerpt(&burst, both).expect("the burst rate is stated in its own clause");
    let video = canon_fact(
        Predicate::MaxVideoFps4k,
        Scalar::Number(60.0),
        Unit::Fps,
        "4K video: 60 fps",
    );
    validate_excerpt(&video, both).expect("the 4K frame rate is stated in its own clause");

    let borrowed_burst = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(60.0),
        Unit::Fps,
        "4K video: 60 fps",
    );
    let error = validate_excerpt(&borrowed_burst, both).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "a 4K video frame rate is not the continuous shooting rate, got {error:?}"
    );
    assert!(
        error.is_some_and(|error| error.to_string().contains("continuous_fps")),
        "the rejection must name the fact's predicate"
    );
    let borrowed_video = canon_fact(
        Predicate::MaxVideoFps4k,
        Scalar::Number(12.0),
        Unit::Fps,
        "Continuous shooting: 12 fps",
    );
    let error = validate_excerpt(&borrowed_video, both).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "a burst rate is not a 4K video frame rate, got {error:?}"
    );
}

#[test]
fn rejects_a_multiline_excerpt_whose_value_belongs_to_another_row() {
    let rows = "SYNTHETIC.\nContinuous shooting: 10 fps\n4K video: 60 fps";
    let burst = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(10.0),
        Unit::Fps,
        "Continuous shooting: 10 fps",
    );
    let validated = validate_excerpt(&burst, rows).expect("the burst row states 10 fps");
    assert_eq!(validated.matched, "10 fps");

    let borrowed = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(60.0),
        Unit::Fps,
        "Continuous shooting: 10 fps\n4K video: 60 fps",
    );
    let error = validate_excerpt(&borrowed, rows).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "a two-row excerpt must not borrow the video row's 60 fps, got {error:?}"
    );
}

#[test]
fn rejects_a_different_model_of_the_same_brand() {
    let zv = "Sony ZV-E10 body weight (including battery and memory card): 680 g";
    let error = validate_excerpt(&weight_fact(680.0, Some(true), zv), CANON).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "another Sony model must not verify the a6700, got {error:?}"
    );

    let z9 = "Nikon Z9 body weight (including battery and memory card): 680 g";
    let zf = subject_fact(
        "nikon-zf",
        "synthetic-canon-eos-r6-spec-snapshot",
        Predicate::Weight,
        Scalar::Number(680.0),
        Unit::Gram,
        z9,
    );
    let error = validate_excerpt(&zf, CANON).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a Z9 row must not verify a Zf fact, got {error:?}"
    );
}

#[test]
fn a_row_naming_no_model_is_confirmed_by_the_heading_above_it() {
    // The table's own heading names the camera, so its rows need not repeat the model name.
    let heading = "Sony α6700 (ILCE-6700) — synthetic specification sheet";
    let row = "Weight (without battery or memory card): 410 g";
    let validated =
        validate_excerpt_under(&weight_fact(410.0, Some(false), row), SNAPSHOT, heading)
            .expect("the row's heading names the fact's camera");
    assert_eq!(
        validated.attribution,
        SubjectAttribution::Confirmed,
        "a row under its own camera's heading is confirmed by it"
    );

    // The same kind of row under another camera's heading is not this camera's fact.
    let validated = validate_excerpt_under(
        &canon_fact(
            Predicate::Weight,
            Scalar::Number(598.0),
            Unit::Gram,
            "Body weight (without battery or memory card): 598 g",
        ),
        CANON,
        "Sony α6700 — synthetic specification sheet",
    )
    .expect("the row still states the fact's value");
    assert_eq!(
        validated.attribution,
        SubjectAttribution::NotStated,
        "another camera's heading never confirms this row"
    );

    // A heading with no model name confirms nothing.
    let validated = validate_excerpt_under(&weight_fact(410.0, Some(false), row), SNAPSHOT, "")
        .expect("the row still states the fact's value");
    assert_eq!(validated.attribution, SubjectAttribution::NotStated);
}

#[test]
fn states_subject_attribution_instead_of_silently_accepting_an_unattributed_excerpt() {
    let bare = "Body weight (including battery and memory card): 680 g";
    let validated = validate_excerpt(
        &canon_fact(Predicate::Weight, Scalar::Number(680.0), Unit::Gram, bare),
        CANON,
    )
    .expect("a row that names no model still states the fact's value");
    assert_eq!(
        validated.attribution,
        SubjectAttribution::NotStated,
        "an excerpt that names no subject identity must not be reported as attributed"
    );

    let mount = canon_fact(
        Predicate::LensMount,
        Scalar::Text("Canon RF".into()),
        Unit::None,
        "Lens mount: Canon RF",
    );
    let validated = validate_excerpt(&mount, CANON).expect("the mount row names the brand");
    assert_eq!(
        validated.attribution,
        SubjectAttribution::BrandOnly,
        "a brand alone is not model attribution"
    );

    let model_row = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(12.0),
        Unit::Fps,
        "Canon EOS R6 continuous shooting: 12 fps",
    );
    let validated = validate_excerpt(&model_row, CANON).expect("the row names the model");
    assert_eq!(validated.attribution, SubjectAttribution::Confirmed);

    let sony = validate_excerpt(
        &weight_fact(
            493.0,
            Some(true),
            "Body weight (including battery and memory card): 493 g",
        ),
        SNAPSHOT,
    )
    .expect("the Sony row states the fact's value");
    assert_eq!(sony.attribution, SubjectAttribution::NotStated);
}

#[test]
fn rejects_a_proposal_that_erases_the_snapshot_row_boundary() {
    let source = "SYNTHETIC.\nContinuous shooting: 10 fps\n4K video: 60 fps";
    let erased = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(60.0),
        Unit::Fps,
        "Continuous shooting: 10 fps 4K video: 60 fps",
    );
    let error = validate_excerpt(&erased, source).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "the snapshot rows, not the proposed spacing, decide the label, got {error:?}"
    );

    let kept = canon_fact(
        Predicate::ContinuousFps,
        Scalar::Number(10.0),
        Unit::Fps,
        "Continuous shooting: 10 fps",
    );
    let validated = validate_excerpt(&kept, source).expect("the burst row states 10 fps");
    assert_eq!(validated.matched, "10 fps");

    let video = canon_fact(
        Predicate::MaxVideoFps4k,
        Scalar::Number(60.0),
        Unit::Fps,
        "4K video: 60 fps",
    );
    validate_excerpt(&video, source).expect("the video row states 60 fps");
}

#[test]
fn rejects_a_single_row_that_names_two_predicates() {
    let row = "SYNTHETIC. Sony a6700 continuous shooting: 10 fps; 4K video: 60 fps";
    let proposed = "Sony a6700 continuous shooting: 10 fps; 4K video: 60 fps";
    let borrowed = a6700_fact(
        Predicate::ContinuousFps,
        Scalar::Number(60.0),
        Unit::Fps,
        proposed,
    );
    let error = validate_excerpt(&borrowed, row).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "a row that names two predicates cannot attribute either value, got {error:?}"
    );

    let burst = a6700_fact(
        Predicate::ContinuousFps,
        Scalar::Number(10.0),
        Unit::Fps,
        proposed,
    );
    let error = validate_excerpt(&burst, row).err();
    assert!(
        matches!(error, Some(ExcerptError::WrongPredicateContext { .. })),
        "the burst value is just as unattributable on a two-predicate row, got {error:?}"
    );

    let burst_row = "SYNTHETIC. Sony a6700 continuous shooting: 10 fps";
    let validated = validate_excerpt(
        &a6700_fact(
            Predicate::ContinuousFps,
            Scalar::Number(10.0),
            Unit::Fps,
            "Sony a6700 continuous shooting: 10 fps",
        ),
        burst_row,
    )
    .expect("a labelled burst row states 10 fps");
    assert_eq!(validated.matched, "10 fps");
    let video_row = "SYNTHETIC. Sony a6700 4K video: 60 fps";
    validate_excerpt(
        &a6700_fact(
            Predicate::MaxVideoFps4k,
            Scalar::Number(60.0),
            Unit::Fps,
            "Sony a6700 4K video: 60 fps",
        ),
        video_row,
    )
    .expect("a labelled video row states 60 fps");
}

#[test]
fn binds_boolean_negation_to_weather_sealing_language() {
    let battery = "SYNTHETIC. Sony a6700 has no battery included";
    let error = validate_excerpt(
        &a6700_fact(
            Predicate::WeatherSealed,
            Scalar::Bool(false),
            Unit::None,
            "Sony a6700 has no battery included",
        ),
        battery,
    )
    .err();
    assert!(
        error.is_some(),
        "an unrelated negative cannot state that weather sealing is absent, got {error:?}"
    );

    let sealed_row = "SYNTHETIC. Sony a6700 is weather sealed, no battery included";
    let sealed = a6700_fact(
        Predicate::WeatherSealed,
        Scalar::Bool(true),
        Unit::None,
        "Sony a6700 is weather sealed, no battery included",
    );
    validate_excerpt(&sealed, sealed_row).expect("sealing text with a battery note is sealed");
    let not_sealed = a6700_fact(
        Predicate::WeatherSealed,
        Scalar::Bool(false),
        Unit::None,
        "Sony a6700 is weather sealed, no battery included",
    );
    let error = validate_excerpt(&not_sealed, sealed_row).err();
    assert!(
        error.is_some(),
        "a battery note does not negate sealing, got {error:?}"
    );

    let denied_row = "SYNTHETIC. Sony a6700 is not weather sealed";
    validate_excerpt(
        &a6700_fact(
            Predicate::WeatherSealed,
            Scalar::Bool(false),
            Unit::None,
            "Sony a6700 is not weather sealed",
        ),
        denied_row,
    )
    .expect("negated sealing language states false");
}

#[test]
fn rejects_a_comparison_row_that_names_the_subject_and_another_model() {
    let row = "SYNTHETIC. Sony a6700 and Sony ZV-E10 body weight (including battery and memory card): 680 g";
    let error = validate_excerpt(
        &weight_fact(
            680.0,
            Some(true),
            "Sony a6700 and Sony ZV-E10 body weight (including battery and memory card): 680 g",
        ),
        row,
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a value shared by the subject and another model cannot be attributed, got {error:?}"
    );
}

#[test]
fn a_magnitude_with_a_weight_unit_is_not_a_video_label() {
    let source = "SYNTHETIC. Body weight (including battery and memory card): 1080 oz";
    let weight = canon_fact(
        Predicate::Weight,
        Scalar::Number(
            normalize_quantity(1080.0, Unit::Ounce, Predicate::Weight)
                .unwrap()
                .value,
        ),
        Unit::Gram,
        "Body weight (including battery and memory card): 1080 oz",
    );
    let validated =
        validate_excerpt(&weight, source).expect("1080 oz is a weight, not a 1080 video");
    assert_eq!(validated.matched, "1080 oz");
}

proptest! {
    #[test]
    fn equivalent_unit_spellings_always_validate(ounces in 0.1f64..2_000.0) {
        let ounces = (ounces * 10.0).round() / 10.0;
        let grams = normalize_quantity(ounces, Unit::Ounce, Predicate::Weight).unwrap().value;
        let excerpt = format!("Body weight (including battery and memory card): {ounces} oz");
        let source = format!("SYNTHETIC. {excerpt}");
        let validated = validate_excerpt(&weight_fact(grams, Some(true), &excerpt), &source)
            .expect("an equivalent unit spelling must validate");
        prop_assert_eq!(validated.matched, format!("{ounces} oz"));
    }

    #[test]
    fn qualifier_scope_mismatches_never_validate(grams in 1u32..10_000, with_battery in any::<bool>()) {
        let stated = if with_battery { "including battery" } else { "without battery" };
        let excerpt = format!("Body weight ({stated}): {grams} g");
        let source = format!("SYNTHETIC. {excerpt}");
        let matching = weight_fact(grams as f64, Some(with_battery), &excerpt);
        prop_assert!(validate_excerpt(&matching, &source).is_ok());
        let mismatched = weight_fact(grams as f64, Some(!with_battery), &excerpt);
        let rejected = matches!(
            validate_excerpt(&mismatched, &source),
            Err(ExcerptError::WrongQualifierScope { .. })
        );
        prop_assert!(rejected);
    }

    #[test]
    fn excerpt_variants_never_change_a_valid_match(
        padding in "[ \\t\\n]{1,3}",
        upper in any::<bool>(),
    ) {
        let excerpt = format!("Body weight{padding}(including battery and memory card): 493 g");
        let excerpt = if upper { excerpt.to_uppercase() } else { excerpt };
        let source = "SYNTHETIC. Body weight (including battery and memory card): 493 g";
        let validated = validate_excerpt(&weight_fact(493.0, Some(true), &excerpt), source)
            .expect("a typography variant must still validate");
        prop_assert_eq!(validated.matched, "493 g");
        prop_assert_eq!(normalize_text(&validated.excerpt), normalize_text(&excerpt));
    }
}

#[test]
fn weather_sealing_needs_a_sealing_statement_not_a_generic_word() {
    let generic = "SYNTHETIC. Sony a6700 test weather: sunny";
    let error = validate_excerpt(
        &a6700_fact(
            Predicate::WeatherSealed,
            Scalar::Bool(true),
            Unit::None,
            "Sony a6700 test weather: sunny",
        ),
        generic,
    )
    .err();
    assert!(
        error.is_some(),
        "the word weather alone is not a sealing statement, got {error:?}"
    );

    for row in [
        "SYNTHETIC. Sony a6700 is sealed against dust and moisture",
        "SYNTHETIC. Sony a6700 is resistant to rain",
        "SYNTHETIC. Sony a6700 is dust and splash resistant",
    ] {
        let proposed = row.trim_start_matches("SYNTHETIC. ");
        let sealed = a6700_fact(
            Predicate::WeatherSealed,
            Scalar::Bool(true),
            Unit::None,
            proposed,
        );
        validate_excerpt(&sealed, row).unwrap_or_else(|error| {
            panic!("{proposed} states sealing, got {error}");
        });
        let not_sealed = a6700_fact(
            Predicate::WeatherSealed,
            Scalar::Bool(false),
            Unit::None,
            proposed,
        );
        assert!(
            validate_excerpt(&not_sealed, row).is_err(),
            "{proposed} must not validate as not sealed"
        );
    }
}

#[test]
fn keeps_the_whole_model_designator_of_a_hyphenated_id() {
    let xt5 = "SYNTHETIC. Fujifilm X-T5 weight: 680 g";
    let x_t5 = subject_fact(
        "fujifilm-x-t5",
        "synthetic-fujifilm",
        Predicate::Weight,
        Scalar::Number(680.0),
        Unit::Gram,
        "Fujifilm X-T5 weight: 680 g",
    );
    let validated = validate_excerpt(&x_t5, xt5).expect("the X-T5 row names the subject model");
    assert_eq!(validated.attribution, SubjectAttribution::Confirmed);
    let compact = subject_fact(
        "fujifilm-x-t5",
        "synthetic-fujifilm",
        Predicate::Weight,
        Scalar::Number(680.0),
        Unit::Gram,
        "Fujifilm XT5 weight: 680 g",
    );
    validate_excerpt(&compact, "SYNTHETIC. Fujifilm XT5 weight: 680 g")
        .expect("XT5 without the hyphen is the same model");

    let gfx = "SYNTHETIC. Fujifilm GFX-T5 weight: 680 g";
    let error = validate_excerpt(
        &subject_fact(
            "fujifilm-x-t5",
            "synthetic-fujifilm",
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            "Fujifilm GFX-T5 weight: 680 g",
        ),
        gfx,
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "GFX-T5 is not the X-T5, got {error:?}"
    );

    let zf = "SYNTHETIC. Nikon Zf weight: 680 g";
    let validated = validate_excerpt(
        &subject_fact(
            "nikon-zf",
            "synthetic-nikon",
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            "Nikon Zf weight: 680 g",
        ),
        zf,
    )
    .expect("the Zf row names the subject model");
    assert_eq!(
        validated.attribution,
        SubjectAttribution::Confirmed,
        "an alphabetic model named exactly is confirmed, not merely brand-only"
    );
    let error = validate_excerpt(
        &subject_fact(
            "nikon-zf",
            "synthetic-nikon",
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            "Nikon Z9 weight: 680 g",
        ),
        "SYNTHETIC. Nikon Z9 weight: 680 g",
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a Z9 row is not the Zf, got {error:?}"
    );
}

#[test]
fn rejects_a_comparison_without_the_brand() {
    let row = "SYNTHETIC. a6700 and ZV-E10 weight: 680 g";
    let error = validate_excerpt(
        &a6700_fact(
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            "a6700 and ZV-E10 weight: 680 g",
        ),
        row,
    )
    .err();
    assert!(
        matches!(error, Some(ExcerptError::WrongSubject { .. })),
        "a comparison row cannot confirm the subject just because it omits the brand, got {error:?}"
    );

    let alone = "SYNTHETIC. a6700 weight: 680 g";
    let validated = validate_excerpt(
        &a6700_fact(
            Predicate::Weight,
            Scalar::Number(680.0),
            Unit::Gram,
            "a6700 weight: 680 g",
        ),
        alone,
    )
    .expect("the subject model alone confirms");
    assert_eq!(validated.attribution, SubjectAttribution::Confirmed);
}
