//! Story 2.3: does a proposed excerpt occur in the stored snapshot and carry the fact's value?
//!
//! Validation is necessary but not truth: it proves the text exists at a locator and states the
//! value, never that the source entails the claim. Authority and independence still apply (AD-5).
//! Subject, qualifier and predicate checks reject explicit contradictions and unattributable
//! matches; an unstated model, scope or predicate label is not guessed in either direction,
//! because the snapshot may simply not name it.

use crate::fact_schema::{Fact, FactError};
use crate::normalize::{NormalizeError, normalize_quantity, parse_amount};
use crate::vocabulary::{Predicate, QualifierKey, Scalar, Unit};
use std::fmt;

/// Char offsets into the stored snapshot text, plus the exact stored excerpt they span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotLocator {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedExcerpt {
    pub locator: SnapshotLocator,
    /// The stored text at the locator, with its original case, quotes and whitespace.
    pub excerpt: String,
    /// The token in the excerpt that carried the fact's value (`493 g`, `17.4 oz`, `sony e`).
    pub matched: String,
    /// Whether the excerpt names the fact's subject; never inferred from the value.
    pub attribution: SubjectAttribution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectAttribution {
    /// A model token in the excerpt is the fact's subject model.
    Confirmed,
    /// The excerpt names the subject's brand but no model token that ties it to the subject.
    BrandOnly,
    /// The excerpt names no bounded identity token; accepted on provenance, never attributed.
    NotStated,
}

/// Lowercases, straightens curly quotes and collapses whitespace, so an excerpt compares on its
/// text rather than its typography.
pub fn normalize_text(text: &str) -> String {
    normalized(text).text
}

struct NormalizedText {
    text: String,
    /// Normalized char index -> char index in the original text.
    offsets: Vec<usize>,
    /// Byte offsets in `text` of collapsed whitespace that replaced a line break.
    breaks: Vec<usize>,
}

fn normalized(text: &str) -> NormalizedText {
    let mut text_out = String::new();
    let mut offsets = Vec::new();
    let mut breaks = Vec::new();
    let mut pending_space = None;
    let mut pending_break = false;
    for (index, character) in text.chars().enumerate() {
        if character.is_whitespace() {
            if !text_out.is_empty() {
                if pending_space.is_none() {
                    pending_space = Some(index);
                }
                if character == '\n' {
                    pending_break = true;
                }
            }
            continue;
        }
        if let Some(space) = pending_space.take() {
            if pending_break {
                breaks.push(text_out.len());
            }
            pending_break = false;
            text_out.push(' ');
            offsets.push(space);
        }
        for mapped in straighten(character).to_lowercase() {
            text_out.push(mapped);
            offsets.push(index);
        }
    }
    NormalizedText {
        text: text_out,
        offsets,
        breaks,
    }
}

fn straighten(character: char) -> char {
    match character {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' => '"',
        other => other,
    }
}

pub fn validate_excerpt(fact: &Fact, source_text: &str) -> Result<ValidatedExcerpt, ExcerptError> {
    validate_excerpt_under(fact, source_text, "")
}

/// [`validate_excerpt`] for a fact that sits under a heading which names its subject: a table row
/// is judged in its own table's context, so the row need not repeat the model name, and a row
/// naming a different model is still foreign.
pub fn validate_excerpt_under(
    fact: &Fact,
    source_text: &str,
    heading: &str,
) -> Result<ValidatedExcerpt, ExcerptError> {
    fact.validate().map_err(ExcerptError::Fact)?;
    let stored = normalized(source_text);
    let proposed = normalized(&fact.source_excerpt);
    let byte_start = stored
        .text
        .find(&proposed.text)
        .ok_or(ExcerptError::ExcerptNotFound)?;
    let char_start = stored.text[..byte_start].chars().count();
    let char_end = char_start + proposed.text.chars().count();
    // shortcut: snapshot bodies are capped at 2 MB (AD-9), so char offsets fit u32.
    let start = stored.offsets[char_start] as u32;
    let end = (stored.offsets[char_end - 1] + 1) as u32;
    let excerpt: String = source_text
        .chars()
        .skip(start as usize)
        .take((end - start) as usize)
        .collect();

    // Context comes from the stored excerpt, never from the proposal's spacing: a proposal that
    // joins two snapshot rows must not erase their boundary. Typography still compares loosely
    // because the located text normalizes the same way as the proposal.
    let located = normalized(&excerpt);
    let attribution = check_subject(fact, &located.text, heading)?;
    reject_wrong_scope(fact, &located.text)?;
    let matched = match_value(fact, &located.text, &located.breaks)?;

    Ok(ValidatedExcerpt {
        locator: SnapshotLocator { start, end },
        excerpt,
        matched,
        attribution,
    })
}

fn words(text: &str) -> Vec<&str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "batteries" => "battery",
            "lenses" => "lens",
            other => other,
        })
        .collect()
}

fn contains_phrase(tokens: &[&str], phrase: &[&str]) -> bool {
    tokens.windows(phrase.len()).any(|window| window == phrase)
}

/// Camera brands a page can name while carrying another camera's row. Extend with the registry.
const CAMERA_BRANDS: &[&str] = &[
    "canon",
    "dji",
    "fuji",
    "fujifilm",
    "gopro",
    "hasselblad",
    "insta360",
    "leica",
    "lumix",
    "nikon",
    "olympus",
    "panasonic",
    "pentax",
    "ricoh",
    "samsung",
    "sigma",
    "sony",
];

fn has_digit(token: &str) -> bool {
    token.bytes().any(|byte| byte.is_ascii_digit())
}

fn is_brand(token: &str) -> bool {
    CAMERA_BRANDS.contains(&token)
}

/// Hyphens within a model do not change its identity; whitespace still separates words.
fn identity_tokens(text: &str) -> Vec<String> {
    text.split(|character: char| !(character.is_alphanumeric() || character == '-'))
        .map(|word| word.replace('-', "").replace('α', "a").to_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

fn is_model_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Model tokens as they appear, so `a6700`, `α6700` and `ILCE-6700` are one model.
fn model_tokens(text: &str) -> Vec<String> {
    let tokens = identity_tokens(text);
    let mut models = Vec::new();
    for index in 0..tokens.len() {
        let token: &str = tokens[index].as_str();
        if let Some(rest) = token.strip_prefix("ilce") {
            let digits = if rest.is_empty() {
                tokens.get(index + 1).map(String::as_str)
            } else {
                Some(rest)
            };
            if let Some(digits) = digits.filter(|digits| is_model_digits(digits)) {
                models.push(format!("a{digits}"));
            }
        } else if token
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic())
            && has_digit(token)
        {
            models.push(token.to_string());
        }
    }
    models
}

/// Keep short hyphenated model prefixes (X-T5, ZV-E10), not a separate family name (EOS R6).
fn subject_designators(subject_id: &str) -> Vec<String> {
    let parts: Vec<&str> = subject_id.split('-').skip(1).collect();
    let Some(mut start) = parts.iter().rposition(|part| has_digit(part)) else {
        return parts
            .last()
            .map(|part| vec![part.to_string()])
            .unwrap_or_default();
    };
    while start > 0 && parts[start - 1].len() <= 2 && !has_digit(parts[start - 1]) {
        start -= 1;
    }
    vec![parts[start..].join("")]
}

/// Rejects an excerpt that names another brand or a different model of the fact's subject, and
/// reports how far the excerpt identifies the subject. Identity comes from the variant id, so no
/// per-model catalog is needed. A brand alone is `BrandOnly`, never model confirmation.
fn check_subject(
    fact: &Fact,
    excerpt: &str,
    heading: &str,
) -> Result<SubjectAttribution, ExcerptError> {
    let subject_id = fact.subject_id.as_str();
    let subject_brand = subject_id
        .split('-')
        .find(|token| !token.is_empty() && !has_digit(token));
    let mentioned = identity_tokens(excerpt);
    let designators = subject_designators(subject_id);
    let models = model_tokens(excerpt);
    // The heading above a row is its identity context: a row that names no model is about the
    // heading's camera, while a row that names another model is still foreign.
    // A heading names its model in words (`Sony α6700`), so its tokens are the raw ones.
    let heading_designators: Vec<String> = identity_tokens(heading)
        .into_iter()
        .filter(|word| word.chars().any(|character| character.is_ascii_digit()))
        .collect();

    let mut foreign: Vec<String> = Vec::new();
    for token in &mentioned {
        if is_brand(token) && subject_brand.is_some() && Some(token.as_str()) != subject_brand {
            foreign.push(token.clone());
        }
    }
    for model in &models {
        if !designators.contains(model) {
            foreign.push(model.clone());
        }
    }
    if !foreign.is_empty() {
        foreign.dedup();
        return Err(ExcerptError::WrongSubject { mentioned: foreign });
    }

    let brand_stated = mentioned
        .iter()
        .any(|token| is_brand(token) && Some(token.as_str()) == subject_brand);
    let exact = mentioned
        .iter()
        .any(|model| designators.iter().any(|designator| model == designator));
    let exact = exact || models.iter().any(|model| designators.contains(model));
    let exact = exact
        || (models.is_empty()
            && heading_designators
                .iter()
                .any(|model| designators.contains(model)));
    if exact {
        return Ok(SubjectAttribution::Confirmed);
    }
    if brand_stated {
        return Ok(SubjectAttribution::BrandOnly);
    }
    Ok(SubjectAttribution::NotStated)
}

#[derive(Clone, Copy)]
enum Scope {
    NotStated,
    Stated(bool),
    /// Both a positive and a negative phrase occur, so the value cannot be attributed.
    Ambiguous,
}

fn reject_wrong_scope(fact: &Fact, excerpt: &str) -> Result<(), ExcerptError> {
    let tokens = words(excerpt);
    let battery = scope(
        &tokens,
        &[
            &["including", "battery"],
            &["with", "battery"],
            &["battery", "included"],
        ],
        &[
            &["without", "battery"],
            &["excluding", "battery"],
            &["no", "battery"],
            &["battery", "not", "included"],
        ],
    );
    if contradicts(fact.qualifiers.includes_battery, battery) {
        return Err(ExcerptError::WrongQualifierScope {
            qualifier: QualifierKey::IncludesBattery,
        });
    }

    let lens = scope(
        &tokens,
        &[
            &["including", "lens"],
            &["with", "lens"],
            &["lens", "included"],
            &["kit", "lens"],
        ],
        &[
            &["without", "lens"],
            &["excluding", "lens"],
            &["no", "lens"],
            &["body", "only"],
        ],
    );
    if contradicts(fact.qualifiers.includes_lens, lens) {
        return Err(ExcerptError::WrongQualifierScope {
            qualifier: QualifierKey::IncludesLens,
        });
    }

    if let Some(standard) = &fact.qualifiers.measurement_standard {
        let standard = normalize_text(standard);
        if ["cipa", "jeita"]
            .iter()
            .any(|name| tokens.contains(name) && !standard.contains(name))
        {
            return Err(ExcerptError::WrongQualifierScope {
                qualifier: QualifierKey::MeasurementStandard,
            });
        }
    }
    Ok(())
}

fn scope(tokens: &[&str], positive: &[&[&str]], negative: &[&[&str]]) -> Scope {
    let stated = positive
        .iter()
        .any(|phrase| contains_phrase(tokens, phrase));
    let negated = negative
        .iter()
        .any(|phrase| contains_phrase(tokens, phrase));
    match (stated, negated) {
        (true, false) => Scope::Stated(true),
        (false, true) => Scope::Stated(false),
        (true, true) => Scope::Ambiguous,
        (false, false) => Scope::NotStated,
    }
}

fn contradicts(fact: Option<bool>, excerpt: Scope) -> bool {
    match (fact, excerpt) {
        (Some(fact), Scope::Stated(excerpt)) => fact != excerpt,
        // A value under two scopes cannot be attributed to the declared one.
        (Some(_), Scope::Ambiguous) => true,
        _ => false,
    }
}

/// The label each predicate's row carries. A matched number must not sit under another one.
const PREDICATE_TERMS: &[(Predicate, &[&str])] = &[
    (Predicate::Weight, &["weight"]),
    (Predicate::BatteryShotsCipa, &["shots", "cipa"]),
    (
        Predicate::SensorMegapixels,
        &["megapixel", "megapixels", "mp", "resolution"],
    ),
    (Predicate::MaxVideoFps4k, &["4k", "uhd"]),
    (Predicate::MaxVideoFps1080, &["1080", "fhd"]),
    (Predicate::ContinuousFps, &["burst", "continuous"]),
    (
        Predicate::IbisStops,
        &["ibis", "stabilisation", "stabilization", "stop", "stops"],
    ),
    (
        Predicate::ScreenSize,
        &["display", "lcd", "monitor", "screen"],
    ),
    (Predicate::LensMount, &["mount"]),
    (Predicate::WeatherSealed, &["sealed", "sealing", "weather"]),
    // A sensor's resolution is megapixels; `sensor` alone names no one measurement.
    (Predicate::SensorFormat, &["format"]),
];

/// The predicate whose label owns the matched number's line, when it is not the fact's own.
/// Unlabelled lines stay accepted: a spec row may carry the value without repeating its label.
/// shortcut: rows are split on newlines only; add table-cell separators when a source needs them.
fn foreign_predicate(
    fact: Predicate,
    text: &str,
    breaks: &[usize],
    index: usize,
    number_len: usize,
) -> Option<Predicate> {
    let start = breaks
        .iter()
        .copied()
        .filter(|&offset| offset < index)
        .max()
        .map_or(0, |offset| offset + 1);
    let end = breaks
        .iter()
        .copied()
        .find(|&offset| offset >= index)
        .unwrap_or(text.len());
    // Only the row's own words count; a label belongs to the row its words sit on. A cell's tag
    // name is stored text, not a label: `<th>` must not read as `format`.
    let before = without_tags(&text[start..index]);
    let after = without_tags(&text[index + number_len..end]);
    let labels_before: Vec<&str> = words(&before);
    let labels_after: Vec<&str> = words(&after);
    let raw_before: Vec<&str> = before
        .split(|character: char| !character.is_alphanumeric())
        .filter(|piece| !piece.is_empty())
        .collect();
    let raw_after: Vec<&str> = after
        .split(|character: char| !character.is_alphanumeric())
        .filter(|piece| !piece.is_empty())
        .collect();
    let labels: Vec<Predicate> = PREDICATE_TERMS
        .iter()
        .filter(|(_, terms)| {
            let labelled = |tokens: &[&str]| {
                tokens.iter().enumerate().any(|(position, token)| {
                    terms.contains(token)
                        // Numeric labels ("4k", "1080") are units in practice, so a magnitude
                        // followed by a unit stays a value ("1080 oz"), never a label.
                        && tokens
                            .get(position + 1)
                            .is_none_or(|next| !(has_digit(token) && unit_for(next).is_some()))
                })
            };
            labelled(&labels_before)
                || labelled(&labels_after)
                || ["1080", "4k"].iter().any(|tag| {
                    terms.contains(tag) && (raw_before.contains(tag) || raw_after.contains(tag))
                })
        })
        .map(|(predicate, _)| *predicate)
        .collect();
    // A row naming any other predicate is ambiguous, even when it also names the fact's own
    // label: the value cannot be bound to one of two labels on the same row.
    labels.into_iter().find(|label| *label != fact)
}

/// The span with each `<tag …>` reduced to spaces: its name and attributes are markup, not words.
fn without_tags(span: &str) -> String {
    let mut out = String::with_capacity(span.len());
    let mut in_tag = false;
    for character in span.chars() {
        match (in_tag, character) {
            (false, '<') => {
                in_tag = true;
                out.push(' ');
            }
            (true, '>') => {
                in_tag = false;
                out.push(' ');
            }
            (true, _) => out.push(' '),
            (false, other) => out.push(other),
        }
    }
    out
}

fn match_value(fact: &Fact, excerpt: &str, breaks: &[usize]) -> Result<String, ExcerptError> {
    match &fact.value {
        Scalar::Number(value) => {
            let expected = normalize_quantity(*value, fact.unit, fact.predicate)
                .map_err(ExcerptError::Normalize)?;
            let mut foreign = None;
            for token in quantity_tokens(excerpt) {
                let Ok(candidate) = normalize_quantity(token.value, token.unit, fact.predicate)
                else {
                    continue;
                };
                if candidate != expected {
                    continue;
                }
                match foreign_predicate(
                    fact.predicate,
                    excerpt,
                    breaks,
                    token.start,
                    token.text.len(),
                ) {
                    None => return Ok(token.text.to_string()),
                    Some(predicate) => foreign = Some(predicate),
                }
            }
            match foreign {
                Some(mentioned) => Err(ExcerptError::WrongPredicateContext {
                    expected: fact.predicate,
                    mentioned,
                }),
                None => Err(ExcerptError::ValueMissing {
                    expected: format!("{} {}", expected.value, expected.unit.as_str()),
                }),
            }
        }
        Scalar::Text(value) => {
            let value = normalize_text(value);
            if !value.is_empty() && excerpt.contains(&value) {
                Ok(value)
            } else {
                Err(ExcerptError::ValueMissing { expected: value })
            }
        }
        Scalar::Bool(value) => match bool_evidence(fact.predicate, *value, excerpt) {
            Some(phrase) => Ok(phrase.to_string()),
            None => Err(ExcerptError::ValueMissing {
                expected: value.to_string(),
            }),
        },
    }
}

struct QuantityToken<'a> {
    value: f64,
    unit: Unit,
    text: &'a str,
    /// Byte offset of the number in the normalized excerpt, so its line can be checked.
    start: usize,
}

/// Every `number unit` token in normalized text. Numbers inside words or model ids are skipped.
fn quantity_tokens(text: &str) -> Vec<QuantityToken<'_>> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let preceded_by_word = text[..index]
            .chars()
            .next_back()
            .is_some_and(|character| character.is_alphanumeric() || matches!(character, '-' | '/'));
        if preceded_by_word {
            index += 1;
            continue;
        }
        let number_start = index;
        while index < bytes.len() && matches!(bytes[index], b'0'..=b'9' | b'.' | b',') {
            index += 1;
        }
        let number_end = index;
        while index < bytes.len() && bytes[index] == b' ' {
            index += 1;
        }
        let unit_start = index;
        while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
            index += 1;
        }
        let Ok(value) = parse_amount(&text[number_start..number_end]) else {
            continue;
        };
        let Some(unit) = unit_for(&text[unit_start..index]) else {
            continue;
        };
        tokens.push(QuantityToken {
            value,
            unit,
            text: &text[number_start..index],
            start: number_start,
        });
    }
    tokens
}

fn unit_for(token: &str) -> Option<Unit> {
    Some(match token {
        "g" | "gram" | "grams" => Unit::Gram,
        "mg" | "milligram" | "milligrams" => Unit::Milligram,
        "kg" | "kilogram" | "kilograms" => Unit::Kilogram,
        "oz" | "ounce" | "ounces" => Unit::Ounce,
        "lb" | "lbs" | "pound" | "pounds" => Unit::Pound,
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => Unit::Millimeter,
        "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => Unit::Centimeter,
        "m" | "meter" | "meters" | "metre" | "metres" => Unit::Meter,
        "in" | "inch" | "inches" => Unit::Inch,
        "ft" | "foot" | "feet" => Unit::Foot,
        "shot" | "shots" => Unit::Shot,
        "mp" | "megapixel" | "megapixels" => Unit::Megapixel,
        "fps" => Unit::Fps,
        "stop" | "stops" => Unit::Stop,
        _ => return None,
    })
}

/// shortcut: WeatherSealed is the only boolean predicate; add its phrase table with the next one.
fn bool_evidence(predicate: Predicate, value: bool, excerpt: &str) -> Option<&'static str> {
    if predicate != Predicate::WeatherSealed {
        return None;
    }
    let tokens = words(excerpt);
    let negates = |token: &str| matches!(token, "not" | "no" | "without" | "none");
    let mut positive = false;
    let mut negative = false;
    for (index, token) in tokens.iter().enumerate() {
        if !matches!(*token, "sealed" | "sealing" | "resistant" | "resistance") {
            continue;
        }
        let start = index.saturating_sub(3);
        let end = (index + 5).min(tokens.len());
        if !tokens[start..end]
            .iter()
            .any(|token| matches!(*token, "weather" | "dust" | "moisture" | "rain" | "splash"))
        {
            continue;
        }
        // Bind negation to the sealing phrase, not an unrelated battery note later in the row.
        let denied = tokens[start..index].iter().any(|token| negates(token))
            || (!tokens[index + 1..].is_empty()
                && tokens[index + 1..].iter().all(|token| negates(token)));
        negative |= denied;
        positive |= !denied;
    }
    match (value, positive, negative) {
        (true, true, false) => Some("weather-sealed"),
        (false, false, true) => Some("not weather-sealed"),
        _ => None,
    }
}

#[derive(Debug)]
pub enum ExcerptError {
    Fact(FactError),
    Normalize(NormalizeError),
    ExcerptNotFound,
    WrongSubject {
        mentioned: Vec<String>,
    },
    WrongQualifierScope {
        qualifier: QualifierKey,
    },
    WrongPredicateContext {
        expected: Predicate,
        mentioned: Predicate,
    },
    ValueMissing {
        expected: String,
    },
}

impl fmt::Display for ExcerptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fact(error) => error.fmt(formatter),
            Self::Normalize(error) => error.fmt(formatter),
            Self::ExcerptNotFound => {
                formatter.write_str("the excerpt does not occur in the stored snapshot")
            }
            Self::WrongSubject { mentioned } => write!(
                formatter,
                "the excerpt names {}, not the fact's subject",
                mentioned.join(", ")
            ),
            Self::WrongQualifierScope { qualifier } => write!(
                formatter,
                "the excerpt's {} scope contradicts the fact or is ambiguous",
                qualifier.as_str()
            ),
            Self::WrongPredicateContext {
                expected,
                mentioned,
            } => write!(
                formatter,
                "the excerpt states the value under {}, not {}",
                mentioned.as_str(),
                expected.as_str()
            ),
            Self::ValueMissing { expected } => write!(
                formatter,
                "the excerpt does not state the fact's value ({expected})"
            ),
        }
    }
}

impl std::error::Error for ExcerptError {}

impl From<FactError> for ExcerptError {
    fn from(error: FactError) -> Self {
        Self::Fact(error)
    }
}

impl From<NormalizeError> for ExcerptError {
    fn from(error: NormalizeError) -> Self {
        Self::Normalize(error)
    }
}
