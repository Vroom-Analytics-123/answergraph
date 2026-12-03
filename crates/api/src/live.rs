//! A live product search when no saved product answers the words. Two fixed, keyless
//! sources are tried in order: Amazon's own search page, then Exa's MCP endpoint. Only
//! Amazon product pages with a listed price, rating and review count are kept.

use crate::gift::SeedProduct;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const AMAZON: &str = "https://www.amazon.com/s";
const EXA: &str = "https://mcp.exa.ai/mcp";
const EXA_SEARCH: &str = "https://api.exa.ai/search";
const BROWSER: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const USER_AGENT: &str = "AnswerGraphBot/0.1 (+https://github.com/vroom-analytics-123/answergraph)";
const OBJECTIVE: &str = "Return Amazon.com product detail pages, each for one product, that state \
a USD price, a star rating and a number of ratings. Exclude listicles, gift-idea roundups and \
category pages.";
const MAX_HITS: usize = 8;

/// A fixed endpoint; a loopback stub may stand in for it, and nothing else can redirect it.
fn endpoint(name: &str, fixed: &str) -> String {
    let Ok(raw) = std::env::var(name) else {
        return fixed.to_owned();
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
        fixed.to_owned()
    }
}

/// One live search for product pages. A configured Exa key is the reliable source, so it
/// goes first; without one, Amazon's own page answers before the rate-limited keyless Exa
/// allowance. The error is a short reason, never page text.
pub async fn products(query: &str) -> Result<Vec<SeedProduct>, String> {
    let key = std::env::var("EXA_API_KEY").is_ok_and(|key| !key.trim().is_empty());
    let sources = if key { [true, false] } else { [false, true] };
    let mut reasons = Vec::new();
    for use_exa in sources {
        let answer = if use_exa {
            exa(query).await
        } else {
            amazon(query).await
        };
        match answer {
            Ok(products) => {
                let products = relevant(query, products);
                if products.len() >= 3 {
                    return Ok(products);
                }
                reasons.push("no_relevant_pages".to_owned());
            }
            Err(reason) => reasons.push(reason),
        }
    }
    Err(reasons
        .into_iter()
        .next()
        .unwrap_or_else(|| "no priced product pages were returned".to_owned()))
}

/// Words too general to prove that a product answers a search.
const STOP: [&str; 26] = [
    "and", "the", "for", "with", "from", "that", "this", "your", "under", "over", "into", "its",
    "his", "her", "our", "their", "of", "to", "in", "on", "at", "by", "or", "as", "is", "are",
];

/// Keep a live hit only when its title or brand carries one of the shopper's own words: a
/// page that names none of them is a near miss, not an answer to this search.
pub fn relevant(query: &str, products: Vec<SeedProduct>) -> Vec<SeedProduct> {
    let words: Vec<String> = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_lowercase)
        .filter(|word| !STOP.contains(&word.as_str()))
        .collect();
    if words.is_empty() {
        return products;
    }
    products
        .into_iter()
        .filter(|product| {
            let haystack = format!("{} {}", product.name, product.brand).to_lowercase();
            words.iter().any(|word| names(&haystack, word))
        })
        .collect()
}

/// Words that name the same thing, so a listing is not dropped for choosing the other one.
const SAME: [&[&str]; 3] = [
    &["garbage", "trash", "rubbish", "bin", "waste", "can"],
    &["charger", "charging", "adapter", "adaptor"],
    &["sock", "socks", "sockies", "bootie", "booties"],
];

/// Whether a product title names this word, or the word shoppers usually use instead.
fn names(haystack: &str, word: &str) -> bool {
    let group = SAME
        .iter()
        .find(|group| group.contains(&word))
        .copied()
        .unwrap_or(&[]);
    haystack.contains(word) || group.iter().any(|other| haystack.contains(other))
}

/// Amazon's search page for the shopper's own words, read as plain HTML.
async fn amazon(query: &str) -> Result<Vec<SeedProduct>, String> {
    // A dropped connection is worth a second attempt over HTTP/1.1; a page that answered,
    // a rate limit and a captcha are not.
    let mut last = "the live search could not be reached".to_owned();
    for http1 in [false, true] {
        match amazon_once(query, http1).await {
            Ok(products) => return Ok(products),
            Err(reason) if reason == "rate_limited" || reason.contains("captcha") => {
                return Err(reason);
            }
            Err(reason) => last = reason,
        }
    }
    Err(last)
}

async fn amazon_once(query: &str, http1: bool) -> Result<Vec<SeedProduct>, String> {
    let base = endpoint("AMAZON_ENDPOINT", AMAZON);
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent(BROWSER);
    if http1 {
        builder = builder.http1_only();
    }
    if base == AMAZON
        && let Some(address) = ipv4("www.amazon.com")
    {
        // The hosted machine resolves IPv6 first and has no public IPv6 route, so pinning
        // the A record is what lets the request leave it.
        builder = builder.resolve("www.amazon.com", address);
    }
    let client = builder.build().map_err(|error| error.to_string())?;
    let url = format!("{base}?k={}", encode(query));
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("rate_limited".to_owned());
    }
    if !status.is_success() {
        return Err(format!("http_{}", status.as_u16()));
    }
    let html = response.text().await.map_err(|error| error.to_string())?;
    if html.contains("captchacharacters") {
        return Err("amazon asked for a captcha".to_owned());
    }
    Ok(parse_amazon(&html))
}

/// The first IPv4 address for a host, so a name that also lists IPv6 can still connect.
fn ipv4(host: &str) -> Option<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    (host, 443)
        .to_socket_addrs()
        .ok()?
        .find(|address| address.is_ipv4())
}

/// Read Amazon's search page: each result card keeps only a real product page with a
/// listed price, a star rating and a review count.
pub fn parse_amazon(html: &str) -> Vec<SeedProduct> {
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for chunk in html
        .split("data-component-type=\"s-search-result\"")
        .skip(1)
    {
        let Some(product) = amazon_card(chunk) else {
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

fn amazon_card(chunk: &str) -> Option<SeedProduct> {
    let asin = chunk.split_once("data-asin=\"")?.1.split('"').next()?;
    if asin.len() != 10 || !asin.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    let text = plain(chunk);
    // A sponsored card's heading can be the bare brand; the image alt carries the title.
    let alt = alt_of(chunk).filter(|alt| {
        !alt.to_lowercase().starts_with("sponsored") && alt.split_whitespace().count() >= 2
    });
    let heading = block(chunk, "<h2", "</h2>").map(|heading| plain(&heading));
    let name = clean_name(&alt.or(heading)?)?;
    let price_cents = first_price(&text)?;
    let rating = rating_of(&text).filter(|rating| (0.0..=5.0).contains(rating))?;
    let reviews = reviews_of(&text).filter(|reviews| *reviews > 0)?;
    Some(SeedProduct {
        brand: brand_of(&name),
        name,
        price_cents,
        rating: Some(rating),
        reviews: Some(reviews),
        sales: sales_of(&text),
        image: None,
        url: format!("https://www.amazon.com/dp/{asin}"),
    })
}

/// The words inside one element, without its tags.
fn block(html: &str, open: &str, close: &str) -> Option<String> {
    let inner = html.split_once(open)?.1.split_once('>')?.1;
    Some(inner.split_once(close)?.0.to_owned())
}

/// The image's alt text, the full product title a search card was cut down from.
fn alt_of(chunk: &str) -> Option<String> {
    let image = chunk.find("s-image")?;
    let head = &chunk[..image];
    let start = head.rfind("alt=\"")? + "alt=\"".len();
    let rest = &head[start..];
    Some(plain(&rest[..rest.find('"')?]))
}

/// Card markup becomes the plain words a page shows, so the readers below can read them.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    decode(&out)
}

fn decode(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

/// Percent-encode the shopper's words for the query string; spaces become `+`.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.trim().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The JSON-RPC body for one Exa search. The shopper's own words go out unchanged; the
/// objective is where the product-page constraints belong.
fn exa_body(query: &str) -> Value {
    json!({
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
    })
}

/// Exa's MCP search, the second live source.
async fn exa(query: &str) -> Result<Vec<SeedProduct>, String> {
    // The text hit and its image are found side by side: Exa's MCP search returns the
    // product pages, and a plain search over Amazon answers each page's own image URL.
    let (text, images) = tokio::join!(exa_text(query), exa_images(query));
    let mut products = parse_hits(&text?);
    let images = images.unwrap_or_default();
    for product in &mut products {
        if let Some(id) = id_from_url(&product.url)
            && let Some(image) = images.get(&id)
        {
            product.image = Some(image.clone());
        }
    }
    Ok(products)
}

/// The images Exa lists for the Amazon product pages answering these words: the ASIN
/// of each page, with the image found on it. An error leaves the ASIN image in place.
async fn exa_images(query: &str) -> Result<HashMap<String, String>, String> {
    let Ok(key) = std::env::var("EXA_API_KEY") else {
        return Err("no_key".to_owned());
    };
    let key = key.trim();
    if key.is_empty() {
        return Err("no_key".to_owned());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(endpoint("EXA_SEARCH_ENDPOINT", EXA_SEARCH))
        .header("x-api-key", key)
        .json(&image_body(query))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("http_{}", response.status().as_u16()));
    }
    let text = response.text().await.map_err(|error| error.to_string())?;
    Ok(images_from(&text))
}

fn image_body(query: &str) -> Value {
    json!({
        "query": format!("Amazon product page for {query}"),
        "numResults": 10,
        "includeDomains": ["amazon.com"],
    })
}

/// The image each Amazon product page lists, keyed by the page's ASIN.
fn images_from(text: &str) -> HashMap<String, String> {
    let Ok(page) = serde_json::from_str::<Value>(text) else {
        return HashMap::new();
    };
    let mut images = HashMap::new();
    for result in page
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(url) = result.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Some(image) = result.get("image").and_then(Value::as_str) else {
            continue;
        };
        // Only an Amazon product page names a product of its own, by ASIN.
        let Some(id) = id_from_url(url) else {
            continue;
        };
        let asin = url.starts_with("https://www.amazon.com/")
            && id.len() == 10
            && id
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
        if asin && image.starts_with("https://") {
            images.insert(id, image.to_owned());
        }
    }
    images
}

async fn exa_text(query: &str) -> Result<String, String> {
    let body = exa_body(query);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client
        .post(endpoint("EXA_ENDPOINT", EXA))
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
    Ok(content)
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
    // The guide says it keeps only a page with a price, a rating and a review count, so a
    // hit missing either is not a product here.
    let rating = rating_of(block).filter(|rating| *rating > 0.0)?;
    let reviews = reviews_of(block).filter(|reviews| *reviews > 0)?;
    let id = id_from_url(&url)?;
    let brand = brand_of(&name);
    Some(SeedProduct {
        name,
        brand,
        price_cents,
        rating: Some(rating),
        reviews: Some(reviews),
        sales: sales_of(block),
        image: None,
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
    // Exa's search text states the price as "Price: 13.47 USD", with no dollar sign.
    if let Some(cents) = cents_after(text, "Price:") {
        return Some(cents);
    }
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
    // Exa's search text states it as "Rated 4.8 from 71,913 reviews."
    if let Some(index) = text.find("Rated ") {
        let digits: String = text[index + "Rated ".len()..]
            .chars()
            .take_while(|character| character.is_ascii_digit() || *character == '.')
            .collect();
        if let Ok(value) = digits.parse::<f64>()
            && (0.0..=5.0).contains(&value)
        {
            return Some((value * 10.0).round() / 10.0);
        }
    }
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

/// The cents of the first decimal amount after a marker, such as `13.47` after `Price:`.
fn cents_after(text: &str, marker: &str) -> Option<u64> {
    let rest = &text[text.find(marker)? + marker.len()..];
    let bytes = rest.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b',') {
        end += 1;
    }
    if end == start
        || end + 3 > bytes.len()
        || bytes[end] != b'.'
        || !bytes[end + 1..end + 3].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let whole: String = rest[start..end]
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let cents: u64 = rest[end + 1..end + 3].parse().ok()?;
    let dollars: u64 = whole.parse().ok()?;
    let total = dollars.saturating_mul(100).saturating_add(cents);
    (1..10_000_000).contains(&total).then_some(total)
}

fn reviews_of(text: &str) -> Option<u64> {
    // Exa's search text states them as "Rated 4.8 from 71,913 reviews."
    if let Some(index) = text.find("Rated ")
        && let Some(from) = text[index..].find(" from ")
    {
        let after = &text[index + from + " from ".len()..];
        let digits: String = after
            .chars()
            .take_while(|character| character.is_ascii_digit() || *character == ',')
            .collect();
        if !digits.is_empty() {
            return digits.replace(',', "").parse().ok();
        }
    }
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
    use super::{
        AMAZON, EXA, OBJECTIVE, encode, endpoint, exa_body, first_price, image_body, images_from,
        parse_amazon, parse_hits, rating_of, relevant, reviews_of, sales_of,
    };
    use serde_json::Value;

    #[test]
    fn the_live_search_reads_the_image_that_exa_lists() {
        let page = r#"{"results":[{"url":"https://www.amazon.com/Simple-Joys-Carters-Toddler/dp/B076C17KY9","image":"https://m.media-amazon.com/images/I/71abc.jpg"},{"url":"https://www.example.com/toddler-socks-roundup","image":"https://www.example.com/socks.jpg"},{"url":"https://www.amazon.com/dp/B0CF2118GN","image":"http://not-allowed.example.com/x.jpg"}]}"#;
        let images = images_from(page);
        assert_eq!(images.len(), 1, "only an Amazon product page has an image");
        assert_eq!(
            images.get("B076C17KY9").map(String::as_str),
            Some("https://m.media-amazon.com/images/I/71abc.jpg")
        );
        let body = image_body("toddler socks");
        assert_eq!(body["numResults"], 10);
        assert_eq!(body["includeDomains"], serde_json::json!(["amazon.com"]));
    }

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
        // Exa states the same facts as "Price: 13.47 USD" and "Rated 4.8 from 71,913 reviews."
        assert_eq!(
            first_price("## Pricing & Reviews\nPrice: 13.47 USD."),
            Some(1_347)
        );
        assert_eq!(first_price("Price: 1,299.99 USD."), Some(129_999));
        assert_eq!(rating_of("Rated 4.8 from 71,913 reviews."), Some(4.8));
        assert_eq!(reviews_of("Rated 4.8 from 71,913 reviews."), Some(71_913));
        assert_eq!(rating_of("Rated 9.1 from 5 reviews."), None);
        assert_eq!(first_price("Price: free."), None);
    }

    const EXA_PAGE: &str = "Title: Simple Joys by Carter's Unisex Toddlers and Babies' Crew Socks, 12 Pairs\nURL: https://www.amazon.com/dp/B076C17KY9\nPublished: N/A\nAuthor: N/A\nHighlights:\n# Simple Joys by Carter's baby-boys 12-pack Neutral Sock Low\nBrand: Simple Joys by Carter's\n\n## Pricing & Reviews\nPrice: 13.47 USD.\nRated 4.8 from 71913 reviews.\n\n## Details\nASIN: B076C17KY9\n\n---\n\nTitle: Exegawe Toddler Non Slip Socks, Cute Baby Socks with Grips Crew Socks 5 Pairs\nURL: https://www.amazon.com/Exegawe-Toddler-Socks-Grips-Pairs/dp/B0CF2118GN\nPublished: N/A\nHighlights:\n# Exegawe Toddler Non Slip Socks\n\n## Pricing & Reviews\nPrice: 12.99 USD.\nRated 4.7 from 1,234 reviews.\n\n---\n\nTitle: Best toddler socks roundup 2026\nURL: https://www.example.com/toddler-socks-roundup\nHighlights:\nPrice: 3.99 USD.\nRated 4.9 from 22 reviews.";

    #[test]
    fn an_exa_search_page_is_read_into_the_products_it_names() {
        let hits = parse_hits(EXA_PAGE);
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].name,
            "Simple Joys by Carter's Unisex Toddlers and Babies' Crew Socks, 12 Pairs"
        );
        assert_eq!(hits[0].price_cents, 1_347);
        assert_eq!(hits[0].rating, Some(4.8));
        assert_eq!(hits[0].reviews, Some(71_913));
        assert_eq!(hits[0].url, "https://www.amazon.com/dp/B076C17KY9");
        assert_eq!(hits[1].price_cents, 1_299);
        assert_eq!(hits[1].reviews, Some(1_234));
        assert_eq!(hits[1].url, "https://www.amazon.com/dp/B0CF2118GN");
    }

    const AMAZON_PAGE: &str = r#"<div data-component-type="s-search-result" data-asin="B0C1TODLR1">
<h2><span>Toddler Socks with Grips, 6 Pairs, Cotton, Non-Slip</span></h2>
<img alt="Toddler Socks with Grips, 6 Pairs, Cotton, Non-Slip" class="s-image" src="x.jpg">
<span class="a-offscreen">$12.99</span>
<span class="a-icon-alt">4.6 out of 5 stars</span>
<span class="a-size-base s-underline-text">(2,431)</span>
<span class="a-size-base">3K+ bought in past month</span>
</div>
<div data-component-type="s-search-result" data-asin="B0BADBADBA">
<span class="a-offscreen">$9.99</span>
</div>
<div data-component-type="s-search-result" data-asin="B0C2TODLR2">
<h2>Sponsored</h2>
<img alt="Sponsored - Kitchen Garbage Can, 13 Gallon, Steel" class="s-image">
<span class="a-offscreen">$79.99</span>
<span class="a-icon-alt">5 out of 5 stars</span>
<span>(0 ratings)</span>
</div>"#;

    #[test]
    fn amazon_cards_keep_only_a_priced_and_rated_product() {
        let hits = parse_amazon(AMAZON_PAGE);
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        assert_eq!(
            hit.name,
            "Toddler Socks with Grips, 6 Pairs, Cotton, Non-Slip"
        );
        assert_eq!(hit.brand, "Toddler");
        assert_eq!(hit.price_cents, 1_299);
        assert_eq!(hit.rating, Some(4.6));
        assert_eq!(hit.reviews, Some(2_431));
        assert_eq!(hit.sales, Some(3_000));
        assert_eq!(hit.url, "https://www.amazon.com/dp/B0C1TODLR1");
    }

    #[test]
    fn the_live_search_keeps_the_shoppers_words_and_asks_for_a_product_page() {
        let body = exa_body("cheap coffee grinder");
        let sent = body
            .pointer("/params/arguments/query")
            .and_then(Value::as_str)
            .expect("the request carries a query");
        // Asking Exa the words alone returns blogs and retailer pages, so the live search
        // finds no product at all; the shopper's words must stay inside the request.
        assert!(
            sent.contains("Amazon product page"),
            "asks for a product page"
        );
        assert_eq!(sent.matches("cheap coffee grinder").count(), 1);
        assert_eq!(
            body.pointer("/params/arguments/objective")
                .and_then(Value::as_str),
            Some(OBJECTIVE)
        );
    }

    fn seed(name: &str, brand: &str) -> super::SeedProduct {
        super::SeedProduct {
            name: name.to_owned(),
            brand: brand.to_owned(),
            price_cents: 999,
            rating: Some(4.5),
            reviews: Some(100),
            sales: None,
            image: None,
            url: "https://www.amazon.com/dp/B0CF2118GN".to_owned(),
        }
    }

    #[test]
    fn a_live_hit_must_name_one_of_the_shoppers_words() {
        let products = vec![
            seed("Debra Weitzner Toddler Socks With Grips, 12 Pairs", "Debra"),
            seed("Snarfblats and Dinglehoppers Throw Pillow", "Gizmos"),
            seed("Pokemon Snorlax Plush Toy", "Squishmallows"),
        ];
        let kept = relevant("toddler socks", products.clone());
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].brand, "Debra");
        // A nonsense search names nothing, so nothing survives it.
        assert!(relevant("zorblax quinterly", products.clone()).is_empty());
        // A listing that says "bin" still answers a search for a garbage can.
        let bin = vec![seed(
            "Brabantia NewIcon Pedal Bin 20L (Matt Steel) Soft-Closure Rubbish Bin",
            "Brabantia",
        )];
        assert_eq!(relevant("kitchen garbage can", bin).len(), 1);
        // A word that does appear still matches, whatever its case.
        assert_eq!(relevant("PLUSH toy", products).len(), 1);
    }

    #[test]
    fn a_live_hit_without_a_rating_or_review_count_is_not_a_product() {
        let no_rating = "Title: Some Toddler Socks, 6 Pairs\nURL: https://www.amazon.com/dp/B0CF2118GN\nHighlights:\nPrice: 9.99 USD.";
        assert!(parse_hits(no_rating).is_empty());
        let no_reviews = "Title: Some Toddler Socks, 6 Pairs\nURL: https://www.amazon.com/dp/B0CF2118GN\nHighlights:\nPrice: 9.99 USD.\nRated 4.7 from 0 reviews.";
        assert!(parse_hits(no_reviews).is_empty());
    }

    #[test]
    fn a_captcha_page_keeps_no_product() {
        assert!(parse_amazon("Enter the characters you see below").is_empty());
        assert!(parse_amazon("<div data-asin=\"B0C1TODLR1\"></div>").is_empty());
    }

    #[test]
    fn a_search_is_encoded_into_the_query() {
        assert_eq!(encode("toddler socks"), "toddler+socks");
        assert_eq!(encode("men's & kids"), "men%27s+%26+kids");
        assert_eq!(encode("kitchen garbage can "), "kitchen+garbage+can");
    }

    #[test]
    fn only_a_loopback_endpoint_can_replace_a_fixed_one() {
        // SAFETY: no other test in this binary reads these variables.
        unsafe {
            std::env::set_var("AMAZON_ENDPOINT", "https://example.com/s");
            std::env::set_var("EXA_ENDPOINT", "http://127.0.0.1:9999/mcp");
        }
        assert_eq!(
            endpoint("AMAZON_ENDPOINT", "https://www.amazon.com/s"),
            AMAZON
        );
        assert_eq!(endpoint("EXA_ENDPOINT", EXA), "http://127.0.0.1:9999/mcp");
        assert_eq!(endpoint("MISSING_ENDPOINT", AMAZON), AMAZON);
        // SAFETY: the process is finished with the override.
        unsafe {
            std::env::remove_var("AMAZON_ENDPOINT");
            std::env::remove_var("EXA_ENDPOINT");
        }
    }
}
