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
    pub url: String,
}

/// A guide ready to answer a search: saved, matched from saved products, or built live.
#[derive(Clone)]
pub struct Draft {
    pub label: String,
    pub blurb: String,
    pub products: Vec<SeedProduct>,
    pub saved: bool,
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
    let head = words.first()?;
    if let Some(guide) = all()
        .iter()
        .find(|guide| tokens(&guide.label).iter().any(|word| word == head))
    {
        return Some(Draft {
            label: guide.label.clone(),
            blurb: blurb(&guide.label, &guide.products),
            products: guide.products.clone(),
            saved: false,
        });
    }
    let mut products: Vec<SeedProduct> = Vec::new();
    for guide in all() {
        for product in &guide.products {
            let named = tokens(&product.name).iter().any(|word| word == head);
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
fn weights(keys: &[&str], budget: bool, priorities: &[&str]) -> Vec<f64> {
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
            "by": if draft.saved { "guide" } else { "rules" },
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

fn product_json(product: &SeedProduct, keys: &[&str]) -> Value {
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
        "values": values,
    })
}

fn meta(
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
    use super::{all, keys, match_query, tokens};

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
