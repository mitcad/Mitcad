// SPDX-License-Identifier: MIT
//! Extend of a double bend (mitcad#3266): when the two boundaries a double
//! bend joins cover different spans along the bend, the face that falls
//! short at an end of the span is extended there in its own plane, so that
//! both bends run over the whole span. The new side at that end starts on
//! the boundary's line at the span's end and runs into the face either
//! parallel to the other face's side at that end (`aligned`) or at right
//! angles to the boundary (`perpendicular`), as deep as the face's own side
//! at the end of its boundary reaches back; where the new side meets that
//! side sooner, the extension ends there. The extension is united with the
//! face's chart through the sheet's thickness, as Extend's strip is
//! (`extend.rs`), so it is material of the same sheet and Flat Pattern
//! develops it; the boundary pieces then on the bend line are joined into
//! one edge, the feature's generated curve `slot + 8`, which the bend's
//! seam takes as one port. The fixed face is extended before the bends are
//! built (slots 60 to 68), the face that is cut back after its cut, at its
//! new boundary (slots 70 to 78). Each extension's outline is the
//! feature's generated curves `slot` (the first end) and `slot + 4` (the
//! second). Refusals are in words: edges that do not lie side by side, a
//! curved side or one where a bend starts, a face that goes on along the
//! bend line, an extension that would run into other material.

use super::bends::{PLACED, PortFrame, boundary_loop, is_joined};
use super::*;
use crate::features::sheet_folded::DoubleBendExtend;
use crate::sketch::geometry as g2;
use mitcad_vec3::{add, dot, scale, sub};

const DIFFERENT: &str = "The two edges of the double bend cover different lengths along the \
                         bend. Choose Extend Aligned or Perpendicular to extend the shorter face \
                         to the longer edge.";
const APART: &str = "The two edges of the double bend do not lie side by side along the bend, so \
                     neither face can be extended to meet the other.";
const CURVED_SIDE: &str = "A face the double bend extends needs a straight side at the end of its \
                           edge, and its side there is curved.";
const JOINED_SIDE: &str = "A face the double bend extends has a bend on its side at the end of \
                           its edge, so it cannot be extended there.";
const GOES_ON: &str = "A face the double bend extends goes on along the bend line past the end of \
                       its edge, so it cannot be extended there; pick the whole edge.";
const ALIGN_CURVED: &str = "Extend Aligned follows the side of the longer face, and that side is \
                            curved at this end; choose Perpendicular.";
const ALIGN_ALONG: &str = "Extend Aligned follows the side of the longer face, and that side does \
                           not run away from the bend at this end; choose Perpendicular.";
const RUNS_INTO: &str = "The extended face would run into other material of the sheet.";
const NOT_JOINED: &str = "The material the double bend adds does not join its face.";
const NOT_ONE_LINE: &str = "The extended face's edge along the bend is not one straight line.";

/// Which face falls short at an end of a double bend's span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Short {
    Neither,
    Fixed,
    Cut,
}

/// Which face falls short at the lower and at the upper end of the span:
/// the fixed boundary covers `0..width` along the bend, the cut one
/// `lo..hi` (the fixed boundary's axial terms). Edges that do not overlap
/// along the bend are refused.
pub(super) fn shortfalls(width: f64, (lo, hi): (f64, f64)) -> Result<[Short; 2], String> {
    if hi.min(width) - lo.max(0.0) <= PLACED {
        return Err(APART.into());
    }
    let lower = if lo < -PLACED {
        Short::Fixed
    } else if lo > PLACED {
        Short::Cut
    } else {
        Short::Neither
    };
    let upper = if hi > width + PLACED {
        Short::Fixed
    } else if hi < width - PLACED {
        Short::Cut
    } else {
        Short::Neither
    };
    Ok([lower, upper])
}

/// A double bend's Extend: the span's two ends, points of the fixed
/// boundary's line, and for each the direction (unit, in the panels'
/// plane, from the bend line into the face extended there) of the new
/// side, none at right angles to the face's boundary (Perpendicular).
pub(super) struct Plan {
    ends: [[f64; 3]; 2],
    aligned: [Option<[f64; 3]>; 2],
}

/// The Extend of a double bend between the fixed boundary `fixed` and the
/// cut one `cut` (each its sheet, its reference and its port frame), or
/// none where both cover the same span (the double bend as before). Spans
/// that differ without `how` are refused in words.
pub(super) fn plan(
    how: Option<DoubleBendExtend>,
    fixed: (&SheetState, &BoundaryRef, &PortFrame),
    cut: (&SheetState, &BoundaryRef, &PortFrame),
) -> Result<Option<Plan>, String> {
    let (f, c) = (fixed.2, cut.2);
    let a0 = dot(sub(c.origin, f.origin), f.e);
    let a1 = a0 + c.width * dot(c.e, f.e);
    let (lo, hi) = (a0.min(a1), a0.max(a1));
    let short = shortfalls(f.width, (lo, hi))?;
    if short == [Short::Neither; 2] {
        return Ok(None);
    }
    let Some(how) = how else {
        return Err(DIFFERENT.into());
    };
    let ends = [lo.min(0.0), hi.max(f.width)].map(|y| add(f.origin, scale(f.e, y)));
    let mut aligned = [None, None];
    if how == DoubleBendExtend::Aligned {
        for ((short, end), given) in short.into_iter().zip(ends).zip(&mut aligned) {
            // The face that reaches the end gives the side to follow.
            let (state, reference, frame) = match short {
                Short::Neither => continue,
                Short::Fixed => cut,
                Short::Cut => fixed,
            };
            *given = Some(scale(side_direction(state, reference, frame, end)?, -1.0));
        }
    }
    Ok(Some(Plan { ends, aligned }))
}

/// The side of a boundary's panel at one end of the boundary: its far end
/// (operation coordinates of the boundary's port frame), whether it is
/// straight and whether a bend or another domain is joined to it.
struct EndSide {
    far: [f64; 2],
    straight: bool,
    joined: bool,
}

/// The side of `reference`'s panel that leaves the boundary's end at
/// `0` (`upper` false) or at `frame.width` along it.
fn end_side(
    state: &SheetState,
    reference: &BoundaryRef,
    frame: &PortFrame,
    upper: bool,
) -> Result<EndSide, String> {
    let (edges, at) = boundary_loop(state, reference)?;
    let domain = SheetDomainRef::Panel(reference.panel);
    let map = frame.to_operation;
    let end = [0.0, if upper { frame.width } else { 0.0 }];
    let near = |p: [f64; 2]| g2::dist(p, end) <= 1e3 * TOLERANCE;
    let n = edges.len();
    for step in [1, n - 1] {
        let edge = &edges[(at + step) % n];
        let (a, b) = edge.curve.ends()?;
        let (a, b) = (map.point(a), map.point(b));
        let far = if near(a) {
            b
        } else if near(b) {
            a
        } else {
            continue;
        };
        return Ok(EndSide {
            far,
            straight: matches!(edge.curve.geometry, SegmentGeometry::Line { .. }),
            joined: is_joined(state, domain, edge),
        });
    }
    Err(NOT_ONE_LINE.into())
}

/// The direction (world, unit) in which the side of `reference`'s panel
/// at the boundary's end nearest the point `at` runs into the panel, for
/// Extend Aligned.
fn side_direction(
    state: &SheetState,
    reference: &BoundaryRef,
    frame: &PortFrame,
    at: [f64; 3],
) -> Result<[f64; 3], String> {
    let y = dot(sub(at, frame.origin), frame.e);
    let upper = (y - frame.width).abs() < y.abs();
    let side = end_side(state, reference, frame, upper)?;
    if !side.straight {
        return Err(ALIGN_CURVED.into());
    }
    let end = [0.0, if upper { frame.width } else { 0.0 }];
    let d = g2::sub(side.far, end);
    if g2::norm(d) <= TOLERANCE {
        return Err(ALIGN_ALONG.into());
    }
    let d = g2::unit(d);
    // (Almost along the bend line, the new side would run on without end.)
    if d[0] > -1e-3 {
        return Err(ALIGN_ALONG.into());
    }
    Ok(add(scale(frame.m, d[0]), scale(frame.e, d[1])))
}

/// The outline of an extension at one end of a boundary, in the operation
/// coordinates of its port frame (`x` outward across the boundary, which
/// lies on `x = 0`; the panel's material at `x < 0`): from the span's end
/// `a` to the boundary's end `b`, along the panel's side from `b` towards
/// its far end `s`, and back to `a` along the new side, which leaves `a`
/// in the direction `dir`. Where the new side meets the panel's side, the
/// outline ends there (a triangle); otherwise it runs to `s`'s depth and
/// across to the new side (`x = s[0]`).
pub(super) fn end_outline(
    a: [f64; 2],
    b: [f64; 2],
    s: [f64; 2],
    dir: [f64; 2],
) -> Result<Vec<[f64; 2]>, String> {
    if s[0] >= -1e3 * TOLERANCE {
        return Err(GOES_ON.into());
    }
    if dir[0] >= -1e-9 {
        return Err(ALIGN_ALONG.into());
    }
    let sb = g2::sub(s, b);
    let ba = g2::sub(b, a);
    let det = g2::cross(dir, sb);
    if det.abs() > 1e-12 {
        // a + t dir = b + u (s - b)
        let t = g2::cross(ba, sb) / det;
        let u = g2::cross(ba, dir) / det;
        if t > TOLERANCE && u > TOLERANCE {
            if u < 1.0 - 1e-9 {
                return Ok(vec![a, b, g2::add(b, g2::scale(sb, u))]);
            }
            if u <= 1.0 + 1e-9 {
                return Ok(vec![a, b, s]);
            }
        }
    }
    let t = (s[0] - a[0]) / dir[0];
    Ok(vec![a, b, s, g2::add(a, g2::scale(dir, t))])
}

/// The area of a closed polygon, either way round.
fn area(points: &[[f64; 2]]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(p, q)| g2::cross(*p, *q))
        .sum::<f64>()
        .abs()
        / 2.0
}

/// Extends the panel of `reference` (in `state`, a sheet of `body`) at
/// the ends of `plan`'s span its boundary falls short of, and joins its
/// boundary pieces on the bend line into one, the generated curve
/// `slot + 8`: the reference of the joined boundary, or none where the
/// panel reaches both ends already.
#[allow(clippy::too_many_arguments)]
pub(super) fn extend_panel<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    body: crate::ids::BodyUid,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    reference: &BoundaryRef,
    frame: &PortFrame,
    plan: &Plan,
    slot: u32,
) -> Result<Option<BoundaryRef>, String> {
    let width = frame.width;
    let mut span = (0.0, width);
    let mut outlines = Vec::new();
    for (end, aligned) in plan.ends.iter().zip(plan.aligned) {
        let y = dot(sub(*end, frame.origin), frame.e);
        let upper = if y < -PLACED {
            false
        } else if y > width + PLACED {
            true
        } else {
            continue;
        };
        let side = end_side(state, reference, frame, upper)?;
        if !side.straight {
            return Err(CURVED_SIDE.into());
        }
        if side.joined {
            return Err(JOINED_SIDE.into());
        }
        let world = aligned.unwrap_or_else(|| scale(frame.m, -1.0));
        let dir = g2::unit([dot(world, frame.m), dot(world, frame.e)]);
        let b = [0.0, if upper { width } else { 0.0 }];
        outlines.push(end_outline([0.0, y], b, side.far, dir)?);
        if upper {
            span.1 = y;
        } else {
            span.0 = y;
        }
    }
    if outlines.is_empty() {
        return Ok(None);
    }
    let panel = reference.panel;
    let domain = SheetDomainRef::Panel(panel);
    let patch = chart(state, panel)?.clone();
    let to_chart = super::develop::inverse(frame.to_operation);
    let mut strips = Vec::new();
    for (i, outline) in outlines.iter().enumerate() {
        let points: Vec<[f64; 2]> = outline.iter().map(|p| to_chart.point(*p)).collect();
        let mut strip = polygon(ctx.uid, slot + 4 * i as u32, &points)?;
        super::develop::orient(&mut strip)?;
        let volume = area(outline) * rules.thickness;
        if super::extend::runs_into(ctx, body, rules, &patch, &strip, volume)? {
            return Err(RUNS_INTO.into());
        }
        strips.push(strip);
    }
    let count = patch.regions.len();
    trim_with_lineage(
        ctx,
        state,
        &[domain],
        SheetTrimOperation::Union,
        &strips,
        &[Isometry2::IDENTITY],
        Some(domain),
    )?;
    if chart(state, panel)?.regions.len() > count {
        return Err(NOT_JOINED.into());
    }
    let piece = generated(ctx.uid, slot + 8);
    join_line(state, domain, frame.to_operation, span, piece.clone())?;
    Ok(Some(BoundaryRef {
        panel,
        curve: piece.curve,
        piece: Some(piece.piece),
        range: None,
        at: None,
    }))
}

/// Joins the straight boundary pieces of `domain`'s chart on the line
/// `x = 0` of `to_operation` between `y = lo` and `y = hi` (consecutive
/// edges of one loop that together run from one end to the other) into one
/// edge of the piece `piece`, whose lineage keeps the pieces it replaces as
/// aliases.
fn join_line(
    state: &mut SheetState,
    domain: SheetDomainRef,
    to_operation: Isometry2,
    (lo, hi): (f64, f64),
    piece: CurvePieceRef,
) -> Result<(), String> {
    let near = 1e3 * TOLERANCE;
    let on_line = |e: &MaterialEdge| -> bool {
        if !matches!(e.curve.geometry, SegmentGeometry::Line { .. }) {
            return false;
        }
        let Ok((a, b)) = e.curve.ends() else {
            return false;
        };
        let (a, b) = (to_operation.point(a), to_operation.point(b));
        a[0].abs() <= near
            && b[0].abs() <= near
            && a[1].min(b[1]) >= lo - near
            && a[1].max(b[1]) <= hi + near
    };
    let patch = state
        .charts
        .iter()
        .find(|p| p.domain == domain)
        .ok_or("the extended face's material domain is unavailable")?;
    let mut found = None;
    for (r, region) in patch.regions.iter().enumerate() {
        for (l, lp) in region.loops.iter().enumerate() {
            let members: Vec<usize> = (0..lp.edges.len())
                .filter(|&i| on_line(&lp.edges[i]))
                .collect();
            if members.is_empty() {
                continue;
            }
            if found.is_some() {
                return Err(NOT_ONE_LINE.into());
            }
            found = Some((r, l, members));
        }
    }
    let (r, l, members) = found.ok_or(NOT_ONE_LINE)?;
    let edges = &patch.regions[r].loops[l].edges;
    let n = edges.len();
    let k = members.len();
    let first = members
        .iter()
        .copied()
        .find(|&i| !members.contains(&((i + n - 1) % n)))
        .ok_or(NOT_ONE_LINE)?;
    if (0..k).any(|j| !members.contains(&((first + j) % n))) {
        return Err(NOT_ONE_LINE.into());
    }
    let start = edges[first].curve.ends()?.0;
    let end = edges[(first + k - 1) % n].curve.ends()?.1;
    let (ys, ye) = (to_operation.point(start)[1], to_operation.point(end)[1]);
    if (ys.min(ye) - lo).abs() > near || (ys.max(ye) - hi).abs() > near {
        return Err(NOT_ONE_LINE.into());
    }
    let mut aliases = vec![piece.clone()];
    for j in 0..k {
        let edge = &edges[(first + j) % n];
        aliases.push(edge.piece.clone());
        for record in state.lineage.iter().filter(|x| x.applies_to(domain, edge)) {
            aliases.extend(record.aliases.iter().cloned());
        }
    }
    canonical_aliases(&mut aliases);
    let joined = MaterialEdge {
        piece: piece.clone(),
        curve: BoundedCurve2 {
            geometry: SegmentGeometry::Line { start, end },
            range: ParamSpan {
                first: 0.0,
                last: 1.0,
            },
        },
    };
    let record = CurveLineage {
        boundary: BoundaryPieceRef { domain, piece },
        curve_generation: CurveLineage::generation(&joined.curve),
        aliases,
        sources: Vec::new(),
    };
    let lp = &mut state
        .charts
        .iter_mut()
        .find(|p| p.domain == domain)
        .expect("found above")
        .regions[r]
        .loops[l];
    let mut edges = std::mem::take(&mut lp.edges);
    // (A run over the loop's start: the loop starts with it.)
    let at = if first + k > n {
        edges.rotate_left(first);
        0
    } else {
        first
    };
    let rest = edges.split_off(at + k);
    edges.truncate(at);
    edges.push(joined);
    edges.extend(rest);
    lp.edges = edges;
    state.lineage.push(record);
    Ok(())
}

#[cfg(test)]
#[path = "double_extend_tests.rs"]
mod tests;
