// SPDX-License-Identifier: MIT
//! Propeller (mitcad#7254; reference/solid-features.md "Propeller"): a hub
//! and equal blades from one definition, without a sketch, a plane or a loft
//! made for them. The airfoils are the shared definition of
//! `docs/airfoils.md`; the blade's numbers are [`blade`]'s, its solid and
//! the joints with the hub [`bodies`]'s.
//!
//! It is placed as the primitives are ([`super::primitive`]): on a plane at
//! `center`, or by picked geometry (`at`). There lies the middle of the hub.
//! The plane's normal is the shaft's axis and points the way the propeller
//! pulls; the first blade runs along the plane's x axis, turned about the
//! shaft's by `start_angle`. `clockwise` is seen from behind, looking the
//! way it pulls: the other way round is the mirrored blade, not the same
//! one turned over, and pulls the same way.
//!
//! `used_as` makes it a wind turbine (mitcad#8139): the wind comes from where
//! the normal points to, and the blades' camber is turned over
//! ([`shapes::TurnedOver`]); nothing else changes, the names of the faces
//! least of all.
//!
//! **Bodies.** `joined` is one solid; `separate` the hub and each blade, a
//! body each; `single_blade` the first blade alone. The hub, or the one
//! solid, is always the feature's body 0 and the blade `n` its body `n`, so
//! that a changed blade count keeps the hub and the blades there still are.
//!
//! **Faces**, whatever the values are: `hub`, `hub_front` (the side it pulls
//! to), `hub_back` and `bore`; of the blade `n` `blade<n>_upper` (ahead),
//! `blade<n>_lower`, `blade<n>_trailing_edge` (not of a sharp one), the same
//! three of its round shank `blade<n>_shank_upper`, … (where the stations
//! begin with a circle or an ellipse outside the hub),
//! `blade<n>_tip` (not of a pointed one) and, of a blade of its own,
//! `blade<n>_root` on the hub's surface.

pub mod blade;
pub(in crate::features) mod bodies;
pub mod definition;
mod laws;
mod outline;
/// What the panel and the `propeller_blade` query show of a propeller.
pub mod report;
mod shapes;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use mitcad_vec3::combine;

use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::place_at::{PlaceAt, map_at};
use super::primitive::{Common, Coord, check_point, map_center, origin};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    Operation, References, ToolUse,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};
use crate::transform::Transform;
use blade::Blade;
pub(super) use definition::number_stations;
pub use definition::{
    BladeSection, BladeStation, BladeTip, HubTransition, PropellerOutput, PropellerUse, Rotation,
    next_station_id,
};

/// The mount frame a propeller's result keeps: the middle of its hub as the
/// translation, x along the first blade and z the way it pulls.
pub const MOUNT: &str = "hub";

const ONE_RADIUS: &str =
    "a station takes a radius or a share of the outer radius: one of the two, not both";
const NO_ANGLE: &str = "a blade without a constant pitch needs a blade angle at every station that \
                        is not round";

pub(in crate::features) fn standard<P>() -> TrailingEdge<P> {
    TrailingEdge::Standard
}

fn flat<P>() -> BladeTip<P> {
    BladeTip::Flat
}

fn map_profile<P, Q, E>(
    profile: &AirfoilProfile<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Box<AirfoilProfile<Q>>, E> {
    profile.map_params("profile", f).map(Box::new)
}

pub(in crate::features) fn map_stations<P, Q, E>(
    stations: &[BladeStation<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<BladeStation<Q>>, E> {
    stations.iter().map(|s| s.map_params(f)).collect()
}

pub(in crate::features) fn map_trailing_edge<P, Q, E>(
    edge: &TrailingEdge<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<TrailingEdge<Q>, E> {
    edge.map_params("trailing_edge", f)
}

fn map_transition<P, Q, E>(
    transition: &Option<HubTransition<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<HubTransition<Q>>, E> {
    transition.as_ref().map(|t| t.map_params(f)).transpose()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropellerDef<P = ParamId> {
    /// The plane of rotation, through the middle of the hub; none with
    /// `at`.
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
    /// A propeller, or a wind turbine (mitcad#8139).
    #[serde(default, skip_serializing_if = "PropellerUse::is_default")]
    pub used_as: PropellerUse,
    /// The circle the blades sweep, their tips included.
    pub diameter: P,
    /// How many blades.
    pub count: P,
    pub hub_diameter: P,
    /// Along the shaft, half of it on either side of the plane.
    pub hub_length: P,
    /// Left out: no bore.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bore_diameter: Option<P>,
    /// Of every airfoil station without one of its own.
    pub profile: Box<AirfoilProfile<P>>,
    /// From the hub outward.
    pub stations: Vec<BladeStation<P>>,
    /// The way ahead in one turn: the blade angle at the radius `r` is
    /// `atan(pitch / (2 π r))`. Left out: the stations' blade angles.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<P>,
    /// The point of each airfoil's chord on the blade's axis, about which
    /// the blade is twisted, from the leading edge; left out: 0.25.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_axis_ratio: Option<P>,
    /// Of every airfoil; a custom thickness is the same at every station.
    #[serde(
        default = "standard",
        skip_serializing_if = "TrailingEdge::is_standard"
    )]
    pub trailing_edge: TrailingEdge<P>,
    #[serde(default = "flat", skip_serializing_if = "BladeTip::is_flat")]
    pub tip: BladeTip<P>,
    /// The blade is nowhere thinner than this but in its round nose, its
    /// trailing edge and its tip included (mitcad#8138). Left out: as thin
    /// as its sections are.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub least_thickness: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub transition: Option<HubTransition<P>>,
    /// Rounds the edges between the hub and the blades of one joined solid.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub blend_radius: Option<P>,
    #[serde(default, skip_serializing_if = "PropellerOutput::is_default")]
    pub output: PropellerOutput,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Placed by picked geometry instead of `plane` and `center`
    /// (`place_at.rs`).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt<P>>,
    /// Bodies of other components that the plane's face is on, as a
    /// primitive's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
}

impl<P> PropellerDef<P> {
    pub const TYPE: &'static str = "propeller";
    pub const BASE_NAME: &'static str = "Propeller";

    map_params! {
        PropellerDef {
            plane: clone,
            center: with(map_center),
            start_angle: option,
            rotation: copy,
            used_as: copy,
            diameter: param,
            count: param,
            hub_diameter: param,
            hub_length: param,
            bore_diameter: option,
            profile: with(map_profile),
            stations: with(map_stations),
            pitch: option,
            twist_axis_ratio: option,
            trailing_edge: with(map_trailing_edge),
            tip: map,
            least_thickness: option,
            transition: with(map_transition),
            blend_radius: option,
            output: copy,
            operation: copy,
            participants: clone,
            at: with(map_at),
            links: clone,
        }
    }

    /// What the definition must be whatever its values are.
    fn check_stations(&self) -> Result<(), String> {
        check_blade(&self.stations, self.pitch.is_some())
    }
}

/// Whether `stations` make a blade whatever their values are; `pitched`:
/// one of a constant pitch.
pub(in crate::features) fn check_blade<P>(
    stations: &[BladeStation<P>],
    pitched: bool,
) -> Result<(), String> {
    if stations.len() < 2 {
        return Err("a blade needs two stations or more".to_owned());
    }
    let mut ids = BTreeSet::new();
    for station in stations {
        if !definition::valid_id(&station.id) {
            return Err(format!(
                "a station's id is a lowercase letter and then lowercase letters, digits and \
                     underscores, at most 32 of them, not {:?}",
                station.id
            ));
        }
        if !ids.insert(&station.id) {
            return Err(format!("station {} is listed more than once", station.id));
        }
        if station.radius.is_some() == station.radius_ratio.is_some() {
            return Err(ONE_RADIUS.to_owned());
        }
        if pitched && station.blade_angle.is_some() {
            return Err(
                "a propeller has a constant pitch or blade angles at its stations, not both"
                    .to_owned(),
            );
        }
        if station.section.is_circle() {
            if station.blade_angle.is_some() {
                return Err("a round station takes no blade angle".to_owned());
            }
        } else if !pitched && station.blade_angle.is_none() {
            return Err(NO_ANGLE.to_owned());
        }
    }
    let round = stations
        .iter()
        .take_while(|s| s.section.is_circle())
        .count();
    if stations[round..].iter().any(|s| s.section.is_circle()) {
        return Err(
            "round stations come first, at the blade's root: a station farther in is not round"
                .to_owned(),
        );
    }
    if stations.last().is_none_or(|s| s.section.is_round()) {
        return Err("the blade's last station must be an airfoil or a curved plate".to_owned());
    }
    Ok(())
}

impl PropellerDef {
    fn common(&self) -> Common<'_> {
        Common {
            what: "propeller",
            plane: self.plane.as_ref(),
            at: self.at.as_ref(),
            point: &self.center,
            operation: self.operation,
            participants: &self.participants,
            links: &self.links,
        }
    }
}

/// A definition's blade with the places its faces go through, everything
/// about it checked that needs no kernel.
pub(in crate::features) struct Laid {
    pub(in crate::features) blade: Blade,
    /// Each blade's angle from the first one, radians.
    pub(in crate::features) angles: Vec<f64>,
    nodes: Vec<f64>,
    /// The node where the round shank's faces end ([`Blade::shank`]).
    shank: Option<usize>,
}

impl Laid {
    fn new(values: &PropellerDef<f64>) -> Result<Self, String> {
        Self::of(Blade::new(values)?)
    }

    /// Of equally spaced blades.
    pub(in crate::features) fn of(blade: Blade) -> Result<Self, String> {
        let turn = std::f64::consts::TAU / f64::from(blade.count);
        let angles = (0..blade.count).map(|m| f64::from(m) * turn).collect();
        Self::at(blade, angles)
    }

    /// Of blades at `angles`, one each, the first 0 and rising within a
    /// turn.
    pub(in crate::features) fn at(blade: Blade, angles: Vec<f64>) -> Result<Self, String> {
        blade.check_clearance(&angles)?;
        let nodes = blade.nodes()?;
        let shank = blade.shank(&nodes);
        Ok(Self {
            blade,
            angles,
            nodes,
            shank,
        })
    }
}

/// The frame with its x axis along the first blade.
pub(in crate::features) fn turned(frame: &SketchFrame, angle: f64) -> SketchFrame {
    let (sin, cos) = angle.sin_cos();
    SketchFrame {
        origin: frame.origin,
        x_axis: combine(frame.x_axis, cos, frame.y_axis, sin),
        y_axis: combine(frame.y_axis, cos, frame.x_axis, -sin),
    }
}

/// A frame as a mount frame: its axes as the columns.
pub(in crate::features) fn frame_transform(frame: &SketchFrame) -> Transform {
    let normal = frame.normal();
    Transform {
        linear: std::array::from_fn(|i| [frame.x_axis[i], frame.y_axis[i], normal[i]]),
        translation: frame.origin,
    }
}

impl FeatureInfo for PropellerDef {
    fn references(&self) -> References {
        self.common().references()
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.common().check(ctx)?;
        self.check_stations()?;
        if self.output == PropellerOutput::Separate && !self.operation.makes_bodies() {
            return Err(
                "separate hub and blade bodies are new bodies: join the one solid or a single \
                 blade with other bodies instead"
                    .to_owned(),
            );
        }
        if self.output != PropellerOutput::Joined && self.blend_radius.is_some() {
            return Err(
                "the blend at the hub is for one joined solid: separate bodies have no edge to \
                 round"
                    .to_owned(),
            );
        }
        if self.output == PropellerOutput::SingleBlade && self.bore_diameter.is_some() {
            return Err("a single blade has no hub to bore".to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_point("propeller", &self.center, value)?;
        let values = self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        Laid::new(&values).map(|_| ())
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
        ChangedBodies::by_operation(self.operation, &self.participants)
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for PropellerDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A face of another component's body to stand on, as a primitive's.
        ctx.geom_links.clone_from(&self.links);
        let values = self.map_params(&mut |_, id| ctx.param(*id))?;
        let laid = Laid::new(&values)?;
        let common = self.common();
        let frame = turned(&common.frame(ctx)?, values.start_angle.unwrap_or(0.0));
        let made = bodies::make(ctx, &frame, &values, &laid)?;
        let mut output = if self.operation.makes_bodies() {
            // The hub is body 0 and each blade its own number, also where
            // the other one is not made.
            let mut changes = Vec::with_capacity(made.bodies.len());
            let mut next = 0;
            for (number, shape) in &made.bodies {
                let mut uid = ctx.new_body();
                while next < *number {
                    uid = ctx.new_body();
                    next += 1;
                }
                next += 1;
                changes.push(BodyChange::Set(uid, shape.clone()));
            }
            FeatureOutput {
                changes,
                tool: Some(made.tool(ctx.kernel)?),
                ..FeatureOutput::default()
            }
        } else {
            let tool = made.tool(ctx.kernel)?;
            common.evaluate(ctx, tool)?
        };
        output.extras.mount(MOUNT, frame_transform(&frame));
        Ok(output)
    }
}
