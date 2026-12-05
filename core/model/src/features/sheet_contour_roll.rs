// SPDX-License-Identifier: MIT
//! Contour Roll (mitcad#3126): a rolled sheet made by turning an open
//! profile of sketch lines and arcs about a sketch line of the same sketch.
//! The profile is the sheet's surface on the rules' reference side, the
//! material on the chosen side of it, as a Contour Flange's chain is; a
//! corner between two lines becomes a bend of the rules' radius, arcs are
//! taken as drawn. The flat pattern is the rolled blank: as wide as the
//! profile developed, as long as the rolled angle at the unroll method's
//! neutral radius. The geometry is in `sheet/folded/roll.rs`.
//!
//! With `body` (mitcad#3216) the roll joins that sheet at the edge its
//! profile, one line, lies along: a bend of the rules' radius from the
//! edge where the roll leaves it at an angle, a plain seam where it runs
//! on tangent.

use super::mapping::map_params;
use super::sheet_contour::ContourSide;
use super::{
    CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput, References,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use serde::{Deserialize, Serialize};

/// How a Contour Roll's length along the roll is laid flat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollUnroll {
    /// At the neutral radius of the rules' K-factor: the mean distance from
    /// the axis of the profile's neutral line (the K-factor through the
    /// sheet from the side facing the axis on lines, from the inside of
    /// each arc on arcs). For one line along the axis, the K-factor's
    /// neutral radius of the roll exactly.
    #[default]
    KFactor,
    /// The blank's length along the roll, given (`developed_length`).
    DevelopedLength,
    /// At a given neutral radius (`neutral_radius`).
    NeutralRadius,
}

/// A rolled angle at least this near a full turn is a full turn, opened by
/// its seam's gap.
pub const FULL_TURN: f64 = std::f64::consts::TAU - 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetContourRollDef<P = ParamId> {
    pub rules: FeatureUid,
    pub sketch: FeatureUid,
    /// Sketch lines and arcs joined end to end, in the order the profile
    /// runs: the first runs away from the second (a single one runs from
    /// its start).
    #[serde(with = "mitcad_sketch::internal::curves_serde")]
    pub curves: Vec<EntityUid>,
    /// The sketch line of the same sketch the profile turns about.
    #[serde(with = "mitcad_model_base::internal::ids::curve_serde")]
    pub axis: EntityUid,
    /// The rolled angle (radians, more than 0, up to a full turn).
    pub angle: P,
    /// Which side of the profile the material lies on, as for a Contour
    /// Flange (seen from the sketch's front).
    #[serde(default, skip_serializing_if = "is_right")]
    pub side: ContourSide,
    /// The roll turns away from the sketch's back (against its normal);
    /// otherwise towards its front.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// The inside radius of the bends at corners between two lines, in
    /// place of the rules' bend radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// How the length along the roll is laid flat; none: `k_factor`.
    #[serde(default, skip_serializing_if = "is_k_factor")]
    pub unroll: RollUnroll,
    /// The blank's length along the roll, for `developed_length`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developed_length: Option<P>,
    /// The neutral radius, for `neutral_radius`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neutral_radius: Option<P>,
    /// A full turn's seam gap, measured at the neutral radius; none: the
    /// rules' thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// The sheet body the roll joins (mitcad#3216): its profile is one
    /// line along a free straight edge of a flat face of that sheet, on the
    /// edge's end face, and the rules are the sheet's. None: a new body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
}

fn is_right(side: &ContourSide) -> bool {
    *side == ContourSide::Right
}

fn is_k_factor(unroll: &RollUnroll) -> bool {
    *unroll == RollUnroll::KFactor
}

impl<P> SheetContourRollDef<P> {
    pub const TYPE: &'static str = "sheet_contour_roll";
    pub const BASE_NAME: &'static str = "SheetContourRoll";
    map_params! {
        SheetContourRollDef {
            rules: copy,
            sketch: copy,
            curves: clone,
            axis: copy,
            angle: param,
            side: copy,
            reverse: copy,
            radius: option,
            unroll: copy,
            developed_length: option,
            neutral_radius: option,
            gap: option,
            body: copy,
        }
    }
}

impl FeatureInfo for SheetContourRollDef {
    fn references(&self) -> References {
        let mut refs = References {
            features: [self.rules, self.sketch].into_iter().collect(),
            ..References::default()
        };
        if let Some(body) = self.body {
            refs.body(body);
        }
        refs
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.sketch(self.sketch)?;
        if let Some(body) = self.body {
            ctx.body(body)?;
            if self.curves.len() != 1 {
                return Err(
                    "a contour roll joined to a sheet has a profile of one line, along the \
                     sheet's edge"
                        .into(),
                );
            }
        }
        if !matches!(ctx.feature(self.rules)?.def, FeatureDef::SheetRules(_)) {
            return Err("the contour roll's rules are not sheet metal rules".into());
        }
        if self.curves.is_empty() {
            return Err("a contour roll needs a profile of at least one sketch line or arc".into());
        }
        for (i, c) in self.curves.iter().enumerate() {
            if self.curves[..i].contains(c) {
                return Err("a curve of the profile is picked more than once".into());
            }
        }
        if self.side == ContourSide::Center {
            return Err(
                "a contour roll's material lies on one side of its profile, right or left".into(),
            );
        }
        if self.curves.contains(&self.axis) {
            return Err(
                "the axis is a curve of the profile: the profile turns about another sketch line"
                    .into(),
            );
        }
        match self.unroll {
            RollUnroll::KFactor if self.developed_length.is_some() => {
                return Err("a developed length is for the Developed Length unroll method".into());
            }
            RollUnroll::KFactor if self.neutral_radius.is_some() => {
                return Err("a neutral radius is for the Neutral Radius unroll method".into());
            }
            RollUnroll::DevelopedLength if self.developed_length.is_none() => {
                return Err("the Developed Length unroll method needs the developed length".into());
            }
            RollUnroll::DevelopedLength if self.neutral_radius.is_some() => {
                return Err("a neutral radius is for the Neutral Radius unroll method".into());
            }
            RollUnroll::NeutralRadius if self.neutral_radius.is_none() => {
                return Err("the Neutral Radius unroll method needs the neutral radius".into());
            }
            RollUnroll::NeutralRadius if self.developed_length.is_some() => {
                return Err("a developed length is for the Developed Length unroll method".into());
            }
            _ => {}
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let angle = value(self.angle);
        if !(angle.is_finite() && angle > 1e-9 && angle <= std::f64::consts::TAU + 1e-9) {
            return Err(format!(
                "the rolled angle must be more than 0 and at most a full turn, got {:.4} degrees",
                angle.to_degrees()
            ));
        }
        for (what, v) in [
            ("bend radius", self.radius),
            ("developed length", self.developed_length),
            ("neutral radius", self.neutral_radius),
            ("seam gap", self.gap),
        ] {
            if let Some(v) = v.map(value)
                && !(v.is_finite() && v > crate::sheet::TOLERANCE)
            {
                return Err(format!(
                    "the contour roll's {what} must be positive, got {v}"
                ));
            }
        }
        if self.body.is_some() && angle >= FULL_TURN {
            return Err(
                "a contour roll joined to a sheet turns less than a full turn: a full turn \
                 would close on the sheet it starts from"
                    .into(),
            );
        }
        if self.gap.is_some() && angle < FULL_TURN {
            return Err(
                "a seam gap is for a full turn: a roll of a smaller angle has no seam".into(),
            );
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for SheetContourRollDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::contour_roll(&d, ctx)
            .map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}

#[cfg(test)]
mod tests {
    use crate::Document;
    use crate::test_support::def;
    use crate::testing::MockKernel;
    use serde_json::json;

    /// The unroll method's value, the axis and the seam gap are checked in
    /// words when the feature is added (mitcad#3126).
    #[test]
    fn a_contour_roll_is_checked_in_words() {
        let mut doc = Document::new(MockKernel::default());
        let rules = doc
            .add_feature(
                &def(
                    json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                    "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                    "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                    "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
                ),
                None,
            )
            .unwrap();
        let sketch = doc
            .add_feature(
                &def(json!({"type": "sketch", "plane": "xz",
                   "entities": [{"id": "p1", "type": "point", "at": [0, 0]},
                                {"id": "p2", "type": "point", "at": [0, 40]},
                                {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                                {"id": "p4", "type": "point", "at": [50, 0]},
                                {"id": "p5", "type": "point", "at": [50, 40]},
                                {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]})),
                None,
            )
            .unwrap();
        let roll = |extra: serde_json::Value| {
            let mut d = json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                               "sketch": sketch.uid.to_string(), "curves": ["c6"],
                               "axis": "c3", "angle": std::f64::consts::FRAC_PI_2});
            for (k, v) in extra.as_object().unwrap() {
                d[k] = v.clone();
            }
            d
        };
        let refused = |doc: &mut Document<MockKernel>, extra: serde_json::Value, words: &str| {
            let error = doc.add_feature(&def(roll(extra)), None).unwrap_err();
            assert!(error.to_string().contains(words), "{error}");
        };
        refused(
            &mut doc,
            json!({"unroll": "developed_length"}),
            "needs the developed length",
        );
        refused(
            &mut doc,
            json!({"unroll": "neutral_radius"}),
            "needs the neutral radius",
        );
        refused(
            &mut doc,
            json!({"neutral_radius": 50}),
            "is for the Neutral Radius unroll method",
        );
        refused(
            &mut doc,
            json!({"axis": "c6"}),
            "the axis is a curve of the profile",
        );
        refused(&mut doc, json!({"gap": 1}), "a seam gap is for a full turn");
        refused(&mut doc, json!({"angle": 7}), "at most a full turn");
        refused(
            &mut doc,
            json!({"unroll": "developed_length", "developed_length": 0}),
            "developed length must be positive",
        );
        // Joined to a sheet (mitcad#3216): one line, less than a full turn.
        let first = doc.add_feature(&def(roll(json!({}))), None).unwrap();
        let body = crate::ids::BodyUid::new(first.uid, 0).to_string();
        refused(
            &mut doc,
            json!({"body": body, "curves": ["c6", "c3"]}),
            "has a profile of one line",
        );
        refused(
            &mut doc,
            json!({"body": body, "angle": std::f64::consts::TAU}),
            "turns less than a full turn",
        );
    }
}
