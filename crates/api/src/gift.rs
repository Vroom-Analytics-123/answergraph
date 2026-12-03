//! Two hundred saved gift guides built from Google's Holiday 100 2026 and live Amazon
//! product pages, plus a word index over the same products so a search can build a guide
//! on the spot. Every product keeps the page its price and rating were read from.

use answergraph_providers::ember_client::MODEL;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::OnceLock;

const SEED: &str = include_str!("../data/live-guides.json");

#[derive(Deserialize)]
struct SeedFile {
    built: String,
    source: String,
    guides: Vec<SeedGuide>,
}

#[derive(Deserialize, Clone)]
pub struct SeedGuide {
    pub id: String,
    pub label: String,
    pub query: String,
    #[serde(default)]
    pub trend: Option<String>,
    pub products: Vec<SeedProduct>,
}

/// One product as a live product page listed it: a name, a price, a rating and a review
/// count. Nothing here is normalized away from the page it came from.
#[derive(Deserialize, Clone)]
pub struct SeedProduct {
    pub name: String,
    pub brand: String,
    pub price_cents: u64,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub reviews: Option<u64>,
    #[serde(default)]
    pub sales: Option<u64>,
    /// The product image the source page lists, when a live search read one.
    #[serde(default)]
    pub image: Option<String>,
    pub url: String,
}

/// A guide ready to answer a search: saved, matched from saved products, or built live.
#[derive(Clone)]
pub struct Draft {
    pub label: String,
    pub blurb: String,
    pub products: Vec<SeedProduct>,
    pub saved: bool,
    /// Set when a live search was unavailable and the saved index answered instead.
    pub fallback: Option<String>,
}

fn seed() -> Option<&'static SeedFile> {
    static SEED_FILE: OnceLock<Option<SeedFile>> = OnceLock::new();
    SEED_FILE
        .get_or_init(|| serde_json::from_str(SEED).ok())
        .as_ref()
}

pub fn all() -> &'static [SeedGuide] {
    seed().map_or(&[], |file| file.guides.as_slice())
}

pub fn built() -> &'static str {
    seed().map_or("", |file| file.built.as_str())
}

pub fn source() -> &'static str {
    seed().map_or("", |file| file.source.as_str())
}

pub fn find(id: &str) -> Option<&'static SeedGuide> {
    all().iter().find(|guide| guide.id == id)
}

/// The front page cards. `trend` marks the guides taken from Google's Holiday 100 2026.
pub fn cards_json() -> Value {
    json!(
        all()
            .iter()
            .map(|guide| json!({
                "id": guide.id,
                "label": guide.label,
                "blurb": format!(
                    "{} live product pages, compared on price, rating and reviews.",
                    guide.products.len()
                ),
                "products": guide.products.len(),
                "filters": keys(&guide.products).len(),
                "trend": guide.trend.is_some(),
            }))
            .collect::<Vec<_>>()
    )
}

/// A saved gift guide opened from its card: the products and their links, no model call.
pub fn saved_response(guide: &SeedGuide, mode: &str) -> Value {
    let draft = Draft {
        label: guide.label.clone(),
        blurb: blurb(&guide.label, &guide.products),
        products: guide.products.clone(),
        saved: true,
        fallback: None,
    };
    let count = draft.products.len();
    let filters = keys(&draft.products).len();
    let steps = json!([
        {
            "label": "Opened the saved gift guide",
            "detail": "No live search: the guide already holds its products and their links.",
            "ms": 0,
        },
        {
            "label": format!("Read the {} guide", guide.label),
            "detail": format!("{count} products, each with the product page it was read from."),
            "ms": 0,
        },
        {
            "label": "Loaded cited values",
            "detail": "Prices, ratings and review counts, each linking its product page.",
            "ms": 0,
        },
        {
            "label": "Set the default filters",
            "detail": format!("{filters} filters, each counting the same for a saved guide."),
            "ms": 0,
        },
    ]);
    response(&draft, &guide.query, None, steps, mode)
}

/// Products in the saved guides whose name carries the search's head word. This is how a
/// search that names no saved guide still gets a guide without reaching the web.
pub fn match_query(query: &str) -> Option<Draft> {
    let words = tokens(query);
    if words.is_empty() {
        return None;
    }
    // A guide's label names it when it carries at least two of the words (one for a
    // one-word search). A single stray word such as "first" cannot pull in a chair guide.
    let needed = words.len().min(2);
    let mut named: Vec<(usize, &SeedGuide)> = all()
        .iter()
        .map(|guide| {
            let label = tokens(&guide.label);
            (
                words.iter().filter(|word| label.contains(word)).count(),
                guide,
            )
        })
        .filter(|(score, _)| *score > 0 && *score >= needed)
        .collect();
    named.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    if let Some((_, guide)) = named.first() {
        return Some(Draft {
            label: guide.label.clone(),
            blurb: blurb(&guide.label, &guide.products),
            products: guide.products.clone(),
            saved: false,
            fallback: None,
        });
    }
    let mut products: Vec<SeedProduct> = Vec::new();
    for guide in all() {
        for product in &guide.products {
            let name = tokens(&product.name);
            // Every content word must name the product; one shared generic word such as
            // "first" or "time" would otherwise pull in toys and first-aid kits.
            let named = words.iter().all(|word| name.contains(word));
            if named && !products.iter().any(|kept| kept.url == product.url) {
                products.push(product.clone());
            }
        }
    }
    if products.len() < 3 {
        return None;
    }
    products.truncate(8);
    let label = label_of(query);
    Some(Draft {
        blurb: blurb(&label, &products),
        label,
        products,
        saved: false,
        fallback: None,
    })
}

/// A guide built from a live product search, titled with the shopper's own words.
pub fn draft(query: &str, products: Vec<SeedProduct>) -> Draft {
    let label = label_of(query);
    Draft {
        blurb: blurb(&label, &products),
        label,
        products,
        saved: false,
        fallback: None,
    }
}

/// Saved products that name any of the shopper's words, best match first.
pub fn closest(query: &str, limit: usize) -> Vec<SeedProduct> {
    let words = tokens(query);
    if words.is_empty() {
        return Vec::new();
    }
    // Two shared words for a multi-word search: "flat" alone must not match a flat iron.
    let needed = if words.len() == 1 { 1 } else { 2 };
    let mut matches: Vec<(usize, &SeedProduct)> = Vec::new();
    for guide in all() {
        for product in &guide.products {
            if matches.iter().any(|(_, kept)| kept.url == product.url) {
                continue;
            }
            let haystack = tokens(&format!("{} {}", product.name, product.brand));
            let hits = words.iter().filter(|word| haystack.contains(word)).count();
            if hits >= needed {
                matches.push((hits, product));
            }
        }
    }
    matches.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.reviews.unwrap_or(0).cmp(&a.1.reviews.unwrap_or(0)))
            .then_with(|| a.1.price_cents.cmp(&b.1.price_cents))
    });
    matches
        .into_iter()
        .take(limit)
        .map(|(_, product)| product.clone())
        .collect()
}

/// When no live product page can be read, answer with real saved products and say exactly
/// what they are: a labelled fallback, never an error page and never an invented product.
pub fn fallback(query: &str, reason: &str) -> Draft {
    let label = label_of(query);
    let words = tokens(query);
    let mut products = closest(query, 6);
    if products.len() < 3 {
        // A guide named by the query's subject ("sandal" ends Coach Margot Sandal) is closer
        // than the bestsellers; "flat" in "flat feet" must not pick a flats guide.
        let subject = words.last();
        products = all()
            .iter()
            .find(|guide| {
                let label = tokens(&guide.label);
                subject.is_some_and(|word| label.contains(word))
            })
            .map_or_else(Vec::new, |guide| guide.products.clone());
    }
    // Never pad with bestsellers: a meat thermometer is not an answer to "toddler socks".
    // A search the saved index cannot fill is reported by the caller, not widened here.
    let count = products.len();
    Draft {
        blurb: format!(
            "{label}: live product pages were unavailable ({reason}), so this guide shows {count} real products from the saved index. They are not a live result for this exact search; every price, rating and review count is the one its product page listed."
        ),
        label,
        products,
        saved: false,
        fallback: Some(reason.to_owned()),
    }
}

/// The filters a guide can honestly show: price always, then only a value every product has.
pub fn keys(products: &[SeedProduct]) -> Vec<&'static str> {
    let mut keys = vec!["price"];
    if products.iter().all(|product| product.rating.is_some()) {
        keys.push("rating");
    }
    if products.iter().all(|product| product.reviews.is_some()) {
        keys.push("reviews");
    }
    if products.iter().all(|product| product.sales.is_some()) {
        keys.push("sales");
    }
    keys
}

/// The filter weights the shopper's words move, always totalling 100.
pub(super) fn weights(keys: &[&str], budget: bool, priorities: &[&str]) -> Vec<f64> {
    let mut raw: Vec<f64> = keys
        .iter()
        .map(|key| match *key {
            "price" => 30.0,
            "rating" => 30.0,
            _ => 20.0,
        })
        .collect();
    let mut boost = |key: &str, value: f64| {
        if let Some(index) = keys.iter().position(|candidate| *candidate == key) {
            raw[index] = value;
        }
    };
    if budget || priorities.contains(&"price") {
        boost("price", 50.0);
    }
    if priorities.contains(&"rating") {
        boost("rating", 45.0);
    }
    if priorities.contains(&"reviews") {
        boost("reviews", 45.0);
    }
    if priorities.contains(&"sales") {
        boost("sales", 45.0);
    }
    let sum: f64 = raw.iter().sum();
    raw.iter()
        .map(|weight| ((weight / sum) * 1000.0).round() / 10.0)
        .collect()
}

/// The priorities a query states, from the same plain words the filters use.
pub fn priorities(query: &str) -> Vec<&'static str> {
    let lower = query.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let mut priorities = Vec::new();
    if lower.contains('$') || says(&["cheap", "budget", "affordable", "deal", "bargain"]) {
        priorities.push("price");
    }
    if says(&["top rated", "rating", "rated", "stars", "quality"]) {
        priorities.push("rating");
    }
    if says(&["review", "reliable", "trusted"]) {
        priorities.push("reviews");
    }
    if says(&["popular", "trending", "bestsell", "bought", "best selling"]) {
        priorities.push("sales");
    }
    priorities
}

/// The one response shape the map reads, for a saved gift guide or one built on the spot.
pub fn response(
    draft: &Draft,
    query: &str,
    budget: Option<u64>,
    steps: Value,
    mode: &str,
) -> Value {
    let keys = keys(&draft.products);
    let priorities: Vec<&'static str> = priorities(query)
        .into_iter()
        .filter(|priority| keys.contains(priority))
        .collect();
    let weights = weights(&keys, budget.is_some(), &priorities);
    let filters: Vec<Value> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let (label, unit, better, hint, source) = meta(key);
            json!({
                "key": key,
                "label": label,
                "unit": unit,
                "better": better,
                "hint": hint,
                "source": source,
                "weight": weights[index],
                "from_query": priorities.contains(key) || (*key == "price" && budget.is_some()),
            })
        })
        .collect();
    let products: Vec<Value> = draft
        .products
        .iter()
        .map(|product| product_json(product, &keys))
        .collect();
    let ember = if draft.saved {
        json!({
            "mode": "saved",
            "model": MODEL,
            "by": "guide",
            "trace_id": null,
            "cost": null,
            "network_attempts": 0,
            "note": "A saved gift guide opens without a model call.",
        })
    } else if let Some(reason) = &draft.fallback {
        json!({
            "mode": mode,
            "model": MODEL,
            "by": "none",
            "trace_id": null,
            "cost": null,
            "network_attempts": 0,
            "note": format!(
                "No model call: the live product search was unavailable ({reason}); this guide uses the saved product index."
            ),
        })
    } else {
        json!({
            "mode": mode,
            "model": MODEL,
            "by": "none",
            "trace_id": null,
            "cost": null,
            "network_attempts": 0,
            "note": if mode == "synthetic" {
                "Sample mode: the guide was built from the saved product pages on this machine."
            } else {
                "No model call: this guide was built from live product pages."
            },
        })
    };
    json!({
        "supported": true,
        "query": query,
        "title": draft.label,
        "category": "gift",
        "category_label": draft.label,
        "blurb": draft.blurb,
        "parsed": {
            "by": if draft.saved {
                "guide"
            } else if draft.fallback.is_some() {
                "fallback"
            } else {
                "rules"
            },
            "subject": draft.label,
            "priorities": priorities,
            "raw_priorities": [],
            "priorities_from_words": false,
            "budget_cents": budget,
        },
        "filters": filters,
        "products": products,
        "steps": steps,
        "ember": ember,
    })
}

pub(super) fn product_json(product: &SeedProduct, keys: &[&str]) -> Value {
    let mut values = Map::new();
    values.insert("price".to_owned(), json!(product.price_cents as f64));
    if keys.contains(&"rating") {
        values.insert("rating".to_owned(), json!(product.rating.unwrap_or(0.0)));
    }
    if keys.contains(&"reviews") {
        values.insert("reviews".to_owned(), json!(product.reviews.unwrap_or(0)));
    }
    if keys.contains(&"sales") {
        values.insert("sales".to_owned(), json!(product.sales.unwrap_or(0)));
    }
    json!({
        "id": id_from_url(&product.url).unwrap_or_default(),
        "name": product.name,
        "brand": product.brand,
        "price_cents": product.price_cents,
        "price_source": product.url,
        "source": product.url,
        // The image the live search read, or Amazon's own small image for the ASIN. A
        // missing image answers with a placeholder the browser drops, so rows without one
        // stay text-only rather than broken.
        "image": product.image.clone().or_else(|| image_of(&product.url)),
        "values": values,
    })
}

pub(super) fn meta(
    key: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match key {
        "rating" => (
            "Rating",
            "stars",
            "higher",
            "The average star rating the product page lists.",
            "https://en.wikipedia.org/wiki/Online_review",
        ),
        "reviews" => (
            "Reviews",
            "ratings",
            "higher",
            "How many ratings the product page lists.",
            "https://en.wikipedia.org/wiki/Online_review",
        ),
        "sales" => (
            "Bought last month",
            "bought/mo",
            "higher",
            "The rounded 'bought in past month' count the page lists.",
            "https://www.amazon.com/gp/bestsellers",
        ),
        _ => (
            "Price",
            "USD",
            "lower",
            "The price the linked product page listed.",
            "https://en.wikipedia.org/wiki/List_price",
        ),
    }
}

fn blurb(label: &str, products: &[SeedProduct]) -> String {
    format!(
        "{label}: {} live product pages, compared on price, rating and customer reviews.",
        products.len()
    )
}

const STOP_WORDS: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "under",
    "over",
    "best",
    "top",
    "gift",
    "gifts",
    "present",
    "presents",
    "buy",
    "a",
    "an",
    "of",
    "to",
    "in",
    "on",
    "my",
    "me",
    "who",
    "has",
    "have",
    "everything",
    "that",
    "this",
    "is",
    "are",
    "be",
    "it",
    "its",
    "our",
    "your",
    "their",
    "his",
    "her",
    "them",
    "from",
    "by",
    "at",
    "as",
    "or",
    "but",
    "not",
    "no",
    "up",
    "out",
    "about",
    "into",
    "than",
    "then",
    "so",
    "if",
    "when",
    "what",
    "which",
    "how",
    "why",
    "all",
    "any",
    "some",
    "more",
    "most",
];

/// Words that carry the subject, singularized so "diapers" and "diaper" meet.
fn tokens(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(|word| word.to_lowercase())
        .filter(|word| !STOP_WORDS.contains(&word.as_str()))
        .map(|word| stem(&word))
        .collect()
}

fn stem(word: &str) -> String {
    if let Some(base) = word.strip_suffix("ies") {
        return format!("{base}y");
    }
    if let Some(base) = word.strip_suffix("es")
        && base.chars().count() >= 3
        && !base.ends_with('s')
    {
        return base.to_owned();
    }
    if let Some(base) = word.strip_suffix('s')
        && base.chars().count() >= 3
    {
        return base.to_owned();
    }
    word.to_owned()
}

fn label_of(query: &str) -> String {
    let trimmed = query.trim();
    let mut characters = trimmed.chars();
    let mut label = match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    };
    if label.chars().count() > 60 {
        label = label.chars().take(60).collect();
    }
    label
}

/// The small product image Amazon still serves for this ASIN, when it has one.
fn image_of(url: &str) -> Option<String> {
    let id = id_from_url(url)?;
    (id.len() == 10 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then(|| format!("https://m.media-amazon.com/images/P/{id}.01._AA320_.jpg"))
}

fn id_from_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let rest = path
        .split_once("/dp/")
        .or_else(|| path.split_once("/gp/product/"))
        .map(|(_, rest)| rest)?;
    let id = rest.split('/').next()?.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{all, closest, fallback, image_of, keys, match_query, tokens};

    #[test]
    fn a_product_carries_the_small_image_amazon_serves_for_its_asin() {
        assert_eq!(
            image_of("https://www.amazon.com/dp/B076C17KY9").as_deref(),
            Some("https://m.media-amazon.com/images/P/B076C17KY9.01._AA320_.jpg")
        );
        // A manufacturer page has no ASIN, so it gets no guessed image.
        assert!(image_of("https://www.breville.com/en-us/product/bes450").is_none());
    }

    #[test]
    fn the_saved_seed_holds_two_hundred_gift_guides() {
        assert_eq!(all().len(), 200);
        for guide in all() {
            assert!(guide.products.len() >= 2, "{} is thin", guide.label);
            assert!(
                guide
                    .products
                    .iter()
                    .all(|product| product.price_cents > 0 && product.url.starts_with("https://"))
            );
        }
    }

    #[test]
    fn no_gift_product_is_named_only_by_its_brand() {
        for guide in all() {
            for product in &guide.products {
                assert!(
                    product.name.split_whitespace().count() > 1
                        && !product
                            .name
                            .trim()
                            .eq_ignore_ascii_case(product.brand.trim()),
                    "{}: {}",
                    guide.label,
                    product.name
                );
            }
        }
    }

    #[test]
    fn a_gift_occasion_finds_its_saved_products() {
        let draft = match_query("gifts for dad").expect("a dad guide");
        assert!(draft.label.to_lowercase().contains("dad"));
        assert!(draft.products.len() >= 2);
    }

    #[test]
    fn a_search_about_something_else_has_no_saved_match() {
        assert!(match_query("diapers for babies under 1 year").is_none());
    }

    #[test]
    fn a_stray_word_does_not_misfile_a_search_into_a_product_guide() {
        assert!(match_query("gift for a first-time father").is_none());
    }

    #[test]
    fn two_words_can_name_a_product_guide() {
        let draft = match_query("robot vacuum").expect("a robot vacuum guide");
        assert!(draft.label.to_lowercase().contains("robot"));
        assert!(draft.products.len() >= 2);
    }

    #[test]
    fn a_fallback_never_answers_with_unrelated_bestsellers() {
        let draft = fallback("toddler socks", "the free live search is rate limited");
        assert!(
            draft.products.is_empty(),
            "no saved product names toddler socks: {:?}",
            draft.products.iter().map(|p| &p.name).collect::<Vec<_>>()
        );
        assert!(draft.fallback.is_some());
        assert!(draft.blurb.contains("saved index"));
    }

    #[test]
    fn a_fallback_keeps_only_products_that_name_the_search() {
        let draft = fallback("instax mini 13", "no priced product pages were returned");
        assert!(draft.products.len() >= 3);
        assert!(draft.fallback.is_some());
        // Only the products that name the search answer; no bestseller is padded in.
        assert!(
            draft
                .products
                .iter()
                .all(|product| product.brand == "Fujifilm")
        );
        assert!(
            draft
                .products
                .iter()
                .all(|product| product.url.starts_with("https://www.amazon.com/dp/"))
        );
    }

    #[test]
    fn one_shared_word_does_not_fill_a_fallback() {
        assert!(closest("insoles for flat feet", 6).is_empty());
    }

    #[test]
    fn singular_words_meet_their_plural() {
        assert_eq!(tokens("Diapers for babies").first().unwrap(), "diaper");
        assert_eq!(tokens("baby").first().unwrap(), "baby");
    }

    #[test]
    fn price_is_a_filter_and_every_product_keeps_a_rating() {
        let guide = &all()[0];
        let keys = keys(&guide.products);
        assert_eq!(keys[0], "price");
        assert!(keys.contains(&"rating"));
    }
}
