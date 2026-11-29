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
    let attribution = check_subject(fact, &located.text)?;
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

/// Identifier tokens: a word plus the hyphenated piece after it while that piece is not a
/// brand, so `zv-e10`, `x-t5` and `ILCE-6700` are one token and `Sony ZV` stays two words.
fn identity_tokens(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for word in text.split(|character: char| !character.is_alphanumeric()) {
        let parts: Vec<String> = word
            .split('-')
            .filter(|part| !part.is_empty())
            .map(|part| part.replace('α', "a").to_lowercase())
            .collect();
        if parts.is_empty() {
            continue;
        }
        let mut joined = parts[0].clone();
        for part in &parts[1..] {
            if has_digit(&joined) || is_brand(part) {
                tokens.push(joined);
                joined = part.clone();
            } else {
                joined.push_str(part);
            }
        }
        tokens.push(joined);
    }
    tokens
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
        } else if is_model_token(token) {
            models.push(token.to_string());
        }
    }
    models
}

/// A model token is letters followed by digits (`a6700`, `r6`, `zve10`, `xt5`).
fn is_model_token(token: &str) -> bool {
    let (prefix, digits) = split_model(token);
    !prefix.is_empty() && !digits.is_empty()
}

fn split_model(model: &str) -> (&str, &str) {
    let split = model
        .find(|character: char| character.is_ascii_digit())
        .unwrap_or(model.len());
    (&model[..split], &model[split..])
}

/// The subject's own model designators: its digit-bearing tokens, or the last token for ids
/// such as `nikon-zf` whose model carries no digits.
fn subject_designators(subject_id: &str) -> Vec<String> {
    let tokens = identity_tokens(subject_id);
    let mut models: Vec<String> = Vec::new();
    for token in &tokens {
        if has_digit(token) || (token.len() > 4 && !is_brand(token)) {
            models.push(token.clone());
        }
    }
    if models.is_empty() {
        tokens.last().cloned().into_iter().collect()
    } else {
        models
    }
}

/// Two model tokens of the same shape (`a6700`/`a6600`, `r6`/`r5`) name different cameras.
fn model_conflicts(subject: &str, model: &str) -> bool {
    let (subject_prefix, subject_digits) = split_model(subject);
    let (model_prefix, model_digits) = split_model(model);
    subject_prefix == model_prefix && subject_digits != model_digits
}

/// Rejects an excerpt that names another brand or a different model of the fact's subject, and
/// reports how far the excerpt identifies the subject. Identity comes from the variant id, so no
/// per-model catalog is needed. A brand alone is `BrandOnly`, never model confirmation.
fn check_subject(fact: &Fact, excerpt: &str) -> Result<SubjectAttribution, ExcerptError> {
    let subject_id = fact.subject_id.as_str();
    let subject_brand = subject_id
        .split('-')
        .find(|token| !token.is_empty() && !has_digit(token));
    let mentioned = identity_tokens(excerpt);
    let designators = subject_designators(subject_id);
    let models = model_tokens(excerpt);

    let mut foreign: Vec<String> = Vec::new();
    for token in &mentioned {
        if is_brand(token) && subject_brand.is_some() && Some(token.as_str()) != subject_brand {
            foreign.push(token.clone());
        }
    }
    for model in &models {
        if designators
            .iter()
            .any(|designator| model_conflicts(designator, model))
        {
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
    let exact = models
        .iter()
        .any(|model| designators.iter().any(|designator| model == designator));
    // Any other model token beside the subject's brand names another camera; a partial token
    // (`e` for `e10`) is not exact either.
    let other_model = models.iter().any(|model| !designators.contains(model));
    if brand_stated && !models.is_empty() && !(exact && !other_model) {
        return Err(ExcerptError::WrongSubject { mentioned: models });
    }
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
    (Predicate::SensorFormat, &["format", "sensor"]),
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
    // Only the row's own words count; a label belongs to the row its words sit on.
    let labels_before: Vec<&str> = words(&text[start..index]);
    let labels_after: Vec<&str> = words(&text[index + number_len..end]);
    let raw_before: Vec<&str> = text[start..index]
        .split(|character: char| !character.is_alphanumeric())
        .filter(|piece| !piece.is_empty())
        .collect();
    let raw_after: Vec<&str> = text[index + number_len..end]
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
    // Negation counts only next to sealing language, so "no battery included" is not a denial.
    let tokens = words(excerpt);
    let sealing = |token: &str| matches!(token, "sealed" | "sealing" | "resistant" | "resistance");
    let subject = |token: &str| sealing(token) || token == "weather";
    let negations = ["not", "no", "without", "none"];
    let negates = |token: &str| negations.contains(&token);
    let label = tokens.iter().position(|token| subject(token));
    // "not weather sealed", "no weather sealing": negation directly before sealing language.
    let denied = tokens.iter().enumerate().any(|(index, token)| {
        negates(token) && tokens.get(index + 1).is_some_and(|next| subject(next))
    });
    // "Weather sealed: No": a trailing negation answers the row's own sealing label.
    let answer = tokens
        .iter()
        .rposition(|token| subject(token))
        .is_some_and(|index| {
            !tokens[index + 1..].is_empty()
                && tokens[index + 1..].iter().all(|token| negates(token))
        });
    let stated = label.is_some() && !denied && !answer;
    let negated = denied || answer;
    match (value, stated, negated) {
        (true, true, _) => Some("weather-sealed"),
        (false, _, true) => Some("not weather-sealed"),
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
