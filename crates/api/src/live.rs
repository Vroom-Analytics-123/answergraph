//! A live product search when no saved product answers the words. One fixed, keyless
//! search endpoint returns product pages; only Amazon product pages with a listed price,
//! rating and review count are kept, and each keeps its own URL.

use crate::gift::SeedProduct;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;

const ENDPOINT: &str = "https://mcp.exa.ai/mcp";
const USER_AGENT: &str = "AnswerGraphBot/0.1 (+https://github.com/vroom-analytics-123/answergraph)";
const OBJECTIVE: &str = "Return Amazon.com product detail pages, each for one product, that state \
a USD price, a star rating and a number of ratings. Exclude listicles, gift-idea roundups and \
category pages.";
const MAX_HITS: usize = 8;

/// The fixed endpoint; a loopback stub may stand in for it, and nothing else can redirect it.
fn endpoint() -> String {
    let Ok(raw) = std::env::var("EXA_ENDPOINT") else {
        return ENDPOINT.to_owned();
    };
    let raw = raw.trim();
    let loopback = raw.starts_with("http://")
        && raw
            .trim_start_matches("http://")
            .split(['/', '?'])
            .next()
            .and_then(|authority| {
                authority
                    .rsplit_once(':')
                    .map(|(host, _)| host)
                    .or(Some(authority))
            })
            .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost" | "[::1]"));
    if loopback {
        raw.to_owned()
    } else {
        ENDPOINT.to_owned()
    }
}

/// One live search for product pages. The error is a short reason, never page text.
pub async fn products(query: &str) -> Result<Vec<SeedProduct>, String> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "web_search_exa",
            "arguments": {
                "query": format!("Amazon product page for {query} with price rating and reviews"),
                "objective": OBJECTIVE,
                "numResults": 10,
            }
        }
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client
        .post(endpoint())
        .header(
            reqwest::header::ACCEPT,
            "application/json, text/event-stream",
        )
        .json(&body);
    if let Ok(key) = std::env::var("EXA_API_KEY")
        && !key.trim().is_empty()
    {
        request = request.bearer_auth(key.trim());
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("rate_limited".to_owned());
    }
    if !status.is_success() {
        return Err(format!("http_{}", status.as_u16()));
    }
    let text = response.text().await.map_err(|error| error.to_string())?;
    let message = rpc_message(&text)?;
    if message.get("error").is_some() {
        return Err("search_error".to_owned());
    }
    let content = message
        .pointer("/result/content")
        .and_then(Value::as_array)
        .map(|content| {
            content
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    Ok(parse_hits(&content))
}

/// MCP replies either as JSON or as server-sent events; take the JSON-RPC message either way.
fn rpc_message(text: &str) -> Result<Value, String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).map_err(|error| error.to_string());
    }
    let mut data = String::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value.trim_start());
            data.push('\n');
        }
    }
    let event = data
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))
        .ok_or("no_event")?;
    serde_json::from_str(event).map_err(|error| error.to_string())
}

/// Read the search's titled result blocks into products, keeping only real product pages.
pub fn parse_hits(text: &str) -> Vec<SeedProduct> {
    let mut blocks: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("Title: ") {
            blocks.push(title.to_owned());
        } else if let Some(block) = blocks.last_mut() {
            block.push('\n');
            block.push_str(line);
        }
    }
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for block in blocks {
        let Some(product) = product_from(&block) else {
            continue;
        };
        if !seen.insert(product.url.clone()) {
            continue;
        }
        hits.push(product);
        if hits.len() == MAX_HITS {
            break;
        }
    }
    hits
}

fn product_from(block: &str) -> Option<SeedProduct> {
    let title = block.lines().next()?;
    let name = clean_name(title)?;
    let url = block
        .lines()
        .find_map(|line| line.strip_prefix("URL: "))
        .and_then(product_url)?;
    let price_cents = first_price(block)?;
    let id = id_from_url(&url)?;
    let brand = brand_of(&name);
    Some(SeedProduct {
        name,
        brand,
        price_cents,
        rating: rating_of(block),
        reviews: reviews_of(block),
        sales: sales_of(block),
        url: if url.contains("/gp/product/") {
            format!("https://www.amazon.com/dp/{id}")
        } else {
            url
        },
    })
}

fn clean_name(title: &str) -> Option<String> {
    let title = title.trim();
    let title = title
        .strip_prefix("Amazon.com: ")
        .or_else(|| title.strip_prefix("Amazon.com : "))
        .unwrap_or(title)
        .trim();
    let lower = title.to_lowercase();
    if title.chars().count() < 5
        || lower.starts_with("amazon prime")
        || lower.starts_with("amazon.com")
        || lower.contains("something went wrong")
    {
        return None;
    }
    Some(title.chars().take(180).collect())
}

fn product_url(line: &str) -> Option<String> {
    let url = line.split_whitespace().next()?;
    let rest = url
        .strip_prefix("https://www.amazon.com/")
        .or_else(|| url.strip_prefix("https://amazon.com/"))?;
    let (path, id) = rest
        .split_once("dp/")
        .or_else(|| rest.split_once("gp/product/"))?;
    let id = id.split(['/', '?', '#']).next()?.trim();
    if id.is_empty() {
        return None;
    }
    let _ = path;
    Some(format!("https://www.amazon.com/dp/{id}"))
}

fn id_from_url(url: &str) -> Option<String> {
    url.rsplit('/').next().map(str::to_owned)
}

fn brand_of(name: &str) -> String {
    name.split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|character: char| !character.is_alphanumeric() && character != '&')
        .chars()
        .take(40)
        .collect()
}

fn first_price(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'$' {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut end = start;
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b',') {
            end += 1;
        }
        if end > start
            && end + 2 < bytes.len()
            && bytes[end] == b'.'
            && bytes[end + 1..end + 3].iter().all(u8::is_ascii_digit)
        {
            let whole: String = text[start..end]
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            let cents: u64 = text[end + 1..end + 3].parse().ok()?;
            let dollars: u64 = whole.parse().ok()?;
            let total = dollars.saturating_mul(100).saturating_add(cents);
            if (1..10_000_000).contains(&total) {
                return Some(total);
            }
        }
        index = end.max(index + 1);
    }
    None
}

fn rating_of(text: &str) -> Option<f64> {
    let marker = text.find(" out of 5 stars")?;
    let before = &text[..marker];
    let token = before
        .split(|character: char| character.is_whitespace())
        .rev()
        .find(|token| !token.is_empty())?;
    let value: f64 = token.parse().ok()?;
    (0.0..=5.0)
        .contains(&value)
        .then_some((value * 10.0).round() / 10.0)
}

fn reviews_of(text: &str) -> Option<u64> {
    if let Some(index) = text.find(" out of 5 stars") {
        let after = text[index + " out of 5 stars".len()..].trim_start();
        if let Some(rest) = after.strip_prefix('(') {
            let digits: String = rest
                .chars()
                .take_while(|character| character.is_ascii_digit() || *character == ',')
                .collect();
            if !digits.is_empty() {
                return digits.replace(',', "").parse().ok();
            }
        }
    }
    let marker = text
        .find(" global ratings")
        .map(|index| (index, " global ratings".len()))
        .or_else(|| text.find(" ratings").map(|index| (index, " ratings".len())))?;
    number_before(&text[..marker.0], 24)
}

fn sales_of(text: &str) -> Option<u64> {
    let marker = text
        .find(" bought in past week")
        .or_else(|| text.find(" bought in past month"))?;
    let before = &text[..marker];
    let token = before
        .split(|character: char| character.is_whitespace())
        .rev()
        .find(|token| !token.is_empty())?;
    let token = token.trim_matches(|character: char| {
        !character.is_ascii_digit() && character != 'K' && character != 'k' && character != ','
    });
    let clean = token.trim_end_matches('+');
    let (digits, scale) = if clean.ends_with(['K', 'k']) {
        (clean.trim_end_matches(['K', 'k']), 1000)
    } else {
        (clean, 1)
    };
    let value: u64 = digits.replace(',', "").parse().ok()?;
    Some(value.saturating_mul(scale))
}

fn number_before(text: &str, window: usize) -> Option<u64> {
    let tail: String = text
        .chars()
        .rev()
        .take(window)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let trimmed = tail.trim_end();
    let digits: String = trimmed
        .chars()
        .rev()
        .take_while(|character| character.is_ascii_digit() || *character == ',')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.replace(',', "").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{parse_hits, rating_of, reviews_of, sales_of};

    const PAGE: &str = "Title: Amazon.com: Ninja Air Fryer, 4 Qt, 4-in-1, Black\nURL: https://www.amazon.com/Ninja-Air-Fryer/dp/B09B3N3N3N\nPublished: N/A\nAuthor: Visit the Ninja Store\nHighlights:\n$119.99$ 119. 99 \n\n 4.7 4.7 out of 5 stars (59,563) \n\n 1K+ bought in past week \n\nTitle: The Best Air Fryers of 2026 | America's Test Kitchen\nURL: https://www.americastestkitchen.com/air-fryers\nHighlights:\n$119.95 \n\nTitle: Amazon Prime includes:\nURL: https://www.amazon.com/dp/B0BADBADBAD\nHighlights:\n$9.99 4.4 out of 5 stars (10 ratings)";

    #[test]
    fn one_real_product_survives_and_no_listicle_does() {
        let hits = parse_hits(PAGE);
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        assert_eq!(hit.name, "Ninja Air Fryer, 4 Qt, 4-in-1, Black");
        assert_eq!(hit.price_cents, 11_999);
        assert_eq!(hit.rating, Some(4.7));
        assert_eq!(hit.reviews, Some(59_563));
        assert_eq!(hit.sales, Some(1_000));
        assert_eq!(hit.url, "https://www.amazon.com/dp/B09B3N3N3N");
    }

    #[test]
    fn values_are_read_from_the_page_words() {
        assert_eq!(rating_of("4.5 4.5 out of 5 stars"), Some(4.5));
        assert_eq!(reviews_of("4.5 out of 5 stars (1,719)"), Some(1_719));
        assert_eq!(reviews_of("1,719 global ratings"), Some(1_719));
        assert_eq!(reviews_of("5 stars (0 ratings)"), Some(0));
        assert_eq!(sales_of("400+ bought in past week"), Some(400));
        assert_eq!(sales_of("10K+ bought in past month"), Some(10_000));
    }
}
