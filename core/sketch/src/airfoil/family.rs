// SPDX-License-Identifier: MIT
//! The families of NACA profiles a tool offers (mitcad#6187): their names
//! as a person reads them and the profile each starts with.

use serde::{Deserialize, Serialize};

use super::definition::AirfoilProfile;
use super::five_digit::NacaFiveDigit;
use super::four_digit::NacaFourDigit;
use super::four_digit_modified::NacaFourDigitModified;
use super::six_a_series::{NacaSixASeries, SixASeries};
use super::six_series::{NacaSixSeries, SixSeries};
use crate::values::ValueInput;

/// A family of profiles; in files and commands it has the `type` of its
/// [`AirfoilProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AirfoilFamily {
    NacaFourDigit,
    NacaFiveDigit,
    NacaFourDigitModified,
    NacaSixSeries,
    NacaSixASeries,
}

impl AirfoilFamily {
    /// In the order a list shows them.
    pub const ALL: [Self; 5] = [
        Self::NacaFourDigit,
        Self::NacaFiveDigit,
        Self::NacaFourDigitModified,
        Self::NacaSixSeries,
        Self::NacaSixASeries,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::NacaFourDigit => "NACA four-digit",
            Self::NacaFiveDigit => "NACA five-digit",
            Self::NacaFourDigitModified => "NACA modified four-digit",
            Self::NacaSixSeries => "NACA 6-series",
            Self::NacaSixASeries => "NACA 6A-series",
        }
    }

    /// The profile a new airfoil of the family has: 2412, 23012, 2412-63,
    /// 63-212 and 63A212.
    pub fn start(self) -> AirfoilProfile<f64> {
        match self {
            Self::NacaFourDigit => AirfoilProfile::NacaFourDigit(NacaFourDigit {
                camber_ratio: 0.02,
                camber_position_ratio: 0.4,
                thickness_ratio: 0.12,
            }),
            Self::NacaFiveDigit => AirfoilProfile::NacaFiveDigit(NacaFiveDigit {
                design_lift_coefficient: 0.3,
                camber_position_ratio: 0.15,
                reflexed: false,
                thickness_ratio: 0.12,
            }),
            Self::NacaFourDigitModified => {
                AirfoilProfile::NacaFourDigitModified(NacaFourDigitModified {
                    camber_ratio: 0.02,
                    camber_position_ratio: 0.4,
                    thickness_ratio: 0.12,
                    leading_edge_index: 6.0,
                    thickness_position_ratio: 0.3,
                })
            }
            Self::NacaSixSeries => AirfoilProfile::NacaSixSeries(NacaSixSeries {
                series: SixSeries::S63,
                design_lift_coefficient: 0.2,
                uniform_load_ratio: 1.0,
                thickness_ratio: 0.12,
            }),
            Self::NacaSixASeries => AirfoilProfile::NacaSixASeries(NacaSixASeries {
                series: SixASeries::S63A,
                design_lift_coefficient: 0.2,
                thickness_ratio: 0.12,
            }),
        }
    }
}

impl<P> AirfoilProfile<P> {
    /// The family of the profile; None for a file's section.
    pub fn family(&self) -> Option<AirfoilFamily> {
        match self {
            Self::NacaFourDigit(_) => Some(AirfoilFamily::NacaFourDigit),
            Self::NacaFiveDigit(_) => Some(AirfoilFamily::NacaFiveDigit),
            Self::NacaFourDigitModified(_) => Some(AirfoilFamily::NacaFourDigitModified),
            Self::NacaSixSeries(_) => Some(AirfoilFamily::NacaSixSeries),
            Self::NacaSixASeries(_) => Some(AirfoilFamily::NacaSixASeries),
            Self::File(_) => None,
        }
    }
}

impl AirfoilProfile<f64> {
    /// The profile with the family of thickness forms `other` has, between
    /// the 6-series and the 6A-series: 64 and 64A. As it is when there is
    /// no such one (66) or `other` is of another kind.
    pub(super) fn with_series_of(mut self, other: &AirfoilProfile<ValueInput>) -> Self {
        match (&mut self, other) {
            (Self::NacaSixSeries(new), AirfoilProfile::NacaSixASeries(old)) => {
                new.series = match old.series {
                    SixASeries::S63A => SixSeries::S63,
                    SixASeries::S64A => SixSeries::S64,
                    SixASeries::S65A => SixSeries::S65,
                };
            }
            (Self::NacaSixASeries(new), AirfoilProfile::NacaSixSeries(old)) => {
                new.series = match old.series {
                    SixSeries::S63 => SixASeries::S63A,
                    SixSeries::S64 => SixASeries::S64A,
                    SixSeries::S65 => SixASeries::S65A,
                    SixSeries::S66 => new.series,
                };
            }
            _ => {}
        }
        self
    }
}
