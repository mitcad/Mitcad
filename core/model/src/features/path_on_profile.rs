// SPDX-License-Identifier: MIT
//! A sweep's path that ends along its own profile (mitcad#7408): an arc
//! that leaves a tube's end at its rim, joined there by a line that lies in
//! the end face (a projected section of the face, say). The profile moved
//! along such a line stays in its own plane and sweeps no solid, and the
//! corner between the line and the arc turned the rest of the sweep out of
//! the profile's place, so that a Join touched no body.
//!
//! - Curves that Chain Selection added and that end the path so are left
//!   out of it ([`without_curves_on_profile`]): the sweep runs along the
//!   path as it is without them. Only a run of curves that ends an open
//!   path, lies in the profile's plane and stays within the outline of one
//!   of its areas (holes count as within): a leg that runs on past the
//!   profile, from a profile that lies at a corner of the path, stays.
//! - Where the picked curves themselves end so, or a leg in the profile's
//!   plane goes past it, and a Join touches no body or is not built, the
//!   failure says so; any other Join that touches none says how far the
//!   nearest body lies ([`untouched`], [`not_built`]).

use mitcad_model_base::curves::join_tolerance;
use mitcad_vec3::{add_scaled, cross, distance, dot, sub, unit};

use super::EvalContext;
use super::geom_ref::PathRef;
use super::path::{self, CurvePath, SketchCurves};
use super::spatial_path::SpatialPath;
use super::sweep::edge_distance;
use crate::analysis::Selection;
use crate::ids::{BodyUid, EntityUid};
use crate::kernel::{BoundingBox, Curve3, Kernel};
use crate::notice::{FeatureError, NoticePlace, said_at};
use crate::profile::{ProfileRegion, SketchFrame};
use crate::sweeps::PathCurve;
use crate::topo::FaceName;

/// How many steps a curve is looked at in.
const STEPS: usize = 32;

/// The nearest body's distance is said from this on (mm): less reads as 0.
const SAID_GAP: f64 = 5.0e-4;

/// The plane of a sweep's profile and the outer outlines of its areas.
pub(crate) struct ProfileOutline {
    frame: SketchFrame,
    areas: Areas,
}

enum Areas {
    /// Sketch regions, without their holes.
    Regions(Vec<ProfileRegion>),
    /// Closed loops as polygons in the frame, a face's holes among them.
    Loops(Vec<Vec<[f64; 2]>>),
}

impl ProfileOutline {
    /// The outline of a sweep's profile: sketch regions, a body's planar
    /// face, or the closed chains of a surface sweep's curves. None where
    /// it has none (open curves) or the kernel cannot tell a face's.
    pub(crate) fn of<K: Kernel>(
        kernel: &K,
        frame: &SketchFrame,
        regions: &[ProfileRegion],
        chains: Option<&[Vec<PathCurve>]>,
        face: Option<&(K::Shape, FaceName)>,
    ) -> Option<Self> {
        if let Some((body, name)) = face {
            return Self::of_face(kernel, body, name);
        }
        if !regions.is_empty() {
            let outer = |region: &ProfileRegion| ProfileRegion {
                key: region.key.clone(),
                loops: region.loops.iter().take(1).cloned().collect(),
            };
            return Some(Self {
                frame: *frame,
                areas: Areas::Regions(regions.iter().map(outer).collect()),
            });
        }
        Self::of_chains(*frame, chains?)
    }

    fn of_chains(frame: SketchFrame, chains: &[Vec<PathCurve>]) -> Option<Self> {
        let loops: Vec<Vec<[f64; 2]>> = chains
            .iter()
            .filter(|chain| path::is_closed(chain))
            .map(|chain| {
                chain
                    .iter()
                    .flat_map(|piece| path::dense_line(&piece.curve))
                    .map(|p| local(&frame, p))
                    .collect()
            })
            .collect();
        (!loops.is_empty()).then_some(Self {
            frame,
            areas: Areas::Loops(loops),
        })
    }

    fn of_face<K: Kernel>(kernel: &K, body: &K::Shape, face: &FaceName) -> Option<Self> {
        let plane = kernel.face_plane(body, face).ok()?;
        let normal = unit(plane.normal)?;
        // Any direction in the plane: the one nearest square to it.
        let least = (0..3).min_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))?;
        let mut aside = [0.0; 3];
        aside[least] = 1.0;
        let x_axis = unit(cross(aside, normal))?;
        let frame = SketchFrame {
            origin: plane.origin,
            x_axis,
            y_axis: cross(normal, x_axis),
        };
        let pieces: Vec<PathCurve> = kernel
            .face_boundary(body, face)
            .ok()?
            .into_iter()
            .map(|(_, curve)| PathCurve {
                name: String::new(),
                curve,
            })
            .collect();
        Self::of_chains(frame, &path::wall_chains(pieces, &frame).ok()?)
    }

    /// How many pieces at the start of an open path and how many at its end
    /// lie in the profile's plane; none for a closed path and for one that
    /// lies in the plane as a whole.
    fn runs_in_plane(&self, path: &[PathCurve]) -> (usize, usize) {
        let Some(normal) = unit(self.frame.normal()) else {
            return (0, 0);
        };
        if path::is_closed(path) {
            return (0, 0);
        }
        let tolerance = join_tolerance(path);
        let in_plane = |piece: &PathCurve| {
            points_along(&piece.curve)
                .iter()
                .all(|p| dot(sub(*p, self.frame.origin), normal).abs() <= tolerance)
        };
        let first = path.iter().take_while(|p| in_plane(p)).count();
        if first == path.len() {
            return (0, 0);
        }
        (first, path.iter().rev().take_while(|p| in_plane(p)).count())
    }

    /// Whether a piece in the profile's plane stays within one of the
    /// profile's outlines, on them counted as within.
    fn covers(&self, piece: &PathCurve, tolerance: f64) -> bool {
        let points = points_along(&piece.curve);
        let last = points.len().saturating_sub(1);
        points.iter().enumerate().all(|(i, p)| {
            let at = local(&self.frame, *p);
            self.holds(at, tolerance, i == 0 || i == last)
        })
    }

    /// Whether the point (in the frame) lies within an outline or on it;
    /// `end`: it is an end of its curve, which may lie on an outline whose
    /// distance is not known (a spline's).
    fn holds(&self, at: [f64; 2], tolerance: f64, end: bool) -> bool {
        match &self.areas {
            Areas::Regions(regions) => regions.iter().any(|region| {
                region.encloses(at) || edge_distance(region, at).map_or(end, |gap| gap <= tolerance)
            }),
            Areas::Loops(loops) => loops
                .iter()
                .any(|polygon| in_polygon(polygon, at, tolerance)),
        }
    }
}

/// A point in the frame's coordinates.
fn local(frame: &SketchFrame, p: [f64; 3]) -> [f64; 2] {
    let d = sub(p, frame.origin);
    [dot(d, frame.x_axis), dot(d, frame.y_axis)]
}

/// Points along a curve, its ends among them.
fn points_along(curve: &Curve3) -> Vec<[f64; 3]> {
    if let Curve3::Line { start, end } = curve {
        let way = sub(*end, *start);
        return (0..=STEPS)
            .map(|k| add_scaled(*start, way, k as f64 / STEPS as f64))
            .collect();
    }
    let line = path::dense_line(curve);
    let last = line.len().saturating_sub(1);
    let step = (last / STEPS).max(1);
    let mut points: Vec<[f64; 3]> = line.iter().copied().step_by(step).collect();
    if !last.is_multiple_of(step) {
        points.push(line[last]);
    }
    points
}

/// Whether the point lies inside the polygon or as near its edge as the
/// polygon follows its curves (a hundred-thousandth of its size, or
/// `tolerance`).
fn in_polygon(polygon: &[[f64; 2]], at: [f64; 2], tolerance: f64) -> bool {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in polygon {
        lo = std::array::from_fn(|k| lo[k].min(p[k]));
        hi = std::array::from_fn(|k| hi[k].max(p[k]));
    }
    let near = tolerance.max(1e-5 * (hi[0] - lo[0]).hypot(hi[1] - lo[1]));
    let mut inside = false;
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let w = [at[0] - a[0], at[1] - a[1]];
        let size = d[0] * d[0] + d[1] * d[1];
        let f = if size > 0.0 {
            ((w[0] * d[0] + w[1] * d[1]) / size).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (w[0] - f * d[0]).hypot(w[1] - f * d[1]) <= near {
            return true;
        }
        if (a[1] > at[1]) != (b[1] > at[1]) && at[0] < a[0] + w[1] / d[1] * d[0] {
            inside = !inside;
        }
    }
    inside
}

/// The curves picked for a path with Chain Selection.
fn picked(path: &CurvePath) -> &[EntityUid] {
    match path {
        CurvePath::Sketch(curves) => &curves.curves,
        CurvePath::Spatial(spatial) | CurvePath::Path(PathRef::Spatial(spatial)) => &spatial.curves,
        CurvePath::Path(_) | CurvePath::Joined(_) => &[],
    }
}

/// Whether Chain Selection added the piece to the picked curves of `path`.
fn added(path: &CurvePath, piece: &PathCurve) -> bool {
    !picked(path).iter().any(|id| id.curve_name() == piece.name)
}

/// The path along these curves of the same sketch, no others joined.
fn along(path: &CurvePath, curves: Vec<EntityUid>) -> Option<CurvePath> {
    let spatial = |from: &SpatialPath, curves| SpatialPath {
        curves,
        chain: false,
        ..from.clone()
    };
    Some(match path {
        CurvePath::Sketch(from) => CurvePath::Sketch(SketchCurves {
            curves,
            chain: false,
            ..from.clone()
        }),
        CurvePath::Spatial(from) => CurvePath::Spatial(spatial(from, curves)),
        CurvePath::Path(PathRef::Spatial(from)) => {
            CurvePath::Path(PathRef::Spatial(spatial(from, curves)))
        }
        CurvePath::Path(_) | CurvePath::Joined(_) => return None,
    })
}

/// The pieces of a sweep's `path` without the curves Chain Selection added
/// that end it along the profile (see the module documentation), ordered as
/// the path along the others alone: its direction too is the one it has
/// without them. `pieces` as they are where there are none. Asked only of
/// a path Chain Selection added curves to ([`path::chain_added`]).
pub(crate) fn without_curves_on_profile<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    path: &CurvePath,
    pieces: Vec<PathCurve>,
    outline: &ProfileOutline,
) -> Result<Vec<PathCurve>, String> {
    let (first, last) = outline.runs_in_plane(&pieces);
    let tolerance = join_tolerance(&pieces);
    let dropped = |run: &[PathCurve]| {
        run.iter()
            .all(|piece| added(path, piece) && outline.covers(piece, tolerance))
    };
    let from = if dropped(&pieces[..first]) { first } else { 0 };
    let to = if dropped(&pieces[pieces.len() - last..]) {
        pieces.len() - last
    } else {
        pieces.len()
    };
    if from == 0 && to == pieces.len() {
        return Ok(pieces);
    }
    let mut kept = picked(path).to_vec();
    for piece in &pieces[from..to] {
        if added(path, piece) {
            kept.push(EntityUid::parse_curve(&piece.name).map_err(|e| e.to_string())?);
        }
    }
    match along(path, kept) {
        Some(alone) => alone.resolve_linked(ctx),
        None => Ok(pieces),
    }
}

/// An end of a path that runs in the profile's plane.
struct EndInPlane {
    /// The path's end there.
    at: [f64; 3],
    /// The run stays on the profile.
    on_profile: bool,
    /// Chain Selection added all of it.
    added: bool,
}

fn end_in_plane(
    path: &CurvePath,
    pieces: &[PathCurve],
    outline: &ProfileOutline,
) -> Option<EndInPlane> {
    let (first, last) = outline.runs_in_plane(pieces);
    let (run, end) = if first > 0 {
        let start = path::curve_ends(&pieces.first()?.curve)?.0;
        (&pieces[..first], start)
    } else if last > 0 {
        let end = path::curve_ends(&pieces.last()?.curve)?.1;
        (&pieces[pieces.len() - last..], end)
    } else {
        return None;
    };
    let tolerance = join_tolerance(pieces);
    Some(EndInPlane {
        at: end,
        on_profile: run.iter().all(|piece| outline.covers(piece, tolerance)),
        added: path::chain_added(path, pieces) && run.iter().all(|piece| added(path, piece)),
    })
}

/// `message` with the path's end in the profile's plane as its place, what
/// failed (`error`) in the detail.
fn about_end(message: &str, error: &str, at: [f64; 3]) -> String {
    let failed = FeatureError::from_text(error);
    let detail = format!(
        "{message} (the path's end at ({:.4}, {:.4}, {:.4}); {})",
        at[0],
        at[1],
        at[2],
        failed.agent_text()
    );
    said_at(message, detail, [NoticePlace::point(at)])
}

/// The failure of a sweep's Join that was not built (`error`): where the
/// path ends along the profile, that; else as it is.
pub(crate) fn not_built(
    error: String,
    path: &CurvePath,
    pieces: &[PathCurve],
    outline: Option<&ProfileOutline>,
) -> String {
    match outline.and_then(|outline| end_in_plane(path, pieces, outline)) {
        Some(end) if end.on_profile => about_end(
            "the sweep along this path could not be built: one end of the path runs in the \
             profile's own plane, where the profile sweeps no solid; leave that curve out of \
             the path",
            &error,
            end.at,
        ),
        _ => error,
    }
}

/// The failure of a sweep's Join whose `tool` touches none of `bodies`
/// (`error`, [`super::base::touches_none`]), with why: the path ends in the
/// profile's plane, or how far the nearest body lies from the tool.
pub(crate) fn untouched<K: Kernel>(
    kernel: &K,
    error: String,
    path: &CurvePath,
    pieces: &[PathCurve],
    outline: Option<&ProfileOutline>,
    tool: &K::Shape,
    bodies: &[(BodyUid, K::Shape)],
) -> String {
    if let Some(end) = outline.and_then(|outline| end_in_plane(path, pieces, outline)) {
        let message = if end.added {
            "the sweep does not touch any participant body: one end of the path runs in the \
             profile's own plane, where the profile sweeps no solid. Chain Selection also took \
             the curves joined to the picked ones; turn it off to sweep along the picked curves \
             alone"
        } else {
            "the sweep does not touch any participant body: one end of the path runs in the \
             profile's own plane, where the profile sweeps no solid; leave that curve out of \
             the path"
        };
        return about_end(message, &error, end.at);
    }
    match nearest(kernel, tool, bodies) {
        Some(gap) if gap >= SAID_GAP => format!(
            "the sweep does not touch any participant body: the nearest one is {} mm away from it",
            super::pipe::mm(gap)
        ),
        _ => error,
    }
}

/// How far the nearest of `bodies` lies from the tool: the bodies in the
/// order of their boxes' distances, measured until no other box is nearer.
/// None when the kernel cannot tell.
fn nearest<K: Kernel>(kernel: &K, tool: &K::Shape, bodies: &[(BodyUid, K::Shape)]) -> Option<f64> {
    let bounds = |shape: &K::Shape| kernel.enclosing_box(shape).ok().flatten();
    let own = bounds(tool);
    let mut boxed: Vec<(f64, &K::Shape)> = bodies
        .iter()
        .map(|(_, shape)| match (&own, bounds(shape)) {
            (Some(a), Some(b)) => (box_gap(a, &b), shape),
            _ => (0.0, shape),
        })
        .collect();
    boxed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let whole = |shape| Selection { shape, name: None };
    let mut least: Option<f64> = None;
    for (at_least, shape) in boxed {
        if least.is_some_and(|gap| at_least >= gap) {
            break;
        }
        if let Ok(found) = kernel.measure_between(&whole(tool), &whole(shape)) {
            least = Some(least.map_or(found.distance, |gap| gap.min(found.distance)));
        }
    }
    least
}

/// The distance between two boxes, 0 where they meet.
fn box_gap(a: &BoundingBox, b: &BoundingBox) -> f64 {
    let apart: [f64; 3] =
        std::array::from_fn(|k| (a.min[k] - b.max[k]).max(b.min[k] - a.max[k]).max(0.0));
    distance(apart, [0.0; 3])
}
