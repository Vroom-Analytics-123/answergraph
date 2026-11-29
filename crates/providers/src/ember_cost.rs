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
    /// The three tariff lines are summed as one exact integer numerator, multiplied by the
    /// long-context tier, and only then divided and rounded. Rounding a line, or rounding the
    /// standard total before applying the tier, changes the result (0.0200006 micros-times-three
    /// must be 0.060002, not 0.060003).
    pub fn cost(&self, input_tokens: u64, cached_input_tokens: u64, output_tokens: u64) -> Micros {
        let cached = cached_input_tokens;
        if cached > input_tokens {
            return self.cost(input_tokens, input_tokens, output_tokens);
        }
        let uncached = input_tokens - cached;
        let numerator = Self::numerator(uncached, cached, output_tokens, &self.rates());
        let tier = if Self::MAX_INPUT_TOKENS < input_tokens {
            3
        } else {
            1
        };
        // Both factors are non-negative and far below i128's range: 2^64 tokens x 10^6 micros
        // x 3 is under 2^66.
        let rounded = round_half_up(numerator * i128::from(tier), MICROS_PER_MILLION);
        Micros::from_micros(i64::try_from(rounded).expect("a token cost fits in i64 microdollars"))
    }

    fn rates(&self) -> [Micros; 3] {
        [self.input, self.cached_input, self.output]
    }

    /// The exact standard-tier cost as microdollars scaled by one million.
    fn numerator(
        uncached: u64,
        cached: u64,
        output_tokens: u64,
        [input, cached_input, output]: &[Micros; 3],
    ) -> i128 {
        i128::from(uncached) * i128::from(input.micros())
            + i128::from(cached) * i128::from(cached_input.micros())
            + i128::from(output_tokens) * i128::from(output.micros())
    }

    /// Worst-case reservation: every estimated input token uncached plus the full output allowance.
    pub fn worst_case(&self, input_bound: u64, max_output_tokens: u64) -> Micros {
        self.cost(input_bound, 0, max_output_tokens)
    }
}

/// Half-up rounding of the exact numerator `microdollars * 1,000,000` to whole microdollars.
fn round_half_up(numerator: i128, denominator: i128) -> i128 {
    let whole = numerator / denominator;
    let remainder = numerator % denominator;
    if remainder * 2 >= denominator {
        whole + 1
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::round_half_up;

    #[test]
    fn rounding_is_half_up_on_the_exact_integer_numerator() {
        // Numerator = microdollars x 1,000,000: 4.5 micros, 5 micros, 4.499999 micros, 0.5 micros.
        assert_eq!(round_half_up(4_500_000, 1_000_000), 5);
        assert_eq!(round_half_up(5_000_000, 1_000_000), 5);
        assert_eq!(round_half_up(4_499_999, 1_000_000), 4);
        assert_eq!(round_half_up(0, 1_000_000), 0);
        assert_eq!(round_half_up(500_000, 1_000_000), 1);
        // 2.196 micros carries the 2: the integer quotient is 2 and the remainder rounds up.
        assert_eq!(round_half_up(2_196_000, 1_000_000), 2);
        assert_eq!(round_half_up(60_001_800, 1_000_000), 60);
    }
}
