//! Story 1.3: exact Muse Ember cost math and the worst-case reservation estimate.
//!
//! Published Standard rates (per 1M tokens): input $0.10, cached input $0.004, output $0.50 up to
//! 200K input tokens. Above 200K input tokens the whole request is billed at 3x. Reasoning tokens
//! are already inside `output_tokens`, so they need no separate rate.

use crate::money::Micros;

const MICROS_PER_MILLION: i128 = 1_000_000;

/// Standard Muse Ember prices per 1M tokens, in dollars.
#[derive(Clone, Debug)]
pub struct Pricing {
    input: Micros,
    cached_input: Micros,
    output: Micros,
}

impl Pricing {
    /// The model's input-token limit; the spend guard refuses anything above it before transport.
    pub const MAX_INPUT_TOKENS: u64 = 200_000;
    /// Long-context requests are billed at three times the standard rates, in full.
    pub const LONG_CONTEXT_LIMIT: u64 = 200_000;

    pub fn new(input: &str, cached_input: &str, output: &str) -> Option<Self> {
        Some(Self {
            input: Micros::parse(input)?,
            cached_input: Micros::parse(cached_input)?,
            output: Micros::parse(output)?,
        })
    }

    /// Cost of a completed request, in dollars, rounded once to the millionth.
    ///
    /// Each line is reduced to whole microdollars and a remainder before the lines are summed,
    /// so no intermediate product can overflow and the rounding is computed once at the end.
    pub fn cost(&self, input_tokens: u64, cached_input_tokens: u64, output_tokens: u64) -> Micros {
        let cached = cached_input_tokens;
        if cached > input_tokens {
            return self.cost(input_tokens, input_tokens, output_tokens);
        }
        let uncached = input_tokens - cached;
        // Only the tier multiplier ever exceeds 1, so it is applied to the final sum instead of
        // to each product, and every product is reduced before it joins the total.
        let standard = self.standard(uncached, cached, output_tokens);
        let long_context = Self::MAX_INPUT_TOKENS < input_tokens;
        if long_context {
            return with_multiplier(standard, 3);
        }
        standard
    }

    /// The standard-tier cost: uncached input, cached input and output, rounded once.
    fn standard(&self, uncached: u64, cached: u64, output_tokens: u64) -> Micros {
        let input_line = Self::line(uncached, self.input.micros());
        let cached_line = Self::line(cached, self.cached_input.micros());
        let output_line = Self::line(output_tokens, self.output.micros());
        let whole = input_line.0 + cached_line.0 + output_line.0;
        let remainder = input_line.1 + cached_line.1 + output_line.1;
        let rounded = round_half_up(whole, remainder, MICROS_PER_MILLION);
        Micros::from_micros(i64::try_from(rounded).expect("a token cost fits in i64 microdollars"))
    }

    /// One tariff line reduced to (whole microdollars, remainder) of the exact product.
    fn line(tokens: u64, rate: i64) -> (i128, i128) {
        let product = i128::from(tokens) * i128::from(rate);
        let whole = product / MICROS_PER_MILLION;
        let remainder = product % MICROS_PER_MILLION;
        (whole, remainder)
    }

    /// Worst-case reservation: every estimated input token uncached plus the full output allowance.
    pub fn worst_case(&self, input_bound: u64, max_output_tokens: u64) -> Micros {
        self.cost(input_bound, 0, max_output_tokens)
    }
}

/// A tier multiplier applied to a dollar amount without overflowing a large total.
fn with_multiplier(amount: Micros, multiplier: i64) -> Micros {
    let scaled = i128::from(amount.micros()) * i128::from(multiplier);
    Micros::from_micros(i64::try_from(scaled).expect("a scaled cost fits in i64 microdollars"))
}

/// Half-up rounding of `whole + remainder/denominator`, for a non-negative remainder.
fn round_half_up(whole: i128, remainder: i128, denominator: i128) -> i128 {
    let doubled = whole + whole;
    if doubled == i128::MIN {
        return whole;
    }
    let half = remainder + remainder;
    if half >= denominator {
        whole + 1
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::round_half_up;

    #[test]
    fn rounding_is_half_up_on_the_exact_integer_remainder() {
        assert_eq!(round_half_up(4, 500_000, 1_000_000), 5);
        assert_eq!(round_half_up(5, 0, 1_000_000), 5);
        assert_eq!(round_half_up(4, 499_999, 1_000_000), 4);
        assert_eq!(round_half_up(0, 0, 1_000_000), 0);
        assert_eq!(round_half_up(0, 500_000, 1_000_000), 1);
    }
}
