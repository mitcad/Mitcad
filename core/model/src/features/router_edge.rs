// SPDX-License-Identifier: MIT
//! Router Edge (mitcad#2604, step 6; reference/manufacturing.md "Router Edge"): a router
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
//!   turning there leaves its own round: the runs' section turned about
//!   the bit's axis from the end of the run arriving to the start of the
//!   one leaving, where no run cuts, so that they meet face to face
//!   (mitcad#4949; the tool and the cut are checked for every run and
//!   turn, refused in words where the kernel lost one). A free end of the
//!   edges picked runs out past an outside corner, and stops as at an
//!   inside corner where the next side of the face turns in (the bit
//!   turned ahead of the run there, over that side). Straight and round edges are
//!   followed; inside corners between straight ones.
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
use super::path::{CurvePath, SketchCurves};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput, References,
};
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
    /// The cutting diameter at the tip, independent of the guide bearing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_diameter: Option<P>,
    /// A custom profile's points (r, h) from the bottom of the cutter up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// A custom profile drawn in a sketch (mitcad#2604, step 6), instead
    /// of `points`: straight lines joined end to end, r each point's
    /// distance from the sketch's Y axis, h its height above the lowest
    /// end; parametric, the bit follows the sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_sketch: Option<SketchCurves>,
    /// How deep the cutter's lowest point goes below the face; the
    /// profile's height without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// How a path's ends end.
    #[serde(default, skip_serializing_if = "is_through")]
    pub ends: RouterEnds,
    /// The tool the sizes were taken from (mitcad#7226): for the panel only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutter: Option<super::CutterOrigin>,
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
            tip_diameter: option,
            points: clone,
            profile_sketch: clone,
            depth: option,
            ends: copy,
            cutter: clone,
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
        if let Some(profile) = &self.profile_sketch {
            profile.add_references(&mut references);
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
        match &self.profile_sketch {
            Some(_) if self.profile != RouterProfile::Custom => {
                return Err("only a custom profile is drawn in a sketch".to_owned());
            }
            Some(_) if !self.points.is_empty() => {
                return Err(
                    "a custom profile has its points or is drawn in a sketch, not both".to_owned(),
                );
            }
            Some(profile) => profile
                .check(ctx)
                .map_err(|e| format!("profile_sketch: {e}"))?,
            None => {
                if self.profile == RouterProfile::Custom && self.points.len() < 2 {
                    return Err("a custom profile needs two points or more".to_owned());
                }
                if self.profile != RouterProfile::Custom && !self.points.is_empty() {
                    return Err("only a custom profile has points".to_owned());
                }
            }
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
        for (slot, what) in [
            (self.quirk, "quirk"),
            (self.bearing, "bearing diameter"),
            (self.tip_diameter, "tip diameter"),
        ] {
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

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        // Not stored: the bit's centre lines are made again.
        false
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
            tip_diameter: Self::value(ctx, self.tip_diameter, |v| {
                check_not_negative(v, "tip diameter")
            })?,
            points: match &self.profile_sketch {
                Some(profile) => sketch_profile(ctx, profile)?,
                None => self.points.clone(),
            },
        };
        bit.check().map_err(|e| lower_first(&e))?;
        let depth = depth.unwrap_or_else(|| bit.default_depth());
        if depth > bit.cutting_length() + 1e-9 {
            return Err("the cut is deeper than the router bit's cutting length".to_owned());
        }
        Ok((bit, depth))
    }
}

/// A custom profile's points from its sketch (mitcad#2604, step 6): the
/// straight lines picked, joined end to end into one open line, from its
/// lower end up; each point's r its distance from the sketch's Y axis, its
/// h its height above that lower end (in the sketch's own coordinates).
fn sketch_profile<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profile: &SketchCurves,
) -> Result<Vec<[f64; 2]>, String> {
    let output = ctx.sketch(profile.sketch)?;
    let mut lines: Vec<(P2, P2)> = Vec::with_capacity(profile.curves.len());
    for uid in &profile.curves {
        match output.solved.curves.get(uid) {
            Some(crate::sketch::geometry::Curve2::Line { a, b }) => lines.push((*a, *b)),
            Some(_) => {
                return Err(
                    "a router bit's profile drawn in a sketch is made of straight lines".to_owned(),
                );
            }
            None => return Err("a line of the router bit's profile is gone".to_owned()),
        }
    }
    profile_points(lines)
}

/// Lines joined end to end into one open line, from its lower end up, as
/// (r, h) points: r the distance from x = 0, h the height above the lower
/// end.
fn profile_points(mut lines: Vec<(P2, P2)>) -> Result<Vec<[f64; 2]>, String> {
    let join = |p: P2, q: P2| len2(sub2(p, q)) <= 1e-6;
    let not_joined =
        || "the router bit's profile lines must join end to end into one open line".to_owned();
    if lines.is_empty() {
        return Err("a router bit's profile drawn in a sketch needs a line".to_owned());
    }
    // Start at an end no other line meets.
    let ends: Vec<P2> = lines.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let lonely = |p: P2| ends.iter().filter(|q| join(p, **q)).count() == 1;
    let start = ends
        .iter()
        .copied()
        .find(|p| lonely(*p))
        .ok_or_else(not_joined)?;
    let mut points = vec![start];
    while !lines.is_empty() {
        let at = *points.last().expect("a point");
        let i = lines
            .iter()
            .position(|(a, b)| join(*a, at) || join(*b, at))
            .ok_or_else(not_joined)?;
        let (a, b) = lines.remove(i);
        points.push(if join(a, at) { b } else { a });
    }
    if points.first().map(|p| p[1]) > points.last().map(|p| p[1]) {
        points.reverse();
    }
    let low = points[0][1];
    Ok(points.iter().map(|p| [p[0].abs(), p[1] - low]).collect())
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
        // Past a free end the bit's centre runs out until the bit is clear
        // of the work (for the milling operation, mitcad#2604 step 7).
        let clear = bit.cutting_diameter() / 2.0 + MARGIN;
        let (tools, centres, plan) = match &self.path {
            None => {
                edges = ctx.require_edges(self.body, &shape, &self.edges)?;
                let (plan, centres) = edge_plan(ctx.kernel, &shape, &face, &edges, &cut, clear)?;
                (build(ctx, &cut, &plan)?, centres, plan)
            }
            Some(path) => {
                let pieces = path.resolve(ctx).map_err(|e| format!("path: {e}"))?;
                let bounds = ctx
                    .kernel
                    .bounding_box(&shape)
                    .map_err(kernel_error)?
                    .ok_or("the body has no extent")?;
                let reach = norm(sub(bounds.max, bounds.min)) + bit.cutting_diameter() + MARGIN;
                let plan = path_plan(&pieces, &cut, self.ends, reach)?;
                let extent = Extent::of(&frame, bounds.min, bounds.max);
                let centres =
                    path_centre(&pieces, &cut, self.ends, &|p, t| extent.exit(p, t) + clear);
                (build(ctx, &cut, &plan)?, centres, plan)
            }
        };
        let router = RouterRun {
            bit: bit.clone(),
            origin: frame.origin,
            axis: frame.u,
            depth,
            chains: centres
                .into_iter()
                .map(|(pieces, closed)| RouterChain {
                    curves: pieces.iter().map(|p| p.curve3(&frame, -depth)).collect(),
                    closed,
                })
                .collect(),
        };
        let tool = fuse(ctx, tools)?;
        // Every run and turn of the plan in the tool, and what they take
        // gone from the body after the cut: never a cut that silently
        // left part of it out (mitcad#4949). Checked where the kernel
        // tells points inside its solids.
        let told = check_tool(ctx.kernel, &tool, &tool_points(&cut, &plan))?;
        let taken = if told {
            cut_points(&cut, &plan)
        } else {
            Vec::new()
        };
        let at: Vec<[f64; 3]> = taken.iter().map(|(p, _)| *p).collect();
        let before = all_inside(ctx.kernel, &shape, &at).unwrap_or_default();
        let changes = apply_tool(
            ctx,
            BooleanOp::Cut,
            &[(self.body, shape.clone())],
            &tool,
            "router edge",
        )?;
        check_cut(ctx.kernel, &changes, &taken, &before)?;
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
            extras: Extras {
                router: Some(std::sync::Arc::new(router)),
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}

/// What the Router Edge milling operation runs of a Router Edge
/// (mitcad#2604, step 7; docs/cam.md, "Router Edge milling"), in the body's
/// component's coordinates: the bit, the face's plane and the bit's centre
/// lines at the cutter's lowest point. Along edges a centre line is the
/// edges moved out by the bearing's radius, round an outside corner on the
/// bearing about it, stopped where the bearing touches the next side at an
/// inside corner; along a path it is the path. A free end that runs out
/// runs on until the bit is clear of the work; a stopped one ends where
/// the model turns the bit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouterRun {
    pub bit: RouterBit,
    /// A point of the face the router sits on.
    pub origin: [f64; 3],
    /// The face's outward normal: the bit's axis, towards the router.
    pub axis: [f64; 3],
    /// How deep the cutter's lowest point goes below the face.
    pub depth: f64,
    pub chains: Vec<RouterChain>,
}

/// A centre line: lines and arcs joined end to end, run from the first's
/// start; closed when the last ends where the first starts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouterChain {
    pub curves: Vec<Curve3>,
    pub closed: bool,
}

/// The body's extent in the face's plane: its bounding box's corners'
/// rectangle there.
struct Extent {
    min: P2,
    max: P2,
}

impl Extent {
    fn of(plane: &FacePlane, lo: [f64; 3], hi: [f64; 3]) -> Extent {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for k in 0..8 {
            let corner = [
                if k & 1 == 0 { lo[0] } else { hi[0] },
                if k & 2 == 0 { lo[1] } else { hi[1] },
                if k & 4 == 0 { lo[2] } else { hi[2] },
            ];
            let p = plane.to2(corner);
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        Extent { min, max }
    }

    /// How far from `p` along the unit direction `t` the extent is left
    /// behind (zero outside it).
    fn exit(&self, p: P2, t: P2) -> f64 {
        let mut out = f64::INFINITY;
        for i in 0..2 {
            if t[i].abs() > 1e-12 {
                let side = if t[i] > 0.0 { self.max[i] } else { self.min[i] };
                out = out.min((side - p[i]) / t[i]);
            }
        }
        if out.is_finite() { out.max(0.0) } else { 0.0 }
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

    /// The piece shortened by the lengths `from_start` and `from_end`
    /// along it.
    fn trimmed(&self, from_start: f64, from_end: f64) -> Piece {
        match *self {
            Piece::Line { start, end } => {
                let t = self.tangent(0.0);
                Piece::Line {
                    start: add2(start, scale2(t, from_start)),
                    end: sub2(end, scale2(t, from_end)),
                }
            }
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let s = sweep.signum();
                let (a0, a1) = (from_start / radius, from_end / radius);
                Piece::Arc {
                    center,
                    radius,
                    start: start + s * a0,
                    sweep: sweep - s * (a0 + a1),
                }
            }
        }
    }

    /// Where along the piece (0 at its start, 1 at its end) the point
    /// nearest `p` is: a line's projection, an arc's angle (counted on
    /// from the start the way the arc runs).
    fn parameter(&self, p: P2) -> f64 {
        match *self {
            Piece::Line { start, end } => {
                let d = sub2(end, start);
                dot2(sub2(p, start), d) / dot2(d, d).max(1e-300)
            }
            Piece::Arc {
                center,
                start,
                sweep,
                ..
            } => {
                let d = sub2(p, center);
                let mut delta = (d[1].atan2(d[0]) - start) * sweep.signum();
                delta = delta.rem_euclid(TAU);
                // Just before the start reads as a little below zero.
                if delta > TAU - 1e-9 {
                    delta -= TAU;
                }
                delta / sweep.abs().max(1e-300)
            }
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
    /// Along edges, a piece of the edges the run follows (as far as the
    /// run goes along it): where the cut is looked for after it
    /// (mitcad#4949).
    edge: Option<Piece>,
}

/// A place where the bit turns where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turn {
    /// The bit's axis.
    at: P2,
    /// At an inside corner of the edges or a free end stopped against
    /// the next side (mitcad#4949): only the turn between the runs' ends.
    /// None: the whole bit turned about its axis.
    sector: Option<Sector>,
}

/// The part of the bit's turn at a stop that no run cuts: the runs'
/// section turned about the bit's axis, clockwise seen from the router,
/// from the end of the run arriving to the start of the run leaving
/// (mitcad#4949). The runs' end faces are the sector's own, so that they
/// join face to face, without the turn's surface touching theirs along
/// the runs.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sector {
    /// The unit direction from the axis into the material where the
    /// sector starts: the run arriving's end, or behind the run leaving
    /// at a free start.
    from: P2,
    /// How far it turns, radians (clockwise): the corner's turn, half a
    /// turn at a free end.
    sweep: f64,
    /// How far the runs' section reaches outside the side.
    outside: f64,
    /// The corner of the face the bit turns at.
    corner: P2,
}

/// Runs and the places the bit turns where it is.
#[derive(Debug, Clone, Default, PartialEq)]
struct Plan {
    runs: Vec<Run>,
    turns: Vec<Turn>,
}

/// A stop of the bit while the plan is made: the directions from its axis
/// into the material at the end of the run arriving and the start of the
/// run leaving, where they stop there; at a free end, the direction to
/// the side the bearing stops against, which no run follows (`side`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stopped {
    at: P2,
    arriving: Option<P2>,
    leaving: Option<P2>,
    side: Option<P2>,
    outside: f64,
    corner: P2,
}

/// The unit direction from `at` to the nearest point of `piece` taken
/// whole (a line as its line, an arc as its circle) where it lies on the
/// piece: square to it there. None at the piece.
fn toward(piece: &Piece, at: P2) -> Option<P2> {
    let foot = piece.at(piece.parameter(at).clamp(0.0, 1.0));
    let d = sub2(foot, at);
    let l = len2(d);
    (l > JOIN).then(|| scale2(d, 1.0 / l))
}

/// The bit turned where it is, in the order the plan meets them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turning {
    Whole(P2),
    Stop(Stopped),
}

impl Turning {
    fn at(&self) -> P2 {
        match self {
            Turning::Whole(at) => *at,
            Turning::Stop(stop) => stop.at,
        }
    }
}

/// A direction turned counter-clockwise by `angle` radians.
fn rotated(d: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
}

/// The clockwise angle from `a` to `b`, from 0 to a whole turn.
fn clockwise(a: P2, b: P2) -> f64 {
    (-turn(a, b)).rem_euclid(TAU)
}

/// The sector a stop turns the bit through: from the end of the run
/// arriving clockwise to the start of the run leaving at a corner. At a
/// free end, from the end of the run arriving on over the half of the
/// bit's reach ahead of it and over the side it stops against as far as
/// the bit reaches into that side (`reach`, from its axis; the bearing's
/// radius `bearing`): half a turn, more at a corner turning more than a
/// right angle; and the same back from the start of a run leaving a free
/// end. None where the turn between the runs is no inside corner's (the
/// whole bit turned there, as before mitcad#4949).
fn sector(stop: &Stopped, bearing: f64, reach: f64) -> Option<Sector> {
    // How far round from square to the side the bit reaches into it.
    let into = if reach > bearing {
        (bearing / reach).acos()
    } else {
        0.0
    };
    let free = |bend: Option<f64>| bend.map_or(PI, |bend| (bend + into).max(PI));
    let (from, sweep, most) = match (stop.arriving, stop.leaving) {
        (Some(a), Some(b)) => (a, clockwise(a, b), PI),
        (Some(a), None) => (a, free(stop.side.map(|s| clockwise(a, s))), TAU),
        (None, Some(b)) => {
            let sweep = free(stop.side.map(|s| clockwise(s, b)));
            (rotated(b, sweep), sweep, TAU)
        }
        (None, None) => return None,
    };
    (sweep > SMOOTH && sweep <= most - 1e-9).then_some(Sector {
        from,
        sweep,
        outside: stop.outside,
        corner: stop.corner,
    })
}

/// Adds a turn of the whole bit at `at`, unless the bit turns there
/// already.
fn turn_whole(turns: &mut Vec<Turning>, at: P2) {
    if !turns.iter().any(|t| near(t.at(), at)) {
        turns.push(Turning::Whole(at));
    }
}

/// The stop at `at` (added where the bit does not turn there yet); None
/// where the whole bit turns there.
fn stop_at(turns: &mut Vec<Turning>, at: P2, outside: f64, corner: P2) -> Option<&mut Stopped> {
    let i = match turns.iter().position(|t| near(t.at(), at)) {
        Some(i) => i,
        None => {
            turns.push(Turning::Stop(Stopped {
                at,
                arriving: None,
                leaving: None,
                side: None,
                outside,
                corner,
            }));
            turns.len() - 1
        }
    };
    match &mut turns[i] {
        Turning::Stop(stop) => Some(stop),
        Turning::Whole(_) => None,
    }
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
fn corner(a: &Piece, b: &Piece, bearing: f64) -> Result<(End, End), String> {
    let ta = a.tangent(1.0);
    let angle = turn(ta, b.tangent(0.0));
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
    let v = a.end();
    if let (Piece::Line { .. }, Piece::Line { .. }) = (a, b) {
        let by = bearing * (-angle / 2.0).tan();
        let out = scale2(left(ta), -1.0);
        let at = add2(add2(v, scale2(out, bearing)), scale2(ta, -by));
        return Ok((End::Stop { by, turn: at }, End::Stop { by, turn: at }));
    }
    // A round edge on either side (mitcad#2604, step 6): the bearing's
    // centre touching both is where the edges moved out by its radius
    // cross, nearest the corner; each edge stops at the foot of it.
    let unreachable =
        || "the router bit's bearing cannot reach into an inside corner of the edges".to_owned();
    let at = crossing(&offset_right(a, bearing), &offset_right(b, bearing), v)
        .ok_or_else(unreachable)?;
    let (ta_at, tb_at) = (a.parameter(at), b.parameter(at));
    if !(-1e-9..=1.0 + 1e-9).contains(&ta_at) || !(-1e-9..=1.0 + 1e-9).contains(&tb_at) {
        return Err(
            "an edge beside an inside corner is too short for the router bit's bearing".to_owned(),
        );
    }
    let by_a = (1.0 - ta_at).max(0.0) * a.length();
    let by_b = tb_at.max(0.0) * b.length();
    Ok((
        End::Stop { by: by_a, turn: at },
        End::Stop { by: by_b, turn: at },
    ))
}

/// Where two pieces taken whole (a line as its line, an arc as its
/// circle) cross, the crossing nearest `near_to`; None where they do not.
fn crossing(a: &Piece, b: &Piece, near_to: P2) -> Option<P2> {
    let mut found: Vec<P2> = Vec::new();
    match (*a, *b) {
        (Piece::Line { start, end }, Piece::Line { start: s2, end: e2 }) => {
            let (d1, d2) = (sub2(end, start), sub2(e2, s2));
            let den = cross2(d1, d2);
            if den.abs() > 1e-12 {
                let t = cross2(sub2(s2, start), d2) / den;
                found.push(add2(start, scale2(d1, t)));
            }
        }
        (Piece::Line { start, end }, Piece::Arc { center, radius, .. })
        | (Piece::Arc { center, radius, .. }, Piece::Line { start, end }) => {
            let d = sub2(end, start);
            let l = len2(d);
            if l <= 1e-12 || radius <= 0.0 {
                return None;
            }
            let u = scale2(d, 1.0 / l);
            let w = sub2(start, center);
            let b = dot2(w, u);
            let disc = b * b - (dot2(w, w) - radius * radius);
            if disc >= -1e-12 {
                let root = disc.max(0.0).sqrt();
                for s in [-b - root, -b + root] {
                    found.push(add2(start, scale2(u, s)));
                }
            }
        }
        (
            Piece::Arc {
                center: c1,
                radius: r1,
                ..
            },
            Piece::Arc {
                center: c2,
                radius: r2,
                ..
            },
        ) => {
            let d = sub2(c2, c1);
            let l = len2(d);
            if l <= 1e-12 || r1 <= 0.0 || r2 <= 0.0 {
                return None;
            }
            let x = (l * l + r1 * r1 - r2 * r2) / (2.0 * l);
            let h2 = r1 * r1 - x * x;
            if h2 >= -1e-12 {
                let h = h2.max(0.0).sqrt();
                let u = scale2(d, 1.0 / l);
                let base = add2(c1, scale2(u, x));
                for s in [-h, h] {
                    found.push(add2(base, scale2(left(u), s)));
                }
            }
        }
    }
    found
        .into_iter()
        .min_by(|p, q| len2(sub2(*p, near_to)).total_cmp(&len2(sub2(*q, near_to))))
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
/// the side as a piece running that way when it is straight or round (in
/// the face's plane).
fn neighbour(
    outline: &[Curve3],
    plane: &FacePlane,
    at: P2,
    own: &Piece,
    leaving: bool,
) -> Option<(P2, Option<Piece>)> {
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
        // The side's direction away from `at`, then as the outline runs.
        let away = if near(s, at) {
            ts
        } else if near(e, at) {
            scale2(te, -1.0)
        } else {
            continue;
        };
        // The side itself, running from `at` when it leaves, to it when it
        // arrives.
        let side = piece_of(curve, plane).map(|(piece, _)| {
            let from_at = near(piece.start(), at);
            if from_at == leaving {
                piece
            } else {
                piece.reversed()
            }
        });
        return Some((if leaving { away } else { scale2(away, -1.0) }, side));
    }
    None
}

/// A centre line of the bit: its pieces in order and whether it closes.
type Centre = (Vec<Piece>, bool);

/// The plan of a cut along edges of the face, and the bit's centre lines.
fn edge_plan<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
    edges: &[EdgeName],
    cut: &Cut<'_>,
    clear: f64,
) -> Result<(Plan, Vec<Centre>), String> {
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
    let mut turns: Vec<Turning> = Vec::new();
    // The sides free ends stop against: the bit's axis there and the
    // direction from it to the side (mitcad#4949).
    let mut sides: Vec<(P2, P2)> = Vec::new();
    let mut centres = Vec::new();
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
                        Some(corner(&chain[i], &chain[j], bearing)?)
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
            // A side that is neither straight nor round stops nothing: only
            // its tangent is known.
            let other_side = || {
                "Router Edge cannot stop the profile against a side that is neither straight nor round"
                    .to_owned()
            };
            if let Some((t_in, side)) = neighbour(&outline, plane, first.start(), first, false) {
                let angle = turn(t_in, first.tangent(0.0));
                if angle.abs() >= SMOOTH {
                    // The side arriving at the start, as a piece ending
                    // there (by its tangent, for an outside corner).
                    let arriving = match side {
                        Some(piece) => piece,
                        None if angle > 0.0 => Piece::Line {
                            start: sub2(first.start(), t_in),
                            end: first.start(),
                        },
                        None => return Err(other_side()),
                    };
                    first_end = corner(&arriving, first, bearing)?.1;
                    // The side the bearing stops against, for the bit's
                    // turn there (mitcad#4949).
                    if let End::Stop { turn: at, .. } = first_end
                        && let Some(d) = toward(&arriving, at)
                    {
                        sides.push((at, d));
                    }
                }
            }
            let last = &chain[n - 1];
            if let Some((t_out, side)) = neighbour(&outline, plane, last.end(), last, true) {
                let angle = turn(last.tangent(1.0), t_out);
                if angle.abs() >= SMOOTH {
                    let leaving = match side {
                        Some(piece) => piece,
                        None if angle > 0.0 => Piece::Line {
                            start: last.end(),
                            end: add2(last.end(), t_out),
                        },
                        None => return Err(other_side()),
                    };
                    last_end = corner(last, &leaving, bearing)?.0;
                    if let End::Stop { turn: at, .. } = last_end
                        && let Some(d) = toward(&leaving, at)
                    {
                        sides.push((at, d));
                    }
                }
            }
            // A free end that neither runs out past an outside corner nor
            // stops at an inside one ends where the bit stops: its round
            // there, as the bit leaves it (mitcad#2604, step 7).
            for (end, at) in [
                (first_end, offset_right(&chain[0], bearing).start()),
                (last_end, offset_right(&chain[n - 1], bearing).end()),
            ] {
                if end == End::Exact {
                    turn_whole(&mut turns, at);
                }
            }
        }
        centres.push((
            edge_centre(&chain, closed, &joins, first_end, last_end, bearing, clear)?,
            closed,
        ));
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
                        edge: Some(chain[0]),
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
            let along = std::mem::take(&mut run);
            let (first_corner, last_corner) = (along[0].start(), along[along.len() - 1].end());
            let count = along.len();
            let pieces = ended(along, run_start, run_end)?;
            // The edges' pieces in the run, as far as it goes along them.
            let skipped = usize::from(matches!(run_start, End::Extend(_)));
            let edge = pieces.get(skipped + count / 2).copied();
            // At a stop the bit turns from the run's end into the material
            // (mitcad#4949): the directions into it at the run's start and
            // end, square to the run.
            if let End::Stop { turn: at, .. } = run_start
                && let Some(stop) = stop_at(&mut turns, at, outside, first_corner)
                && stop.leaving.is_none()
            {
                stop.leaving = Some(left(pieces[0].tangent(0.0)));
            }
            if let End::Stop { turn: at, .. } = run_end
                && let Some(stop) = stop_at(&mut turns, at, outside, last_corner)
                && stop.arriving.is_none()
            {
                stop.arriving = Some(left(pieces[pieces.len() - 1].tangent(1.0)));
            }
            plan.runs.push(Run {
                pieces,
                section,
                edge,
            });
            if let Some(j) = join {
                run_start = j.1;
            }
        }
    }
    // How far the bit reaches from its axis, for the turns at free ends.
    let widest = cut.bit.reach_to(cut.top());
    plan.turns = turns
        .iter()
        .map(|t| match t {
            Turning::Whole(at) => Turn {
                at: *at,
                sector: None,
            },
            Turning::Stop(stop) => {
                let side = sides.iter().find(|(at, _)| near(*at, stop.at)).map(|s| s.1);
                Turn {
                    at: stop.at,
                    sector: sector(&Stopped { side, ..*stop }, bearing, widest),
                }
            }
        })
        .collect();
    Ok((plan, centres))
}

/// A piece moved `by` to its right: away from the material on its left.
fn offset_right(piece: &Piece, by: f64) -> Piece {
    match *piece {
        Piece::Line { start, end } => {
            let out = scale2(left(piece.tangent(0.0)), -by);
            Piece::Line {
                start: add2(start, out),
                end: add2(end, out),
            }
        }
        // Turning left the centre is on the material's side: out is away
        // from it; turning right towards it.
        Piece::Arc {
            center,
            radius,
            start,
            sweep,
        } => Piece::Arc {
            center,
            radius: if sweep > 0.0 {
                radius + by
            } else {
                radius - by
            },
            start,
            sweep,
        },
    }
}

/// The bit's centre line along a chain of edges (material on the left),
/// with the corners and free ends [`edge_plan`] found (`joins[i]` the
/// corner after piece `i`): the edges moved out by the bearing's radius,
/// round each outside corner on the bearing about the corner, stopped
/// where the bearing touches the next side at an inside corner (where the
/// model turns the bit), run on `clear` past a free end that runs out.
fn edge_centre(
    chain: &[Piece],
    closed: bool,
    joins: &[Option<(End, End)>],
    first_end: End,
    last_end: End,
    bearing: f64,
    clear: f64,
) -> Result<Vec<Piece>, String> {
    let n = chain.len();
    let mut out = Vec::with_capacity(2 * n + 2);
    for i in 0..n {
        let before = if i > 0 {
            joins[i - 1].map(|j| j.1)
        } else if closed {
            joins[n - 1].map(|j| j.1)
        } else {
            Some(first_end)
        };
        let corner_after = if i + 1 < n || closed { joins[i] } else { None };
        let after = if i + 1 < n || closed {
            corner_after.map(|j| j.0)
        } else {
            Some(last_end)
        };
        let stop = |end: Option<End>| match end {
            Some(End::Stop { by, .. }) => by,
            _ => 0.0,
        };
        let (from_start, from_end) = (stop(before), stop(after));
        let mut piece = chain[i];
        if from_start + from_end > 0.0 {
            if from_start + from_end >= piece.length() - 1e-9 {
                return Err(
                    "an edge between inside corners is too short for the router bit's bearing"
                        .to_owned(),
                );
            }
            piece = piece.trimmed(from_start, from_end);
        }
        let centre = offset_right(&piece, bearing);
        if i == 0 && !closed && matches!(first_end, End::Extend(_)) {
            let t = centre.tangent(0.0);
            out.push(Piece::Line {
                start: sub2(centre.start(), scale2(t, clear)),
                end: centre.start(),
            });
        }
        out.push(centre);
        // An outside corner: the bearing rolls round it.
        if let Some((End::Exact | End::Extend(_), _)) = corner_after
            && bearing > JOIN
        {
            let next = chain[(i + 1) % n];
            let ta = chain[i].tangent(1.0);
            let out_a = scale2(left(ta), -1.0);
            out.push(Piece::Arc {
                center: chain[i].end(),
                radius: bearing,
                start: out_a[1].atan2(out_a[0]),
                sweep: turn(ta, next.tangent(0.0)),
            });
        }
        if i + 1 == n && !closed && matches!(last_end, End::Extend(_)) {
            let t = centre.tangent(1.0);
            out.push(Piece::Line {
                start: centre.end(),
                end: add2(centre.end(), scale2(t, clear)),
            });
        }
    }
    Ok(out)
}

/// The bit's centre line along a path ([`path_plan`]'s pieces): the path,
/// run on past an end that runs out through the body by `run_out` (the way
/// out of the work from a point along a direction).
fn path_centre(
    curves: &[PathCurve],
    cut: &Cut<'_>,
    ends: RouterEnds,
    run_out: &dyn Fn(P2, P2) -> f64,
) -> Vec<Centre> {
    let mut pieces: Vec<Piece> = curves
        .iter()
        .filter_map(|c| piece_of(&c.curve, &cut.frame).map(|(piece, _)| piece))
        .collect();
    let n = pieces.len();
    if n == 0 {
        return Vec::new();
    }
    let closed = pieces[0].closed() || (n > 1 && near(pieces[n - 1].end(), pieces[0].start()));
    if closed {
        return vec![(pieces, true)];
    }
    let (stop_start, stop_end) = ends.stops();
    if !stop_start {
        let p = pieces[0].start();
        let back = scale2(pieces[0].tangent(0.0), -1.0);
        let by = run_out(p, back);
        pieces.insert(
            0,
            Piece::Line {
                start: add2(p, scale2(back, by)),
                end: p,
            },
        );
    }
    if !stop_end {
        let last = pieces[pieces.len() - 1];
        let p = last.end();
        let t = last.tangent(1.0);
        let by = run_out(p, t);
        pieces.push(Piece::Line {
            start: p,
            end: add2(p, scale2(t, by)),
        });
    }
    vec![(pieces, false)]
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
                    edge: None,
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
            plan.turns.push(Turn {
                at: pieces[i].end(),
                sector: None,
            });
        } else if !last {
            continue;
        }
        let mut run_pieces = std::mem::take(&mut run);
        if !closed {
            // A free end runs out through the body, or stops.
            if first_run {
                if stop_start {
                    plan.turns.push(Turn {
                        at: pieces[0].start(),
                        sector: None,
                    });
                } else {
                    run_pieces = ended(run_pieces, End::Extend(reach), End::Exact)?;
                }
            }
            if last {
                if stop_end {
                    plan.turns.push(Turn {
                        at: pieces[n - 1].end(),
                        sector: None,
                    });
                } else {
                    run_pieces = ended(run_pieces, End::Exact, End::Extend(reach))?;
                }
            }
        }
        plan.runs.push(Run {
            pieces: run_pieces,
            section: Section::Whole,
            edge: None,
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

/// A sector's section about the bit's axis (mitcad#4949): an edge run's
/// section with the axis where the bearing's centre is, reaching no
/// farther in than the axis.
fn sector_section(cut: &Cut<'_>, outside: f64) -> Vec<SegmentGeometry> {
    let b = cut.bit.bearing_radius();
    section(
        cut,
        Section::Edge {
            outside: outside.min(b),
        },
    )
    .into_iter()
    .map(|g| match g {
        SegmentGeometry::Line { start, end } => SegmentGeometry::Line {
            start: [start[0] + b, start[1]],
            end: [end[0] + b, end[1]],
        },
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => SegmentGeometry::Arc {
            center: [center[0] + b, center[1]],
            radius,
            start_angle,
            end_angle,
        },
        other => other,
    })
    .collect()
}

/// What a solid of the tool cuts, in words, for the messages of a cut
/// that lost it (mitcad#4949).
const RUN_ALONG_EDGES: &str = "the cut along an edge";
const RUN_ALONG_PATH: &str = "the cut along the path";
const TURN_WHOLE: &str = "the router bit's round at a corner or a stop";
const TURN_CORNER: &str = "the router bit's turn at an inside corner";

/// The tool's solids of a plan, each with what it cuts in words.
fn build<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    cut: &Cut<'_>,
    plan: &Plan,
) -> Result<Vec<(K::Shape, &'static str)>, String> {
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
                tips: [None, None],
            })
            .map_err(kernel_error)?;
        let what = match run.section {
            Section::Edge { .. } => RUN_ALONG_EDGES,
            Section::Whole => RUN_ALONG_PATH,
        };
        solids.push((solid, what));
    }
    for turn in &plan.turns {
        let first = 1 + STRIDE * k;
        k += 1;
        let origin = plane.to3(turn.at, tip);
        let spec = match turn.sector {
            // The whole bit turned about its axis.
            None => (half_section(cut), plane.x, plane.u, TAU, TURN_WHOLE),
            // Only between the runs' ends (mitcad#4949): turned clockwise
            // seen from the router, about the axis pointing into the face,
            // from the run arriving's end face to the run leaving's start
            // face, which are its own end faces.
            Some(s) => (
                sector_section(cut, s.outside),
                plane.dir3(s.from),
                scale(plane.u, -1.0),
                s.sweep,
                TURN_CORNER,
            ),
        };
        let (section, x_axis, direction, angle, what) = spec;
        let regions = [region(first, section)];
        let solid = ctx
            .kernel
            .revolve(&RevolveSpec {
                feature: ctx.uid,
                frame: SketchFrame {
                    origin,
                    x_axis,
                    y_axis: plane.u,
                },
                regions: &regions,
                axis: Axis { origin, direction },
                angle1: angle,
                angle2: None,
                target: None,
            })
            .map_err(kernel_error)?;
        solids.push((solid, what));
    }
    Ok(solids)
}

/// How near to a wall of the cut a point looked for may lie, mm
/// (mitcad#4949).
const PROBE: f64 = 0.01;

/// How far the cutting edge reaches from the bit's axis at `h` above the
/// cutter's lowest point (the widest where it runs level there).
fn reach_at(edge: &[BitSegment], h: f64) -> f64 {
    let mut found: Option<f64> = None;
    for s in edge {
        let (h0, h1) = (s.start()[1], s.end()[1]);
        if h < h0.min(h1) - 1e-12 || h > h0.max(h1) + 1e-12 {
            continue;
        }
        let r = if (h1 - h0).abs() <= 1e-12 {
            s.start()[0].max(s.end()[0])
        } else {
            // h never falls along a piece: halving finds it.
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if (s.at(mid)[1] - h) * (h1 - h0) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            s.at((lo + hi) / 2.0)[0]
        };
        found = Some(found.map_or(r, |f: f64| f.max(r)));
    }
    found.unwrap_or_else(|| edge.last().map_or(0.0, |s| s.end()[0]))
}

/// A point the bit cuts below the face, at least [`PROBE`] from the face
/// and from where the cut's walls are: (its distance from the bit's axis,
/// its height above the cutter's lowest point), halfway out from `from`
/// (that far from the axis) to the cutting edge, at the height where that
/// leaves it the most room. None where the cutting edge reaches no farther
/// than `from` below the face.
fn cut_below(cut: &Cut<'_>, from: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64, f64)> = None;
    for s in cut.bit.envelope_to(cut.top()) {
        for i in 0..=16 {
            let [r, h] = s.at(f64::from(i) / 16.0);
            if h <= 0.0 || h >= cut.depth {
                continue;
            }
            let room = ((r - from) / 2.0).min(cut.depth - h);
            if best.is_none_or(|b| room > b.0) {
                best = Some((room, (from + r) / 2.0, h));
            }
        }
    }
    best.filter(|b| b.0 > PROBE).map(|b| (b.1, b.2))
}

/// A point inside each solid of the tool, with what it cuts (mitcad#4949):
/// above the face, in the middle of a run's section and of a turn's.
fn tool_points(cut: &Cut<'_>, plan: &Plan) -> Vec<([f64; 3], &'static str)> {
    let plane = &cut.frame;
    let edge = cut.bit.envelope_to(cut.top());
    let h = cut.top() - MARGIN / 2.0;
    let reach = reach_at(&edge, h);
    let b = cut.bit.bearing_radius();
    let mut out = Vec::new();
    for run in &plan.runs {
        let piece = run.pieces[run.pieces.len() / 2];
        let (x, what) = match run.section {
            Section::Edge { outside } => ((reach - b - outside) / 2.0, RUN_ALONG_EDGES),
            Section::Whole => (0.0, RUN_ALONG_PATH),
        };
        let p = add2(piece.at(0.5), scale2(left(piece.tangent(0.5)), x));
        out.push((plane.to3(p, h + cut.tip()), what));
    }
    for turn in &plan.turns {
        let (p, what) = match turn.sector {
            None => (add2(turn.at, [reach / 2.0, 0.0]), TURN_WHOLE),
            Some(s) => {
                let inner = (b - s.outside.min(b)).max(0.0);
                let d = rotated(s.from, -s.sweep / 2.0);
                (add2(turn.at, scale2(d, (inner + reach) / 2.0)), TURN_CORNER)
            }
        };
        out.push((plane.to3(p, h + cut.tip()), what));
    }
    out
}

/// What the cut removes, looked for in the body after it (mitcad#4949):
/// below the face, beside the middle of each run along edges, and past
/// the corner at an inside corner where the bit reaches it.
fn cut_points(cut: &Cut<'_>, plan: &Plan) -> Vec<([f64; 3], &'static str)> {
    let plane = &cut.frame;
    let b = cut.bit.bearing_radius();
    let mut out = Vec::new();
    for run in &plan.runs {
        let Some(piece) = run.edge else {
            continue;
        };
        if let Some((r, h)) = cut_below(cut, b) {
            let p = add2(piece.at(0.5), scale2(left(piece.tangent(0.5)), r - b));
            out.push((
                plane.to3(p, h + cut.tip()),
                "the profile along an edge picked",
            ));
        }
    }
    for t in &plan.turns {
        let Some(s) = t.sector else {
            continue;
        };
        let to = sub2(s.corner, t.at);
        let rho = len2(to);
        if rho <= 1e-9 {
            continue;
        }
        let e = scale2(to, 1.0 / rho);
        // Only a corner the sector turns past.
        if (-turn(s.from, e)).rem_euclid(TAU) > s.sweep {
            continue;
        }
        if let Some((r, h)) = cut_below(cut, rho) {
            out.push((
                plane.to3(add2(t.at, scale2(e, r)), h + cut.tip()),
                "the corner where the router bit turns within its reach",
            ));
        }
    }
    out
}

/// Whether every point of `points` lies inside `shape`; None where the
/// kernel cannot tell.
fn all_inside<K: Kernel>(kernel: &K, shape: &K::Shape, points: &[[f64; 3]]) -> Option<Vec<bool>> {
    if points.is_empty() {
        return Some(Vec::new());
    }
    kernel.points_inside(shape, points).ok()
}

/// Refuses a tool that lost a solid of the plan (mitcad#4949): a join of
/// the kernel's that left a run or a turn out. Whether the kernel told.
fn check_tool<K: Kernel>(
    kernel: &K,
    tool: &K::Shape,
    points: &[([f64; 3], &'static str)],
) -> Result<bool, String> {
    let at: Vec<[f64; 3]> = points.iter().map(|(p, _)| *p).collect();
    let Some(inside) = all_inside(kernel, tool, &at) else {
        return Ok(false);
    };
    match points.iter().zip(&inside).find(|(_, inside)| !**inside) {
        Some(((_, what), _)) => Err(format!(
            "the geometry kernel lost {what} when it joined the router bit's cut, so nothing was cut"
        )),
        None => Ok(true),
    }
}

/// Refuses a cut that left material the tool takes (mitcad#4949): the
/// points that were inside the body before (`before`) and are still
/// inside a body the cut made.
fn check_cut<K: Kernel>(
    kernel: &K,
    changes: &[BodyChange<K::Shape>],
    points: &[([f64; 3], &'static str)],
    before: &[bool],
) -> Result<(), String> {
    let at: Vec<[f64; 3]> = points.iter().map(|(p, _)| *p).collect();
    for change in changes {
        let BodyChange::Set(_, shape) = change else {
            continue;
        };
        let Some(after) = all_inside(kernel, shape, &at) else {
            continue;
        };
        for (i, (_, what)) in points.iter().enumerate() {
            if before.get(i).copied().unwrap_or(false) && after.get(i).copied().unwrap_or(false) {
                return Err(format!(
                    "the geometry kernel left {what} uncut, so nothing was cut"
                ));
            }
        }
    }
    Ok(())
}

/// A groove as `bit` routes it along the straight line from `start` to
/// `end`, its cutter's lowest point `depth` below the face the router
/// sits on (a plane through `origin` with the outward normal `normal`; the
/// line lies in it), both ends stopped with the bit's round: Router Edge's
/// cut along a path, for Wood Joint's sliding dovetail (mitcad#2604, step
/// 6), which places the line where the parts meet. Its faces are named as
/// a Router Edge's (the section's curves from 1, the turns' from 1001).
pub(crate) fn routed_groove<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    bit: &RouterBit,
    depth: f64,
    origin: [f64; 3],
    normal: [f64; 3],
    start: [f64; 3],
    end: [f64; 3],
) -> Result<K::Shape, String> {
    bit.check().map_err(|e| lower_first(&e))?;
    check_depth(depth)?;
    if depth > bit.cutting_length() + 1e-9 {
        return Err("the groove is deeper than the router bit's cutting length".to_owned());
    }
    let frame = FacePlane::new(origin, normal).ok_or("the groove's face has no normal")?;
    let cut = Cut { bit, depth, frame };
    let path = [PathCurve {
        name: "c1".to_owned(),
        curve: Curve3::Line { start, end },
    }];
    let plan = path_plan(&path, &cut, RouterEnds::Stopped, 0.0)?;
    let tools = build(ctx, &cut, &plan)?;
    fuse(ctx, tools)
}

/// The tool's solids joined where they meet; a join the kernel refuses
/// says what it could not join (mitcad#4949). A solid that meets none of
/// those joined so far stays a part of its own until a later one joins
/// them: the kernel's join gives no piece for a tool touching no target,
/// and a run met only by the turn at an inside corner (the one leaving it,
/// the turn coming after the runs) was lost with every run joined only to
/// it (mitcad#4949, the reporter's six edges).
fn fuse<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    solids: Vec<(K::Shape, &'static str)>,
) -> Result<K::Shape, String> {
    let mut parts: Vec<K::Shape> = Vec::new();
    for (solid, what) in solids {
        if parts.is_empty() {
            parts.push(solid);
            continue;
        }
        let output = {
            let targets: Vec<&K::Shape> = parts.iter().collect();
            ctx.boolean(BooleanOp::Join, &targets, &solid)
                .map_err(|e| {
                    format!(
                        "the geometry kernel could not join {what} to the rest of the router bit's cut: {}",
                        kernel_error(e)
                    )
                })?
        };
        if !output.touched.iter().any(|t| *t) && output.pieces.is_empty() {
            parts.push(solid);
            continue;
        }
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
        let (end, start) = corner(
            &a,
            &Piece::Line {
                start: [50.0, 0.0],
                end: [50.0, -40.0],
            },
            5.0,
        )
        .unwrap();
        let End::Stop { by, turn } = end else {
            panic!("{end:?}");
        };
        assert!((by - 5.0).abs() < 1e-9);
        assert!(near(turn, [45.0, -5.0]), "{turn:?}");
        assert_eq!(end, start);
        // An outside corner at a right angle runs on past it.
        let (end, _) = corner(
            &a,
            &Piece::Line {
                start: [50.0, 0.0],
                end: [50.0, 40.0],
            },
            5.0,
        )
        .unwrap();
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
        assert!(near(plan.turns[0].at, plane().to2([50.0, 40.0, 0.0])));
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
    fn an_inside_corner_into_a_round_edge_stops_where_the_bearing_touches_both() {
        // Along +x to (50, 0), then round a circle of 20 about (70, 0)
        // starting down -y (counter-clockwise from its left): a turn to the
        // right, an inside corner. The bearing of radius 5 touches the line
        // 5 below it and the circle 5 outside it: at (70 - sqrt(600), -5).
        let a = Piece::Line {
            start: [0.0, 0.0],
            end: [50.0, 0.0],
        };
        let b = Piece::Arc {
            center: [70.0, 0.0],
            radius: 20.0,
            start: PI,
            sweep: FRAC_PI_2,
        };
        let (end, start) = corner(&a, &b, 5.0).unwrap();
        let x = 70.0 - 600f64.sqrt();
        let End::Stop { by, turn } = end else {
            panic!("{end:?}");
        };
        assert!(near(turn, [x, -5.0]), "{turn:?}");
        assert!((by - (50.0 - x)).abs() < 1e-9, "{by}");
        let End::Stop {
            by: by_b,
            turn: turn_b,
        } = start
        else {
            panic!("{start:?}");
        };
        assert!(near(turn_b, turn));
        let angle = (5.0 / 600f64.sqrt()).atan();
        assert!((by_b - 20.0 * angle).abs() < 1e-9, "{by_b}");
        // The arc trimmed by it starts at the foot below the bearing, and
        // the bit's centre there moved out by 5 is the turn.
        let trimmed = b.trimmed(by_b, 0.0);
        let foot = trimmed.start();
        assert!((len2(sub2(foot, [70.0, 0.0])) - 20.0).abs() < 1e-9);
        assert!(near(offset_right(&trimmed, 5.0).start(), turn));
        // Two round edges: a quarter circle about (50, 20) arriving at
        // (50, 0) along +x, then the same turn down: the stop is where the
        // circles of 25 about both centres cross, nearest the corner.
        let c = Piece::Arc {
            center: [50.0, 20.0],
            radius: 20.0,
            start: PI,
            sweep: FRAC_PI_2,
        };
        assert!(near(c.end(), [50.0, 0.0]));
        let (end, _) = corner(&c, &b, 5.0).unwrap();
        let End::Stop { turn, .. } = end else {
            panic!("{end:?}");
        };
        assert!((len2(sub2(turn, [50.0, 20.0])) - 25.0).abs() < 1e-9);
        assert!((len2(sub2(turn, [70.0, 0.0])) - 25.0).abs() < 1e-9);
        assert!(turn[0] < 50.0 && turn[1] < 0.0, "{turn:?}");
    }

    #[test]
    fn a_profile_drawn_in_a_sketch_runs_from_its_lower_end_up() {
        // Three lines drawn top down and out of order, left of the Y axis:
        // a step out from the axis and up, as (r, h) from the lowest end.
        let lines = vec![
            ([-4.0, 12.0], [-4.0, 15.0]),
            ([-6.0, 10.0], [-4.0, 12.0]),
            ([-6.0, 5.0], [-6.0, 10.0]),
        ];
        let points = profile_points(lines).unwrap();
        assert_eq!(
            points,
            vec![[6.0, 0.0], [6.0, 5.0], [4.0, 7.0], [4.0, 10.0]]
        );
        // A bit of those points is a custom router bit.
        let bit = RouterBit {
            profile: RouterProfile::Custom,
            points,
            ..RouterBit::default()
        };
        bit.check().unwrap();
        // Lines that do not join, or that close, are refused.
        assert!(profile_points(vec![([0.0, 0.0], [1.0, 1.0]), ([3.0, 3.0], [4.0, 4.0])]).is_err());
        let closed = vec![
            ([0.0, 0.0], [5.0, 0.0]),
            ([5.0, 0.0], [5.0, 5.0]),
            ([5.0, 5.0], [0.0, 0.0]),
        ];
        assert!(profile_points(closed).is_err());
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

    #[test]
    fn the_bits_centre_rolls_round_outside_corners_on_the_bearing() {
        // A 10 x 10 square, material inside (counter-clockwise), a bearing
        // of radius 5: four sides 5 out, joined by quarter circles of 5
        // about the corners, closed.
        let square = vec![
            Piece::Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            },
            Piece::Line {
                start: [10.0, 0.0],
                end: [10.0, 10.0],
            },
            Piece::Line {
                start: [10.0, 10.0],
                end: [0.0, 10.0],
            },
            Piece::Line {
                start: [0.0, 10.0],
                end: [0.0, 0.0],
            },
        ];
        let joins: Vec<Option<(End, End)>> = (0..4)
            .map(|i| Some(corner(&square[i], &square[(i + 1) % 4], 5.0).unwrap()))
            .collect();
        let centre = edge_centre(&square, true, &joins, End::Exact, End::Exact, 5.0, 20.0).unwrap();
        assert_eq!(centre.len(), 8);
        assert!(near(centre[0].start(), [0.0, -5.0]) && near(centre[0].end(), [10.0, -5.0]));
        let Piece::Arc {
            center,
            radius,
            sweep,
            ..
        } = centre[1]
        else {
            panic!("{:?}", centre[1]);
        };
        assert!(near(center, [10.0, 0.0]) && (radius - 5.0).abs() < 1e-12);
        assert!((sweep - FRAC_PI_2).abs() < 1e-12);
        assert!(near(centre[1].end(), [15.0, 0.0]));
        for i in 0..8 {
            assert!(near(centre[i].end(), centre[(i + 1) % 8].start()), "{i}");
        }
        // Without a bearing the centre is on the edges, sharp at corners.
        let sharp = edge_centre(&square, true, &joins, End::Exact, End::Exact, 0.0, 20.0).unwrap();
        assert_eq!(sharp.len(), 4);
    }

    #[test]
    fn the_bits_centre_stops_at_an_inside_corner_and_runs_out_past_free_ends() {
        // Along +x then turning right down -y (material on the left): an
        // inside corner. The bit's centre lines 5 out meet where the
        // bearing touches both sides; the free ends run out 20.
        let chain = vec![
            Piece::Line {
                start: [0.0, 0.0],
                end: [50.0, 0.0],
            },
            Piece::Line {
                start: [50.0, 0.0],
                end: [50.0, -40.0],
            },
        ];
        let joins = vec![Some(corner(&chain[0], &chain[1], 5.0).unwrap()), None];
        let centre = edge_centre(
            &chain,
            false,
            &joins,
            End::Extend(MARGIN),
            End::Extend(MARGIN),
            5.0,
            20.0,
        )
        .unwrap();
        assert_eq!(centre.len(), 4);
        assert!(near(centre[0].start(), [-20.0, -5.0]));
        assert!(near(centre[1].end(), [45.0, -5.0]));
        assert!(near(centre[2].start(), [45.0, -5.0]));
        assert!(near(centre[3].end(), [45.0, -60.0]));
    }

    #[test]
    fn a_path_is_the_bits_centre_run_out_past_its_through_ends() {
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
        let extent = Extent::of(&plane(), [0.0, 0.0, 0.0], [100.0, 60.0, 22.0]);
        let out = |p: P2, t: P2| extent.exit(p, t) + 6.0;
        let through = path_centre(&path, &cut, RouterEnds::Through, &out);
        assert_eq!(through.len(), 1);
        let (pieces, closed) = &through[0];
        assert!(!closed);
        assert_eq!(pieces.len(), 3);
        // The start is on the board's edge: 6 out; the end 20 in: 26 on.
        let p0 = plane().to2([50.0, -6.0, 0.0]);
        let p1 = plane().to2([50.0, 66.0, 0.0]);
        assert!(near(pieces[0].start(), p0), "{:?}", pieces[0]);
        assert!(near(pieces[2].end(), p1), "{:?}", pieces[2]);
        let stopped = path_centre(&path, &cut, RouterEnds::Stopped, &out);
        assert_eq!(stopped[0].0.len(), 1);
    }

    #[test]
    fn an_inside_corner_turns_the_bit_only_between_the_runs_ends() {
        // An L's inside corner (mitcad#4949): a side down to the left
        // into (43, 29), then the next along -x; the material on the left.
        let a = Piece::Line {
            start: [61.0, 56.0],
            end: [43.0, 29.0],
        };
        let b = Piece::Line {
            start: [43.0, 29.0],
            end: [0.0, 29.0],
        };
        let bearing = 6.35;
        let (end, start) = corner(&a, &b, bearing).unwrap();
        let End::Stop { by, turn: at } = end else {
            panic!("{end:?}");
        };
        assert_eq!(end, start);
        let ta = a.tangent(1.0);
        let tb = b.tangent(0.0);
        let bend = -turn(ta, tb);
        assert!(bend > 0.9 && bend < 1.0, "{bend}");
        assert!((by - bearing * (bend / 2.0).tan()).abs() < 1e-9);
        // The runs' ends, into the material square to them.
        let (from, to) = (left(ta), left(tb));
        let mut turns = Vec::new();
        stop_at(&mut turns, at, MARGIN, a.end()).unwrap().arriving = Some(from);
        stop_at(&mut turns, at, MARGIN, b.start()).unwrap().leaving = Some(to);
        assert_eq!(turns.len(), 1, "{turns:?}");
        let Turning::Stop(stop) = turns[0] else {
            panic!("{turns:?}");
        };
        let reach = bearing + 6.0;
        let s = sector(&stop, bearing, reach).unwrap();
        // From the arriving run's end clockwise to the leaving run's start:
        // the corner's own turn, the corner within it.
        assert!(near(s.from, from));
        assert!((s.sweep - bend).abs() < 1e-12, "{s:?}");
        assert!(near(rotated(s.from, -s.sweep), to));
        let corner_dir = scale2(sub2(a.end(), at), 1.0 / len2(sub2(a.end(), at)));
        assert!((clockwise(s.from, corner_dir) - bend / 2.0).abs() < 1e-9);
        // The corner is 6.35 / cos(bend / 2) from the axis.
        assert!((len2(sub2(a.end(), at)) - bearing / (bend / 2.0).cos()).abs() < 1e-9);
        // A run ending at a free end, stopped against the side there: half
        // a turn ahead of its end (the side, 56 degrees round, is reached
        // within it); one starting there: half a turn behind its start, to
        // it.
        let toward_b = toward(&b, at).unwrap();
        assert!(near(toward_b, to), "{toward_b:?}");
        let ahead = sector(
            &Stopped {
                leaving: None,
                side: Some(to),
                ..stop
            },
            bearing,
            reach,
        )
        .unwrap();
        assert!(near(ahead.from, from) && (ahead.sweep - PI).abs() < 1e-12);
        assert!(near(rotated(ahead.from, -FRAC_PI_2), ta));
        let behind = sector(
            &Stopped {
                arriving: None,
                side: Some(from),
                ..stop
            },
            bearing,
            reach,
        )
        .unwrap();
        assert!(near(behind.from, scale2(to, -1.0)) && (behind.sweep - PI).abs() < 1e-12);
        assert!(near(rotated(behind.from, -PI), to));
        assert!(near(rotated(behind.from, -FRAC_PI_2), scale2(tb, -1.0)));
        // At a corner turning 135 degrees (a notch of 45) the side stopped
        // against lies partly behind the run's end: the turn goes on over
        // it as far as the bit reaches, acos(6.35 / 12.35) past square to
        // it.
        let sharp = rotated(from, -0.75 * PI);
        let into = (bearing / reach).acos();
        let ahead = sector(
            &Stopped {
                leaving: None,
                side: Some(sharp),
                ..stop
            },
            bearing,
            reach,
        )
        .unwrap();
        assert!(
            (ahead.sweep - (0.75 * PI + into)).abs() < 1e-12,
            "{ahead:?}"
        );
        assert!(ahead.sweep > PI && ahead.sweep < 1.5 * PI);
        let behind = sector(
            &Stopped {
                arriving: None,
                leaving: Some(sharp),
                side: Some(from),
                ..stop
            },
            bearing,
            reach,
        )
        .unwrap();
        assert!(
            (behind.sweep - (0.75 * PI + into)).abs() < 1e-12,
            "{behind:?}"
        );
        assert!(near(rotated(behind.from, -behind.sweep), sharp));
        // Where the whole bit turns already, it stays whole.
        let mut whole = Vec::new();
        turn_whole(&mut whole, at);
        assert!(stop_at(&mut whole, at, MARGIN, a.end()).is_none());
        assert_eq!(whole, vec![Turning::Whole(at)]);
    }

    #[test]
    fn a_sectors_section_is_the_runs_section_about_the_bearings_centre() {
        let bit = square_bit();
        let cut = Cut {
            bit: &bit,
            depth: 4.0,
            frame: plane(),
        };
        let b = bit.bearing_radius();
        let run = section(&cut, Section::Edge { outside: MARGIN });
        let turned = sector_section(&cut, MARGIN);
        assert_eq!(run.len(), turned.len());
        for (r, t) in run.iter().zip(&turned) {
            let (SegmentGeometry::Line { start, end }, SegmentGeometry::Line { start: s, end: e }) =
                (r, t)
            else {
                panic!("a chamfer's section is straight");
            };
            assert!(near([start[0] + b, start[1]], *s) && near([end[0] + b, end[1]], *e));
        }
        // From 1 outside the side: 4 from the axis.
        let SegmentGeometry::Line { start, .. } = turned[0] else {
            panic!("{turned:?}");
        };
        assert!(near(start, [b - MARGIN, 0.0]), "{turned:?}");
        // A bearing narrower than the margin: from the axis.
        let narrow = RouterBit {
            bearing: 1.0,
            ..square_bit()
        };
        let cut = Cut {
            bit: &narrow,
            depth: 4.0,
            frame: plane(),
        };
        let SegmentGeometry::Line { start, .. } = sector_section(&cut, MARGIN)[0] else {
            panic!("a chamfer's section is straight");
        };
        assert!(near(start, [0.0, 0.0]), "{start:?}");
    }

    #[test]
    fn what_the_bit_cuts_is_looked_for_inside_its_reach() {
        let bit = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        let cut = Cut {
            bit: &bit,
            depth: 6.0,
            frame: plane(),
        };
        let b = bit.bearing_radius();
        let edge = bit.envelope_to(cut.top());
        // The roundover's quarter: b + 6 - sqrt(36 - h^2) out at h.
        for h in [0.5_f64, 3.0, 5.5] {
            let want = b + 6.0 - (36.0 - h * h).sqrt();
            assert!((reach_at(&edge, h) - want).abs() < 1e-9, "{h}");
        }
        // Above the profile: its top's reach.
        assert!((reach_at(&edge, 6.5) - (b + 6.0)).abs() < 1e-9);
        // Beside the side: inside the cutting edge, below the face.
        let (r, h) = cut_below(&cut, b).unwrap();
        assert!(h > PROBE && h < cut.depth - PROBE, "{h}");
        assert!(r > b + PROBE && r < reach_at(&edge, h) - PROBE, "{r} {h}");
        // An L's corner 7.2 from the axis is within reach; 16 is not.
        let (r, h) = cut_below(&cut, 7.2).unwrap();
        assert!(r > 7.2 + PROBE && r < reach_at(&edge, h) - PROBE, "{r} {h}");
        assert!(cut_below(&cut, 16.0).is_none());
        // A straight bit no wider than its bearing cuts nothing past it.
        let flush = RouterBit {
            profile: RouterProfile::Straight,
            diameter: 12.7,
            length: 20.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        let cut = Cut {
            bit: &flush,
            depth: 10.0,
            frame: plane(),
        };
        assert!(cut_below(&cut, flush.bearing_radius()).is_none());
    }

    #[test]
    fn every_run_and_turn_has_a_point_inside_it() {
        let bit = RouterBit {
            profile: RouterProfile::Roundover,
            radius: 6.0,
            bearing: 12.7,
            ..RouterBit::default()
        };
        let frame = plane();
        let cut = Cut {
            bit: &bit,
            depth: 6.0,
            frame,
        };
        let b = bit.bearing_radius();
        let a = Piece::Line {
            start: [61.0, 56.0],
            end: [43.0, 29.0],
        };
        let next = Piece::Line {
            start: [43.0, 29.0],
            end: [0.0, 29.0],
        };
        let (End::Stop { by, turn: at }, _) = corner(&a, &next, b).unwrap() else {
            panic!("an inside corner");
        };
        let run = a.trimmed(0.0, by);
        let s = Sector {
            from: left(a.tangent(1.0)),
            sweep: -turn(a.tangent(1.0), next.tangent(0.0)),
            outside: MARGIN,
            corner: a.end(),
        };
        let plan = Plan {
            runs: vec![Run {
                pieces: vec![run],
                section: Section::Edge { outside: MARGIN },
                edge: Some(run),
            }],
            turns: vec![Turn {
                at,
                sector: Some(s),
            }],
        };
        let tools = tool_points(&cut, &plan);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].1, RUN_ALONG_EDGES);
        assert_eq!(tools[1].1, TURN_CORNER);
        // Above the face, between the side's margin and the cutting edge.
        for (p, _) in &tools {
            assert!((frame.height(*p) - MARGIN / 2.0).abs() < 1e-9, "{p:?}");
        }
        let x = dot2(
            sub2(frame.to2(tools[0].0), run.at(0.5)),
            left(run.tangent(0.5)),
        );
        assert!(x > -MARGIN && x < 6.0, "{x}");
        let d = sub2(frame.to2(tools[1].0), at);
        assert!(len2(d) > b - MARGIN && len2(d) < b + 6.0);
        assert!(clockwise(s.from, scale2(d, 1.0 / len2(d))) < s.sweep);
        // Below the face: beside the run's middle, and past the corner.
        let taken = cut_points(&cut, &plan);
        assert_eq!(taken.len(), 2, "{taken:?}");
        for (p, _) in &taken {
            assert!(frame.height(*p) < -PROBE && frame.height(*p) > -6.0);
        }
        let past = sub2(frame.to2(taken[1].0), at);
        assert!(len2(past) > len2(sub2(a.end(), at)) + PROBE);
    }
}
