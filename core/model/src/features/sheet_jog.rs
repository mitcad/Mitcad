// SPDX-License-Identifier: MIT
//! Jog (mitcad#7240): a step in a sheet along one straight sketch line, two
//! bends of the same angle in opposite directions with a flat wall between
//! them, made by the Fold's own bends. The geometry is in
//! `sheet/folded/jog.rs`.

use super::mapping::map_params;
use super::sheet::{Allowance, Relief, warn_legacy_bend_relief};
use super::sheet_folded::{FoldLine, SheetPosition, StationarySide, map_allowance, map_relief};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::PanelId;
use serde::{Deserialize, Serialize};

/// Between which surfaces of the fixed and the moved face, which lie
/// parallel, a Jog's offset is measured. With `h` from a surface of the one
/// to the same surface of the other and `t` the sheet's thickness:
///
/// - `outside`: from the fixed face's outer side (the one the step rises
///   from) to the moved face's outer side, `h`;
/// - `inside`: the clear step, from the fixed face's outer side to the moved
///   face's side towards it, `h - t`;
/// - `overall`: the whole height with both thicknesses, `h + t`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JogMeasure {
    #[default]
    Outside,
    Inside,
    Overall,
}

impl JogMeasure {
    /// How far a surface of the moved face lies from the same surface of
    /// the fixed one for the offset `offset`.
    pub(crate) fn rise(self, offset: f64, thickness: f64) -> f64 {
        match self {
            Self::Outside => offset,
            Self::Inside => offset + thickness,
            Self::Overall => offset - thickness,
        }
    }

    /// The offset that gives `rise`, the inverse of [`JogMeasure::rise`].
    pub(crate) fn offset(self, rise: f64, thickness: f64) -> f64 {
        match self {
            Self::Outside => rise,
            Self::Inside => rise - thickness,
            Self::Overall => rise + thickness,
        }
    }
}

fn kept() -> bool {
    true
}

fn is_kept(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetJogDef<P = ParamId> {
    pub body: BodyUid,
    /// The flat panel the step is made in.
    pub panel: PanelId,
    /// One straight sketch line on the panel's front or back.
    pub line: FoldLine,
    /// The side of the directed line that stays.
    pub stationary_side: StationarySide,
    pub offset: P,
    /// Both bends' angle, more than 0 and at most 90 degrees; none: 90.
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    #[serde(default)]
    pub measure: JogMeasure,
    /// Where the first bend lies against the line, as a Fold's.
    #[serde(default)]
    pub position: SheetPosition,
    /// The step rises towards the sheet's front instead of its back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub relief: Option<Relief<P>>,
    /// Both bends' own allowance in place of the rules', as a Fold's.
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub allowance: Option<Allowance<P>>,
    /// The moved part keeps its place along the fixed face: the blank gets
    /// the material the step takes. Off: the sheet is folded from the blank
    /// as it is, and the part gets shorter.
    #[serde(default = "kept", skip_serializing_if = "is_kept")]
    pub keep_length: bool,
}

impl<P> SheetJogDef<P> {
    pub const TYPE: &'static str = "sheet_jog";
    pub const BASE_NAME: &'static str = "SheetJog";
    map_params! {
        SheetJogDef {
            body: copy,
            panel: copy,
            line: clone,
            stationary_side: copy,
            offset: param,
            angle: option,
            measure: copy,
            position: copy,
            flip: copy,
            radius: option,
            relief: with(map_relief),
            allowance: with(map_allowance),
            keep_length: copy,
        }
    }
}

impl FeatureInfo for SheetJogDef {
    fn references(&self) -> References {
        let mut refs = References::default();
        refs.body(self.body);
        refs.features.extend([self.panel.feature, self.line.sketch]);
        refs
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.sketch(self.line.sketch)?;
        ctx.body(self.body)?;
        for feature in self.references().features {
            ctx.feature(feature)?;
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let offset = value(self.offset);
        if !offset.is_finite() || offset <= crate::sheet::TOLERANCE {
            return Err(
                "The offset must be more than 0. Flip turns the step the other way.".into(),
            );
        }
        if let Some(angle) = self.angle.map(value)
            && !(angle > 1e-9 && angle <= std::f64::consts::FRAC_PI_2 + 1e-12)
        {
            return Err("The step's angle must be more than 0 and at most 90 degrees.".into());
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetJogDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        warn_legacy_bend_relief(d.relief.as_ref(), ctx);
        crate::sheet::folded::jog(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

#[cfg(test)]
#[path = "sheet_jog_tests.rs"]
mod tests;
