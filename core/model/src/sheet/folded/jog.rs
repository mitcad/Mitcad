// SPDX-License-Identifier: MIT
//! Jog (mitcad#7240): a step in a sheet along a straight sketch line, two
//! bends of the same angle in opposite directions with a flat wall between
//! them.
//!
//! Both bends are the Fold's ([`fold_panel`]): the first along the sketch
//! line, bend slot 0, whose moving panel (slot 0) is the wall; the second
//! across that panel where the wall ends, bend slot 1, whose moving panel
//! (slot 1) is the moved part. Holes across the line, oblique edges, ends of
//! the line inside the material, reliefs and the branches that move along
//! are the Fold's therefore, for both.
//!
//! **The wall.** With the bends' inside radii `r1` and `r2`, the thickness
//! `t`, the angle `a` and the rise `h` from a surface of the fixed face to
//! the same surface of the moved one ([`JogMeasure::rise`]), the bends alone
//! rise `(r1 + r2 + t) (1 - cos a)`, so the wall is
//! `w = (h - (r1 + r2 + t) (1 - cos a)) / sin a` long: 0 at the least offset
//! (the second bend then starts where the first one ends), never negative.
//!
//! **The length.** Along the fixed face the step spans
//! `p = (r1 + r2 + t) sin a + w cos a`, and it takes `b1 + w + b2` of the
//! blank (`b1`, `b2` the bends' allowances). To keep the moved part where
//! the flat sheet had it, the blank gets the difference ([`lengthen`]): it is
//! cut along a line across the middle of the step (beside the first bend at
//! the nearest), the material past it moves out by the difference, and every
//! boundary that crosses the cut goes straight across the gap. An edge
//! square to the line stays one line, a hole across the cut becomes longer
//! with it. Where the step takes less than it spans (a small K-factor and
//! hardly a wall) the blank loses the difference the same way.

use mitcad_vec3::{add, scale};

use super::bends::{
    BendMetrics, Bending, FoldSlot, PLACED, PortFrame, branch, extent, fold_line_frame, fold_panel,
    move_branch, second_path_refusal,
};
use super::*;
use crate::features::sheet_folded::{FlangeSizes, SheetPosition, SizeArrow, SizeRing};
use crate::features::{JogMeasure, SheetJogDef};
use crate::sheet::process::{NO_FOLDS, SheetProcess};
use crate::sketch::geometry as g2;
use crate::transform::Transform;

/// The refusal of a bend line that is no straight sketch line.
const NOT_STRAIGHT: &str = "A Jog's Bend Line is one straight sketch line on the face.";

/// The refusal of a step whose second bend has no flat material after it.
const ENDS_IN_STEP: &str = "The sheet ends inside the step: it needs flat material past the \
     second bend. Make the offset smaller, or draw the Bend Line further from the edge.";

/// The refusal of [`lengthen`] where a blank that gets shorter has corners
/// all over the step.
const NO_PLACE: &str = "The step takes less sheet than it spans, and the outline has corners all \
     along it, so the length cannot be kept. Turn Keep Length off, or make the offset larger.";

/// The refusal of a boundary across the step that cannot be divided.
const CLOSED_SPLINE: &str = "A closed spline runs across the step, so the length cannot be kept \
     there. Turn Keep Length off, or move the Bend Line.";

/// The sizes of a step, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    /// The flat wall between the bends.
    wall: f64,
    /// Along the fixed face, from where the first bend starts to where the
    /// second one ends.
    run: f64,
    /// What the step takes of the blank more than it spans.
    added: f64,
}

/// The step of the bends `first` and `second` (the same angle in opposite
/// directions) with the offset `offset`, or, where the offset is too small
/// for them, the least one that fits, rounded up to 0.001 mm.
fn step(
    first: &BendMetrics,
    second: &BendMetrics,
    offset: f64,
    measure: JogMeasure,
) -> Result<Step, f64> {
    let (sin, cos) = first.angle.abs().sin_cos();
    let t = first.thickness;
    let radii = first.radius + second.radius + t;
    let least = radii * (1.0 - cos);
    let wall = (measure.rise(offset, t) - least) / sin;
    if measure.rise(offset, t) < least - PLACED {
        return Err(thousandths_up(measure.offset(least, t)));
    }
    let wall = if wall <= PLACED { 0.0 } else { wall };
    let run = radii * sin + wall * cos;
    Ok(Step {
        wall,
        run,
        added: first.allowance + wall + second.allowance - run,
    })
}

/// `value` rounded up to 0.001 mm, a value on a thousandth as it is.
fn thousandths_up(value: f64) -> f64 {
    ((value * 1000.0 - 1e-6).ceil() / 1000.0).max(0.0)
}

/// A length as a message says it: at most three decimals.
fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(crate) fn jog<K: Kernel>(
    d: &SheetJogDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    if rules.process == Some(SheetProcess::LaserSheet) {
        return Err(NO_FOLDS.into());
    }
    let rules = rules.with_fold_allowance(d.allowance.as_ref());
    super::overlay_refusal(ctx, &state, "sheet Jog")?;
    let sketch = ctx.sketch(d.line.sketch)?;
    let ends = match crate::features::sketch::curve_of(&sketch.solved, d.line.curve) {
        Some(g2::Curve2::Line { a, b }) => [sketch.frame.point(*a), sketch.frame.point(*b)],
        Some(_) => return Err(NOT_STRAIGHT.into()),
        None => return Err("fold sketch line is unavailable".into()),
    };
    let angle = d
        .angle
        .unwrap_or(std::f64::consts::FRAC_PI_2)
        .min(std::f64::consts::FRAC_PI_2);
    let signed = if d.flip { -angle } else { angle };
    let first = BendMetrics::new(signed, d.radius, &rules)?;
    let second = BendMetrics::new(-signed, d.radius, &rules)?;
    let frame = fold_line_frame(
        chart(&state, d.panel)?,
        ends,
        rules.thickness,
        d.stationary_side,
    )?;
    let tangent = first.offset(d.position)?;
    let found = step(&first, &second, d.offset, d.measure);
    ctx.flange_sizes = Some(jog_sizes(&frame, &first, tangent, &found, d.measure));
    let found = found.map_err(|least| {
        format!(
            "The offset is too small for the step's two bends: the least that fits is {} mm. A \
             smaller angle or bend radius needs less.",
            short(least)
        )
    })?;
    let relief = d.relief.as_ref().unwrap_or(&rules.bend_relief);
    fold_panel(
        ctx,
        &mut state,
        &rules,
        &first,
        d.panel,
        &frame,
        d.position,
        relief,
        FoldSlot::ONLY,
    )?;
    let wall = PanelId {
        feature: ctx.uid,
        slot: 0,
    };
    // The wall's chart keeps the folded panel's coordinates, so the line's
    // frame maps it too.
    let map = frame.to_operation;
    let start = tangent + first.allowance;
    if d.keep_length && found.added.abs() > PLACED {
        lengthen(ctx, &mut state, wall, map, tangent, start, &found)?;
    }
    let end = start + found.wall;
    let patch = chart(&state, wall)?;
    if reach(patch, map)? <= end + second.allowance + PLACED {
        return Err(ENDS_IN_STEP.into());
    }
    let (line, along) = across(patch, map, end)?;
    fold_panel(
        ctx,
        &mut state,
        &rules,
        &second,
        wall,
        &line,
        SheetPosition::Edge,
        relief,
        FoldSlot {
            slot: 1,
            follows: (found.wall <= 0.0).then_some(along),
        },
    )?;
    publish(ctx, state, &rules, None)
}

/// How far the material of `patch` reaches across the line of the
/// operation frame `map`.
fn reach(patch: &SheetPatch, map: Isometry2) -> Result<f64, String> {
    let mut far = f64::NEG_INFINITY;
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        for p in edge.curve.orientation_samples()? {
            far = far.max(map.point(p)[0]);
        }
    }
    Ok(far)
}

/// The frame of a bend line right across the panel `patch` at `u = at` of
/// the operation frame `map`, and how far its axial origin lies along that
/// frame's.
fn across(patch: &SheetPatch, map: Isometry2, at: f64) -> Result<(PortFrame, f64), String> {
    let (frame, parity) = plane(patch)?;
    let (min, max) = extent(patch, map)?;
    let along = min[1];
    let m = [map.x_axis[0], map.y_axis[0]];
    let e = [map.x_axis[1], map.y_axis[1]];
    let start = g2::add(
        g2::scale(m, at - map.origin[0]),
        g2::scale(e, along - map.origin[1]),
    );
    let vector = |p: [f64; 2]| add(scale(frame.x_axis, p[0]), scale(frame.y_axis, p[1]));
    Ok((
        PortFrame {
            origin: frame.point(start),
            m: vector(m),
            e: vector(e),
            n: scale(frame.normal(), parity.sign()),
            to_operation: Isometry2 {
                origin: [map.origin[0] - at, map.origin[1] - along],
                ..map
            },
            width: max[1] - along,
        },
        along,
    ))
}

/// Where the Jog's panel draws its angle (about the first bend's axis at the
/// middle of the line) and its offset (where the second bend ends, from the
/// surface it is measured from), or the least offset where it is too small.
fn jog_sizes(
    frame: &PortFrame,
    first: &BendMetrics,
    tangent: f64,
    found: &Result<Step, f64>,
    measure: JogMeasure,
) -> FlangeSizes {
    let at = |u: f64, v: f64, n: f64| {
        add(
            add(add(frame.origin, scale(frame.m, u)), scale(frame.e, v)),
            scale(frame.n, n),
        )
    };
    let (r, t) = (first.radius, first.thickness);
    let up = first.angle > 0.0;
    let sign = first.angle.signum();
    // The surface on the side the step rises to: the back's at `t`.
    let outer = if up { t } else { 0.0 };
    let from = match measure {
        JogMeasure::Outside | JogMeasure::Inside => outer,
        JogMeasure::Overall => outer - sign * t,
    };
    FlangeSizes {
        angle: Some(SizeRing {
            origin: at(tangent, frame.width / 2.0, if up { r + t } else { -r }),
            axis: frame.e,
            reference: frame.m,
        }),
        offset: found.as_ref().ok().map(|step| SizeArrow {
            origin: at(tangent + step.run, 0.0, from),
            direction: scale(frame.n, sign),
        }),
        least_offset: found.as_ref().err().copied(),
        ..FlangeSizes::default()
    }
}

/// Where the blank is cut to lengthen it: the material up to `stays` stays,
/// that past `moves` goes along by `shift` (chart coordinates); between
/// them, where the blank gets shorter, it is taken away. Across the line of
/// the operation frame `map`.
#[derive(Debug, Clone, Copy)]
struct Cut {
    map: Isometry2,
    stays: f64,
    moves: f64,
    shift: [f64; 2],
}

/// On which side of a [`Cut`] a piece of a boundary lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Stays,
    Gone,
    Moves,
}

impl Cut {
    fn across(&self, p: [f64; 2]) -> f64 {
        self.map.point(p)[0]
    }

    fn part(&self, u: f64) -> Part {
        if u <= self.stays + TOLERANCE {
            Part::Stays
        } else if u > self.moves + TOLERANCE {
            Part::Moves
        } else {
            Part::Gone
        }
    }

    fn placed(&self, p: [f64; 2], part: Part) -> [f64; 2] {
        if part == Part::Moves {
            g2::add(p, self.shift)
        } else {
            p
        }
    }

    /// The edge `edge`, its material on the side `part`.
    fn moved(&self, edge: &MaterialEdge, part: Part) -> MaterialEdge {
        if part != Part::Moves {
            return edge.clone();
        }
        let map = Isometry2 {
            origin: self.shift,
            ..Isometry2::IDENTITY
        };
        let region = MaterialRegion {
            loops: vec![MaterialLoop {
                edges: vec![edge.clone()],
            }],
        };
        mapped_regions(&[region], map)
            .pop()
            .and_then(|mut r| r.loops.pop())
            .and_then(|mut l| l.edges.pop())
            .unwrap_or_else(|| edge.clone())
    }
}

/// A piece of a boundary edge in the lengthened blank, in the direction the
/// loop runs.
#[derive(Debug, Clone)]
struct Piece {
    edge: MaterialEdge,
    /// The parts it starts and ends in: two for a line square to the bend
    /// line, which goes across the gap as one.
    from: Part,
    to: Part,
    start: [f64; 2],
    end: [f64; 2],
}

/// What becomes of a boundary edge.
#[derive(Debug, Clone)]
struct Outcome {
    before: MaterialEdge,
    after: Vec<MaterialEdge>,
    /// It lies whole on this side; None: it crosses the cut.
    whole: Option<Part>,
}

/// A panel's regions cut by a [`Cut`], with what became of each edge.
#[derive(Debug, Clone)]
struct Lengthened {
    regions: Vec<MaterialRegion>,
    outcomes: Vec<Outcome>,
}

/// The parameters at which `edge` crosses the lines `u = stays` and
/// `u = moves` of the cut, between its ends in the direction it runs.
fn crossings(edge: &MaterialEdge, cut: &Cut) -> Result<Vec<f64>, String> {
    let range = edge.curve.range;
    let support = edge.curve.support()?;
    let at = |t: f64| cut.across(support.point(t));
    let straight = matches!(edge.curve.geometry, SegmentGeometry::Line { .. });
    // As `develop::chord` samples a curve.
    let n: u32 = if straight { 1 } else { 256 };
    let parameter = |i: u32| range.first + (range.last - range.first) * f64::from(i) / f64::from(n);
    let mut found = Vec::new();
    for level in [cut.stays, cut.moves] {
        for i in 0..n {
            let (mut a, mut b) = (parameter(i), parameter(i + 1));
            let (ua, ub) = (at(a) - level, at(b) - level);
            if (ua <= TOLERANCE) == (ub <= TOLERANCE) {
                continue;
            }
            // A sample on the line within the tolerance is the crossing.
            if ua.abs() <= TOLERANCE {
                found.push(a);
                continue;
            }
            if ub.abs() <= TOLERANCE {
                found.push(b);
                continue;
            }
            if straight {
                found.push(a + (b - a) * ua / (ua - ub));
                continue;
            }
            let below = ua < 0.0;
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if (at(m) < level) == below {
                    a = m;
                } else {
                    b = m;
                }
            }
            found.push(0.5 * (a + b));
        }
    }
    let sign = (range.last - range.first).signum();
    found.sort_by(|a, b| (sign * a).total_cmp(&(sign * b)));
    found.dedup();
    Ok(found)
}

/// The line `edge`, square to the bend line, as one line across the gap, from
/// the part `from` to the part `to`.
fn straight_across(edge: &MaterialEdge, cut: &Cut, from: Part, to: Part) -> Result<Piece, String> {
    let (first, last) = edge.curve.ends()?;
    let (start, end) = (cut.placed(first, from), cut.placed(last, to));
    Ok(Piece {
        edge: MaterialEdge {
            piece: edge.piece.clone(),
            curve: BoundedCurve2::from_geometry(SegmentGeometry::Line { start, end })?,
        },
        from,
        to,
        start,
        end,
    })
}

/// The edge `edge` across the gap as one line, where it is square to the
/// bend line, starts on the cut and goes on past it, and the outline beside
/// it there stays (`before` and `after`, the parts its neighbours lie in at
/// its first and its last end). So does each side of the panel where the
/// blank is cut at the first bend's end: it keeps its curve wherever in the
/// step the cut lies, and with it the wall and the bends their faces' names.
fn from_the_cut(
    edge: &MaterialEdge,
    cut: &Cut,
    before: Option<Part>,
    after: Option<Part>,
) -> Result<Option<Piece>, String> {
    if !matches!(edge.curve.geometry, SegmentGeometry::Line { .. }) {
        return Ok(None);
    }
    let (first, last) = edge.curve.ends()?;
    let (a, b) = (cut.map.point(first), cut.map.point(last));
    if (a[1] - b[1]).abs() > TOLERANCE {
        return Ok(None);
    }
    let on = |u: f64| (u - cut.stays).abs() <= TOLERANCE;
    if on(a[0]) && cut.part(b[0]) == Part::Moves && before == Some(Part::Stays) {
        return straight_across(edge, cut, Part::Stays, Part::Moves).map(Some);
    }
    if on(b[0]) && cut.part(a[0]) == Part::Moves && after == Some(Part::Stays) {
        return straight_across(edge, cut, Part::Moves, Part::Stays).map(Some);
    }
    Ok(None)
}

/// The pieces of the edge `edge` in the lengthened blank, those in the part
/// that goes away left out, and whether such a piece was.
fn pieces(edge: &MaterialEdge, cut: &Cut) -> Result<(Vec<Piece>, bool), String> {
    // A closed spline has no support to divide: whole, when it lies on one
    // side.
    if let SegmentGeometry::BSpline { periodic: true, .. } = &edge.curve.geometry {
        let samples = edge.curve.orientation_samples()?;
        let part = cut.part(cut.across(samples[0]));
        if part == Part::Gone || samples.iter().any(|p| cut.part(cut.across(*p)) != part) {
            return Err(CLOSED_SPLINE.into());
        }
        let start = cut.placed(samples[0], part);
        return Ok((
            vec![Piece {
                edge: cut.moved(edge, part),
                from: part,
                to: part,
                start,
                end: start,
            }],
            false,
        ));
    }
    let range = edge.curve.range;
    let mut stops = vec![range.first];
    stops.extend(crossings(edge, cut)?);
    stops.push(range.last);
    let mut out: Vec<(Part, f64, f64)> = Vec::new();
    for pair in stops.windows(2) {
        if (pair[1] - pair[0]).abs() <= 1e-12 * (range.last - range.first).abs() {
            continue;
        }
        let part = cut.part(cut.across(edge.curve.point(0.5 * (pair[0] + pair[1]))?));
        match out.last_mut() {
            Some(last) if last.0 == part => last.2 = pair[1],
            _ => out.push((part, pair[0], pair[1])),
        }
    }
    let gone = out.iter().any(|(part, _, _)| *part == Part::Gone);
    let (first, last) = edge.curve.ends()?;
    // A line square to the bend line goes across the gap as one.
    if let (Some(a), Some(b)) = (out.first(), out.last())
        && matches!(edge.curve.geometry, SegmentGeometry::Line { .. })
        && a.0 != b.0
        && a.0 != Part::Gone
        && b.0 != Part::Gone
        && (cut.map.point(first)[1] - cut.map.point(last)[1]).abs() <= TOLERANCE
    {
        return Ok((vec![straight_across(edge, cut, a.0, b.0)?], false));
    }
    // A circle or an ellipse cut open: its first and last piece are one.
    let closed = matches!(
        edge.curve.geometry,
        SegmentGeometry::Circle { .. } | SegmentGeometry::Ellipse { .. }
    ) && ((range.last - range.first).abs() - std::f64::consts::TAU).abs() < 1e-10;
    if closed && out.len() > 1 && out[0].0 == out[out.len() - 1].0 {
        let head = out.remove(0);
        if let Some(tail) = out.last_mut() {
            tail.2 += head.2 - head.1;
        }
    }
    let mut made = Vec::new();
    for (part, a, b) in out {
        if part == Part::Gone {
            continue;
        }
        let whole = MaterialEdge {
            piece: edge.piece.clone(),
            curve: BoundedCurve2 {
                geometry: edge.curve.geometry.clone(),
                range: ParamSpan { first: a, last: b },
            },
        };
        let (start, end) = whole.curve.ends()?;
        made.push(Piece {
            edge: cut.moved(&whole, part),
            from: part,
            to: part,
            start: cut.placed(start, part),
            end: cut.placed(end, part),
        });
    }
    Ok((made, gone))
}

/// The regions `regions` of a panel cut by `cut`: what lies past it moved
/// along, every boundary that crosses it closed straight across the gap by
/// curves numbered from `slot` in their order along the bend line (the
/// feature's generated curves). None where the part that goes away holds
/// more than edges that run right across it (a corner, a hole). A line
/// square to the bend line goes across the gap as one, also where it starts
/// on the cut ([`from_the_cut`]).
///
/// An edge the cut divides keeps its piece past the cut, on the moved part,
/// whose faces later features name; the pieces before it take the next free
/// numbers of its curve.
fn cut_open(
    regions: &[MaterialRegion],
    cut: &Cut,
    feature: FeatureUid,
    slot: u32,
) -> Result<Option<Lengthened>, String> {
    let mut taken: Vec<CurvePieceRef> = regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .map(|e| e.piece.clone())
        .collect();
    let mut fresh = |curve: &SheetCurveId| {
        let piece = taken
            .iter()
            .filter(|p| &p.curve == curve)
            .map(|p| p.piece + 1)
            .max()
            .unwrap_or(0);
        let made = CurvePieceRef {
            curve: curve.clone(),
            piece,
        };
        taken.push(made.clone());
        made
    };
    let mut outcomes = Vec::new();
    let mut made = Vec::new();
    // The curves across the gap: where each lies along the bend line, and
    // its region, loop and edge.
    let mut across: Vec<(f64, [usize; 3])> = Vec::new();
    for (r, region) in regions.iter().enumerate() {
        let mut loops = Vec::new();
        for (l, boundary) in region.loops.iter().enumerate() {
            // Each piece, and whether one that went away came before it.
            let mut placed: Vec<(Piece, bool)> = Vec::new();
            let mut divided = boundary
                .edges
                .iter()
                .map(|edge| pieces(edge, cut))
                .collect::<Result<Vec<_>, String>>()?;
            let n = divided.len();
            for (i, edge) in boundary.edges.iter().enumerate() {
                let before = divided[(i + n - 1) % n].0.last().map(|p| p.to);
                let after = divided[(i + 1) % n].0.first().map(|p| p.from);
                if let Some(whole) = from_the_cut(edge, cut, before, after)? {
                    divided[i] = (vec![whole], false);
                }
            }
            for (edge, (mut found, gone)) in boundary.edges.iter().zip(divided) {
                let crosses = gone || found.len() > 1 || found.iter().any(|p| p.from != p.to);
                let mut kept = false;
                if found.len() > 1 {
                    for piece in &mut found {
                        if piece.from == Part::Moves && !kept {
                            kept = true;
                        } else {
                            piece.edge.piece = fresh(&edge.piece.curve);
                        }
                    }
                }
                outcomes.push(Outcome {
                    before: edge.clone(),
                    after: found.iter().map(|p| p.edge.clone()).collect(),
                    whole: if crosses {
                        None
                    } else {
                        found.first().map(|p| p.from)
                    },
                });
                if gone && found.len() != 2 {
                    // It ends or turns back in the part that goes away.
                    return Ok(None);
                }
                for (i, piece) in found.into_iter().enumerate() {
                    placed.push((piece, gone && i == 1));
                }
            }
            let count = placed.len();
            let mut run = Vec::new();
            for (i, (piece, _)) in placed.iter().enumerate() {
                run.push(piece.edge.clone());
                let (next, lost) = &placed[(i + 1) % count];
                if piece.to == next.from {
                    if *lost {
                        return Ok(None);
                    }
                    continue;
                }
                across.push((cut.map.point(piece.end)[1], [r, l, run.len()]));
                run.push(MaterialEdge {
                    piece: generated(feature, slot),
                    curve: BoundedCurve2::from_geometry(SegmentGeometry::Line {
                        start: piece.end,
                        end: next.start,
                    })?,
                });
            }
            loops.push(MaterialLoop { edges: run });
        }
        made.push(MaterialRegion { loops });
    }
    across.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (i, (_, [r, l, e])) in (0_u32..).zip(across) {
        made[r].loops[l].edges[e].piece = generated(feature, slot + i);
    }
    Ok(Some(Lengthened {
        regions: made,
        outcomes,
    }))
}

/// The first number of the curves across the gap ([`cut_open`]), past those
/// of the two bends.
const ACROSS: u32 = 200;

/// Where the blank may be cut to lengthen it by `step.added`: across the
/// middle of the step, at the first bend's end `start` at the nearest; where
/// it gets shorter, places about the middle whose stretch that goes away
/// (twice the difference, half of it closed again) lies between the first
/// bend and the moved part.
fn cuts(map: Isometry2, tangent: f64, start: f64, step: &Step) -> Vec<Cut> {
    let shift = g2::scale([map.x_axis[0], map.y_axis[0]], step.added);
    if step.added > 0.0 {
        let at = (tangent + step.run / 2.0).max(start);
        return vec![Cut {
            map,
            stays: at,
            moves: at,
            shift,
        }];
    }
    let gone = -2.0 * step.added;
    let room = (tangent + step.run - gone - start).max(0.0);
    [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.1, 0.9]
        .into_iter()
        .map(|share| {
            let stays = start + share * room;
            Cut {
                map,
                stays,
                moves: stays + gone,
                shift,
            }
        })
        .collect()
}

/// Lengthens the panel `panel` past the first bend by what the step takes
/// more of the blank than it spans, so that the moved part keeps its place
/// along the fixed face: the material, the bends and walls on it, its beads
/// and its punched forms past the cut go along.
fn lengthen<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &mut SheetState,
    panel: PanelId,
    map: Isometry2,
    tangent: f64,
    start: f64,
    step: &Step,
) -> Result<(), String> {
    let domain = SheetDomainRef::Panel(panel);
    let patch = chart(state, panel)?.clone();
    let mut found = None;
    for cut in cuts(map, tangent, start, step) {
        if let Some(open) = cut_open(&patch.regions, &cut, ctx.uid, ACROSS)? {
            found = Some((cut, open));
            break;
        }
    }
    let (cut, open) = found.ok_or(NO_PLACE)?;
    // Seams past the cut, on a panel of their own while the graph is
    // walked: what they join moves along.
    let aside = PanelId {
        feature: ctx.uid,
        slot: u32::MAX,
    };
    let mut neighbours = Vec::new();
    for port in &mut state.joins {
        let (own, other) = if port.first.boundary.domain == domain {
            (&mut port.first, &port.second)
        } else if port.second.boundary.domain == domain {
            (&mut port.second, &port.first)
        } else {
            continue;
        };
        let (lo, hi) = (
            own.span.first.min(own.span.last),
            own.span.first.max(own.span.last),
        );
        let outcome = open.outcomes.iter().find(|o| {
            let range = o.before.curve.range;
            o.before.piece == own.boundary.piece
                && lo >= range.first.min(range.last) - 1e-9
                && hi <= range.first.max(range.last) + 1e-9
        });
        match outcome.map(|o| o.whole) {
            Some(Some(Part::Moves)) => {
                own.boundary.domain = SheetDomainRef::Panel(aside);
                neighbours.push(other.boundary.domain);
            }
            Some(Some(_)) => {}
            // The Fold's refusal: the second bend would cross it too.
            _ => return Err("fold strip crosses an existing tangent port".into()),
        }
    }
    let mut moved = BTreeSet::new();
    for neighbour in neighbours {
        moved.extend(
            branch(state, neighbour, domain, false)
                .map_err(|path| second_path_refusal(ctx, Bending::Fold, &path))?,
        );
    }
    let (frame, _) = plane(&patch)?;
    let offset = add(
        scale(frame.x_axis, cut.shift[0]),
        scale(frame.y_axis, cut.shift[1]),
    );
    move_branch(state, &moved, &Transform::translation(offset));
    for port in &mut state.joins {
        for side in [&mut port.first, &mut port.second] {
            if side.boundary.domain == SheetDomainRef::Panel(aside) {
                side.boundary.domain = domain;
            }
        }
    }
    move_overlays(state, panel, aside, &cut)?;
    follow_lineage(&mut state.lineage, domain, &open.outcomes);
    if let Some(chart) = state.charts.iter_mut().find(|p| p.domain == domain) {
        chart.regions = open.regions;
    }
    Ok(())
}

/// The beads and punched forms of `panel` past the cut go along with its
/// material; one across it is refused as one across a Fold's bend is.
fn move_overlays(
    state: &mut SheetState,
    panel: PanelId,
    aside: PanelId,
    cut: &Cut,
) -> Result<(), String> {
    let everywhere = [f64::NEG_INFINITY, f64::INFINITY];
    super::bead::folded_beads(
        state, panel, aside, cut.map, cut.stays, cut.moves, everywhere,
    )?;
    super::punch::folded_punches(
        state, panel, aside, cut.map, cut.stays, cut.moves, everywhere,
    )?;
    for overlay in &mut state.overlays {
        match &mut overlay.kind {
            SheetOverlayKind::Bead(b) if b.panel == aside => {
                b.panel = panel;
                for element in b.chains.iter_mut().flat_map(|c| &mut c.elements) {
                    match element {
                        crate::sheet::bead::BeadElement::Line { start, end } => {
                            *start = g2::add(*start, cut.shift);
                            *end = g2::add(*end, cut.shift);
                        }
                        crate::sheet::bead::BeadElement::Arc { center, .. } => {
                            *center = g2::add(*center, cut.shift);
                        }
                    }
                }
            }
            SheetOverlayKind::Punch(p) if p.panel == aside => {
                p.panel = panel;
                for point in &mut p.points {
                    *point = g2::add(*point, cut.shift);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The lineage records of a lengthened panel's edges follow their curves:
/// an edge's record applies to each of its pieces, which also answer to the
/// piece they come from.
fn follow_lineage(lineage: &mut Vec<CurveLineage>, domain: SheetDomainRef, outcomes: &[Outcome]) {
    let mut gone = BTreeSet::new();
    let mut made = Vec::new();
    for outcome in outcomes {
        if outcome.after.len() == 1 && outcome.after[0] == outcome.before {
            continue;
        }
        let records: Vec<usize> = lineage
            .iter()
            .enumerate()
            .filter(|(_, record)| record.applies_to(domain, &outcome.before))
            .map(|(i, _)| i)
            .collect();
        for after in &outcome.after {
            let boundary = BoundaryPieceRef {
                domain,
                piece: after.piece.clone(),
            };
            let generation = CurveLineage::generation(&after.curve);
            let mut follow = |aliases: &[CurvePieceRef], sources: &[SourceSpan]| {
                let mut aliases = aliases.to_vec();
                aliases.extend([outcome.before.piece.clone(), after.piece.clone()]);
                canonical_aliases(&mut aliases);
                made.push(CurveLineage {
                    boundary: boundary.clone(),
                    curve_generation: generation.clone(),
                    aliases,
                    sources: sources.to_vec(),
                });
            };
            for &i in &records {
                follow(&lineage[i].aliases, &lineage[i].sources);
            }
            if records.is_empty() && after.piece != outcome.before.piece {
                follow(&[], &[]);
            }
        }
        gone.extend(records);
    }
    let mut at = 0;
    lineage.retain(|_| {
        at += 1;
        !gone.contains(&(at - 1))
    });
    lineage.extend(made);
}

#[cfg(test)]
#[path = "jog_tests.rs"]
mod tests;
