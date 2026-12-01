//! Curated gift facts: manufacturer-stated values with the page that states them, and a price
//! only when a page actually showed one on the observation date. Nothing here is inferred,
//! averaged or ranked — a missing price stays missing rather than becoming an estimate.

use answergraph_core::clarify::{COVERAGE_NOTE, IntentRequest, IntentStatus, resolve_intent};
use axum::Json;
use serde_json::{Value, json};

/// One manufacturer-stated specification and the page that states it.
struct Spec {
    label: &'static str,
    value: &'static str,
    source: &'static str,
}

/// A real photograph of the exact product, with the credit its licence requires.
struct Photo {
    credit: &'static str,
    page: &'static str,
    /// How the card frames it: a no-derivatives licence is shown whole rather than cropped.
    fit: &'static str,
}

/// A price is recorded only with the page it was read from.
struct Price {
    cents: u64,
    source: &'static str,
}

struct Gift {
    id: &'static str,
    category: &'static str,
    name: &'static str,
    blurb: &'static str,
    price: Option<Price>,
    photo: Option<Photo>,
    specs: &'static [Spec],
}

/// The date every price below was read. Specs are manufacturer facts and do not expire this way.
const OBSERVED: &str = "2026-12-01";

const SONY_SPECS: &str = "https://www.sony.com/electronics/support/wireless-headphones-bluetooth-headphones/wh-1000xm5/specifications";
const BOSE_PAGE: &str =
    "https://www.bose.com/p/headphones/bose-quietcomfort-ultra-headphones/QCUH-HEADPHONEARN.html";
const APPLE_SPECS: &str = "https://www.apple.com/airpods-max/specs/";
const BAMBINO: &str = "https://www.breville.com/en-us/product/bes450";
const BARISTA_EXPRESS: &str = "https://www.breville.com/en-us/product/bes870";

const GIFTS: [Gift; 5] = [
    Gift {
        id: "sony-wh-1000xm5",
        category: "Headphones",
        name: "Sony WH-1000XM5",
        // CC BY-ND forbids derivatives, so this one is framed whole and never cropped.
        photo: Some(Photo {
            credit: "TheBetterDay · CC BY-ND 2.0",
            page: "https://www.flickr.com/photos/94977883@N08/52436753209",
            fit: "contain",
        }),
        blurb: "Closed, dynamic over-ear with adaptive noise cancelling.",
        // Sony's US page showed no price when checked, so none is recorded.
        price: None,
        specs: &[
            Spec {
                label: "Weight",
                value: "250 g",
                source: SONY_SPECS,
            },
            Spec {
                label: "Battery",
                value: "Up to 30 h with noise cancelling on, 40 h off",
                source: SONY_SPECS,
            },
            Spec {
                label: "Bluetooth",
                value: "5.2",
                source: SONY_SPECS,
            },
        ],
    },
    Gift {
        id: "bose-quietcomfort-ultra",
        category: "Headphones",
        name: "Bose QuietComfort Ultra",
        // Only earbud photos are licensed; a photo of the wrong product is worse than none.
        photo: None,
        blurb: "Around-ear headphones with Bose Immersive Audio and adjustable noise cancelling.",
        price: Some(Price {
            cents: 26_900,
            source: BOSE_PAGE,
        }),
        specs: &[
            Spec {
                label: "Weight",
                value: "254 g (0.560 lb)",
                source: BOSE_PAGE,
            },
            Spec {
                label: "Battery",
                value: "24 hours",
                source: BOSE_PAGE,
            },
            Spec {
                label: "Bluetooth",
                value: "5.3",
                source: BOSE_PAGE,
            },
        ],
    },
    Gift {
        id: "apple-airpods-max-2",
        category: "Headphones",
        name: "AirPods Max 2",
        photo: Some(Photo {
            credit: "Simon Waldherr · CC BY-SA 4.0",
            page: "https://commons.wikimedia.org/wiki/File:Apple_AirPods_Max_2.jpg",
            fit: "cover",
        }),
        blurb: "Over-ear Apple headphones with Active Noise Cancellation and Spatial Audio.",
        // Apple's spec page carries no price; a reseller's figure is not a manufacturer fact.
        price: None,
        specs: &[
            Spec {
                label: "Weight",
                value: "386.2 g (13.6 oz), including cushions",
                source: APPLE_SPECS,
            },
            Spec {
                label: "Battery",
                value: "Up to 20 h with Active Noise Cancellation",
                source: APPLE_SPECS,
            },
            Spec {
                label: "Bluetooth",
                value: "5.3",
                source: APPLE_SPECS,
            },
        ],
    },
    Gift {
        id: "breville-bambino",
        category: "Espresso machines",
        name: "Breville Bambino",
        photo: Some(Photo {
            credit: "Weirdwiki64 · CC BY-SA 4.0",
            page: "https://commons.wikimedia.org/wiki/File:Breville_Bambino_with_bottomless_portafilter_and_scale..webp",
            fit: "cover",
        }),
        blurb: "Compact 54 mm espresso machine with a ThermoJet heater and a manual steam wand.",
        price: Some(Price {
            cents: 24_995,
            source: BAMBINO,
        }),
        specs: &[
            Spec {
                label: "Portafilter",
                value: "54 mm, 18 g dose",
                source: BAMBINO,
            },
            Spec {
                label: "Heat-up",
                value: "ThermoJet, ready in about 3 seconds",
                source: BAMBINO,
            },
            Spec {
                label: "Footprint",
                value: "11.9 × 6.1 × 13.5 in (W × D × H)",
                source: BAMBINO,
            },
        ],
    },
    Gift {
        id: "breville-barista-express",
        category: "Espresso machines",
        name: "Breville Barista Express",
        photo: Some(Photo {
            credit: "coffee-rank · CC BY 2.0",
            page: "https://www.flickr.com/photos/189612330@N06/50698316717",
            fit: "cover",
        }),
        blurb: "Grinds, doses and extracts in one body, with a manual steam wand.",
        price: Some(Price {
            cents: 49_995,
            source: BARISTA_EXPRESS,
        }),
        specs: &[
            Spec {
                label: "Portafilter",
                value: "54 mm stainless steel, 18 g dose",
                source: BARISTA_EXPRESS,
            },
            Spec {
                label: "Grinder",
                value: "Integrated conical burr, 16 settings",
                source: BARISTA_EXPRESS,
            },
            Spec {
                label: "Footprint",
                value: "15.9 × 13.1 × 12.4 in (W × D × H)",
                source: BARISTA_EXPRESS,
            },
        ],
    },
];

/// Whether the guide flow knows a category at all. Asked of the resolver rather than assumed, so
/// the shelf cannot offer a comparison the flow would refuse, nor hide one it would run.
fn flow(category: &'static str) -> Value {
    let request = IntentRequest {
        intent: category.to_string(),
        answers: Vec::new(),
        skipped: Vec::new(),
    };
    let supported = matches!(
        resolve_intent(&request).map(|resolution| resolution.status),
        Ok(IntentStatus::Ready | IntentStatus::NeedsClarification)
    );
    json!({
        "supported": supported,
        // Only an offered action carries the intent it would run.
        "intent": if supported { Some(category) } else { None },
    })
}

/// Groups the catalog by category, keeping declaration order.
pub fn payload() -> Value {
    let mut categories: Vec<(&'static str, Vec<Value>)> = Vec::new();
    for gift in &GIFTS {
        let product = json!({
            "id": gift.id,
            // A real licensed photo ships with the binary; without one the card shows no photo.
            "photo": gift.photo.as_ref().map(|photo| json!({
                "src": format!("/products/{}.jpg", gift.id),
                "credit": photo.credit,
                "page": photo.page,
                "fit": photo.fit,
            })),
            "name": gift.name,
            "blurb": gift.blurb,
            "price": gift.price.as_ref().map(|price| json!({
                "cents": price.cents,
                "source": price.source,
                "observed_at": OBSERVED,
            })),
            "specs": gift.specs.iter().map(|spec| json!({
                "label": spec.label,
                "value": spec.value,
                "source": spec.source,
            })).collect::<Vec<_>>(),
        });
        match categories.last_mut() {
            Some((name, products)) if *name == gift.category => products.push(product),
            _ => categories.push((gift.category, vec![product])),
        }
    }
    json!({
        "observed_at": OBSERVED,
        "categories": categories.into_iter().map(|(name, products)| json!({
            "name": name,
            "flow": flow(name),
            "products": products,
        })).collect::<Vec<_>>(),
        // The flow's own words, so the shelf and the flow state one limit, not two.
        "limit": COVERAGE_NOTE,
        // Stated on the surface, not buried: these are candidates to research, not a ranking.
        "note": "Manufacturer-stated specifications and the page that states them. Prices are what the linked page showed on the date given; a product with no recorded price stays that way. These are gift candidates to research, not a ranked recommendation.",
    })
}

pub async fn list() -> Json<Value> {
    Json(payload())
}
