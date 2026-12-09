// SPDX-License-Identifier: MIT
//! Edge break symbols (ISO 13715, mitcad#3793) as a drawing keeps them: the
//! requirement on an edge of undefined shape, put on a drawing's view
//! without a fillet or a chamfer in the 3D design.
//!
//! ISO 13715 writes the type of the edge after the symbol: `+` a passing
//! (material left beyond the ideal sharp edge: a burr on an external edge,
//! a rounding left in an internal corner), `-` an undercut (material taken
//! away: a deburred, rounded or chamfered external edge, a relief cut into
//! an internal corner), `±` either. The size follows the sign. One value is
//! one limit, the other being zero: `+1` a passing of up to 1, `-0.5` an
//! undercut of up to 0.5. Two values are the upper and the lower limit
//! deviation, both written with their signs, the upper above the lower:
//! `-0.1` over `-0.5` an undercut of 0.1 to 0.5, `+0.3` over `-0.1` a
//! passing of up to 0.3 or an undercut of up to 0.1; equal sizes of a
//! passing or an undercut are written once, `±0.05`. `±` always has a
//! size; `+` and `-` may stand alone.
//!
//! The limits are kept signed, in the drawing's length unit, as the
//! standard reads them: the upper limit deviation the larger number. Its
//! layout is the drawing crate's (`mitcad-model-drawing`, `annotate`).

use serde::{Deserialize, Serialize};

/// The largest size of an edge break symbol, in the drawing's length unit.
pub const MAX_EDGE_BREAK: f64 = 10_000.0;

/// What an edge of undefined shape may or must have (ISO 13715, its Table
/// 1): a passing (`+`), an undercut (`-`), or either (`±`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeDeviation {
    /// Excess material permitted, an undercut not.
    Passing,
    /// Material removed, required; a passing not permitted.
    Undercut,
    /// A passing or an undercut, both permitted; only with a size.
    Either,
}

impl EdgeDeviation {
    pub const ALL: [Self; 3] = [Self::Passing, Self::Undercut, Self::Either];

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Passing => "passing",
            Self::Undercut => "undercut",
            Self::Either => "either",
        }
    }

    /// The sign ISO 13715 writes for it (a plain hyphen-minus for the
    /// minus, which every sheet export's fonts have).
    pub fn sign(self) -> &'static str {
        match self {
            Self::Passing => "+",
            Self::Undercut => "-",
            Self::Either => "±",
        }
    }

    /// Its words in the `drawing` query.
    pub fn words(self) -> &'static str {
        match self {
            Self::Passing => "passing",
            Self::Undercut => "undercut",
            Self::Either => "passing or undercut",
        }
    }
}

/// An edge break symbol's requirement (ISO 13715): the type of the edge
/// and its limits. `upper` and `lower` are the limit deviations, signed (a
/// passing positive, an undercut negative), in the drawing's length unit:
/// a passing's single limit is its `upper` (the lower being zero), an
/// undercut's its `lower` (the upper being zero); a passing or an
/// undercut has both, the upper more than 0 and the lower less.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeBreak {
    pub deviation: EdgeDeviation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower: Option<f64>,
}

impl EdgeBreak {
    /// Its sign alone: a passing or an undercut without a size.
    pub fn sign_only(deviation: EdgeDeviation) -> Self {
        Self {
            deviation,
            upper: None,
            lower: None,
        }
    }

    /// One limit of this size (more than 0): a passing of up to it, an
    /// undercut of up to it, or (`±`) either up to it.
    pub fn sized(deviation: EdgeDeviation, size: f64) -> Self {
        let (upper, lower) = match deviation {
            EdgeDeviation::Passing => (Some(size), None),
            EdgeDeviation::Undercut => (None, Some(-size)),
            EdgeDeviation::Either => (Some(size), Some(-size)),
        };
        Self {
            deviation,
            upper,
            lower,
        }
    }

    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        for value in [self.upper, self.lower].into_iter().flatten() {
            if !value.is_finite() || value == 0.0 || value.abs() > MAX_EDGE_BREAK {
                return Err(format!(
                    "an edge break symbol's limits are not 0 and at most {MAX_EDGE_BREAK} either way"
                ));
            }
        }
        match (self.deviation, self.upper, self.lower) {
            (EdgeDeviation::Passing, upper, lower) => {
                if upper.is_some_and(|u| u < 0.0) || lower.is_some_and(|l| l < 0.0) {
                    return Err("a passing's limits are more than 0".to_owned());
                }
                if let Some(lower) = lower
                    && !upper.is_some_and(|u| u > lower)
                {
                    return Err(
                        "a passing's lower limit goes with an upper limit more than it".to_owned(),
                    );
                }
            }
            (EdgeDeviation::Undercut, upper, lower) => {
                if upper.is_some_and(|u| u > 0.0) || lower.is_some_and(|l| l > 0.0) {
                    return Err("an undercut's limits are less than 0".to_owned());
                }
                if let Some(upper) = upper
                    && !lower.is_some_and(|l| l < upper)
                {
                    return Err(
                        "an undercut's upper limit goes with a lower limit less than it".to_owned(),
                    );
                }
            }
            (EdgeDeviation::Either, Some(upper), Some(lower)) if upper > 0.0 && lower < 0.0 => {}
            (EdgeDeviation::Either, _, _) => {
                return Err(
                    "a passing or an undercut needs both limits: the upper more than 0, the \
                     lower less than 0"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Its texts beside the symbol, top to bottom (ISO 13715): the sign
    /// alone, one limit after its sign, or the upper limit over the lower,
    /// each with its sign; a passing or an undercut of one size `±0.05`.
    pub fn texts(&self) -> Vec<String> {
        let signed = |value: f64| {
            if value < 0.0 {
                format!("-{}", number(-value))
            } else {
                format!("+{}", number(value))
            }
        };
        match (self.deviation, self.upper, self.lower) {
            (EdgeDeviation::Either, Some(upper), Some(lower))
                if number(upper) == number(-lower) =>
            {
                vec![format!("±{}", number(upper))]
            }
            (_, Some(upper), Some(lower)) => vec![signed(upper), signed(lower)],
            (_, Some(one), None) | (_, None, Some(one)) => vec![signed(one)],
            (deviation, None, None) => vec![deviation.sign().to_owned()],
        }
    }

    /// Its words in the `drawing` query: the type of the edge and its
    /// texts, `undercut -0.1 / -0.5`.
    pub fn label(&self) -> String {
        format!("{} {}", self.deviation.words(), self.texts().join(" / "))
    }
}

/// A size as the drawing writes it: up to four decimals (an inch drawing's
/// `0.005`), no trailing zeros.
pub fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(deviation: EdgeDeviation, upper: Option<f64>, lower: Option<f64>) -> EdgeBreak {
        EdgeBreak {
            deviation,
            upper,
            lower,
        }
    }

    #[test]
    fn one_limit_is_written_after_its_sign() {
        // The reported outside corners: a passing and an undercut of 1.
        let plus = EdgeBreak::sized(EdgeDeviation::Passing, 1.0);
        assert_eq!(plus.check(), Ok(()));
        assert_eq!(plus.texts(), ["+1"]);
        let minus = EdgeBreak::sized(EdgeDeviation::Undercut, 1.0);
        assert_eq!(minus.check(), Ok(()));
        assert_eq!(minus.texts(), ["-1"]);
        assert_eq!(minus.lower, Some(-1.0));
        assert_eq!(minus.label(), "undercut -1");
        // An internal corner's undercut of 0.5.
        assert_eq!(
            EdgeBreak::sized(EdgeDeviation::Undercut, 0.5).texts(),
            ["-0.5"]
        );
        // Either way by one size.
        let sharp = EdgeBreak::sized(EdgeDeviation::Either, 0.05);
        assert_eq!(sharp.check(), Ok(()));
        assert_eq!(sharp.texts(), ["±0.05"]);
        assert_eq!(sharp.label(), "passing or undercut ±0.05");
        // A sign alone.
        assert_eq!(EdgeBreak::sign_only(EdgeDeviation::Passing).texts(), ["+"]);
        assert_eq!(EdgeBreak::sign_only(EdgeDeviation::Undercut).texts(), ["-"]);
    }

    #[test]
    fn two_limits_stand_upper_over_lower() {
        // A deburred outside edge: an undercut of 0.1 to 0.5.
        let deburred = limits(EdgeDeviation::Undercut, Some(-0.1), Some(-0.5));
        assert_eq!(deburred.check(), Ok(()));
        assert_eq!(deburred.texts(), ["-0.1", "-0.5"]);
        assert_eq!(deburred.label(), "undercut -0.1 / -0.5");
        // A rounding left in an inside corner of 0.2 to 0.8.
        let rounded = limits(EdgeDeviation::Passing, Some(0.8), Some(0.2));
        assert_eq!(rounded.check(), Ok(()));
        assert_eq!(rounded.texts(), ["+0.8", "+0.2"]);
        // A passing of up to 0.3 or an undercut of up to 0.1.
        let either = limits(EdgeDeviation::Either, Some(0.3), Some(-0.1));
        assert_eq!(either.check(), Ok(()));
        assert_eq!(either.texts(), ["+0.3", "-0.1"]);
        // An inch drawing's small sizes keep their decimals.
        assert_eq!(
            EdgeBreak::sized(EdgeDeviation::Undercut, 0.005).texts(),
            ["-0.005"]
        );
    }

    #[test]
    fn limits_that_do_not_fit_their_type_are_refused() {
        let refused = |b: EdgeBreak| b.check().unwrap_err();
        // Either way needs its size.
        assert!(refused(EdgeBreak::sign_only(EdgeDeviation::Either)).contains("both limits"));
        assert!(refused(limits(EdgeDeviation::Either, Some(0.3), None)).contains("both limits"));
        // A passing's limits are positive, an undercut's negative.
        assert!(refused(limits(EdgeDeviation::Passing, Some(-1.0), None)).contains("more than 0"));
        assert!(refused(limits(EdgeDeviation::Undercut, None, Some(1.0))).contains("less than 0"));
        // The upper limit above the lower.
        assert!(
            refused(limits(EdgeDeviation::Passing, Some(0.2), Some(0.8))).contains("lower limit")
        );
        assert!(
            refused(limits(EdgeDeviation::Undercut, Some(-0.5), Some(-0.1)))
                .contains("upper limit")
        );
        // A lower limit alone is no passing's, an upper alone no
        // undercut's.
        assert!(refused(limits(EdgeDeviation::Passing, None, Some(0.2))).contains("lower limit"));
        assert!(refused(limits(EdgeDeviation::Undercut, Some(-0.2), None)).contains("upper limit"));
        // No zero, no infinity, nothing huge.
        for value in [0.0, f64::INFINITY, f64::NAN, 2.0 * MAX_EDGE_BREAK] {
            assert!(
                refused(limits(EdgeDeviation::Passing, Some(value), None)).contains("not 0"),
                "{value}"
            );
        }
    }

    #[test]
    fn it_is_kept_as_signed_limits() {
        let deburred = limits(EdgeDeviation::Undercut, Some(-0.1), Some(-0.5));
        let json = serde_json::to_value(&deburred).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"deviation": "undercut", "upper": -0.1, "lower": -0.5})
        );
        let back: EdgeBreak = serde_json::from_value(json).unwrap();
        assert_eq!(back, deburred);
        let plain: EdgeBreak =
            serde_json::from_value(serde_json::json!({"deviation": "passing"})).unwrap();
        assert_eq!(plain, EdgeBreak::sign_only(EdgeDeviation::Passing));
        assert!(
            serde_json::from_value::<EdgeBreak>(
                serde_json::json!({"deviation": "passing", "size": 1})
            )
            .is_err()
        );
    }
}
