// SPDX-License-Identifier: MIT
//! Split for the print bed (mitcad#2691; reference/solid-features.md "Split for the print
//! bed"): a body larger than the printer's bed cut into pieces that each
//! fit it, joined by connectors of MitCad's own design.
//!
//! **Where it is cut.** The body is laid on the bed by its print
//! orientation (mitcad#2942, `document/print_bed.rs`): its direction down,
//! or its print bed face's outward normal, turned straight down (−Z) about
//! the axis square to both, as the 3D print export turns it; a body
//! without one lies as the design has it (its −Z down). The box of the
//! body as it lies is split into equal pieces along its axes, as few as
//! fit the bed less the margin on every side: each piece may lie turned
//! 90° on the bed, and along the bed's Z the body is cut only when it is
//! higher than the bed's height. Positions given by the user (`cuts`,
//! distances from the body's lowest side along the axes of the body as it
//! lies) are used as they are; a piece still larger than the bed warns.
//! The pieces and connector parts are made as the body lies and turned
//! back into its place in the design; each takes the body's print
//! orientation as a direction (`document/bed_split.rs`). The bed is the
//! definition's (`bed_x`, `bed_y`, `bed_z`) or the design's printer's
//! ([`EvalContext::print_volume`]), else the default plate.
//!
//! **Connectors.** Each pair of pieces that meet at a cut gets connectors
//! spread along the longer side of the face they share: `pins` (a hole in
//! each piece, the clearance wider and deeper, and a pin of its own as a
//! body) or `dovetail` (a tenon of the lower piece through the body along
//! the face's shorter side, in a socket of the upper one the clearance
//! larger). A connector is placed where the body has material around it
//! ([`Kernel::points_inside`]), else moved a little, else left out with a
//! warning.
//!
//! **Bodies.** The body is removed; the pieces are `<feature>.b0`, … in
//! the order of their boxes, the connector parts `<feature>.b1000`, …
//! ([`CONNECTOR_BASE`]); the document names them after the body
//! (`document/bed_split.rs`), and counts the pieces that are alike on a
//! print plate.
//!
//! **By Plane** (mitcad#3779, `split_for_bed/plane.rs`): with `plane` the
//! body is cut once at that plane, also when it fits the bed, and joined
//! by a connector at each of `points` along the plane's normal (`flip`
//! turns them round); a point without material around its connector is
//! left out with a warning that marks it, never moved. The plane is where
//! the user says in the design, so the body is not laid by its print
//! orientation for that cut; its pieces and pins still take the body's
//! orientation as a direction (mitcad#2942, `document/bed_split.rs`).

mod plane;

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::str::FromStr;

use mitcad_model_base::internal::transform::rotation_between;
use serde::{Deserialize, Serialize};

use super::cut_walls::CutWalls;
use super::finger_joint::polygon;
use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::SurfaceGeometry;
use crate::document::PrintOrientation;
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, BoundingBox, ExtrudeSpec, Kernel, ToolInput};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::topo::FaceName;
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

/// The index of the first connector part's body (`<feature>.b1000`): the
/// pieces are numbered from 0 below it.
pub const CONNECTOR_BASE: u32 = 1000;
/// Kept free on every side of the bed by default, mm.
pub const DEFAULT_MARGIN: f64 = 5.0;
/// The connectors' fit on each side by default, mm (the printed fit
/// `connector_clearance`).
pub const DEFAULT_CLEARANCE: f64 = 0.15;
/// The plate of a design without a printer with a bed size, mm.
pub const DEFAULT_BED: [f64; 2] = [256.0, 256.0];
/// The most pieces a body is split into.
pub const MAX_PIECES: usize = 64;
/// The most connectors on one shared face.
pub const MAX_CONNECTORS: usize = 20;
/// How far a piece may lie from another to be alike, mm
/// ([`Kernel::rigid_copies`]).
pub const COPY_TOLERANCE: f64 = 0.01;
/// Pieces whose sides lie this close meet, mm.
const TOUCH: f64 = 0.01;
/// The thinnest shared face that takes pins of the default size, mm.
const THINNEST_FOR_PINS: f64 = 5.0;
/// A dovetail's flanks widen by this angle on each side, degrees.
const FLARE_DEGREES: f64 = 15.0;
/// The deepest dovetail of the default size, mm: the room an automatic
/// split leaves for one.
const DEEPEST_DOVETAIL: f64 = 12.0;
/// How far a tool reaches past the cut into the piece it does not change,
/// mm, so that it overlaps rather than touches.
const OVERLAP: f64 = 0.5;
/// The axes' names in messages.
const AXES: [&str; 3] = ["X", "Y", "Z"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SplitForBedDef<P = ParamId> {
    /// The body to split.
    pub body: BodyUid,
    /// The bed's size along its X; with `bed_y`, else the printer's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bed_x: Option<P>,
    /// The bed's size along its Y; with `bed_x`, else the printer's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bed_y: Option<P>,
    /// The highest print; else the printer's, else no limit.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bed_z: Option<P>,
    /// Kept free on every side of the bed; default [`DEFAULT_MARGIN`].
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub margin: Option<P>,
    /// The cuts by the user; none: automatic.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub cuts: Option<BedCuts<P>>,
    #[serde(default, skip_serializing_if = "Connector::is_pins")]
    pub connector: Connector,
    /// Connectors on each shared face; default from its size.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub count: Option<P>,
    /// A pin's diameter or a dovetail's depth; default from the face.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub size: Option<P>,
    /// A pin's length; default 3 times its size.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// The fit on each side; default [`DEFAULT_CLEARANCE`].
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    /// By Plane (mitcad#3779): the plane the body is cut at, once, whether
    /// or not it fits the bed; none: cut to fit the bed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// By Plane: a connector at each point, projected onto the plane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<GeomRef>,
    /// By Plane: the connectors point against the plane's normal.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
}

/// Cut positions given by the user: along each axis, the distances of the
/// cuts from the body's lowest side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct BedCuts<P = ParamId> {
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub x: Vec<P>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub y: Vec<P>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub z: Vec<P>,
}

impl<P> BedCuts<P> {
    /// Converts the positions; slots `cuts.x.0`, ….
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BedCuts<Q>, E> {
        let mut axis = |name: &str, values: &[P]| -> Result<Vec<Q>, E> {
            values
                .iter()
                .enumerate()
                .map(|(i, value)| f(&format!("cuts.{name}.{i}"), value))
                .collect()
        };
        let x = axis("x", &self.x)?;
        let y = axis("y", &self.y)?;
        let z = axis("z", &self.z)?;
        Ok(BedCuts { x, y, z })
    }
}

fn map_cuts<P, Q, E>(
    cuts: &Option<BedCuts<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<BedCuts<Q>>, E> {
    cuts.as_ref().map(|c| c.map_params(f)).transpose()
}

/// What joins the pieces at a cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connector {
    /// Plain cuts.
    None,
    /// Holes in both pieces and a separate printed pin in each pair.
    #[default]
    Pins,
    /// A dovetail tenon of one piece in a socket of the other.
    Dovetail,
}

impl Connector {
    fn is_pins(&self) -> bool {
        *self == Connector::Pins
    }
}

impl<P> SplitForBedDef<P> {
    pub const TYPE: &'static str = "split_for_bed";
    pub const BASE_NAME: &'static str = "SplitForBed";

    map_params! {
        SplitForBedDef {
            body: copy,
            bed_x: option,
            bed_y: option,
            bed_z: option,
            margin: option,
            cuts: with(map_cuts),
            connector: copy,
            count: option,
            size: option,
            length: option,
            clearance: option,
            plane: clone,
            points: clone,
            flip: copy,
        }
    }
}

/// The definition's values, checked.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
    /// The bed given in the definition.
    bed: Option<[f64; 2]>,
    height: Option<f64>,
    margin: f64,
    cuts: Option<[Vec<f64>; 3]>,
    connector: Connector,
    count: Option<usize>,
    size: Option<f64>,
    length: Option<f64>,
    clearance: f64,
}

fn optional(
    id: Option<ParamId>,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<Option<f64>, String> {
    id.map(value).transpose()
}

/// The values that must be above zero.
#[derive(Debug, Clone, Copy)]
enum Positive {
    BedX,
    BedY,
    Height,
    Size,
    Length,
}

/// A value that must be above zero; one whole message for each.
fn above_zero(value: Option<f64>, which: Positive) -> Result<Option<f64>, String> {
    match value {
        Some(v) if !v.is_finite() || v <= 0.0 => {
            let v = mm(v);
            Err(match which {
                Positive::BedX => {
                    format!("the bed's size along X must be greater than zero, got {v}")
                }
                Positive::BedY => {
                    format!("the bed's size along Y must be greater than zero, got {v}")
                }
                Positive::Height => format!("the bed's height must be greater than zero, got {v}"),
                Positive::Size => {
                    format!("the connectors' size must be greater than zero, got {v}")
                }
                Positive::Length => format!("the pins' length must be greater than zero, got {v}"),
            })
        }
        other => Ok(other),
    }
}

impl Settings {
    fn new(
        def: &SplitForBedDef,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    ) -> Result<Self, String> {
        let bed_x = above_zero(optional(def.bed_x, value)?, Positive::BedX)?;
        let bed_y = above_zero(optional(def.bed_y, value)?, Positive::BedY)?;
        let bed = match (bed_x, bed_y) {
            (Some(x), Some(y)) => Some([x, y]),
            (None, None) => None,
            _ => {
                return Err(
                    "give the bed's size along both X and Y, or neither (the printer's)".to_owned(),
                );
            }
        };
        let height = above_zero(optional(def.bed_z, value)?, Positive::Height)?;
        let margin = optional(def.margin, value)?.unwrap_or(DEFAULT_MARGIN);
        if !margin.is_finite() || margin < 0.0 {
            return Err(format!(
                "the margin must not be negative, got {}",
                mm(margin)
            ));
        }
        let cuts = match &def.cuts {
            None => None,
            Some(given) => {
                let mut read = |ids: &[ParamId], axis: usize| -> Result<Vec<f64>, String> {
                    let mut out = Vec::with_capacity(ids.len());
                    for id in ids {
                        let at = value(*id)?;
                        if !at.is_finite() {
                            return Err(format!(
                                "a cut along {} is not a finite distance",
                                AXES[axis]
                            ));
                        }
                        out.push(at);
                    }
                    Ok(out)
                };
                let x = read(&given.x, 0)?;
                let y = read(&given.y, 1)?;
                let z = read(&given.z, 2)?;
                Some([x, y, z])
            }
        };
        let count = match optional(def.count, value)? {
            None => None,
            Some(n) => {
                if !n.is_finite()
                    || (n - n.round()).abs() > 1e-9
                    || !(1.0..=MAX_CONNECTORS as f64).contains(&n.round())
                {
                    return Err(mitcad_model_base::internal::parameters::count_error(
                        format!(
                            "the connectors' count must be a whole number from 1 to \
                             {MAX_CONNECTORS}, got {n}"
                        ),
                        n,
                    ));
                }
                Some(n.round() as usize)
            }
        };
        let size = above_zero(optional(def.size, value)?, Positive::Size)?;
        let length = above_zero(optional(def.length, value)?, Positive::Length)?;
        let clearance = optional(def.clearance, value)?.unwrap_or(DEFAULT_CLEARANCE);
        if !clearance.is_finite() || clearance < 0.0 {
            return Err(format!(
                "the clearance must not be negative, got {}",
                mm(clearance)
            ));
        }
        Ok(Self {
            bed,
            height,
            margin,
            cuts,
            connector: def.connector,
            count,
            size,
            length,
            clearance,
        })
    }

    /// The room a piece needs beyond its share of the body along a cut
    /// axis: a dovetail's depth.
    fn room(&self) -> f64 {
        match self.connector {
            Connector::Dovetail => self.size.unwrap_or(DEEPEST_DOVETAIL),
            _ => 0.0,
        }
    }
}

impl FeatureInfo for SplitForBedDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        if let Some(plane) = &self.plane {
            plane.add_to(&mut references);
        }
        for point in &self.points {
            point.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        let Some(plane) = &self.plane else {
            if !self.points.is_empty() || self.flip {
                return Err(
                    "connector points and Flip belong to a cut at a plane: choose the plane too"
                        .to_owned(),
                );
            }
            return Ok(());
        };
        plane
            .check(ctx, Want::Plane)
            .map_err(|e| format!("the splitting plane: {e}"))?;
        if self.cuts.is_some() {
            return Err("give either a splitting plane or cut positions, not both".to_owned());
        }
        if self.count.is_some() {
            return Err(
                "a cut at a plane has one connector at each of its points: leave out their count"
                    .to_owned(),
            );
        }
        if self.points.len() > MAX_CONNECTORS {
            return Err(format!(
                "a cut at a plane takes at most {MAX_CONNECTORS} connector points, got {}",
                self.points.len()
            ));
        }
        for (i, point) in self.points.iter().enumerate() {
            point
                .check(ctx, Want::Point)
                .map_err(|e| format!("connector point {}: {e}", i + 1))?;
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        Settings::new(self, &mut |id| Ok(value(id))).map(|_| ())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

/// A length for a message, to the hundredth of a millimetre, without
/// trailing zeros.
fn mm(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0 + 0.0;
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Rounded to half a millimetre.
fn half_mm(value: f64) -> f64 {
    (value * 2.0).round() / 2.0
}

/// The unit vector along an axis.
fn unit(axis: usize) -> [f64; 3] {
    let mut v = [0.0; 3];
    v[axis] = 1.0;
    v
}

/// A shape's box; Err when it has none.
fn bounds_of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<BoundingBox, String> {
    kernel
        .bounding_box(shape)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "the body has no extent to split".to_owned())
}

/// The turn that lays `body` on the bed by its print orientation
/// (mitcad#2942): its direction down, or its print bed face's outward
/// normal in the body as it is before the split, turned straight down
/// (−Z) about the axis square to both (half a turn about X for straight
/// up), as the 3D print export turns it. None when the body has no print
/// orientation or lies so already; a print bed face that is not found as a
/// plane in `shape` (the body before the split) warns, and the body lies
/// as the design has it.
fn laid<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
) -> Option<Transform> {
    let down = match ctx.print_orientation(body)? {
        PrintOrientation::Down(down) => mitcad_vec3::unit(down)?,
        PrintOrientation::Face(face) => {
            match face_down(ctx.kernel, shape, ctx.cut_walls_on(body), &face) {
                Some(down) => down,
                None => {
                    ctx.warn(
                        "the body's print bed face is not found as a planar face before the \
                     split: the body is split as it lies in the design",
                    );
                    return None;
                }
            }
        }
    };
    let turn = rotation_between([0.0; 3], down, [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    (!turn.is_identity()).then_some(turn)
}

/// The outward normal of a print bed face (by its name as assigned, found
/// as a renamed face is) in `shape`, a unit vector; None when the face is
/// not found or not planar (mitcad#2942).
pub(crate) fn face_down<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    face: &str,
) -> Option<[f64; 3]> {
    let name = FaceName::from_str(face).ok()?;
    let found = match super::renamed::find_face_in(kernel, shape, walls, &name) {
        Ok(Some(found)) => found,
        Ok(None) => name,
        Err(_) => return None,
    };
    match kernel.face_geometry(shape, &found).ok()? {
        SurfaceGeometry::Plane { normal, .. } => mitcad_vec3::unit(normal),
        _ => None,
    }
}

impl<K: Kernel> EvalContext<'_, K> {
    /// The print orientation a piece or connector part of a Split for the
    /// print bed takes from the body it split (mitcad#2942): that body's
    /// direction down, or its print bed face's outward normal in the body
    /// before the split, as a direction; None for another body, or when the
    /// split body has none or its face is not found. Read as the split
    /// body's orientation and its shape before the split, so a result that
    /// used it is evaluated again when either changes. It is the direction
    /// at the split, before what moved the piece since (mitcad#7673), with
    /// whether no move turns it.
    pub(crate) fn bed_piece_down(&mut self, piece: BodyUid) -> Option<([f64; 3], bool)> {
        let body = self
            .env
            .features
            .iter()
            .find(|entry| entry.uid == piece.feature)
            .and_then(|entry| match &entry.def {
                // (Never its own piece: a body made before it.)
                super::FeatureDef::SplitForBed(def) if def.body.feature != piece.feature => {
                    Some(def.body)
                }
                _ => None,
            })?;
        let history = self.env.history;
        let split = history.iter().position(|r| r.uid == piece.feature);
        let orientation = self.print_orientation_after(body, split.unwrap_or(history.len()))?;
        // The shape tells what moved the body before the split, too.
        let shape = self.body_before(piece.feature, body);
        match orientation {
            (PrintOrientation::Down(down), lies) => Some((down, lies)),
            (PrintOrientation::Face(face), _) => Some((
                face_down(self.kernel, &shape?, self.cut_walls_on(body), &face)?,
                false,
            )),
        }
    }
}

/// The order of the pieces: by the lowest corner of their boxes, along x,
/// then y, then z.
fn order(a: &BoundingBox, b: &BoundingBox) -> Ordering {
    for (x, y) in a.min.iter().zip(&b.min) {
        let d = x - y;
        if d.abs() > TOUCH {
            return d.total_cmp(&0.0);
        }
    }
    Ordering::Equal
}

/// Whether a box of `size` fits the bed's `room` (X, Y) as it lies or
/// turned 90° about Z, and under `height`.
fn fits(size: [f64; 3], room: [f64; 2], height: Option<f64>) -> bool {
    const SLACK: f64 = 1e-6;
    let flat = (size[0] <= room[0] + SLACK && size[1] <= room[1] + SLACK)
        || (size[0] <= room[1] + SLACK && size[1] <= room[0] + SLACK);
    flat && height.is_none_or(|h| size[2] <= h + SLACK)
}

/// How many equal pieces along each axis the body of `size` is split
/// into, as few as fit `room` (the bed less its margins) and `height`, a
/// piece along a cut axis longer by `extra` (a dovetail's tenon): the
/// fewest pieces, then the fewest axes cut.
fn piece_counts(
    size: [f64; 3],
    room: [f64; 2],
    height: Option<f64>,
    extra: f64,
) -> Result<[usize; 3], String> {
    let piece = |n: [usize; 3]| -> [f64; 3] {
        std::array::from_fn(|i| {
            let share = size[i] / n[i] as f64;
            if n[i] > 1 { share + extra } else { share }
        })
    };
    let nz = match height {
        None => 1,
        Some(h) => {
            let mut nz = 1;
            while piece([1, 1, nz])[2] > h + 1e-6 {
                nz += 1;
                if nz > MAX_PIECES {
                    return Err(too_many(size, room));
                }
            }
            nz
        }
    };
    let smaller = room[0].min(room[1]);
    let most = |length: f64| -> usize {
        (((length / (smaller - extra).max(1e-3)).ceil() as usize) + 1).min(MAX_PIECES)
    };
    let mut best: Option<([usize; 3], usize, usize)> = None;
    for nx in 1..=most(size[0]) {
        for ny in 1..=most(size[1]) {
            let n = [nx, ny, nz];
            let total = nx * ny * nz;
            if total > MAX_PIECES || !fits(piece(n), room, height) {
                continue;
            }
            let axes = n.iter().filter(|k| **k > 1).count();
            let better = match best {
                None => true,
                Some((_, t, a)) => total < t || (total == t && axes < a),
            };
            if better {
                best = Some((n, total, axes));
            }
        }
    }
    best.map(|(n, _, _)| n).ok_or_else(|| too_many(size, room))
}

fn too_many(size: [f64; 3], room: [f64; 2]) -> String {
    format!(
        "the body ({} × {} × {} mm) would take more than {MAX_PIECES} pieces on the bed's {} × \
         {} mm",
        mm(size[0]),
        mm(size[1]),
        mm(size[2]),
        mm(room[0]),
        mm(room[1])
    )
}

/// The cuts given by the user, checked against the body's size: sorted,
/// each once.
fn given_cuts(given: &[Vec<f64>; 3], size: [f64; 3]) -> Result<[Vec<f64>; 3], String> {
    let mut out: [Vec<f64>; 3] = Default::default();
    for (axis, (positions, kept)) in given.iter().zip(out.iter_mut()).enumerate() {
        for at in positions {
            if *at <= TOUCH || *at >= size[axis] - TOUCH {
                return Err(format!(
                    "a cut along {} at {} mm lies outside the body: it is {} mm long along {}",
                    AXES[axis],
                    mm(*at),
                    mm(size[axis]),
                    AXES[axis]
                ));
            }
            kept.push(*at);
        }
        kept.sort_by(f64::total_cmp);
        kept.dedup_by(|a, b| (*a - *b).abs() <= TOUCH);
    }
    let pieces: usize = out.iter().map(|c| c.len() + 1).product();
    if pieces > MAX_PIECES {
        return Err(format!(
            "the cuts make {pieces} pieces: at most {MAX_PIECES}"
        ));
    }
    Ok(out)
}

/// Two pieces that meet at a cut: the cut's axis and place, the lower and
/// the upper piece along it, and the face they share, its longer side
/// along `u`, its shorter along `v`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Joint {
    axis: usize,
    plane: f64,
    lower: usize,
    upper: usize,
    u: usize,
    v: usize,
    u_range: [f64; 2],
    v_range: [f64; 2],
}

impl Joint {
    /// A point by its distance from the cut along the axis and its place
    /// on the shared face.
    fn at(&self, along: f64, u: f64, v: f64) -> [f64; 3] {
        let mut p = [0.0; 3];
        p[self.axis] = self.plane + along;
        p[self.u] = u;
        p[self.v] = v;
        p
    }

    fn u_size(&self) -> f64 {
        self.u_range[1] - self.u_range[0]
    }

    fn v_size(&self) -> f64 {
        self.v_range[1] - self.v_range[0]
    }

    /// Where connector `i` of `count` lies along `u`: spread evenly.
    fn u_place(&self, i: usize, count: usize) -> f64 {
        self.u_range[0] + (i as f64 + 0.5) * self.u_size() / count as f64
    }

    fn v_middle(&self) -> f64 {
        (self.v_range[0] + self.v_range[1]) / 2.0
    }

    /// The numbers of its pieces for messages, the lower number first.
    fn pair(&self) -> (usize, usize) {
        (
            self.lower.min(self.upper) + 1,
            self.lower.max(self.upper) + 1,
        )
    }
}

/// The pairs of pieces that meet at the cuts (`planes`: the cut places
/// along each axis), with the faces they share.
fn joints(boxes: &[BoundingBox], planes: &[Vec<f64>; 3]) -> Vec<Joint> {
    let mut out = Vec::new();
    for (axis, axis_planes) in planes.iter().enumerate() {
        let others = [(axis + 1) % 3, (axis + 2) % 3];
        for plane in axis_planes {
            for (lower, l) in boxes.iter().enumerate() {
                if (l.max[axis] - plane).abs() > TOUCH {
                    continue;
                }
                for (upper, h) in boxes.iter().enumerate() {
                    if upper == lower || (h.min[axis] - plane).abs() > TOUCH {
                        continue;
                    }
                    let range = |k: usize| [l.min[k].max(h.min[k]), l.max[k].min(h.max[k])];
                    let (a, b) = (range(others[0]), range(others[1]));
                    if a[1] - a[0] <= TOUCH || b[1] - b[0] <= TOUCH {
                        continue;
                    }
                    let (u, v, u_range, v_range) = if a[1] - a[0] >= b[1] - b[0] {
                        (others[0], others[1], a, b)
                    } else {
                        (others[1], others[0], b, a)
                    };
                    out.push(Joint {
                        axis,
                        plane: *plane,
                        lower,
                        upper,
                        u,
                        v,
                        u_range,
                        v_range,
                    });
                }
            }
        }
    }
    out
}

/// The places to try for connector `i` of `count` on a joint's face, the
/// first preferred: spread along `u` at the middle of `v`, then moved
/// along `v`, then a little along `u`.
fn candidates(joint: &Joint, i: usize, count: usize) -> Vec<[f64; 2]> {
    let step = joint.u_size() / count as f64;
    let half = joint.v_size() / 2.0;
    let mut out = Vec::new();
    for du in [0.0, -0.25, 0.25] {
        for dv in [0.0, -0.25, 0.25, -0.5, 0.5, -0.75, 0.75] {
            out.push([
                joint.u_place(i, count) + du * step,
                joint.v_middle() + dv * half,
            ]);
        }
    }
    out
}

/// For each connector, the first of its candidates whose points (given by
/// `points` for a place) all lie inside the body; the first candidate of
/// each when the kernel cannot tell inside from outside.
fn choose<K: Kernel>(
    kernel: &K,
    body: &K::Shape,
    places: &[Vec<[f64; 2]>],
    points: &dyn Fn([f64; 2]) -> Vec<[f64; 3]>,
) -> Vec<Option<[f64; 2]>> {
    let sets: Vec<Vec<Vec<[f64; 3]>>> = places
        .iter()
        .map(|c| c.iter().map(|p| points(*p)).collect())
        .collect();
    let all: Vec<[f64; 3]> = sets.iter().flatten().flatten().copied().collect();
    let Ok(inside) = kernel.points_inside(body, &all) else {
        return places.iter().map(|c| c.first().copied()).collect();
    };
    let mut at = 0;
    let mut out = Vec::with_capacity(places.len());
    for (candidates, set) in places.iter().zip(&sets) {
        let mut chosen = None;
        for (place, points) in candidates.iter().zip(set) {
            let all_in = inside
                .get(at..at + points.len())
                .is_some_and(|flags| flags.iter().all(|f| *f));
            at += points.len();
            if chosen.is_none() && all_in {
                chosen = Some(*place);
            }
        }
        out.push(chosen);
    }
    out
}

/// A cylinder of `radius` along `axis` from `base`, `height` long.
fn cylinder<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    axis: usize,
    base: [f64; 3],
    radius: f64,
    height: f64,
) -> Result<K::Shape, String> {
    ctx.kernel
        .primitive(&PrimitiveSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: base,
                x_axis: unit((axis + 1) % 3),
                y_axis: unit((axis + 2) % 3),
            },
            shape: PrimitiveShape::Cylinder { radius, height },
        })
        .map_err(|e| e.to_string())
}

/// A dovetail's outline as a prism through the body along the joint's
/// `v`: from `from` to `to` along the cut's axis (from the cut), its half
/// width along `u` at the cut `half`, widening by `slope` per mm, around
/// `centre`; lines `c<first>` on.
#[allow(clippy::too_many_arguments)]
fn dovetail_prism<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    joint: &Joint,
    centre: f64,
    from: f64,
    to: f64,
    half: f64,
    slope: f64,
    first: u32,
) -> Result<K::Shape, String> {
    let width = |s: f64| half + s * slope;
    let region = polygon(
        first,
        &[
            [from, centre - width(from)],
            [to, centre - width(to)],
            [to, centre + width(to)],
            [from, centre + width(from)],
        ],
    );
    let x_axis = unit(joint.axis);
    let y_axis = unit(joint.u);
    let normal = mitcad_vec3::cross(x_axis, y_axis);
    let reach = joint.v_size() / 2.0 + 1.0;
    ctx.kernel
        .extrude(&ExtrudeSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: joint.at(0.0, 0.0, joint.v_middle()),
                x_axis,
                y_axis,
            },
            regions: std::slice::from_ref(&region),
            direction: normal,
            start: -reach,
            end: reach,
        })
        .map_err(|e| e.to_string())
}

/// The one piece a boolean left of target `k`; `None` for a target it did
/// not touch.
fn one_piece<S: Clone>(
    output: &crate::kernel::BooleanOutput<S>,
    k: usize,
) -> Result<Option<S>, usize> {
    if !output.touched.get(k).copied().unwrap_or(false) {
        return Ok(None);
    }
    let mine: Vec<&S> = output
        .pieces
        .iter()
        .filter(|p| p.sources == [k])
        .map(|p| &p.shape)
        .collect();
    match mine.as_slice() {
        [one] => Ok(Some((*one).clone())),
        other => Err(other.len()),
    }
}

/// Piece numbers for a message: "1, 3, 4".
fn listed(numbers: &[usize]) -> String {
    numbers
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl<K: Kernel> Evaluate<K> for SplitForBedDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let settings = Settings::new(self, &mut |id| ctx.param(id))?;
        // By Plane (mitcad#3779): one cut where the user says, the bed not
        // read.
        if let Some(plane) = &self.plane {
            return plane::evaluate(self, plane, &settings, ctx);
        }
        // The bed: the definition's, else the printer's, else the default
        // plate (mitcad#2691).
        let printer = if settings.bed.is_none() || settings.height.is_none() {
            ctx.print_volume()
        } else {
            None
        };
        let bed = match (settings.bed, printer) {
            (Some(bed), _) => bed,
            (None, Some([x, y, _])) => [x, y],
            (None, None) => {
                // No-break spaces keep a size on one line (mitcad#2691).
                ctx.inform(format!(
                    "No printer chosen: using a {}\u{a0}×\u{a0}{}\u{a0}mm bed.",
                    mm(DEFAULT_BED[0]),
                    mm(DEFAULT_BED[1])
                ));
                DEFAULT_BED
            }
        };
        let height = settings
            .height
            .or_else(|| printer.map(|p| p[2]).filter(|h| *h > 0.0));
        let room = [
            bed[0] - 2.0 * settings.margin,
            bed[1] - 2.0 * settings.margin,
        ];
        for (axis, (wide, free)) in bed.iter().zip(room).enumerate() {
            if free <= 0.0 {
                return Err(format!(
                    "the bed is {} mm wide along {}: no larger than twice the margin of {} mm",
                    mm(*wide),
                    AXES[axis],
                    mm(settings.margin)
                ));
            }
        }
        // The body as it lies on the bed by its print orientation
        // (mitcad#2942); the pieces are turned back at the end.
        let whole = ctx.body(self.body)?;
        let turn = laid(ctx, self.body, &whole);
        let shape = match &turn {
            Some(turn) => ctx
                .kernel
                .transform_shape(&whole, turn, None)
                .map_err(|e| e.to_string())?,
            None => whole,
        };
        let bounds = bounds_of(ctx.kernel, &shape)?;
        let size: [f64; 3] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
        let (cuts, counts) = match &settings.cuts {
            Some(given) => (given_cuts(given, size)?, None),
            None => {
                let n = piece_counts(size, room, height, settings.room())?;
                let cuts: [Vec<f64>; 3] = std::array::from_fn(|i| {
                    (1..n[i])
                        .map(|k| size[i] * k as f64 / n[i] as f64)
                        .collect()
                });
                (cuts, Some(n))
            }
        };
        if cuts.iter().all(Vec::is_empty) {
            ctx.inform(if settings.cuts.is_some() {
                "No cut is given: the body stays whole."
            } else {
                "The body fits the bed as it is: nothing to split."
            });
            return Ok(FeatureOutput::default());
        }
        // The cuts, one plane after another; a piece the plane does not
        // cross stays as it is.
        let planes: [Vec<f64>; 3] =
            std::array::from_fn(|i| cuts[i].iter().map(|at| bounds.min[i] + at).collect());
        let mut pieces = vec![shape.clone()];
        for axis in 0..3 {
            for (at, plane) in cuts[axis].iter().zip(&planes[axis]) {
                let mut origin = [0.0; 3];
                origin[axis] = *plane;
                let tool = ToolInput::Plane {
                    origin,
                    normal: unit(axis),
                };
                let mut next = Vec::with_capacity(pieces.len() + 1);
                for piece in pieces {
                    let b = bounds_of(ctx.kernel, &piece)?;
                    if b.min[axis] + TOUCH < *plane && *plane < b.max[axis] - TOUCH {
                        let parts = ctx
                            .kernel
                            .split_body(ctx.uid, &piece, &tool, true)
                            .map_err(|e| {
                                format!("the cut along {} at {} mm: {e}", AXES[axis], mm(*at))
                            })?;
                        next.extend(parts);
                    } else {
                        next.push(piece);
                    }
                }
                pieces = next;
            }
        }
        if pieces.len() > MAX_PIECES {
            return Err(too_many(size, room));
        }
        let mut boxed = Vec::with_capacity(pieces.len());
        for piece in pieces {
            boxed.push((bounds_of(ctx.kernel, &piece)?, piece));
        }
        boxed.sort_by(|a, b| order(&a.0, &b.0));
        let boxes: Vec<BoundingBox> = boxed.iter().map(|(b, _)| *b).collect();
        let mut shapes: Vec<K::Shape> = boxed.into_iter().map(|(_, s)| s).collect();
        // A piece still larger than the bed, of cuts given by the user.
        if counts.is_none() {
            for (k, b) in boxes.iter().enumerate() {
                let s: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
                if fits(s, room, height) {
                    continue;
                }
                ctx.warn(match height {
                    Some(h) if s[2] > h + 1e-6 => format!(
                        "piece {} is {} mm high: higher than the bed's {} mm",
                        k + 1,
                        mm(s[2]),
                        mm(h)
                    ),
                    _ => format!(
                        "piece {} is {}\u{a0}×\u{a0}{}\u{a0}mm: larger than \
                         {}\u{a0}×\u{a0}{}\u{a0}mm, the bed less the margin",
                        k + 1,
                        mm(s[0]),
                        mm(s[1]),
                        mm(room[0]),
                        mm(room[1])
                    ),
                });
            }
        }
        let joints = joints(&boxes, &planes);
        let parts = match settings.connector {
            Connector::None => Vec::new(),
            Connector::Pins => pins(ctx, &settings, &shape, &joints, &boxes, &mut shapes)?,
            Connector::Dovetail => dovetails(ctx, &settings, &joints, &boxes, &mut shapes)?,
        };
        // The room the pieces fit in is the bed less the margin, said so;
        // no-break spaces keep a size on one line (mitcad#2691).
        ctx.inform(match counts {
            Some(n) => format!(
                "{} pieces, {}\u{a0}×\u{a0}{}\u{a0}×\u{a0}{}\u{a0}mm each, within \
                 {}\u{a0}×\u{a0}{}\u{a0}mm (the bed less the margin).",
                shapes.len(),
                mm(size[0] / n[0] as f64),
                mm(size[1] / n[1] as f64),
                mm(size[2] / n[2] as f64),
                mm(room[0]),
                mm(room[1])
            ),
            None => format!(
                "{} pieces within {}\u{a0}×\u{a0}{}\u{a0}mm (the bed less the margin).",
                shapes.len(),
                mm(room[0]),
                mm(room[1])
            ),
        });
        inform_alike(ctx, &shapes);
        // Made as the body lies on the bed: turned back into its place
        // (mitcad#2942).
        let (shapes, parts) = match &turn {
            None => (shapes, parts),
            Some(turn) => {
                let back = crate::assembly::inverse(turn);
                let placed = |made: Vec<K::Shape>| -> Result<Vec<K::Shape>, String> {
                    made.iter()
                        .map(|s| ctx.kernel.transform_shape(s, &back, None))
                        .collect::<Result<_, _>>()
                        .map_err(|e| e.to_string())
                };
                (placed(shapes)?, placed(parts)?)
            }
        };
        if turn.is_some() {
            ctx.inform("Split as the body lies on the bed by its print orientation.");
        }
        Ok(output_of(ctx, self.body, shapes, parts))
    }
}

/// Says which pieces are alike, as a print plate counts them
/// (`document/bed_split.rs`).
fn inform_alike<K: Kernel>(ctx: &mut EvalContext<'_, K>, shapes: &[K::Shape]) {
    let refs: Vec<&K::Shape> = shapes.iter().collect();
    if let Ok(copies) = ctx.kernel.rigid_copies(&refs, COPY_TOLERANCE) {
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, copy) in copies.iter().enumerate() {
            groups.entry(copy.of).or_default().push(i + 1);
        }
        for members in groups.values().filter(|m| m.len() > 1) {
            ctx.inform(format!(
                "Pieces {} are alike: a print plate prints {} copies of piece {}.",
                listed(members),
                members.len(),
                members[0]
            ));
        }
    }
}

/// The body removed, the pieces `<feature>.b0`, … and the connector parts
/// `<feature>.b1000`, ….
fn output_of<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: BodyUid,
    shapes: Vec<K::Shape>,
    parts: Vec<K::Shape>,
) -> FeatureOutput<K::Shape> {
    let mut output = FeatureOutput::default();
    output.changes.push(BodyChange::Remove(body));
    for (k, piece) in shapes.into_iter().enumerate() {
        output
            .changes
            .push(BodyChange::Set(BodyUid::new(ctx.uid, k as u32), piece));
    }
    for (k, part) in parts.into_iter().enumerate() {
        output.changes.push(BodyChange::Set(
            BodyUid::new(ctx.uid, CONNECTOR_BASE + k as u32),
            part,
        ));
    }
    output
}

/// Pins across each joint: a hole in both pieces and a pin of its own,
/// placed where the body (`whole`) has material around the hole. Returns
/// the pins.
fn pins<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    settings: &Settings,
    whole: &K::Shape,
    joints: &[Joint],
    boxes: &[BoundingBox],
    shapes: &mut [K::Shape],
) -> Result<Vec<K::Shape>, String> {
    let c = settings.clearance;
    let mut parts = Vec::new();
    for joint in joints {
        let (a, b) = joint.pair();
        let (u, t) = (joint.u_size(), joint.v_size());
        let size = match settings.size {
            Some(size) => size,
            None => {
                if t < THINNEST_FOR_PINS - 1e-9 {
                    return Err(format!(
                        "the cut face is {} mm thick: too thin for pins, which need {} mm; \
                         choose Dovetail or None, or give the pins' size",
                        mm(t),
                        mm(THINNEST_FOR_PINS)
                    ));
                }
                half_mm(0.4 * t).clamp(3.0, 8.0)
            }
        };
        let length = settings.length.unwrap_or(3.0 * size);
        let count = settings.count.unwrap_or(if u < 4.0 * size {
            1
        } else {
            ((u / 50.0).round() as usize).clamp(2, 8)
        });
        let depth = length / 2.0 + c;
        for piece in [joint.lower, joint.upper] {
            let along = boxes[piece].max[joint.axis] - boxes[piece].min[joint.axis];
            if depth >= along - 1e-9 {
                return Err(format!(
                    "pins {} mm long reach through piece {}, {} mm long along {}: make them \
                     shorter",
                    mm(length),
                    piece + 1,
                    mm(along),
                    AXES[joint.axis]
                ));
            }
        }
        let hole = size / 2.0 + c;
        let reach = hole + (0.25 * size).max(1.0);
        let near = OVERLAP.min(depth / 2.0);
        let points = |p: [f64; 2]| -> Vec<[f64; 3]> {
            let mut out = Vec::with_capacity(12);
            for side in [-1.0, 1.0] {
                for along in [near, depth] {
                    out.push(joint.at(side * along, p[0], p[1]));
                }
                for (du, dv) in [(reach, 0.0), (-reach, 0.0), (0.0, reach), (0.0, -reach)] {
                    out.push(joint.at(side * depth / 2.0, p[0] + du, p[1] + dv));
                }
            }
            out
        };
        let places: Vec<Vec<[f64; 2]>> = (0..count).map(|i| candidates(joint, i, count)).collect();
        let chosen = choose(ctx.kernel, whole, &places, &points);
        for (i, place) in chosen.into_iter().enumerate() {
            let Some([pu, pv]) = place else {
                ctx.warn(format!(
                    "no room for connector {} of {count} between pieces {a} and {b}",
                    i + 1
                ));
                continue;
            };
            let tool = cylinder(ctx, joint.axis, joint.at(-depth, pu, pv), hole, 2.0 * depth)?;
            drill(ctx, shapes, joint.lower, joint.upper, &tool)?;
            parts.push(cylinder(
                ctx,
                joint.axis,
                joint.at(-length / 2.0, pu, pv),
                size / 2.0,
                length,
            )?);
        }
    }
    Ok(parts)
}

/// Cuts a pin's hole (`tool`) into the pieces `lower` and `upper`, which
/// must each stay one piece.
fn drill<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shapes: &mut [K::Shape],
    lower: usize,
    upper: usize,
    tool: &K::Shape,
) -> Result<(), String> {
    let (a, b) = (lower.min(upper) + 1, lower.max(upper) + 1);
    let output = ctx
        .kernel
        .boolean(BooleanOp::Cut, &[&shapes[lower], &shapes[upper]], tool)
        .map_err(|e| format!("a pin hole between pieces {a} and {b}: {e}"))?;
    for (k, piece) in [lower, upper].into_iter().enumerate() {
        match one_piece(&output, k) {
            Ok(Some(shape)) => shapes[piece] = shape,
            Ok(None) => {}
            Err(0) => {
                return Err(format!(
                    "a pin hole between pieces {a} and {b} leaves nothing of piece {}",
                    piece + 1
                ));
            }
            Err(_) => {
                return Err(format!(
                    "a pin hole between pieces {a} and {b} cuts piece {} apart: make the pins \
                     smaller",
                    piece + 1
                ));
            }
        }
    }
    Ok(())
}

/// Joins a dovetail's tenon (`tenon`, the prism of its shape) to piece
/// `lower`: the part of it where piece `upper` has material. False when
/// it finds none there (no room).
fn join_tenon<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shapes: &mut [K::Shape],
    lower: usize,
    upper: usize,
    tenon: &K::Shape,
) -> Result<bool, String> {
    let (a, b) = (lower.min(upper) + 1, lower.max(upper) + 1);
    // The tenon is the upper piece's material where it reaches.
    let inside = ctx
        .kernel
        .boolean(BooleanOp::Intersect, &[&shapes[upper]], tenon)
        .map_err(|e| format!("a dovetail between pieces {a} and {b}: {e}"))?;
    let made: Vec<K::Shape> = inside
        .pieces
        .into_iter()
        .filter(|p| p.sources == [0])
        .map(|p| p.shape)
        .collect();
    if made.is_empty() {
        return Ok(false);
    }
    for piece in made {
        let joined = ctx
            .kernel
            .boolean(BooleanOp::Join, &[&shapes[lower]], &piece)
            .map_err(|e| format!("a dovetail between pieces {a} and {b}: {e}"))?;
        match one_piece(&joined, 0) {
            Ok(Some(shape)) if joined.pieces.len() == 1 => shapes[lower] = shape,
            _ => {
                return Err(format!(
                    "a dovetail between pieces {a} and {b} does not join piece {}",
                    lower + 1
                ));
            }
        }
    }
    Ok(true)
}

/// Cuts a dovetail's socket (`socket`) into piece `upper`, which must stay
/// one piece.
fn cut_socket<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shapes: &mut [K::Shape],
    lower: usize,
    upper: usize,
    socket: &K::Shape,
) -> Result<(), String> {
    let (a, b) = (lower.min(upper) + 1, lower.max(upper) + 1);
    let cut = ctx
        .kernel
        .boolean(BooleanOp::Cut, &[&shapes[upper]], socket)
        .map_err(|e| format!("a dovetail's socket between pieces {a} and {b}: {e}"))?;
    match one_piece(&cut, 0) {
        Ok(Some(shape)) => shapes[upper] = shape,
        Ok(None) => {}
        Err(_) => {
            return Err(format!(
                "a dovetail's socket between pieces {a} and {b} cuts piece {} apart: make the \
                 dovetails smaller",
                upper + 1
            ));
        }
    }
    Ok(())
}

/// Dovetails across each joint: a tenon of the lower piece in a socket of
/// the upper one, through the body along the shared face's shorter side.
/// Makes no parts of their own.
fn dovetails<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    settings: &Settings,
    joints: &[Joint],
    boxes: &[BoundingBox],
    shapes: &mut [K::Shape],
) -> Result<Vec<K::Shape>, String> {
    let c = settings.clearance;
    let flare = FLARE_DEGREES.to_radians();
    let (slope, grow) = (flare.tan(), c / flare.cos());
    for joint in joints {
        let (a, b) = joint.pair();
        let u = joint.u_size();
        let count = settings
            .count
            .unwrap_or(((u / 60.0).round() as usize).clamp(1, 6));
        let depth = settings
            .size
            .unwrap_or_else(|| half_mm(u / (4.0 * count as f64)).clamp(4.0, DEEPEST_DOVETAIL));
        let along = boxes[joint.upper].max[joint.axis] - boxes[joint.upper].min[joint.axis];
        if depth + c >= along - 1e-9 {
            return Err(format!(
                "dovetails {} mm deep reach through piece {}, {} mm long along {}: make them \
                 shallower",
                mm(depth),
                joint.upper + 1,
                mm(along),
                AXES[joint.axis]
            ));
        }
        let half = 0.6 * depth;
        for i in 0..count {
            let centre = joint.u_place(i, count);
            let tenon = dovetail_prism(ctx, joint, centre, -OVERLAP, depth, half, slope, 1)?;
            if !join_tenon(ctx, shapes, joint.lower, joint.upper, &tenon)? {
                ctx.warn(format!(
                    "no room for connector {} of {count} between pieces {a} and {b}",
                    i + 1
                ));
                continue;
            }
            let socket = dovetail_prism(
                ctx,
                joint,
                centre,
                -OVERLAP,
                depth + c,
                half + grow,
                slope,
                5,
            )?;
            cut_socket(ctx, shapes, joint.lower, joint.upper, &socket)?;
        }
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_plate_is_cut_once_across_its_length() {
        // 400 x 120 x 20 on a 220 mm bed less 5 mm margins.
        assert_eq!(
            piece_counts([400.0, 120.0, 20.0], [210.0, 210.0], None, 0.0),
            Ok([2, 1, 1])
        );
        // A plate that fits only turned: 200 x 300 on a 310 x 210 bed.
        assert_eq!(
            piece_counts([300.0, 200.0, 20.0], [210.0, 310.0], None, 0.0),
            Ok([1, 1, 1])
        );
        // A dovetail's tenon takes room: 400 on 205 needs three pieces.
        assert_eq!(
            piece_counts([400.0, 120.0, 20.0], [205.0, 205.0], None, 12.0),
            Ok([3, 1, 1])
        );
        // Higher than the bed: cut along Z too.
        assert_eq!(
            piece_counts([100.0, 100.0, 300.0], [210.0, 210.0], Some(250.0), 0.0),
            Ok([1, 1, 2])
        );
        // A square slab larger both ways: a grid.
        assert_eq!(
            piece_counts([400.0, 400.0, 10.0], [210.0, 210.0], None, 0.0),
            Ok([2, 2, 1])
        );
        let error = piece_counts([5000.0, 5000.0, 10.0], [210.0, 210.0], None, 0.0).unwrap_err();
        assert!(error.contains("more than 64 pieces"), "{error}");
    }

    #[test]
    fn cuts_by_the_user_lie_inside_the_body() {
        let size = [400.0, 120.0, 20.0];
        assert_eq!(
            given_cuts(&[vec![300.0, 150.0], vec![], vec![]], size),
            Ok([vec![150.0, 300.0], vec![], vec![]])
        );
        let error = given_cuts(&[vec![450.0], vec![], vec![]], size).unwrap_err();
        assert_eq!(
            error,
            "a cut along X at 450 mm lies outside the body: it is 400 mm long along X"
        );
    }

    #[test]
    fn neighbours_share_the_face_between_them() {
        let b = |min: [f64; 3], max: [f64; 3]| BoundingBox { min, max };
        let boxes = [
            b([0.0, 0.0, 0.0], [200.0, 120.0, 20.0]),
            b([200.0, 0.0, 0.0], [400.0, 120.0, 20.0]),
        ];
        let found = joints(&boxes, &[vec![200.0], vec![], vec![]]);
        assert_eq!(found.len(), 1);
        let j = found[0];
        assert_eq!((j.axis, j.lower, j.upper, j.u, j.v), (0, 0, 1, 1, 2));
        assert_eq!(j.u_range, [0.0, 120.0]);
        assert_eq!(j.v_range, [0.0, 20.0]);
        assert_eq!(j.pair(), (1, 2));
        assert_eq!(j.at(5.0, 30.0, 10.0), [205.0, 30.0, 10.0]);
        assert_eq!(j.u_place(0, 2), 30.0);
        assert_eq!(j.u_place(1, 2), 90.0);
    }
}
