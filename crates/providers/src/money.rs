//! Exact dollar amounts as integer millionths, so reservations and totals never drift in floats.
//!
//! Every figure is an integer: the code never divides dollars, never converts to a float, and
//! writes out the arithmetic step by step so the cost is auditable against the published rates.

use std::fmt;

const MICROS_PER_UNIT: i64 = 1_000_000;

/// One millionth of a dollar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Micros(i64);

impl Micros {
    pub const ZERO: Self = Self(0);

    /// Parses a non-negative dollar amount such as `"0.0021"` or `"9800.0040"` (up to 6 places).
    pub fn parse(text: &str) -> Option<Self> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        if fraction.len() > 6 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut units: i64 = 0;
        for byte in whole.bytes() {
            units = units.checked_mul(10)?.checked_add(i64::from(byte - b'0'))?;
        }
        units = units.checked_mul(MICROS_PER_UNIT)?;
        let mut scale: i64 = 1;
        for _ in fraction.len()..6 {
            scale *= 10;
        }
        let mut fraction_micros: i64 = 0;
        for byte in fraction.bytes() {
            fraction_micros = fraction_micros
                .checked_mul(10)?
                .checked_add(i64::from(byte - b'0'))?;
        }
        let total = units.checked_add(fraction_micros.checked_mul(scale)?)?;
        Some(Self(total))
    }

    /// Never below zero: a cap that is already consumed leaves nothing to spend.
    pub fn saturating_sub(self, other: Self) -> Self {
        if other.0 >= self.0 {
            return Self::ZERO;
        }
        Self(self.0 - other.0)
    }

    /// Rebuilds an amount stored as millionths.
    pub fn from_micros(micros: i64) -> Self {
        Self(micros)
    }

    /// The underlying millionths, for price-tier scaling.
    pub(crate) fn micros(self) -> i64 {
        self.0
    }
}

impl std::ops::Add for Micros {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(
            self.0
                .checked_add(other.0)
                .expect("spend total fits in micros"),
        )
    }
}

impl std::ops::AddAssign for Micros {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl std::ops::Sub for Micros {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl fmt::Display for Micros {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let absolute = self.0.unsigned_abs();
        let whole = absolute / 1_000_000;
        let fraction = absolute % 1_000_000;
        write!(formatter, "{sign}{whole}.{fraction:06}")
    }
}

#[cfg(test)]
mod tests {
    use super::Micros;

    #[test]
    fn parsing_and_rendering_are_exact_and_six_digit() {
        assert_eq!(Micros::parse("0.10"), Some(Micros(100_000)));
        assert_eq!(Micros::parse("10"), Some(Micros(10_000_000)));
        assert_eq!(Micros::parse("0.1"), Some(Micros(100_000)));
        assert_eq!(Micros::parse("7.000000").unwrap().to_string(), "7.000000");
        assert_eq!(Micros::parse("0.000001").unwrap().to_string(), "0.000001");
        assert_eq!(Micros::parse("0.0000001"), None);
        assert_eq!(Micros::parse("-1"), None);
        assert_eq!(Micros::parse("1e3"), None);
        assert_eq!(Micros::parse(""), None);
        assert_eq!(Micros::parse("1."), Some(Micros(1_000_000)));
    }

    #[test]
    fn subtraction_never_goes_below_zero() {
        let half = Micros::parse("0.5").unwrap();
        let more = Micros::parse("0.6").unwrap();
        assert_eq!(half.saturating_sub(more), Micros::ZERO);
        assert_eq!(more.saturating_sub(half).to_string(), "0.100000");
    }
}
