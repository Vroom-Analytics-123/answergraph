//! AD-8 `resolve_intent`: deterministic category detection, budget parsing, at most
//! three fixed-option clarifications and explicit assumptions. No inference, no I/O.
//!
//! Defaults, all visible to the caller: a constraint supplied in the text or by an
//! answer is never asked again; an answer replaces a value parsed from the text and
//! wins over a skip for the same question; an explicitly skipped question keeps its
//! constraint unset and records an assumption instead; a category outside the keyword
//! match returns `UnsupportedCategory` with a coverage note rather than a guessed guide.
//!
//! Money stays exact: `budget_max_usd_cents` keeps a stated ceiling such as "$999.99"
//! at 99999 cents, so a $1,000 offer is never admitted by rounding up.

use serde::{Deserialize, Serialize};

/// The only supported category. Other intents get an honest coverage note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Cameras,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimaryUse {
    Video,
    Photos,
    Hybrid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Portability,
    LowLight,
    ImageQuality,
    VideoQuality,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionId {
    Budget,
    PrimaryUse,
    Priority,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentAnswer {
    pub question: QuestionId,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentRequest {
    pub intent: String,
    #[serde(default)]
    pub answers: Vec<IntentAnswer>,
    /// Questions the shopper explicitly declined; their documented default applies.
    #[serde(default)]
    pub skipped: Vec<QuestionId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Constraints {
    pub category: Category,
    /// Price ceiling in US cents, kept exactly as stated; `None` means no price filter.
    pub budget_max_usd_cents: Option<u64>,
    pub primary_use: Option<PrimaryUse>,
    pub priority: Option<Priority>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QuestionOption {
    pub value: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClarificationQuestion {
    pub id: QuestionId,
    pub prompt: &'static str,
    pub options: Vec<QuestionOption>,
}

/// A default that applies because the shopper skipped the question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Assumption {
    pub question: QuestionId,
    pub note: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentStatus {
    Ready,
    NeedsClarification,
    UnsupportedCategory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IntentResolution {
    pub status: IntentStatus,
    pub category: Option<Category>,
    pub constraints: Option<Constraints>,
    pub questions: Vec<ClarificationQuestion>,
    pub assumptions: Vec<Assumption>,
    /// Present only when the category is unsupported.
    pub coverage_note: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntentError {
    InvalidAnswer { question: QuestionId, value: String },
    DuplicateAnswer { question: QuestionId },
}

impl IntentError {
    /// Stable machine-readable kind for the API error body.
    pub fn kind(&self) -> &'static str {
        match self {
            IntentError::InvalidAnswer { .. } => "invalid_answer",
            IntentError::DuplicateAnswer { .. } => "duplicate_answer",
        }
    }
}

impl std::fmt::Display for IntentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntentError::InvalidAnswer { question, value } => {
                write!(
                    f,
                    "`{value}` is not an option for the {question:?} question"
                )
            }
            IntentError::DuplicateAnswer { question } => {
                write!(f, "the {question:?} question was answered twice")
            }
        }
    }
}

impl std::error::Error for IntentError {}

pub const COVERAGE_NOTE: &str =
    "Cameras only for now. AnswerGraph supports camera buying guides and nothing else yet.";

// Category and use detection are word matches, so "blender" never becomes a camera.
const CAMERA_WORDS: [&str; 9] = [
    "camera",
    "cameras",
    "dslr",
    "mirrorless",
    "vlog",
    "vlogging",
    "videography",
    "photography",
    "lens",
];
const VIDEO_WORDS: [&str; 4] = ["video", "vlog", "vlogging", "filming"];
const PHOTO_WORDS: [&str; 5] = ["photo", "photos", "photography", "stills", "prints"];
// Only unambiguous phrases count; "mostly video" is a use, not a video-quality priority.
const PRIORITY_PHRASES: [(Priority, &str); 8] = [
    (Priority::Portability, "portability"),
    (Priority::Portability, "portable"),
    (Priority::Portability, "lightweight"),
    (Priority::Portability, "light weight"),
    (Priority::LowLight, "low light"),
    (Priority::LowLight, "lowlight"),
    (Priority::ImageQuality, "image quality"),
    (Priority::VideoQuality, "video quality"),
];

const ORDER: [QuestionId; 3] = [
    QuestionId::Budget,
    QuestionId::PrimaryUse,
    QuestionId::Priority,
];

pub fn resolve_intent(request: &IntentRequest) -> Result<IntentResolution, IntentError> {
    if !mentions_camera(&request.intent) {
        return Ok(IntentResolution {
            status: IntentStatus::UnsupportedCategory,
            category: None,
            constraints: None,
            questions: Vec::new(),
            assumptions: Vec::new(),
            coverage_note: Some(COVERAGE_NOTE),
        });
    }

    let mut constraints = Constraints {
        category: Category::Cameras,
        budget_max_usd_cents: parse_budget(&request.intent),
        primary_use: detect_use(&request.intent),
        priority: detect_priority(&request.intent),
    };

    // An explicit answer is the shopper's later choice, so it wins over the text.
    // Answering and skipping the same question is answered: a skip only fills a gap.
    let mut answered = [false; ORDER.len()];
    for answer in &request.answers {
        let index = index_of(answer.question);
        if answered[index] {
            return Err(IntentError::DuplicateAnswer {
                question: answer.question,
            });
        }
        answered[index] = true;
        apply_answer(&mut constraints, answer)?;
    }

    let mut questions = Vec::new();
    let mut assumptions = Vec::new();
    for id in ORDER {
        if answered[index_of(id)] || is_supplied(&constraints, id) {
            continue;
        }
        if request.skipped.contains(&id) {
            assumptions.push(Assumption {
                question: id,
                note: default_note(id),
            });
        } else {
            questions.push(question(id));
        }
    }

    let status = if questions.is_empty() {
        IntentStatus::Ready
    } else {
        IntentStatus::NeedsClarification
    };

    Ok(IntentResolution {
        status,
        category: Some(Category::Cameras),
        constraints: Some(constraints),
        questions,
        assumptions,
        coverage_note: None,
    })
}

fn index_of(id: QuestionId) -> usize {
    match id {
        QuestionId::Budget => 0,
        QuestionId::PrimaryUse => 1,
        QuestionId::Priority => 2,
    }
}

fn is_supplied(constraints: &Constraints, id: QuestionId) -> bool {
    match id {
        QuestionId::Budget => constraints.budget_max_usd_cents.is_some(),
        QuestionId::PrimaryUse => constraints.primary_use.is_some(),
        QuestionId::Priority => constraints.priority.is_some(),
    }
}

fn question(id: QuestionId) -> ClarificationQuestion {
    let (prompt, options) = match id {
        QuestionId::Budget => (
            "What is your budget?",
            vec![
                QuestionOption {
                    value: "500",
                    label: "Under $500",
                },
                QuestionOption {
                    value: "1000",
                    label: "Under $1,000",
                },
                QuestionOption {
                    value: "1500",
                    label: "Under $1,500",
                },
                QuestionOption {
                    value: "2000",
                    label: "Under $2,000",
                },
            ],
        ),
        QuestionId::PrimaryUse => (
            "What will you mostly shoot?",
            vec![
                QuestionOption {
                    value: "video",
                    label: "Mostly video",
                },
                QuestionOption {
                    value: "photos",
                    label: "Mostly photos",
                },
                QuestionOption {
                    value: "hybrid",
                    label: "Both",
                },
            ],
        ),
        QuestionId::Priority => (
            "What matters most?",
            vec![
                QuestionOption {
                    value: "portability",
                    label: "Portability",
                },
                QuestionOption {
                    value: "low_light",
                    label: "Low light",
                },
                QuestionOption {
                    value: "image_quality",
                    label: "Image quality",
                },
                QuestionOption {
                    value: "video_quality",
                    label: "Video quality",
                },
            ],
        ),
    };
    ClarificationQuestion {
        id,
        prompt,
        options,
    }
}

fn default_note(id: QuestionId) -> &'static str {
    match id {
        QuestionId::Budget => "No budget ceiling; the ranking does not filter by price.",
        QuestionId::PrimaryUse => "No primary use; photos and video weigh equally.",
        QuestionId::Priority => "No priority; the ranking uses balanced weights.",
    }
}

fn apply_answer(constraints: &mut Constraints, answer: &IntentAnswer) -> Result<(), IntentError> {
    let normalized = normalize(&answer.value);
    let question = question(answer.question);
    let option = question
        .options
        .iter()
        .find(|option| {
            normalize(option.value) == normalized || normalize(option.label) == normalized
        })
        .ok_or_else(|| invalid_answer(answer))?;
    // A declared option without a mapping is a bug, so reject it instead of guessing.
    match answer.question {
        QuestionId::Budget => {
            constraints.budget_max_usd_cents = option
                .value
                .parse::<u64>()
                .ok()
                .and_then(|dollars| dollars.checked_mul(100));
        }
        QuestionId::PrimaryUse => {
            constraints.primary_use = Some(match option.value {
                "video" => PrimaryUse::Video,
                "photos" => PrimaryUse::Photos,
                "hybrid" => PrimaryUse::Hybrid,
                _ => return Err(invalid_answer(answer)),
            });
        }
        QuestionId::Priority => {
            constraints.priority = Some(match option.value {
                "portability" => Priority::Portability,
                "low_light" => Priority::LowLight,
                "image_quality" => Priority::ImageQuality,
                "video_quality" => Priority::VideoQuality,
                _ => return Err(invalid_answer(answer)),
            });
        }
    }
    Ok(())
}

fn invalid_answer(answer: &IntentAnswer) -> IntentError {
    IntentError::InvalidAnswer {
        question: answer.question,
        value: answer.value.clone(),
    }
}

/// Case, spacing and option labels are normalized; nothing else is interpreted.
fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .map(str::to_owned)
        .collect()
}

fn mentions_camera(intent: &str) -> bool {
    words(intent)
        .into_iter()
        .any(|word| CAMERA_WORDS.contains(&word.as_str()))
}

fn detect_use(intent: &str) -> Option<PrimaryUse> {
    let mut video = false;
    let mut photos = false;
    for word in words(intent) {
        video |= VIDEO_WORDS.contains(&word.as_str());
        photos |= PHOTO_WORDS.contains(&word.as_str());
    }
    match (video, photos) {
        (true, true) => Some(PrimaryUse::Hybrid),
        (true, false) => Some(PrimaryUse::Video),
        (false, true) => Some(PrimaryUse::Photos),
        (false, false) => None,
    }
}

fn detect_priority(intent: &str) -> Option<Priority> {
    let haystack = format!(" {} ", words(intent).join(" "));
    let mut found: Vec<Priority> = Vec::new();
    for (priority, phrase) in PRIORITY_PHRASES {
        if haystack.contains(&format!(" {phrase} ")) && !found.contains(&priority) {
            found.push(priority);
        }
    }
    match found.as_slice() {
        [priority] => Some(*priority),
        _ => None,
    }
}

/// The largest stated amount is the ceiling ("$500 to $1,200" means $1,200), in cents.
// shortcut: only "$"/"usd"/"dollars" mark money and "k" is the only scale; upgrade when
// intents need other currencies or written-out magnitudes.
fn parse_budget(intent: &str) -> Option<u64> {
    let bytes = intent.as_bytes();
    let mut ceiling: Option<u64> = None;
    let mut index = 0;
    while index < bytes.len() {
        let dollar = bytes[index] == b'$';
        if dollar || bytes[index].is_ascii_digit() {
            let (amount, next) = read_amount(intent, if dollar { index + 1 } else { index });
            // Consume the whole token even when it is rejected, so an overflowing amount
            // is never rescanned from its middle or suffix.
            index = next;
            if let Some(cents) = amount
                && (dollar || has_currency_word(&intent[next..]))
                && cents > 0
            {
                ceiling = Some(ceiling.map_or(cents, |current| current.max(cents)));
            }
            continue;
        }
        index += 1;
    }
    ceiling
}

fn has_currency_word(rest: &str) -> bool {
    let lower = rest.trim_start().to_lowercase();
    ["usd", "dollars", "dollar"]
        .iter()
        .any(|word| lower.starts_with(word))
}

/// Reads one monetary token as cents and always returns the position after it, so a
/// rejected or overflowing amount is consumed once instead of being rescanned.
fn read_amount(text: &str, start: usize) -> (Option<u64>, usize) {
    let bytes = text.as_bytes();
    let mut index = start;
    let mut digits = String::new();
    while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b',') {
        if bytes[index].is_ascii_digit() {
            digits.push(bytes[index] as char);
        }
        index += 1;
    }
    if digits.is_empty() {
        return (None, index);
    }
    let whole = digits.parse::<u64>().ok();
    if index + 1 < bytes.len() && bytes[index] == b'.' && bytes[index + 1].is_ascii_digit() {
        let mut end = index + 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let fraction = &text[index + 1..end];
        let places = fraction.len();
        if end < bytes.len() && bytes[end].eq_ignore_ascii_case(&b'k') {
            // "1.5k" is 1500 dollars; more than three places is not a thousands form.
            let cents = if places <= 3 {
                whole
                    .and_then(|dollars| dollars.checked_mul(1000))
                    .and_then(|dollars| {
                        fraction
                            .parse::<u64>()
                            .ok()
                            .and_then(|thousands| {
                                thousands.checked_mul(10u64.pow(3 - places as u32))
                            })
                            .and_then(|thousands| dollars.checked_add(thousands))
                    })
                    .and_then(|dollars| dollars.checked_mul(100))
            } else {
                None
            };
            return (cents, end + 1);
        }
        // Without a suffix the fraction is sub-dollar, truncated at cent precision.
        let cents = whole
            .and_then(|dollars| dollars.checked_mul(100))
            .and_then(|cents| fraction_cents(fraction).and_then(|part| cents.checked_add(part)));
        return (cents, end);
    }
    if index < bytes.len() && bytes[index].eq_ignore_ascii_case(&b'k') {
        return (
            whole.and_then(|dollars| dollars.checked_mul(100_000)),
            index + 1,
        );
    }
    (whole.and_then(|dollars| dollars.checked_mul(100)), index)
}

fn fraction_cents(fraction: &str) -> Option<u64> {
    let mut cents = 0u64;
    for (position, digit) in fraction.bytes().take(2).enumerate() {
        let value = u64::from(digit.checked_sub(b'0')?);
        cents = cents.checked_add(value * if position == 0 { 10 } else { 1 })?;
    }
    Some(cents)
}
