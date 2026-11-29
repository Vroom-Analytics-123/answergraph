//! AD-5 ingestion ladder, first rung: the camera facts a document already states as data.
//!
//! JSON-LD `Product`/`Offer` blocks and two-row manufacturer spec tables are read with string
//! matching, not a DOM or JSON parser: a retrieved page is untrusted, and this crate has no
//! parser dependency it needs just for these two shapes. Both readers are deliberately partial:
//! a row that does not compile reports nothing, and the missing predicate is still available to
//! the model, so an unread structure can never silently vanish.

use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Unit, VariantId};

/// One fact stated by structured markup, in the source's own unit.
#[derive(Debug, Clone, PartialEq)]
pub struct StructuredFact {
    pub subject_id: VariantId,
    /// The markup's own subject text; validated by the same gate as a model's `subject_id`.
    pub subject_label: String,
    pub predicate: Predicate,
    pub value: Scalar,
    pub unit: Unit,
    pub qualifiers: Qualifiers,
    /// The stored text the fact was read from: the table row, or a JSON-LD member.
    pub excerpt: String,
}

/// Every fact the document states as JSON-LD or in a spec table.
pub fn structured_facts(text: &str) -> Vec<StructuredFact> {
    let mut facts = json_ld(text);
    facts.extend(spec_tables(text));
    facts
}

/// The visible text of a stored document: script and style bodies are data, not evidence, so
/// they are replaced by a space and everything else is kept in place. The excerpt validator reads
/// this same text, so a locator still slices what the reader saw.
pub fn readable_text(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut visible = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let hidden = ["script", "style"]
            .iter()
            .find(|tag| lower[index..].starts_with(&format!("<{tag}")))
            .copied();
        let Some(tag) = hidden else {
            let character = text[index..].chars().next().unwrap();
            visible.push(character);
            index += character.len_utf8();
            continue;
        };
        let open_end = lower[index..].find('>').map_or(lower.len(), |end| index + end + 1);
        let close = format!("</{tag}");
        let hidden_end = lower[open_end..]
            .find(&close)
            .and_then(|start| lower[open_end + start..].find('>').map(|end| open_end + start + end + 1))
            .unwrap_or(lower.len());
        // Keep a boundary between elements, so two adjacent hosts never become one token.
        visible.push(' ');
        index = hidden_end;
    }
    visible
}

fn json_ld(text: &str) -> Vec<StructuredFact> {
    let blocks = blocks(text, "script", |attributes| {
        attributes
            .to_ascii_lowercase()
            .contains("application/ld+json")
    });
    let mut facts = Vec::new();
    for block in blocks {
        let label = member(&block, "name").or_else(|| member(&block, "model"));
        let Some(label) = label else { continue };
        let Ok(subject_id) = VariantId::new(slug(&label)) else {
            continue;
        };
        let scene = member(&block, "excerpt")
            .or_else(|| member(&block, "description"))
            .unwrap_or_else(|| format!("{} specification", label.trim()));
        let Some(weight) = object(&block, "weight") else {
            continue;
        };
        let (Some(stated), Some(code)) = (member(&weight, "value"), member(&weight, "unitCode"))
        else {
            continue;
        };
        let Some(value) = stated.parse::<f64>().ok() else {
            continue;
        };
        // A weight or a mass code the reader does not know is reported as read, so the gate can
        // reject it; dropping it here would hide a contradictory specification from every check.
        let unit = mass_unit(&code).unwrap_or(Unit::None);
        facts.push(StructuredFact {
            subject_id,
            subject_label: label.clone(),
            predicate: Predicate::Weight,
            value: Scalar::Number(value),
            unit,
            qualifiers: Qualifiers {
                includes_battery: None,
                includes_lens: None,
                measurement_standard: None,
            },
            // A JSON-LD weight is not stated in the page's readable words, so the excerpt records
            // the structured read itself; the unit is named the way the page wrote it.
            excerpt: format!(
                "{} — {} weight: {value} {}",
                label.trim(),
                scene.trim(),
                code.trim()
            ),
        });
    }
    facts
}

/// UN/CEFACT mass codes a page may use, plus common abbreviations.
fn mass_unit(code: &str) -> Option<Unit> {
    Some(match code.trim().to_ascii_uppercase().as_str() {
        "GRM" => Unit::Gram,
        "KGM" => Unit::Kilogram,
        "MGM" => Unit::Milligram,
        "ONZ" => Unit::Ounce,
        "LBR" => Unit::Pound,
        _ => return None,
    })
}

/// Two-row spec tables: a label cell and a value cell in one `<tr>`.
fn spec_tables(text: &str) -> Vec<StructuredFact> {
    let mut facts = Vec::new();
    for row in blocks(text, "tr", |_| true) {
        let Some((label, value)) = cells(&row) else {
            continue;
        };
        let Some(predicate) = label_predicate(&label) else {
            continue;
        };
        let flat = label.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((number, unit)) = reading(&value, predicate) else {
            continue;
        };
        let Some(subject) = subject_before(text, &row) else {
            continue;
        };
        facts.push(StructuredFact {
            subject_id: subject.clone(),
            subject_label: subject.as_str().to_owned(),
            predicate,
            value: number,
            unit,
            qualifiers: scalar_qualifiers(&flat, predicate),
            excerpt: format!("{flat}: {value}"),
        });
    }
    facts
}

/// The spec row's predicate, from the rows of the camera vocabulary's own labels.
fn label_predicate(label: &str) -> Option<Predicate> {
    let label = label.to_ascii_lowercase();
    let named = |terms: &[&str]| terms.iter().any(|term| label.contains(term));
    Some(match label.as_str() {
        _ if named(&["weight"]) => Predicate::Weight,
        // A viewfinder's size is not the main screen's.
        _ if named(&["viewfinder", "evf", "eyepiece"]) => return None,
        _ if named(&["screen", "display", "monitor", "lcd"]) => Predicate::ScreenSize,
        _ if named(&["sensor resolution", "megapixel"]) => Predicate::SensorMegapixels,
        _ if named(&["burst", "continuous shooting", "continuous drive"]) => Predicate::ContinuousFps,
        _ if named(&["ibis", "stabilisation", "stabilization"]) => Predicate::IbisStops,
        _ if named(&["weather", "sealing", "sealed"]) => Predicate::WeatherSealed,
        _ if named(&["mount"]) => Predicate::LensMount,
        _ if named(&["sensor format", "sensor type"]) => Predicate::SensorFormat,
        _ => return None,
    })
}

/// The predicate's value in the source's unit. A numeric predicate whose row carries no
/// measurement is not compiled: the number would be a guess, and the model still gets the gap.
fn reading(value: &str, predicate: Predicate) -> Option<(Scalar, Unit)> {
    match predicate {
        Predicate::WeatherSealed => {
            let lowered = value.to_ascii_lowercase();
            let tokens: Vec<&str> = lowered
                .split(|character: char| !character.is_alphanumeric())
                .filter(|token| !token.is_empty())
                .collect();
            let denied = tokens.iter().any(|token| matches!(*token, "no" | "not" | "none"));
            let affirmed = tokens
                .iter()
                .any(|token| matches!(*token, "yes" | "sealed" | "resistant" | "protection"));
            match (affirmed, denied) {
                (true, false) => Some((Scalar::Bool(true), Unit::None)),
                (false, true) => Some((Scalar::Bool(false), Unit::None)),
                _ => None,
            }
        }
        Predicate::LensMount | Predicate::SensorFormat => {
            let text = value.trim();
            if text.is_empty() {
                None
            } else {
                Some((Scalar::Text(text.to_owned()), Unit::None))
            }
        }
        _ => {
            let (number, unit) = split_measurement(value)?;
            Some((Scalar::Number(number), unit?))
        }
    }
}

/// `493 g (17.4 oz)` -> `493` and gram. An unknown unit is kept, so the gate can reject it rather
/// than the reader silently dropping it.
fn split_measurement(value: &str) -> Option<(f64, Option<Unit>)> {
    let value = value.trim();
    let number_end = value
        .find(|character: char| !(character.is_ascii_digit() || character == '.'))
        .unwrap_or(value.len());
    let (number, rest) = value.split_at(number_end);
    let number: f64 = number.parse().ok()?;
    let unit: String = rest
        .trim_start()
        .chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .collect();
    Some((number, unit_for(&unit)))
}

pub fn unit_for(token: &str) -> Option<Unit> {
    Some(match token.to_ascii_lowercase().as_str() {
        "g" | "gram" | "grams" => Unit::Gram,
        "mg" | "milligram" | "milligrams" => Unit::Milligram,
        "kg" | "kilogram" | "kilograms" => Unit::Kilogram,
        "oz" | "ounce" | "ounces" => Unit::Ounce,
        "lb" | "lbs" | "pound" | "pounds" => Unit::Pound,
        "mm" | "millimeter" | "millimeters" => Unit::Millimeter,
        "cm" | "centimeter" | "centimeters" => Unit::Centimeter,
        "m" | "meter" | "meters" => Unit::Meter,
        "in" | "inch" | "inches" => Unit::Inch,
        "ft" | "foot" | "feet" => Unit::Foot,
        "shot" | "shots" => Unit::Shot,
        "mp" | "megapixel" | "megapixels" => Unit::Megapixel,
        "fps" => Unit::Fps,
        "stop" | "stops" => Unit::Stop,
        _ => return None,
    })
}

/// The qualifier scope a label states, in the same phrases the excerpt validator reads.
fn scalar_qualifiers(label: &str, predicate: Predicate) -> Qualifiers {
    let mut qualifiers = Qualifiers::default();
    if predicate == Predicate::Weight {
        let tokens: Vec<&str> = label
            .split(|character: char| !character.is_alphanumeric())
            .filter(|token| !token.is_empty())
            .collect();
        let has = |phrase: &[&str]| tokens.windows(phrase.len()).any(|window| window == phrase);
        qualifiers.includes_battery = match (
            has(&["including", "battery"]) || has(&["with", "battery"]) || has(&["battery", "included"]),
            has(&["without", "battery"]) || has(&["excluding", "battery"]) || has(&["no", "battery"]),
        ) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
        qualifiers.includes_lens = match (
            has(&["including", "lens"]) || has(&["with", "lens"]),
            has(&["without", "lens"]) || has(&["body", "only"]),
        ) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
    }
    qualifiers
}

/// The subject a spec table belongs to: the nearest row before it that names a model, or the
/// document's own title line (`… ZX-100 — specification sheet`).
fn subject_before(text: &str, row: &str) -> Option<VariantId> {
    let start = row.as_ptr() as usize - text.as_ptr() as usize;
    text[..start]
        .split(|character: char| matches!(character, '\n' | '\r' | '>' | '<'))
        .rev()
        .find_map(named_camera)
}

/// A line whose first identity token carries a digit (`Synthetic Camera ZX-100`) is a model name;
/// a row such as `Sony a6600 …` names another model and is not this document's subject.
fn named_camera(line: &str) -> Option<VariantId> {
    let line = line.trim();
    if line.is_empty() || line.contains(':') {
        return None;
    }
    let model = line
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .find(|token| {
            let lower = token.to_ascii_lowercase();
            let letters = lower.chars().filter(char::is_ascii_alphabetic).count();
            lower.chars().any(|character| character.is_ascii_digit()) && letters >= 1
        })
        .filter(|token| !token.starts_with(|character: char| character.is_ascii_digit()))?;
    // The model token opens its line's identity: `Weight (without battery…): 410 g` has none.
    let trimmed = line.trim_start_matches(|character: char| !character.is_alphanumeric());
    if !trimmed.to_ascii_lowercase().starts_with(&model.to_ascii_lowercase()) {
        return None;
    }
    VariantId::new(slug(line)).ok()
}

/// ASCII slug: letters, digits and single hyphens, so a synthetic label becomes a valid id.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for character in text.trim().chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// The two cells of a two-cell row, with their tags removed.
fn cells(row: &str) -> Option<(String, String)> {
    let cells = blocks(row, "td", |_| true);
    let cells = if cells.len() == 2 {
        cells
    } else {
        let headers = blocks(row, "th", |_| true);
        match (headers.len(), cells.len()) {
            (1, 1) => vec![headers[0].clone(), cells[0].clone()],
            _ => return None,
        }
    };
    let text = |cell: &str| {
        cell.split('<')
            .map(|part| part.split_once('>').map_or(part, |(_, rest)| rest))
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    Some((text(&cells[0]), text(&cells[1])))
}

/// The inner text of every `<tag attributes>…</tag>`, in order.
fn blocks(text: &str, tag: &str, attributes: impl Fn(&str) -> bool) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut index = 0;
    while let Some(offset) = lower[index..].find(&format!("<{tag}")) {
        let open = index + offset;
        let after = &lower[open + 1 + tag.len()..];
        // `<trigger>` and `<trk>` are not `tr` tags.
        match after.chars().next() {
            Some(character) if character.is_alphanumeric() || character == '-' => {
                index = open + 1;
                continue;
            }
            _ => {}
        }
        let Some(open_end) = lower[open..].find('>').map(|end| open + end) else {
            break;
        };
        let close = format!("</{tag}");
        let Some(close_at) = lower[open_end..].find(&close).map(|end| open_end + end) else {
            break;
        };
        if attributes(&lower[open..open_end]) {
            found.push(text[open_end + 1..close_at].to_owned());
        }
        index = close_at + close.len();
    }
    found
}

/// The first `"key": "value"` string member of `text`: JSON-LD is flat enough here that a small
/// scanner is enough, and it cannot be confused by nesting.
fn member(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut index = 0;
    while let Some(offset) = text[index..].find(&needle) {
        let at = index + offset + needle.len();
        let rest = text[at..].trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            index = at;
            continue;
        };
        let rest = rest.trim_start();
        if let Some(rest) = rest.strip_prefix('"') {
            let mut value = String::new();
            let mut escaped = false;
            for character in rest.chars() {
                match (escaped, character) {
                    (true, other) => {
                        value.push(other);
                        escaped = false;
                    }
                    (false, '\\') => escaped = true,
                    (false, '"') => return Some(value),
                    (false, other) => value.push(other),
                }
            }
            return None;
        }
        // A number or boolean member is not a string.
        let literal: String = rest
            .chars()
            .take_while(|character| !matches!(*character, ',' | '}' | '\n'))
            .collect();
        let literal = literal.trim();
        if !literal.is_empty() {
            return Some(literal.to_owned());
        }
        index = at;
    }
    None
}

/// The balanced `{…}` object that follows `"key":`.
fn object(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let at = text.find(&needle)? + needle.len();
    let open = at + text[at..].find('{')?;
    let mut depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, character) in text[open..].char_indices() {
        match (escaped, in_string, character) {
            (true, _, _) => escaped = false,
            (false, true, '\\') => escaped = true,
            (false, _, '"') => in_string = !in_string,
            (false, false, '{') => depth += 1,
            (false, false, '}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(text[open..open + offset + 1].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}
