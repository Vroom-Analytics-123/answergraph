//! Story 3.1: the deterministic clarification engine (AD-8 `resolve_intent`).
//!
//! Public-contract tests only: category, budget, fixed-option questions, defaults,
//! determinism and the unsupported-category result. No provider, clock or I/O.

use answergraph_core::clarify::{
    Category, Constraints, IntentAnswer, IntentError, IntentRequest, IntentStatus, PrimaryUse,
    Priority, QuestionId, resolve_intent,
};

fn request(
    intent: &str,
    answers: Vec<(QuestionId, &str)>,
    skipped: Vec<QuestionId>,
) -> IntentRequest {
    IntentRequest {
        intent: intent.into(),
        answers: answers
            .into_iter()
            .map(|(question, value)| IntentAnswer {
                question,
                value: value.into(),
            })
            .collect(),
        skipped,
    }
}

fn constraints(intent: &str) -> Constraints {
    resolve_intent(&request(intent, vec![], vec![]))
        .unwrap()
        .constraints
        .expect("a supported category always has constraints")
}

#[test]
fn hiking_camera_intent_pre_answers_category_budget_and_use() {
    let resolved = resolve_intent(&request(
        "hiking camera under $1,000, mostly video",
        vec![],
        vec![],
    ))
    .unwrap();

    assert_eq!(resolved.status, IntentStatus::NeedsClarification);
    assert_eq!(resolved.category, Some(Category::Cameras));
    let constraints = resolved.constraints.unwrap();
    assert_eq!(constraints.category, Category::Cameras);
    assert_eq!(constraints.budget_max_usd_cents, Some(100_000));
    assert_eq!(constraints.primary_use, Some(PrimaryUse::Video));
    assert_eq!(constraints.priority, None);
    // Supplied constraints are never asked again; only the missing one is.
    let asked: Vec<QuestionId> = resolved
        .questions
        .iter()
        .map(|question| question.id)
        .collect();
    assert_eq!(asked, vec![QuestionId::Priority]);
}

#[test]
fn camera_questions_are_at_most_three_with_fixed_options() {
    let resolved = resolve_intent(&request("I need a camera for hiking", vec![], vec![])).unwrap();
    let asked: Vec<QuestionId> = resolved
        .questions
        .iter()
        .map(|question| question.id)
        .collect();
    assert_eq!(
        asked,
        vec![
            QuestionId::Budget,
            QuestionId::PrimaryUse,
            QuestionId::Priority
        ]
    );
    assert!(resolved.questions.len() <= 3);
    for question in &resolved.questions {
        assert!(
            question.options.len() >= 2,
            "{} needs fixed options",
            question.prompt
        );
        for option in &question.options {
            assert!(!option.value.is_empty());
            assert!(!option.label.is_empty());
        }
    }
    // The option sets are fixed, not generated per call.
    let again = resolve_intent(&request("I need a camera for hiking", vec![], vec![])).unwrap();
    assert_eq!(resolved.questions, again.questions);
    // Every declared option is a valid answer for its question.
    for question in &resolved.questions {
        for option in &question.options {
            let answered = resolve_intent(&request(
                "I need a camera for hiking",
                vec![(question.id, option.value)],
                vec![],
            ))
            .unwrap();
            assert!(
                !answered
                    .questions
                    .iter()
                    .any(|asked| asked.id == question.id),
                "answering {:?} with {} should stop asking it",
                question.id,
                option.value
            );
        }
    }
}

#[test]
fn skipping_every_question_yields_documented_defaults() {
    let resolved = resolve_intent(&request(
        "camera",
        vec![],
        vec![
            QuestionId::Budget,
            QuestionId::PrimaryUse,
            QuestionId::Priority,
        ],
    ))
    .unwrap();

    assert_eq!(resolved.status, IntentStatus::Ready);
    assert!(resolved.questions.is_empty());
    let constraints = resolved.constraints.unwrap();
    assert_eq!(constraints.budget_max_usd_cents, None);
    assert_eq!(constraints.primary_use, None);
    assert_eq!(constraints.priority, None);
    let documented: Vec<QuestionId> = resolved.assumptions.iter().map(|a| a.question).collect();
    assert_eq!(
        documented,
        vec![
            QuestionId::Budget,
            QuestionId::PrimaryUse,
            QuestionId::Priority
        ]
    );
    for assumption in &resolved.assumptions {
        assert!(!assumption.note.trim().is_empty());
    }
}

#[test]
fn explicit_priority_phrases_are_recognized_and_ambiguous_ones_are_asked() {
    let low_light = resolve_intent(&request(
        "camera for video, my top priority is low light",
        vec![],
        vec![],
    ))
    .unwrap();
    assert_eq!(
        low_light.constraints.unwrap().priority,
        Some(Priority::LowLight)
    );
    assert!(
        !low_light
            .questions
            .iter()
            .any(|question| question.id == QuestionId::Priority)
    );

    assert_eq!(
        constraints("camera under $1,000 with great image quality").priority,
        Some(Priority::ImageQuality)
    );
    assert_eq!(
        constraints("a portable camera for hiking").priority,
        Some(Priority::Portability)
    );
    assert_eq!(
        constraints("camera with good video quality").priority,
        Some(Priority::VideoQuality)
    );

    // Two different priorities in one sentence are ambiguous, so the question stays.
    let ambiguous = resolve_intent(&request(
        "portable camera with great image quality",
        vec![],
        vec![],
    ))
    .unwrap();
    assert_eq!(ambiguous.constraints.unwrap().priority, None);
    assert!(
        ambiguous
            .questions
            .iter()
            .any(|question| question.id == QuestionId::Priority)
    );
}

#[test]
fn an_overflowing_amount_is_consumed_once_and_rejected() {
    let resolved = resolve_intent(&request(
        "camera under 999999999999999999999999999999 usd",
        vec![],
        vec![],
    ))
    .unwrap();
    assert_eq!(resolved.constraints.unwrap().budget_max_usd_cents, None);
    assert!(
        resolved
            .questions
            .iter()
            .any(|question| question.id == QuestionId::Budget)
    );

    // A rejected amount is consumed once, so a later valid amount still counts.
    assert_eq!(
        constraints("camera $999999999999999999999999999999 or $800").budget_max_usd_cents,
        Some(80_000)
    );
}

#[test]
fn an_answer_wins_over_a_skip_for_the_same_question() {
    let resolved = resolve_intent(&request(
        "camera",
        vec![(QuestionId::Budget, "500")],
        vec![QuestionId::Budget],
    ))
    .unwrap();

    assert_eq!(
        resolved.constraints.unwrap().budget_max_usd_cents,
        Some(50_000)
    );
    assert!(
        !resolved
            .assumptions
            .iter()
            .any(|assumption| assumption.question == QuestionId::Budget)
    );
}

#[test]
fn identical_inputs_yield_deep_equal_constraints() {
    let first = resolve_intent(&request(
        "hiking camera under $1,000, mostly video",
        vec![],
        vec![],
    ))
    .unwrap();
    let second = resolve_intent(&request(
        "hiking camera under $1,000, mostly video",
        vec![],
        vec![],
    ))
    .unwrap();
    assert_eq!(first, second);

    // Answer order is not part of the result.
    let ordered = resolve_intent(&request(
        "hiking camera under $1,000, mostly video",
        vec![
            (QuestionId::Budget, "1000"),
            (QuestionId::Priority, "portability"),
        ],
        vec![],
    ))
    .unwrap();
    let reordered = resolve_intent(&request(
        "hiking camera under $1,000, mostly video",
        vec![
            (QuestionId::Priority, "portability"),
            (QuestionId::Budget, "1000"),
        ],
        vec![],
    ))
    .unwrap();
    assert_eq!(ordered, reordered);
    assert_eq!(ordered.status, IntentStatus::Ready);
}

#[test]
fn best_blender_is_an_unsupported_category() {
    let resolved = resolve_intent(&request("best blender", vec![], vec![])).unwrap();

    assert_eq!(resolved.status, IntentStatus::UnsupportedCategory);
    assert_eq!(resolved.category, None);
    assert!(resolved.constraints.is_none());
    assert!(resolved.questions.is_empty());
    assert!(resolved.assumptions.is_empty());
    assert!(
        resolved
            .coverage_note
            .unwrap()
            .to_lowercase()
            .contains("cameras")
    );
}

#[test]
fn makes_zero_ember_client_calls() {
    // The engine is pure: the core crate has no runtime provider dependency, so
    // resolve_intent cannot reach Ember even indirectly.
    let manifest = include_str!("../Cargo.toml");
    let runtime_dependencies = manifest.split("[dev-dependencies]").next().unwrap();
    assert!(
        !runtime_dependencies.contains("providers"),
        "the deterministic engine must not link a provider"
    );
    let resolved = resolve_intent(&request("camera under $800", vec![], vec![])).unwrap();
    assert_eq!(
        resolved.constraints.unwrap().budget_max_usd_cents,
        Some(80_000)
    );
}

#[test]
fn budget_parsing_uses_commas_k_suffix_and_the_ceiling() {
    let cases = [
        ("camera under $1,000", Some(100_000)),
        ("camera under $1.5k", Some(150_000)),
        ("camera between $500 and $1,200", Some(120_000)),
        ("camera under $999.99", Some(99_999)),
        ("camera up to 900 usd", Some(90_000)),
        ("camera", None),
        // A representable magnitude is kept; an unrepresentable one is rejected, not
        // panicked on and not rescanned into a smaller number.
        ("camera $9999999k", Some(999_999_900_000)),
        ("camera under 999999999999999999999999999999 usd", None),
    ];
    for (intent, expected) in cases {
        assert_eq!(
            constraints(intent).budget_max_usd_cents,
            expected,
            "{intent}"
        );
    }
    // A bare number without a currency marker is not guessed as a budget.
    let bare = resolve_intent(&request("camera for 2 people", vec![], vec![])).unwrap();
    assert_eq!(bare.constraints.unwrap().budget_max_usd_cents, None);
    assert!(
        bare.questions
            .iter()
            .any(|question| question.id == QuestionId::Budget)
    );
}

#[test]
fn the_budget_ceiling_keeps_the_stated_cents() {
    // A stated ceiling is preserved to the cent; it is never rounded up to whole dollars.
    assert_eq!(
        constraints("camera under $999.99").budget_max_usd_cents,
        Some(99_999)
    );
    assert_eq!(
        constraints("camera under $1,000.00").budget_max_usd_cents,
        Some(100_000)
    );
    assert_eq!(
        constraints("camera under $1,000.01").budget_max_usd_cents,
        Some(100_001)
    );
    // A third decimal is truncated, never rounded up past the stated ceiling.
    assert_eq!(
        constraints("camera under $999.995").budget_max_usd_cents,
        Some(99_999)
    );
}

#[test]
fn primary_use_detection_distinguishes_video_photos_and_hybrid() {
    assert_eq!(
        constraints("camera mostly for video").primary_use,
        Some(PrimaryUse::Video)
    );
    assert_eq!(
        constraints("camera for stills and prints").primary_use,
        Some(PrimaryUse::Photos)
    );
    assert_eq!(
        constraints("camera for photos and video").primary_use,
        Some(PrimaryUse::Hybrid)
    );
    assert_eq!(constraints("camera").primary_use, None);
}

#[test]
fn answers_are_normalized_against_the_fixed_options() {
    let resolved = resolve_intent(&request(
        "camera",
        vec![
            (QuestionId::Budget, " Under $1,000 "),
            (QuestionId::PrimaryUse, "VIDEO"),
            (QuestionId::Priority, "low light"),
        ],
        vec![],
    ))
    .unwrap();

    let constraints = resolved.constraints.unwrap();
    assert_eq!(constraints.budget_max_usd_cents, Some(100_000));
    assert_eq!(constraints.primary_use, Some(PrimaryUse::Video));
    assert_eq!(constraints.priority, Some(Priority::LowLight));
    assert_eq!(resolved.status, IntentStatus::Ready);
}

#[test]
fn answers_must_be_declared_options_and_may_not_repeat() {
    let invalid = resolve_intent(&request(
        "camera",
        vec![(QuestionId::Budget, "999")],
        vec![],
    ))
    .unwrap_err();
    assert!(matches!(
        invalid,
        IntentError::InvalidAnswer {
            question: QuestionId::Budget,
            ..
        }
    ));
    assert_eq!(invalid.kind(), "invalid_answer");

    let unknown_priority = resolve_intent(&request(
        "camera",
        vec![(QuestionId::Priority, "video")],
        vec![],
    ))
    .unwrap_err();
    assert!(matches!(
        unknown_priority,
        IntentError::InvalidAnswer {
            question: QuestionId::Priority,
            ..
        }
    ));

    let repeated = resolve_intent(&request(
        "camera",
        vec![(QuestionId::Budget, "500"), (QuestionId::Budget, "1000")],
        vec![],
    ))
    .unwrap_err();
    assert!(matches!(
        repeated,
        IntentError::DuplicateAnswer {
            question: QuestionId::Budget
        }
    ));
    assert_eq!(repeated.kind(), "duplicate_answer");
}
