// SPDX-License-Identifier: MIT
//! Profile features: extrude with its options, revolve, hole and thread,
//! and the face and edge geometry they refer to
//! (`geometry/include/mitcad/geometry/{extrude,revolve,hole,thread,reference}.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TargetKind {
        /// No target: a distance (an offset for a start).
        Unset,
        Plane,
        Face,
        Body,
        /// No target: side two of an extrusion as side one mirrored
        /// (mitcad#6958, `ExtrudeSide::mirrored`).
        Mirrored,
    }

    /// `geometry::Target`; `body` indexes the bodies passed along.
    #[derive(Clone, Debug)]
    struct TargetInput {
        kind: TargetKind,
        plane_origin: [f64; 3],
        plane_normal: [f64; 3],
        body: usize,
        face: String,
        extend: bool,
        through: bool,
        offset: f64,
    }

    /// `geometry::ExtrudeSide`; `wall_location` 0 side 1, 1 centre, 2 side 2,
    /// 3 both sides (`wall_thickness2` on side 2, mitcad#463).
    #[derive(Clone, Debug)]
    struct ExtrudeSideInput {
        target: TargetInput,
        distance: f64,
        taper: f64,
        thin: bool,
        wall_location: u8,
        wall_thickness: f64,
        wall_thickness2: f64,
        /// Walls leaned one by one (Taper Edges, mitcad#3910;
        /// `ExtrudeSide::walls`): with `walls_selected` only the faces
        /// `wall_faces` lean, each by the angle of the same place in
        /// `wall_tapers`.
        walls_selected: bool,
        wall_faces: Vec<String>,
        wall_tapers: Vec<f64>,
    }

    #[derive(Clone, Debug)]
    struct ExtrudeFeatureInput {
        direction: [f64; 3],
        start_offset: f64,
        start: TargetInput,
        side1: ExtrudeSideInput,
        two_sides: bool,
        side2: ExtrudeSideInput,
        /// `ExtrudeFeatureSpec::direction_by_offset` (mitcad#7491).
        direction_by_offset: bool,
    }

    #[derive(Clone, Debug)]
    struct RevolveInput {
        axis_origin: [f64; 3],
        axis_direction: [f64; 3],
        angle1: f64,
        two_sides: bool,
        angle2: f64,
        target: TargetInput,
    }

    /// `geometry::HoleSpec`: positions as x, y, z triples; `shape` 0
    /// simple, 1 counterbore, 2 countersink, 3 counterdrill, 4 a nut pocket
    /// (mitcad#1518: `pocket_*`, a `pocket_slot` of 0 for none) (the
    /// counterbore's diameter and depth, the countersink's angle); `extent`
    /// 0 distance, 1 through all (the first `through` bodies), 2 target, 3
    /// target with the end on its surface (mitcad#2834), 4 to next (of the
    /// first `through` bodies, mitcad#6526).
    #[derive(Clone, Debug)]
    struct HoleInput {
        origins: Vec<f64>,
        directions: Vec<f64>,
        diameter: f64,
        shape: u8,
        counterbore_diameter: f64,
        counterbore_depth: f64,
        countersink_diameter: f64,
        countersink_angle: f64,
        flat: bool,
        tip_angle: f64,
        extent: u8,
        depth: f64,
        through: usize,
        target: TargetInput,
        /// The wall's angle to the axis, positive narrowing (mitcad#4).
        taper: f64,
        /// A press fit's section (mitcad#1517): 0 none, 1 a regular
        /// polygon of `press_fit_count` sides whose inscribed diameter is
        /// `press_fit_inner`, 2 a bore of `press_fit_bore` with
        /// `press_fit_count` crush ribs whose tips touch `press_fit_inner`;
        /// turned by `press_fit_angle`.
        press_fit: u8,
        press_fit_count: u32,
        press_fit_inner: f64,
        press_fit_bore: f64,
        press_fit_angle: f64,
        /// A print shape (mitcad#1515): per position the roof's direction
        /// as x, y, z (a zero vector: a round hole), empty for none;
        /// `print_roof_sag` a flat roof's height above the circle, 0 for
        /// a teardrop's point.
        print_roofs: Vec<f64>,
        print_roof_sag: f64,
        /// A nut pocket (mitcad#1518; `HoleShape::NutPocket`): across the
        /// flats, depth, turn, offset from the start and the slot's reach
        /// from the axis (0: no slot).
        pocket_across_flats: f64,
        pocket_depth: f64,
        pocket_angle: f64,
        pocket_offset: f64,
        pocket_slot: f64,
        /// Angle, roof reach and floor reach per hole, empty for an
        /// unreferenced pocket or numeric slot (mitcad#3668).
        pocket_slot_ends: Vec<f64>,
        pocket_only: bool,
        /// Print bridging (mitcad#1516; `HoleBridging`): 0 none, 1 a
        /// sacrificial layer, 2 stepped bridges; each layer `bridge_layer`
        /// thick; per position 1 where its recess is bridged.
        bridging: u8,
        bridge_layer: f64,
        bridged: Vec<u8>,
    }

    #[derive(Clone, Debug)]
    struct ThreadInput {
        faces: Vec<String>,
        pitch: f64,
        major: f64,
        minor: f64,
        pitch_diameter: f64,
        right_handed: bool,
        angle: f64,
        full_length: bool,
        length: f64,
        offset: f64,
        high_end: bool,
        /// Extra clearance, mm (mitcad#195; `ThreadSpec` in thread.hpp).
        radial_clearance: f64,
        flank_clearance: f64,
        /// End chamfers (mitcad#304; `ThreadSpec` in thread.hpp): `groove`
        /// false cuts only them; per face whether its low (1) and high (2)
        /// end along its cylinder's axis get one, and whether the grooves
        /// run out along the cone past its low (4) and high (8) end inside
        /// the face (mitcad#1300).
        groove: bool,
        chamfer: bool,
        chamfer_angle: f64,
        chamfer_diameter: f64,
        chamfer_ends: Vec<u8>,
        /// A taper pipe thread (mitcad#733; `ThreadSpec` in thread.hpp):
        /// the diameters' change per length (0: a straight thread) and,
        /// over a whole face, the end it starts from where both or neither
        /// is free.
        taper: f64,
        taper_high_end: bool,
        /// Per face, the angle it is turned by instead of `angle`; empty:
        /// `angle` for every face (mitcad#733).
        angles: Vec<f64>,
        /// The number of starts and the flanks' angle to the radius, radians
        /// (mitcad#893; `ThreadSpec` in thread.hpp).
        starts: u32,
        flank_angle: f64,
        /// The ends as threads were cut before mitcad#1300 (`ThreadSpec`
        /// in thread.hpp).
        flat_ends: bool,
        /// A modelled straight thread's fade (mitcad#3136; `ThreadSpec` in
        /// thread.hpp): its length along the axis and per face whether it
        /// fades past its part's low (1) and high (2) end; empty: none.
        fade_length: f64,
        fade_ends: Vec<u8>,
        /// A thread undercut (mitcad#3137; `ThreadSpec` in thread.hpp): its
        /// width, bottom diameter, corner radius and transition angle, and
        /// per face whether its part's low (1) and high (2) end get one;
        /// empty: none.
        undercut_width: f64,
        undercut_diameter: f64,
        undercut_radius: f64,
        undercut_angle: f64,
        undercut_ends: Vec<u8>,
        /// The grooves meet the undercut as before mitcad#5242
        /// (`ThreadSpec` in thread.hpp).
        undercut_flat_ends: bool,
        /// Rounded crests and roots (mitcad#4160; `ThreadSpec` in
        /// thread.hpp): the arcs' radius, mm; 0: flat ones.
        rounding: f64,
        /// A modelled thread's faces whole (mitcad#4833; `ThreadSpec` in
        /// thread.hpp).
        whole_faces: bool,
    }

    struct PlaneOutput {
        origin: [f64; 3],
        normal: [f64; 3],
    }

    struct AxisOutput {
        origin: [f64; 3],
        direction: [f64; 3],
    }

    struct CylinderOutput {
        axis: AxisOutput,
        radius: f64,
        length: f64,
        internal: bool,
    }

    unsafe extern "C++" {
        include!("bridge/profile_feature.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;
        type Frame = crate::kernel::profile::ffi::Frame;
        type Region = crate::kernel::profile::ffi::Region;

        fn extrude_feature(
            feature: &str,
            frame: &Frame,
            regions: &[Region],
            input: &ExtrudeFeatureInput,
            bodies: &ShapeList,
        ) -> Result<SharedPtr<Shape>>;
        fn revolve(
            feature: &str,
            frame: &Frame,
            regions: &[Region],
            input: &RevolveInput,
            bodies: &ShapeList,
        ) -> Result<SharedPtr<Shape>>;
        fn hole_tool(
            feature: &str,
            input: &HoleInput,
            bodies: &ShapeList,
        ) -> Result<SharedPtr<Shape>>;
        fn modeled_thread(
            feature: &str,
            body: &Shape,
            input: &ThreadInput,
        ) -> Result<SharedPtr<Shape>>;
        /// The shell of a threaded body whose wall follows the thread
        /// (mitcad#3733; `geometry::threaded_shell` in thread.hpp).
        fn threaded_shell(
            shell: &str,
            thread: &str,
            threaded: &Shape,
            plain: &Shape,
            hollow_plain: &Shape,
            input: &ThreadInput,
            wall: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn face_plane(shape: &Shape, face: &str) -> Result<PlaneOutput>;
        fn face_cylinder(shape: &Shape, face: &str) -> Result<CylinderOutput>;
    }
}

use cxx::{SharedPtr, UniquePtr};
use mitcad_model::{
    Axis, Bound, Cylinder, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, HoleEnd, HoleShape,
    HoleSpec, KernelError, Plane, RevolveSpec, SideEnd, Target, ThreadSpec, WallLocation,
};

use mitcad_model::kernel::{BridgeMode, HolePressFit};

use super::shape::ffi::{ShapeList, new_shape_list};
use super::{Shape, occt};

/// Shapes the targets refer to, by index. Kept as shapes, not as a list of
/// the bridge, so that a call may take them to a thread of its own (a
/// tapered extrusion's, `abandonable`, mitcad#4673): a list of the bridge
/// does not go between threads, and is made where the call runs.
#[derive(Default)]
pub struct Bodies(Vec<SharedPtr<Shape>>);

impl Bodies {
    fn add(&mut self, shape: &SharedPtr<Shape>) -> Result<usize, KernelError> {
        occt(shape)?;
        let index = self.0.len();
        self.0.push(shape.clone());
        Ok(index)
    }

    /// The bridge's list of the shapes, for the call made on this thread.
    pub fn list(&self) -> UniquePtr<ShapeList> {
        let mut list = new_shape_list();
        for shape in &self.0 {
            list.pin_mut().push(shape.clone());
        }
        list
    }
}

/// No target: a side's distance (an offset for a start).
pub fn unset() -> ffi::TargetInput {
    ffi::TargetInput {
        kind: ffi::TargetKind::Unset,
        plane_origin: [0.0; 3],
        plane_normal: [0.0, 0.0, 1.0],
        body: 0,
        face: String::new(),
        extend: true,
        through: false,
        offset: 0.0,
    }
}

/// Side two as side one mirrored about the start (mitcad#6958).
pub fn mirrored() -> ffi::TargetInput {
    ffi::TargetInput {
        kind: ffi::TargetKind::Mirrored,
        ..unset()
    }
}

pub fn target(
    target: &Target<SharedPtr<Shape>>,
    offset: f64,
    bodies: &mut Bodies,
) -> Result<ffi::TargetInput, KernelError> {
    let mut input = unset();
    input.offset = offset;
    match target {
        Target::Plane(Plane { origin, normal }) => {
            input.kind = ffi::TargetKind::Plane;
            input.plane_origin = *origin;
            input.plane_normal = *normal;
        }
        Target::Face { body, face, extend } => {
            input.kind = ffi::TargetKind::Face;
            input.body = bodies.add(body)?;
            input.face = face.to_string();
            input.extend = *extend;
        }
        Target::Body { body, through } => {
            input.kind = ffi::TargetKind::Body;
            input.body = bodies.add(body)?;
            input.through = *through;
        }
    }
    Ok(input)
}

/// A target moved by its offset, its body added to `bodies`.
pub fn bound(
    bound: &Bound<SharedPtr<Shape>>,
    bodies: &mut Bodies,
) -> Result<ffi::TargetInput, KernelError> {
    target(&bound.target, bound.offset, bodies)
}

fn side(
    side: &ExtrudeSide<SharedPtr<Shape>>,
    bodies: &mut Bodies,
) -> Result<ffi::ExtrudeSideInput, KernelError> {
    let (target, distance) = match &side.end {
        SideEnd::Distance(d) => (unset(), *d),
        SideEnd::Target(b) => (bound(b, bodies)?, 0.0),
        SideEnd::Mirrored => (mirrored(), 0.0),
    };
    let (thin, wall_location, wall_thickness) = match side.thin {
        None => (false, 1, 0.0),
        Some(wall) => (
            true,
            match wall.location {
                WallLocation::Side1 => 0,
                WallLocation::Center => 1,
                WallLocation::Side2 => 2,
                WallLocation::Both => 3,
            },
            wall.thickness,
        ),
    };
    let (walls_selected, wall_faces, wall_tapers) = wall_tapers(side.walls.as_deref());
    Ok(ffi::ExtrudeSideInput {
        target,
        distance,
        taper: side.taper,
        thin,
        wall_location,
        wall_thickness,
        wall_thickness2: side.thin.map_or(0.0, |w| w.thickness2),
        walls_selected,
        wall_faces,
        wall_tapers,
    })
}

/// A side's walls leaned one by one (Taper Edges, mitcad#3910) as the
/// bridge takes them: whether they are, the faces and their angles.
pub fn wall_tapers(
    walls: Option<&[mitcad_model::kernel::WallTaper]>,
) -> (bool, Vec<String>, Vec<f64>) {
    match walls {
        None => (false, Vec::new(), Vec::new()),
        Some(walls) => (
            true,
            walls.iter().map(|w| w.face.clone()).collect(),
            walls.iter().map(|w| w.taper).collect(),
        ),
    }
}

pub fn extrude_input(
    spec: &ExtrudeFeatureSpec<'_, SharedPtr<Shape>>,
    bodies: &mut Bodies,
) -> Result<ffi::ExtrudeFeatureInput, KernelError> {
    let (start_offset, start) = match &spec.start {
        ExtrudeStart::Offset(offset) => (*offset, unset()),
        ExtrudeStart::Object(b) => (0.0, bound(b, bodies)?),
    };
    let side1 = side(&spec.side1, bodies)?;
    let side2 = match &spec.side2 {
        Some(two) => Some(side(two, bodies)?),
        None => None,
    };
    Ok(ffi::ExtrudeFeatureInput {
        direction: spec.direction,
        start_offset,
        start,
        two_sides: side2.is_some(),
        side2: side2.unwrap_or_else(|| side1.clone()),
        side1,
        direction_by_offset: spec.direction_by_offset,
    })
}

pub fn revolve_input(
    spec: &RevolveSpec<'_, SharedPtr<Shape>>,
    bodies: &mut Bodies,
) -> Result<ffi::RevolveInput, KernelError> {
    Ok(ffi::RevolveInput {
        axis_origin: spec.axis.origin,
        axis_direction: spec.axis.direction,
        angle1: spec.angle1,
        two_sides: spec.angle2.is_some(),
        angle2: spec.angle2.unwrap_or(0.0),
        target: match &spec.target {
            Some(t) => target(t, 0.0, bodies)?,
            None => unset(),
        },
    })
}

pub fn hole_input(
    spec: &HoleSpec<'_, SharedPtr<Shape>>,
    bodies: &mut Bodies,
) -> Result<ffi::HoleInput, KernelError> {
    let mut input = ffi::HoleInput {
        origins: spec.positions.iter().flat_map(|p| p.origin).collect(),
        directions: spec.positions.iter().flat_map(|p| p.direction).collect(),
        diameter: spec.diameter,
        shape: 0,
        counterbore_diameter: 0.0,
        counterbore_depth: 0.0,
        countersink_diameter: 0.0,
        countersink_angle: 0.0,
        flat: spec.tip_angle.is_none(),
        tip_angle: spec.tip_angle.unwrap_or(0.0),
        extent: 0,
        depth: 0.0,
        through: 0,
        target: unset(),
        taper: spec.taper,
        press_fit: 0,
        press_fit_count: 0,
        press_fit_inner: 0.0,
        press_fit_bore: 0.0,
        press_fit_angle: 0.0,
        print_roofs: spec.print_shape.as_ref().map_or_else(Vec::new, |print| {
            print
                .roofs
                .iter()
                .flat_map(|roof| roof.unwrap_or([0.0; 3]))
                .collect()
        }),
        print_roof_sag: spec
            .print_shape
            .as_ref()
            .and_then(|print| print.flat_roof)
            .unwrap_or(0.0),
        pocket_across_flats: 0.0,
        pocket_depth: 0.0,
        pocket_angle: 0.0,
        pocket_offset: 0.0,
        pocket_slot: 0.0,
        pocket_slot_ends: spec
            .slot_ends
            .iter()
            .flat_map(|end| [end.angle, end.roof, end.floor])
            .collect(),
        pocket_only: spec.pocket_only,
        bridging: 0,
        bridge_layer: 0.0,
        bridged: Vec::new(),
    };
    // Print bridging (mitcad#1516).
    if let Some(bridging) = &spec.bridging {
        input.bridging = match bridging.mode {
            BridgeMode::Sacrificial => 1,
            BridgeMode::Stepped => 2,
        };
        input.bridge_layer = bridging.layer;
        input.bridged = bridging.holes.iter().map(|&h| u8::from(h)).collect();
    }
    match spec.press_fit {
        None => {}
        Some(HolePressFit::Polygon {
            sides,
            inscribed,
            angle,
        }) => {
            input.press_fit = 1;
            input.press_fit_count = sides;
            input.press_fit_inner = inscribed;
            input.press_fit_angle = angle;
        }
        Some(HolePressFit::CrushRibs {
            ribs,
            tips,
            bore,
            angle,
        }) => {
            input.press_fit = 2;
            input.press_fit_count = ribs;
            input.press_fit_inner = tips;
            input.press_fit_bore = bore;
            input.press_fit_angle = angle;
        }
    }
    match spec.shape {
        HoleShape::Simple => {}
        HoleShape::Counterbore { diameter, depth } => {
            input.shape = 1;
            input.counterbore_diameter = diameter;
            input.counterbore_depth = depth;
        }
        HoleShape::Countersink { diameter, angle } => {
            input.shape = 2;
            input.countersink_diameter = diameter;
            input.countersink_angle = angle;
        }
        HoleShape::Counterdrill {
            diameter,
            depth,
            angle,
        } => {
            input.shape = 3;
            input.counterbore_diameter = diameter;
            input.counterbore_depth = depth;
            input.countersink_angle = angle;
        }
        HoleShape::NutPocket {
            across_flats,
            depth,
            angle,
            offset,
            slot,
        } => {
            input.shape = 4;
            input.pocket_across_flats = across_flats;
            input.pocket_depth = depth;
            input.pocket_angle = angle;
            input.pocket_offset = offset;
            input.pocket_slot = slot.unwrap_or(0.0);
        }
    }
    match &spec.end {
        HoleEnd::Distance(depth) => input.depth = *depth,
        HoleEnd::ThroughAll | HoleEnd::ToNext => {
            input.extent = if matches!(spec.end, HoleEnd::ToNext) {
                4
            } else {
                1
            };
            for body in &spec.bodies {
                bodies.add(body)?;
            }
            input.through = spec.bodies.len();
        }
        HoleEnd::Target(b) => {
            input.extent = 2;
            input.target = bound(b, bodies)?;
        }
        HoleEnd::OnTarget(b) => {
            input.extent = 3;
            input.target = bound(b, bodies)?;
        }
    }
    Ok(input)
}

pub fn thread_input(spec: &ThreadSpec<'_>) -> ffi::ThreadInput {
    let (length, offset, high_end) = spec.part.unwrap_or((0.0, 0.0, true));
    ffi::ThreadInput {
        faces: spec.faces.iter().map(ToString::to_string).collect(),
        pitch: spec.pitch,
        major: spec.major,
        minor: spec.minor,
        pitch_diameter: spec.pitch_diameter,
        right_handed: spec.right_handed,
        angle: spec.angle,
        full_length: spec.part.is_none(),
        length,
        offset,
        high_end,
        radial_clearance: spec.radial_clearance,
        flank_clearance: spec.flank_clearance,
        groove: spec.groove,
        chamfer: spec.chamfer.is_some(),
        chamfer_angle: spec.chamfer.as_ref().map_or(0.0, |c| c.angle),
        chamfer_diameter: spec.chamfer.as_ref().map_or(0.0, |c| c.diameter),
        chamfer_ends: spec.chamfer.as_ref().map_or_else(Vec::new, |c| {
            c.ends
                .iter()
                .enumerate()
                .map(|(i, &(low, high))| {
                    let (low_runout, high_runout) =
                        c.runouts.get(i).copied().unwrap_or((false, false));
                    u8::from(low)
                        | (u8::from(high) << 1)
                        | (u8::from(low_runout) << 2)
                        | (u8::from(high_runout) << 3)
                })
                .collect()
        }),
        taper: spec.taper.map_or(0.0, |t| t.per_length),
        taper_high_end: spec.taper.is_some_and(|t| t.high_end),
        angles: spec.face_angles.to_vec(),
        starts: spec.starts,
        flank_angle: spec.flank_angle,
        flat_ends: spec.flat_ends,
        fade_length: spec.fade.as_ref().map_or(0.0, |f| f.length),
        fade_ends: spec.fade.as_ref().map_or_else(Vec::new, |f| {
            f.ends
                .iter()
                .map(|&(low, high)| u8::from(low) | (u8::from(high) << 1))
                .collect()
        }),
        undercut_width: spec.undercut.as_ref().map_or(0.0, |u| u.width),
        undercut_diameter: spec.undercut.as_ref().map_or(0.0, |u| u.diameter),
        undercut_radius: spec.undercut.as_ref().map_or(0.0, |u| u.radius),
        undercut_angle: spec.undercut.as_ref().map_or(0.0, |u| u.angle),
        undercut_ends: spec.undercut.as_ref().map_or_else(Vec::new, |u| {
            u.ends
                .iter()
                .map(|&(low, high)| u8::from(low) | (u8::from(high) << 1))
                .collect()
        }),
        undercut_flat_ends: spec.undercut.as_ref().is_some_and(|u| u.flat_ends),
        rounding: spec.rounding,
        whole_faces: spec.whole_faces,
    }
}

pub fn plane(output: ffi::PlaneOutput) -> Plane {
    Plane {
        origin: output.origin,
        normal: output.normal,
    }
}

pub fn axis(output: &ffi::AxisOutput) -> Axis {
    Axis {
        origin: output.origin,
        direction: output.direction,
    }
}

pub fn cylinder(output: ffi::CylinderOutput) -> Cylinder {
    Cylinder {
        axis: axis(&output.axis),
        radius: output.radius,
        length: output.length,
        internal: output.internal,
    }
}
