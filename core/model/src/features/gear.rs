// SPDX-License-Identifier: MIT
//! Gear (mitcad#472): spur, helical, herringbone, internal (ring), rack and
//! straight bevel gears with involute teeth (`gear_profile.rs` works out
//! the teeth), made from parameters on a plane: the gear's axis is the
//! plane's normal through `center`, its teeth start on the plane and run
//! `face_width` along the normal (a bevel gear's back lies on the plane,
//! its apex along the normal; a rack runs along the plane's x axis from
//! `center`, its teeth towards y). `angle` turns the gear about its axis
//! (tooth 1 is centred on the plane's x axis without it).
//!
//! `mesh_with` places the gear instead: in the plane of another gear
//! feature of the same component, at the centre distance of their mesh in
//! the direction `mesh_with.angle` from that gear's centre (or
//! `mesh_with.position` along a rack from its middle), turned so that the
//! teeth engage. Bores (plain with an optional DIN 6885 keyway, or a thread
//! size's tap drill) and hubs go through or on spur, helical, herringbone
//! and bevel gears. A bevel gear's `pair` also makes its mate.
//!
//! `seat` places a gear with a bore (spur, helical, herringbone, a single
//! bevel gear) on a shaft instead of `plane` and `center` (mitcad#578,
//! `seat.rs`): its plane at the seat's offset along the shaft, its axis
//! the shaft's; without a `bore` its bore is plain, the shaft's diameter
//! plus `bore_clearance`, and follows the shaft.
//!
//! `at` places a gear (not a rack) by picked geometry (mitcad#656,
//! `place_at.rs`): a shaft or an axis, a point, a point on a face. With
//! `mesh_with` too the gear stays where `at` puts it and the mesh only
//! turns it to engage. `mesh_with.toward` picks the direction from the
//! mate's centre instead of typing `mesh_with.angle`.
//!
//! `tooth_form: cycloid` (mitcad#2607, `gear_profile/cycloid.rs`) gives
//! spur, helical, herringbone, ring gears and racks cycloidal teeth from
//! two rolling circles instead of involute ones; cycloid gears mesh with
//! cycloid gears whose addendum circle is their dedendum circle.
//!
//! `kind: crown` (mitcad#2607, `gear_profile/crown.rs`) makes a face gear
//! for a straight spur pinion of `mate_teeth` whose axis crosses its own at
//! 90 degrees in its pitch plane: its back on the plane, a disc `rim`
//! below its roots, its teeth `face_width` along the radius from the inner
//! radius its pinion allows, lofted through planar sections; `pair` also
//! makes the pinion. A spur gear meshing with it lies along the radius
//! `mesh_with.angle`, its axis at its pitch radius above the crown's pitch
//! plane, its face centred on the crown's teeth.
//!
//! `kind: lantern` (mitcad#2607, `gear_profile/lantern.rs`) makes a
//! lantern gear: `teeth` pins of `pin_diameter` on its pitch circle,
//! `face_width` long between two discs `rim` thick (the first below the
//! plane, the second beyond the pins). The spur gear that drives it has
//! `tooth_form: lantern`, the lantern's pins as its `mate_teeth` and their
//! `pin_diameter`: its flanks are the envelope of the pins' paths. The two
//! mesh on parallel axes as external gears do.
//!
//! `kind: hypocycloid_disc` (mitcad#2607, `gear_profile/hypocycloid.rs`)
//! makes the disc of a cycloidal drive: `teeth` lobes that roll in a ring
//! of `teeth + 1` pins of `pin_diameter` on the pin circle of the module's
//! pitch, its centre the `eccentricity` from the ring's; `output_holes` on
//! the `output_circle` take output pins of `output_pin_diameter` (the holes
//! twice the eccentricity wider). `pair` also makes a pin ring of its own
//! (the pins' inner halves standing out of a ring `rim` thick outside
//! them); a lantern gear of the disc's module, pins and pin diameter is the
//! other pin ring: Mesh With places either the eccentricity from the other
//! in the direction `mesh_with.angle`, turned to engage.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add_scaled, combine};

use super::extrude::{Operation, apply_operation, check_participants, participant_bodies};
use super::gear_profile::crown::{self, Crown};
use super::gear_profile::cycloid::{self, Cycloid};
use super::gear_profile::hypocycloid::{self, Disc, Holes};
use super::gear_profile::lantern::{self, Driver, Lantern};
use super::gear_profile::worm::Worm;
use super::gear_profile::{
    self, Bevel, NamedSegment, Rack, Tooth, bore_outline, circle, mesh_distance,
};
use super::geom_ref::{GeomRef, Want};
use super::place_at::{PlaceAt, map_at};
use super::seat::Seat;
use super::thread::ThreadSize;
use super::{
    CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{
    BooleanOp, GearConeSpec, GearLoftSection, GearLoftSpec, GearStep, GearSweepSpec, Kernel,
};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::recompute::Read;
use mitcad_vec3::{add, norm, scale, sub};
use mitcad_vec3::{cross, dot};

/// What kind of gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearKind {
    Spur,
    Helical,
    Herringbone,
    Ring,
    Rack,
    Bevel,
    /// A worm and its wheel (mitcad#2607, `gear_profile/worm.rs`).
    Worm,
    WormWheel,
    /// A face gear for a spur pinion at 90 degrees (mitcad#2607,
    /// `gear_profile/crown.rs`).
    Crown,
    /// Pins between two discs (mitcad#2607, `gear_profile/lantern.rs`).
    Lantern,
    /// A cycloidal drive's disc (mitcad#2607,
    /// `gear_profile/hypocycloid.rs`).
    HypocycloidDisc,
}

impl GearKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spur => "spur gear",
            Self::Helical => "helical gear",
            Self::Herringbone => "herringbone gear",
            Self::Ring => "ring gear",
            Self::Rack => "rack",
            Self::Bevel => "bevel gear",
            Self::Worm => "worm",
            Self::WormWheel => "worm wheel",
            Self::Crown => "crown gear",
            Self::Lantern => "lantern gear",
            Self::HypocycloidDisc => "hypocycloid disc",
        }
    }

    /// An external gear on a parallel axis.
    fn external(self) -> bool {
        matches!(self, Self::Spur | Self::Helical | Self::Herringbone)
    }

    /// A worm or a worm wheel (mitcad#2607): they mesh with each other at
    /// 90 degrees.
    pub fn worm_pair(self) -> bool {
        matches!(self, Self::Worm | Self::WormWheel)
    }
}

/// The teeth's form (mitcad#2607): involute, cycloidal (the epicycloid
/// and the hypocycloid of two rolling circles, `gear_profile/cycloid.rs`),
/// or a lantern gear's driver's (the envelope of its pins' paths,
/// `gear_profile/lantern.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToothForm {
    #[default]
    Involute,
    Cycloid,
    Lantern,
}

impl ToothForm {
    pub fn is_involute(&self) -> bool {
        *self == Self::Involute
    }
}

/// A bore through the gear (and its hub).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Bore<P = ParamId> {
    Plain {
        diameter: P,
    },
    /// The tap drill of a thread size (its minor diameter), listed as a
    /// cosmetic thread by the `threads` query.
    Thread {
        thread: ThreadSize,
    },
}

/// A hub on the gear's end face (a bevel gear's back), round its axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hub<P = ParamId> {
    /// Worked out without it (mitcad#656, [`hub_diameter`]).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    pub length: P,
}

/// The least wall a worked-out hub keeps round its bore (mm).
pub const HUB_WALL: f64 = 2.0;

/// A hub's diameter worked out when none is given (mitcad#656): the bore
/// with a wall of [`HUB_WALL`] round it, thicker for a set screw's tap
/// drill (`screw`, its diameter); without a bore half the teeth's root
/// diameter (`root`), at least two walls.
pub fn hub_diameter(bore: Option<f64>, root: f64, screw: Option<f64>) -> f64 {
    let wall = HUB_WALL.max(screw.unwrap_or(0.0));
    match bore {
        Some(d) => d + 2.0 * wall,
        None => (root / 2.0).max(2.0 * wall),
    }
}

/// Where a gear meshes with an earlier gear feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshWith<P = ParamId> {
    pub gear: FeatureUid,
    /// The direction from that gear's centre, from its plane's x axis.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// Along a rack from the middle of its teeth.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub position: Option<P>,
    /// The direction from that gear's centre towards a picked point or
    /// axis instead of `angle` (mitcad#656).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toward: Option<GeomRef>,
}

fn none<P>() -> Option<P> {
    None
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GearDef<P = ParamId> {
    pub kind: GearKind,
    /// An origin plane, a construction plane or a planar face; none with
    /// `mesh_with`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// The axis (a rack's start), in the plane's coordinates.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub center: [f64; 2],
    pub module: P,
    pub teeth: P,
    /// 20 degrees without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub pressure_angle: Option<P>,
    pub face_width: P,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub helix_angle: Option<P>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub left_handed: bool,
    /// A herringbone gear's gap between its halves.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// A ring gear's rim outside its roots; a crown gear's disc below its
    /// roots, a lantern gear's discs' thickness (mitcad#2607).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub rim: Option<P>,
    /// A rack's height from its back to its tips, and its length (the
    /// teeth's pitch line without it).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub height: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// A bevel gear's shaft angle (90 degrees without it) and its mate's
    /// teeth (its own without them); a crown gear's pinion's teeth
    /// (needed, mitcad#2607); a lantern gear's driver's lantern's pins
    /// (needed, mitcad#2607).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub shaft_angle: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub mate_teeth: Option<P>,
    /// A bevel gear, a worm or a crown gear also makes its mate.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pair: bool,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub backlash: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub profile_shift: Option<P>,
    /// Turns the gear about its axis (a rack about `center`).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub bore: Option<Bore<P>>,
    /// A DIN 6885 keyway in a plain bore.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keyway: bool,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub hub: Option<Hub<P>>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub mesh_with: Option<MeshWith<P>>,
    /// On a shaft instead of `plane` and `center` (mitcad#578).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub seat: Option<Seat<P>>,
    /// Added to the shaft's diameter: the plain bore of a seated gear (0
    /// without it).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub bore_clearance: Option<P>,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Placed by picked geometry instead of `plane` and `center`
    /// (mitcad#656, `place_at.rs`); with `mesh_with` the mesh only turns it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt<P>>,
    /// Involute teeth without it (mitcad#2607).
    #[serde(default, skip_serializing_if = "ToothForm::is_involute")]
    pub tooth_form: ToothForm,
    /// A cycloid gear's rolling circles (mitcad#2607): the diameter of the
    /// circle whose cycloid makes the addendum flanks, and of the one that
    /// makes the dedendum flanks; [`cycloid::ROLLING_DIAMETER`] modules
    /// without them.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub addendum_rolling_diameter: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub dedendum_rolling_diameter: Option<P>,
    /// What a Gear Drive made (mitcad#2608, the api's `gear_drives.rs`):
    /// on the first gear of a drive, the drive's definition, the features
    /// it made and its contact set, so that it can be edited again. Opaque
    /// here: the gear is made as without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<serde_json::Value>,
    /// A worm's and a worm wheel's lead angle (mitcad#2607; needed).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub lead_angle: Option<P>,
    /// A worm pair's wheel's face width (mitcad#2607): half the worm's
    /// outside diameter without it; a crown gear pair's pinion's, the
    /// crown's teeth's length and two modules without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub mate_face_width: Option<P>,
    /// A lantern gear's pins' diameter, and its driver's (mitcad#2607):
    /// half the circular pitch without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub pin_diameter: Option<P>,
    /// A hypocycloid disc's eccentricity (mitcad#2607):
    /// [`hypocycloid::ECCENTRICITY`] modules without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub eccentricity: Option<P>,
    /// A hypocycloid disc's output holes (mitcad#2607): their number (none
    /// without it), the diameter of their circle and of the output pins
    /// (worked out without them, [`hypocycloid::default_holes`]).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub output_holes: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub output_circle: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub output_pin_diameter: Option<P>,
}

fn is_origin(center: &[f64; 2]) -> bool {
    *center == [0.0, 0.0]
}

impl<P> GearDef<P> {
    pub const TYPE: &'static str = "gear";
    pub const BASE_NAME: &'static str = "Gear";

    // Written by hand: the optional values come first, nested parts under prefixes.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<GearDef<Q>, E> {
        let mut option = |slot: &str, v: &Option<P>| v.as_ref().map(|v| f(slot, v)).transpose();
        let pressure_angle = option("pressure_angle", &self.pressure_angle)?;
        let helix_angle = option("helix_angle", &self.helix_angle)?;
        let gap = option("gap", &self.gap)?;
        let rim = option("rim", &self.rim)?;
        let height = option("height", &self.height)?;
        let length = option("length", &self.length)?;
        let shaft_angle = option("shaft_angle", &self.shaft_angle)?;
        let mate_teeth = option("mate_teeth", &self.mate_teeth)?;
        let backlash = option("backlash", &self.backlash)?;
        let profile_shift = option("profile_shift", &self.profile_shift)?;
        let angle = option("angle", &self.angle)?;
        let bore_clearance = option("bore_clearance", &self.bore_clearance)?;
        let addendum_rolling_diameter =
            option("addendum_rolling_diameter", &self.addendum_rolling_diameter)?;
        let dedendum_rolling_diameter =
            option("dedendum_rolling_diameter", &self.dedendum_rolling_diameter)?;
        let lead_angle = option("lead_angle", &self.lead_angle)?;
        let mate_face_width = option("mate_face_width", &self.mate_face_width)?;
        let pin_diameter = option("pin_diameter", &self.pin_diameter)?;
        let eccentricity = option("eccentricity", &self.eccentricity)?;
        let output_holes = option("output_holes", &self.output_holes)?;
        let output_circle = option("output_circle", &self.output_circle)?;
        let output_pin_diameter = option("output_pin_diameter", &self.output_pin_diameter)?;
        let seat = match &self.seat {
            None => None,
            Some(seat) => Some(seat.map_params("seat.", &mut *f)?),
        };
        Ok(GearDef {
            kind: self.kind,
            plane: self.plane.clone(),
            center: self.center,
            module: f("module", &self.module)?,
            teeth: f("teeth", &self.teeth)?,
            pressure_angle,
            face_width: f("face_width", &self.face_width)?,
            helix_angle,
            left_handed: self.left_handed,
            gap,
            rim,
            height,
            length,
            shaft_angle,
            mate_teeth,
            pair: self.pair,
            backlash,
            profile_shift,
            angle,
            bore: match &self.bore {
                None => None,
                Some(Bore::Plain { diameter }) => Some(Bore::Plain {
                    diameter: f("bore.diameter", diameter)?,
                }),
                Some(Bore::Thread { thread }) => Some(Bore::Thread {
                    thread: thread.clone(),
                }),
            },
            keyway: self.keyway,
            hub: match &self.hub {
                None => None,
                Some(hub) => Some(Hub {
                    diameter: hub
                        .diameter
                        .as_ref()
                        .map(|v| f("hub.diameter", v))
                        .transpose()?,
                    length: f("hub.length", &hub.length)?,
                }),
            },
            mesh_with: match &self.mesh_with {
                None => None,
                Some(mesh) => Some(MeshWith {
                    gear: mesh.gear,
                    angle: mesh
                        .angle
                        .as_ref()
                        .map(|v| f("mesh_with.angle", v))
                        .transpose()?,
                    position: mesh
                        .position
                        .as_ref()
                        .map(|v| f("mesh_with.position", v))
                        .transpose()?,
                    toward: mesh.toward.clone(),
                }),
            },
            seat,
            bore_clearance,
            operation: self.operation,
            participants: self.participants.clone(),
            at: map_at(&self.at, &mut *f)?,
            tooth_form: self.tooth_form,
            addendum_rolling_diameter,
            dedendum_rolling_diameter,
            drive: self.drive.clone(),
            lead_angle,
            mate_face_width,
            pin_diameter,
            eccentricity,
            output_holes,
            output_circle,
            output_pin_diameter,
        })
    }
}

/// The definition with its values.
pub fn evaluated(def: &GearDef, value: &dyn Fn(ParamId) -> f64) -> GearDef<f64> {
    def.map_params(&mut |_, id: &ParamId| Ok::<_, ()>(value(*id)))
        .expect("no errors")
}

impl GearDef<f64> {
    /// The teeth's values.
    pub fn tooth(&self) -> Tooth {
        // A worm as a helical gear of its starts, a worm wheel its plain
        // face's helical teeth (mitcad#2607).
        match self.kind {
            GearKind::Worm => return self.worm().tooth(),
            GearKind::WormWheel => return self.worm().wheel(self.teeth),
            _ => {}
        }
        let helix = self.helix_angle.unwrap_or(0.0);
        Tooth {
            module: self.module,
            teeth: self.teeth,
            pressure_angle: self.pressure_angle.unwrap_or(20f64.to_radians()),
            helix_angle: if self.left_handed { -helix } else { helix },
            shift: self.profile_shift.unwrap_or(0.0),
            backlash: self.backlash.unwrap_or(0.0),
        }
    }

    /// A bevel gear's pitch angle, its mate's teeth and the shaft angle.
    pub fn bevel(&self) -> (Bevel, f64, f64) {
        let shaft = self.shaft_angle.unwrap_or(PI / 2.0);
        let mate = self.mate_teeth.unwrap_or(self.teeth);
        let mut tooth = self.tooth();
        tooth.helix_angle = 0.0;
        (
            Bevel {
                tooth,
                pitch_angle: Bevel::pitch_angle_of(self.teeth, mate, shaft),
                face_width: self.face_width,
            },
            mate,
            shaft,
        )
    }

    /// A rack's values.
    pub fn rack(&self) -> Rack {
        let tooth = self.tooth();
        let pitch_length = tooth.teeth.round() * tooth.pitch();
        Rack {
            tooth,
            height: self.height.unwrap_or(f64::NAN),
            length: self.length.unwrap_or(pitch_length),
        }
    }

    /// The worm of a worm or a worm wheel (mitcad#2607): a worm's starts are
    /// its `teeth`; a wheel's worm has one start (only its lead angle, hand,
    /// module and pressure angle matter to the wheel).
    pub fn worm(&self) -> Worm {
        Worm {
            module: self.module,
            starts: if self.kind == GearKind::Worm {
                self.teeth
            } else {
                1.0
            },
            pressure_angle: self.pressure_angle.unwrap_or(20f64.to_radians()),
            lead_angle: self.lead_angle.unwrap_or(f64::NAN),
            left_handed: self.left_handed,
            backlash: self.backlash.unwrap_or(0.0),
        }
    }

    /// A worm pair's wheel's face width: given, or half the worm's outside
    /// diameter (mitcad#2607).
    pub fn mate_width(&self) -> f64 {
        self.mate_face_width
            .unwrap_or_else(|| self.worm().tip_radius())
    }

    /// The wheel a worm's pair makes (mitcad#2607): of the worm's module,
    /// pressure angle, lead angle, hand and backlash, its mate's teeth and
    /// face width.
    pub fn paired_wheel(&self) -> GearDef<f64> {
        GearDef {
            kind: GearKind::WormWheel,
            teeth: self.mate_teeth.unwrap_or(f64::NAN),
            face_width: self.mate_width(),
            pair: false,
            mate_teeth: None,
            mate_face_width: None,
            bore: None,
            keyway: false,
            hub: None,
            mesh_with: None,
            seat: None,
            at: None,
            drive: None,
            ..self.clone()
        }
    }

    /// A crown gear's values (mitcad#2607): its pinion's teeth are its
    /// `mate_teeth`.
    pub fn crown(&self) -> Crown {
        Crown {
            module: self.module,
            teeth: self.teeth,
            pinion_teeth: self.mate_teeth.unwrap_or(f64::NAN),
            pressure_angle: self.pressure_angle.unwrap_or(20f64.to_radians()),
            backlash: self.backlash.unwrap_or(0.0),
            face_width: self.face_width,
        }
    }

    /// The pinion a crown gear's pair makes (mitcad#2607): a spur gear of
    /// the crown's module, pressure angle and backlash, its mate's teeth
    /// and face width (the crown's teeth's length and two modules without
    /// it).
    pub fn paired_pinion(&self) -> GearDef<f64> {
        GearDef {
            kind: GearKind::Spur,
            teeth: self.mate_teeth.unwrap_or(f64::NAN),
            face_width: self
                .mate_face_width
                .unwrap_or(self.face_width + 2.0 * self.module),
            pair: false,
            mate_teeth: None,
            mate_face_width: None,
            rim: None,
            bore: None,
            keyway: false,
            hub: None,
            mesh_with: None,
            seat: None,
            at: None,
            drive: None,
            ..self.clone()
        }
    }

    /// Whether the teeth are cycloidal (mitcad#2607).
    pub fn is_cycloid(&self) -> bool {
        self.tooth_form == ToothForm::Cycloid
    }

    /// A cycloid gear's values (mitcad#2607): its rolling circles given, or
    /// [`cycloid::ROLLING_DIAMETER`] modules each.
    pub fn cycloid(&self) -> Cycloid {
        let default = cycloid::ROLLING_DIAMETER * self.module;
        Cycloid {
            tooth: self.tooth(),
            addendum: self.addendum_rolling_diameter.unwrap_or(default),
            dedendum: self.dedendum_rolling_diameter.unwrap_or(default),
        }
    }

    /// Whether the teeth are a lantern gear's driver's (mitcad#2607).
    pub fn is_lantern_driver(&self) -> bool {
        self.tooth_form == ToothForm::Lantern
    }

    /// A lantern gear's pins' diameter, and its driver's (mitcad#2607):
    /// given, or half the circular pitch.
    pub fn pins_diameter(&self) -> f64 {
        self.pin_diameter
            .unwrap_or_else(|| lantern::default_pin_diameter(self.module))
    }

    /// A lantern gear's values (mitcad#2607): its pins are its `teeth`.
    pub fn lantern(&self) -> Lantern {
        Lantern {
            module: self.module,
            pins: self.teeth,
            pin_diameter: self.pins_diameter(),
        }
    }

    /// A lantern gear's discs' thickness (mitcad#2607): its `rim`, or a
    /// pin's diameter.
    pub fn disc_thickness(&self) -> f64 {
        self.rim.unwrap_or_else(|| self.pins_diameter())
    }

    /// A lantern gear's driver's values (mitcad#2607): the lantern's pins
    /// are its `mate_teeth`.
    pub fn driver(&self) -> Driver {
        Driver {
            module: self.module,
            teeth: self.teeth,
            pins: self.mate_teeth.unwrap_or(f64::NAN),
            pin_diameter: self.pins_diameter(),
            backlash: self.backlash.unwrap_or(0.0),
        }
    }

    /// A hypocycloid disc's values (mitcad#2607): its lobes are its
    /// `teeth`, its pins' diameter and eccentricity given or the defaults.
    pub fn disc(&self) -> Disc {
        Disc {
            module: self.module,
            lobes: self.teeth,
            pin_diameter: self.pins_diameter(),
            eccentricity: self
                .eccentricity
                .unwrap_or_else(|| hypocycloid::default_eccentricity(self.module)),
            backlash: self.backlash.unwrap_or(0.0),
        }
    }

    /// The wall outside the pins of a hypocycloid disc's pin ring of its
    /// own (mitcad#2607): its `rim`, or a pin's diameter.
    pub fn ring_wall(&self) -> f64 {
        self.rim.unwrap_or_else(|| self.pins_diameter())
    }

    /// A hypocycloid disc's output holes (mitcad#2607), none without
    /// `output_holes` (or with none); their circle and pins given or worked
    /// out.
    pub fn holes(&self) -> Option<Holes> {
        let count = self.output_holes.filter(|n| *n != 0.0)?;
        Some(hypocycloid::default_holes(
            &self.disc(),
            count,
            self.output_circle,
            self.output_pin_diameter,
        ))
    }

    /// The radius a bore and a hub must stay inside on a hypocycloid disc
    /// (mitcad#2607): inside its output holes, or a module inside its
    /// valleys.
    fn disc_inner(&self) -> f64 {
        let disc = self.disc();
        match self.holes() {
            Some(holes) => holes.inner_radius(disc.eccentricity),
            None => disc.root_radius() - self.module,
        }
    }

    /// An external gear's outline in its form, tooth 1 centred at `phase`.
    fn external_teeth(&self, phase: f64) -> Result<Vec<NamedSegment>, String> {
        if self.is_cycloid() {
            cycloid::external_outline(&self.cycloid(), phase)
        } else if self.is_lantern_driver() {
            lantern::driver_outline(&self.driver(), phase)
        } else {
            gear_profile::external_outline(&self.tooth(), phase)
        }
    }

    /// A ring gear's toothed loop in its form.
    fn internal_teeth(&self, phase: f64) -> Result<Vec<NamedSegment>, String> {
        if self.is_cycloid() {
            cycloid::internal_outline(&self.cycloid(), phase)
        } else {
            gear_profile::internal_outline(&self.tooth(), phase)
        }
    }

    /// A rack's outline in its form.
    fn rack_teeth(&self) -> Result<Vec<NamedSegment>, String> {
        if self.is_cycloid() {
            cycloid::rack_outline(&self.cycloid(), &self.rack())
        } else {
            gear_profile::rack_outline(&self.rack())
        }
    }

    /// The bore's diameter.
    pub fn bore_diameter(&self) -> Result<Option<f64>, String> {
        Ok(match &self.bore {
            None => None,
            Some(Bore::Plain { diameter }) => Some(*diameter),
            Some(Bore::Thread { thread }) => Some(thread.data()?.minor),
        })
    }

    /// The hub's diameter: given, or worked out from the bore and the
    /// roots (mitcad#656, [`hub_diameter`]).
    pub fn hub_diameter(&self) -> f64 {
        let given = self.hub.as_ref().and_then(|hub| hub.diameter);
        // A hypocycloid disc's within its output holes (mitcad#2607).
        let root = if self.kind == GearKind::HypocycloidDisc && self.holes().is_some() {
            self.disc_inner()
        } else {
            self.root_radius()
        };
        given.unwrap_or_else(|| hub_diameter(self.bore_diameter().ok().flatten(), 2.0 * root, None))
    }

    /// The teeth's root radius: a lantern gear's inside its pins, a
    /// lantern driver's below the pins (mitcad#2607).
    fn root_radius(&self) -> f64 {
        if self.kind == GearKind::Lantern {
            self.lantern().inner_radius()
        } else if self.kind == GearKind::HypocycloidDisc {
            self.disc().root_radius()
        } else if self.is_lantern_driver() {
            self.driver()
                .shape()
                .map_or(self.tooth().root_radius(), |s| s.root_radius)
        } else {
            self.tooth().root_radius()
        }
    }

    /// A seated gear without a bore gets the plain bore of its shaft of
    /// diameter `shaft`: the shaft's diameter and the bore clearance.
    pub fn seat_bore(&mut self, shaft: f64) {
        // A placement on a shaft too (mitcad#656); an axis of its own has no
        // diameter, and a ring or a rack no bore.
        let bored = self.kind.external()
            || matches!(
                self.kind,
                GearKind::Bevel | GearKind::Crown | GearKind::Lantern | GearKind::HypocycloidDisc
            )
            || self.kind.worm_pair();
        if (self.seat.is_some() || self.at.is_some())
            && self.bore.is_none()
            && shaft.is_finite()
            && bored
        {
            self.bore = Some(Bore::Plain {
                diameter: shaft + self.bore_clearance.unwrap_or(0.0),
            });
        }
    }

    /// Whether the bore is plain: given so, or a seat's.
    fn plain_bore(&self) -> bool {
        matches!(self.bore, Some(Bore::Plain { .. }))
            || ((self.seat.is_some() || self.at.as_ref().is_some_and(PlaceAt::on_shaft))
                && self.bore.is_none())
    }

    /// The radius a bore and a hub must stay inside: the roots less a
    /// module.
    fn inner_limit(&self) -> f64 {
        let tooth = self.tooth();
        match self.kind {
            GearKind::Bevel => {
                let (bevel, _, _) = self.bevel();
                // The toe's root circle, less a module.
                let toe = (bevel.cone_distance() - self.face_width) / bevel.cone_distance();
                toe * tooth.root_radius() - tooth.module
            }
            // The teeth's inner end, less a module (mitcad#2607).
            GearKind::Crown => {
                self.crown()
                    .limits()
                    .map_or(tooth.root_radius(), |l| l.inner)
                    - tooth.module
            }
            // Inside a hypocycloid disc's output holes (mitcad#2607).
            GearKind::HypocycloidDisc => self.disc_inner(),
            // Inside the pins, or the driver's roots, less a module
            // (mitcad#2607).
            _ => self.root_radius() - tooth.module,
        }
    }

    /// Checks the values as the kind needs them.
    pub fn check(&self) -> Result<(), String> {
        let kind = self.kind;
        let name = kind.name();
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(v)
            } else {
                Err(format!(
                    "the {name}'s {what} must be greater than zero, got {v}"
                ))
            }
        };
        positive(self.module, "module")?;
        positive(self.face_width, "face width")?;
        // A hypocycloid disc's teeth are its lobes (mitcad#2607).
        let disc = kind == GearKind::HypocycloidDisc;
        if (self.teeth - self.teeth.round()).abs() > 1.0e-9 {
            return Err(mitcad_model_base::internal::parameters::count_error(
                if disc {
                    format!(
                        "the hypocycloid disc's number of lobes must be whole, got {}",
                        self.teeth
                    )
                } else {
                    format!(
                        "the {name}'s number of teeth must be whole, got {}",
                        self.teeth
                    )
                },
                self.teeth,
            ));
        }
        let not = |present: bool, what: &str| {
            if present {
                Err(format!("a {name} has no {what}"))
            } else {
                Ok(())
            }
        };
        let helical = matches!(kind, GearKind::Helical | GearKind::Herringbone);
        match self.helix_angle {
            None if helical => return Err(format!("a {name} needs a helix angle")),
            Some(a) if helical && a <= 0.0 => {
                return Err(format!(
                    "a {name}'s helix angle must be greater than zero (left_handed turns it), got {a}"
                ));
            }
            Some(_)
                if matches!(
                    kind,
                    GearKind::Spur
                        | GearKind::Bevel
                        | GearKind::Crown
                        | GearKind::Lantern
                        | GearKind::HypocycloidDisc
                ) =>
            {
                return Err(format!("a {name} has no helix angle (a helical gear has)"));
            }
            Some(_) if kind.worm_pair() => {
                return Err(format!(
                    "a {name} has no helix angle: its lead angle gives its threads"
                ));
            }
            Some(a) if a < 0.0 => {
                return Err(format!(
                    "the helix angle must not be negative (left_handed turns it), got {a}"
                ));
            }
            _ => {}
        }
        not(
            self.left_handed && self.helix_angle.is_none_or(|a| a == 0.0) && !kind.worm_pair(),
            "hand without a helix angle",
        )?;
        // A worm and its wheel (mitcad#2607): a lead angle, no profile
        // shift; a worm's pair makes its wheel.
        match (kind.worm_pair(), self.lead_angle) {
            (true, None) => return Err(format!("a {name} needs a lead angle")),
            (false, Some(_)) => not(true, "lead angle (a worm has)")?,
            _ => {}
        }
        // A crown gear (mitcad#2607) has neither: its pinion is the basic
        // rack's.
        let crown = kind == GearKind::Crown;
        if (kind.worm_pair() || crown) && self.profile_shift.is_some_and(|x| x != 0.0) {
            return Err(format!("a {name} has no profile shift"));
        }
        let worm = kind == GearKind::Worm;
        not(
            !((worm || crown) && self.pair) && self.mate_face_width.is_some(),
            "mate face width (a worm or a crown gear making its mate has)",
        )?;
        not(self.gap.is_some() && kind != GearKind::Herringbone, "gap")?;
        if let Some(gap) = self.gap
            && !(gap >= 0.0 && gap < self.face_width)
        {
            return Err(format!(
                "the gap must be at least zero and less than the face width, got {gap}"
            ));
        }
        match (kind, self.rim) {
            (GearKind::Ring, None) => return Err("a ring gear needs a rim thickness".to_owned()),
            (GearKind::Crown, None) => {
                return Err("a crown gear needs a rim thickness below its teeth".to_owned());
            }
            (GearKind::Ring | GearKind::Crown, Some(rim)) => {
                positive(rim, "rim thickness")?;
            }
            // A lantern gear's discs (mitcad#2607).
            (GearKind::Lantern, Some(rim)) => {
                positive(rim, "discs' thickness")?;
            }
            (GearKind::Lantern, None) => {}
            // A hypocycloid disc's pin ring of its own (mitcad#2607).
            (GearKind::HypocycloidDisc, Some(rim)) if self.pair => {
                positive(rim, "pin ring's wall")?;
            }
            (GearKind::HypocycloidDisc, Some(_)) => {
                return Err(
                    "a hypocycloid disc takes a rim only for the pin ring its pair makes"
                        .to_owned(),
                );
            }
            (_, Some(_)) => not(true, "rim")?,
            _ => {}
        }
        match (kind, self.height) {
            (GearKind::Rack, None) => return Err("a rack needs a height".to_owned()),
            (GearKind::Rack, Some(_)) => {}
            (_, Some(_)) => not(true, "height")?,
            _ => {}
        }
        not(self.length.is_some() && kind != GearKind::Rack, "length")?;
        let bevel = kind == GearKind::Bevel;
        // A lantern gear's driver names the lantern's pins (mitcad#2607).
        let driver = self.is_lantern_driver();
        not(!bevel && self.shaft_angle.is_some(), "shaft angle")?;
        not(
            !bevel && !worm && !crown && !driver && self.mate_teeth.is_some(),
            "mate",
        )?;
        not(!bevel && !worm && !crown && !disc && self.pair, "pair")?;
        if crown && self.mate_teeth.is_none() {
            return Err("a crown gear needs its pinion's number of teeth".to_owned());
        }
        if worm && self.pair && self.mate_teeth.is_none() {
            return Err("a worm making its wheel needs the wheel's teeth".to_owned());
        }
        if worm && !self.pair && self.mate_teeth.is_some() {
            return Err("a worm takes the wheel's teeth only when it makes its wheel".to_owned());
        }
        if matches!(kind, GearKind::Ring | GearKind::Rack) {
            not(self.bore.is_some(), "bore")?;
            not(self.hub.is_some(), "hub")?;
        }
        // A hypocycloid disc's bore and hub are its own beside its pin ring
        // (mitcad#2607).
        if self.pair && !disc && (self.bore.is_some() || self.hub.is_some()) {
            return Err(format!(
                "a {name} making its mate takes no bore or hub (make the two one by one)"
            ));
        }
        if self.keyway && !self.plain_bore() {
            return Err("a keyway needs a plain bore".to_owned());
        }
        if let Some(seat) = &self.seat {
            seat.check_values()?;
        }
        if let Some(at) = &self.at {
            at.check_values()?;
        }
        if self.bore_clearance.is_some_and(|c| !c.is_finite()) {
            return Err(format!("the {name}'s bore clearance must be a number"));
        }
        // Cycloidal teeth (mitcad#2607): shaped by their rolling circles.
        let cycloidal = self.is_cycloid();
        if cycloidal {
            if disc {
                return Err("a hypocycloid disc has lobes: it takes no tooth form".to_owned());
            }
            if kind == GearKind::Bevel {
                return Err(
                    "a bevel gear has involute teeth: cycloidal teeth are for spur, helical, herringbone and ring gears and racks"
                        .to_owned(),
                );
            }
            if kind.worm_pair() || crown {
                return Err(format!(
                    "a {name} has involute teeth: cycloidal teeth are for spur, helical, herringbone and ring gears and racks"
                ));
            }
            if self.pressure_angle.is_some() {
                return Err(format!(
                    "a cycloid {name} has no pressure angle: its rolling circles shape its teeth"
                ));
            }
            if self.profile_shift.is_some_and(|x| x != 0.0) {
                return Err(format!("a cycloid {name} has no profile shift"));
            }
        } else if self.addendum_rolling_diameter.is_some()
            || self.dedendum_rolling_diameter.is_some()
        {
            return Err(format!(
                "a {name} without cycloidal teeth has no rolling circles (cycloidal teeth have)"
            ));
        }
        // A lantern gear and its driver (mitcad#2607): pins, and teeth
        // shaped by them.
        let lantern = kind == GearKind::Lantern;
        if lantern && self.tooth_form != ToothForm::Involute {
            return Err("a lantern gear has pins: it takes no tooth form".to_owned());
        }
        if driver && kind != GearKind::Spur {
            return Err(format!(
                "lantern teeth are for a spur gear that drives a lantern gear, not for a {name}"
            ));
        }
        if lantern || driver {
            let what = if lantern {
                "lantern gear"
            } else {
                "gear with lantern teeth"
            };
            if self.pressure_angle.is_some() {
                return Err(format!(
                    "a {what} has no pressure angle: the pins shape the teeth"
                ));
            }
            if self.profile_shift.is_some_and(|x| x != 0.0) {
                return Err(format!("a {what} has no profile shift"));
            }
        } else if self.pin_diameter.is_some() && !disc {
            return Err(format!(
                "a {name} has no pin diameter (a lantern gear, its driver and a hypocycloid disc have)"
            ));
        }
        // A hypocycloid disc (mitcad#2607): lobes shaped by its pins and
        // its eccentricity, output holes.
        if disc {
            if self.tooth_form != ToothForm::Involute {
                return Err("a hypocycloid disc has lobes: it takes no tooth form".to_owned());
            }
            if self.pressure_angle.is_some() {
                return Err(
                    "a hypocycloid disc has no pressure angle: its pins and its eccentricity shape its lobes"
                        .to_owned(),
                );
            }
            if self.profile_shift.is_some_and(|x| x != 0.0) {
                return Err("a hypocycloid disc has no profile shift".to_owned());
            }
            if self.output_holes.is_none_or(|n| n == 0.0)
                && (self.output_circle.is_some() || self.output_pin_diameter.is_some())
            {
                return Err(
                    "the output holes' circle and pins need the number of output holes".to_owned(),
                );
            }
        } else if self.eccentricity.is_some()
            || self.output_holes.is_some()
            || self.output_circle.is_some()
            || self.output_pin_diameter.is_some()
        {
            return Err(format!(
                "a {name} has no eccentricity or output holes (a hypocycloid disc has)"
            ));
        }
        if lantern && self.backlash.is_some_and(|b| b != 0.0) {
            return Err(
                "a lantern gear takes no backlash: the backlash of the gear driving it makes the play"
                    .to_owned(),
            );
        }
        if driver && self.mate_teeth.is_none() {
            return Err(
                "a gear with lantern teeth needs the number of pins of the lantern gear it drives"
                    .to_owned(),
            );
        }
        // The teeth.
        match kind {
            GearKind::Rack => {
                let rack = self.rack();
                rack.tooth.check_rack()?;
                rack.check()?;
                if cycloidal {
                    self.cycloid().check_rack()?;
                }
            }
            GearKind::Bevel => {
                let (bevel, mate, shaft) = self.bevel();
                if !(shaft > 0.0 && shaft < PI) {
                    return Err(format!(
                        "the shaft angle must be between 0 and 180 degrees, got {:.4} degrees",
                        shaft.to_degrees()
                    ));
                }
                if (mate - mate.round()).abs() > 1.0e-9 || mate < gear_profile::MIN_TEETH {
                    return Err(mitcad_model_base::internal::parameters::count_error(
                        format!(
                            "the mate's number of teeth must be whole and at least {}, got {mate}",
                            gear_profile::MIN_TEETH
                        ),
                        mate,
                    ));
                }
                bevel.check()?;
            }
            GearKind::Ring if cycloidal => self.cycloid().check_internal()?,
            GearKind::Worm => {
                self.worm().check()?;
                if self.pair {
                    let wheel = self.mate_teeth.unwrap_or(f64::NAN);
                    if (wheel - wheel.round()).abs() > 1.0e-9 || wheel < gear_profile::MIN_TEETH {
                        return Err(mitcad_model_base::internal::parameters::count_error(
                            format!(
                                "the wheel's number of teeth must be whole and at least {}, got {wheel}",
                                gear_profile::MIN_TEETH
                            ),
                            wheel,
                        ));
                    }
                    positive(self.mate_width(), "wheel's face width")?;
                    self.worm().wheel(wheel).check()?;
                }
            }
            GearKind::WormWheel => {
                // The lead angle within a worm's (its helix angle).
                let lead = self.worm().lead_angle.to_degrees();
                if !(1.0..=45.0).contains(&lead) {
                    return Err(format!(
                        "the worm wheel's lead angle must be between 1 and 45 degrees, got {lead:.4} degrees"
                    ));
                }
                self.tooth().check()?;
            }
            GearKind::Crown => {
                let pinion = self.mate_teeth.unwrap_or(f64::NAN);
                if (pinion - pinion.round()).abs() > 1.0e-9 || pinion < gear_profile::MIN_TEETH {
                    return Err(mitcad_model_base::internal::parameters::count_error(
                        format!(
                            "the pinion's number of teeth must be whole and at least {}, got {pinion}",
                            gear_profile::MIN_TEETH
                        ),
                        pinion,
                    ));
                }
                self.crown().check()?;
                if self.pair {
                    positive(self.paired_pinion().face_width, "pinion's face width")?;
                }
            }
            GearKind::Lantern => self.lantern().check()?,
            GearKind::HypocycloidDisc => {
                let disc = self.disc();
                disc.check()?;
                if let Some(holes) = self.holes() {
                    holes.check(&disc)?;
                }
                if self.pair {
                    disc.check_ring()?;
                }
            }
            _ if driver => {
                let pins = self.mate_teeth.unwrap_or(f64::NAN);
                if (pins - pins.round()).abs() > 1.0e-9 || pins < gear_profile::MIN_TEETH {
                    return Err(mitcad_model_base::internal::parameters::count_error(
                        format!(
                            "the lantern gear's number of pins must be whole and at least {}, got {pins}",
                            gear_profile::MIN_TEETH
                        ),
                        pins,
                    ));
                }
                self.driver().check()?;
            }
            _ if cycloidal => self.cycloid().check_external()?,
            _ => self.tooth().check()?,
        }
        // Bores and hubs.
        let limit = self.inner_limit();
        let bore = self.bore_diameter()?;
        if let Some(d) = bore {
            positive(d, "bore diameter")?;
            let mut reach = d / 2.0;
            if self.keyway {
                let (_, depth) = gear_profile::keyway(d).ok_or_else(|| {
                    format!("DIN 6885 has no keyway for a bore of {d} mm (6 to 230 mm)")
                })?;
                reach += depth;
            }
            if reach >= limit {
                // A hypocycloid disc's output holes (mitcad#2607).
                return Err(if disc && self.holes().is_some() {
                    format!(
                        "the bore reaches the output holes: it must stay within {:.4} mm of the axis",
                        limit
                    )
                } else {
                    format!(
                        "the bore reaches the teeth: it must stay within {:.4} mm of the axis",
                        limit
                    )
                });
            }
        }
        if let Some(hub) = &self.hub {
            let diameter = self.hub_diameter();
            positive(diameter, "hub diameter")?;
            positive(hub.length, "hub length")?;
            if bore.is_some_and(|d| d >= diameter) {
                return Err("the hub must be wider than the bore".to_owned());
            }
            // A hub on a hypocycloid disc leaves its output holes open
            // (mitcad#2607).
            if disc && self.holes().is_some() && diameter / 2.0 >= limit {
                return Err(format!(
                    "the hub covers the output holes: it must be less than {} mm across",
                    mm(2.0 * limit)
                ));
            }
        }
        Ok(())
    }
}

impl Tooth {
    /// A rack's teeth: any count from one, the values as a gear's.
    fn check_rack(&self) -> Result<(), String> {
        Tooth {
            teeth: self.teeth.max(gear_profile::MIN_TEETH),
            ..*self
        }
        .check()
    }
}

// ---------------------------------------------------------------------------
// Placement

/// Where a gear lies: its frame (origin on the axis where the teeth start,
/// or a rack's start on its reference line, x along it and y towards its
/// tips) and the angle of tooth 1 in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub frame: SketchFrame,
    pub phase: f64,
}

/// The values of two gears' mesh: the centre distance (a rack: from the
/// pinion's axis to the rack's reference line) and the radii a motion link
/// couples (the pitch radii; a rack's none).
pub fn mesh_values(new: &GearDef<f64>, mate: &GearDef<f64>) -> Result<(f64, f64, f64), String> {
    // A hypocycloid disc and its pin ring (mitcad#2607).
    if new.kind == GearKind::HypocycloidDisc || mate.kind == GearKind::HypocycloidDisc {
        return disc_mesh_values(new, mate);
    }
    // A lantern gear and its driver (mitcad#2607).
    if new.kind == GearKind::Lantern
        || mate.kind == GearKind::Lantern
        || new.is_lantern_driver()
        || mate.is_lantern_driver()
    {
        return lantern_mesh_values(new, mate);
    }
    // A worm and its wheel (mitcad#2607).
    if new.kind.worm_pair() || mate.kind.worm_pair() {
        return worm_mesh_values(new, mate);
    }
    // A crown gear and its pinion (mitcad#2607).
    if new.kind == GearKind::Crown || mate.kind == GearKind::Crown {
        return crown_mesh_values(new, mate);
    }
    let (a, b) = (new.tooth(), mate.tooth());
    // Cycloidal teeth mesh only with cycloidal teeth (mitcad#2607).
    let cycloidal = match (new.is_cycloid(), mate.is_cycloid()) {
        (true, true) => true,
        (false, false) => false,
        _ => {
            return Err(
                "a gear with cycloidal teeth meshes only with a gear with cycloidal teeth"
                    .to_owned(),
            );
        }
    };
    if (a.module - b.module).abs() > 1.0e-9 * a.module {
        return Err(format!(
            "gears of different modules do not mesh ({} and {} mm)",
            a.module, b.module
        ));
    }
    if !cycloidal && (a.pressure_angle - b.pressure_angle).abs() > 1.0e-9 {
        return Err("gears of different pressure angles do not mesh".to_owned());
    }
    if cycloidal {
        // The circle that rolls on both pitch circles traces both flanks.
        let (ca, cb) = (new.cycloid(), mate.cycloid());
        let same = |x: f64, y: f64| (x - y).abs() <= 1.0e-9 * x.abs().max(y.abs()).max(1.0);
        if !same(ca.addendum, cb.dedendum) || !same(ca.dedendum, cb.addendum) {
            return Err(format!(
                "cycloidal gears mesh when each one's addendum rolling circle is the other's dedendum rolling circle: this gear's circles are {} and {} mm across, its mate's {} and {} mm",
                mm(ca.addendum),
                mm(ca.dedendum),
                mm(cb.addendum),
                mm(cb.dedendum)
            ));
        }
    }
    if (a.helix_angle.abs() - b.helix_angle.abs()).abs() > 1.0e-9 {
        return Err("gears of different helix angles do not mesh".to_owned());
    }
    let opposite = a.helix_angle * b.helix_angle < 0.0;
    let same = (a.helix_angle - b.helix_angle).abs() <= 1.0e-9;
    use GearKind::*;
    let distance = match (new.kind, mate.kind) {
        (n, m) if n.external() && m.external() => {
            if a.helix_angle != 0.0 && !opposite {
                return Err("helical gears in an external mesh need opposite hands".to_owned());
            }
            if cycloidal {
                a.pitch_radius() + b.pitch_radius()
            } else {
                mesh_distance(&a, &b, false).1
            }
        }
        (Ring, m) if m.external() => {
            if !same {
                return Err("a ring gear and its pinion need the same hand".to_owned());
            }
            if cycloidal {
                cycloid_ring_distance(new, mate)?
            } else {
                mesh_distance(&b, &a, true).1
            }
        }
        (n, Ring) if n.external() => {
            if !same {
                return Err("a ring gear and its pinion need the same hand".to_owned());
            }
            if cycloidal {
                cycloid_ring_distance(mate, new)?
            } else {
                mesh_distance(&a, &b, true).1
            }
        }
        (Rack, m) if m.external() => {
            if !same {
                return Err("a rack and its pinion need the same hand".to_owned());
            }
            b.pitch_radius() + b.shift * b.module
        }
        (n, Rack) if n.external() => {
            if !same {
                return Err("a rack and its pinion need the same hand".to_owned());
            }
            a.pitch_radius() + a.shift * a.module
        }
        (Bevel, _) | (_, Bevel) => {
            return Err("a bevel gear meshes with its mate through its pair option".to_owned());
        }
        (n, m) => {
            return Err(format!("a {} does not mesh with a {}", n.name(), m.name()));
        }
    };
    Ok((distance, a.pitch_radius(), b.pitch_radius()))
}

/// The values of a lantern gear's mesh with its driver (mitcad#2607): the
/// centre distance r + R on parallel axes and the pitch radii. The driver's
/// teeth are made for the lantern's module, pins and pin diameter; it is no
/// wider than the pins are long between the discs, and its tips stay clear
/// of the lantern's bore.
fn lantern_mesh_values(new: &GearDef<f64>, mate: &GearDef<f64>) -> Result<(f64, f64, f64), String> {
    use GearKind::*;
    let (lantern, driver) = match (new.kind, mate.kind) {
        (Lantern, Lantern) => {
            return Err(
                "two lantern gears do not mesh: a lantern gear meshes with a spur gear with lantern teeth"
                    .to_owned(),
            );
        }
        (Lantern, _) if mate.is_lantern_driver() => (new, mate),
        (_, Lantern) if new.is_lantern_driver() => (mate, new),
        (Lantern, _) | (_, Lantern) => {
            return Err(
                "a lantern gear meshes only with a spur gear with lantern teeth".to_owned(),
            );
        }
        _ => return Err("a gear with lantern teeth meshes only with a lantern gear".to_owned()),
    };
    if (lantern.module - driver.module).abs() > 1.0e-9 * lantern.module {
        return Err(format!(
            "a lantern gear and its driver of different modules do not mesh ({} and {} mm)",
            mm(lantern.module),
            mm(driver.module)
        ));
    }
    let pins = driver.mate_teeth.unwrap_or(f64::NAN).round();
    if (pins - lantern.teeth.round()).abs() > 0.5 {
        return Err(format!(
            "the driver's teeth are made for a lantern gear of {pins} pins, the lantern gear has {}",
            lantern.teeth.round()
        ));
    }
    let (made, has) = (driver.pins_diameter(), lantern.pins_diameter());
    if (made - has).abs() > 1.0e-9 * has.max(1.0) {
        return Err(format!(
            "the driver's teeth are made for pins of {} mm, the lantern gear's pins are {} mm across",
            mm(made),
            mm(has)
        ));
    }
    if driver.face_width > lantern.face_width + 1.0e-9 {
        return Err(format!(
            "the driver must be no wider than the lantern gear's pins are long between its discs ({} mm), got {} mm",
            mm(lantern.face_width),
            mm(driver.face_width)
        ));
    }
    let (r, big) = (
        driver.tooth().pitch_radius(),
        lantern.tooth().pitch_radius(),
    );
    if let (Ok(Some(bore)), Ok(shape)) = (lantern.bore_diameter(), driver.driver().shape()) {
        // How near the driver's tips come to the lantern's axis, and how
        // far out the shaft and its key reach.
        let reach = r + big - shape.tip_radius;
        let key = if lantern.keyway {
            gear_profile::keyway(bore).map_or(0.0, |(_, depth)| depth)
        } else {
            0.0
        };
        if bore / 2.0 + key >= reach {
            let most = mm(2.0 * (reach - key));
            return Err(if key > 0.0 {
                format!(
                    "the driver's tips reach into the key of the lantern gear's bore: with its keyway the bore must be less than {most} mm across, got {} mm",
                    mm(bore)
                )
            } else {
                format!(
                    "the driver's tips reach into the lantern gear's bore: the bore must be less than {most} mm across, got {} mm",
                    mm(bore)
                )
            });
        }
    }
    let (ra, rb) = (new.tooth().pitch_radius(), mate.tooth().pitch_radius());
    Ok((r + big, ra, rb))
}

/// The values of a hypocycloid disc's mesh with the lantern gear that is
/// its pin ring (mitcad#2607): the eccentricity between their axes, and
/// the radii of the circles that roll on each other (e z and e N, as an
/// internal pair's pitch circles). The lantern gear has the disc's module,
/// its lobes and one more as pins, their diameter, and room between its
/// discs for the disc's face width.
fn disc_mesh_values(new: &GearDef<f64>, mate: &GearDef<f64>) -> Result<(f64, f64, f64), String> {
    use GearKind::*;
    let (disc, ring) = match (new.kind, mate.kind) {
        (HypocycloidDisc, HypocycloidDisc) => {
            return Err(
                "two hypocycloid discs do not mesh: a hypocycloid disc rolls in a lantern gear's pins"
                    .to_owned(),
            );
        }
        (HypocycloidDisc, Lantern) => (new, mate),
        (Lantern, HypocycloidDisc) => (mate, new),
        _ => {
            return Err(
                "a hypocycloid disc meshes only with a lantern gear, the ring of pins it rolls in"
                    .to_owned(),
            );
        }
    };
    if disc.pair {
        return Err(
            "the hypocycloid disc makes a pin ring of its own: a lantern gear meshes with a disc without its pair"
                .to_owned(),
        );
    }
    let d = disc.disc();
    if (ring.module - disc.module).abs() > 1.0e-9 * disc.module {
        return Err(format!(
            "a hypocycloid disc and a lantern gear of different modules do not mesh ({} and {} mm)",
            mm(disc.module),
            mm(ring.module)
        ));
    }
    let pins = ring.teeth.round();
    if (pins - d.pins()).abs() > 0.5 {
        return Err(format!(
            "a hypocycloid disc of {} lobes rolls in {} pins, the lantern gear has {pins}",
            d.lobes.round(),
            d.pins()
        ));
    }
    let (made, has) = (d.pin_diameter, ring.pins_diameter());
    if (made - has).abs() > 1.0e-9 * has.max(1.0) {
        return Err(format!(
            "the disc's lobes are made for pins of {} mm, the lantern gear's pins are {} mm across",
            mm(made),
            mm(has)
        ));
    }
    if disc.face_width > ring.face_width + 1.0e-9 {
        return Err(format!(
            "the disc must be no wider than the lantern gear's pins are long between its discs ({} mm), got {} mm",
            mm(ring.face_width),
            mm(disc.face_width)
        ));
    }
    let e = d.eccentricity;
    let radius = |g: &GearDef<f64>| e * g.teeth.round();
    Ok((e, radius(new), radius(mate)))
}

/// Where a hypocycloid disc meshing its pin ring (a lantern gear) lies
/// (mitcad#2607): the eccentricity from the ring's centre in the direction
/// `theta` (from the ring's plane's x axis), in the ring's plane, turned so
/// that its lobes lie between the pins.
fn disc_by_ring(disc: &GearDef<f64>, at: Placement, theta: f64) -> Placement {
    let f = at.frame;
    let d = disc.disc();
    let u = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    Placement {
        frame: SketchFrame {
            origin: add_scaled(f.origin, u, d.eccentricity),
            ..f
        },
        phase: hypocycloid::disc_phase(&d, at.phase, theta),
    }
}

/// Where the lantern gear that is a hypocycloid disc's pin ring lies
/// (mitcad#2607): the eccentricity from the disc's centre in the direction
/// `theta` (from the disc's plane's x axis), turned so that the disc's
/// lobes lie between its pins.
fn ring_by_disc(disc: &GearDef<f64>, at: Placement, theta: f64) -> Placement {
    let f = at.frame;
    let d = disc.disc();
    let u = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    // The crank: from the ring's centre to the disc's.
    Placement {
        frame: SketchFrame {
            origin: add_scaled(f.origin, u, d.eccentricity),
            ..f
        },
        phase: hypocycloid::pins_phase(&d, at.phase, theta + PI),
    }
}

/// The values of a worm's mesh with its wheel (mitcad#2607): the centre
/// distance r1 + r2 at 90 degrees and the pitch radii. They share the
/// (axial) module, the pressure angle, the lead angle and the hand.
fn worm_mesh_values(new: &GearDef<f64>, mate: &GearDef<f64>) -> Result<(f64, f64, f64), String> {
    use GearKind::*;
    let (worm, wheel) = match (new.kind, mate.kind) {
        (Worm, WormWheel) => (new, mate),
        (WormWheel, Worm) => (mate, new),
        (Worm, _) | (_, Worm) => {
            return Err("a worm meshes only with a worm wheel".to_owned());
        }
        _ => return Err("a worm wheel meshes only with a worm".to_owned()),
    };
    if (worm.module - wheel.module).abs() > 1.0e-9 * worm.module {
        return Err(format!(
            "a worm and a wheel of different modules do not mesh ({} and {} mm)",
            mm(worm.module),
            mm(wheel.module)
        ));
    }
    let (w, v) = (worm.worm(), wheel.worm());
    if (w.pressure_angle - v.pressure_angle).abs() > 1.0e-9 {
        return Err("a worm and a wheel of different pressure angles do not mesh".to_owned());
    }
    if (w.lead_angle - v.lead_angle).abs() > 1.0e-9 {
        return Err(format!(
            "the wheel's lead angle must be the worm's ({:.4} degrees), got {:.4} degrees",
            w.lead_angle.to_degrees(),
            v.lead_angle.to_degrees()
        ));
    }
    if w.left_handed != v.left_handed {
        return Err("a worm and its wheel need the same hand".to_owned());
    }
    let (ra, rb) = (new.tooth().pitch_radius(), mate.tooth().pitch_radius());
    Ok((ra + rb, ra, rb))
}

/// The values of a crown gear's mesh with its pinion (mitcad#2607): the
/// pinion's axis crosses the crown's in its pitch plane, the "distance"
/// is the pinion's axis's height above the crown's pitch plane (its pitch
/// radius), and the pitch radii. The pinion is a straight spur gear of the
/// crown's module, pressure angle and pinion teeth, without profile shift
/// or cycloidal teeth.
fn crown_mesh_values(new: &GearDef<f64>, mate: &GearDef<f64>) -> Result<(f64, f64, f64), String> {
    use GearKind::*;
    let (crown, pinion) = match (new.kind, mate.kind) {
        (Crown, Spur) => (new, mate),
        (Spur, Crown) => (mate, new),
        (Crown, _) | (_, Crown) => {
            return Err("a crown gear meshes only with a spur gear".to_owned());
        }
        _ => unreachable!("one of the two is a crown gear"),
    };
    if pinion.is_cycloid() {
        return Err("a crown gear meshes with a spur gear with involute teeth".to_owned());
    }
    if (crown.module - pinion.module).abs() > 1.0e-9 * crown.module {
        return Err(format!(
            "a crown gear and a spur gear of different modules do not mesh ({} and {} mm)",
            mm(crown.module),
            mm(pinion.module)
        ));
    }
    let (c, p) = (crown.crown(), pinion.tooth());
    if (c.pressure_angle - p.pressure_angle).abs() > 1.0e-9 {
        return Err(
            "a crown gear and a spur gear of different pressure angles do not mesh".to_owned(),
        );
    }
    if p.shift != 0.0 {
        return Err("a crown gear's pinion has no profile shift".to_owned());
    }
    if (c.pinion_teeth.round() - p.teeth.round()).abs() > 0.5 {
        return Err(format!(
            "the crown gear is made for a pinion of {} teeth, the spur gear has {}",
            c.pinion_teeth.round(),
            p.teeth.round()
        ));
    }
    let (ra, rb) = (new.tooth().pitch_radius(), mate.tooth().pitch_radius());
    Ok((p.pitch_radius(), ra, rb))
}

/// Where a spur pinion meshing a crown gear lies (mitcad#2607): its axis
/// along the crown's radius in the direction `theta` (from the crown's
/// plane's x axis), its pitch radius above the crown's pitch plane, its
/// face centred on the crown's teeth; its frame's x axis towards the
/// crown's back. It is turned so that a space of its own lies over the
/// crown's tooth the crown's turn has brought there.
fn pinion_by_crown(
    pinion: &GearDef<f64>,
    crown: &GearDef<f64>,
    at: Placement,
    theta: f64,
) -> Result<Placement, String> {
    let f = at.frame;
    let n = f.normal();
    let e = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    let c = crown.crown();
    let limits = c.limits()?;
    let middle = (limits.inner + limits.outer) / 2.0;
    let r1 = pinion.tooth().pitch_radius();
    let height = crown_pitch_height(crown) + r1;
    let origin = add_scaled(
        add_scaled(f.origin, n, height),
        e,
        middle - pinion.face_width / 2.0,
    );
    // The crown's tooth 1 at `at.phase`: turned by delta from a tooth on
    // the radius `theta`, the pinion by delta z2 / z1 from a space
    // straight down.
    let (z1, z2) = (pinion.teeth.round(), crown.teeth.round());
    let delta = at.phase - theta;
    Ok(Placement {
        frame: SketchFrame {
            origin,
            x_axis: n.map(|v| -v),
            y_axis: cross(n, e),
        },
        phase: PI / z1 + delta * z2 / z1,
    })
}

/// Where a crown gear meshing a spur pinion lies (mitcad#2607): its pitch
/// plane the pinion's pitch radius from the pinion's axis in the direction
/// `theta` about it (from the pinion's plane's x axis), its axis crossing
/// the pinion's where the crown's teeth's middle lies under the middle of
/// the pinion's face; its frame's x axis along the pinion's axis. It is
/// turned so that its tooth lies in the pinion's space there.
fn crown_by_pinion(
    crown: &GearDef<f64>,
    pinion: &GearDef<f64>,
    at: Placement,
    theta: f64,
) -> Result<Placement, String> {
    let f = at.frame;
    let a = f.normal();
    let d = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    let c = crown.crown();
    let limits = c.limits()?;
    let middle = (limits.inner + limits.outer) / 2.0;
    let r1 = pinion.tooth().pitch_radius();
    let height = crown_pitch_height(crown) + r1;
    let origin = add_scaled(
        add_scaled(f.origin, a, pinion.face_width / 2.0 - middle),
        d,
        height,
    );
    let n = d.map(|v| -v);
    let (z1, z2) = (pinion.teeth.round(), crown.teeth.round());
    Ok(Placement {
        frame: SketchFrame {
            origin,
            x_axis: a,
            y_axis: cross(n, a),
        },
        phase: (at.phase - theta - PI / z1) * z1 / z2,
    })
}

/// The height of a crown gear's pitch plane above its back: its rim and
/// its teeth's dedendum.
fn crown_pitch_height(crown: &GearDef<f64>) -> f64 {
    crown.rim.unwrap_or(0.0) - crown.crown().root_height()
}

/// The centre distance of a cycloidal pinion in a cycloidal ring gear
/// (mitcad#2607): the pitch radii's difference, which must leave room for
/// both rolling circles (their diameters together at most the pitch
/// diameters' difference), or the pinion's tips foul the ring's.
fn cycloid_ring_distance(ring: &GearDef<f64>, pinion: &GearDef<f64>) -> Result<f64, String> {
    let apart = ring.tooth().pitch_radius() - pinion.tooth().pitch_radius();
    let circles = pinion.cycloid();
    let need = circles.addendum + circles.dedendum;
    if 2.0 * apart < need - 1.0e-9 {
        return Err(format!(
            "a cycloidal ring gear's pitch diameter must be larger than its pinion's by at least the two rolling circles' diameters together ({} mm), got {} mm",
            mm(need),
            mm(2.0 * apart)
        ));
    }
    Ok(apart)
}

/// The gear's placement: its plane, or its mate's mesh.
pub(crate) fn placement<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &GearDef,
    depth: usize,
) -> Result<(GearDef<f64>, Placement), String> {
    let mut values = Vec::new();
    for id in def.params_list() {
        values.push((id, ctx.param(id)?));
    }
    let value = |id: ParamId| {
        values
            .iter()
            .find(|(p, _)| *p == id)
            .map_or(f64::NAN, |(_, v)| *v)
    };
    let mut gear = evaluated(def, &value);
    // Placed by picked geometry (mitcad#656): on a shaft its bore follows
    // the shaft; a mesh only turns it to engage.
    if let Some(at) = gear.at.clone() {
        let placed = ctx.place(&at)?;
        if let Some(seat) = placed.round() {
            gear.seat_bore(seat.diameter);
        }
        let frame = placed.frame;
        let phase = match gear.mesh_with.clone() {
            None => gear.angle.unwrap_or(0.0),
            Some(mesh) => {
                if depth > 64 {
                    return Err("the gears mesh with each other in a circle".to_owned());
                }
                let (mate, at) = mate_placement(ctx, mesh.gear, depth)?;
                mesh_phase(ctx, &gear, &mate, at, &frame)?
            }
        };
        return Ok((gear, Placement { frame, phase }));
    }
    let Some(mesh) = gear.mesh_with.clone() else {
        // On a shaft (mitcad#578): its bore follows the shaft.
        if let Some(seat) = gear.seat.clone() {
            let seat = ctx.seat(&seat).map_err(|e| format!("seat: {e}"))?;
            gear.seat_bore(seat.diameter);
            let phase = gear.angle.unwrap_or(0.0);
            let frame = seat.sketch_frame();
            return Ok((gear, Placement { frame, phase }));
        }
        let plane = def
            .plane
            .as_ref()
            .ok_or("a gear needs a plane, a shaft, or a gear to mesh with")?;
        let plane = ctx.plane(plane)?.frame();
        let turn = gear.angle.unwrap_or(0.0);
        let frame = SketchFrame {
            origin: plane.point(gear.center),
            ..plane
        };
        return Ok((
            gear,
            if def.kind == GearKind::Rack {
                // A rack turns about its start.
                let (s, c) = turn.sin_cos();
                Placement {
                    frame: SketchFrame {
                        origin: frame.origin,
                        x_axis: combine(frame.x_axis, c, frame.y_axis, s),
                        y_axis: combine(frame.x_axis, -s, frame.y_axis, c),
                    },
                    phase: 0.0,
                }
            } else {
                Placement { frame, phase: turn }
            },
        ));
    };
    if depth > 64 {
        return Err("the gears mesh with each other in a circle".to_owned());
    }
    let (mate, at) = mate_placement(ctx, mesh.gear, depth)?;
    let (distance, _, _) = mesh_values(&gear, &mate)?;
    // A picked direction (mitcad#656), or the angle.
    let theta = match &mesh.toward {
        Some(toward) => toward_angle(ctx, toward, &at.frame)?,
        None => mesh.angle.unwrap_or(0.0),
    };
    let frame = at.frame;
    let (s, c) = theta.sin_cos();
    let u = combine(frame.x_axis, c, frame.y_axis, s);
    let (new_teeth, mate_teeth) = (gear.teeth.round(), mate.teeth.round());
    // Where the pitch point lies from a gear's centre, as a fraction of its
    // pitch from tooth 1's middle (both counter-clockwise about the
    // normal).
    let fraction = |angle: f64, phase: f64, teeth: f64| (angle - phase) * teeth / TAU;
    use GearKind::*;
    // A worm and its wheel at 90 degrees (mitcad#2607).
    if gear.kind.worm_pair() {
        let placed = if gear.kind == Worm {
            worm_by_wheel(&gear, &mate, at, theta)
        } else {
            wheel_by_worm(&gear, &mate, at, theta)
        };
        return Ok((gear, placed));
    }
    // A crown gear and its pinion at 90 degrees (mitcad#2607).
    if gear.kind == Crown {
        let placed = crown_by_pinion(&gear, &mate, at, theta)?;
        return Ok((gear, placed));
    }
    if mate.kind == Crown {
        let placed = pinion_by_crown(&gear, &mate, at, theta)?;
        return Ok((gear, placed));
    }
    // A hypocycloid disc and its pin ring, a lantern gear, the eccentricity
    // apart (mitcad#2607).
    if gear.kind == HypocycloidDisc {
        let placed = disc_by_ring(&gear, at, theta);
        return Ok((gear, placed));
    }
    if mate.kind == HypocycloidDisc {
        return Ok((gear, ring_by_disc(&mate, at, theta)));
    }
    let placed = match (gear.kind, mate.kind) {
        (Rack, _) => {
            // The rack along the mate's tangent, its tips towards it.
            let tooth = mate.tooth();
            let rack = gear.rack();
            let p = rack.tooth.pitch();
            let f = fraction(theta, at.phase, mate_teeth);
            let middle = rack.pitch_length() / 2.0;
            let s = p * (f + (middle / p - f).round());
            let d = combine(frame.x_axis, -theta.sin(), frame.y_axis, theta.cos());
            let datum = add_scaled(
                frame.origin,
                u,
                tooth.pitch_radius() + tooth.shift * tooth.module,
            );
            Placement {
                frame: SketchFrame {
                    origin: add_scaled(datum, d, -s),
                    x_axis: d,
                    y_axis: u.map(|v| -v),
                },
                phase: 0.0,
            }
        }
        (_, Rack) => {
            // Along the rack from its teeth's middle, on its tips' side.
            let rack = mate.rack();
            let p = rack.tooth.pitch();
            let x = rack.pitch_length() / 2.0 + mesh.position.unwrap_or(0.0);
            let tooth = gear.tooth();
            let origin = add_scaled(
                add_scaled(frame.origin, frame.x_axis, x),
                frame.y_axis,
                tooth.pitch_radius() + tooth.shift * tooth.module,
            );
            let f = x / p;
            Placement {
                frame: SketchFrame { origin, ..frame },
                phase: -PI / 2.0 - f * TAU / new_teeth,
            }
        }
        (Ring, _) => {
            let f = fraction(theta + PI, at.phase, mate_teeth) - 0.5;
            Placement {
                frame: SketchFrame {
                    origin: add_scaled(frame.origin, u, distance),
                    ..frame
                },
                phase: theta + PI - f * TAU / new_teeth,
            }
        }
        (_, Ring) => {
            let f = fraction(theta, at.phase, mate_teeth) + 0.5;
            Placement {
                frame: SketchFrame {
                    origin: add_scaled(frame.origin, u, distance),
                    ..frame
                },
                phase: theta - f * TAU / new_teeth,
            }
        }
        _ => {
            let f = fraction(theta, at.phase, mate_teeth);
            Placement {
                frame: SketchFrame {
                    origin: add_scaled(frame.origin, u, distance),
                    ..frame
                },
                phase: theta + PI - (0.5 - f) * TAU / new_teeth,
            }
        }
    };
    Ok((gear, placed))
}

/// The sign of a worm pair's hand: 1 right-handed, -1 left-handed.
fn hand_of(worm: &Worm) -> f64 {
    if worm.left_handed { -1.0 } else { 1.0 }
}

/// Where a worm meshing a wheel lies (mitcad#2607): its axis square to the
/// wheel's in the wheel's middle plane, the centre distance from the
/// wheel's axis in the direction `theta` (from the wheel's plane's x axis),
/// its length's middle there; its frame's x axis towards the wheel's axis.
/// It is turned so that the wheel's tooth on the line of centres lies in a
/// space between its threads: in the wheel's middle plane the worm's axial
/// section is the rack the wheel's teeth roll on.
fn worm_by_wheel(
    worm: &GearDef<f64>,
    wheel: &GearDef<f64>,
    at: Placement,
    theta: f64,
) -> Placement {
    let f = at.frame;
    let n = f.normal();
    let u = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    let axis = cross(n, u);
    let w = worm.worm();
    let (r1, r2) = (w.pitch_radius(), wheel.tooth().pitch_radius());
    let length = worm.face_width;
    let middle = wheel.face_width / 2.0;
    let centre = add_scaled(add_scaled(f.origin, u, r1 + r2), n, middle);
    let origin = add_scaled(centre, axis, -length / 2.0);
    // The wheel's tooth nearest the line of centres in its middle plane
    // lies `e` before it, at -e r2 along the worm's axis from its middle; a
    // thread's middle half an axial pitch from there.
    let e = theta - at.phase - helix_steps(wheel, middle).twist;
    let crest = -e * r2 + w.axial_pitch() / 2.0;
    // Thread 1 at `phase` in the start section turns by hand 2 pi s / lead
    // along the axis: its middle faces the wheel at s = length / 2 + crest.
    let phase = -hand_of(&w) * TAU * (crest + length / 2.0) / w.lead();
    Placement {
        frame: SketchFrame {
            origin,
            x_axis: u.map(|v| -v),
            y_axis: n,
        },
        phase,
    }
}

/// Where a worm wheel meshing a worm lies (mitcad#2607): in the direction
/// `theta` from the worm's axis (from its plane's x axis) at the centre
/// distance from the worm's length's middle, its axis square to the
/// worm's, its middle plane through the worm's axis; its frame's x axis
/// towards the worm. It is turned so that its tooth lies in the space
/// between the worm's threads on the line of centres.
fn wheel_by_worm(
    wheel: &GearDef<f64>,
    worm: &GearDef<f64>,
    at: Placement,
    theta: f64,
) -> Placement {
    let f = at.frame;
    let axis = f.normal();
    let towards = combine(f.x_axis, theta.cos(), f.y_axis, theta.sin());
    let w = worm.worm();
    let (r1, r2) = (w.pitch_radius(), wheel.tooth().pitch_radius());
    let length = worm.face_width;
    let middle = wheel.face_width / 2.0;
    let n = cross(axis, towards);
    let centre = add_scaled(add_scaled(f.origin, axis, length / 2.0), towards, r1 + r2);
    let origin = add_scaled(centre, n, -middle);
    let x_axis = towards.map(|v| -v);
    let y_axis = cross(n, x_axis);
    // A thread's middle faces the wheel at `crest` along the axis from the
    // worm's length's middle; the wheel's tooth half an axial pitch from
    // there, which its turn about its axis carries along the worm's axis.
    let crest = -length / 2.0 - hand_of(&w) * w.lead() * (at.phase - theta) / TAU;
    let alpha = (crest + w.axial_pitch() / 2.0) / r2;
    Placement {
        frame: SketchFrame {
            origin,
            x_axis,
            y_axis,
        },
        phase: alpha - helix_steps(wheel, middle).twist,
    }
}

/// The gear `uid` meshes with: its values and its placement (its read
/// recorded for the recompute cache).
fn mate_placement<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    depth: usize,
) -> Result<(GearDef<f64>, Placement), String> {
    let entry = ctx
        .env
        .features
        .iter()
        .find(|f| f.uid == uid)
        .cloned()
        .ok_or_else(|| format!("feature {uid} does not exist"))?;
    let FeatureDef::Gear(mate_def) = &entry.def else {
        return Err(format!("{} is not a gear", entry.name));
    };
    if entry.component != ctx.component() {
        return Err(format!(
            "{} is in another component: a gear meshes with a gear feature of its own component",
            entry.name
        ));
    }
    let version = ctx
        .env
        .history
        .iter()
        .find(|r| r.uid == uid)
        .and_then(|r| r.output.as_ref())
        .map(|o| o.version);
    ctx.reads.push(Read::Output(uid, version));
    placement(ctx, mate_def, depth + 1)
}

/// A length for a message: at most four decimals, no trailing zeros.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The turn of a gear placed on its own axis (mitcad#656) that engages its
/// mate's teeth: the direction between the axes takes the place of
/// `mesh_with.angle`, worked out in the mate's frame as a mesh placed by
/// its mate is, then given in the gear's own frame. The axes must be
/// parallel; a distance other than the mesh's warns.
fn mesh_phase<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    gear: &GearDef<f64>,
    mate: &GearDef<f64>,
    at: Placement,
    frame: &SketchFrame,
) -> Result<f64, String> {
    use GearKind::*;
    if gear.kind == Rack || mate.kind == Rack {
        return Err(
            "a gear on its own axis does not mesh with a rack: place it by mesh_with's position"
                .to_owned(),
        );
    }
    // A worm and its wheel (mitcad#2607): their axes cross.
    if gear.kind.worm_pair() || mate.kind.worm_pair() {
        return Err(
            "a worm and its wheel are placed by their mesh alone, or made together with the worm: leave out the placement"
                .to_owned(),
        );
    }
    // A hypocycloid disc and its pin ring (mitcad#2607): their axes lie the
    // eccentricity apart, the disc's turned by where its centre lies.
    if gear.kind == HypocycloidDisc || mate.kind == HypocycloidDisc {
        return Err(
            "a hypocycloid disc and the lantern gear it rolls in are placed by their mesh alone: leave out the placement"
                .to_owned(),
        );
    }
    // A crown gear and its pinion (mitcad#2607): their axes cross.
    if gear.kind == Crown || mate.kind == Crown {
        return Err(
            "a crown gear and its pinion are placed by their mesh alone, or made together with the crown gear: leave out the placement"
                .to_owned(),
        );
    }
    let (distance, _, _) = mesh_values(gear, mate)?;
    let m = at.frame;
    let n = m.normal();
    if norm(cross(n, frame.normal())) > 1.0e-6 {
        return Err("the gear's axis is not parallel to its mate's".to_owned());
    }
    let d = sub(frame.origin, m.origin);
    let across = sub(d, scale(n, dot(d, n)));
    let apart = norm(across);
    if apart < 1.0e-9 {
        return Err("the gear's axis is its mate's: they cannot mesh".to_owned());
    }
    if (apart - distance).abs() > 1.0e-3 {
        ctx.warn(format!(
            "the axes are {} mm apart, the mesh needs {} mm",
            mm(apart),
            mm(distance)
        ));
    }
    // Each gear is built from its placement along its own axis: on axes
    // that point opposite ways they grow apart (mitcad#749).
    if dot(n, frame.normal()) < 0.0 {
        ctx.warn(
            "the gear's axis points the opposite way from its mate's: the gears are built from their placements in opposite directions; flip one so that both point the same way",
        );
    }
    // A lantern gear's driver between its discs (mitcad#2607): its face
    // within the pins' length from the lantern's plane.
    if gear.kind == Lantern || mate.kind == Lantern {
        let along = dot(sub(frame.origin, m.origin), n);
        let (start, width, length) = if gear.kind == Lantern {
            (-along, mate.face_width, gear.face_width)
        } else {
            (along, gear.face_width, mate.face_width)
        };
        if start < -1.0e-6 || start + width > length + 1.0e-6 {
            ctx.warn(
                "the driver does not lie between the lantern gear's discs along their axes: its teeth run into a disc",
            );
        }
    }
    let theta = dot(across, m.y_axis).atan2(dot(across, m.x_axis));
    let (new_teeth, mate_teeth) = (gear.teeth.round(), mate.teeth.round());
    let fraction = |angle: f64, phase: f64, teeth: f64| (angle - phase) * teeth / TAU;
    let phase = match (gear.kind, mate.kind) {
        (Ring, _) => {
            let f = fraction(theta + PI, at.phase, mate_teeth) - 0.5;
            theta + PI - f * TAU / new_teeth
        }
        (_, Ring) => {
            let f = fraction(theta, at.phase, mate_teeth) + 0.5;
            theta - f * TAU / new_teeth
        }
        _ => {
            let f = fraction(theta, at.phase, mate_teeth);
            theta + PI - (0.5 - f) * TAU / new_teeth
        }
    };
    // From the mate's frame into the gear's own.
    let v = add(scale(m.x_axis, phase.cos()), scale(m.y_axis, phase.sin()));
    Ok(dot(v, frame.y_axis).atan2(dot(v, frame.x_axis)))
}

/// The direction (from the plane's x axis) from the frame's origin towards
/// a picked point, or towards where a picked axis meets the frame's plane
/// (`mesh_with.toward`, mitcad#656).
fn toward_angle<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    toward: &GeomRef,
    frame: &SketchFrame,
) -> Result<f64, String> {
    let n = frame.normal();
    let point = match ctx.point(toward) {
        Ok(point) => point,
        Err(_) => {
            let axis = ctx
                .axis(toward)
                .map_err(|e| format!("mesh_with.toward: {e}"))?;
            let along = dot(axis.direction, n);
            if along.abs() < 1.0e-9 {
                axis.origin
            } else {
                add(
                    axis.origin,
                    scale(
                        axis.direction,
                        dot(sub(frame.origin, axis.origin), n) / along,
                    ),
                )
            }
        }
    };
    let d = sub(point, frame.origin);
    let across = sub(d, scale(n, dot(d, n)));
    if norm(across) < 1.0e-9 {
        return Err(
            "mesh_with.toward lies on the gear's axis: pick a point or an axis beside it"
                .to_owned(),
        );
    }
    Ok(dot(across, frame.y_axis).atan2(dot(across, frame.x_axis)))
}

/// What `mesh_with.toward` may be: a point, or an axis (mitcad#656).
fn check_toward(toward: &GeomRef, ctx: &CheckContext<'_>) -> Result<(), String> {
    let result = match toward {
        GeomRef::Vertex { .. } | GeomRef::SketchPoint { .. } | GeomRef::FixedPoint(_) => {
            toward.check(ctx, Want::Point)
        }
        GeomRef::Origin(_) | GeomRef::Datum(_) | GeomRef::Mount { .. } => toward
            .check(ctx, Want::Point)
            .or_else(|_| toward.check(ctx, Want::Axis)),
        _ => toward.check(ctx, Want::Axis),
    };
    result.map_err(|e| format!("mesh_with.toward: {e}"))
}

impl GearDef {
    fn params_list(&self) -> Vec<ParamId> {
        let mut ids = Vec::new();
        let _ = self.map_params(&mut |_, id: &ParamId| {
            ids.push(*id);
            Ok::<_, ()>(())
        });
        ids
    }
}

// ---------------------------------------------------------------------------
// Bodies

/// The steps of a gear's teeth along its axis: the twist of a helical
/// gear (right-handed for a positive helix angle), the shift of a helical
/// rack.
fn helix_steps(gear: &GearDef<f64>, length: f64) -> GearStep {
    let tooth = gear.tooth();
    let tan = tooth.helix_angle.tan();
    if gear.kind == GearKind::Rack {
        GearStep {
            length,
            twist: 0.0,
            shift: length * tan,
        }
    } else {
        GearStep {
            length,
            twist: length * tan / tooth.pitch_radius(),
            shift: 0.0,
        }
    }
}

/// The most a worm's face turns about its axis (mitcad#2937): a quarter
/// turn.
const WORM_FACE_TURN: f64 = TAU / 4.0;

/// A worm's long twist in steps of at most a quarter turn each, so that
/// each face follows its screw motion over a part of a turn (mitcad#2607:
/// a turn at most). A face of a whole turn reached all round the worm, so
/// that its box met every face of a wheel beside it, and a boolean of the
/// two (the pair's interference check, on every thread) intersected each
/// such pair of faces, sampling the worm's face knot by knot along its
/// whole turn: a quarter of a turn meets only the wheel's faces on its side,
/// with a quarter of the knots each (mitcad#2937).
fn turns(step: GearStep) -> Vec<GearStep> {
    let count = (step.twist.abs() / WORM_FACE_TURN).ceil().max(1.0) as usize;
    let n = count as f64;
    vec![
        GearStep {
            length: step.length / n,
            twist: step.twist / n,
            shift: step.shift / n,
        };
        count
    ]
}

fn sweep<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: SketchFrame,
    loops: &[Vec<NamedSegment>],
    turn: f64,
    start: f64,
    steps: &[GearStep],
    names: (&str, &str),
) -> Result<K::Shape, String> {
    ctx.kernel
        .gear_sweep(&GearSweepSpec {
            feature: ctx.uid,
            frame,
            loops,
            turn,
            start,
            steps,
            start_name: names.0,
            end_name: names.1,
        })
        .map_err(|e| e.to_string())
}

fn unite<K: Kernel>(ctx: &EvalContext<'_, K>, shapes: &[&K::Shape]) -> Result<K::Shape, String> {
    ctx.kernel.unite(shapes).map_err(|e| e.to_string())
}

fn cut<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    target: &K::Shape,
    tool: &K::Shape,
) -> Result<K::Shape, String> {
    let output = ctx
        .kernel
        .boolean(BooleanOp::Cut, &[target], tool)
        .map_err(|e| e.to_string())?;
    let mut pieces = output.pieces.into_iter();
    match (pieces.next(), pieces.next()) {
        (Some(piece), None) => Ok(piece.shape),
        (None, _) => Err("the bore removes the whole gear".to_owned()),
        (Some(_), Some(_)) => Err("the bore cuts the gear apart".to_owned()),
    }
}

/// The gear's solid (a bevel pair's two) in the component's coordinates.
fn gear_solid<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    gear: &GearDef<f64>,
    at: Placement,
) -> Result<K::Shape, String> {
    let tooth = gear.tooth();
    let frame = at.frame;
    let b = gear.face_width;
    // The teeth, and the extent of the body along the axis (for the bore).
    let (mut solid, low, high): (K::Shape, f64, f64) = match gear.kind {
        GearKind::Spur | GearKind::Helical | GearKind::WormWheel => {
            let outline = gear.external_teeth(at.phase)?;
            let step = helix_steps(gear, b);
            let solid = sweep(ctx, frame, &[outline], 0.0, 0.0, &[step], ("start", "end"))?;
            (solid, 0.0, b)
        }
        GearKind::Worm => {
            let outline = gear.worm().outline(at.phase)?;
            let solid = sweep(
                ctx,
                frame,
                &[outline],
                0.0,
                0.0,
                &turns(helix_steps(gear, b)),
                ("start", "end"),
            )?;
            // The pair: the wheel beside it, towards its plane's x axis.
            let solid = if gear.pair {
                let wheel = gear.paired_wheel();
                let placed = wheel_by_worm(&wheel, gear, at, 0.0);
                let teeth = gear_profile::external_outline(&wheel.tooth(), placed.phase)?;
                let wheel_solid = sweep(
                    ctx,
                    placed.frame,
                    &[teeth],
                    0.0,
                    0.0,
                    &[helix_steps(&wheel, wheel.face_width)],
                    ("wheel_start", "wheel_end"),
                )?;
                ctx.kernel
                    .compound(&[solid, wheel_solid])
                    .map_err(|e| e.to_string())?
            } else {
                solid
            };
            (solid, 0.0, b)
        }
        GearKind::Herringbone => {
            let outline = gear.external_teeth(at.phase)?;
            let gap = gear.gap.unwrap_or(0.0);
            let half = (b - gap) / 2.0;
            let first = helix_steps(gear, half);
            let back = GearStep {
                twist: -first.twist,
                ..first
            };
            let loops = [outline];
            let solid = if gap == 0.0 {
                sweep(
                    ctx,
                    frame,
                    &loops,
                    0.0,
                    0.0,
                    &[first, back],
                    ("start", "end"),
                )?
            } else {
                let a = sweep(ctx, frame, &loops, 0.0, 0.0, &[first], ("start", "middle"))?;
                let c = sweep(
                    ctx,
                    frame,
                    &loops,
                    first.twist,
                    half + gap,
                    &[back],
                    ("middle", "end"),
                )?;
                // The gap: a groove a quarter module below the roots.
                let groove = circle("groove", tooth.root_radius() - tooth.module / 4.0);
                let g = sweep(
                    ctx,
                    frame,
                    &[groove],
                    0.0,
                    half,
                    &[GearStep {
                        length: gap,
                        twist: 0.0,
                        shift: 0.0,
                    }],
                    ("middle", "middle"),
                )?;
                unite(ctx, &[&a, &g, &c])?
            };
            (solid, 0.0, b)
        }
        GearKind::Ring => {
            let toothed = gear.internal_teeth(at.phase)?;
            let rim = circle(
                "rim",
                tooth.internal_root_radius() + gear.rim.unwrap_or(0.0),
            );
            let step = helix_steps(gear, b);
            let solid = sweep(
                ctx,
                frame,
                &[rim, toothed],
                0.0,
                0.0,
                &[step],
                ("start", "end"),
            )?;
            (solid, 0.0, b)
        }
        GearKind::Rack => {
            let outline = gear.rack_teeth()?;
            let step = helix_steps(gear, b);
            let solid = sweep(ctx, frame, &[outline], 0.0, 0.0, &[step], ("start", "end"))?;
            (solid, 0.0, b)
        }
        GearKind::Bevel => {
            let (bevel, mate_teeth, shaft) = gear.bevel();
            let section = bevel.section(at.phase)?;
            let solid = cone(ctx, frame, &section)?;
            let solid = if gear.pair {
                let mate = Bevel {
                    tooth: Tooth {
                        teeth: mate_teeth,
                        ..bevel.tooth
                    },
                    pitch_angle: shaft - bevel.pitch_angle,
                    face_width: bevel.face_width,
                };
                let mate_solid = bevel_mate(ctx, frame, &bevel, &section, &mate, shaft, at.phase)?;
                ctx.kernel
                    .compound(&[solid, mate_solid])
                    .map_err(|e| e.to_string())?
            } else {
                solid
            };
            let apex = section.apex;
            (solid, 0.0, apex)
        }
        GearKind::Crown => {
            let solid = crown_solid(ctx, gear, at)?;
            // The pair: the pinion over it, along its plane's x axis.
            let solid = if gear.pair {
                let pinion = gear.paired_pinion();
                let placed = pinion_by_crown(&pinion, gear, at, 0.0)?;
                let teeth = gear_profile::external_outline(&pinion.tooth(), placed.phase)?;
                let pinion_solid = sweep(
                    ctx,
                    placed.frame,
                    &[teeth],
                    0.0,
                    0.0,
                    &[GearStep {
                        length: pinion.face_width,
                        twist: 0.0,
                        shift: 0.0,
                    }],
                    ("pinion_start", "pinion_end"),
                )?;
                ctx.kernel
                    .compound(&[solid, pinion_solid])
                    .map_err(|e| e.to_string())?
            } else {
                solid
            };
            let top = crown_pitch_height(gear) + gear.crown().tip_height();
            (solid, 0.0, top)
        }
        // A lantern gear (mitcad#2607): its pins from the middle of one
        // disc to the middle of the other, the discs below the plane and
        // beyond the pins' length.
        GearKind::Lantern => {
            let l = gear.lantern();
            l.check()?;
            let rim = gear.disc_thickness();
            let along = |length: f64| GearStep {
                length,
                twist: 0.0,
                shift: 0.0,
            };
            let outside = l.disc_radius();
            let first = sweep(
                ctx,
                frame,
                &[circle("disc_a", outside)],
                0.0,
                -rim,
                &[along(rim)],
                ("end_a", "face_a"),
            )?;
            let second = sweep(
                ctx,
                frame,
                &[circle("disc_b", outside)],
                0.0,
                b,
                &[along(rim)],
                ("face_b", "end_b"),
            )?;
            let mut pins = Vec::new();
            for k in 1..=gear.teeth.round() as usize {
                pins.push(sweep(
                    ctx,
                    frame,
                    &[l.pin(at.phase, k)],
                    0.0,
                    -rim / 2.0,
                    &[along(b + rim)],
                    ("pin_start", "pin_end"),
                )?);
            }
            let mut shapes = vec![&first, &second];
            shapes.extend(pins.iter());
            (unite(ctx, &shapes)?, -rim, b + rim)
        }
        // A hypocycloid disc (mitcad#2607): its lobes swept straight, its
        // output holes through it (hole 1 on lobe 1).
        GearKind::HypocycloidDisc => {
            let disc = gear.disc();
            let mut loops = vec![disc.outline(at.phase)?];
            if let Some(holes) = gear.holes() {
                holes.check(&disc)?;
                loops.extend(holes.loops(disc.eccentricity, at.phase));
            }
            let solid = sweep(
                ctx,
                frame,
                &loops,
                0.0,
                0.0,
                &[GearStep {
                    length: b,
                    twist: 0.0,
                    shift: 0.0,
                }],
                ("start", "end"),
            )?;
            (solid, 0.0, b)
        }
    };
    let mut low = low;
    let mut high = high;
    if let Some(hub) = &gear.hub {
        // On the back of a bevel or a crown gear; on the end face of the
        // others (a lantern gear's second disc's, mitcad#2607).
        let (start, names) = if matches!(gear.kind, GearKind::Bevel | GearKind::Crown) {
            (-hub.length, ("hub_end", "hub_start"))
        } else {
            (high, ("hub_start", "hub_end"))
        };
        let tool = sweep(
            ctx,
            frame,
            &[circle("hub", gear.hub_diameter() / 2.0)],
            0.0,
            start,
            &[GearStep {
                length: hub.length,
                twist: 0.0,
                shift: 0.0,
            }],
            names,
        )?;
        solid = unite(ctx, &[&solid, &tool])?;
        low = low.min(start);
        high = high.max(start + hub.length);
    }
    if let Some(d) = gear.bore_diameter()? {
        let keyway = if gear.keyway {
            gear_profile::keyway(d).map(|(w, depth)| (gear.angle.unwrap_or(0.0), w, depth))
        } else {
            None
        };
        let loops = [bore_outline(d, keyway)];
        let tool = sweep(
            ctx,
            frame,
            &loops,
            0.0,
            low - 1.0,
            &[GearStep {
                length: high - low + 2.0,
                twist: 0.0,
                shift: 0.0,
            }],
            ("bore_start", "bore_end"),
        )?;
        solid = cut(ctx, &solid, &tool)?;
    }
    // A hypocycloid disc's pair (mitcad#2607): its pin ring of its own, after
    // the disc's bore and hub.
    if gear.kind == GearKind::HypocycloidDisc && gear.pair {
        let ring = disc_ring(ctx, gear, at)?;
        solid = ctx
            .kernel
            .compound(&[solid, ring])
            .map_err(|e| e.to_string())?;
    }
    Ok(solid)
}

/// The pin ring of its own a hypocycloid disc's pair makes (mitcad#2607):
/// its centre the eccentricity from the disc's, back along the valley
/// before lobe 1, which faces pin 1; the pins' inner halves standing out of
/// a ring `rim` (a pin's diameter without it) outside the pin circle, as
/// wide as the disc.
fn disc_ring<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    gear: &GearDef<f64>,
    at: Placement,
) -> Result<K::Shape, String> {
    let d = gear.disc();
    let f = at.frame;
    let crank = at.phase - PI / d.lobes.round();
    let u = combine(f.x_axis, crank.cos(), f.y_axis, crank.sin());
    let frame = SketchFrame {
        origin: add_scaled(f.origin, u, -d.eccentricity),
        ..f
    };
    let inside = d.ring_inside(hypocycloid::pins_phase(&d, at.phase, crank))?;
    let outside = d.pitch_radius() + d.pin_radius() + gear.ring_wall();
    sweep(
        ctx,
        frame,
        &[circle("ring", outside), inside],
        0.0,
        0.0,
        &[GearStep {
            length: gear.face_width,
            twist: 0.0,
            shift: 0.0,
        }],
        ("ring_start", "ring_end"),
    )
}

/// A crown gear's solid (mitcad#2607): a disc of the teeth's outer radius,
/// `rim` thick, and on it each tooth lofted through its sections (from a
/// little below the roots, inside the disc) and cut to its length by the
/// cylinders of the inner and the outer radius.
fn crown_solid<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    gear: &GearDef<f64>,
    at: Placement,
) -> Result<K::Shape, String> {
    let c = gear.crown();
    let limits = c.check()?;
    let frame = at.frame;
    let n = frame.normal();
    let rim = gear.rim.unwrap_or(0.0);
    let pitch = crown_pitch_height(gear);
    let sections = c.sections(&limits)?;
    // Heights from the pitch plane: the sections' base inside the disc.
    let bottom = c.root_height() - (gear.module / 4.0).min(rim / 2.0);
    let count = gear.teeth.round() as usize;
    let step = crown::step(gear.teeth);
    let mut teeth = Vec::with_capacity(count);
    for i in 0..count {
        let angle = at.phase + step * i as f64;
        let e = combine(frame.x_axis, angle.cos(), frame.y_axis, angle.sin());
        let t = cross(n, e);
        let outlines: Vec<Vec<NamedSegment>> =
            sections.iter().map(|s| s.outline(i + 1, bottom)).collect();
        let loft: Vec<GearLoftSection<'_>> = sections
            .iter()
            .zip(&outlines)
            .map(|(s, outline)| GearLoftSection {
                frame: SketchFrame {
                    origin: add_scaled(add_scaled(frame.origin, n, pitch), e, s.x),
                    x_axis: t,
                    y_axis: n,
                },
                outline,
            })
            .collect();
        let tooth = ctx
            .kernel
            .gear_loft(&GearLoftSpec {
                feature: ctx.uid,
                sections: &loft,
                start_name: "toe_section",
                end_name: "heel_section",
            })
            .map_err(|e| e.to_string())?;
        teeth.push(tooth);
    }
    // The teeth between the inner and the outer cylinder.
    let tube = sweep(
        ctx,
        frame,
        &[circle("heel", limits.outer), circle("toe", limits.inner)],
        0.0,
        pitch + bottom - 1.0,
        &[GearStep {
            length: c.tip_height() - bottom + 2.0,
            twist: 0.0,
            shift: 0.0,
        }],
        ("tube_start", "tube_end"),
    )?;
    let targets: Vec<&K::Shape> = teeth.iter().collect();
    let cut = ctx
        .kernel
        .boolean(BooleanOp::Intersect, &targets, &tube)
        .map_err(|e| e.to_string())?;
    if cut.pieces.len() != count {
        return Err("the crown gear's teeth could not be cut to their length".to_owned());
    }
    let disc = sweep(
        ctx,
        frame,
        &[circle("outside", limits.outer)],
        0.0,
        0.0,
        &[GearStep {
            length: rim,
            twist: 0.0,
            shift: 0.0,
        }],
        ("back", "root"),
    )?;
    let mut shapes = vec![&disc];
    shapes.extend(cut.pieces.iter().map(|piece| &piece.shape));
    unite(ctx, &shapes)
}

fn cone<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: SketchFrame,
    section: &gear_profile::BevelSection,
) -> Result<K::Shape, String> {
    ctx.kernel
        .gear_cone(&GearConeSpec {
            feature: ctx.uid,
            frame,
            loops: std::slice::from_ref(&section.outline),
            apex: section.apex,
            scale: section.scale,
            blank: &section.blank,
        })
        .map_err(|e| e.to_string())
}

/// A bevel gear's mate: its axis at the shaft angle through the apex,
/// towards the plane's x axis turned by the gear's angle, its teeth turned
/// to engage.
fn bevel_mate<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: SketchFrame,
    gear: &Bevel,
    section: &gear_profile::BevelSection,
    mate: &Bevel,
    shaft: f64,
    phase: f64,
) -> Result<K::Shape, String> {
    let mate_section = mate.section(0.0)?;
    let normal = frame.normal();
    let apex = add_scaled(frame.origin, normal, section.apex);
    // From the apex: the gear's axis towards its heel is -normal; the
    // contact along the plane's x axis.
    let u = frame.x_axis;
    let axis = combine(u, shaft.sin(), normal, -shaft.cos());
    let delta = gear.pitch_angle;
    let contact = combine(u, delta.sin(), normal, -delta.cos());
    let along = contact.iter().zip(&axis).map(|(a, b)| a * b).sum::<f64>();
    let x = add_scaled(contact, axis, -along);
    let length = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let x = x.map(|v| v / length);
    // The mate's frame: its normal towards its apex (-axis), its origin on
    // its own section plane.
    let mate_normal = axis.map(|v| -v);
    let y = cross(mate_normal, x);
    let origin = add_scaled(apex, axis, mate_section.apex);
    let mate_frame = SketchFrame {
        origin,
        x_axis: x,
        y_axis: y,
    };
    // Tooth 1 of the gear is at `phase`; the contact at 0 in both frames.
    let f = (0.0 - phase) * gear.tooth.teeth.round() / TAU;
    let mate_phase = -(0.5 - f) * TAU / mate.tooth.teeth.round();
    let mate_section = mate.section(mate_phase)?;
    cone(ctx, mate_frame, &mate_section)
}

impl FeatureInfo for GearDef {
    fn references(&self) -> References {
        let mut references = References::default();
        if let Some(plane) = &self.plane {
            plane.add_to(&mut references);
        }
        if let Some(mesh) = &self.mesh_with {
            references.features.insert(mesh.gear);
            if let Some(toward) = &mesh.toward {
                toward.add_to(&mut references);
            }
        }
        if let Some(seat) = &self.seat {
            seat.add_to(&mut references);
        }
        if let Some(at) = &self.at {
            at.add_to(&mut references);
        }
        for body in &self.participants {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_participants(ctx, self.operation, &self.participants)?;
        // Placed by picked geometry (mitcad#656): a mesh only turns it.
        if let Some(at) = &self.at {
            let name = self.kind.name();
            if self.kind == GearKind::Rack {
                return Err("a rack keeps its plane and center: it is not placed by at".to_owned());
            }
            if self.pair {
                return Err(format!(
                    "a {} making its mate is not placed by a pick (make the two one by one)",
                    self.kind.name()
                ));
            }
            if self.plane.is_some() || !is_origin(&self.center) || self.seat.is_some() {
                return Err(format!(
                    "a {name} placed by at takes no plane, center or seat of its own"
                ));
            }
            if self.bore_clearance.is_some() && self.bore.is_some() {
                return Err("a bore of its own takes no bore clearance".to_owned());
            }
            if let Some(mesh) = &self.mesh_with {
                let entry = ctx.feature(mesh.gear)?;
                match &entry.def {
                    FeatureDef::Gear(mate) if mate.kind == GearKind::Rack => {
                        return Err(format!(
                            "{} is a rack: a gear meshing with a rack is placed by mesh_with's position",
                            entry.name
                        ));
                    }
                    FeatureDef::Gear(_) => {}
                    _ => return Err(format!("{} is not a gear", entry.name)),
                }
                if mesh.angle.is_some() || mesh.position.is_some() || mesh.toward.is_some() {
                    return Err(format!(
                        "a {name} placed by at meshes towards its mate's axis: mesh_with takes no angle, position or toward"
                    ));
                }
                if self.angle.is_some() {
                    return Err(format!(
                        "a {name} placed by at and meshed takes its turn from the mesh"
                    ));
                }
            }
            return at.check(ctx);
        }
        // On a shaft (mitcad#578): the kinds with a bore.
        if let Some(seat) = &self.seat {
            let name = self.kind.name();
            if matches!(self.kind, GearKind::Ring | GearKind::Rack) {
                return Err(format!(
                    "a {name} has no bore: it is placed by a plane, not on a shaft"
                ));
            }
            if self.pair {
                return Err(format!(
                    "a {} making its mate is not placed on a shaft (make the two one by one)",
                    self.kind.name()
                ));
            }
            if self.plane.is_some() || !is_origin(&self.center) {
                return Err(format!(
                    "a {name} on a shaft takes its plane and center from the shaft"
                ));
            }
            if self.mesh_with.is_some() {
                return Err(format!(
                    "a {name} on a shaft is not placed by a mesh too (seat the first gear of the mesh)"
                ));
            }
            // An axis of its own has no diameter: the bore is the gear's own
            // (mitcad#656).
            if seat.body().is_some() && matches!(self.bore, Some(Bore::Plain { .. })) {
                return Err(format!(
                    "a {name} on a shaft takes its plain bore from the shaft: leave out the bore (bore_clearance widens it)"
                ));
            }
            if self.bore_clearance.is_some() && self.bore.is_some() {
                return Err("a threaded bore takes no bore clearance".to_owned());
            }
            return seat.check(ctx);
        }
        if self.bore_clearance.is_some() {
            return Err("a bore clearance needs a seat on a shaft".to_owned());
        }
        match (&self.plane, &self.mesh_with) {
            (None, None) => Err("a gear needs a plane, a shaft, or a gear to mesh with".to_owned()),
            (Some(_), Some(_)) => {
                Err("a gear meshed with another takes its plane from it".to_owned())
            }
            (Some(plane), None) => plane.check(ctx, Want::Plane),
            (None, Some(mesh)) => {
                let entry = ctx.feature(mesh.gear)?;
                if !matches!(entry.def, FeatureDef::Gear(_)) {
                    return Err(format!("{} is not a gear", entry.name));
                }
                if self.angle.is_some() {
                    return Err(
                        "a gear meshed with another takes its turn from the mesh".to_owned()
                    );
                }
                // A picked direction (mitcad#656).
                if let Some(toward) = &mesh.toward {
                    if mesh.angle.is_some() || mesh.position.is_some() {
                        return Err(
                            "mesh_with takes a direction by its angle or toward a pick, not both"
                                .to_owned(),
                        );
                    }
                    if let FeatureDef::Gear(mate) = &entry.def
                        && mate.kind == GearKind::Rack
                    {
                        return Err(
                            "a gear on a rack is placed by mesh_with's position, not toward a pick"
                                .to_owned(),
                        );
                    }
                    check_toward(toward, ctx)?;
                }
                Ok(())
            }
        }
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        evaluated(self, value).check()
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }
}

impl<K: Kernel> Evaluate<K> for GearDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let participants = participant_bodies(ctx, self.operation, &self.participants)?;
        let (gear, at) = placement(ctx, self, 0)?;
        gear.check()?;
        let tool = gear_solid(ctx, &gear, at)?;
        let mut output =
            apply_operation(ctx, self.operation, participants, tool, gear.kind.name())?;
        // The gear's frame (`link_gears` reads its axes).
        output
            .mounts
            .insert(MOUNT.to_owned(), frame_transform(&at.frame));
        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Derived values

/// What the panel and the `gear_values` query show of a gear: mm and
/// radians, `null` where a value does not apply.
pub fn derived_values(gear: &GearDef<f64>) -> serde_json::Value {
    use serde_json::json;
    let tooth = gear.tooth();
    let mut values = json!({
        "kind": gear.kind,
        "module": tooth.module,
        "teeth": tooth.teeth,
        "transverse_module": tooth.transverse_module(),
        "pressure_angle": tooth.pressure_angle,
        "circular_pitch": tooth.pitch(),
    });
    let map = values.as_object_mut().expect("an object");
    // The bore: given, or a seat's (mitcad#578).
    if let Ok(Some(d)) = gear.bore_diameter() {
        map.insert("bore_diameter".into(), json!(d));
    }
    // The hub: given, or worked out (mitcad#656; `computed` lists it).
    let mut computed = Vec::new();
    if let Some(hub) = &gear.hub {
        map.insert("hub_diameter".into(), json!(gear.hub_diameter()));
        if hub.diameter.is_none() {
            computed.push("hub_diameter");
        }
    }
    // Cycloidal teeth (mitcad#2607): their rolling circles, given or the
    // default (`computed` lists those), and no pressure angle.
    let cycloidal = gear.is_cycloid();
    let circles = gear.cycloid();
    if cycloidal {
        map.remove("pressure_angle");
        map.insert("tooth_form".into(), json!(gear.tooth_form));
        map.insert("addendum_rolling_diameter".into(), json!(circles.addendum));
        map.insert("dedendum_rolling_diameter".into(), json!(circles.dedendum));
        if gear.addendum_rolling_diameter.is_none() {
            computed.push("addendum_rolling_diameter");
        }
        if gear.dedendum_rolling_diameter.is_none() {
            computed.push("dedendum_rolling_diameter");
        }
    }
    // A worm pair's wheel's face width (mitcad#2607).
    if matches!(gear.kind, GearKind::Worm | GearKind::Crown)
        && gear.pair
        && gear.mate_face_width.is_none()
    {
        computed.push("mate_face_width");
    }
    // A lantern gear's and its driver's pins, a lantern gear's discs
    // (mitcad#2607).
    let lantern = gear.kind == GearKind::Lantern;
    if (lantern || gear.is_lantern_driver()) && gear.pin_diameter.is_none() {
        computed.push("pin_diameter");
    }
    if lantern && gear.rim.is_none() {
        computed.push("rim");
    }
    // A hypocycloid disc's pins, eccentricity and output holes, its pair's
    // ring's wall (mitcad#2607).
    let disc = gear.kind == GearKind::HypocycloidDisc;
    if disc {
        if gear.pin_diameter.is_none() {
            computed.push("pin_diameter");
        }
        if gear.eccentricity.is_none() {
            computed.push("eccentricity");
        }
        if gear.holes().is_some() {
            if gear.output_circle.is_none() {
                computed.push("output_circle_diameter");
            }
            if gear.output_pin_diameter.is_none() {
                computed.push("output_pin_diameter");
            }
        }
        if gear.pair && gear.rim.is_none() {
            computed.push("rim");
        }
    }
    if !computed.is_empty() {
        map.insert("computed".into(), json!(computed));
    }
    match gear.kind {
        GearKind::Rack => {
            let rack = gear.rack();
            map.insert("pitch_line_length".into(), json!(rack.pitch_length()));
            map.insert("length".into(), json!(rack.length));
            map.insert(
                "tooth_thickness".into(),
                json!(tooth.pitch() / 2.0 - tooth.backlash / 2.0),
            );
        }
        // A worm and its wheel (mitcad#2607): the axial module.
        GearKind::Worm => {
            let w = gear.worm();
            map.remove("transverse_module");
            map.insert("module".into(), json!(gear.module));
            map.insert("normal_module".into(), json!(w.normal_module()));
            map.insert("circular_pitch".into(), json!(w.axial_pitch()));
            map.insert("axial_pitch".into(), json!(w.axial_pitch()));
            map.insert("starts".into(), json!(w.starts));
            map.insert("lead".into(), json!(w.lead()));
            map.insert("lead_angle".into(), json!(w.lead_angle));
            map.insert("diameter_factor".into(), json!(w.diameter_factor()));
            map.insert("pitch_diameter".into(), json!(2.0 * w.pitch_radius()));
            map.insert("outside_diameter".into(), json!(2.0 * w.tip_radius()));
            map.insert("root_diameter".into(), json!(2.0 * w.root_radius()));
            map.insert(
                "thread_thickness".into(),
                json!(w.axial_pitch() / 2.0 - w.backlash / 2.0),
            );
            if gear.pair {
                let wheel = gear.paired_wheel();
                let t = wheel.tooth();
                map.insert("mate_teeth".into(), json!(wheel.teeth));
                map.insert("mate_pitch_diameter".into(), json!(2.0 * t.pitch_radius()));
                map.insert("mate_outside_diameter".into(), json!(2.0 * t.tip_radius()));
                map.insert("mate_face_width".into(), json!(wheel.face_width));
                map.insert(
                    "centre_distance".into(),
                    json!(w.pitch_radius() + t.pitch_radius()),
                );
                map.insert("ratio".into(), json!(wheel.teeth / w.starts));
            }
        }
        GearKind::WormWheel => {
            let w = gear.worm();
            map.insert("module".into(), json!(gear.module));
            map.insert("normal_module".into(), json!(w.normal_module()));
            map.insert("lead_angle".into(), json!(w.lead_angle));
            map.insert("helix_angle".into(), json!(w.lead_angle));
            map.insert("pitch_diameter".into(), json!(2.0 * tooth.pitch_radius()));
            map.insert("base_diameter".into(), json!(2.0 * tooth.base_radius()));
            map.insert("outside_diameter".into(), json!(2.0 * tooth.tip_radius()));
            map.insert("root_diameter".into(), json!(2.0 * tooth.root_radius()));
            map.insert("tooth_thickness".into(), json!(tooth.thickness()));
            if let Ok(half) = gear_profile::external_half(&tooth) {
                map.insert("undercut".into(), json!(half.undercut));
                map.insert("form_diameter".into(), json!(2.0 * half.form_radius));
            }
        }
        // A crown gear (mitcad#2607): its teeth along the radius, its
        // pinion.
        GearKind::Crown => {
            let c = gear.crown();
            let pinion = c.pinion();
            map.remove("transverse_module");
            map.insert("pitch_diameter".into(), json!(2.0 * c.pitch_radius()));
            map.insert("tooth_thickness".into(), json!(c.thickness()));
            map.insert("mate_teeth".into(), json!(c.pinion_teeth));
            map.insert(
                "mate_pitch_diameter".into(),
                json!(2.0 * pinion.pitch_radius()),
            );
            map.insert(
                "mate_outside_diameter".into(),
                json!(2.0 * pinion.tip_radius()),
            );
            map.insert("ratio".into(), json!(c.teeth / c.pinion_teeth));
            // The pinion's axis above the crown's back.
            map.insert(
                "mate_axis_height".into(),
                json!(crown_pitch_height(gear) + pinion.pitch_radius()),
            );
            map.insert(
                "height".into(),
                json!(crown_pitch_height(gear) + c.tip_height()),
            );
            if let Ok(limits) = c.limits() {
                map.insert("inside_diameter".into(), json!(2.0 * limits.inner));
                map.insert("outside_diameter".into(), json!(2.0 * limits.outer));
                map.insert("max_face_width".into(), json!(limits.max_face_width));
            }
            if gear.pair {
                map.insert(
                    "mate_face_width".into(),
                    json!(gear.paired_pinion().face_width),
                );
            }
        }
        GearKind::Ring if !cycloidal => {
            map.insert("pitch_diameter".into(), json!(2.0 * tooth.pitch_radius()));
            map.insert("base_diameter".into(), json!(2.0 * tooth.base_radius()));
            map.insert(
                "inside_diameter".into(),
                json!(2.0 * tooth.internal_tip_radius()),
            );
            map.insert(
                "root_diameter".into(),
                json!(2.0 * tooth.internal_root_radius()),
            );
            map.insert(
                "outside_diameter".into(),
                json!(2.0 * (tooth.internal_root_radius() + gear.rim.unwrap_or(0.0))),
            );
            map.insert("space_width".into(), json!(tooth.space_width()));
        }
        GearKind::Ring => {
            map.insert("pitch_diameter".into(), json!(2.0 * tooth.pitch_radius()));
            map.insert(
                "inside_diameter".into(),
                json!(2.0 * circles.internal_tip_radius()),
            );
            map.insert(
                "root_diameter".into(),
                json!(2.0 * circles.internal_root_radius()),
            );
            map.insert(
                "outside_diameter".into(),
                json!(2.0 * (circles.internal_root_radius() + gear.rim.unwrap_or(0.0))),
            );
            map.insert(
                "space_width".into(),
                json!(tooth.pitch() / 2.0 + tooth.backlash / 2.0),
            );
        }
        GearKind::Bevel => {
            let (bevel, mate, shaft) = gear.bevel();
            let t = bevel.tooth;
            let delta = bevel.pitch_angle;
            map.insert("pitch_diameter".into(), json!(2.0 * t.pitch_radius()));
            map.insert(
                "outside_diameter".into(),
                json!(2.0 * (t.pitch_radius() + t.module * delta.cos())),
            );
            map.insert("pitch_angle".into(), json!(delta));
            map.insert("cone_distance".into(), json!(bevel.cone_distance()));
            map.insert("virtual_teeth".into(), json!(t.teeth / delta.cos()));
            map.insert("mate_teeth".into(), json!(mate));
            map.insert("mate_pitch_angle".into(), json!(shaft - delta));
            map.insert("shaft_angle".into(), json!(shaft));
        }
        // A lantern gear (mitcad#2607): its pins and its discs.
        GearKind::Lantern => {
            let l = gear.lantern();
            map.remove("transverse_module");
            map.remove("pressure_angle");
            map.insert("pins".into(), json!(l.pins));
            map.insert("pitch_diameter".into(), json!(2.0 * l.pitch_radius()));
            map.insert("pin_diameter".into(), json!(l.pin_diameter));
            map.insert("inside_diameter".into(), json!(2.0 * l.inner_radius()));
            map.insert("outside_diameter".into(), json!(2.0 * l.disc_radius()));
            map.insert("rim".into(), json!(gear.disc_thickness()));
            map.insert(
                "length".into(),
                json!(gear.face_width + 2.0 * gear.disc_thickness()),
            );
        }
        // A hypocycloid disc (mitcad#2607): its lobes and pins, the
        // eccentricity, the drive's reduction (the input's turns to one of
        // the disc in fixed pins), its output holes and its pair's ring.
        GearKind::HypocycloidDisc => {
            let d = gear.disc();
            map.remove("transverse_module");
            map.remove("pressure_angle");
            map.insert("lobes".into(), json!(d.lobes));
            map.insert("pins".into(), json!(d.pins()));
            map.insert("pin_circle_diameter".into(), json!(2.0 * d.pitch_radius()));
            map.insert("pin_diameter".into(), json!(d.pin_diameter));
            map.insert("eccentricity".into(), json!(d.eccentricity));
            map.insert("outside_diameter".into(), json!(2.0 * d.tip_radius()));
            map.insert("root_diameter".into(), json!(2.0 * d.root_radius()));
            map.insert("ratio".into(), json!(d.lobes));
            if let Some(holes) = gear.holes() {
                map.insert("output_holes".into(), json!(holes.count));
                map.insert(
                    "output_circle_diameter".into(),
                    json!(2.0 * holes.circle_radius),
                );
                map.insert("output_pin_diameter".into(), json!(holes.pin_diameter));
                map.insert(
                    "output_hole_diameter".into(),
                    json!(2.0 * holes.hole_radius(d.eccentricity)),
                );
            }
            if gear.pair {
                map.insert("centre_distance".into(), json!(d.eccentricity));
                map.insert("rim".into(), json!(gear.ring_wall()));
                map.insert(
                    "mate_outside_diameter".into(),
                    json!(2.0 * (d.pitch_radius() + d.pin_radius() + gear.ring_wall())),
                );
                if d.check().is_ok() {
                    map.insert("mate_inside_diameter".into(), json!(2.0 * d.seat_radius()));
                }
            }
        }
        // A lantern gear's driver (mitcad#2607): its teeth's extent, the
        // pins it is made for and how long a pin stays in contact.
        _ if gear.is_lantern_driver() => {
            let d = gear.driver();
            map.remove("transverse_module");
            map.remove("pressure_angle");
            map.insert("tooth_form".into(), json!(gear.tooth_form));
            map.insert("pitch_diameter".into(), json!(2.0 * d.pitch_radius()));
            map.insert("mate_teeth".into(), json!(d.pins));
            map.insert(
                "mate_pitch_diameter".into(),
                json!(2.0 * d.lantern_radius()),
            );
            map.insert("pin_diameter".into(), json!(d.pin_diameter));
            if let Ok(shape) = d.shape() {
                map.insert("outside_diameter".into(), json!(2.0 * shape.tip_radius));
                map.insert("root_diameter".into(), json!(2.0 * shape.root_radius));
                map.insert("contact_ratio".into(), json!(shape.contact_ratio));
                // At the pitch circle the space is the slot, as wide as a
                // pin and the backlash.
                let r = d.pitch_radius();
                map.insert(
                    "tooth_thickness".into(),
                    json!(r * (d.step() - 2.0 * (d.clear_radius() / r).asin())),
                );
            }
        }
        _ if cycloidal => {
            map.insert("pitch_diameter".into(), json!(2.0 * tooth.pitch_radius()));
            map.insert("outside_diameter".into(), json!(2.0 * circles.tip_radius()));
            map.insert("root_diameter".into(), json!(2.0 * circles.root_radius()));
            map.insert(
                "tooth_thickness".into(),
                json!(tooth.pitch() / 2.0 - tooth.backlash / 2.0),
            );
            if tooth.helix_angle != 0.0 {
                map.insert("helix_angle".into(), json!(tooth.helix_angle.abs()));
                map.insert("lead".into(), json!(tooth.lead()));
            }
        }
        _ => {
            map.insert("pitch_diameter".into(), json!(2.0 * tooth.pitch_radius()));
            map.insert("base_diameter".into(), json!(2.0 * tooth.base_radius()));
            map.insert("outside_diameter".into(), json!(2.0 * tooth.tip_radius()));
            map.insert("root_diameter".into(), json!(2.0 * tooth.root_radius()));
            map.insert("tooth_thickness".into(), json!(tooth.thickness()));
            if let Ok(half) = gear_profile::external_half(&tooth) {
                map.insert("undercut".into(), json!(half.undercut));
                map.insert("form_diameter".into(), json!(2.0 * half.form_radius));
            }
            if tooth.helix_angle != 0.0 {
                map.insert("helix_angle".into(), json!(tooth.helix_angle.abs()));
                map.insert("lead".into(), json!(tooth.lead()));
            }
        }
    }
    // The transverse section's area (the teeth's, without bore and hub):
    // the volume per length of a straight or twisted gear.
    let area = match gear.kind {
        GearKind::Rack => gear.rack_teeth().ok().map(|o| gear_profile::loop_area(&o)),
        GearKind::Ring => gear.internal_teeth(0.0).ok().map(|o| {
            let outside = tooth.internal_root_radius() + gear.rim.unwrap_or(0.0);
            PI * outside * outside - gear_profile::loop_area(&o)
        }),
        GearKind::Bevel | GearKind::Crown | GearKind::Lantern => None,
        // A hypocycloid disc's less its output holes (mitcad#2607).
        GearKind::HypocycloidDisc => {
            let d = gear.disc();
            d.outline(0.0).ok().map(|o| {
                let holes = gear.holes().map_or(0.0, |h| {
                    let r = h.hole_radius(d.eccentricity);
                    h.count.round() * PI * r * r
                });
                gear_profile::loop_area(&o) - holes
            })
        }
        GearKind::Worm => gear
            .worm()
            .outline(0.0)
            .ok()
            .map(|o| gear_profile::loop_area(&o)),
        _ => gear
            .external_teeth(0.0)
            .ok()
            .map(|o| gear_profile::loop_area(&o)),
    };
    if let Some(area) = area {
        map.insert("section_area".into(), json!(area));
    }
    values
}

/// The mount frame a gear's result keeps: its placement's frame (x, y and
/// the axis as the columns, the origin as the translation), a rack's x
/// along it.
pub const MOUNT: &str = "gear";

fn frame_transform(frame: &SketchFrame) -> crate::transform::Transform {
    let n = frame.normal();
    crate::transform::Transform {
        linear: std::array::from_fn(|r| [frame.x_axis[r], frame.y_axis[r], n[r]]),
        translation: frame.origin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A worm's twist in quarter turns at most (mitcad#2937): the worm of
    /// `gears_worm` (40 mm, a turn per 2 pi mm: 40 radians) in 26 equal
    /// steps, a left-handed one turning the other way, a short one in one.
    #[test]
    fn a_worms_faces_turn_a_quarter_turn_at_most() {
        let whole = GearStep {
            length: 40.0,
            twist: 40.0,
            shift: 0.0,
        };
        let steps = turns(whole);
        assert_eq!(steps.len(), 26);
        for step in &steps {
            assert!(step.twist > 0.0 && step.twist <= TAU / 4.0, "{step:?}");
            assert!((step.length - 40.0 / 26.0).abs() < 1.0e-12, "{step:?}");
        }
        let twist: f64 = steps.iter().map(|s| s.twist).sum();
        let length: f64 = steps.iter().map(|s| s.length).sum();
        assert!((twist - 40.0).abs() < 1.0e-9 && (length - 40.0).abs() < 1.0e-9);

        let left = turns(GearStep {
            twist: -40.0,
            ..whole
        });
        assert_eq!(left.len(), 26);
        assert!(left.iter().all(|s| s.twist < 0.0 && s.twist >= -TAU / 4.0));

        let short = turns(GearStep {
            length: 1.0,
            twist: 1.0,
            shift: 0.0,
        });
        assert_eq!(
            short,
            vec![GearStep {
                length: 1.0,
                twist: 1.0,
                shift: 0.0
            }]
        );
    }
}
