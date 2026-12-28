// SPDX-License-Identifier: MIT
//! Contour Flange (mitcad#461): a sheet bent along an open chain of sketch
//! lines. The chain is the sheet's surface on the rules' reference side
//! (its middle with `side: center`, mitcad#3317); every corner of it is the
//! virtual sharp of a bend of the rules' radius, and the sheet is `width`
//! wide along the sketch's normal (against it with `reverse`; with
//! `width2` also that far the other way, with `symmetric` split evenly
//! about the sketch plane). Several chains of the sketch make a sheet body
//! each (mitcad#3317).

use super::mapping::map_params;
use super::sheet::SheetRulesDef;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use serde::{Deserialize, Serialize};

/// Which side of the chain the material lies on, travelling along it and
/// looking against the sketch's normal (the sketch seen from its front);
/// `Center`: half the thickness on each side (a Contour Flange's only,
/// mitcad#3317).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContourSide {
    #[default]
    Right,
    Left,
    Center,
}

/// What the length of a Contour Flange's line is (mitcad#7307).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetContourLength {
    /// The distance between the virtual sharps of the bends at its ends:
    /// the finished straight is shorter by their setbacks.
    #[default]
    VirtualSharp,
    /// The finished straight, between the tangent lines of the bends at its
    /// ends, or a tangent line and a free end. Every line keeps its
    /// direction and the chain its first point; the virtual sharps follow
    /// from the straights and the bends.
    Tangent,
}

impl SheetContourLength {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One line of the section measured otherwise than the feature's `length`
/// says (the panel's Lines list, mitcad#7307).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetContourLine {
    #[serde(with = "mitcad_model_base::internal::ids::curve_serde")]
    pub curve: EntityUid,
    pub length: SheetContourLength,
}

/// What line `curve` of a section measures: its own reading in `lines`, else
/// the feature's `length`.
pub(crate) fn line_length(
    length: SheetContourLength,
    lines: &[SheetContourLine],
    curve: EntityUid,
) -> SheetContourLength {
    lines
        .iter()
        .find(|line| line.curve == curve)
        .map_or(length, |line| line.length)
}

/// Each line of `lines` is one of the section's `curves`, listed once.
pub(crate) fn check_lines(lines: &[SheetContourLine], curves: &[EntityUid]) -> Result<(), String> {
    for (i, line) in lines.iter().enumerate() {
        if !curves.contains(&line.curve) {
            return Err(
                "A line with a Measured of its own is not in the contour flange's section.".into(),
            );
        }
        if lines[..i].iter().any(|other| other.curve == line.curve) {
            return Err(
                "A line of the contour flange's section has a Measured of its own twice.".into(),
            );
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetContourDef<P = ParamId> {
    pub rules: FeatureUid,
    pub sketch: FeatureUid,
    /// Sketch lines joined end to end, in the order the chain runs: the
    /// first line runs away from the second (a single line runs from its
    /// start). A line that touches none of the chain before it starts a
    /// further chain, a sheet body of its own (mitcad#3317). An arc between
    /// two lines, tangent to both, is the bend at their corner, of the
    /// arc's radius on the chain (mitcad#5489).
    #[serde(with = "mitcad_sketch::internal::curves_serde")]
    pub curves: Vec<EntityUid>,
    /// The sheet's extent along the sketch's normal (with `symmetric`, its
    /// whole width about the sketch plane).
    pub width: P,
    #[serde(default, skip_serializing_if = "is_right")]
    pub side: ContourSide,
    /// The width runs against the sketch's normal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// The bends' inside radius in place of the rules' (at corners where
    /// two lines meet; an arc's bend takes the arc's radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// Two Sides (mitcad#3317): the sheet's extent on the other side of the
    /// sketch plane, against `width`'s way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width2: Option<P>,
    /// Symmetric (mitcad#3317): `width` split evenly about the sketch plane.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub symmetric: bool,
    /// The sheet bodies go into a new component placed in the feature's
    /// own (mitcad#3317).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_component: bool,
    /// What the lines' lengths are (Measured, mitcad#7307).
    #[serde(default, skip_serializing_if = "SheetContourLength::is_default")]
    pub length: SheetContourLength,
    /// Lines of the section measured otherwise than `length` says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<SheetContourLine>,
}

fn is_right(side: &ContourSide) -> bool {
    *side == ContourSide::Right
}

impl<P> SheetContourDef<P> {
    pub const TYPE: &'static str = "sheet_contour";
    pub const BASE_NAME: &'static str = "SheetContour";
    map_params! {
        SheetContourDef {
            rules: copy,
            sketch: copy,
            curves: clone,
            width: param,
            side: copy,
            reverse: copy,
            radius: option,
            width2: option,
            symmetric: copy,
            new_component: copy,
            length: copy,
            lines: clone,
        }
    }
}

impl FeatureInfo for SheetContourDef {
    fn references(&self) -> References {
        References {
            features: [self.rules, self.sketch].into_iter().collect(),
            ..References::default()
        }
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.sketch(self.sketch)?;
        if !matches!(ctx.feature(self.rules)?.def, FeatureDef::SheetRules(_)) {
            return Err(format!("{} is not a sheet rules feature", self.rules));
        }
        if self.curves.is_empty() {
            return Err("a contour flange needs at least one sketch line".into());
        }
        for (i, c) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(c) {
                return Err(format!("curve {} is listed more than once", c.curve_name()));
            }
        }
        check_lines(&self.lines, &self.curves)?;
        if self.symmetric && self.width2.is_some() {
            return Err(
                "a symmetric contour flange has one width, split evenly about the sketch plane"
                    .into(),
            );
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let width = value(self.width);
        if !(width.is_finite() && width > crate::sheet::TOLERANCE) {
            return Err(format!(
                "the contour flange width must be positive, got {width}"
            ));
        }
        if let Some(r) = self.radius.map(value)
            && !(r.is_finite() && r > crate::sheet::TOLERANCE)
        {
            return Err(format!(
                "the contour flange radius must be positive, got {r}"
            ));
        }
        if let Some(w) = self.width2.map(value)
            && !(w.is_finite() && w >= 0.0)
        {
            return Err(format!(
                "the contour flange's second width must not be negative, got {w}"
            ));
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }
    fn new_component(&self) -> bool {
        self.new_component
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetContourDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::contour(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

/// The rules a contour or a conversion is evaluated with.
pub(crate) fn rules_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    rules: FeatureUid,
) -> Result<(SheetRulesDef<f64>, String), String> {
    let r = ctx.sheet_rules(rules)?;
    Ok((r.value, format!("{:032x}", r.version)))
}
