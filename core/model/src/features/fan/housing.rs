// SPDX-License-Identifier: MIT
//! What a rotor of blades turns in (mitcad#8138): an axial fan's square
//! frame with the struts that hold its motor, and a ducted fan's duct with
//! its lip, its nozzle, the stator and the motor's housing. Both are round
//! about the shaft at the rotor's diameter and the tip gap.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use super::definition::{FanDuct, FanFrame, FanSide, FanStator, MotorMount};
use super::rotor::{REACH, Rotor, covers};
use super::solids::{Loop, Maker, along, circle, left, line, polygon, way};
use super::{FanDef, above_zero, whole};
use crate::features::Operation;
use crate::features::propeller::blade::Blade;
use crate::features::propeller::bodies::{all_blades, first_blade};
use crate::features::propeller::{
    BladeSection, BladeStation, BladeTip, Laid, PropellerDef, PropellerOutput, Rotation,
};
use crate::kernel::Kernel;
use crate::notice::said;
use crate::profile::SegmentGeometry;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};
use crate::topo::{EdgeName, FaceName};

const TOUCHES: &str = "the rotor touches its housing: move it, or make the hub, the blades or the \
                       part it touches shorter";

/// The most a strut leans from the radius.
const STEEPEST_STRUT: f64 = 75.0;

/// The disk for the motor with its struts, checked.
struct Mount {
    radius: f64,
    /// Along the shaft.
    span: [f64; 2],
    struts: u32,
    angle: f64,
}

/// An axial fan's frame, checked.
pub(super) struct Frame {
    /// Along the shaft, from the back.
    span: [f64; 2],
    /// Of the round opening.
    pub(super) duct: f64,
    wall: f64,
    corner: Option<f64>,
    inlet: Option<f64>,
    holes: Option<[f64; 2]>,
    mount: Option<Mount>,
}

impl Frame {
    pub(super) fn new(
        values: &FanDef<f64>,
        frame: &FanFrame<f64>,
        rotor: &Rotor,
        gap: f64,
    ) -> Result<Self, String> {
        let half = 0.5 * above_zero(frame.size, "the frame's size must be greater than zero")?;
        let depth = above_zero(frame.depth, "the frame's depth must be greater than zero")?;
        if !frame.inset.is_finite() {
            return Err("the rotor's inset must be a number".to_owned());
        }
        let duct = 0.5 * values.diameter + gap;
        let wall = half - duct;
        if wall <= 0.0 {
            return Err(said(
                "the rotor and its gap do not fit into the frame: use a larger frame or a smaller \
                 rotor",
                format!(
                    "the opening is {} mm wide, the frame {} mm",
                    2.0 * duct,
                    frame.size
                ),
            ));
        }
        let front = rotor.hub.span[1] + frame.inset;
        let span = [front - depth, front];
        let corner = match frame.corner_radius {
            Some(radius) => {
                above_zero(
                    radius,
                    "the frame's corner radius must be greater than zero: leave it out for sharp \
                     corners",
                )?;
                // The opening stays inside the rounded corner too.
                if radius >= half || 2f64.sqrt() * (half - radius) + radius <= duct {
                    return Err(
                        "the frame's corners are too round: use a smaller radius".to_owned()
                    );
                }
                Some(radius)
            }
            None => None,
        };
        let holes = match (frame.hole_spacing, frame.hole_diameter) {
            (Some(spacing), Some(diameter)) => {
                above_zero(diameter, "the frame's holes must be greater than zero")?;
                check_holes(half, duct, corner.unwrap_or(0.0), [spacing, diameter])?;
                Some([spacing, diameter])
            }
            (None, None) => None,
            _ => {
                return Err(
                    "the frame's holes need both their spacing and their diameter".to_owned(),
                );
            }
        };
        let inlet = match frame.inlet_radius {
            Some(radius) => {
                above_zero(
                    radius,
                    "the inlet's radius must be greater than zero: leave it out for a sharp edge",
                )?;
                let free = holes.map_or(f64::INFINITY, |[spacing, diameter]| {
                    0.5f64.sqrt() * spacing - 0.5 * diameter - duct
                });
                if radius >= wall.min(free).min(depth) {
                    return Err(
                        "the inlet's radius is larger than the frame has room for: use a smaller \
                         one"
                        .to_owned(),
                    );
                }
                Some(radius)
            }
            None => None,
        };
        let mount = match &values.mount {
            Some(mount) => Some(Mount::new(values, mount, rotor, span, duct)?),
            None => None,
        };
        Ok(Self {
            span,
            duct,
            wall,
            corner,
            inlet,
            holes,
            mount,
        })
    }

    fn outline(&self) -> Loop {
        let half = self.duct + self.wall;
        const SIDES: [&str; 4] = ["frame_side1", "frame_side2", "frame_side3", "frame_side4"];
        let Some(r) = self.corner else {
            return polygon(&[
                (SIDES[0], [half, -half]),
                (SIDES[1], [half, half]),
                (SIDES[2], [-half, half]),
                (SIDES[3], [-half, -half]),
            ]);
        };
        let c = half - r;
        let mut outline = Vec::with_capacity(8);
        for (i, side) in SIDES.iter().enumerate() {
            // The side to the right, turned to the others.
            let turn = |[x, y]: [f64; 2]| match i {
                0 => [x, y],
                1 => [-y, x],
                2 => [-x, -y],
                _ => [y, -x],
            };
            outline.push(line(side, turn([half, -c]), turn([half, c])));
            let start_angle = FRAC_PI_2 * i as f64;
            outline.push((
                format!("frame_corner{}", i + 1),
                SegmentGeometry::Arc {
                    center: turn([c, c]),
                    radius: r,
                    start_angle,
                    end_angle: start_angle + FRAC_PI_2,
                },
            ));
        }
        outline
    }

    pub(super) fn solid<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        values: &FanDef<f64>,
    ) -> Result<K::Shape, String> {
        const NOT_JOINED: &str = "the struts could not be joined with the frame: change their \
                                  count, width or lean";
        // The opening's seam between two struts.
        let seam = self
            .mount
            .as_ref()
            .map_or(FRAC_PI_4, |mount| PI / f64::from(mount.struts));
        let mut loops = vec![
            self.outline(),
            vec![(
                "duct".to_owned(),
                SegmentGeometry::Circle {
                    center: [0.0; 2],
                    radius: self.duct,
                    start: seam,
                },
            )],
        ];
        if let Some([spacing, diameter]) = self.holes {
            let c = 0.5 * spacing;
            for (i, center) in (1..).zip([[c, c], [-c, c], [-c, -c], [c, -c]]) {
                loops.push(circle(&format!("frame_hole{i}"), center, 0.5 * diameter));
            }
        }
        let mut body = maker.prism(loops, 0.0, self.span, ["frame_back", "frame_front"])?;
        if let Some(radius) = self.inlet {
            body = maker.rounded(
                &body,
                ["duct", "frame_front"],
                radius,
                "the inlet could not be rounded: use a smaller radius",
            )?;
            let edge = EdgeName::new(maker.name("duct"), maker.name("frame_front"));
            body = maker.renamed(
                &body,
                &[(FaceName::fillet(maker.feature, edge), maker.name("inlet"))],
            )?;
        }
        if let (Some(mount), Some(given)) = (&self.mount, &values.mount) {
            let struts = self.struts(maker, mount, given)?;
            body = maker.joined(body, &[struts], NOT_JOINED)?;
            maker.has(
                &body,
                (1..=mount.struts).flat_map(|i| [1, 2].map(|side| format!("strut{i}_side{side}"))),
                NOT_JOINED,
            )?;
        }
        Ok(body)
    }

    /// The disk with its struts, which end halfway into the frame's wall.
    fn struts<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        mount: &Mount,
        given: &MotorMount<f64>,
    ) -> Result<K::Shape, String> {
        const APART: &str = "the struts do not hold the motor mount: change their width or lean";
        let mut body = maker.cylinder(
            [0.0; 2],
            mount.radius,
            mount.span,
            PI / f64::from(mount.struts),
            ["mount_back", "mount_front", "mount"],
        )?;
        let half = 0.5 * given.strut_width;
        for i in 0..mount.struts {
            let out = TAU * f64::from(i) / f64::from(mount.struts);
            let edge = along([0.0; 2], way(out), mount.radius);
            let run = way(out + mount.angle);
            // From where it is nearest to the shaft, out of the frame.
            let start = along(edge, run, -mount.radius * mount.angle.cos());
            let end = along(edge, run, 2.0 * (self.duct + self.wall));
            let side = left(run);
            let name = |part: &str| format!("strut{}_{part}", i + 1);
            let corners = [
                along(start, side, -half),
                along(end, side, -half),
                along(end, side, half),
                along(start, side, half),
            ];
            let names = ["side1", "end", "side2", "start"].map(name);
            let outline: Vec<(&str, [f64; 2])> =
                names.iter().map(String::as_str).zip(corners).collect();
            let bar = maker.prism(
                vec![polygon(&outline)],
                0.0,
                mount.span,
                [&name("back"), &name("front")],
            )?;
            body = maker.joined(body, &[bar], APART)?;
        }
        // Also where the inlet is rounded beside them.
        let into = match given.side {
            FanSide::Front => 0.5 * (self.wall + self.inlet.unwrap_or(0.0)),
            FanSide::Back => 0.5 * self.wall,
        };
        let within = maker.cylinder(
            [0.0; 2],
            self.duct + into,
            [mount.span[0] - REACH, mount.span[1] + REACH],
            PI / f64::from(mount.struts),
            ["strut_back", "strut_front", "strut_ends"],
        )?;
        let mut parts = maker.common(&body, &within, APART)?;
        if parts.len() != 1 {
            return Err(APART.to_owned());
        }
        let body = parts.remove(0);
        match given.bore_diameter {
            Some(diameter) => {
                let hole = maker.cylinder(
                    [0.0; 2],
                    0.5 * diameter,
                    [mount.span[0] - REACH, mount.span[1] + REACH],
                    0.0,
                    ["mount_bore_back", "mount_bore_front", "mount_bore"],
                )?;
                maker.cut(body, &[hole], APART)
            }
            None => Ok(body),
        }
    }
}

/// The frame's screw holes lie in its corners, between the opening, the
/// outside and the corners' rounding.
fn check_holes(
    half: f64,
    duct: f64,
    corner: f64,
    [spacing, diameter]: [f64; 2],
) -> Result<(), String> {
    let (at, hole) = (0.5 * spacing, 0.5 * diameter);
    if 2f64.sqrt() * at - hole <= duct {
        return Err(
            "the frame's holes run into its opening: use a wider spacing or smaller holes"
                .to_owned(),
        );
    }
    let round = half - corner;
    let outside = if at > round {
        2f64.sqrt() * (at - round) + hole >= corner
    } else {
        at + hole >= half
    };
    if outside {
        return Err(
            "the frame's holes run out of its corners: use a closer spacing, smaller holes or \
             less rounded corners"
                .to_owned(),
        );
    }
    Ok(())
}

impl Mount {
    fn new(
        values: &FanDef<f64>,
        mount: &MotorMount<f64>,
        rotor: &Rotor,
        frame: [f64; 2],
        duct: f64,
    ) -> Result<Self, String> {
        let radius = 0.5
            * above_zero(
                mount.diameter,
                "the motor mount's diameter must be greater than zero",
            )?;
        if radius >= duct {
            return Err("the motor mount is larger than the frame's opening".to_owned());
        }
        let thickness = above_zero(
            mount.thickness,
            "the motor mount's thickness must be greater than zero",
        )?;
        if thickness > frame[1] - frame[0] {
            return Err("the motor mount is thicker than the frame is deep".to_owned());
        }
        let struts = whole(mount.struts, 1, 24, "the number of struts")?;
        let width = above_zero(
            mount.strut_width,
            "the struts' width must be greater than zero",
        )?;
        let lean = mount.strut_angle.unwrap_or(0.0);
        if !lean.is_finite() || lean.abs() > STEEPEST_STRUT.to_radians() {
            return Err(format!(
                "the struts lean by {STEEPEST_STRUT} degrees at most, either way"
            ));
        }
        // The strut's inner end lies in the disk.
        if radius * lean.sin().abs() + 0.5 * width >= radius {
            return Err(
                "the struts are too wide for the motor mount or lean too far: use a larger mount \
                 or narrower struts"
                    .to_owned(),
            );
        }
        if let Some(bore) = mount.bore_diameter {
            above_zero(
                bore,
                "the motor mount's hole must be greater than zero: leave it out for none",
            )?;
            if 0.5 * bore >= radius {
                return Err("the hole in the motor mount is larger than the mount".to_owned());
            }
        }
        let span = match mount.side {
            FanSide::Front => [frame[1] - thickness, frame[1]],
            FanSide::Back => [frame[0], frame[0] + thickness],
        };
        let [back, front] = rotor.reach();
        if front > span[0] && back < span[1] {
            return Err(said(
                TOUCHES,
                format!(
                    "the rotor is from {back} to {front} mm along the shaft, the motor mount from \
                     {} to {} mm",
                    span[0], span[1]
                ),
            ));
        }
        Ok(Self {
            radius,
            span,
            struts,
            angle: values.rotation.sign() * lean,
        })
    }
}

/// The stator with its motor housing, checked.
struct Stator {
    laid: Laid,
    /// The motor housing along the shaft, from the end of its cylinder.
    span: [f64; 2],
    radius: f64,
    tail: f64,
    /// The motor's room: its radius and its floor.
    room: Option<[f64; 2]>,
}

impl Stator {
    /// The vanes as a propeller's blades: against the rotor's hand, their
    /// chord's angle to the shaft the rest of a right angle.
    fn new(
        values: &FanDef<f64>,
        given: &FanStator<f64>,
        rotor: &Rotor,
        duct: f64,
    ) -> Result<Self, String> {
        let diameter = above_zero(
            given.housing_diameter,
            "the motor housing's diameter must be greater than zero",
        )?;
        let length = above_zero(
            given.housing_length,
            "the motor housing's length must be greater than zero",
        )?;
        above_zero(
            given.gap,
            "the gap between the rotor and the stator must be greater than zero",
        )?;
        let radius = 0.5 * diameter;
        if radius >= duct {
            return Err("the motor housing is larger than the duct".to_owned());
        }
        let front = rotor.hub.span[0] - given.gap;
        let span = [front - length, front];
        let tail = match given.tail_length {
            Some(tail) => above_zero(
                tail,
                "the tail cone's length must be greater than zero: leave it out for a flat end",
            )?,
            None => 0.0,
        };
        let room = match (given.motor_diameter, given.motor_length) {
            (Some(motor), Some(deep)) => {
                above_zero(motor, "the motor's diameter must be greater than zero")?;
                above_zero(deep, "the motor's length must be greater than zero")?;
                if motor >= diameter || deep >= length {
                    return Err(
                        "the motor does not fit into its housing: make the housing larger or \
                         longer than the motor"
                            .to_owned(),
                    );
                }
                Some([0.5 * motor, front - deep])
            }
            (None, None) => None,
            _ => {
                return Err("the motor needs both its diameter and its length".to_owned());
            }
        };
        let count = whole(given.count, 1, 60, "the number of stator blades")?;
        let chord = above_zero(given.chord, "the stator's chord must be greater than zero")?;
        let thickness = above_zero(
            given.thickness,
            "the stator's thickness must be greater than zero",
        )?;
        for angle in [given.hub_angle, given.tip_angle] {
            if !angle.is_finite() || angle >= FRAC_PI_2 || angle <= -0.2 * FRAC_PI_2 {
                return Err(
                    "the stator's angle to the shaft must be above -18 and below 90 degrees"
                        .to_owned(),
                );
            }
        }
        if chord * given.hub_angle.cos() >= length {
            return Err(
                "the motor housing is too short for the stator: use a longer housing or a shorter \
                 chord"
                    .to_owned(),
            );
        }
        let vane = |id: &str, radius: f64, angle: f64| BladeStation {
            id: id.to_owned(),
            name: None,
            radius: Some(radius),
            radius_ratio: None,
            section: BladeSection::Plate {
                chord,
                thickness,
                camber_ratio: given.camber_ratio,
                camber_position_ratio: None,
            },
            blade_angle: Some(FRAC_PI_2 - angle),
            sweep: None,
            lean: None,
        };
        let wall = values.duct.as_ref().map_or(0.0, |duct| duct.wall);
        let end = duct + 0.5 * wall;
        let def = PropellerDef {
            plane: None,
            center: Default::default(),
            start_angle: None,
            rotation: match values.rotation {
                Rotation::Clockwise => Rotation::Counterclockwise,
                Rotation::Counterclockwise => Rotation::Clockwise,
            },
            used_as: Default::default(),
            diameter: 2.0 * end,
            count: f64::from(count),
            hub_diameter: diameter,
            hub_length: length,
            bore_diameter: None,
            profile: Box::new(AirfoilProfile::from_designation("0012")?),
            stations: vec![
                vane("s1", radius, given.hub_angle),
                vane("s2", end, given.tip_angle),
            ],
            pitch: None,
            twist_axis_ratio: Some(0.5),
            trailing_edge: TrailingEdge::Standard,
            tip: BladeTip::Cylindrical,
            least_thickness: None,
            transition: None,
            blend_radius: None,
            output: PropellerOutput::Joined,
            operation: Operation::NewBody,
            participants: Vec::new(),
            at: None,
            links: Default::default(),
        };
        let laid = Blade::vanes(&def).and_then(Laid::of).map_err(|detail| {
            said(
                "the stator's blades cannot be made: change their number, chord, thickness or \
                 angles, or the motor housing",
                detail,
            )
        })?;
        Ok(Self {
            laid,
            span,
            radius,
            tail,
            room,
        })
    }

    fn middle(&self) -> f64 {
        0.5 * (self.span[0] + self.span[1])
    }

    /// The vanes along the shaft.
    fn vanes(&self) -> [f64; 2] {
        covers(&self.laid.blade, [0.0, 1.0]).map(|z| z + self.middle())
    }

    /// How thick the motor housing with its tail is at `z`; 0 past its end.
    fn thick_at(&self, z: f64) -> f64 {
        let past = self.span[0] - z;
        if past <= 0.0 {
            self.radius
        } else if past < self.tail {
            self.radius * (1.0 - past / self.tail)
        } else {
            0.0
        }
    }
}

/// The straight piece between two corners where they are two.
fn piece(outline: &mut Loop, name: &str, from: [f64; 2], to: [f64; 2]) {
    if (to[0] - from[0]).hypot(to[1] - from[1]) > 1e-6 {
        outline.push(line(name, from, to));
    }
}

/// A ducted fan's duct with what is in it, checked.
pub(super) struct Ducting {
    /// Along the shaft, from the outlet.
    span: [f64; 2],
    pub(super) duct: f64,
    wall: f64,
    lip: Option<f64>,
    /// Where the nozzle begins and how wide it ends.
    nozzle: Option<[f64; 2]>,
    stator: Option<Stator>,
}

impl Ducting {
    pub(super) fn new(
        values: &FanDef<f64>,
        given: &FanDuct<f64>,
        rotor: &Rotor,
        gap: f64,
    ) -> Result<Self, String> {
        let duct = 0.5 * values.diameter + gap;
        let wall = above_zero(given.wall, "the duct's wall must be greater than zero")?;
        let length = above_zero(given.length, "the duct's length must be greater than zero")?;
        if !given.front.is_finite() {
            return Err("the duct's front must be a number".to_owned());
        }
        let span = [given.front - length, given.front];
        let lip = match given.lip_radius {
            Some(radius) => Some(above_zero(
                radius,
                "the inlet lip's radius must be greater than zero: leave it out for a sharp edge",
            )?),
            None => None,
        };
        let stator = match &values.stator {
            Some(stator) => Some(Stator::new(values, stator, rotor, duct)?),
            None => None,
        };
        let rim = rotor.rim();
        if span[1] - lip.unwrap_or(0.0) < rim[1] {
            return Err(said(
                "the duct's round part begins behind the front of the blades' tips: make the duct \
                 longer in front or its lip smaller",
                format!("the tips reach {} mm in front of the middle", rim[1]),
            ));
        }
        // Everything that has to lie in the straight part, from behind.
        let mut inside = rim[0];
        if let Some(stator) = &stator {
            let vanes = stator.vanes();
            // At every radius the rotor is in front of the stator.
            if vanes[1] >= rotor.blades[0] {
                return Err(said(
                    TOUCHES,
                    format!(
                        "the blades reach back to {} mm, the stator forward to {} mm",
                        rotor.blades[0], vanes[1]
                    ),
                ));
            }
            inside = inside.min(vanes[0]);
        }
        let nozzle = match &values.nozzle {
            Some(nozzle) => {
                let long = above_zero(
                    nozzle.length,
                    "the nozzle's length must be greater than zero",
                )?;
                let share = above_zero(
                    nozzle.area_ratio,
                    "the nozzle's area must be greater than zero",
                )?;
                let hub = rotor.hub.radius;
                let swept = 0.25 * values.diameter * values.diameter - hub * hub;
                let core = stator.as_ref().map_or(0.0, |s| s.thick_at(span[0]));
                let end = (share * swept + core * core).sqrt();
                let begin = span[0] + long;
                if let Some(stator) = &stator {
                    for i in 0..=64 {
                        let part = f64::from(i) / 64.0;
                        let wide = duct + part * (end - duct);
                        if wide <= stator.thick_at(begin - part * long) {
                            return Err(
                                "the nozzle runs into the motor housing or its tail cone: use a \
                                 longer duct, a shorter tail or a larger area"
                                    .to_owned(),
                            );
                        }
                    }
                }
                Some([begin, end])
            }
            None => None,
        };
        let straight = nozzle.map_or(span[0], |[begin, _]| begin);
        if straight > inside {
            return Err(said(
                "the duct is too short behind: its nozzle or its end lies in front of the blades' \
                 or the stator's rear end",
                format!("the straight part ends at {straight} mm, they at {inside} mm"),
            ));
        }
        let ducting = Self {
            span,
            duct,
            wall,
            lip,
            nozzle,
            stator,
        };
        if values.wires.is_some() {
            ducting.check_wires(values)?;
        }
        Ok(ducting)
    }

    /// What the air has at the outlet, round what reaches into it.
    pub(super) fn outlet_area(&self) -> f64 {
        let back = self.span[0];
        let core = self.stator.as_ref().map_or(0.0, |s| s.thick_at(back));
        let end = self.nozzle.map_or(self.duct, |[_, end]| end);
        PI * (end * end - core * core)
    }

    /// The opening for the wires lies between the first two vanes.
    fn check_wires(&self, values: &FanDef<f64>) -> Result<(), String> {
        let (Some(wires), Some(stator)) = (&values.wires, &self.stator) else {
            return Err("the opening for the wires needs a stator to go through".to_owned());
        };
        let width = above_zero(
            wires.width,
            "the width of the opening for the wires must be greater than zero",
        )?;
        let length = above_zero(
            wires.length,
            "the length of the opening for the wires must be greater than zero",
        )?;
        let blade = &stator.laid.blade;
        // The vane beside it, in the opening's own coordinates.
        let away = PI / f64::from(blade.count);
        let (sin, cos) = away.sin_cos();
        let way = blade.end() - blade.hub_radius;
        let meets = (0..=64)
            .flat_map(|i| blade.round_at(blade.hub_radius + way * f64::from(i) / 64.0))
            .any(|[r, x, z]| {
                // Both sides of it, for the vane before and the one after.
                [x, -x].iter().any(|x| {
                    let (out, across) = (r * cos - x * sin, r * sin + x * cos);
                    out > 0.0 && across <= 0.5 * width && z.abs() <= 0.5 * length
                })
            });
        if meets {
            return Err(
                "the opening for the wires cuts into the stator's blades: make it narrower or \
                 shorter, or use fewer blades"
                    .to_owned(),
            );
        }
        if length >= stator.span[1] - stator.span[0] {
            return Err(
                "the opening for the wires is longer than the motor housing: make it shorter"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The duct's section, (from the shaft, along it).
    fn section(&self) -> Loop {
        let (r, wall, [back, front]) = (self.duct, self.wall, self.span);
        let mut points: Vec<(&str, [f64; 2])> = Vec::new();
        // From the outlet's inner edge round the outside to the front.
        match self.nozzle {
            Some([begin, end]) => {
                let slope = (r - end) / (begin - back);
                let across = wall * slope.hypot(1.0);
                points.push(("duct_back", [end, back]));
                points.push(("nozzle_outside", [end + across, back]));
                let bend = if slope.abs() < 1e-9 {
                    begin
                } else {
                    begin - (across - wall) / slope
                };
                points.push(("duct_outside", [r + wall, bend]));
            }
            None => {
                points.push(("duct_back", [r, back]));
                points.push(("duct_outside", [r + wall, back]));
            }
        }
        let mut outline = Vec::new();
        for pair in points.windows(2) {
            outline.push(line(pair[0].0, pair[0].1, pair[1].1));
        }
        let outside = points[points.len() - 1].1;
        let lip = self.lip.unwrap_or(0.0);
        let inner = [r, front - lip];
        if lip > 0.0 {
            let center = [r + lip, front - lip];
            if lip > wall + 1e-6 {
                // Turned outward, as thick as the wall.
                piece(
                    &mut outline,
                    "duct_outside",
                    outside,
                    [r + wall, front - lip],
                );
                outline.push((
                    "lip_outside".to_owned(),
                    SegmentGeometry::Arc {
                        center,
                        radius: lip - wall,
                        start_angle: FRAC_PI_2,
                        end_angle: PI,
                    },
                ));
                let edge = [r + lip, front - wall];
                outline.push(line("lip_edge", edge, [r + lip, front]));
            } else {
                // A lip as wide as the wall, or a little wider, leaves no
                // flat front.
                let top = [r + wall.max(lip), front];
                piece(&mut outline, "duct_outside", outside, top);
                piece(&mut outline, "duct_front", top, [r + lip, front]);
            }
            outline.push((
                "lip".to_owned(),
                SegmentGeometry::Arc {
                    center,
                    radius: lip,
                    start_angle: FRAC_PI_2,
                    end_angle: PI,
                },
            ));
        } else {
            outline.push(line("duct_outside", outside, [r + wall, front]));
            outline.push(line("duct_front", [r + wall, front], inner));
        }
        match self.nozzle {
            Some([begin, end]) => {
                if inner[1] - begin > 1e-6 {
                    outline.push(line("duct", inner, [r, begin]));
                }
                outline.push(line("nozzle", [r, begin], [end, back]));
            }
            None => outline.push(line("duct", inner, [r, back])),
        }
        outline
    }

    pub(super) fn solid<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        values: &FanDef<f64>,
    ) -> Result<K::Shape, String> {
        const NOT_JOINED: &str = "the stator could not be joined with the duct: change its angles \
                                  or its number of blades";
        const PARTS: [&str; 5] = ["upper", "lower", "trailing_edge", "core", "tip"];
        let Some(stator) = &self.stator else {
            return maker.spun(self.section(), FRAC_PI_4);
        };
        let count = stator.laid.blade.count;
        // The seams between two vanes.
        let seam = PI / f64::from(count);
        let duct = maker.spun(self.section(), seam)?;
        let [back, front] = stator.span;
        let radius = stator.radius;
        let mut core = vec![
            line("motor_housing", [radius, back], [radius, front]),
            line("motor_housing_front", [radius, front], [0.0, front]),
        ];
        if stator.tail > 0.0 {
            let end = back - stator.tail;
            core.push(line("", [0.0, front], [0.0, end]));
            core.push(line("tail", [0.0, end], [radius, back]));
        } else {
            core.push(line("", [0.0, front], [0.0, back]));
            core.push(line("motor_housing_back", [0.0, back], [radius, back]));
        }
        let core = maker.spun(core, seam)?;
        let frame = maker.at(stator.middle(), 0.0);
        let first = first_blade(maker.kernel, maker.feature, &frame, &stator.laid)?;
        let vanes = all_blades(maker.kernel, maker.feature, &frame, &stator.laid, first)?;
        let mut named = Vec::with_capacity(vanes.len());
        for (number, vane) in (1..).zip(&vanes) {
            let pairs = maker.pairs(
                [&format!("blade{number}_"), &format!("vane{number}_")],
                &PARTS,
            );
            named.push(maker.renamed(vane, &pairs)?);
        }
        let held = maker.joined(core, &named, NOT_JOINED)?;
        let mut body = maker.joined(duct, &[held], NOT_JOINED)?;
        maker.has(
            &body,
            (1..=count).flat_map(|i| ["upper", "lower"].map(|side| format!("vane{i}_{side}"))),
            NOT_JOINED,
        )?;
        let mut tools = Vec::new();
        if let Some([room, floor]) = stator.room {
            tools.push(maker.cylinder(
                [0.0; 2],
                room,
                [floor, front + REACH],
                seam,
                ["motor_floor", "motor_open", "motor_room"],
            )?);
        }
        if let Some(wires) = &values.wires {
            // From inside the motor's room, or from the air round a housing
            // without one, out of the duct.
            let from = stator
                .room
                .map_or(0.5 * (radius + self.duct), |[room, _]| 0.5 * room);
            let to = self.duct + self.wall + REACH;
            let half = 0.5 * wires.width;
            let outline = polygon(&[
                ("wires_side1", [from, -half]),
                ("wires_end", [to, -half]),
                ("wires_side2", [to, half]),
                ("wires_start", [from, half]),
            ]);
            let middle = stator.middle();
            tools.push(maker.prism(
                vec![outline],
                seam,
                [middle - 0.5 * wires.length, middle + 0.5 * wires.length],
                ["wires_back", "wires_front"],
            )?);
        }
        body = maker.cut(
            body,
            &tools,
            "the motor's room or the opening for its wires cuts the housing apart: make it smaller",
        )?;
        Ok(body)
    }
}
