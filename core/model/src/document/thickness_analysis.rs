// SPDX-License-Identifier: MIT
//! Thickness Analysis kept in the document (mitcad#2639): every face of
//! bodies coloured by the wall thickness behind it, with a minimum and a
//! maximum marking the walls too thin and too thick, listed in the browser's
//! Analysis folder and saved in the design file as the other analyses
//! (`analyses.rs`). The walls are the rays Print Analysis casts
//! (`crate::print_analysis::thickness_map`), worked out by the
//! `thickness_analysis` query and `model_render`'s overlay; here are the
//! definition, its checks and the limits it takes from the design's Plastic
//! Rules.

use serde::{Deserialize, Serialize};

use super::Document;
use crate::features::FeatureDef;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::print_analysis::DEFAULT_MINIMUM;

/// What the colour scale runs between.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThicknessScale {
    /// From the thinnest wall found to the thickest.
    #[default]
    Found,
    /// From the minimum to the maximum (to the thickest found without a
    /// maximum).
    Limits,
}

impl ThicknessScale {
    pub fn is_found(&self) -> bool {
        *self == Self::Found
    }

    /// Its name in definitions and answers.
    pub fn name(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::Limits => "limits",
        }
    }
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// A Thickness Analysis (mitcad#2639): the walls of every face of `bodies`
/// on a colour scale, those under `minimum` and over `maximum` marked. A
/// limit left out is the design's Plastic Rules' (`min_thickness`,
/// `max_thickness`) while `rules` is on, else 0.8 mm for the minimum and
/// none for the maximum. The bodies are analysed where Print Analysis
/// analyses them ([`Document::print_placements`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThicknessAnalysis {
    /// Bodies whose every face is analysed.
    #[serde(default)]
    pub bodies: Vec<BodyUid>,
    /// Walls thinner than this are marked (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<f64>,
    /// Walls thicker than this are marked (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<f64>,
    /// Limits left out are the Plastic Rules' (on by default).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub rules: bool,
    /// What the colour scale runs between.
    #[serde(default, skip_serializing_if = "ThicknessScale::is_found")]
    pub scale: ThicknessScale,
}

impl ThicknessAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub(super) fn check(&self) -> Result<(), String> {
        if self.bodies.is_empty() {
            return Err("the thickness analysis needs a body".to_owned());
        }
        check_thickness_limits(self.minimum, self.maximum)
    }
}

/// Why a thickness analysis' limits (mm) are not: each greater than zero,
/// the maximum above the minimum.
pub fn check_thickness_limits(minimum: Option<f64>, maximum: Option<f64>) -> Result<(), String> {
    for (what, limit) in [("minimum", minimum), ("maximum", maximum)] {
        if let Some(limit) = limit
            && !(limit > 0.0 && limit.is_finite())
        {
            return Err(format!(
                "the thickness {what} must be greater than zero, got {limit}"
            ));
        }
    }
    if let (Some(minimum), Some(maximum)) = (minimum, maximum)
        && maximum <= minimum
    {
        return Err(format!(
            "the thickness maximum {maximum} must be greater than the minimum {minimum}"
        ));
    }
    Ok(())
}

/// Where a thickness analysis' limit comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitSource {
    /// The definition gives it.
    Given,
    /// The design's Plastic Rules.
    Rules,
    /// The default: 0.8 mm for the minimum, none for the maximum.
    Default,
}

impl LimitSource {
    /// Its name in answers.
    pub fn name(self) -> &'static str {
        match self {
            Self::Given => "given",
            Self::Rules => "rules",
            Self::Default => "default",
        }
    }
}

/// A thickness analysis' limits as it uses them, with where each comes
/// from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThicknessLimits {
    pub minimum: f64,
    pub minimum_from: LimitSource,
    pub maximum: Option<f64>,
    pub maximum_from: LimitSource,
}

impl<K: Kernel> Document<K> {
    /// The smallest and largest wall of the design's Plastic Rules
    /// (mitcad#2639): of the rules before the timeline marker that are not
    /// suppressed, the first in the timeline that gives each. A rule whose
    /// values cannot be read gives none.
    pub fn plastic_rule_thicknesses(&self) -> (Option<f64>, Option<f64>) {
        let params = self.parameters();
        let (mut smallest, mut largest) = (None, None);
        for entry in self.features().take(self.marker()) {
            let FeatureDef::PlasticRule(rule) = &entry.def else {
                continue;
            };
            if entry.suppressed {
                continue;
            }
            let Ok(values) = rule.values(&mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("parameter {} has no value", params.name(id)))
            }) else {
                continue;
            };
            let usable = |v: Option<f64>| v.filter(|v| *v > 0.0 && v.is_finite());
            smallest = smallest.or(usable(values.min_thickness));
            largest = largest.or(usable(values.max_thickness));
        }
        (smallest, largest)
    }

    /// A thickness analysis' limits (mitcad#2639): those it gives, else
    /// with `rules` the Plastic Rules', else 0.8 mm and none. A maximum
    /// from the rules that is not above the minimum is left out.
    pub fn thickness_limits(&self, def: &ThicknessAnalysis) -> ThicknessLimits {
        let (smallest, largest) = if def.rules && (def.minimum.is_none() || def.maximum.is_none()) {
            self.plastic_rule_thicknesses()
        } else {
            (None, None)
        };
        let (minimum, minimum_from) = match (def.minimum, smallest) {
            (Some(given), _) => (given, LimitSource::Given),
            (None, Some(rule)) => (rule, LimitSource::Rules),
            (None, None) => (DEFAULT_MINIMUM, LimitSource::Default),
        };
        let (maximum, maximum_from) = match (def.maximum, largest) {
            (Some(given), _) => (Some(given), LimitSource::Given),
            (None, Some(rule)) if rule > minimum => (Some(rule), LimitSource::Rules),
            _ => (None, LimitSource::Default),
        };
        ThicknessLimits {
            minimum,
            minimum_from,
            maximum,
            maximum_from,
        }
    }

    /// Why a thickness analysis' bodies are not there at the marker, if
    /// they are not (mitcad#2639).
    pub fn thickness_check(&self, def: &ThicknessAnalysis) -> Result<(), String> {
        for body in &def.bodies {
            if self.body_shape(*body).is_none() {
                return Err(format!("body {body} does not exist at the timeline marker"));
            }
        }
        Ok(())
    }
}
