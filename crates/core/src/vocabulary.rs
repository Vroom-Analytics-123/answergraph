//! Closed camera vocabulary, canonical units, qualifiers and freshness horizons.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::borrow::Cow;
use std::fmt;

/// Milliseconds since the Unix epoch, UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    pub const fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    pub const fn millis(self) -> i64 {
        self.0
    }

    /// Accepts `YYYY-MM-DD` and UTC RFC 3339 (`Z`) with up to millisecond fractions.
    /// shortcut: UTC only; accept numeric offsets when a curated source emits them.
    pub fn parse(text: &str) -> Result<Self, TimestampError> {
        let text = text.trim();
        let (date, time) = match text.split_once('T') {
            Some((date, time)) => (date, Some(time)),
            None => (text, None),
        };

        let mut date_parts = date.split('-');
        let year = parse_part(date_parts.next(), "year")?;
        let month = parse_part(date_parts.next(), "month")?;
        let day = parse_part(date_parts.next(), "day")?;
        if date_parts.next().is_some() || !(1..=9999).contains(&year) {
            return Err(TimestampError(text.into()));
        }
        let month = u32::try_from(month).map_err(|_| TimestampError(text.into()))?;
        let day = u32::try_from(day).map_err(|_| TimestampError(text.into()))?;
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return Err(TimestampError(text.into()));
        }

        let mut millis = days_from_civil(year, month, day) * 86_400_000;
        if let Some(time) = time {
            let time = time
                .strip_suffix('Z')
                .ok_or_else(|| TimestampError(text.into()))?;
            let (clock, fraction) = match time.split_once('.') {
                Some((clock, fraction)) => (clock, Some(fraction)),
                None => (time, None),
            };
            let mut clock_parts = clock.split(':');
            let hour = parse_part(clock_parts.next(), "hour")?;
            let minute = parse_part(clock_parts.next(), "minute")?;
            let second = parse_part(clock_parts.next(), "second")?;
            if clock_parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
                return Err(TimestampError(text.into()));
            }
            millis += i64::from(hour) * 3_600_000
                + i64::from(minute) * 60_000
                + i64::from(second) * 1_000;
            if let Some(fraction) = fraction {
                if fraction.is_empty()
                    || fraction.len() > 3
                    || !fraction.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(TimestampError(text.into()));
                }
                let mut padded = fraction.to_string();
                while padded.len() < 3 {
                    padded.push('0');
                }
                millis += padded
                    .parse::<i64>()
                    .map_err(|_| TimestampError(text.into()))?;
            }
        }

        Ok(Self(millis))
    }

    pub fn checked_add_hours(self, hours: u32) -> Option<Self> {
        let delta = i64::from(hours).checked_mul(3_600_000)?;
        self.0.checked_add(delta).map(Self)
    }

    pub fn checked_add_days(self, days: i64) -> Option<Self> {
        let delta = days.checked_mul(86_400_000)?;
        self.0.checked_add(delta).map(Self)
    }

    pub fn to_rfc3339(self) -> String {
        let days = self.0.div_euclid(86_400_000);
        let millis_of_day = self.0.rem_euclid(86_400_000);
        let (year, month, day) = civil_from_days(days);
        let hour = millis_of_day / 3_600_000;
        let minute = millis_of_day % 3_600_000 / 60_000;
        let second = millis_of_day % 60_000 / 1_000;
        let millis = millis_of_day % 1_000;
        if millis == 0 {
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
        } else {
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
        }
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_rfc3339())
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_rfc3339())
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimestampVisitor;

        impl de::Visitor<'_> for TimestampVisitor {
            type Value = Timestamp;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an ISO date or UTC date-time")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Timestamp::parse(value).map_err(E::custom)
            }
        }

        deserializer.deserialize_str(TimestampVisitor)
    }
}

impl JsonSchema for Timestamp {
    fn schema_name() -> Cow<'static, str> {
        "Timestamp".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <String as JsonSchema>::json_schema(generator)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimestampError(String);

impl fmt::Display for TimestampError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid ISO timestamp `{}`", self.0)
    }
}

impl std::error::Error for TimestampError {}

fn parse_part(part: Option<&str>, name: &str) -> Result<i32, TimestampError> {
    let part = part.ok_or_else(|| TimestampError(format!("missing {name}")))?;
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TimestampError(format!("invalid {name} `{part}`")));
    }
    part.parse()
        .map_err(|_| TimestampError(format!("invalid {name} `{part}`")))
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

// Howard Hinnant's civil-date algorithms, with 1970-01-01 as day zero.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day = i64::from(day);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = i64::from(year_of_era) * 365 + i64::from(year_of_era) / 4
        - i64::from(year_of_era) / 100
        + day_of_year;
    i64::from(era) * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = month_index + if month_index < 10 { 3 } else { -9 };
    (
        (year + i64::from(month <= 2)) as i32,
        month as u32,
        day as u32,
    )
}

/// A stable, pre-resolved entity or variant id. Display names are resolved before this point.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VariantId(String);

impl VariantId {
    pub fn new(raw: impl Into<String>) -> Result<Self, VariantIdError> {
        let raw = raw.into();
        let value = raw.trim();
        let valid = !value.is_empty()
            && value.len() <= 128
            && value.starts_with(|c: char| c.is_ascii_alphanumeric())
            && value.ends_with(|c: char| c.is_ascii_alphanumeric())
            && value
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !value.contains("--");
        if valid {
            Ok(Self(value.into()))
        } else {
            Err(VariantIdError(raw))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VariantId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Serialize for VariantId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for VariantId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        VariantId::new(raw).map_err(de::Error::custom)
    }
}

impl JsonSchema for VariantId {
    fn schema_name() -> Cow<'static, str> {
        "VariantId".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <String as JsonSchema>::json_schema(generator)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantIdError(String);

impl fmt::Display for VariantIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "`{}` is not a stable lowercase variant id",
            self.0
        )
    }
}

impl std::error::Error for VariantIdError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Entity {
    pub id: VariantId,
    pub brand: String,
    pub model: String,
    pub region: Option<String>,
    pub variant: Option<String>,
    pub aliases: Vec<String>,
}

impl Entity {
    /// Builds a stable id from exact ASCII configuration parts; similar names never merge.
    /// shortcut: resolve non-ASCII brand or model text to an ASCII id before this call.
    pub fn variant_id(
        brand: &str,
        model: &str,
        region: Option<&str>,
        variant: Option<&str>,
    ) -> VariantId {
        let mut parts = vec![slug(brand), slug(model)];
        parts.extend(region.map(slug));
        parts.extend(variant.map(slug));
        parts.retain(|part| !part.is_empty());
        let id = if parts.is_empty() {
            "unnamed".into()
        } else {
            parts.join("-")
        };
        VariantId(id)
    }
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for character in text.trim().chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Unit {
    #[serde(rename = "g")]
    Gram,
    #[serde(rename = "mg")]
    Milligram,
    #[serde(rename = "kg")]
    Kilogram,
    #[serde(rename = "oz")]
    Ounce,
    #[serde(rename = "lb")]
    Pound,
    #[serde(rename = "mm")]
    Millimeter,
    #[serde(rename = "cm")]
    Centimeter,
    #[serde(rename = "m")]
    Meter,
    #[serde(rename = "in")]
    Inch,
    #[serde(rename = "ft")]
    Foot,
    #[serde(rename = "shots")]
    Shot,
    #[serde(rename = "mp")]
    Megapixel,
    #[serde(rename = "fps")]
    Fps,
    #[serde(rename = "stops")]
    Stop,
    #[serde(rename = "usd")]
    Usd,
    #[serde(rename = "none")]
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Mass,
    Length,
    Count,
    Resolution,
    Rate,
    Stops,
    Money,
    None,
}

impl Unit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gram => "g",
            Self::Milligram => "mg",
            Self::Kilogram => "kg",
            Self::Ounce => "oz",
            Self::Pound => "lb",
            Self::Millimeter => "mm",
            Self::Centimeter => "cm",
            Self::Meter => "m",
            Self::Inch => "in",
            Self::Foot => "ft",
            Self::Shot => "shots",
            Self::Megapixel => "mp",
            Self::Fps => "fps",
            Self::Stop => "stops",
            Self::Usd => "usd",
            Self::None => "none",
        }
    }

    pub const fn dimension(self) -> Dimension {
        match self {
            Self::Gram | Self::Milligram | Self::Kilogram | Self::Ounce | Self::Pound => {
                Dimension::Mass
            }
            Self::Millimeter | Self::Centimeter | Self::Meter | Self::Inch | Self::Foot => {
                Dimension::Length
            }
            Self::Shot => Dimension::Count,
            Self::Megapixel => Dimension::Resolution,
            Self::Fps => Dimension::Rate,
            Self::Stop => Dimension::Stops,
            Self::Usd => Dimension::Money,
            Self::None => Dimension::None,
        }
    }

    pub const fn canonical(self) -> Self {
        match self.dimension() {
            Dimension::Mass => Self::Gram,
            Dimension::Length => Self::Millimeter,
            Dimension::Count => Self::Shot,
            Dimension::Resolution => Self::Megapixel,
            Dimension::Rate => Self::Fps,
            Dimension::Stops => Self::Stop,
            Dimension::Money => Self::Usd,
            Dimension::None => Self::None,
        }
    }

    /// How many canonical units one of this unit represents.
    pub const fn factor_to_canonical(self) -> f64 {
        match self {
            Self::Milligram => 0.001,
            Self::Gram
            | Self::Millimeter
            | Self::Shot
            | Self::Megapixel
            | Self::Fps
            | Self::Stop
            | Self::Usd
            | Self::None => 1.0,
            Self::Kilogram => 1_000.0,
            Self::Ounce => 28.349_523_125,
            Self::Pound => 453.592_37,
            Self::Centimeter => 10.0,
            Self::Meter => 1_000.0,
            Self::Inch => 25.4,
            Self::Foot => 304.8,
        }
    }

    pub fn convert(self, value: f64, to: Self) -> Option<f64> {
        if self.dimension() != to.dimension() {
            return None;
        }
        Some(value * self.factor_to_canonical() / to.factor_to_canonical())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Predicate {
    Weight,
    BatteryShotsCipa,
    SensorMegapixels,
    MaxVideoFps4k,
    MaxVideoFps1080,
    ContinuousFps,
    IbisStops,
    ScreenSize,
    LensMount,
    WeatherSealed,
    SensorFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Number,
    Bool,
    Text,
}

impl ValueType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Bool => "bool",
            Self::Text => "text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimType {
    Spec,
    Measured,
    Compatibility,
    Offer,
    Experience,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankingRole {
    HardEligible,
    SoftScored,
    ContextOnly,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum QualifierKey {
    IncludesBattery,
    IncludesLens,
    MeasurementStandard,
}

impl QualifierKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IncludesBattery => "includes_battery",
            Self::IncludesLens => "includes_lens",
            Self::MeasurementStandard => "measurement_standard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FreshnessHorizon {
    Hours(u32),
    Months(u32),
    ProductLifetime,
}

impl FreshnessHorizon {
    pub fn expires_at(self, observed_at: Timestamp) -> Option<Timestamp> {
        match self {
            Self::Hours(hours) => observed_at.checked_add_hours(hours),
            Self::Months(months) => observed_at.checked_add_days(i64::from(months) * 30),
            Self::ProductLifetime => None,
        }
    }

    pub fn is_expired(self, observed_at: Timestamp, now: Timestamp) -> bool {
        self.expires_at(observed_at)
            .is_some_and(|expires_at| now > expires_at)
    }
}

pub struct PredicateSpec {
    pub value_type: ValueType,
    pub canonical_unit: Unit,
    pub precision: u32,
    pub claim_type: ClaimType,
    pub freshness: FreshnessHorizon,
    pub ranking_role: RankingRole,
    pub allowed_qualifiers: &'static [QualifierKey],
}

const WEIGHT_QUALIFIERS: &[QualifierKey] =
    &[QualifierKey::IncludesBattery, QualifierKey::IncludesLens];
const MEASURED_QUALIFIERS: &[QualifierKey] = &[QualifierKey::MeasurementStandard];
const NO_QUALIFIERS: &[QualifierKey] = &[];

impl Predicate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Weight => "weight",
            Self::BatteryShotsCipa => "battery_shots_cipa",
            Self::SensorMegapixels => "sensor_megapixels",
            Self::MaxVideoFps4k => "max_video_fps_4k",
            Self::MaxVideoFps1080 => "max_video_fps_1080",
            Self::ContinuousFps => "continuous_fps",
            Self::IbisStops => "ibis_stops",
            Self::ScreenSize => "screen_size",
            Self::LensMount => "lens_mount",
            Self::WeatherSealed => "weather_sealed",
            Self::SensorFormat => "sensor_format",
        }
    }

    pub const fn spec(self) -> PredicateSpec {
        match self {
            Self::Weight => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Gram,
                precision: 0,
                claim_type: ClaimType::Spec,
                freshness: FreshnessHorizon::ProductLifetime,
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: WEIGHT_QUALIFIERS,
            },
            Self::BatteryShotsCipa => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Shot,
                precision: 0,
                claim_type: ClaimType::Measured,
                freshness: FreshnessHorizon::Months(6),
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: MEASURED_QUALIFIERS,
            },
            Self::SensorMegapixels => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Megapixel,
                precision: 1,
                claim_type: ClaimType::Spec,
                freshness: FreshnessHorizon::ProductLifetime,
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: NO_QUALIFIERS,
            },
            Self::MaxVideoFps4k | Self::MaxVideoFps1080 => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Fps,
                precision: 0,
                claim_type: ClaimType::Measured,
                freshness: FreshnessHorizon::Months(6),
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: MEASURED_QUALIFIERS,
            },
            Self::ContinuousFps => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Fps,
                precision: 1,
                claim_type: ClaimType::Measured,
                freshness: FreshnessHorizon::Months(6),
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: MEASURED_QUALIFIERS,
            },
            Self::IbisStops => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Stop,
                precision: 1,
                claim_type: ClaimType::Measured,
                freshness: FreshnessHorizon::Months(6),
                ranking_role: RankingRole::SoftScored,
                allowed_qualifiers: MEASURED_QUALIFIERS,
            },
            Self::ScreenSize => PredicateSpec {
                value_type: ValueType::Number,
                canonical_unit: Unit::Millimeter,
                precision: 0,
                claim_type: ClaimType::Spec,
                freshness: FreshnessHorizon::ProductLifetime,
                ranking_role: RankingRole::ContextOnly,
                allowed_qualifiers: NO_QUALIFIERS,
            },
            Self::LensMount | Self::SensorFormat => PredicateSpec {
                value_type: ValueType::Text,
                canonical_unit: Unit::None,
                precision: 0,
                claim_type: ClaimType::Spec,
                freshness: FreshnessHorizon::ProductLifetime,
                ranking_role: RankingRole::HardEligible,
                allowed_qualifiers: NO_QUALIFIERS,
            },
            Self::WeatherSealed => PredicateSpec {
                value_type: ValueType::Bool,
                canonical_unit: Unit::None,
                precision: 0,
                claim_type: ClaimType::Spec,
                freshness: FreshnessHorizon::ProductLifetime,
                ranking_role: RankingRole::HardEligible,
                allowed_qualifiers: NO_QUALIFIERS,
            },
        }
    }

    pub const fn value_type(self) -> ValueType {
        self.spec().value_type
    }

    pub const fn canonical_unit(self) -> Unit {
        self.spec().canonical_unit
    }

    pub const fn precision(self) -> u32 {
        self.spec().precision
    }

    pub const fn freshness(self) -> FreshnessHorizon {
        self.spec().freshness
    }

    pub fn is_expired(self, observed_at: Timestamp, now: Timestamp) -> bool {
        self.freshness().is_expired(observed_at, now)
    }
}

#[derive(
    Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Qualifiers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub includes_battery: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub includes_lens: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measurement_standard: Option<String>,
}

impl Qualifiers {
    pub fn keys(&self) -> Vec<QualifierKey> {
        let mut keys = Vec::new();
        if self.includes_battery.is_some() {
            keys.push(QualifierKey::IncludesBattery);
        }
        if self.includes_lens.is_some() {
            keys.push(QualifierKey::IncludesLens);
        }
        if self.measurement_standard.is_some() {
            keys.push(QualifierKey::MeasurementStandard);
        }
        keys
    }

    pub fn validate_for(&self, predicate: Predicate) -> Result<(), QualifierError> {
        let allowed = predicate.spec().allowed_qualifiers;
        for key in self.keys() {
            if !allowed.contains(&key) {
                return Err(QualifierError {
                    predicate,
                    qualifier: key,
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifierError {
    pub predicate: Predicate,
    pub qualifier: QualifierKey,
}

impl fmt::Display for QualifierError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "qualifier `{}` is not part of predicate `{}`",
            self.qualifier.as_str(),
            self.predicate.as_str()
        )
    }
}

impl std::error::Error for QualifierError {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Scalar {
    Number(f64),
    Bool(bool),
    Text(String),
}

impl Scalar {
    pub const fn value_type(&self) -> ValueType {
        match self {
            Self::Number(_) => ValueType::Number,
            Self::Bool(_) => ValueType::Bool,
            Self::Text(_) => ValueType::Text,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Bool(_) | Self::Text(_) => None,
        }
    }

    pub fn canonical_string(&self) -> String {
        match self {
            Self::Number(value) if *value == 0.0 => "0".into(),
            Self::Number(value) => format!("{value}"),
            Self::Bool(value) => value.to_string(),
            Self::Text(value) => value.clone(),
        }
    }
}
