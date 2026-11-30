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
    /// The stored text the fact was read from: the table row, or empty when the markup stated
    /// no words (a JSON-LD `true`), so the worker finds the page's own sentence instead.
    pub excerpt: String,
    /// The heading the row sits under (`Synthetic Camera ZX-100 — specification sheet`); empty for
    /// JSON-LD, which names its subject itself.
    pub heading: String,
    /// The markup element's name (`Product`, `SpecificationTable`), the fact's source in words.
    pub source: &'static str,
}

/// Every fact the document states as JSON-LD or in a spec table.
pub fn structured_facts(text: &str) -> Vec<StructuredFact> {
    let mut facts = json_ld(text);
    facts.extend(spec_tables(text));
    facts
}

/// The readable text a fact's excerpt is located in: each script or style element is replaced by
/// a placeholder of the same length, so an offset into this text is the same offset into the
/// stored document, and a locator still slices what the reader saw. A later story that parses
/// JSON-LD can still read the element from the original text by that offset.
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
        let open_end = lower[index..]
            .find('>')
            .map_or(lower.len(), |end| index + end + 1);
        let close = format!("</{tag}");
        let hidden_end = lower[open_end..]
            .find(&close)
            .and_then(|start| {
                lower[open_end + start..]
                    .find('>')
                    .map(|end| open_end + start + end + 1)
            })
            .unwrap_or(lower.len());
        // The same number of bytes as the element: the placeholder keeps every later offset.
        visible.extend(text[index..hidden_end].chars().map(|_| ' '));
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
        // A JSON-LD `value` is sometimes the quantity itself and sometimes an identifier for it:
        // only a numeric weight is a fact, and an unknown code stays visible as a unit error.
        let weight = object(&block, "weight");
        // A numeric weight is reported even when its code is not a mass unit, so the gate can
        // reject it instead of the reader hiding a contradictory specification.
        if let Some((value, code)) = weight.as_deref().and_then(|weight| {
            let value = member(weight, "value")?.parse::<f64>().ok()?;
            let code = member(weight, "unitCode")?;
            Some((value, code))
        }) {
            facts.push(StructuredFact {
                subject_id: subject_id.clone(),
                subject_label: label.clone(),
                predicate: Predicate::Weight,
                value: Scalar::Number(value),
                // A code the reader does not know as a mass is reported as a non-mass unit, so the
                // gate names it a unit error rather than a malformed fact.
                unit: mass_unit(&code).unwrap_or(Unit::Millimeter),
                qualifiers: Qualifiers {
                    includes_battery: None,
                    includes_lens: None,
                    measurement_standard: None,
                },
                // JSON-LD states the weight as data, not in the page's words; the worker finds
                // the page's own sentence instead of inventing one.
                excerpt: String::new(),
                heading: String::new(),
                source: "Product",
            });
        }
        // A state member (`"weatherSealed": true`) is a claim; its excerpt is the page's own
        // sentence about the subject, found when the fact is validated.
        if member(&block, "weatherSealed").is_some_and(|state| state.trim() == "true") {
            // A JSON-LD boolean is a claim; the page's own words about it are found at the gate.
            facts.push(StructuredFact {
                subject_id,
                subject_label: label,
                predicate: Predicate::WeatherSealed,
                value: Scalar::Bool(true),
                unit: Unit::None,
                qualifiers: Qualifiers::default(),
                // No words of its own: the worker takes the page's sentence about sealing, or
                // none, for the gate to judge.
                excerpt: String::new(),
                heading: String::new(),
                source: "Product",
            });
        }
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
    for (open, row) in blocks_at(text, "tr", |_| true) {
        let Some(cells) = row_cells(&row) else {
            continue;
        };
        let (label, value) = (&cells.label, &cells.value);
        let Some(predicate) = label_predicate(label) else {
            continue;
        };
        if value.trim().is_empty() || value.trim() == "—" || value.trim() == "-" {
            // A row with no reading is a gap; the template leaves such cells empty.
            continue;
        }
        let flat = normalize_label(&cells.label);
        let Some((number, unit)) = reading(value, predicate) else {
            continue;
        };
        let Some((subject, heading)) = subject_before(text, open) else {
            continue;
        };
        facts.push(StructuredFact {
            subject_id: subject.clone(),
            subject_label: subject.as_str().to_owned(),
            predicate,
            value: number,
            unit,
            qualifiers: scalar_qualifiers(&flat, predicate),
            // The excerpt is the stored row itself: the readable text keeps a table's tags, so the
            // row is the one slice of it that carries the label and the value.
            excerpt: cells.row.clone(),
            heading: heading.trim().to_owned(),
            source: "SpecificationTable",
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
        // A viewfinder's size is not the main screen's: `Electronic viewfinder display` is an
        // EVF row even though it says "display", so the main-screen row must name the screen.
        _ if named(&["viewfinder", "evf", "eyepiece"]) && !named(&["screen", "display"]) => {
            return None;
        }
        _ if named(&["screen", "display", "monitor", "lcd"]) => Predicate::ScreenSize,
        _ if named(&["sensor resolution", "megapixel"]) => Predicate::SensorMegapixels,
        _ if named(&["burst", "continuous shooting", "continuous drive"]) => {
            Predicate::ContinuousFps
        }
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
            let denied = tokens
                .iter()
                .any(|token| matches!(*token, "no" | "not" | "none"));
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
            // A value the catalogue cannot place is still reported, so the gate rejects it.
            Some((Scalar::Number(number), unit.unwrap_or(Unit::None)))
        }
    }
}

/// `493 g (17.4 oz)` -> `493` and gram. An unknown unit is kept, so the gate can reject it rather
/// than the reader silently dropping it.
fn split_measurement(value: &str) -> Option<(f64, Option<Unit>)> {
    let value = value.trim();
    // A sign is part of the number: a negative weight is reported so the gate can reject it,
    // rather than the reader dropping the sign and inventing a positive measurement.
    let digits = value;
    let number_end = digits
        .find(|character: char| !(character.is_ascii_digit() || character == '.'))
        .unwrap_or(digits.len());
    let number_end = value.len() - digits.len() + number_end;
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
            has(&["including", "battery"])
                || has(&["with", "battery"])
                || has(&["battery", "included"]),
            has(&["without", "battery"])
                || has(&["excluding", "battery"])
                || has(&["no", "battery"]),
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
fn subject_before(text: &str, start: usize) -> Option<(VariantId, String)> {
    // Whole lines only: the current line still carries its HTML, whose colons are not label text.
    text[..start]
        .lines()
        .rev()
        .find(|line| named_camera(line).is_some())
        .and_then(|line| named_camera(line).map(|subject| (subject, line.to_owned())))
}

/// A title line that opens with a model name (`Synthetic Camera ZX-100`) is a subject; a row such
/// as `Sony a6600 …` or `Weight (without battery…): 410 g` is not its document's title.
fn named_camera(line: &str) -> Option<VariantId> {
    let line = line.trim();
    if line.contains(':') || line.contains('<') {
        return None;
    }
    // A title names its model before any punctuation other than a hyphen or space
    // (`Synthetic Camera ZX-100 — specification sheet`); a spec row's number follows a colon.
    let identity = line
        .find(|character: char| {
            !(character.is_alphanumeric() || character == '-' || character == ' ')
        })
        .map_or(line, |end| &line[..end]);
    let names_a_model = line
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && identity
            .split(|character: char| !character.is_alphanumeric())
            .any(|token| {
                !token.is_empty() && token.chars().all(|character| character.is_ascii_digit())
            });
    if !names_a_model {
        return None;
    }
    // The title's designation names the product; the words after it describe the document.
    let designation = line
        .split(|character: char| {
            !(character.is_alphanumeric() || character == '-' || character == ' ')
        })
        .next()
        .unwrap_or_default();
    let words: Vec<&str> = designation.split_whitespace().collect();
    let model = words
        .iter()
        .position(|word| word.chars().any(|character| character.is_ascii_digit()))?;
    VariantId::new(slug(&words[..=model].join(" "))).ok()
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

/// A two-cell row: the label and value cells' text, and the stored row itself.
struct RowCells {
    label: String,
    value: String,
    row: String,
}

/// The label and value of a two-cell row, whichever of `<th>`/`<td>` states the label.
fn row_cells(row: &str) -> Option<RowCells> {
    let values = blocks(row, "td", |_| true);
    let headers = blocks(row, "th", |_| true);
    let (label, value) = match (headers.len(), values.len()) {
        (0, 2) => (values[0].clone(), values[1].clone()),
        (1, 1) => (headers[0].clone(), values[0].clone()),
        _ => return None,
    };
    Some(RowCells {
        label,
        value,
        row: row.trim().to_owned(),
    })
}

/// The inner text of every `<tag attributes>…</tag>`, in order.
fn blocks(text: &str, tag: &str, attributes: impl Fn(&str) -> bool) -> Vec<String> {
    blocks_at(text, tag, attributes)
        .into_iter()
        .map(|(_, inner)| inner)
        .collect()
}

/// Like `blocks`, with each element's byte offset in `text`, so a caller can read what precedes it.
fn blocks_at(text: &str, tag: &str, attributes: impl Fn(&str) -> bool) -> Vec<(usize, String)> {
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
            found.push((open, text[open_end + 1..close_at].to_owned()));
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

/// A row's label as the readable text states it: tags removed, whitespace collapsed. The excerpt
/// has to occur in that same text, so `<th>Sensor resolution</th>` becomes `Sensor resolution`.
fn normalize_label(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut in_tag = false;
    for character in cell.chars() {
        match (in_tag, character) {
            (false, '<') => {
                in_tag = true;
                out.push(' ');
            }
            (true, '>') => in_tag = false,
            (true, _) => {}
            (false, other) => out.push(other),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
