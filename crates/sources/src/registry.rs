//! The bounded camera registry: publishers, origin clusters and rights.
//!
//! This is the only acquisition list. There is no discovery or web search. Every
//! entry in [`Registry::proposed`] is a proposal for the human sanity check that
//! story 2.1 still needs; none is approved, and unknown rights never imply
//! permission to retain or redistribute a document.

use serde::{Deserialize, Serialize};
use std::fmt;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Manufacturer,
    IndependentTest,
    RetailerOffer,
    Community,
}

impl SourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manufacturer => "manufacturer",
            Self::IndependentTest => "independent_test",
            Self::RetailerOffer => "retailer_offer",
            Self::Community => "community",
        }
    }
}

/// What the registry is allowed to keep. Unknown is the safe default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rights {
    ExcerptOnly,
    SnapshotOk,
    Unknown,
}

impl Rights {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExcerptOnly => "excerpt_only",
            Self::SnapshotOk => "snapshot_ok",
            Self::Unknown => "unknown",
        }
    }

    pub const fn may_retain_snapshot(self) -> bool {
        matches!(self, Self::SnapshotOk)
    }

    pub const fn may_retain_excerpt(self) -> bool {
        matches!(self, Self::ExcerptOnly | Self::SnapshotOk)
    }

    /// Private snapshot export is narrower than retention and never a redistribution licence.
    pub const fn may_export_snapshot(self) -> bool {
        matches!(self, Self::SnapshotOk)
    }

    /// No source is licensed for public redistribution in story 2.1.
    pub const fn may_redistribute(self) -> bool {
        false
    }

    const fn restrictiveness(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::ExcerptOnly => 1,
            Self::SnapshotOk => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RightsError {
    UnknownNotPermitted,
    FullSnapshotNotPermitted,
    RedistributionNotPermitted,
}

impl fmt::Display for RightsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownNotPermitted => "unknown rights do not permit acquisition or retention",
            Self::FullSnapshotNotPermitted => {
                "these rights do not permit exporting a full snapshot"
            }
            Self::RedistributionNotPermitted => "these rights do not permit redistribution",
        })
    }
}

impl std::error::Error for RightsError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    Proposed,
    Approved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    pub id: String,
    pub url: String,
    pub publisher: String,
    pub origin_cluster: String,
    pub kind: SourceKind,
    pub rights: Rights,
    pub review: Review,
}

impl SourceEntry {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        url: impl Into<String>,
        publisher: impl Into<String>,
        origin_cluster: impl Into<String>,
        kind: SourceKind,
        rights: Rights,
        review: Review,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            publisher: publisher.into(),
            origin_cluster: origin_cluster.into(),
            kind,
            rights,
            review,
        }
    }

    /// The exact allowlisted host, normalized for comparison.
    pub fn host(&self) -> Option<String> {
        Url::parse(&self.url)
            .ok()
            .and_then(|url| url.host_str().map(normalize_host))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraCoverage {
    pub subject: String,
    pub label: String,
    pub sources: Vec<SourceEntry>,
    /// Source classes this camera does not cover yet. Disclosed, never invented.
    pub gaps: Vec<SourceKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionKind {
    /// A dated retailer offer changed. This is an update, not a historical contradiction.
    OfferUpdate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectionScenario {
    pub subject: String,
    pub kind: CorrectionKind,
    pub description: String,
    pub review: Review,
}

#[derive(Debug, Clone, Default)]
pub struct Registry {
    cameras: Vec<CameraCoverage>,
    correction: Option<CorrectionScenario>,
}

impl Registry {
    /// The bounded proposal for human review. No entry is live-checked or approved.
    pub fn proposed() -> Self {
        Self {
            cameras: vec![
                CameraCoverage {
                    subject: "sony-a6700".into(),
                    label: "Sony a6700".into(),
                    sources: vec![
                        SourceEntry::new(
                            "sony-a6700-manufacturer",
                            "https://www.sony.com/electronics/support",
                            "Sony",
                            "sony",
                            SourceKind::Manufacturer,
                            Rights::Unknown,
                            Review::Proposed,
                        ),
                        SourceEntry::new(
                            "sony-a6700-independent",
                            "https://www.dpreview.com/reviews",
                            "DPReview",
                            "dpreview",
                            SourceKind::IndependentTest,
                            Rights::Unknown,
                            Review::Proposed,
                        ),
                        SourceEntry::new(
                            "sony-a6700-retailer",
                            "https://www.bhphotovideo.com/",
                            "B&H Photo",
                            "bhphoto",
                            SourceKind::RetailerOffer,
                            Rights::Unknown,
                            Review::Proposed,
                        ),
                    ],
                    gaps: Vec::new(),
                },
                CameraCoverage {
                    subject: "fujifilm-x-t5".into(),
                    label: "Fujifilm X-T5".into(),
                    sources: vec![
                        SourceEntry::new(
                            "fujifilm-x-t5-manufacturer",
                            "https://www.fujifilm.com/",
                            "Fujifilm",
                            "fujifilm",
                            SourceKind::Manufacturer,
                            Rights::Unknown,
                            Review::Proposed,
                        ),
                        SourceEntry::new(
                            "fujifilm-x-t5-independent",
                            "https://www.imaging-resource.com/",
                            "Imaging Resource",
                            "imaging-resource",
                            SourceKind::IndependentTest,
                            Rights::Unknown,
                            Review::Proposed,
                        ),
                    ],
                    gaps: vec![SourceKind::RetailerOffer],
                },
                CameraCoverage {
                    subject: "canon-eos-r10".into(),
                    label: "Canon EOS R10".into(),
                    sources: vec![SourceEntry::new(
                        "canon-eos-r10-manufacturer",
                        "https://www.usa.canon.com/",
                        "Canon USA",
                        "canon",
                        SourceKind::Manufacturer,
                        Rights::Unknown,
                        Review::Proposed,
                    )],
                    gaps: vec![SourceKind::IndependentTest, SourceKind::RetailerOffer],
                },
            ],
            correction: Some(CorrectionScenario {
                subject: "sony-a6700".into(),
                kind: CorrectionKind::OfferUpdate,
                description: "Proposed dated retailer offer update for the a6700. \
                    A price change is an offer update, not a spec contradiction, and \
                    needs human verification before it can be used."
                    .into(),
                review: Review::Proposed,
            }),
        }
    }

    pub fn from_cameras(cameras: Vec<CameraCoverage>) -> Self {
        Self {
            cameras,
            correction: None,
        }
    }

    pub fn cameras(&self) -> &[CameraCoverage] {
        &self.cameras
    }

    pub fn correction_scenario(&self) -> Option<&CorrectionScenario> {
        self.correction.as_ref()
    }

    pub fn approved_sources(&self) -> impl Iterator<Item = &SourceEntry> {
        self.sources()
            .filter(|source| source.review == Review::Approved)
    }

    pub fn pending_review(&self) -> impl Iterator<Item = &SourceEntry> {
        self.sources()
            .filter(|source| source.review == Review::Proposed)
    }

    pub fn allows_host(&self, host: &str) -> bool {
        self.entry_for_host(host).is_some()
    }

    /// The most restrictive rights entry for a host, so a looser duplicate cannot widen access.
    pub fn entry_for_host(&self, host: &str) -> Option<&SourceEntry> {
        let host = normalize_host(host);
        self.sources()
            .filter(|source| source.host().as_deref() == Some(host.as_str()))
            .min_by_key(|source| source.rights.restrictiveness())
    }

    fn sources(&self) -> impl Iterator<Item = &SourceEntry> {
        self.cameras.iter().flat_map(|camera| camera.sources.iter())
    }
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

impl fmt::Display for SourceKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}
