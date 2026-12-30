// SPDX-License-Identifier: MIT
//! Contour Flange (mitcad#461): panels along an open chain of sketch lines
//! joined by bends at its corners.
//!
//! The chain is the sheet's surface on the rules' reference side (its front
//! for `front`, its back for `back`); the material lies on the chosen side
//! of it. Each corner is the virtual sharp of a bend on that surface: a
//! corner turning towards the material has the surface outside the bend,
//! so the panels on both sides are set back from the corner by the outer
//! setback `(r+t) tan(a/2)`; one turning away has it inside, set back by
//! `r tan(a/2)` (`a` the turn between the two lines). Panel `i` (slot `i`)
//! is the rectangle of line `i`'s length less its setbacks by the width,
//! its curves `g<50+100i>` to `g<53+100i>` (`53` at the bend before it,
//! `51` at the bend after it); bend `i` (slot `i`) joins panels `i` and
//! `i+1` and is built as a flange's bend is, from the tangent line at the
//! end of panel `i`.
//!
//! mitcad#3317: a centred wall (`side: center`) has the chain as its
//! middle: the chain moved half the thickness to the left of travel is its
//! surface, the material right of it. Two Sides (`width2`) and Symmetric
//! move the panels' origin back along the width's way by the part on the
//! other side of the sketch plane. Further chains of the section (a line
//! touching none of the chain before it starts one) are sheet bodies of
//! their own: chain `k` is body `b<k>`, its panels and bends from slot
//! `1000k` ([`CHAIN_SLOTS`]).
//!
//! mitcad#5489: an arc of the chain between two lines, tangent to both, is
//! the bend at their corner: the corner is the lines' virtual sharp and the
//! bend's surface on the chain is the arc, so its inside radius is the
//! arc's (the chain inside the bend) or the arc's less the thickness (the
//! chain outside it), and the lines' panels are the lines as drawn. The
//! rules' or the feature's radius shapes the corners where two lines meet.
//! Panels and bends are numbered by the lines and corners as before (an
//! arc takes no slot of its own).
//!
//! mitcad#7307: a line measured by its Tangent Length is as long as its
//! finished straight. The chain is then built again from the straights
//! ([`finished_chain`]): from its first point, every line in its own
//! direction, such a line longer by the setbacks of the bends at its ends,
//! so that the corners are the virtual sharps this geometry starts from and
//! everything above follows from them. A change of the thickness, a radius
//! or an angle keeps the straights and moves what comes after.

use super::bends::{BendMetrics, add_bend_strip, construction, port_frame, side};
use super::*;
use crate::features::sheet_contour::{
    ContourSide, SheetContourDef, SheetContourLength, line_length, rules_of,
};
use crate::features::sheet_folded::FlangeSizes;
use crate::sketch::geometry as g2;
use mitcad_vec3::cross;

/// The slots one chain's panels and bends take: chain `k`'s start at
/// `k * CHAIN_SLOTS`, so that a chain's ids stay when another chain gains
/// or loses lines.
const CHAIN_SLOTS: u32 = 1000;

fn world(frame: &SketchFrame, v: [f64; 2]) -> [f64; 3] {
    std::array::from_fn(|i| v[0] * frame.x_axis[i] + v[1] * frame.y_axis[i])
}

/// One chain of the section: its corner points in sketch coordinates in
/// the order it runs, and for each corner (between line `i` and line
/// `i+1`) the radius of the arc drawn there on the chain (mitcad#5489),
/// none at a corner where two lines meet.
#[derive(Debug, Clone, PartialEq)]
struct ChainPath {
    points: Vec<[f64; 2]>,
    arcs: Vec<Option<f64>>,
    /// Each line's place among the section's curves (mitcad#7307).
    lines: Vec<usize>,
}

/// The section's chains (see [`chains_of`]).
fn chains(
    solved: &crate::sketch::solve::Solved,
    curves: &[crate::ids::EntityUid],
) -> Result<Vec<ChainPath>, String> {
    let mut drawn = Vec::with_capacity(curves.len());
    for id in curves {
        match crate::features::sketch::curve_of(solved, *id) {
            Some(c @ (g2::Curve2::Line { .. } | g2::Curve2::Arc { .. })) => drawn.push(c.clone()),
            Some(_) => {
                return Err(format!(
                    "{} is not a line or an arc: a contour flange's chain is made of lines (its \
                     corners become the bends) and arcs between them (each the bend there)",
                    id.curve_name()
                ));
            }
            None => return Err(format!("sketch curve {} is unavailable", id.curve_name())),
        }
    }
    let names: Vec<String> = curves.iter().map(|c| c.curve_name()).collect();
    chains_of(&drawn, &names)
}

/// The chains of the section's curves (lines and arcs, `names` theirs).
/// The curves join end to end in the order given; a curve touching none of
/// the chain before it starts a further chain; one that touches that chain
/// elsewhere than at its end is refused, and so are two chains that meet.
/// An arc (mitcad#5489) lies between two lines of its chain, tangent to
/// both at its ends and turning as they do: it is the bend at their corner,
/// the lines' virtual sharp, of the arc's radius on the chain. An arc at a
/// chain's end, two arcs in a row and an arc that is not tangent are
/// refused.
fn chains_of(curves: &[g2::Curve2], names: &[String]) -> Result<Vec<ChainPath>, String> {
    #[derive(Clone, Copy)]
    enum Piece {
        Line,
        /// Counter-clockwise from its first point to its second by `sweep`.
        Arc {
            center: [f64; 2],
            radius: f64,
            sweep: f64,
        },
    }
    let mut pieces = Vec::with_capacity(curves.len());
    for curve in curves {
        match *curve {
            g2::Curve2::Line { a, b } => pieces.push((a, b, Piece::Line)),
            g2::Curve2::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let at =
                    |angle: f64| g2::add(center, g2::scale([angle.cos(), angle.sin()], radius));
                let mut sweep = end - start;
                if sweep <= 0.0 {
                    sweep += std::f64::consts::TAU;
                }
                pieces.push((
                    at(start),
                    at(end),
                    Piece::Arc {
                        center,
                        radius,
                        sweep,
                    },
                ));
            }
            _ => return Err("a contour flange's chain is made of lines and arcs".into()),
        }
    }
    let near = |p: [f64; 2], q: [f64; 2]| g2::dist(p, q) <= 1e-6;
    // Each chain's curves, each turned to run on from the one before it:
    // where it starts and ends along the chain, what it is, its place in
    // the list.
    type Run = Vec<([f64; 2], [f64; 2], Piece, usize)>;
    let mut runs: Vec<Run> = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let (a, b, kind) = pieces[i];
        // The first curve runs away from the second.
        let first = match pieces.get(i + 1) {
            Some(&(c, d, _)) if near(a, c) || near(a, d) => (b, a),
            _ => (a, b),
        };
        let mut run = vec![(first.0, first.1, kind, i)];
        i += 1;
        while let Some(&(c, d, kind)) = pieces.get(i) {
            let end = run.last().expect("one curve").1;
            let next = if near(c, end) {
                (c, d)
            } else if near(d, end) {
                (d, c)
            } else if run
                .iter()
                .any(|r| [r.0, r.1].iter().any(|&p| near(p, c) || near(p, d)))
            {
                return Err(format!(
                    "the contour's curves are not joined end to end at {}",
                    names[i]
                ));
            } else {
                // Touching none of this chain: the next chain's first curve.
                break;
            };
            run.push((next.0, next.1, kind, i));
            i += 1;
        }
        if runs.iter().any(|other| {
            other.iter().any(|o| {
                [o.0, o.1]
                    .iter()
                    .any(|&p| run.iter().any(|r| near(p, r.0) || near(p, r.1)))
            })
        }) {
            return Err(
                "two chains of the contour flange meet: pick the curves of one chain one after \
                 another, in the order they run"
                    .into(),
            );
        }
        runs.push(run);
    }
    let mut out = Vec::with_capacity(runs.len());
    for run in runs {
        let line = |k: usize| matches!(run.get(k), Some((_, _, Piece::Line, _)));
        if !line(0) || !line(run.len() - 1) {
            let at = if line(0) { run.len() - 1 } else { 0 };
            return Err(format!(
                "the arc {} ends the contour's chain: an arc of the chain lies between two lines \
                 and is the bend between them",
                names[run[at].3]
            ));
        }
        let mut points = vec![run[0].0];
        let mut arcs = Vec::new();
        let mut lines = Vec::new();
        let mut k = 0;
        while k < run.len() {
            let (a, b, kind, index) = run[k];
            match kind {
                Piece::Line => {
                    // A corner of two lines: where they meet.
                    if k > 0 && line(k - 1) {
                        points.push(a);
                        arcs.push(None);
                    }
                    lines.push(index);
                    k += 1;
                }
                Piece::Arc {
                    center,
                    radius,
                    sweep,
                } => {
                    if !line(k + 1) {
                        return Err(format!(
                            "the arcs {} and {} follow each other in the contour's chain: each \
                             arc lies between two lines",
                            names[index],
                            names[run[k + 1].3]
                        ));
                    }
                    let (p, q) = (run[k - 1].0, run[k - 1].1);
                    let (r, s) = (run[k + 1].0, run[k + 1].1);
                    // The chain runs along it counter-clockwise where it
                    // enters at the arc's own start.
                    let ccw = near(a, pieces[index].0);
                    let arc = ChainArc {
                        ends: (a, b),
                        center,
                        radius,
                        sweep,
                        ccw,
                    };
                    let corner = arc_corner([p, q], [r, s], &arc)
                        .map_err(|why| format!("the arc {}: {why}", names[index]))?;
                    points.push(corner);
                    arcs.push(Some(radius));
                    k += 1;
                }
            }
        }
        points.push(run[run.len() - 1].1);
        out.push(ChainPath {
            points,
            arcs,
            lines,
        });
    }
    Ok(out)
}

/// An arc of a chain as the chain runs along it.
struct ChainArc {
    /// Where the chain enters it and leaves it.
    ends: ([f64; 2], [f64; 2]),
    center: [f64; 2],
    radius: f64,
    /// Its angle (more than 0).
    sweep: f64,
    /// The chain runs along it counter-clockwise.
    ccw: bool,
}

/// The corner (the lines' virtual sharp) of an arc between the line
/// `before` (running into it) and the line `after` (running away from it),
/// each from its start to its end: refused where the arc is not tangent to
/// both lines at its ends, the chain running on along it, or does not turn
/// as they do.
fn arc_corner(
    before: [[f64; 2]; 2],
    after: [[f64; 2]; 2],
    arc: &ChainArc,
) -> Result<[f64; 2], String> {
    const TANGENT: f64 = 1e-6;
    let (from, to) = arc.ends;
    let (center, radius) = (arc.center, arc.radius);
    let u = g2::unit(g2::sub(before[1], before[0]));
    let v = g2::unit(g2::sub(after[1], after[0]));
    // The arc's direction where the chain runs along it.
    let along = |at: [f64; 2]| {
        let d = g2::perp(g2::unit(g2::sub(at, center)));
        if arc.ccw { d } else { g2::scale(d, -1.0) }
    };
    let tangent = |dir: [f64; 2], at: [f64; 2]| {
        let a = along(at);
        g2::dot(dir, a) > 0.0 && g2::cross(dir, a).abs() <= TANGENT
    };
    if radius <= TOLERANCE || !tangent(u, from) || !tangent(v, to) {
        return Err("it does not run on tangent to the lines beside it".into());
    }
    let turn = g2::dot(u, v).clamp(-1.0, 1.0).acos();
    if (arc.sweep - turn).abs() > TANGENT {
        return Err("it does not turn as the lines beside it do".into());
    }
    if turn <= 1e-9 {
        return Err("the lines beside it run on in one line: there is no bend".into());
    }
    if turn >= std::f64::consts::PI - 1e-9 {
        return Err(
            "the lines beside it turn back onto each other: their corner has no virtual sharp"
                .into(),
        );
    }
    // The lines' crossing: ahead of the arc's start along the line before
    // it, behind its end along the line after it, both the arc's setback
    // `radius tan(turn/2)` away.
    let denom = g2::cross(u, v);
    let t = g2::cross(g2::sub(to, from), v) / denom;
    let corner = g2::add(from, g2::scale(u, t));
    let setback = radius * (turn / 2.0).tan();
    let back = g2::dot(g2::sub(to, corner), v);
    let fit = 10.0 * TANGENT * setback.max(1.0);
    if (t - setback).abs() > fit || (back - setback).abs() > fit {
        return Err("it does not turn as the lines beside it do".into());
    }
    Ok(corner)
}

/// The chain moved `offset` to the left of travel (seen from the sketch's
/// front): each line moved square to itself by `offset`, the corners where
/// the moved lines meet.
fn moved_left(points: &[[f64; 2]], offset: f64) -> Result<Vec<[f64; 2]>, String> {
    let n = points.len() - 1;
    let mut left = Vec::with_capacity(n);
    for i in 0..n {
        let along = g2::sub(points[i + 1], points[i]);
        if g2::norm(along) <= TOLERANCE {
            return Err(format!("contour line {} has no length", i + 1));
        }
        left.push(g2::perp(g2::unit(along)));
    }
    let mut moved = Vec::with_capacity(points.len());
    moved.push(g2::add(points[0], g2::scale(left[0], offset)));
    for i in 1..n {
        let (a, b) = (left[i - 1], left[i]);
        let cos = g2::dot(a, b);
        if cos <= -1.0 + 1e-9 {
            return Err(format!(
                "contour lines {i} and {} turn back onto each other: a wall centered on them has \
                 no corner",
                i + 1
            ));
        }
        moved.push(g2::add(
            points[i],
            g2::scale(g2::add(a, b), offset / (1.0 + cos)),
        ));
    }
    moved.push(g2::add(points[n], g2::scale(left[n - 1], offset)));
    for i in 0..n {
        let was = g2::sub(points[i + 1], points[i]);
        let now = g2::sub(moved[i + 1], moved[i]);
        if g2::dot(was, now) <= TOLERANCE * g2::norm(was) {
            return Err(format!(
                "contour line {} is too short for a wall centered on it: its corners' faces \
                 cross",
                i + 1
            ));
        }
    }
    Ok(moved)
}

/// A corner of a chain between two lines.
struct Corner {
    /// Its place in the chain, from 0.
    index: usize,
    /// The unit directions of the lines before and after it.
    dirs: ([f64; 2], [f64; 2]),
    /// The radius of the arc drawn there on the chain (mitcad#5489).
    arc: Option<f64>,
    /// Its inside radius given outright (mitcad#5823).
    inside: Option<f64>,
}

/// The bend at a corner, and whether the chain is its outside (it turns
/// towards the material).
fn corner_bend(
    d: &SheetContourDef<f64>,
    rules: &SheetRulesDef<f64>,
    corner: &Corner,
) -> Result<(BendMetrics, bool), String> {
    let t = rules.thickness;
    let hand = side_hand(d.side);
    let (a, b) = corner.dirs;
    let turn = g2::dot(a, b).clamp(-1.0, 1.0).acos();
    if turn <= 1e-9 {
        return Err(format!(
            "contour lines {} and {} run on in one line: there is no bend between them",
            corner.index + 1,
            corner.index + 2
        ));
    }
    // Turning towards the material: the chain is the bend's outside.
    let up = g2::cross(a, b) * hand < 0.0;
    let towards_back = up == (rules.reference_side == SheetReferenceSide::Front);
    let angle = if towards_back { turn } else { -turn };
    // An arc drawn at the corner (mitcad#5489) is the bend's surface on
    // the chain: its inside radius is the arc's less the thickness
    // where the chain is the outside, the arc's where it is the inside.
    // A centred wall's arc is the middle: its left surface, which the
    // bend is built from, is half the thickness further from the
    // centre where the chain turns right, nearer where it turns left.
    let radius = match corner.arc {
        // A Bump Bending's hit (mitcad#5823): its inside radius as given.
        _ if corner.inside.is_some() => corner.inside,
        None => d.radius,
        Some(arc) => {
            let surface = match d.side {
                ContourSide::Center if g2::cross(a, b) > 0.0 => arc - t / 2.0,
                ContourSide::Center => arc + t / 2.0,
                _ => arc,
            };
            let inside = if up { surface - t } else { surface };
            if inside <= TOLERANCE {
                return Err(format!(
                    "the arc at corner {} of the contour ({surface:.4} mm on the sheet's \
                     surface) is not larger than the sheet's thickness on its inside: its \
                     bend has no inside radius",
                    corner.index + 1
                ));
            }
            Some(inside)
        }
    };
    Ok((BendMetrics::new(angle, radius, rules)?, up))
}

/// The material to the right of travel (seen from the sketch's front): 1,
/// or to the left: -1; a centred wall's is right of its left surface.
fn side_hand(side: ContourSide) -> f64 {
    match side {
        ContourSide::Right | ContourSide::Center => 1.0,
        ContourSide::Left => -1.0,
    }
}

/// Whether each line of the chain is measured by its Tangent Length.
fn finished_lines(d: &SheetContourDef<f64>, path: &ChainPath) -> Vec<bool> {
    path.lines
        .iter()
        .map(|&i| line_length(d.length, &d.lines, d.curves[i]) == SheetContourLength::Tangent)
        .collect()
}

/// The chain of virtual sharps whose lines measured by their Tangent Length
/// come out as straight as they are drawn (mitcad#7307): from the chain's
/// first point, every line in its own direction, such a line longer by the
/// setbacks, on the chain, of the bends at its ends. An arc's bend is drawn:
/// the lines beside it end at their tangent lines whatever they measure, the
/// chain's corner there already the arc's setback away.
fn finished_chain(
    d: &SheetContourDef<f64>,
    rules: &SheetRulesDef<f64>,
    mut path: ChainPath,
) -> Result<ChainPath, String> {
    let finished = finished_lines(d, &path);
    if !finished.contains(&true) {
        return Ok(path);
    }
    let n = path.points.len() - 1;
    let mut dirs = Vec::with_capacity(n);
    let mut lengths = Vec::with_capacity(n);
    for (i, pair) in path.points.windows(2).enumerate() {
        let length = g2::dist(pair[0], pair[1]);
        if length <= TOLERANCE {
            return Err(format!("contour line {} has no length", i + 1));
        }
        dirs.push(g2::unit(g2::sub(pair[1], pair[0])));
        lengths.push(length);
    }
    // Each corner's setback on the chain, beyond what the lines have; none
    // at the chain's ends.
    let mut setbacks = vec![0.0; n + 1];
    for i in 0..n - 1 {
        if path.arcs[i].is_some() {
            continue;
        }
        let corner = Corner {
            index: i,
            dirs: (dirs[i], dirs[i + 1]),
            arc: None,
            inside: None,
        };
        let (m, up) = corner_bend(d, rules, &corner)?;
        // Within a hair of half a turn the lines never meet.
        if m.angle.abs() >= std::f64::consts::PI - 1e-6 {
            return Err(format!(
                "Lines {} and {} of the section turn back onto each other: no corner lies \
                 between them. Draw a short line across the fold between them.",
                i + 1,
                i + 2
            ));
        }
        let on_chain = match d.side {
            ContourSide::Center => m.radius + rules.thickness / 2.0,
            _ if up => m.radius + rules.thickness,
            _ => m.radius,
        };
        setbacks[i + 1] = on_chain * (m.angle.abs() / 2.0).tan();
    }
    let mut at = path.points[0];
    for i in 0..n {
        let longer = if finished[i] {
            setbacks[i] + setbacks[i + 1]
        } else {
            0.0
        };
        at = g2::add(at, g2::scale(dirs[i], lengths[i] + longer));
        path.points[i + 1] = at;
    }
    Ok(path)
}

pub(crate) fn contour<K: Kernel>(
    d: &SheetContourDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (rules, rules_version) = rules_of(ctx, d.rules)?;
    let sketch = ctx.sketch(d.sketch)?;
    if d.curves.is_empty() {
        return Err("a contour flange needs at least one sketch line".into());
    }
    let width = d.width;
    if !width.is_finite() || width <= TOLERANCE {
        return Err("the contour flange width must be positive".into());
    }
    // The part of the width on the width's way and on the other side of
    // the sketch plane.
    let (ahead, behind) = if d.symmetric {
        if d.width2.is_some() {
            return Err(
                "a symmetric contour flange has one width, split evenly about the sketch plane"
                    .into(),
            );
        }
        (width / 2.0, width / 2.0)
    } else {
        (width, d.width2.unwrap_or(0.0))
    };
    if !behind.is_finite() || behind < 0.0 {
        return Err("the contour flange's second width must not be negative".into());
    }
    let chains = chains(&sketch.solved, &d.curves)?;
    if chains.len() > CHAIN_SLOTS as usize
        || chains.iter().any(|c| c.points.len() > CHAIN_SLOTS as usize)
    {
        // The numbers are CHAIN_SLOTS's.
        return Err(
            "a contour flange takes at most a thousand chains of at most 999 lines each".into(),
        );
    }
    // An arc is a bend: only lines have a length of their own (mitcad#7307).
    if d.lines.iter().any(|own| {
        !chains
            .iter()
            .any(|c| c.lines.iter().any(|&i| d.curves[i] == own.curve))
    }) {
        return Err(
            "Only a line of the section has a Measured of its own: an arc is a bend.".into(),
        );
    }
    let frame = sketch.frame;
    let mut output = FeatureOutput::default();
    let mut lines = Vec::new();
    let own = ctx.feature_name(ctx.uid);
    for (k, path) in chains.into_iter().enumerate() {
        let measured = finished_lines(d, &path).contains(&true);
        let path = finished_chain(d, &rules, path)?;
        let chain = Chain {
            index: k as u32,
            points: path.points,
            arcs: path.arcs,
            inside: Vec::new(),
            frame,
            width: ahead + behind,
            behind,
        };
        let state = chain_sheet(d, ctx, &rules, &rules_version, chain)?;
        // Panel `i` of the chain is line `i`, bend `i` the one into line
        // `i + 1`.
        let base = k as u32 * CHAIN_SLOTS;
        let straights = straights(&state, ctx.uid, base);
        let one = publish(ctx, state, &rules, None).map_err(|e| {
            let line_of = |wall: bool, slot: u32| {
                slot.checked_sub(base)
                    .map_or(usize::MAX, |i| i as usize + usize::from(!wall))
            };
            super::contour_lines::meeting(e, &own, &straights, &line_of, WALLS_CLEAR)
        })?;
        if measured {
            let walls: Vec<(u32, f64)> = (base..).zip(straights).collect();
            lines.extend(super::contour_lines::spans(&one, ctx.uid, &walls, false));
        }
        output.changes.extend(one.changes);
        output.sheets.extend(one.sheets);
        output.owners.extend(one.owners);
    }
    // Each line's finished straight in the view (mitcad#7307).
    if !lines.is_empty() {
        ctx.flange_sizes = Some(FlangeSizes {
            lines,
            ..FlangeSizes::default()
        });
    }
    Ok(output)
}

/// What to change where two walls of a contour flange's own sheet meet.
const WALLS_CLEAR: &str = " Change a length, an angle or the bend radius so that the walls clear \
                           each other.";

/// The finished straights of a chain's lines: the lengths of its panels, from
/// slot `base` on.
fn straights(state: &SheetState, feature: FeatureUid, base: u32) -> Vec<f64> {
    (base..)
        .map_while(|slot| {
            let (min, max) = bounds(chart(state, PanelId { feature, slot }).ok()?).ok()?;
            Some(max[0] - min[0])
        })
        .collect()
}

/// One chain of the section and where its sheet lies.
pub(super) struct Chain {
    /// Its place in the section: its body `b<index>`, its slots from
    /// `index * CHAIN_SLOTS`.
    pub(super) index: u32,
    pub(super) points: Vec<[f64; 2]>,
    /// Each corner's arc radius on the chain, where an arc makes its bend
    /// (mitcad#5489).
    pub(super) arcs: Vec<Option<f64>>,
    /// Each corner's inside radius where it is given outright, before the
    /// arcs and the feature's radius: a Bump Bending's hits, each of the
    /// Tooling Radius (mitcad#5823). Empty for a Contour Flange.
    pub(super) inside: Vec<Option<f64>>,
    pub(super) frame: SketchFrame,
    /// The whole width across the sketch plane.
    pub(super) width: f64,
    /// The part of it on the other side of the sketch plane.
    pub(super) behind: f64,
}

/// The sheet of one chain: its panels and bends.
pub(super) fn chain_sheet<K: Kernel>(
    d: &SheetContourDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    rules: &SheetRulesDef<f64>,
    rules_version: &str,
    chain: Chain,
) -> Result<SheetState, String> {
    let t = rules.thickness;
    // Material to the right of travel (seen from the sketch's front), or
    // to the left; a centred wall's is right of its left surface.
    let hand = side_hand(d.side);
    let points = match d.side {
        ContourSide::Right | ContourSide::Left => chain.points,
        ContourSide::Center => moved_left(&chain.points, t / 2.0)?,
    };
    let width = chain.width;
    let base = chain.index * CHAIN_SLOTS;
    let n = points.len() - 1;
    let mut dirs = Vec::with_capacity(n);
    let mut lengths = Vec::with_capacity(n);
    for i in 0..n {
        let length = g2::dist(points[i], points[i + 1]);
        if length <= TOLERANCE {
            return Err(format!("contour line {} has no length", i + 1));
        }
        dirs.push(g2::unit(g2::sub(points[i + 1], points[i])));
        lengths.push(length);
    }
    let front_on_chain = rules.reference_side == SheetReferenceSide::Front;
    let mut metrics = Vec::with_capacity(n.saturating_sub(1));
    let mut setbacks = Vec::with_capacity(n.saturating_sub(1));
    for i in 0..n.saturating_sub(1) {
        let corner = Corner {
            index: i,
            dirs: (dirs[i], dirs[i + 1]),
            arc: chain.arcs.get(i).copied().flatten(),
            inside: chain.inside.get(i).copied().flatten(),
        };
        let (m, up) = corner_bend(d, rules, &corner)?;
        let setback = if up {
            m.setback(m.outer, "outer")?
        } else {
            m.setback(m.inner, "inner")?
        };
        metrics.push(m);
        setbacks.push(setback);
    }
    let mut straight = Vec::with_capacity(n);
    for i in 0..n {
        let before = if i > 0 { setbacks[i - 1] } else { 0.0 };
        let after = setbacks.get(i).copied().unwrap_or(0.0);
        let length = lengths[i] - before - after;
        if length <= TOLERANCE {
            return Err(format!(
                "contour line {} ({:.4} mm) is not longer than the setbacks of its bends \
                 ({:.4} mm)",
                i + 1,
                lengths[i],
                before + after
            ));
        }
        straight.push(length);
    }
    // The first panel: x along the first line, y along the width, the chain
    // on its reference-side surface.
    let frame = chain.frame;
    let x = world(&frame, dirs[0]);
    let material = world(&frame, g2::scale([dirs[0][1], -dirs[0][0]], hand));
    let normal = frame.normal();
    let y = if d.reverse {
        normal.map(|v| -v)
    } else {
        normal
    };
    // The width starts on the other side of the sketch plane (Two Sides,
    // Symmetric).
    let start = frame.point(points[0]);
    let start: [f64; 3] = std::array::from_fn(|i| start[i] - chain.behind * y[i]);
    let front_to_back = if front_on_chain {
        material
    } else {
        material.map(|v| -v)
    };
    let origin = if front_on_chain {
        start
    } else {
        std::array::from_fn(|i| start[i] + t * material[i])
    };
    let parity = if mitcad_vec3::dot(cross(x, y), front_to_back) > 0.0 {
        MaterialParity::Positive
    } else {
        MaterialParity::Negative
    };
    let uid = ctx.uid;
    let owner = ctx
        .env
        .features
        .iter()
        .find(|f| f.uid == uid)
        .ok_or("the contour flange is not in the timeline")?
        .component;
    let mut state = SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid, chain.index),
        owner,
        shape_generation: String::new(),
        rules: d.rules,
        rules_version: rules_version.to_owned(),
        panels: Vec::new(),
        charts: vec![SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: uid,
                slot: base,
            }),
            regions: vec![rectangle(
                uid,
                50 + 100 * base,
                [0.0, 0.0],
                [straight[0], width],
            )?],
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame {
                    origin,
                    x_axis: x,
                    y_axis: y,
                },
                front_to_back_sign: parity,
            },
        }],
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        cut_walls: Vec::new(),
        copiers: Vec::new(),
        blockers: Vec::new(),
        approximation: None,
    };
    for (i, m) in metrics.iter().enumerate() {
        let slot = base + i as u32;
        let panel = PanelId { feature: uid, slot };
        let end = 51 + 100 * slot;
        let port = port_frame(
            &state,
            &BoundaryRef {
                panel,
                curve: SheetCurveId::Generated {
                    feature: uid,
                    slot: end,
                },
                piece: None,
                range: None,
                at: None,
            },
        )?;
        let stationary = side(
            chart(&state, panel)?,
            &generated(uid, end),
            port.to_operation,
        )?;
        let constructed = construction(&port, 0.0, 0.0, m);
        let next = slot + 1;
        let moving = SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: uid,
                slot: next,
            }),
            regions: vec![rectangle(
                uid,
                50 + 100 * next,
                [0.0, 0.0],
                [straight[i + 1], width],
            )?],
            embedding: constructed.moving,
        };
        let moving_side = side(
            &moving,
            &generated(uid, 53 + 100 * next),
            Isometry2::IDENTITY,
        )?;
        add_bend_strip(
            ctx,
            &mut state,
            m,
            constructed.cylinder,
            vec![stationary],
            vec![moving_side],
            port.width,
            None,
            slot,
        )?;
        state.charts.push(moving);
    }
    Ok(state)
}

#[cfg(test)]
#[path = "contour_tests.rs"]
mod tests;
