// SPDX-License-Identifier: MIT
//! A dimension's own tolerance (mitcad#702), shared by the annotations, the
//! sketches' dimensions and a hole's diameter (mitcad#8219): below the
//! sketch crate, so that a sketch dimension keeps one. How it is written is
//! the api's (`core/model-api/src/annotations.rs`, `value_text`).

use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !*value
}

/// A dimension's tolerance, in millimetres for lengths and degrees for
/// angles: `symmetric` ±`value`; `deviations` from the value, `upper` over
/// `lower` (signed); `limits`, the same deviations shown as the largest
/// and the smallest size; an ISO 286 `fit` code (`H7` a hole's, `g6` a
/// shaft's) on a length, with its deviations shown in brackets when
/// `deviations` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Tolerance {
    Symmetric {
        value: f64,
    },
    Deviations {
        upper: f64,
        lower: f64,
    },
    Limits {
        upper: f64,
        lower: f64,
    },
    Fit {
        code: String,
        #[serde(default, skip_serializing_if = "is_false")]
        deviations: bool,
    },
}

impl Tolerance {
    /// Its name in commands and files.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Symmetric { .. } => "symmetric",
            Self::Deviations { .. } => "deviations",
            Self::Limits { .. } => "limits",
            Self::Fit { .. } => "fit",
        }
    }

    /// Why it cannot be kept on a dimension, a length's (`length`) or an
    /// angle's.
    pub fn check(&self, length: bool) -> Result<(), String> {
        let finite = |v: f64| {
            if v.is_finite() {
                Ok(())
            } else {
                Err("a tolerance is a number".to_owned())
            }
        };
        match self {
            Self::Symmetric { value } => {
                finite(*value)?;
                if *value > 0.0 {
                    Ok(())
                } else {
                    Err("a symmetric tolerance is more than 0".to_owned())
                }
            }
            Self::Deviations { upper, lower } | Self::Limits { upper, lower } => {
                finite(*upper)?;
                finite(*lower)?;
                if upper > lower {
                    Ok(())
                } else {
                    Err("the upper deviation is more than the lower".to_owned())
                }
            }
            Self::Fit { code, .. } => {
                if !length {
                    return Err("a fit code is a length's tolerance".to_owned());
                }
                crate::iso286::FitCode::parse(code).map(|_| ())
            }
        }
    }

    /// The same tolerance of a size `factor` times as large: a radius' on
    /// its diameter (2) and back (0.5). A fit code is the diameter's either
    /// way and stays.
    pub fn scaled(&self, factor: f64) -> Self {
        match self {
            Self::Symmetric { value } => Self::Symmetric {
                value: value * factor,
            },
            Self::Deviations { upper, lower } => Self::Deviations {
                upper: upper * factor,
                lower: lower * factor,
            },
            Self::Limits { upper, lower } => Self::Limits {
                upper: upper * factor,
                lower: lower * factor,
            },
            Self::Fit { .. } => self.clone(),
        }
    }
}
