// SPDX-License-Identifier: MIT
//! Router Edge (mitcad#2604, step 6; commands.md "Router Edge"): a router
//! bit's profile cut into a body, as the bit cuts it. The router sits on a
//! planar face of the body (`face`): the bit's axis is the face's outward
//! normal, and its cutter's lowest point goes `depth` below the face (by
//! default the height of the bit's profile, `mitcad_cam::RouterBit`).
//!
//! - **Along edges** (`edges`, edges of the face): a bearing-guided bit.
//!   The bearing rolls along the side below each edge, so the cut is the
//!   bit's cutting edge less the bearing's radius swept along the edge, in
//!   the plane square to it: what the bit removes past the side. Edges
//!   joined end to end are one run; at an outside corner the runs meet (the
//!   bearing rolling round the corner cuts nothing more), at an inside
//!   corner the bearing stops where it touches the next side, and the bit
//!   turning there leaves its own round. A free end of the edges picked
//!   runs out past an outside corner, and stops as at an inside corner
//!   where the next side of the face turns in. Straight and round edges
//!   are followed; inside corners between straight ones.
//! - **Along a path** (`path`, sketch lines and arcs in a plane parallel
//!   to the face): the bit's centre follows the path, plunged to `depth`:
//!   the cut is the bit swept along it (a groove of the bit's section, a
//!   sliding dovetail's groove for a dovetail bit). Its ends run out
//!   through the body, or stop with the bit's round end (`ends`); at a
//!   sharp corner of the path the bit turns where it is.
//!
//! The bit is given by its profile and sizes (`profile`, `diameter`,
//! `radius`, `angle`, `length`, `quirk`, `bearing`, `points`, as a router
//! bit of the tool library has them; `angle` in radians here). The body
//! keeps its id; the cut's faces are named after the section's curves:
//! run `k` (from 0, in the order the edges or the path give) has the curves
//! from `1000 k + 1` on, a stop or a corner the next number's.
//!
//! Refused with the reason: a bit whose sizes do not make a profile, a cut
//! deeper than the bit's cutting length, an edge that is neither straight
//! nor round or not on the face, a round edge or path curve tighter than
//! the bit reaches, an inside corner on a round edge, an edge too short
//! for the bearing between inside corners, a path not parallel to the
//! face or not joined end to end.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};

use mitcad_cam::router::{BitSegment, RouterBit, RouterProfile};
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};

use super::base::apply_tool;
use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::mortise_tenon::{curve, one_shape};
use super::path::CurvePath;
use super::{CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References};
use crate::ids::BodyUid;
use crate::kernel::{Axis, BooleanOp, Curve3, Kernel, RevolveSpec};
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sweeps::{PathCurve, SweepOrientation, SweepSpec};
use crate::topo::{EdgeName, FaceName, RegionKey, SegmentKey, TopoName};

/// How far the cut's section reaches past the faces where nothing is left
/// to cut (above the face, outside the side), mm: so that no face of the
/// cut lies on a face of the body.
const MARGIN: f64 = 1.0;

/// How near two ends must be to join, mm.
const JOIN: f64 = 1e-5;

/// A turn smaller than this (radians) is a smooth join.
const SMOOTH: f64 = 1e-6;

/// How far apart the curve ids of two runs are.
const STRIDE: u32 = 1000;

/// A dovetail bit's side without an angle in the definition: 14 degrees.
pub const DOVETAIL_ANGLE: f64 = 14.0 * PI / 180.0;

/// A chamfer bit's side without an angle in the definition: 45 degrees.
pub const CHAMFER_ANGLE: f64 = FRAC_PI_2 / 2.0;

/// How the ends of a path's cut end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouterEnds {
    /// Both ends run out through the body.
    #[default]
    Through,
    /// Both ends stop with the bit's round.
    Stopped,
    /// The start stops, the end runs out.
    StoppedStart,
    /// The end stops, the start runs out.
    StoppedEnd,
}

impl RouterEnds {
    fn stops(self) -> (bool, bool) {
        match self {
            RouterEnds::Through => (false, false),
            RouterEnds::Stopped => (true, true),
            RouterEnds::StoppedStart => (true, false),
            RouterEnds::StoppedEnd => (false, true),
        }
    }
}

fn is_through(ends: &RouterEnds) -> bool {
    *ends == RouterEnds::Through
}

/// Lengths in millimetres, the angle in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct RouterEdgeDef<P = ParamId> {
    pub body: BodyUid,
    /// The planar face the router sits on.
    pub face: FaceName,
    /// Edges of the face the bearing runs along.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Sketch curves the bit's centre follows, instead of edges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<CurvePath>,
    pub profile: RouterProfile,
    /// A straight, dovetail or chamfer bit's largest cutting diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    /// A roundover's, cove's, ogee's or bead's radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// A dovetail's or chamfer's side from the axis; [`DOVETAIL_ANGLE`]
    /// or [`CHAMFER_ANGLE`] without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// The bit's cutting length; a straight or dovetail bit's is the
    /// depth without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// A bead's step into the faces beside the round; none without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quirk: Option<P>,
    /// The bearing's diameter; no bearing without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearing: Option<P>,
    /// A custom profile's points (r, h) from the bottom of the cutter up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// How deep the cutter's lowest point goes below the face; the
    /// profile's height without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// How a path's ends end.
    #[serde(default, skip_serializing_if = "is_through")]
    pub ends: RouterEnds,
}

impl<P> RouterEdgeDef<P> {
    pub const TYPE: &'static str = "router_edge";
    pub const BASE_NAME: &'static str = "RouterEdge";

    map_params! {
        RouterEdgeDef {
            body: copy,
            face: clone,
            edges: clone,
            path: clone,
            profile: copy,
            diameter: option,
            radius: option,
            angle: option,
            length: option,
            quirk: option,
            bearing: option,
            points: clone,
            depth: option,
            ends: copy,
        }
    }
}

fn check_positive(value: f64, what: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(format!("the router bit's {what} must be greater than zero"))
    }
}

fn check_not_negative(value: f64, what: &str) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(format!("the router bit's {what} must not be negative"))
    }
}

fn check_angle(value: f64) -> Result<(), String> {
    if value > 0.0 && value < FRAC_PI_2 {
        Ok(())
    } else {
        Err("the router bit's angle must be between 0 and 90 degrees".to_owned())
    }
}

fn check_depth(value: f64) -> Result<(), String> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err("the cut's depth must be greater than zero".to_owned())
    }
}

impl FeatureInfo for RouterEdgeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.edges(&self.edges);
        add_faces(&mut references, std::iter::once(&self.face));
        if let Some(path) = &self.path {
            path.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, std::slice::from_ref(&self.face), "face")?;
        match (&self.path, self.edges.is_empty()) {
            (Some(_), false) => {
                return Err("Router Edge follows edges or a path, not both".to_owned());
            }
            (None, true) => {
                return Err("Router Edge needs edges of the face or a path".to_owned());
            }
            (Some(path), true) => path.check(ctx).map_err(|e| format!("path: {e}"))?,
            (None, false) => {
                ctx.edges(&self.edges)?;
                if self.ends != RouterEnds::Through {
                    return Err("only a path's cut has stopped ends".to_owned());
                }
            }
        }
        if self.profile == RouterProfile::Custom && self.points.len() < 2 {
            return Err("a custom profile needs two points or more".to_owned());
        }
        if self.profile != RouterProfile::Custom && !self.points.is_empty() {
            return Err("only a custom profile has points".to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        for (slot, what) in [
            (self.diameter, "diameter"),
            (self.radius, "radius"),
            (self.length, "cutting length"),
        ] {
            if let Some(id) = slot {
                check_positive(value(id), what)?;
            }
        }
        for (slot, what) in [(self.quirk, "quirk"), (self.bearing, "bearing diameter")] {
            if let Some(id) = slot {
                check_not_negative(value(id), what)?;
            }
        }
        if let Some(id) = self.angle {
            check_angle(value(id))?;
        }
        if let Some(id) = self.depth {
            check_depth(value(id))?;
        }
        Ok(())
    }
}

impl RouterEdgeDef {
    /// A slot's value, checked, with the parameter's name on a failure.
    fn value<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        slot: Option<ParamId>,
        check: impl Fn(f64) -> Result<(), String>,
    ) -> Result<Option<f64>, String> {
        let Some(id) = slot else {
            return Ok(None);
        };
        let value = ctx.param(id)?;
        check(value).map_err(|e| format!("{}: {e}", ctx.param_name(id)))?;
        Ok(Some(value))
    }

    /// The bit and the depth, checked.
    fn bit<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<(RouterBit, f64), String> {
        let diameter = Self::value(ctx, self.diameter, |v| check_positive(v, "diameter"))?;
        let radius = Self::value(ctx, self.radius, |v| check_positive(v, "radius"))?;
        let length = Self::value(ctx, self.length, |v| check_positive(v, "cutting length"))?;
        let quirk = Self::value(ctx, self.quirk, |v| check_not_negative(v, "quirk"))?;
        let bearing = Self::value(ctx, self.bearing, |v| {
            check_not_negative(v, "bearing diameter")
        })?;
        let angle = Self::value(ctx, self.angle, check_angle)?;
        let depth = Self::value(ctx, self.depth, check_depth)?;
        let profile = self.profile;
        let straight = matches!(profile, RouterProfile::Straight | RouterProfile::Dovetail);
        if matches!(
            profile,
            RouterProfile::Straight | RouterProfile::Dovetail | RouterProfile::Chamfer
        ) && diameter.is_none()
        {
            return Err("a straight, dovetail or chamfer bit needs its diameter".to_owned());
        }
        if profile.sized_by_radius() && radius.is_none() {
            return Err("a roundover, cove, ogee or beading bit needs its radius".to_owned());
        }
        if straight && depth.is_none() && length.is_none() {
            return Err("a straight or dovetail bit needs the cut's depth".to_owned());
        }
        let default_angle = if profile == RouterProfile::Dovetail {
            DOVETAIL_ANGLE
        } else {
            CHAMFER_ANGLE
        };
        let bit = RouterBit {
            profile,
            diameter: diameter.unwrap_or(0.0),
            radius: radius.unwrap_or(0.0),
            angle: if matches!(profile, RouterProfile::Dovetail | RouterProfile::Chamfer) {
                angle.unwrap_or(default_angle).to_degrees()
            } else {
                0.0
            },
            length: if straight {
                length.or(depth).unwrap_or(0.0)
            } else {
                length.unwrap_or(0.0)
            },
            quirk: quirk.unwrap_or(0.0),
            bearing: bearing.unwrap_or(0.0),
            points: self.points.clone(),
        };
        bit.check().map_err(|e| lower_first(&e))?;
        let depth = depth.unwrap_or_else(|| bit.default_depth());
        if depth > bit.cutting_length() + 1e-9 {
            return Err("the cut is deeper than the router bit's cutting length".to_owned());
        }
        Ok((bit, depth))
    }
}

/// A sentence of the bit's check as a part of the feature's message.
fn lower_first(sentence: &str) -> String {
    let trimmed = sentence.trim_end_matches('.');
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl<K: Kernel> Evaluate<K> for RouterEdgeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let (bit, depth) = self.bit(ctx)?;
        let shape = ctx.surface_body(self.body)?;
        let face = require_faces(ctx, self.body, &shape, std::slice::from_ref(&self.face))?
            .into_iter()
            .next()
            .ok_or("the face the router sits on is not on the body")?;
        let plane = ctx
            .kernel
            .face_plane(&shape, &face)
            .map_err(|_| "the face the router sits on must be planar".to_owned())?;
        let frame = FacePlane::new(plane.origin, plane.normal)
            .ok_or("the face the router sits on has no normal")?;
        let cut = Cut {
            bit: &bit,
            depth,
            frame,
        };
        let mut edges = Vec::new();
        let tools = match &self.path {
            None => {
                edges = ctx.require_edges(self.body, &shape, &self.edges)?;
                let plan = edge_plan(ctx.kernel, &shape, &face, &edges, &cut)?;
                build(ctx, &cut, &plan)?
            }
            Some(path) => {
                let pieces = path.resolve(ctx).map_err(|e| format!("path: {e}"))?;
                let reach = match ctx.kernel.bounding_box(&shape).map_err(kernel_error)? {
                    Some(b) => norm(sub(b.max, b.min)) + bit.cutting_diameter() + MARGIN,
                    None => return Err("the body has no extent".to_owned()),
                };
                let plan = path_plan(&pieces, &cut, self.ends, reach)?;
                build(ctx, &cut, &plan)?
            }
        };
        let tool = fuse(ctx, tools)?;
        let changes = apply_tool(
            ctx,
            BooleanOp::Cut,
            &[(self.body, shape.clone())],
            &tool,
            "router edge",
        )?;
        // The picked edges and the face where they were (mitcad#957).
        let inputs = if edges.is_empty() {
            None
        } else {
            super::inputs::picked_edges(
                ctx.kernel,
                &shape,
                std::iter::once((edges.as_slice(), std::slice::from_ref(&face))),
            )
        };
        Ok(FeatureOutput {
            changes,
            tool: Some(tool),
            inputs,
            ..FeatureOutput::default()
        })
    }
}

// ---------------------------------------------------------------------------
// The face's plane and the pieces in it.

type P2 = [f64; 2];

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add2(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale2(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn len2(a: P2) -> f64 {
    a[0].hypot(a[1])
}

/// The normal to the left of a direction.
fn left(t: P2) -> P2 {
    [-t[1], t[0]]
}

fn near(a: P2, b: P2) -> bool {
    len2(sub2(a, b)) <= JOIN
}

/// The signed turn from `a` to `b` (left positive), radians.
fn turn(a: P2, b: P2) -> f64 {
    cross2(a, b).atan2(dot2(a, b))
}

/// The face's plane: x and y in it, u its outward normal (the bit's axis
/// towards the router).
#[derive(Debug, Clone, Copy)]
struct FacePlane {
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    u: [f64; 3],
}

impl FacePlane {
    fn new(origin: [f64; 3], normal: [f64; 3]) -> Option<FacePlane> {
        let u = unit(normal)?;
        // The model axis least along the normal, made square to it.
        let least = (0..3)
            .min_by(|&a, &b| u[a].abs().total_cmp(&u[b].abs()))
            .unwrap_or(0);
        let mut axis = [0.0; 3];
        axis[least] = 1.0;
        let x = unit(sub(axis, scale(u, dot(axis, u))))?;
        let y = cross(u, x);
        Some(FacePlane { origin, x, y, u })
    }

    fn to2(&self, p: [f64; 3]) -> P2 {
        let d = sub(p, self.origin);
        [dot(d, self.x), dot(d, self.y)]
    }

    /// How far above the face's plane a point is.
    fn height(&self, p: [f64; 3]) -> f64 {
        dot(sub(p, self.origin), self.u)
    }

    fn to3(&self, p: P2, h: f64) -> [f64; 3] {
        add(
            add(self.origin, scale(self.x, p[0])),
            add(scale(self.y, p[1]), scale(self.u, h)),
        )
    }

    /// A direction of the plane in the model.
    fn dir3(&self, d: P2) -> [f64; 3] {
        add(scale(self.x, d[0]), scale(self.y, d[1]))
    }

    /// A direction of the model in the plane (unit; None across it).
    fn dir2(&self, d: [f64; 3]) -> Option<P2> {
        let v = [dot(d, self.x), dot(d, self.y)];
        let l = len2(v);
        (l > 1e-12 && dot(d, self.u).abs() <= 1e-6 * norm(d).max(1e-12)).then(|| scale2(v, 1.0 / l))
    }
}

/// A straight or round piece of an edge or a path in the face's plane.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece {
    Line {
        start: P2,
        end: P2,
    },
    /// About `center` from the angle `start` by `sweep` (counter-clockwise
    /// positive; a whole circle is ±2π).
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Piece {
    fn at(&self, t: f64) -> P2 {
        match *self {
            Piece::Line { start, end } => add2(start, scale2(sub2(end, start), t)),
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let a = start + t * sweep;
                [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
            }
        }
    }

    fn start(&self) -> P2 {
        self.at(0.0)
    }

    fn end(&self) -> P2 {
        self.at(1.0)
    }

    /// The unit tangent at `t`, along the piece.
    fn tangent(&self, t: f64) -> P2 {
        match *self {
            Piece::Line { start, end } => {
                let d = sub2(end, start);
                scale2(d, 1.0 / len2(d).max(1e-300))
            }
            Piece::Arc { start, sweep, .. } => {
                let a = start + t * sweep;
                let s = sweep.signum();
                [-a.sin() * s, a.cos() * s]
            }
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Piece::Line { start, end } => len2(sub2(end, start)),
            Piece::Arc { radius, sweep, .. } => radius * sweep.abs(),
        }
    }

    fn reversed(&self) -> Piece {
        match *self {
            Piece::Line { start, end } => Piece::Line {
                start: end,
                end: start,
            },
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
            } => Piece::Arc {
                center,
                radius,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }

    fn closed(&self) -> bool {
        matches!(*self, Piece::Arc { sweep, .. } if sweep.abs() >= TAU - 1e-9)
    }

    /// A line shortened by `from_start` and `from_end`.
    fn trimmed(&self, from_start: f64, from_end: f64) -> Piece {
        match *self {
            Piece::Line { start, end } => {
                let t = self.tangent(0.0);
                Piece::Line {
                    start: add2(start, scale2(t, from_start)),
                    end: sub2(end, scale2(t, from_end)),
                }
            }
            arc => arc,
        }
    }

    /// The piece as a curve of the model at `h` above the face.
    fn curve3(&self, plane: &FacePlane, h: f64) -> Curve3 {
        match *self {
            Piece::Line { start, end } => Curve3::Line {
                start: plane.to3(start, h),
                end: plane.to3(end, h),
            },
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                // About the normal counter-clockwise, against it clockwise:
                // the parameter runs up either way.
                let (normal, first) = if sweep > 0.0 {
                    (plane.u, start)
                } else {
                    (scale(plane.u, -1.0), -start)
                };
                Curve3::Conic {
                    center: plane.to3(center, h),
                    normal,
                    x_axis: plane.x,
                    major: radius,
                    minor: radius,
                    start: first,
                    end: first + sweep.abs(),
                    closed: self.closed(),
                }
            }
        }
    }
}

/// A curve of the model as pieces in the face's plane: a line or a
/// circle's arc lying in a plane parallel to the face, at the height it
/// has above the face; None for any other curve.
fn piece_of(curve: &Curve3, plane: &FacePlane) -> Option<(Piece, f64)> {
    match curve {
        Curve3::Line { start, end } => {
            let (h0, h1) = (plane.height(*start), plane.height(*end));
            ((h0 - h1).abs() <= JOIN).then(|| {
                (
                    Piece::Line {
                        start: plane.to2(*start),
                        end: plane.to2(*end),
                    },
                    h0,
                )
            })
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let n = unit(*normal)?;
            let along = dot(n, plane.u);
            if (major - minor).abs() > 1e-9 * major.max(1.0) || (along.abs() - 1.0).abs() > 1e-9 {
                return None;
            }
            let x = plane.dir2(*x_axis)?;
            let ax = x[1].atan2(x[0]);
            let sweep = if *closed { TAU } else { end - start };
            let piece = if along > 0.0 {
                Piece::Arc {
                    center: plane.to2(*center),
                    radius: *major,
                    start: ax + start,
                    sweep,
                }
            } else {
                Piece::Arc {
                    center: plane.to2(*center),
                    radius: *major,
                    start: ax - start,
                    sweep: -sweep,
                }
            };
            Some((piece, plane.height(*center)))
        }
        _ => None,
    }
}

/// A curve's ends with the unit tangents there along it, in the face's
/// plane: (start, tangent) and (end, tangent); None when it has none.
fn curve_ends(curve: &Curve3, plane: &FacePlane) -> Option<[(P2, P2); 2]> {
    if let Some((piece, _)) = piece_of(curve, plane) {
        return Some([
            (piece.start(), piece.tangent(0.0)),
            (piece.end(), piece.tangent(1.0)),
        ]);
    }
    match curve {
        Curve3::BSpline { poles, .. } if poles.len() >= 2 => {
            let n = poles.len();
            let first = plane.dir2(sub(poles[1], poles[0]))?;
            let last = plane.dir2(sub(poles[n - 1], poles[n - 2]))?;
            Some([
                (plane.to2(poles[0]), first),
                (plane.to2(poles[n - 1]), last),
            ])
        }
        Curve3::Conic { .. } => {
            // An ellipse: its ends and tangents from points close by.
            let point = |c: &Curve3, t: f64| -> Option<[f64; 3]> {
                if let Curve3::Conic {
                    center,
                    normal,
                    x_axis,
                    major,
                    minor,
                    ..
                } = c
                {
                    let y = cross(unit(*normal)?, unit(*x_axis)?);
                    Some(add(
                        *center,
                        add(
                            scale(unit(*x_axis)?, major * t.cos()),
                            scale(y, minor * t.sin()),
                        ),
                    ))
                } else {
                    None
                }
            };
            let Curve3::Conic { start, end, .. } = curve else {
                return None;
            };
            let h = 1e-6 * (end - start).abs().max(1e-6);
            let p0 = point(curve, *start)?;
            let p1 = point(curve, *end)?;
            let t0 = plane.dir2(sub(point(curve, start + h)?, p0))?;
            let t1 = plane.dir2(sub(p1, point(curve, end - h)?))?;
            Some([(plane.to2(p0), t0), (plane.to2(p1), t1)])
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The plan: runs of pieces the section sweeps along and the places the bit
// turns where it is.

/// The cut being made: the bit, its depth and the face's plane.
struct Cut<'a> {
    bit: &'a RouterBit,
    depth: f64,
    frame: FacePlane,
}

impl Cut<'_> {
    /// The highest the section goes above the cutter's lowest point.
    fn top(&self) -> f64 {
        self.depth + MARGIN
    }

    /// The height of the cutter's lowest point above the face (below it).
    fn tip(&self) -> f64 {
        -self.depth
    }
}

/// What a run's section is: the edge profile (what the bit cuts past the
/// bearing, on the left of the run, reaching `outside` to its right), or
/// the bit's whole section about the path.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Section {
    Edge { outside: f64 },
    Whole,
}

/// A run: pieces joined smoothly, the section swept along them.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    pieces: Vec<Piece>,
    section: Section,
}

/// Runs and the places the bit turns where it is.
#[derive(Debug, Clone, Default, PartialEq)]
struct Plan {
    runs: Vec<Run>,
    turns: Vec<P2>,
}

/// How a run ends at a join or a free end.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    /// As the edge ends.
    Exact,
    /// Run on past it, straight.
    Extend(f64),
    /// Stopped short of it by `by`, the bit turning at `turn`.
    Stop { by: f64, turn: P2 },
}

/// How the bit's profile runs at a corner of the edges turning by `angle`
/// (left positive, the material on the left) between the pieces `a`
/// (arriving) and `b` (leaving): what `a`'s run does at its end and `b`'s
/// at its start.
fn corner(a: &Piece, b_tangent: P2, b_line: bool, bearing: f64) -> Result<(End, End), String> {
    let ta = a.tangent(1.0);
    let angle = turn(ta, b_tangent);
    if angle > 0.0 {
        // An outside corner: the runs meet, each past the corner where it
        // runs on outside the material.
        let end = if angle >= FRAC_PI_2 - 1e-9 {
            End::Extend(MARGIN)
        } else {
            End::Exact
        };
        return Ok((end, end));
    }
    // An inside corner: the bearing stops where it touches the next side.
    if !(matches!(a, Piece::Line { .. }) && b_line) {
        return Err(
            "Router Edge cannot yet stop the profile at an inside corner of a round edge"
                .to_owned(),
        );
    }
    let by = bearing * (-angle / 2.0).tan();
    let v = a.end();
    let out = scale2(left(ta), -1.0);
    let at = add2(add2(v, scale2(out, bearing)), scale2(ta, -by));
    Ok((End::Stop { by, turn: at }, End::Stop { by, turn: at }))
}

/// The edges' pieces with the material on their left, joined into chains:
/// (pieces in order, closed).
fn chains(mut left_over: Vec<Piece>) -> Result<Vec<(Vec<Piece>, bool)>, String> {
    let mut out = Vec::new();
    while !left_over.is_empty() {
        // A chain starts where no piece ends, else anywhere on a loop.
        let first = (0..left_over.len())
            .find(|&i| {
                !left_over
                    .iter()
                    .enumerate()
                    .any(|(j, p)| j != i && near(p.end(), left_over[i].start()))
            })
            .unwrap_or(0);
        let mut chain = vec![left_over.remove(first)];
        let mut closed = chain[0].closed();
        while !closed {
            let end = chain.last().map(Piece::end).unwrap_or_default();
            if near(end, chain[0].start()) && chain.len() > 1 {
                closed = true;
                break;
            }
            match left_over.iter().position(|p| near(p.start(), end)) {
                Some(i) => chain.push(left_over.remove(i)),
                None => break,
            }
        }
        out.push((chain, closed));
    }
    Ok(out)
}

/// The face's sides at a free end: the tangent of the side leaving `at`
/// along the outline (`leaving`) or arriving there, other than `own`, and
/// whether it is straight.
fn neighbour(
    outline: &[Curve3],
    plane: &FacePlane,
    at: P2,
    own: &Piece,
    leaving: bool,
) -> Option<(P2, bool)> {
    for curve in outline {
        let Some([(s, ts), (e, te)]) = curve_ends(curve, plane) else {
            continue;
        };
        // The picked edge itself.
        let same = (near(s, own.start()) && near(e, own.end()))
            || (near(s, own.end()) && near(e, own.start()));
        if same {
            continue;
        }
        let straight = matches!(curve, Curve3::Line { .. });
        // The side's direction away from `at`, then as the outline runs.
        let away = if near(s, at) {
            ts
        } else if near(e, at) {
            scale2(te, -1.0)
        } else {
            continue;
        };
        return Some((if leaving { away } else { scale2(away, -1.0) }, straight));
    }
    None
}

/// The plan of a cut along edges of the face.
fn edge_plan<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
    edges: &[EdgeName],
    cut: &Cut<'_>,
) -> Result<Plan, String> {
    let plane = &cut.frame;
    let mut pieces = Vec::new();
    for edge in edges {
        let curves = kernel
            .curves_of(shape, &TopoName::Edge(edge.clone()))
            .map_err(kernel_error)?;
        if curves.is_empty() {
            return Err("an edge picked is not on the body".to_owned());
        }
        for c in &curves {
            let (piece, h) = piece_of(c, plane).ok_or(
                "Router Edge follows straight and round edges only, square to the face's normal",
            )?;
            if h.abs() > 1e-6 {
                return Err("an edge picked is not on the face the router sits on".to_owned());
            }
            pieces.push(piece);
        }
    }
    // The material's side of each piece: just inside the face, beside the
    // edge's middle.
    let mut probes = Vec::with_capacity(pieces.len() * 2);
    for p in &pieces {
        let d = (p.length() / 10.0).min(0.05);
        let m = p.at(0.5);
        let n = left(p.tangent(0.5));
        probes.push(plane.to3(add2(m, scale2(n, d)), -d));
        probes.push(plane.to3(sub2(m, scale2(n, d)), -d));
    }
    let inside = kernel.points_inside(shape, &probes).map_err(kernel_error)?;
    let pieces: Vec<Piece> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| match (inside[2 * i], inside[2 * i + 1]) {
            (true, false) => Ok(*p),
            (false, true) => Ok(p.reversed()),
            _ => Err("Router Edge cannot tell which side of an edge the material is on".to_owned()),
        })
        .collect::<Result<_, _>>()?;
    let outline = kernel
        .curves_of(shape, &TopoName::Face(face.clone()))
        .map_err(kernel_error)?;
    let bearing = cut.bit.bearing_radius();
    let reach = cut.bit.reach_to(cut.top()) - bearing;
    let mut plan = Plan::default();
    for (chain, closed) in chains(pieces)? {
        // Round edges: the profile must fit inside an outside round, and
        // the bearing (and the margin outside) inside an inside one.
        let mut outside = MARGIN;
        for piece in &chain {
            if let Piece::Arc { radius, sweep, .. } = *piece {
                if sweep > 0.0 && reach >= radius - 1e-9 {
                    return Err(
                        "a round edge is tighter than the router bit's profile is wide".to_owned(),
                    );
                }
                if sweep < 0.0 {
                    if radius < bearing - 1e-9 {
                        return Err(
                            "a round inside edge is tighter than the router bit's bearing"
                                .to_owned(),
                        );
                    }
                    outside = outside.min(radius / 2.0);
                }
            }
        }
        let section = Section::Edge { outside };
        let n = chain.len();
        // The joins: (end of the run before, start of the run after) for
        // each corner; None where the pieces join smoothly.
        let mut joins: Vec<Option<(End, End)>> = Vec::with_capacity(n);
        for i in 0..n {
            let next = if i + 1 < n {
                Some(i + 1)
            } else if closed {
                Some(0)
            } else {
                None
            };
            joins.push(match next {
                // A whole circle joins itself smoothly.
                Some(_) if chain[i].closed() => None,
                Some(j) => {
                    let tb = chain[j].tangent(0.0);
                    if turn(chain[i].tangent(1.0), tb).abs() < SMOOTH {
                        None
                    } else {
                        Some(corner(
                            &chain[i],
                            tb,
                            matches!(chain[j], Piece::Line { .. }),
                            bearing,
                        )?)
                    }
                }
                None => None,
            });
        }
        // The free ends of an open chain.
        let mut first_end = End::Exact;
        let mut last_end = End::Exact;
        if !closed {
            let first = &chain[0];
            if let Some((t_in, straight)) = neighbour(&outline, plane, first.start(), first, false)
            {
                // The side arriving at the start, as a piece ending there.
                let arriving = Piece::Line {
                    start: sub2(first.start(), t_in),
                    end: first.start(),
                };
                if !straight && turn(t_in, first.tangent(0.0)) < -SMOOTH {
                    return Err(
                        "Router Edge cannot yet stop the profile against a round side".to_owned(),
                    );
                }
                if turn(t_in, first.tangent(0.0)).abs() >= SMOOTH {
                    first_end = corner(
                        &arriving,
                        first.tangent(0.0),
                        matches!(first, Piece::Line { .. }),
                        bearing,
                    )?
                    .1;
                }
            }
            let last = &chain[n - 1];
            if let Some((t_out, straight)) = neighbour(&outline, plane, last.end(), last, true) {
                if !straight && turn(last.tangent(1.0), t_out) < -SMOOTH {
                    return Err(
                        "Router Edge cannot yet stop the profile against a round side".to_owned(),
                    );
                }
                if turn(last.tangent(1.0), t_out).abs() >= SMOOTH {
                    last_end = corner(last, t_out, straight, bearing)?.0;
                }
            }
        }
        // The runs between the corners: start at a corner on a loop.
        let start = if closed {
            match joins.iter().position(Option::is_some) {
                // After the corner at the end of piece i.
                Some(i) => (i + 1) % n,
                // A loop without corners is one run all round.
                None => {
                    plan.runs.push(Run {
                        pieces: chain.clone(),
                        section,
                    });
                    continue;
                }
            }
        } else {
            0
        };
        let mut run: Vec<Piece> = Vec::new();
        let mut run_start = if closed {
            joins[(start + n - 1) % n].map_or(End::Exact, |j| j.1)
        } else {
            first_end
        };
        for k in 0..n {
            let i = (start + k) % n;
            run.push(chain[i]);
            let last_piece = k + 1 == n;
            let join = if closed || !last_piece {
                joins[i]
            } else {
                None
            };
            if join.is_none() && !last_piece {
                continue;
            }
            let run_end = match join {
                Some(j) => j.0,
                None => last_end,
            };
            plan.runs.push(Run {
                pieces: ended(std::mem::take(&mut run), run_start, run_end)?,
                section,
            });
            for end in [run_start, run_end] {
                if let End::Stop { turn: at, .. } = end
                    && !plan.turns.iter().any(|t| near(*t, at))
                {
                    plan.turns.push(at);
                }
            }
            if let Some(j) = join {
                run_start = j.1;
            }
        }
    }
    Ok(plan)
}

/// A run's pieces with its ends extended or stopped short.
fn ended(mut pieces: Vec<Piece>, start: End, end: End) -> Result<Vec<Piece>, String> {
    let too_short =
        || "an edge between inside corners is too short for the router bit's bearing".to_owned();
    if let End::Stop { by, .. } = start {
        let first = pieces[0];
        if by >= first.length() - 1e-9 {
            return Err(too_short());
        }
        pieces[0] = first.trimmed(by, 0.0);
    }
    if let End::Stop { by, .. } = end {
        let n = pieces.len();
        let last = pieces[n - 1];
        if by >= last.length() - 1e-9 {
            return Err(too_short());
        }
        pieces[n - 1] = last.trimmed(0.0, by);
    }
    if let End::Extend(by) = start {
        let p = pieces[0].start();
        let t = pieces[0].tangent(0.0);
        pieces.insert(
            0,
            Piece::Line {
                start: sub2(p, scale2(t, by)),
                end: p,
            },
        );
    }
    if let End::Extend(by) = end {
        let last = pieces[pieces.len() - 1];
        let p = last.end();
        let t = last.tangent(1.0);
        pieces.push(Piece::Line {
            start: p,
            end: add2(p, scale2(t, by)),
        });
    }
    Ok(pieces)
}

/// The plan of a cut along a path.
fn path_plan(
    curves: &[PathCurve],
    cut: &Cut<'_>,
    ends: RouterEnds,
    reach: f64,
) -> Result<Plan, String> {
    let plane = &cut.frame;
    let mut pieces = Vec::with_capacity(curves.len());
    let mut height = None;
    for c in curves {
        let (piece, h) = piece_of(&c.curve, plane).ok_or(
            "Router Edge follows a path of straight lines and arcs, in a plane parallel to the face",
        )?;
        if height.is_some_and(|first: f64| (first - h).abs() > 1e-6) {
            return Err(
                "the path must lie in a plane parallel to the face the router sits on".to_owned(),
            );
        }
        height = Some(h);
        pieces.push(piece);
    }
    if pieces.is_empty() {
        return Err("the path has no curves".to_owned());
    }
    for pair in pieces.windows(2) {
        if !near(pair[0].end(), pair[1].start()) {
            return Err("the path's curves must join end to end".to_owned());
        }
    }
    let widest = cut.bit.reach_to(cut.top());
    for piece in &pieces {
        if let Piece::Arc { radius, .. } = piece
            && radius - widest <= 1e-9
        {
            return Err("a curve of the path is tighter than the router bit's radius".to_owned());
        }
    }
    let n = pieces.len();
    let closed = pieces[0].closed() || (n > 1 && near(pieces[n - 1].end(), pieces[0].start()));
    let mut plan = Plan::default();
    // Runs between the sharp corners, where the bit turns where it is.
    let sharp =
        |i: usize, j: usize| turn(pieces[i].tangent(1.0), pieces[j].tangent(0.0)).abs() >= SMOOTH;
    let corners: Vec<usize> = (0..n)
        .filter(|&i| {
            if i + 1 < n {
                sharp(i, i + 1)
            } else {
                closed && !pieces[i].closed() && sharp(i, 0)
            }
        })
        .collect();
    let start = if closed {
        match corners.first() {
            Some(&i) => (i + 1) % n,
            None => {
                plan.runs.push(Run {
                    pieces,
                    section: Section::Whole,
                });
                return Ok(plan);
            }
        }
    } else {
        0
    };
    let (stop_start, stop_end) = ends.stops();
    let mut run = Vec::new();
    let mut first_run = true;
    for k in 0..n {
        let i = (start + k) % n;
        run.push(pieces[i]);
        let last = k + 1 == n;
        if corners.contains(&i) {
            plan.turns.push(pieces[i].end());
        } else if !last {
            continue;
        }
        let mut run_pieces = std::mem::take(&mut run);
        if !closed {
            // A free end runs out through the body, or stops.
            if first_run {
                if stop_start {
                    plan.turns.push(pieces[0].start());
                } else {
                    run_pieces = ended(run_pieces, End::Extend(reach), End::Exact)?;
                }
            }
            if last {
                if stop_end {
                    plan.turns.push(pieces[n - 1].end());
                } else {
                    run_pieces = ended(run_pieces, End::Exact, End::Extend(reach))?;
                }
            }
        }
        plan.runs.push(Run {
            pieces: run_pieces,
            section: Section::Whole,
        });
        first_run = false;
    }
    Ok(plan)
}

// ---------------------------------------------------------------------------
// The tool: the sections swept along the runs and the bit turned where it
// turns.

/// A loop of segment geometries as a region, their curves numbered from
/// `first`.
fn region(first: u32, geometries: Vec<SegmentGeometry>) -> ProfileRegion {
    let n = geometries.len() as u32;
    let id = |i: u32| curve(first + (i % n));
    let segments: Vec<ProfileSegment> = geometries
        .into_iter()
        .zip(0..n)
        .map(|(geometry, i)| ProfileSegment {
            key: SegmentKey::between(id(i), id(i + n - 1), id(i + 1)),
            geometry,
        })
        .collect();
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    }
}

/// A piece of the bit's edge as a segment of a profile.
fn geometry(segment: &BitSegment) -> SegmentGeometry {
    match *segment {
        BitSegment::Line { start, end } => SegmentGeometry::Line { start, end },
        BitSegment::Arc { .. } => {
            let (center, radius, a0, sweep) = segment.arc_angles();
            // Counter-clockwise from the lower angle.
            let (start_angle, end_angle) = if sweep > 0.0 {
                (a0, a0 + sweep)
            } else {
                (a0 + sweep, a0)
            };
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            }
        }
    }
}

fn line(start: P2, end: P2) -> Option<SegmentGeometry> {
    (len2(sub2(end, start)) > 1e-9).then_some(SegmentGeometry::Line { start, end })
}

/// The section of a run in (x, h): x across the run (into the material on
/// the left for an edge), h up from the cutter's lowest point.
fn section(cut: &Cut<'_>, kind: Section) -> Vec<SegmentGeometry> {
    let top = cut.top();
    let edge = cut.bit.envelope_to(top);
    let first = edge.first().map_or([0.0, 0.0], BitSegment::start);
    let last = edge.last().map_or([0.0, top], BitSegment::end);
    let mut out = Vec::new();
    match kind {
        Section::Edge { outside } => {
            // The cutting edge less the bearing's radius, from the side out.
            let b = cut.bit.bearing_radius();
            out.extend(line([-outside, 0.0], [first[0] - b, 0.0]));
            out.extend(edge.iter().map(|s| geometry(&s.shifted(-b))));
            out.extend(line([last[0] - b, top], [-outside, top]));
            out.extend(line([-outside, top], [-outside, 0.0]));
        }
        Section::Whole => {
            out.extend(line([-first[0], 0.0], [first[0], 0.0]));
            out.extend(edge.iter().map(geometry));
            out.extend(line([last[0], top], [-last[0], top]));
            out.extend(edge.iter().rev().map(|s| geometry(&s.mirrored_back())));
        }
    }
    out
}

/// The bit's half section about its axis, for a turn.
fn half_section(cut: &Cut<'_>) -> Vec<SegmentGeometry> {
    let top = cut.top();
    let edge = cut.bit.envelope_to(top);
    let first = edge.first().map_or([0.0, 0.0], BitSegment::start);
    let last = edge.last().map_or([0.0, top], BitSegment::end);
    let mut out = Vec::new();
    out.extend(line([0.0, 0.0], [first[0], 0.0]));
    out.extend(edge.iter().map(geometry));
    out.extend(line([last[0], top], [0.0, top]));
    out.extend(line([0.0, top], [0.0, 0.0]));
    out
}

/// The tool's solids of a plan.
fn build<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    cut: &Cut<'_>,
    plan: &Plan,
) -> Result<Vec<K::Shape>, String> {
    let plane = &cut.frame;
    let tip = cut.tip();
    let mut solids = Vec::new();
    let mut k = 0u32;
    for run in &plan.runs {
        let first = 1 + STRIDE * k;
        k += 1;
        let start = run.pieces[0].start();
        let across = left(run.pieces[0].tangent(0.0));
        let frame = SketchFrame {
            origin: plane.to3(start, tip),
            x_axis: plane.dir3(across),
            y_axis: plane.u,
        };
        let regions = [region(first, section(cut, run.section))];
        let path: Vec<PathCurve> = run
            .pieces
            .iter()
            .enumerate()
            .map(|(i, p)| PathCurve {
                name: format!("c{}", first + STRIDE / 2 + i as u32),
                curve: p.curve3(plane, tip),
            })
            .collect();
        let solid = ctx
            .kernel
            .sweep(&SweepSpec {
                feature: ctx.uid,
                frame,
                regions: &regions,
                path: &path,
                extent1: 1.0,
                extent2: 0.0,
                orientation: SweepOrientation::Perpendicular,
                twist: 0.0,
                taper: 0.0,
                guide: None,
                binormal: Some(plane.u),
                end_scale: 1.0,
                path_frame: None,
            })
            .map_err(kernel_error)?;
        solids.push(solid);
    }
    for at in &plan.turns {
        let first = 1 + STRIDE * k;
        k += 1;
        let origin = plane.to3(*at, tip);
        let regions = [region(first, half_section(cut))];
        let solid = ctx
            .kernel
            .revolve(&RevolveSpec {
                feature: ctx.uid,
                frame: SketchFrame {
                    origin,
                    x_axis: plane.x,
                    y_axis: plane.u,
                },
                regions: &regions,
                axis: Axis {
                    origin,
                    direction: plane.u,
                },
                angle1: TAU,
                angle2: None,
                target: None,
            })
            .map_err(kernel_error)?;
        solids.push(solid);
    }
    Ok(solids)
}

/// The tool's solids joined where they meet.
fn fuse<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    solids: Vec<K::Shape>,
) -> Result<K::Shape, String> {
    let mut parts: Vec<K::Shape> = Vec::new();
    for solid in solids {
        if parts.is_empty() {
            parts.push(solid);
            continue;
        }
        let output = {
            let targets: Vec<&K::Shape> = parts.iter().collect();
            ctx.boolean(BooleanOp::Join, &targets, &solid)
                .map_err(kernel_error)?
        };
        let mut next: Vec<K::Shape> = parts
            .iter()
            .zip(&output.touched)
            .filter(|(_, touched)| !**touched)
            .map(|(part, _)| part.clone())
            .collect();
        next.extend(output.pieces.into_iter().map(|piece| piece.shape));
        parts = next;
    }
    if parts.is_empty() {
        return Err("Router Edge has nothing to cut".to_owned());
    }
    one_shape(ctx.kernel, parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{FeatureDef, ValueInput};

    fn parse(json: &str) -> FeatureDef<ValueInput> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_definition_round_trips_with_its_slots() {
        let short = r#"{"type":"router_edge","body":"F1.b0","face":"F1:top","edges":["E{F1:side0|F1:top}"],"profile":"roundover","radius":6.0}"#;
        assert_eq!(serde_json::to_string(&parse(short)).unwrap(), short);
        let full = r#"{"type":"router_edge","body":"F1.b0","face":"F1:top","path":{"sketch":"F2","curves":["c1"]},"profile":"dovetail","diameter":14.0,"angle":0.25,"length":12.0,"bearing":0.0,"depth":8.0,"ends":"stopped_end"}"#;
        let def = parse(full);
        assert_eq!(serde_json::to_string(&def).unwrap(), full);
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(slots, ["diameter", "angle", "length", "bearing", "depth"]);
    }

    fn plane() -> FacePlane {
        FacePlane::new([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]).unwrap()
    }

    #[test]
    fn arcs_come_into_the_plane_both_ways_round() {
        let plane = plane();
        // A quarter circle about the face's normal, and the same against it.
        let quarter = |normal: f64, minor: f64| Curve3::Conic {
            center: [10.0, 0.0, 0.0],
            normal: [0.0, 0.0, normal],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor,
            start: 0.0,
            end: FRAC_PI_2,
            closed: false,
        };
        let ccw = quarter(1.0, 5.0);
        let (piece, h) = piece_of(&ccw, &plane).unwrap();
        assert!(h.abs() < 1e-12);
        let p = plane.to2([15.0, 0.0, 0.0]);
        assert!(near(piece.start(), p), "{:?}", piece.start());
        let q = plane.to2([10.0, 5.0, 0.0]);
        assert!(near(piece.end(), q), "{:?}", piece.end());
        let cw = quarter(-1.0, 5.0);
        let (piece, _) = piece_of(&cw, &plane).unwrap();
        assert!(near(piece.end(), plane.to2([10.0, -5.0, 0.0])));
        // Back to the model: the same points.
        let back = piece.curve3(&plane, -2.0);
        let (again, h) = piece_of(&back, &plane).unwrap();
        assert!((h + 2.0).abs() < 1e-12);
        assert!(near(again.start(), piece.start()) && near(again.end(), piece.end()));
        // An ellipse is no piece.
        let ellipse = quarter(1.0, 3.0);
        assert!(piece_of(&ellipse, &plane).is_none());
    }

    fn square_bit() -> RouterBit {
        RouterBit {
            profile: RouterProfile::Chamfer,
            diameter: 30.0,
            angle: 45.0,
            bearing: 10.0,
            ..RouterBit::default()
        }
    }

    #[test]
    fn an_inside_corner_stops_the_runs_where_the_bearing_touches() {
        // Material on the left: along +x, then turning right down -y.
        let a = Piece::Line {
            start: [0.0, 0.0],
            end: [50.0, 0.0],
        };
        let (end, start) = corner(&a, [0.0, -1.0], true, 5.0).unwrap();
        let End::Stop { by, turn } = end else {
            panic!("{end:?}");
        };
        assert!((by - 5.0).abs() < 1e-9);
        assert!(near(turn, [45.0, -5.0]), "{turn:?}");
        assert_eq!(end, start);
        // An outside corner at a right angle runs on past it.
        let (end, _) = corner(&a, [0.0, 1.0], true, 5.0).unwrap();
        assert_eq!(end, End::Extend(MARGIN));
    }

    #[test]
    fn sections_close_counter_clockwise() {
        let bit = square_bit();
        let cut = Cut {
            bit: &bit,
            depth: 4.0,
            frame: plane(),
        };
        for kind in [Section::Edge { outside: MARGIN }, Section::Whole] {
            let loop_ = section(&cut, kind);
            let ends: Vec<(P2, P2)> = loop_
                .iter()
                .map(|g| match g {
                    SegmentGeometry::Line { start, end } => (*start, *end),
                    _ => panic!("a chamfer's section is straight"),
                })
                .collect();
            for (i, (_, end)) in ends.iter().enumerate() {
                let next = ends[(i + 1) % ends.len()].0;
                assert!(near(*end, next), "{kind:?} {ends:?}");
            }
            let area: f64 = ends.iter().map(|(s, e)| cross2(*s, *e)).sum::<f64>() / 2.0;
            assert!(area > 0.0, "{kind:?} {area}");
        }
        // The edge section: from 1 outside the side; the chamfer from the
        // side at the cutter's lowest point out to 5 at the section's top,
        // 1 above the face (the face at h = 4, where it is 4 in).
        let edge = section(&cut, Section::Edge { outside: MARGIN });
        let SegmentGeometry::Line { start, end } = edge[1] else {
            panic!("{edge:?}");
        };
        assert!(near(start, [0.0, 0.0]) && near(end, [5.0, 5.0]), "{edge:?}");
        // The half section: the bottom, the chamfer, the top, the axis.
        let half = half_section(&cut);
        assert_eq!(half.len(), 4);
    }

    #[test]
    fn a_path_stopped_at_its_end_turns_the_bit_there() {
        let bit = RouterBit {
            profile: RouterProfile::Straight,
            diameter: 10.0,
            length: 20.0,
            ..RouterBit::default()
        };
        let cut = Cut {
            bit: &bit,
            depth: 8.0,
            frame: plane(),
        };
        let path = [PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Line {
                start: [50.0, 0.0, 0.0],
                end: [50.0, 40.0, 0.0],
            },
        }];
        let plan = path_plan(&path, &cut, RouterEnds::StoppedEnd, 100.0).unwrap();
        assert_eq!(plan.turns.len(), 1);
        assert!(near(plan.turns[0], plane().to2([50.0, 40.0, 0.0])));
        assert_eq!(plan.runs.len(), 1);
        // The start runs out 100 before the path.
        assert_eq!(plan.runs[0].pieces.len(), 2);
        assert!(near(
            plan.runs[0].pieces[0].start(),
            plane().to2([50.0, -100.0, 0.0])
        ));
        // Two lines at a right angle: two runs and a turn at the corner.
        let corner_path = [
            path[0].clone(),
            PathCurve {
                name: "c2".to_owned(),
                curve: Curve3::Line {
                    start: [50.0, 40.0, 0.0],
                    end: [80.0, 40.0, 0.0],
                },
            },
        ];
        let plan = path_plan(&corner_path, &cut, RouterEnds::Stopped, 100.0).unwrap();
        assert_eq!(plan.runs.len(), 2);
        assert_eq!(plan.turns.len(), 3);
        // A path that rises is refused.
        let rising = [PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Line {
                start: [0.0, 0.0, 0.0],
                end: [10.0, 0.0, 5.0],
            },
        }];
        assert!(path_plan(&rising, &cut, RouterEnds::Through, 100.0).is_err());
    }

    #[test]
    fn edges_chain_end_to_end_and_close() {
        let square = vec![
            Piece::Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            },
            Piece::Line {
                start: [0.0, 10.0],
                end: [0.0, 0.0],
            },
            Piece::Line {
                start: [10.0, 0.0],
                end: [10.0, 10.0],
            },
            Piece::Line {
                start: [10.0, 10.0],
                end: [0.0, 10.0],
            },
        ];
        let found = chains(square).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].1);
        assert_eq!(found[0].0.len(), 4);
        let open = chains(vec![
            Piece::Line {
                start: [10.0, 0.0],
                end: [10.0, 10.0],
            },
            Piece::Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            },
        ])
        .unwrap();
        assert_eq!(open.len(), 1);
        assert!(!open[0].1);
        assert_eq!(open[0].0[0].start(), [0.0, 0.0]);
    }
}
