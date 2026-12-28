// SPDX-License-Identifier: MIT
//! Contour Flange on an edge (mitcad#3127, GitHub mitcad/Mitcad#877;
//! reference/sheet-metal.md, "Contour Flange on an edge"): a cross-section's bends and
//! walls added to a sheet along a straight free edge, built as a flange
//! whose bends and walls the section gives.
//!
//! The section is an open chain of sketch lines in a plane at right angles
//! to the edge. It starts where that plane crosses the edge, on the edge's
//! corner line on the panel's front or back surface, and that surface is
//! the one the chain stands for: each corner is the virtual sharp of a bend
//! on it, the first corner (where the chain leaves the panel) the bend at
//! the edge. In the plane at right angles to the edge the panel's outward
//! direction `m` (away from its material, in its plane) and its
//! front-to-back normal `n` measure each line's direction `phi` (from `m`
//! towards `n`); bend `k` turns by `phi_k - phi_(k-1)` (`phi_(-1) = 0`, the
//! panel), towards the back where positive, as a flange's signed angle
//! does. Where a bend turns towards the back the front is its outside: a
//! chain on the front is set back from a corner by the outer setback `(r+t)
//! tan(a/2)`, one on the back by the inner `r tan(a/2)`, and the other way
//! round where it turns towards the front. Line `k`'s wall is its length
//! less the setbacks at its two ends (none at the chain's free end); the
//! first bend's tangent line lies its setback inside the panel (Flange's
//! position Inside for the outer setback, Outside for the inner).
//!
//! mitcad#7307: a line measured by its Tangent Length is as long as its
//! wall, no setback taken off, so the virtual sharps after it follow from
//! the walls and the bends. A position of its own ([`SheetPosition`], as a
//! flange's) puts the first bend against the edge in place of the section's
//! start; the walls are the same.
//!
//! A section of one line is a flange of that angle and wall, Flange's
//! every way (several edges with mitred corners among them); a longer one
//! is a flange with a bend and a wall for each line: on one edge
//! ([`super::bends::flange_section`]), or along a chain or a loop of edges
//! with every wall and bend mitred at each corner, the corners' miters
//! and shapes as Flange's (mitcad#3380,
//! [`super::flange_edges::flange_edges_section`]).

use std::f64::consts::{PI, TAU};

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

use super::bends::{BendMetrics, FlangeStep, PortFrame, port_frame};
use super::*;
use crate::datum::Datum;
use crate::features::bearing_sizes::short_number;
use crate::features::geom_ref::{GeomRef, resolve_plane, resolve_point};
use crate::features::sheet::SheetRulesDef;
use crate::features::sheet_contour::{SheetContourLength, line_length};
use crate::features::sheet_contour_flange::{SheetContourExtent, SheetContourFlangeDef};
use crate::features::sheet_folded::{
    SheetFlangeDef, SheetLength, SheetLengthMode, SheetOffsets, SheetPosition,
};
use crate::notice::FeatureError;
use crate::sketch::geometry as g2;

/// How far the section's first point may lie from the edge's corner line,
/// and its plane's crossing from the edge's ends (mm).
const ON_EDGE: f64 = 1e-3;

/// Ends of two lines this close are joined (mm, in the sketch).
const JOINED: f64 = 1e-6;

/// How far from parallel to the edge the sketch's normal may be (the sine
/// of the angle between them).
const SQUARE: f64 = 1e-6;

/// A line of the section by its two ends, in the sketch.
type Line2 = ([f64; 2], [f64; 2]);

/// The bends and walls of the section on the edge.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Section {
    /// One bend and the wall after it for each line.
    pub(super) steps: Vec<FlangeStep>,
    /// Where the first bend's tangent line lies: its setback inside the
    /// panel, or where the feature's own position puts it.
    pub(super) position: SheetPosition,
    /// Some line is measured by its Tangent Length.
    pub(super) finished: bool,
    /// Where the section's plane crosses the edge: the distance along it
    /// from its start.
    pub(super) at: f64,
}

fn refusal(said: &str, detail: String) -> String {
    FeatureError::new(said).with_detail(detail).text()
}

/// The section's lines in the sketch, in the order `curves` lists them.
fn lines(
    solved: &crate::sketch::solve::Solved,
    curves: &[crate::ids::EntityUid],
) -> Result<Vec<Line2>, String> {
    if curves.is_empty() {
        return Err("A contour flange needs the lines of a cross-section.".into());
    }
    let mut lines = Vec::with_capacity(curves.len());
    for id in curves {
        match crate::features::sketch::curve_of(solved, *id) {
            Some(g2::Curve2::Line { a, b }) => lines.push((*a, *b)),
            Some(_) => {
                return Err(refusal(
                    "The cross-section has a curve that is not a straight line: a contour \
                     flange's section is made of lines, its corners the bends.",
                    format!(
                        "a curve of the cross-section is not a straight line: sketch curve {}",
                        id.curve_name()
                    ),
                ));
            }
            None => {
                return Err(refusal(
                    "A line of the cross-section is no longer in its sketch.",
                    format!(
                        "a line of the cross-section is no longer in its sketch: sketch curve {}",
                        id.curve_name()
                    ),
                ));
            }
        }
    }
    Ok(lines)
}

/// The chain's corner points in order from `start` (an end of one of the
/// lines), and each of its lines' place in `lines`: every line used once,
/// joined end to end, the chain open.
pub(super) fn ordered(
    lines: &[Line2],
    start: [f64; 2],
) -> Result<(Vec<[f64; 2]>, Vec<usize>), String> {
    let near = |p: [f64; 2], q: [f64; 2]| g2::dist(p, q) <= JOINED;
    // A closed chain: every end of its lines meets exactly one other (its
    // start too, so it would otherwise read as a branch there).
    let ends: Vec<[f64; 2]> = lines.iter().flat_map(|&(a, b)| [a, b]).collect();
    if lines.len() > 2
        && ends
            .iter()
            .all(|&p| ends.iter().filter(|&&q| near(p, q)).count() == 2)
    {
        return Err(
            "The cross-section is closed: a contour flange's section is an open chain from the \
             edge."
                .into(),
        );
    }
    let mut used = vec![false; lines.len()];
    let mut points = vec![start];
    let mut order = Vec::with_capacity(lines.len());
    loop {
        let end = *points.last().expect("the chain has its start");
        let next: Vec<(usize, [f64; 2])> = lines
            .iter()
            .enumerate()
            .filter(|(i, _)| !used[*i])
            .filter_map(|(i, &(a, b))| {
                if near(a, end) {
                    Some((i, b))
                } else if near(b, end) {
                    Some((i, a))
                } else {
                    None
                }
            })
            .collect();
        match next.as_slice() {
            [] => break,
            [(i, far)] => {
                used[*i] = true;
                order.push(*i);
                points.push(*far);
            }
            _ => {
                return Err(refusal(
                    "The cross-section's lines branch: a contour flange's section is one open \
                     chain of lines joined end to end.",
                    format!(
                        "the cross-section's lines branch: {} lines meet at the end of line {} of the chain",
                        next.len(),
                        points.len() - 1
                    ),
                ));
            }
        }
    }
    let left = used.iter().filter(|u| !**u).count();
    if left > 0 {
        return Err(refusal(
            "The cross-section's lines are not joined end to end into one chain from the edge.",
            format!(
                "the cross-section's lines are not joined end to end: {left} of them do not join the chain that starts on the edge"
            ),
        ));
    }
    if points.len() > 2 && near(points[0], points[points.len() - 1]) {
        return Err(
            "The cross-section is closed: a contour flange's section is an open chain from the \
             edge."
                .into(),
        );
    }
    Ok((points, order))
}

/// `a` turned into `(-pi, pi]`.
fn wrapped(mut a: f64) -> f64 {
    while a > PI {
        a -= TAU;
    }
    while a <= -PI {
        a += TAU;
    }
    a
}

/// The bends and walls of a chain whose lines run at `phi` (from the
/// panel's outward direction towards its back) and are `lengths` long, on
/// the panel's front surface or (`back`) its back. A line that is `finished`
/// is as long as its wall (mitcad#7307).
pub(super) fn steps(
    phi: &[f64],
    lengths: &[f64],
    finished: &[bool],
    back: bool,
    radius: Option<f64>,
    rules: &SheetRulesDef<f64>,
) -> Result<(Vec<FlangeStep>, SheetPosition), String> {
    let n = phi.len();
    let mut metrics = Vec::with_capacity(n);
    let mut setbacks = Vec::with_capacity(n);
    let mut outer_first = false;
    for (k, &direction) in phi.iter().enumerate() {
        let before = if k == 0 { 0.0 } else { phi[k - 1] };
        let angle = wrapped(direction - before);
        if angle.abs() <= 1e-9 {
            return Err(if k == 0 {
                "The cross-section's first line runs on in the plane of the face: a contour \
                 flange needs a bend where it leaves the edge."
                    .to_string()
            } else {
                refusal(
                    "Two lines of the cross-section run on in one line: there is no bend between \
                     them; join them into one line.",
                    format!(
                        "two lines of the cross-section run on in one line: lines {k} and {} of the chain",
                        k + 1
                    ),
                )
            });
        }
        if angle.abs() >= PI - 1e-9 {
            return Err(
                "The cross-section folds back on itself: a bend of 180 degrees has no corner to \
                 measure its lines to."
                    .into(),
            );
        }
        let m = BendMetrics::new(angle, radius, rules)?;
        // A bend towards the back has the front outside.
        let outer = (angle > 0.0) != back;
        let setback = if outer {
            m.setback(m.outer, "outer")?
        } else {
            m.setback(m.inner, "inner")?
        };
        if k == 0 {
            outer_first = outer;
        }
        metrics.push(m);
        setbacks.push(setback);
    }
    let mut out = Vec::with_capacity(n);
    for (k, (m, &length)) in metrics.iter().zip(lengths).enumerate() {
        let before = setbacks[k];
        let after = setbacks.get(k + 1).copied().unwrap_or(0.0);
        let wall = if finished[k] {
            length
        } else {
            length - before - after
        };
        if !wall.is_finite() || wall <= TOLERANCE {
            return Err(refusal(
                &format!(
                    "Line {} of the cross-section, {} mm long, is too short for the bends at its \
                     ends, which take {} mm of it: make it longer or the bend radius smaller, or \
                     measure it by its Tangent Length.",
                    k + 1,
                    short_number(length),
                    short_number(before + after)
                ),
                format!(
                    "a line of the cross-section is too short for its bends: line {} of the chain ({length:.4} mm) is not longer than the setbacks of \
                     its bends ({:.4} mm)",
                    k + 1,
                    before + after
                ),
            ));
        }
        out.push(FlangeStep {
            angle: m.angle,
            radius: m.radius,
            wall,
        });
    }
    let position = if outer_first {
        SheetPosition::Inside
    } else {
        SheetPosition::Outside
    };
    Ok((out, position))
}

/// The section on the edge whose frame is `frame`, of a sheet `thickness`
/// thick.
fn section<K: Kernel>(
    d: &SheetContourFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    frame: &PortFrame,
    rules: &SheetRulesDef<f64>,
) -> Result<Section, String> {
    let sketch = ctx.sketch(d.sketch)?;
    let lines = lines(&sketch.solved, &d.curves)?;
    let sk = sketch.frame;
    let normal = sk.normal();
    if norm(cross(normal, frame.e)) > SQUARE * norm(normal).max(1.0) {
        return Err(
            "The cross-section's sketch is not at right angles to the edge: draw the section on \
             a plane at right angles to the edge, through a point of it."
                .into(),
        );
    }
    // Where the sketch's plane crosses the edge's corner lines.
    let at = dot(sub(sk.origin, frame.origin), normal) / dot(frame.e, normal);
    if at < -ON_EDGE || at > frame.width + ON_EDGE {
        return Err(
            "The cross-section's plane does not cross the edge: draw the section on a plane at \
             right angles to the edge, through a point of it."
                .into(),
        );
    }
    let front = add(frame.origin, scale(frame.e, at));
    let back = add(front, scale(frame.n, rules.thickness));
    let local = |p: [f64; 3]| {
        let q = sub(p, sk.origin);
        [dot(q, sk.x_axis), dot(q, sk.y_axis)]
    };
    let (front, back) = (local(front), local(back));
    // The chain starts at the one end of its lines on a corner line.
    let mut starts: Vec<([f64; 2], bool)> = Vec::new();
    for &(a, b) in &lines {
        for p in [a, b] {
            let on = if g2::dist(p, front) <= ON_EDGE {
                Some(false)
            } else if g2::dist(p, back) <= ON_EDGE {
                Some(true)
            } else {
                None
            };
            if let Some(on_back) = on
                && !starts.iter().any(|(q, _)| g2::dist(*q, p) <= JOINED)
            {
                starts.push((p, on_back));
            }
        }
    }
    let (start, on_back) = match starts.as_slice() {
        [] => {
            return Err(
                "The cross-section does not start on the edge: its first line must begin on the \
                 edge's corner, on the face's front or back."
                    .into(),
            );
        }
        [one] => *one,
        _ => {
            return Err(
                "More than one end of the cross-section lies on the edge: the section starts on \
                 the edge once and runs away from it."
                    .into(),
            );
        }
    };
    let (points, order) = ordered(&lines, start)?;
    let finished: Vec<bool> = order
        .iter()
        .map(|&i| line_length(d.length, &d.lines, d.curves[i]) == SheetContourLength::Tangent)
        .collect();
    let mut phi = Vec::with_capacity(points.len() - 1);
    let mut lengths = Vec::with_capacity(points.len() - 1);
    for pair in points.windows(2) {
        let length = g2::dist(pair[0], pair[1]);
        if length <= TOLERANCE {
            return Err("A line of the cross-section has no length.".into());
        }
        let dir = g2::unit(g2::sub(pair[1], pair[0]));
        let world: [f64; 3] =
            std::array::from_fn(|i| dir[0] * sk.x_axis[i] + dir[1] * sk.y_axis[i]);
        phi.push(dot(world, frame.n).atan2(dot(world, frame.m)));
        lengths.push(length);
    }
    let (steps, position) = steps(&phi, &lengths, &finished, on_back, d.radius, rules)?;
    Ok(Section {
        steps,
        position: d.position.unwrap_or(position),
        finished: finished.contains(&true),
        at,
    })
}

/// A face no deeper behind the edge than the first bend starts inside it
/// has nothing left to bend from: refused with both sizes (mitcad#7307).
fn holds(
    state: &SheetState,
    boundary: &BoundaryRef,
    frame: &PortFrame,
    metrics: &BendMetrics,
    position: SheetPosition,
) -> Result<(), String> {
    let inside = -metrics.offset(position)?;
    let (min, _) = super::bends::extent(chart(state, boundary.panel)?, frame.to_operation)?;
    if inside < -min[0] - TOLERANCE {
        return Ok(());
    }
    Err(format!(
        "The bend of the section's first line would start {} mm inside the edge, but the face is \
         only {} mm deep there: choose another Position, or make the bend radius smaller.",
        short_number(inside),
        short_number(-min[0])
    ))
}

/// Where a limit of the width meets the edge: its distance along the edge
/// from the edge's start (a point by its foot on the edge's line). A joint
/// origin is its plane, or with `as_point` a point, its origin
/// (mitcad#6945).
fn along<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    limit: &GeomRef,
    as_point: bool,
    frame: &PortFrame,
) -> Result<f64, String> {
    if as_point
        && let GeomRef::Datum(uid) = limit
        && let Datum::Plane(plane) = ctx.datum(*uid)?
    {
        return Ok(dot(sub(plane.origin, frame.origin), frame.e));
    }
    let point = matches!(
        limit,
        GeomRef::Vertex { .. }
            | GeomRef::SketchPoint { .. }
            | GeomRef::FixedPoint(_)
            | GeomRef::Edge { .. }
            | GeomRef::Mount { .. }
    );
    if !point {
        let planar = matches!(limit, GeomRef::Face { .. } | GeomRef::FixedPlane { .. });
        match resolve_plane(ctx, limit) {
            Ok(plane) => {
                let normal = cross(plane.x_axis, plane.y_axis);
                let across = dot(frame.e, normal);
                if across.abs() <= SQUARE * norm(normal).max(1.0) {
                    return Err(
                        "A plane that limits the contour flange's width runs along its \
                                edge and does not cross it."
                            .into(),
                    );
                }
                return Ok(dot(sub(plane.origin, frame.origin), normal) / across);
            }
            Err(e) if planar => return Err(e),
            Err(_) => {}
        }
    }
    let p = resolve_point(ctx, limit)?;
    Ok(dot(sub(p, frame.origin), frame.e))
}

/// The part of the edge from `lo` to `hi` along it, as offsets from its
/// ends.
fn offsets_between(lo: f64, hi: f64, edge: f64) -> Result<SheetOffsets<f64>, String> {
    if lo < -ON_EDGE || hi > edge + ON_EDGE {
        return Err(refusal(
            "The contour flange's width runs past an end of its edge: make it narrower, or move \
             its limits onto the edge.",
            format!(
                "the width runs past an end of the edge: from {lo:.4} to {hi:.4} mm along an edge {edge:.4} mm long"
            ),
        ));
    }
    let (lo, hi) = (lo.max(0.0), hi.min(edge));
    if hi - lo <= TOLERANCE {
        return Err(
            "The contour flange's limits leave no width of the edge: set them apart along it."
                .into(),
        );
    }
    Ok(SheetOffsets {
        start: lo,
        end: edge - hi,
    })
}

/// The offsets the extent leaves at the edge's ends; none: the whole edge.
fn span<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    extent: Option<&SheetContourExtent<f64>>,
    frame: &PortFrame,
    at: f64,
) -> Result<Option<SheetOffsets<f64>>, String> {
    let edge = frame.width;
    let offsets = match extent {
        None => return Ok(None),
        Some(SheetContourExtent::Offsets { start, end }) => {
            if [*start, *end].iter().any(|v| !v.is_finite() || *v < 0.0) {
                return Err("The contour flange's offsets must not be negative.".into());
            }
            if start + end >= edge - TOLERANCE {
                return Err(refusal(
                    "The contour flange's offsets leave no width of the edge: together they must \
                     be shorter than the edge.",
                    format!(
                        "the offsets leave no width of the edge: {start:.4} and {end:.4} mm on an edge {edge:.4} mm long"
                    ),
                ));
            }
            SheetOffsets {
                start: *start,
                end: *end,
            }
        }
        Some(SheetContourExtent::Width {
            width,
            from,
            from_point,
            reverse,
        }) => {
            if !width.is_finite() || *width <= TOLERANCE {
                return Err("The contour flange's width must be above zero.".into());
            }
            let p = match from {
                Some(limit) => along(ctx, limit, *from_point, frame)?,
                None => at,
            };
            // Towards the edge's farther end from the point (the other way
            // with `reverse`).
            let towards_end = (p <= edge / 2.0) != *reverse;
            let (lo, hi) = if towards_end {
                (p, p + width)
            } else {
                (p - width, p)
            };
            offsets_between(lo, hi, edge)?
        }
        Some(SheetContourExtent::Between {
            from,
            to,
            from_point,
            to_point,
        }) => {
            let a = along(ctx, from, *from_point, frame)?;
            let b = along(ctx, to, *to_point, frame)?;
            offsets_between(a.min(b), a.max(b), edge)?
        }
    };
    Ok(Some(offsets))
}

pub(crate) fn contour_flange<K: Kernel>(
    d: &SheetContourFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (state, rules) = read_any(ctx, d.body)?;
    if super::lofted::lofted_panel(&state).is_some() {
        return Err(
            "A contour flange does not go on a lofted flange's sheet yet: add a Flange on an edge \
             of a flat facet, or edit the lofted flange."
                .into(),
        );
    }
    super::bends::free(&state, &d.boundary)?;
    let frame = port_frame(&state, &d.boundary).map_err(|e| {
        refusal(
            "A contour flange goes on a straight edge of a flat face of the sheet.",
            e,
        )
    })?;
    let section = section(d, ctx, &frame, &rules)?;
    let several = !d.boundaries.is_empty();
    if several && d.extent.is_some() {
        return Err(
            "A contour flange on several edges covers each edge whole: choose Edge for its width."
                .into(),
        );
    }
    let offsets = span(ctx, d.extent.as_ref(), &frame, section.at)?;
    let first = section.steps[0];
    let metrics = BendMetrics::new(first.angle, Some(first.radius), &rules)?;
    for edge in d.edges() {
        // (An edge that is no straight one is refused below in its words.)
        if let Ok(frame) = port_frame(&state, edge) {
            holds(&state, edge, &frame, &metrics, section.position)?;
        }
    }
    let flange = SheetFlangeDef {
        body: d.body,
        boundary: d.boundary.clone(),
        angle: first.angle,
        length: SheetLength {
            mode: SheetLengthMode::Tangent,
            value: first.wall,
            to: None,
            to_point: false,
        },
        position: section.position,
        offsets,
        width: None,
        radius: d.radius,
        relief: d.relief.clone(),
        hem: None,
        corner: None,
        profile: None,
        boundaries: d.boundaries.clone(),
        corner_gap: d.corner_gap,
        miter: d.miter,
        corner_miters: d.corner_miters.clone(),
        allowance: None,
        run: false,
        relieve_ends: false,
        angle_from: None,
        corner_shape: None,
        keep_width: false,
    };
    let walls: Vec<f64> = section.steps.iter().map(|step| step.wall).collect();
    let built = if section.steps.len() == 1 {
        let built = super::bends::flange(&flange, ctx);
        // Its sizes in the view (mitcad#4052): the offsets and the relief;
        // the line's angle and length are the sketch's dimensions.
        if let Some(sizes) = ctx.flange_sizes.as_mut() {
            sizes.angle = None;
            sizes.length = None;
        }
        built
    } else if several {
        // Every line's wall and bend mitred at each corner (mitcad#3380).
        super::flange_edges::flange_edges_section(&flange, ctx, section.steps)
    } else {
        super::bends::flange_section(&flange, ctx, section.steps)
    };
    // Bend and wall `k + n s` are line `s`'s on edge `k` of `n`.
    let edges = 1 + d.boundaries.len();
    let own = ctx.feature_name(ctx.uid);
    let built = built.map_err(|e| {
        let line_of = |_: bool, slot: u32| slot as usize / edges;
        super::contour_lines::meeting(e, &own, &walls, &line_of, "")
    })?;
    // Each line's finished straight in the view, on the section's own edge
    // (mitcad#7307).
    if section.finished {
        let walls: Vec<(u32, f64)> = (0..).step_by(edges).zip(walls.iter().copied()).collect();
        ctx.flange_sizes.get_or_insert_default().lines =
            super::contour_lines::spans(&built, ctx.uid, &walls, several);
    }
    Ok(built)
}

#[cfg(test)]
#[path = "contour_flange_tests.rs"]
mod tests;
