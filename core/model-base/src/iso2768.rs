// SPDX-License-Identifier: MIT
//! ISO 2768-1 general tolerances (mitcad#7237): the deviation of a linear
//! dimension without a tolerance of its own, by the class a drawing or a
//! tolerance stack names (`f`, `m`, `c`, `v`) and the dimension's size.
//!
//! Covered: linear dimensions (table 1), from 0.5 up to 4000 mm. The
//! standard gives no value under 0.5 mm (such a dimension has its own
//! tolerance), none for `v` up to 3 mm and none for `f` over 2000 mm; these
//! are refused with the reason. Broken edges and angles (tables 2 and 3)
//! are not covered.

use serde::{Deserialize, Serialize};

/// The sizes (mm) the ranges end at: each is "over the one before, up to
/// and including this one"; the first starts at, and includes, [`LEAST`].
const RANGES: [f64; 8] = [3.0, 6.0, 30.0, 120.0, 400.0, 1000.0, 2000.0, 4000.0];

/// The smallest size (mm) the table covers.
const LEAST: f64 = 0.5;

/// A size this much (mm) over a range's end is still in it: the baseline
/// tolerance of geometric comparisons, as ISO 286's sizes are read.
const BOUND: f64 = 1e-6;

/// The deviations (± mm) by range; None where the standard gives none.
const FINE: [Option<f64>; 8] = [
    Some(0.05),
    Some(0.05),
    Some(0.1),
    Some(0.15),
    Some(0.2),
    Some(0.3),
    Some(0.5),
    None,
];
const MEDIUM: [Option<f64>; 8] = [
    Some(0.1),
    Some(0.1),
    Some(0.2),
    Some(0.3),
    Some(0.5),
    Some(0.8),
    Some(1.2),
    Some(2.0),
];
const COARSE: [Option<f64>; 8] = [
    Some(0.2),
    Some(0.3),
    Some(0.5),
    Some(0.8),
    Some(1.2),
    Some(2.0),
    Some(3.0),
    Some(4.0),
];
const VERY_COARSE: [Option<f64>; 8] = [
    None,
    Some(0.5),
    Some(1.0),
    Some(1.5),
    Some(2.5),
    Some(4.0),
    Some(6.0),
    Some(8.0),
];

/// A tolerance class of ISO 2768-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeneralClass {
    /// Fine.
    F,
    /// Medium.
    M,
    /// Coarse.
    C,
    /// Very coarse.
    V,
}

impl GeneralClass {
    /// Its letter, as a drawing writes it (`ISO 2768-m`).
    pub fn letter(self) -> &'static str {
        match self {
            Self::F => "f",
            Self::M => "m",
            Self::C => "c",
            Self::V => "v",
        }
    }

    /// The deviation (mm) up and down of a linear dimension of this size
    /// (mm), or why the standard gives none.
    pub fn deviation(self, size: f64) -> Result<f64, String> {
        if size.is_nan() || size < LEAST - BOUND {
            return Err(format!(
                "ISO 2768-1 gives no general tolerance for sizes under {LEAST} mm"
            ));
        }
        let most = RANGES[RANGES.len() - 1];
        let range = RANGES
            .iter()
            .position(|end| size <= end + BOUND)
            .ok_or_else(|| {
                format!("ISO 2768-1 gives no general tolerance for sizes over {most} mm")
            })?;
        let table = match self {
            Self::F => &FINE,
            Self::M => &MEDIUM,
            Self::C => &COARSE,
            Self::V => &VERY_COARSE,
        };
        table[range].ok_or_else(|| {
            format!(
                "ISO 2768-1 gives no general tolerance of class {} for this size",
                self.letter()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GeneralClass::{C, F, M, V};
    use super::*;

    #[test]
    fn a_range_takes_its_upper_end_and_the_next_starts_over_it() {
        // Each range's last size, and a hundredth over it.
        for (end, at, over) in [
            (3.0, [Some(0.05), Some(0.1), Some(0.2), None], 0.3),
            (6.0, [Some(0.05), Some(0.1), Some(0.3), Some(0.5)], 0.5),
            (30.0, [Some(0.1), Some(0.2), Some(0.5), Some(1.0)], 0.8),
            (120.0, [Some(0.15), Some(0.3), Some(0.8), Some(1.5)], 1.2),
            (400.0, [Some(0.2), Some(0.5), Some(1.2), Some(2.5)], 2.0),
            (1000.0, [Some(0.3), Some(0.8), Some(2.0), Some(4.0)], 3.0),
            (2000.0, [Some(0.5), Some(1.2), Some(3.0), Some(6.0)], 4.0),
        ] {
            for (class, expected) in [F, M, C, V].into_iter().zip(at) {
                assert_eq!(class.deviation(end).ok(), expected, "{class:?} at {end}");
            }
            assert_eq!(C.deviation(end + 0.01), Ok(over), "just over {end}");
        }
        assert_eq!(M.deviation(4000.0), Ok(2.0));
        assert_eq!(V.deviation(4000.0), Ok(8.0));
    }

    #[test]
    fn a_measured_size_a_rounding_over_the_end_stays_in_the_range() {
        assert_eq!(M.deviation(30.000_000_000_2), Ok(0.2));
        assert_eq!(M.deviation(0.499_999_999_8), Ok(0.1));
    }

    #[test]
    fn sizes_the_standard_leaves_out_are_refused_in_words() {
        assert!(M.deviation(0.4).unwrap_err().contains("under 0.5 mm"));
        assert!(M.deviation(0.0).unwrap_err().contains("under 0.5 mm"));
        assert!(M.deviation(f64::NAN).is_err());
        assert!(C.deviation(4000.1).unwrap_err().contains("over 4000 mm"));
        assert!(V.deviation(2.0).unwrap_err().contains("class v"));
        assert!(F.deviation(2500.0).unwrap_err().contains("class f"));
    }

    #[test]
    fn a_class_is_written_as_its_letter() {
        assert_eq!(serde_json::to_string(&M).unwrap(), "\"m\"");
        assert_eq!(serde_json::from_str::<GeneralClass>("\"v\"").unwrap(), V);
    }
}
