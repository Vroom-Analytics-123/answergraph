//! Story 2.1: the bounded camera registry and its rights metadata.
//!
//! The registry is a proposal for human review, not a claim that any URL was
//! live-checked. Unknown rights are never treated as permission to retain or
//! redistribute a document.

use answergraph_sources::registry::{CorrectionKind, Registry, Review, Rights, SourceKind};

#[test]
fn every_evaluated_camera_has_classified_sources_with_publishers_and_origin_clusters() {
    let registry = Registry::proposed();
    assert!(
        !registry.cameras().is_empty(),
        "the bounded registry must name the cameras it evaluates"
    );

    for camera in registry.cameras() {
        assert!(
            !camera.subject.trim().is_empty() && !camera.label.trim().is_empty(),
            "every evaluated camera needs a stable subject and a readable label"
        );
        assert!(
            !camera.sources.is_empty(),
            "{} has no classified sources",
            camera.subject
        );
        for source in &camera.sources {
            assert!(
                !source.publisher.trim().is_empty(),
                "{} has a source without a publisher",
                camera.subject
            );
            assert!(
                !source.origin_cluster.trim().is_empty(),
                "{} has a source without an origin cluster",
                camera.subject
            );
            assert!(
                source.host().is_some(),
                "{} has a source with an invalid URL",
                camera.subject
            );
            assert!(
                matches!(
                    source.kind,
                    SourceKind::Manufacturer
                        | SourceKind::IndependentTest
                        | SourceKind::RetailerOffer
                ),
                "every source must be classified"
            );
        }
    }
}

#[test]
fn missing_coverage_is_explicit_for_each_camera() {
    let registry = Registry::proposed();
    let camera = |subject: &str| {
        registry
            .cameras()
            .iter()
            .find(|camera| camera.subject == subject)
            .unwrap_or_else(|| panic!("missing camera {subject}"))
    };

    assert!(
        camera("sony-a6700").gaps.is_empty(),
        "the tracer-bullet camera has all three source classes proposed"
    );
    assert!(
        camera("fujifilm-x-t5")
            .gaps
            .contains(&SourceKind::RetailerOffer),
        "a missing dated retailer offer must be disclosed, not invented"
    );
    assert!(
        camera("canon-eos-r10")
            .gaps
            .contains(&SourceKind::IndependentTest),
        "a missing independent test must be disclosed, not invented"
    );
    assert!(
        camera("canon-eos-r10")
            .gaps
            .contains(&SourceKind::RetailerOffer)
    );
}

#[test]
fn the_proposed_registry_is_pending_human_review_with_unknown_rights() {
    let registry = Registry::proposed();
    let sources = registry
        .cameras()
        .iter()
        .flat_map(|camera| camera.sources.iter())
        .collect::<Vec<_>>();
    assert!(!sources.is_empty());

    for source in &sources {
        assert_eq!(
            source.review,
            Review::Proposed,
            "{} must not be treated as human-approved",
            source.id
        );
        assert_eq!(
            source.rights,
            Rights::Unknown,
            "{} must not assume permission to retain content",
            source.id
        );
    }
    assert_eq!(
        registry.approved_sources().count(),
        0,
        "no source is approved until the human sanity check closes"
    );
    assert_eq!(registry.pending_review().count(), sources.len());
}

#[test]
fn unknown_rights_never_permit_retention_or_redistribution() {
    assert!(!Rights::Unknown.may_retain_snapshot());
    assert!(!Rights::Unknown.may_retain_excerpt());
    assert!(!Rights::Unknown.may_export_snapshot());
    assert!(!Rights::Unknown.may_redistribute());

    assert!(!Rights::ExcerptOnly.may_retain_snapshot());
    assert!(Rights::ExcerptOnly.may_retain_excerpt());
    assert!(!Rights::ExcerptOnly.may_export_snapshot());
    assert!(!Rights::ExcerptOnly.may_redistribute());

    assert!(Rights::SnapshotOk.may_retain_snapshot());
    assert!(Rights::SnapshotOk.may_retain_excerpt());
    assert!(Rights::SnapshotOk.may_export_snapshot());
    assert!(
        !Rights::SnapshotOk.may_redistribute(),
        "retaining a private snapshot is not a redistribution licence"
    );
}

#[test]
fn the_correction_scenario_is_a_proposed_offer_update_not_a_spec_contradiction() {
    let registry = Registry::proposed();
    let scenario = registry
        .correction_scenario()
        .expect("story 2.1 proposes a correction scenario for human review");
    assert_eq!(scenario.subject, "sony-a6700");
    assert_eq!(scenario.kind, CorrectionKind::OfferUpdate);
    assert_eq!(scenario.review, Review::Proposed);
    let description = scenario.description.to_ascii_lowercase();
    assert!(
        description.contains("offer update") && description.contains("not a spec contradiction"),
        "a dated offer change is an update, not a fabricated historical contradiction"
    );
}

#[test]
fn only_registered_hosts_are_allowlisted() {
    let registry = Registry::proposed();
    assert!(registry.allows_host("www.sony.com"));
    assert!(registry.allows_host("www.fujifilm.com"));
    assert!(registry.allows_host("www.bhphotovideo.com"));
    assert!(!registry.allows_host("evil.example"));
    assert!(!registry.allows_host("sony.com.evil.example"));
    assert!(!registry.allows_host("sub.www.sony.com"));
    assert_eq!(
        registry
            .entry_for_host("www.sony.com")
            .expect("registered host")
            .publisher,
        "Sony"
    );
}
