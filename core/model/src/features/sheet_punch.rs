// SPDX-License-Identifier: MIT
//! Punch (mitcad#3121): a form of the built-in library (louver, dimple,
//! knockout, lance, flanged hole) placed at sketch points on one flat panel
//! of a sheet. The sketch lies on the panel's front or back surface; every
//! point is a form, turned by `angle` from the sketch's x axis. Each form
//! has its own sizes; one that a form does not take is refused. The forms
//! stand out of the sketch's face (`direction: out`) or out of the other
//! surface (`in`), and keep clear of the panel's bends by `clearance`. The
//! sheet keeps its thickness, stays a sheet, and its Flat Pattern draws
//! the forms as `flat` says: formed, their footprints, or a mark at each
//! point (`sheet/punch.rs`, `sheet/folded/punch.rs`).

use super::hole::SketchPoint;
use super::mapping::map_params;
use super::{CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use serde::{Deserialize, Serialize};

pub use crate::sheet::bead::BeadDirection as PunchDirection;
pub use crate::sheet::punch::{PunchFlat, PunchForm, PunchShape, PunchSide};

/// A dimple's draft when none is given: 30 degrees.
pub const DEFAULT_DIMPLE_DRAFT: f64 = std::f64::consts::FRAC_PI_6;
/// A knockout's tabs when none are given.
pub const DEFAULT_TABS: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetPunchDef<P = ParamId> {
    pub body: BodyUid,
    /// A sketch on a flat face of the sheet (its front or back surface).
    pub sketch: FeatureUid,
    /// Its points (`"p3"`) or the centres of its circles and arcs
    /// (`"c5"`): one form at each.
    pub points: Vec<SketchPoint>,
    pub form: PunchForm,
    /// A louver's or a lance's length (along its `u` axis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// A louver's or a lance's width (across).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    /// How high a louver, a lance or a flanged hole's collar stands out of
    /// the face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<P>,
    /// A dimple's diameter on the face, a knockout's disc, a flanged hole's
    /// hole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    /// How deep a dimple stands out of the face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// A dimple's wall or a flanged hole's collar slanted from square to
    /// the face (radians; a dimple's default 30 degrees, a collar's 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<P>,
    /// The inside radius of a dimple's bends in place of the rules' bend
    /// radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// A knockout's tabs (default 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<P>,
    /// A knockout's tab width on the disc's rim (default twice the
    /// thickness).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_width: Option<P>,
    /// A knockout's slot width (default the thickness).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<P>,
    /// The forms' `u` axis from the sketch's x axis (radians, default 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// How far every form keeps clear of the panel's bends (default twice
    /// the thickness and the rules' bend radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    #[serde(default, skip_serializing_if = "is_out")]
    pub direction: PunchDirection,
    /// A louver's open side.
    #[serde(default, skip_serializing_if = "is_left")]
    pub open_side: PunchSide,
    /// How the Flat Pattern draws the forms.
    #[serde(default, skip_serializing_if = "is_formed")]
    pub flat: PunchFlat,
}

fn is_out(d: &PunchDirection) -> bool {
    *d == PunchDirection::Out
}

fn is_left(s: &PunchSide) -> bool {
    *s == PunchSide::Left
}

fn is_formed(f: &PunchFlat) -> bool {
    *f == PunchFlat::Formed
}

impl<P> SheetPunchDef<P> {
    pub const TYPE: &'static str = "sheet_punch";
    pub const BASE_NAME: &'static str = "SheetPunch";
    map_params! {
        SheetPunchDef {
            body: copy,
            sketch: copy,
            points: clone,
            form: copy,
            length: option,
            width: option,
            height: option,
            diameter: option,
            depth: option,
            draft: option,
            radius: option,
            tabs: option,
            tab_width: option,
            slot: option,
            angle: option,
            clearance: option,
            direction: copy,
            open_side: copy,
            flat: copy,
        }
    }

    /// The names of the sizes given, in the definition's order.
    fn given(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for (name, given) in [
            ("length", self.length.is_some()),
            ("width", self.width.is_some()),
            ("height", self.height.is_some()),
            ("diameter", self.diameter.is_some()),
            ("depth", self.depth.is_some()),
            ("draft", self.draft.is_some()),
            ("radius", self.radius.is_some()),
            ("tabs", self.tabs.is_some()),
            ("tab_width", self.tab_width.is_some()),
            ("slot", self.slot.is_some()),
        ] {
            if given {
                out.push(name);
            }
        }
        out
    }
}

/// The sizes a form takes and those it needs, and what it says when one is
/// missing or does not belong.
fn sizes_of(
    form: PunchForm,
) -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
) {
    match form {
        PunchForm::Louver => (
            &["length", "width", "height"],
            &["length", "width", "height"],
            "a louver takes a length, a width and a height",
        ),
        PunchForm::Lance => (
            &["length", "width", "height"],
            &["length", "width", "height"],
            "a lance takes a length, a width and a height",
        ),
        PunchForm::Dimple => (
            &["diameter", "depth", "draft", "radius"],
            &["diameter", "depth"],
            "a dimple takes a diameter, a depth, a draft and a bend radius",
        ),
        PunchForm::Knockout => (
            &["diameter", "tabs", "tab_width", "slot"],
            &["diameter"],
            "a knockout takes a diameter, tabs, a tab width and a slot",
        ),
        PunchForm::FlangedHole => (
            &["diameter", "height", "draft"],
            &["diameter", "height"],
            "a flanged hole takes a diameter, a height and a draft",
        ),
    }
}

impl SheetPunchDef<f64> {
    /// The form's sizes for the sheet's thickness and bend radius, the
    /// defaults filled in.
    pub(crate) fn shape(&self, thickness: f64, bend_radius: f64) -> PunchShape {
        let or0 = |v: Option<f64>| v.unwrap_or(0.0);
        match self.form {
            PunchForm::Louver => PunchShape::Louver {
                length: or0(self.length),
                width: or0(self.width),
                height: or0(self.height),
                open_side: self.open_side,
            },
            PunchForm::Lance => PunchShape::Lance {
                length: or0(self.length),
                width: or0(self.width),
                height: or0(self.height),
            },
            PunchForm::Dimple => PunchShape::Dimple {
                diameter: or0(self.diameter),
                depth: or0(self.depth),
                draft: self.draft.unwrap_or(DEFAULT_DIMPLE_DRAFT),
                radius: self.radius.unwrap_or(bend_radius),
            },
            PunchForm::Knockout => PunchShape::Knockout {
                diameter: or0(self.diameter),
                tabs: self
                    .tabs
                    .map_or(DEFAULT_TABS, |n| n.round().clamp(0.0, 1000.0) as u32),
                tab_width: self.tab_width.unwrap_or(2.0 * thickness),
                slot: self.slot.unwrap_or(thickness),
            },
            PunchForm::FlangedHole => PunchShape::FlangedHole {
                diameter: or0(self.diameter),
                height: or0(self.height),
                draft: self.draft.unwrap_or(0.0),
            },
        }
    }
}

impl FeatureInfo for SheetPunchDef {
    fn references(&self) -> References {
        let mut r = References::default();
        r.body(self.body);
        r.features.insert(self.sketch);
        r
    }
    fn check(&self, c: &CheckContext<'_>) -> Result<(), String> {
        c.body(self.body)?;
        c.sketch(self.sketch)?;
        if self.points.is_empty() {
            return Err("a punch needs at least one point of a sketch".into());
        }
        for (i, point) in self.points.iter().enumerate() {
            if self.points[..i].contains(point) {
                return Err("a point of the punch is listed more than once".into());
            }
            if let SketchPoint::At(p) = point
                && !p.iter().all(|v| v.is_finite())
            {
                return Err("the punch's points must be finite points".into());
            }
        }
        let (takes, needs, words) = sizes_of(self.form);
        let given = self.given();
        if given.iter().any(|g| !takes.contains(g)) || needs.iter().any(|n| !given.contains(n)) {
            return Err(words.into());
        }
        if self.open_side != PunchSide::Left && self.form != PunchForm::Louver {
            return Err("only a louver has an open side".into());
        }
        Ok(())
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let positive =
            |p: Option<ParamId>| p.is_none_or(|p| value(p).is_finite() && value(p) > 0.0);
        if !(positive(self.length)
            && positive(self.width)
            && positive(self.height)
            && positive(self.diameter)
            && positive(self.depth)
            && positive(self.radius)
            && positive(self.tab_width)
            && positive(self.slot))
        {
            return Err("a punched form's sizes must be above zero".into());
        }
        if let Some(c) = self.clearance.map(value)
            && !(c.is_finite() && c >= 0.0)
        {
            return Err("a punch's clearance must not be negative".into());
        }
        if let Some(n) = self.tabs.map(value)
            && !((1.0..=crate::sheet::punch::MAX_TABS as f64).contains(&n)
                && (n - n.round()).abs() < 1e-9)
        {
            return Err("a knockout has one to twelve tabs".into());
        }
        if self.angle.is_some_and(|a| !value(a).is_finite()) {
            return Err("a punch's angle must be a finite angle".into());
        }
        Ok(())
    }
}

impl<K: Kernel> Evaluate<K> for SheetPunchDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let d = self.map_params(&mut |_, p| ctx.param(*p))?;
        crate::sheet::folded::punch(&d, ctx).map_err(|e| crate::sheet::folded::worded(ctx, &e))
    }
}
