// SPDX-License-Identifier: MIT
//! Bump Bending (mitcad#5823, GitHub mitcad/Mitcad#1830): a smooth turn of a
//! sheet made on a press brake as a series of small parallel bends.
//!
//! The target turn is one of two sources, kept as a live reference:
//!
//! - an existing bend of a sheet (`body` and `bend`): the bend is replaced
//!   by the hits; the walls beside it stay where they are and run on to the
//!   first and the last hit;
//! - a sketched profile (`rules`, `sketch`, `curves`, `width`, `side`,
//!   `reverse`, as a standalone Contour Flange's): lines with a curve
//!   between two of them (an arc, or any other curve turning one way,
//!   tangent to both lines) make a new sheet whose every such curve is a
//!   series of hits.
//!
//! The target's inside radius, total angle and thickness come from the
//! source and the sheet rules. Each hit is a bend of the Tooling Radius
//! (`tooling_radius`, the rules' bend radius when none), refused below the
//! Minimum Inside Radius (`min_radius`). Automatic (no `count`) chooses the
//! fewest hits whose formed inside profile stays within the Maximum
//! Deviation (`deviation`, 0.5 mm when none) of the target's, none turning
//! more than the Maximum Angle per Bend (`max_angle`); Manual (`count`)
//! makes that many and warns when they leave more than the deviation. The
//! flats are tangent to the target's inside, the two end wall lines kept,
//! each corner rounded at the Tooling Radius; a circular turn is divided
//! equally. `compare` keeps the target's and the formed inside sections as
//! lines, shown while the feature is selected on the timeline.
//! (`crate::sheet::folded::bump`.)

use super::mapping::map_params;
use super::sheet_contour::ContourSide;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::BendId;
use serde::{Deserialize, Serialize};

/// The Maximum Deviation when a Bump Bending gives none, mm: the Lofted
/// Flange's chord tolerance's default.
pub const DEFAULT_DEVIATION: f64 = 0.5;

/// The most hits one turn takes.
pub const MAX_HITS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetBumpBendDef<P = ParamId> {
    /// An existing bend's sheet body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    /// The existing bend the hits replace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<BendId>,
    /// A profile's sheet rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<FeatureUid>,
    /// A profile's sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    /// A profile's curves, joined end to end in the order the chain runs
    /// (the first runs away from the second): lines, and between two of
    /// them a curve tangent to both, each a turn made of hits.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "mitcad_sketch::internal::curves_serde"
    )]
    pub curves: Vec<EntityUid>,
    /// A profile's sheet extent along the sketch's normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    /// Which side of a profile the material lies on (as a Contour
    /// Flange's).
    #[serde(default, skip_serializing_if = "is_right")]
    pub side: ContourSide,
    /// A profile's width runs against the sketch's normal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Tooling Radius: every hit's inside radius; none: the rules' bend
    /// radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooling_radius: Option<P>,
    /// Minimum Inside Radius: the smallest the tooling makes; a Tooling
    /// Radius below it is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_radius: Option<P>,
    /// Manual: the Number of Bends of each turn; none: Automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<P>,
    /// Automatic: the Maximum Angle per Bend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_angle: Option<P>,
    /// Maximum Deviation of the formed inside profile from the target's;
    /// none: [`DEFAULT_DEVIATION`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deviation: Option<P>,
    /// Keeps the target's and the formed inside sections as lines.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compare: bool,
}

fn is_right(side: &ContourSide) -> bool {
    *side == ContourSide::Right
}

impl<P> SheetBumpBendDef<P> {
    pub const TYPE: &'static str = "sheet_bump_bend";
    pub const BASE_NAME: &'static str = "SheetBumpBend";
    map_params! {
        SheetBumpBendDef {
            body: copy,
            bend: copy,
            rules: copy,
            sketch: copy,
            curves: clone,
            width: option,
            side: copy,
            reverse: copy,
            tooling_radius: option,
            min_radius: option,
            count: option,
            max_angle: option,
            deviation: option,
            compare: copy,
        }
    }

    /// Whether the source is an existing bend (else a profile).
    pub fn on_bend(&self) -> bool {
        self.bend.is_some()
    }
}

/// Why the values of a Bump Bending cannot be used, in words; `None` when
/// they can. `count` is checked to be a whole number of at least one.
pub(crate) fn values_refusal(
    width: Option<f64>,
    tooling: Option<f64>,
    min_radius: Option<f64>,
    count: Option<f64>,
    max_angle: Option<f64>,
    deviation: Option<f64>,
) -> Option<String> {
    let positive = |v: f64| v.is_finite() && v > crate::sheet::TOLERANCE;
    if width.is_some_and(|w| !positive(w)) {
        return Some("The bump bending's Distance must be above zero.".into());
    }
    if tooling.is_some_and(|r| !positive(r)) {
        return Some("The Tooling Radius must be above zero.".into());
    }
    if min_radius.is_some_and(|r| !(r.is_finite() && r >= 0.0)) {
        return Some("The Minimum Inside Radius must not be negative.".into());
    }
    if let Some(n) = count
        && !(n.is_finite() && n >= 1.0 - 1e-9 && (n - n.round()).abs() <= 1e-9)
    {
        return Some(mitcad_model_base::internal::parameters::count_error(
            "The Number of Bends must be a whole number of at least one".into(),
            n,
        ));
    }
    if count.is_some_and(|n| n.round() > MAX_HITS as f64) {
        return Some(format!("The Number of Bends must be at most {MAX_HITS}."));
    }
    if max_angle.is_some_and(|a| !(a.is_finite() && a > 1e-9 && a < std::f64::consts::PI)) {
        return Some("The Maximum Angle per Bend must be above zero and below 180 degrees.".into());
    }
    if deviation.is_some_and(|d| !positive(d)) {
        return Some("The Maximum Deviation must be above zero.".into());
    }
    None
}

impl FeatureInfo for SheetBumpBendDef {
    fn references(&self) -> References {
        let mut r = References::default();
        if let Some(body) = self.body {
            r.body(body);
        }
        if let Some(bend) = self.bend {
            r.features.insert(bend.feature);
        }
        r.features.extend(self.rules);
        r.features.extend(self.sketch);
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        let profile = self.rules.is_some()
            || self.sketch.is_some()
            || !self.curves.is_empty()
            || self.width.is_some();
        match (self.body, self.bend) {
            (Some(body), Some(_)) => {
                if profile {
                    return Err(
                        "A bump bending follows an existing bend or a sketched profile, not both."
                            .into(),
                    );
                }
                c.body(body)?;
            }
            (None, None) => {
                let (Some(rules), Some(sketch), Some(_)) = (self.rules, self.sketch, self.width)
                else {
                    return Err(
                        "A bump bending needs an existing bend of a sheet, or a sketched profile \
                         with sheet rules and a distance."
                            .into(),
                    );
                };
                c.sketch(sketch)?;
                if !matches!(c.feature(rules)?.def, FeatureDef::SheetRules(_)) {
                    return Err("The bump bending's rules are not sheet rules.".into());
                }
                if self.curves.is_empty() {
                    return Err(
                        "A bump bending's profile needs lines and a curve between them.".into(),
                    );
                }
                for (i, curve) in self.curves.iter().enumerate() {
                    if self.curves[..i].contains(curve) {
                        return Err("A curve of the bump bending's profile is listed twice.".into());
                    }
                }
            }
            _ => {
                return Err(
                    "A bump bending's bend needs its sheet body, and the body a bend.".into(),
                );
            }
        }
        if self.side == ContourSide::Center && self.on_bend() {
            return Err("An existing bend's bump bending has no wall location.".into());
        }
        for f in self.references().features {
            c.feature(f)?;
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        match values_refusal(
            self.width.map(value),
            self.tooling_radius.map(value),
            self.min_radius.map(value),
            self.count.map(value),
            self.max_angle.map(value),
            self.deviation.map(value),
        ) {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }
    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these(self.body)
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetBumpBendDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::bump_bend(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
