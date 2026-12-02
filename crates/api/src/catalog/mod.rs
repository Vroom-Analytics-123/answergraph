//! The curated catalog behind every guide: four categories, 200 products, and every value
//! carrying the manufacturer page it was read from. Prices are list prices, not live quotes.

pub mod cameras;
pub mod coffee;
pub mod headphones;
pub mod heaters;

use serde_json::{Value, json};

/// Which end of a value wins.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Better {
    Lower,
    Higher,
}

pub struct FilterDef {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub better: Better,
    pub hint: &'static str,
    /// What the measure means; the product value links its own manufacturer page instead.
    pub source: &'static str,
}

pub struct Product {
    pub id: &'static str,
    pub name: &'static str,
    pub brand: &'static str,
    /// Manufacturer list price in US cents.
    pub price_cents: u64,
    /// The manufacturer page that lists this product's price and specifications.
    pub source: &'static str,
    /// Values for `filters[1..]`, in the guide's own order.
    pub values: [f64; 4],
}

pub struct Category {
    pub id: &'static str,
    pub label: &'static str,
    pub blurb: &'static str,
    pub filters: &'static [FilterDef; 5],
    pub products: &'static [Product],
}

macro_rules! entry {
    ($id:literal, $name:literal, $brand:literal, $price:literal, $source:literal, $a:literal, $b:literal, $c:literal, $d:literal) => {
        Product {
            id: $id,
            name: $name,
            brand: $brand,
            price_cents: $price,
            source: $source,
            values: [$a, $b, $c, $d],
        }
    };
}
pub(crate) use entry;

const PRICE: FilterDef = FilterDef {
    key: "price",
    label: "Price",
    unit: "USD",
    better: Better::Lower,
    hint: "The manufacturer's list price in US dollars.",
    source: "https://en.wikipedia.org/wiki/List_price",
};

pub static CAMERA_FILTERS: [FilterDef; 5] = [
    PRICE,
    FilterDef {
        key: "weight",
        label: "Weight",
        unit: "g",
        better: Better::Lower,
        hint: "Body with battery and card, no lens.",
        source: "https://en.wikipedia.org/wiki/Mirrorless_camera",
    },
    FilterDef {
        key: "sensor",
        label: "Sensor",
        unit: "MP",
        better: Better::Higher,
        hint: "Photosites on the sensor, not the file size.",
        source: "https://en.wikipedia.org/wiki/Image_sensor",
    },
    FilterDef {
        key: "video",
        label: "4K video",
        unit: "fps",
        better: Better::Higher,
        hint: "Highest frame rate the manufacturer lists at 4K.",
        source: "https://en.wikipedia.org/wiki/4K_resolution",
    },
    FilterDef {
        key: "low_light",
        label: "Low light",
        unit: "ISO",
        better: Better::Higher,
        hint: "Highest native ISO the manufacturer lists.",
        source: "https://en.wikipedia.org/wiki/Image_noise",
    },
];

pub static HEATER_FILTERS: [FilterDef; 5] = [
    PRICE,
    FilterDef {
        key: "room",
        label: "Room size",
        unit: "sq ft",
        better: Better::Higher,
        hint: "Room size the manufacturer says it heats.",
        source: "https://en.wikipedia.org/wiki/Space_heater",
    },
    FilterDef {
        key: "power",
        label: "Power",
        unit: "W",
        better: Better::Higher,
        hint: "Maximum electric power the unit draws.",
        source: "https://en.wikipedia.org/wiki/Electric_power",
    },
    FilterDef {
        key: "quiet",
        label: "Quiet",
        unit: "dB",
        better: Better::Lower,
        hint: "Sound level the manufacturer lists; not a measured test.",
        source: "https://en.wikipedia.org/wiki/Decibel",
    },
    FilterDef {
        key: "weight",
        label: "Weight",
        unit: "lb",
        better: Better::Lower,
        hint: "Product weight without packaging.",
        source: "https://en.wikipedia.org/wiki/Pound_(mass)",
    },
];

pub static HEADPHONE_FILTERS: [FilterDef; 5] = [
    PRICE,
    FilterDef {
        key: "battery",
        label: "Battery",
        unit: "h",
        better: Better::Higher,
        hint: "Playback time with noise cancelling on, where listed.",
        source: "https://en.wikipedia.org/wiki/Electric_battery",
    },
    FilterDef {
        key: "anc",
        label: "Noise cancelling",
        unit: "dB",
        better: Better::Higher,
        hint: "Reduction the manufacturer claims; tests use other methods.",
        source: "https://en.wikipedia.org/wiki/Active_noise_control",
    },
    FilterDef {
        key: "weight",
        label: "Weight",
        unit: "g",
        better: Better::Lower,
        hint: "Headphones without cable or case.",
        source: "https://en.wikipedia.org/wiki/Headphones",
    },
    FilterDef {
        key: "mics",
        label: "Microphones",
        unit: "mics",
        better: Better::Higher,
        hint: "Microphones the manufacturer lists for calls.",
        source: "https://en.wikipedia.org/wiki/Microphone",
    },
];

pub static COFFEE_FILTERS: [FilterDef; 5] = [
    PRICE,
    FilterDef {
        key: "pressure",
        label: "Pressure",
        unit: "bar",
        better: Better::Higher,
        hint: "Pump pressure the manufacturer lists; 9 bar is the espresso norm.",
        source: "https://en.wikipedia.org/wiki/Espresso",
    },
    FilterDef {
        key: "tank",
        label: "Water tank",
        unit: "L",
        better: Better::Higher,
        hint: "Water tank capacity as listed.",
        source: "https://en.wikipedia.org/wiki/Espresso_machine",
    },
    FilterDef {
        key: "warmup",
        label: "Warm-up",
        unit: "s",
        better: Better::Lower,
        hint: "Time to ready as listed; boilers take minutes, thermoblocks seconds.",
        source: "https://en.wikipedia.org/wiki/Espresso_machine",
    },
    FilterDef {
        key: "width",
        label: "Counter width",
        unit: "in",
        better: Better::Lower,
        hint: "Width on the counter as listed.",
        source: "https://en.wikipedia.org/wiki/Kitchen_counter",
    },
];

pub static CATEGORIES: [&Category; 4] = [
    &cameras::GUIDE,
    &heaters::GUIDE,
    &headphones::GUIDE,
    &coffee::GUIDE,
];

pub fn find(id: &str) -> Option<&'static Category> {
    CATEGORIES.iter().copied().find(|guide| guide.id == id)
}

impl Category {
    pub fn products_json(&self) -> Value {
        json!(
            self.products
                .iter()
                .map(|product| {
                    let values: serde_json::Map<String, Value> = self.filters[1..]
                        .iter()
                        .zip(product.values)
                        .map(|(filter, value)| (filter.key.to_owned(), json!(value)))
                        .collect();
                    json!({
                        "id": product.id,
                        "name": product.name,
                        "brand": product.brand,
                        "price_cents": product.price_cents,
                        "price_source": product.source,
                        "source": product.source,
                        "values": values,
                    })
                })
                .collect::<Vec<_>>()
        )
    }
}

/// The front page cards: four guides, 200 saved guides tied to the same catalog.
pub fn guides_json() -> Value {
    let total: usize = CATEGORIES.iter().map(|guide| guide.products.len()).sum();
    json!({
        "total": total,
        "saved_guides": total,
        "note": "One saved guide per product, built from the same curated catalog. Prices are manufacturer list prices in USD; they are not live quotes.",
        "categories": CATEGORIES
            .iter()
            .map(|guide| json!({
                "id": guide.id,
                "label": guide.label,
                "blurb": guide.blurb,
                "products": guide.products.len(),
                "filters": guide.filters.len(),
                "saved_guides": guide.products.len(),
            }))
            .collect::<Vec<_>>(),
    })
}
