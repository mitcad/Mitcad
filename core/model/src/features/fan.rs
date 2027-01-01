// SPDX-License-Identifier: MIT
//! Fan (mitcad#8138; reference/solid-features.md "Fan"): axial fans with a
//! frame, ducted fans and blowers, each from one definition. The blades of
//! the first two are the Propeller's ([`super::propeller`]): its stations,
//! its laws between them and its faces.
//!
//! It is placed as a propeller is, on a plane at `center` or by picked
//! geometry (`at`). There lies the middle of the hub, of a blower the
//! wheel's back. The plane's normal is the shaft's axis and points to where
//! the air comes from, the front; the first blade runs along the plane's x
//! axis, turned about the shaft's by `start_angle`, and a housing keeps to
//! the plane's axes. `clockwise` is seen from behind, along the normal.
//!
//! **Bodies.** The rotor is always the feature's body 0, the housing (the
//! frame with its struts, the duct with its stator, the spiral with its
//! back) its body 1 and a blower's lid its body 2, whichever of them are
//! made (`leave_out`): what stands on one stays on it.
//!
//! **Values.** `diameter` is the rotor's outermost circle, a ring round the
//! tips included; the opening round it is `tip_gap` wider on every side, so
//! that a changed diameter moves both.
//!
//! **Faces**, whatever the values are: of the rotor `hub`, `hub_front`,
//! `hub_back`, `spinner`, `cup_inside`, `cup_floor`, `bore`, `bore_flat`,
//! `screw_hole<n>`, `blade<n>_upper`, `_lower`, `_trailing_edge`, `_tip` as a
//! propeller's, `ring_outside`, `ring_inside`, `ring_front`, `ring_back`; of
//! a wheel `wheel_back`, `wheel_rim`, `back_plate`, `shroud`,
//! `shroud_inside`, `shroud_rim`, `shroud_inlet`, `blade<n>_ahead`,
//! `_behind`, `_inner`, `_outer`, `_front` and the same of `splitter<n>`; of
//! a frame `frame_front`, `frame_back`, `frame_side<n>`, `frame_corner<n>`,
//! `frame_hole<n>`, `duct`, `inlet`, `mount`, `mount_front`, `mount_back`,
//! `mount_bore`, `strut<n>_side1`, `_side2`, `_front`, `_back`; of a duct
//! `duct`, `lip`, `lip_outside`, `lip_edge`, `duct_front`, `duct_outside`,
//! `nozzle`, `nozzle_outside`, `duct_back`, `vane<n>_upper`, `_lower`,
//! `_trailing_edge`, `motor_housing`, `motor_housing_front`,
//! `motor_housing_back`, `tail`, `motor_room`, `motor_floor`, `wires_side1`,
//! `wires_side2`, `wires_front`, `wires_back`; of a spiral housing `scroll`,
//! `tongue`, `outlet_top`, `outlet_bottom`, `housing_floor`,
//! `housing_front`, `housing_back`, `housing_outside`,
//! `housing_outlet_end`, `housing_outlet_top_outside`,
//! `housing_outlet_bottom_outside`, `inlet_back`, `motor_hole` and
//! `ear<n>_round`, `_side1`, `_side2`, `_hole`; of its lid the same with
//! `lid_`, `lid_inside`, `lid_outside` and `lid_inlet`.

mod blower;
pub mod definition;
mod housing;
/// What the panel and the `fan` query show of a fan.
pub mod report;
mod rotor;
mod solids;
mod spacing;
/// The values a kind and a size begin with.
pub mod start;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::place_at::{PlaceAt, map_at};
use super::primitive::{Common, Coord, check_point, map_center, origin};
use super::propeller::{
    BladeSection, BladeStation, BladeTip, MOUNT, PropellerDef, Rotation, check_blade,
    frame_transform, map_stations, map_trailing_edge, standard, turned,
};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    Operation, References, ToolUse,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};
use blower::{Scroll, Wheel};
pub use definition::{
    FanDuct, FanFrame, FanHub, FanKind, FanNozzle, FanPart, FanScroll, FanSide, FanStator,
    FanWheel, MotorMount, MountEars, NoseShape, ScrewCircle, ShaftBore, TipRing, WireGap,
};
use housing::{Ducting, Frame};
use mitcad_model_base::internal::parameters::count_error;
use rotor::Rotor;
use solids::Maker;

fn cylindrical<P>() -> BladeTip<P> {
    BladeTip::Cylindrical
}

fn is_cylindrical<P>(tip: &BladeTip<P>) -> bool {
    matches!(tip, BladeTip::Cylindrical)
}

fn map_profile<P, Q, E>(
    profile: &Option<Box<AirfoilProfile<P>>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Box<AirfoilProfile<Q>>>, E> {
    profile
        .as_ref()
        .map(|profile| profile.map_params("profile", f).map(Box::new))
        .transpose()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanDef<P = ParamId> {
    pub kind: FanKind,
    /// Square to the shaft, through the middle of the hub; none with `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// The shaft's axis, in plane coordinates.
    #[serde(default = "origin")]
    pub center: [Coord<P>; 2],
    /// Of the first blade from the plane's x axis, about its normal.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub start_angle: Option<P>,
    #[serde(default, skip_serializing_if = "Rotation::is_default")]
    pub rotation: Rotation,
    /// The circle the rotor turns in, a tip ring included.
    pub diameter: P,
    /// How many blades.
    pub count: P,
    pub hub: FanHub<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bore: Option<ShaftBore<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub screws: Option<ScrewCircle<P>>,
    /// How far the blade that is moved most stands from its even place;
    /// left out: evenly spaced blades.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub spacing_angle: Option<P>,

    // The blades of an axial or a ducted fan, as a propeller's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub profile: Option<Box<AirfoilProfile<P>>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<BladeStation<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_axis_ratio: Option<P>,
    #[serde(
        default = "standard",
        skip_serializing_if = "TrailingEdge::is_standard"
    )]
    pub trailing_edge: TrailingEdge<P>,
    /// Left out: on the cylinder of the diameter.
    #[serde(default = "cylindrical", skip_serializing_if = "is_cylindrical")]
    pub tip: BladeTip<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub least_thickness: Option<P>,
    /// Rounds the edges between the hub and the blades.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub blend_radius: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ring: Option<TipRing<P>>,

    /// Between the rotor and the opening it turns in.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub tip_gap: Option<P>,
    // An axial fan's housing.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub frame: Option<FanFrame<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub mount: Option<MotorMount<P>>,
    // A ducted fan's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub duct: Option<FanDuct<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub nozzle: Option<FanNozzle<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub stator: Option<FanStator<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub wires: Option<WireGap<P>>,
    // A blower's wheel and housing.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub wheel: Option<FanWheel<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub scroll: Option<FanScroll<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ears: Option<MountEars<P>>,

    /// The bodies that are not made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leave_out: Vec<FanPart>,
    /// New bodies or a new component.
    pub operation: Operation,
    /// Placed by picked geometry instead of `plane` and `center`
    /// (`place_at.rs`).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt<P>>,
    /// Bodies of other components that the plane's face is on, as a
    /// primitive's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
}

impl<P> FanDef<P> {
    pub const TYPE: &'static str = "fan";
    pub const BASE_NAME: &'static str = "Fan";

    map_params! {
        FanDef {
            kind: copy,
            plane: clone,
            center: with(map_center),
            start_angle: option,
            rotation: copy,
            diameter: param,
            count: param,
            hub: map,
            bore: with(definition::map_bore),
            screws: with(definition::map_screws),
            spacing_angle: option,
            profile: with(map_profile),
            stations: with(map_stations),
            pitch: option,
            twist_axis_ratio: option,
            trailing_edge: with(map_trailing_edge),
            tip: map,
            least_thickness: option,
            blend_radius: option,
            ring: with(definition::map_ring),
            tip_gap: option,
            frame: with(definition::map_frame),
            mount: with(definition::map_mount),
            duct: with(definition::map_duct),
            nozzle: with(definition::map_nozzle),
            stator: with(definition::map_stator),
            wires: with(definition::map_wires),
            wheel: with(definition::map_wheel),
            scroll: with(definition::map_scroll),
            ears: with(definition::map_ears),
            leave_out: clone,
            operation: copy,
            at: with(map_at),
            links: clone,
        }
    }

    /// Whether the definition has what a housing is made of.
    fn has_housing(&self) -> bool {
        self.frame.is_some() || self.duct.is_some() || self.scroll.is_some()
    }

    /// Whether the body `part` is made.
    pub fn makes(&self, part: FanPart) -> bool {
        !self.leave_out.contains(&part)
            && match part {
                FanPart::Rotor => true,
                FanPart::Housing => self.has_housing(),
                FanPart::Lid => self.scroll.is_some(),
            }
    }

    /// The first part of the definition that is another kind's, as the panel
    /// calls it.
    fn foreign(&self) -> Option<&'static str> {
        let axial = [
            (self.frame.is_some(), "a frame"),
            (self.mount.is_some(), "a motor mount with struts"),
        ];
        let ducted = [
            (self.duct.is_some(), "a duct"),
            (self.nozzle.is_some(), "a nozzle"),
            (self.stator.is_some(), "a stator"),
            (self.wires.is_some(), "an opening for the wires"),
        ];
        let blades = [
            (!self.stations.is_empty(), "blade stations"),
            (self.profile.is_some(), "a blade profile"),
            (self.pitch.is_some(), "a pitch"),
            (self.twist_axis_ratio.is_some(), "a twist axis"),
            (!self.trailing_edge.is_standard(), "a trailing edge"),
            (!is_cylindrical(&self.tip), "a blade tip"),
            (self.least_thickness.is_some(), "a least thickness"),
            (self.blend_radius.is_some(), "a blend at the hub"),
            (self.ring.is_some(), "a tip ring"),
            (self.tip_gap.is_some(), "a tip gap"),
            (self.spacing_angle.is_some(), "uneven spacing"),
        ];
        let blower = [
            (self.wheel.is_some(), "a wheel"),
            (self.scroll.is_some(), "a spiral housing"),
            (self.ears.is_some(), "ears"),
        ];
        let parts: Vec<(bool, &'static str)> = match self.kind {
            FanKind::Axial => ducted.into_iter().chain(blower).collect(),
            FanKind::Ducted => axial.into_iter().chain(blower).collect(),
            FanKind::Blower => axial.into_iter().chain(ducted).chain(blades).collect(),
        };
        parts
            .into_iter()
            .find(|(there, _)| *there)
            .map(|(_, name)| name)
    }

    /// What the definition must be whatever its values are.
    fn check_parts(&self) -> Result<(), String> {
        if let Some(part) = self.foreign() {
            let kind = match self.kind {
                FanKind::Axial => "an axial fan",
                FanKind::Ducted => "a ducted fan",
                FanKind::Blower => "a blower",
            };
            return Err(format!("{kind} has no such part: {part}"));
        }
        if self.kind == FanKind::Blower {
            if self.wheel.is_none() {
                return Err("a blower needs a wheel".to_owned());
            }
            if self.ears.is_some() && self.scroll.is_none() {
                return Err("the ears need a spiral housing".to_owned());
            }
        } else {
            check_blade(&self.stations, self.pitch.is_some())?;
            if self.has_housing() && self.tip_gap.is_none() {
                return Err("a rotor in a housing needs a tip gap".to_owned());
            }
            if self.tip_gap.is_some() && !self.has_housing() {
                return Err("a tip gap needs a housing round the rotor".to_owned());
            }
            if self.mount.is_some() && self.frame.is_none() {
                return Err("the motor mount needs a frame that holds its struts".to_owned());
            }
            if self.duct.is_none()
                && (self.nozzle.is_some() || self.stator.is_some() || self.wires.is_some())
            {
                return Err(
                    "the nozzle, the stator and the opening for the wires need a duct".to_owned(),
                );
            }
            if self.ring.is_some() && !is_cylindrical(&self.tip) {
                return Err(
                    "blades that end in a tip ring have a cylindrical tip: leave the ring or the \
                     tip's shape out"
                        .to_owned(),
                );
            }
        }
        for (i, part) in self.leave_out.iter().enumerate() {
            if self.leave_out[..i].contains(part) {
                return Err("a body is left out more than once".to_owned());
            }
        }
        if !FanPart::ALL.into_iter().any(|part| self.makes(part)) {
            return Err("every body of the fan is left out: keep one".to_owned());
        }
        Ok(())
    }
}

/// `value` above zero, else `message`.
fn above_zero(value: f64, message: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(message.to_owned())
    }
}

/// `value` as a whole number from `least` to `most` of `what`.
fn whole(value: f64, least: u32, most: u32, what: &str) -> Result<u32, String> {
    let near = value.round();
    if (value - near).abs() < 1e-9 && near >= f64::from(least) && near <= f64::from(most) {
        Ok(near as u32)
    } else {
        Err(count_error(
            format!("{what} must be a whole number from {least} to {most}"),
            value,
        ))
    }
}

/// The part that turns, with everything about it checked that needs no
/// kernel.
enum Turning {
    Blades(Box<Rotor>),
    Wheel(Wheel),
}

/// What it turns in.
enum Standing {
    Nothing,
    Frame(Frame),
    Duct(Box<Ducting>),
    Scroll(Scroll),
}

/// A fan's values worked out and held against each other.
struct Plan {
    turning: Turning,
    standing: Standing,
}

impl Plan {
    fn new(values: &FanDef<f64>) -> Result<Self, String> {
        if let Some(given) = &values.wheel {
            let wheel = Wheel::new(values, given)?;
            let standing = match &values.scroll {
                Some(scroll) => Standing::Scroll(Scroll::new(values, scroll, &wheel)?),
                None => Standing::Nothing,
            };
            return Ok(Self {
                turning: Turning::Wheel(wheel),
                standing,
            });
        }
        let rotor = Rotor::new(values)?;
        let gap = match values.tip_gap {
            Some(gap) => above_zero(gap, "the tip gap must be greater than zero")?,
            None => 0.0,
        };
        let standing = match (&values.frame, &values.duct) {
            (Some(frame), _) => Standing::Frame(Frame::new(values, frame, &rotor, gap)?),
            (None, Some(duct)) => {
                Standing::Duct(Box::new(Ducting::new(values, duct, &rotor, gap)?))
            }
            (None, None) => Standing::Nothing,
        };
        Ok(Self {
            turning: Turning::Blades(Box::new(rotor)),
            standing,
        })
    }
}

impl FanDef<f64> {
    /// The blades of an axial or a ducted fan as a propeller of their own on
    /// the fan's hub, under a tip ring as far as they reach into it.
    pub(crate) fn blades(&self) -> Result<PropellerDef<f64>, String> {
        if self.kind == FanKind::Blower {
            return Err("a blower's wheel has no blade stations".to_owned());
        }
        rotor::blades(self, &rotor::Hub::new(self)?)
    }
}

impl FanDef {
    fn common(&self) -> Common<'_> {
        Common {
            what: "fan",
            plane: self.plane.as_ref(),
            at: self.at.as_ref(),
            point: &self.center,
            operation: self.operation,
            participants: &[],
            links: &self.links,
        }
    }
}

impl FeatureInfo for FanDef {
    fn references(&self) -> References {
        self.common().references()
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.common().check(ctx)?;
        if !self.operation.makes_bodies() {
            return Err(
                "a fan makes bodies of its own, a new component of them at most: combine them \
                 with others afterwards"
                    .to_owned(),
            );
        }
        self.check_parts()
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_point("fan", &self.center, value)?;
        let values = self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        Plan::new(&values).map(|_| ())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(self.common().tool_use())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.operation, &[])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for FanDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A face of another component's body to stand on, as a primitive's.
        ctx.geom_links.clone_from(&self.links);
        let values = self.map_params(&mut |_, id| ctx.param(*id))?;
        let plan = Plan::new(&values)?;
        let base = self.common().frame(ctx)?;
        let frame = turned(&base, values.start_angle.unwrap_or(0.0));
        // A housing keeps to the plane's axes; the rotor turns in it.
        let still = Maker {
            kernel: ctx.kernel,
            feature: ctx.uid,
            frame: base,
        };
        let moving = Maker {
            kernel: ctx.kernel,
            feature: ctx.uid,
            frame,
        };
        let mut shapes = Vec::with_capacity(FanPart::ALL.len());
        for part in FanPart::ALL {
            if !self.makes(part) {
                continue;
            }
            let shape = match (part, &plan.turning, &plan.standing) {
                (FanPart::Rotor, Turning::Blades(rotor), _) => rotor.solid(&moving, &values)?,
                (FanPart::Rotor, Turning::Wheel(wheel), _) => wheel.solid(&moving, &values)?,
                (FanPart::Housing, _, Standing::Frame(frame)) => frame.solid(&still, &values)?,
                (FanPart::Housing, _, Standing::Duct(duct)) => duct.solid(&still, &values)?,
                (FanPart::Housing, _, Standing::Scroll(scroll)) => match &values.scroll {
                    Some(given) => scroll.solid(&still, given)?,
                    None => continue,
                },
                (FanPart::Lid, _, Standing::Scroll(scroll)) => scroll.lid(&still)?,
                _ => continue,
            };
            shapes.push((part, shape));
        }
        let mut changes = Vec::with_capacity(shapes.len());
        // Each body under its own number, also where one before it is not
        // made.
        for part in FanPart::ALL {
            let uid = ctx.new_body();
            debug_assert_eq!(uid.index, part.index());
            if let Some((_, shape)) = shapes.iter().find(|(made, _)| *made == part) {
                changes.push(BodyChange::Set(uid, shape.clone()));
            }
        }
        if values.blend_radius.is_some()
            && let Some((FanPart::Rotor, rotor)) = shapes.first()
        {
            ctx.warn_notes(rotor);
        }
        let tool = match shapes.as_slice() {
            [(_, one)] => one.clone(),
            all => {
                let all: Vec<K::Shape> = all.iter().map(|(_, shape)| shape.clone()).collect();
                ctx.kernel
                    .compound(&all)
                    .map_err(super::face_refs::kernel_error)?
            }
        };
        let mut output = FeatureOutput {
            changes,
            tool: Some(tool),
            ..FeatureOutput::default()
        };
        output.extras.mount(MOUNT, frame_transform(&frame));
        Ok(output)
    }
}
