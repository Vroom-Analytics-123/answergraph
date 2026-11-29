//! Readable-text extraction and the normalized hash used by snapshot provenance.

use sha2::{Digest, Sha256};

/// Strip the parts of an HTML document that are not readable evidence, then normalize.
pub fn readable_text(content_type: &str, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let content_type = content_type.to_ascii_lowercase();
    let html = content_type.contains("html")
        || content_type.contains("xml")
        || text.to_ascii_lowercase().contains("<html")
        || text.to_ascii_lowercase().contains("<body");
    if html {
        strip_html(&text)
    } else {
        normalize_text(&text)
    }
}

/// The stable form used for snapshot hashes: whitespace collapsed, ends trimmed.
pub fn normalize_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn text_hash(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("sha256:{}", hex(&hasher.finalize()))
}

// shortcut: a tag/entity stripper, not a DOM parser; upgrade if a curated source needs
// script-like text or attributes that contain `>`.
fn strip_html(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if lower[index..].starts_with("<!--") {
            if let Some(end) = lower[index + 4..].find("-->") {
                index += 4 + end + 3;
                continue;
            }
            break;
        }
        if lower[index..].starts_with('<') {
            let Some(end) = lower[index..].find('>') else {
                out.push('<');
                index += 1;
                continue;
            };
            let tag = &lower[index + 1..index + end];
            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            if !closing && is_skipped(name) {
                let close = format!("</{name}");
                if let Some(relative) = lower[index + end + 1..].find(&close) {
                    let after = index + end + 1 + relative + close.len();
                    index = lower[after..]
                        .find('>')
                        .map_or(lower.len(), |offset| after + offset + 1);
                } else {
                    index = lower.len();
                }
                continue;
            }
            if is_block(name) {
                out.push(' ');
            }
            index += end + 1;
            continue;
        }
        let character = input[index..].chars().next().unwrap();
        out.push(character);
        index += character.len_utf8();
    }
    normalize_text(&decode_entities(&out))
}

fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "script" | "style" | "nav" | "noscript" | "svg" | "template"
    )
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "br"
            | "div"
            | "dl"
            | "dt"
            | "dd"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "td"
            | "th"
            | "tr"
            | "ul"
    )
}

fn decode_entities(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        if bytes[index] == b'&'
            && let Some(relative) = text[index..].find(';')
            && let Some(decoded) = decode_entity(&text[index + 1..index + relative])
        {
            out.push_str(&decoded);
            index += relative + 1;
            continue;
        }
        let character = text[index..].chars().next().unwrap();
        out.push(character);
        index += character.len_utf8();
    }
    out
}

fn decode_entity(entity: &str) -> Option<String> {
    let named = match entity {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "rsquo" => "’",
        "lsquo" => "‘",
        "ldquo" => "“",
        "rdquo" => "”",
        _ => {
            let code = if let Some(hex) = entity.strip_prefix("#x") {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                entity.strip_prefix('#')?.parse::<u32>().ok()?
            };
            return char::from_u32(code).map(|character| character.to_string());
        }
    };
    Some(named.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
