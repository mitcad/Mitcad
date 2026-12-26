// SPDX-License-Identifier: MIT
//! Ordered contour corners are trimmed through the material thickness.
//!
//! A corner beside a bend (mitcad#1765: a side of a wall or a face that
//! meets the bend's tangent line at another angle than 90 degrees) is a
//! corner of the developed outline: the bend is opened into the panel's
//! plane, the corner is the one between the panel's free side and the
//! bend's side there, and the round or bevel is cut from every chart in
//! that plane as Sheet Cut cuts; then the bend folds again. The bend's
//! side is trimmed with the panel's, and the flat pattern has the rounded
//! outline.
//!
//! A corner at the end of a bend whose panel side runs on along the bend
//! line past the bend's end (mitcad#5653: a flange over part of an edge,
//! the side of the face beyond it in line with the bend line, a Tear's slit
//! between them) is an inside corner of the developed outline, between that
//! side and the bend's side. Its round or bevel adds material to the bend
//! beyond its end, within its developed width: the face's side along the
//! stretch the round takes is made one boundary (the slit there closed),
//! the material is added to the bend's chart with the bend developed, and
//! the bend is joined to the face along that stretch, as a Sheet Cut
//! across the bend leaves a rounded notch's corner. The slit's corners are
//! that corner.

use super::cut::developed_cut;
use super::develop::{planar_map, reconfigure};
use super::*;
use crate::features::sheet_folded::{SheetCorner, SheetCornerChamferDef, SheetCornerRoundDef};
use crate::sketch::geometry::{add, cross, dist, dot, norm, scale, sub, unit};
use std::collections::BTreeMap;

/// How a corner is trimmed: a round of a radius, a bevel of two distances
/// (along the incoming and along the outgoing boundary), or a bevel of a
/// distance along the incoming boundary and its angle from that boundary
/// (mitcad#3125).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CornerSize {
    Round(f64),
    Chamfer([f64; 2]),
    ChamferAngle(f64, f64),
}

/// The distance along the outgoing boundary of a bevel `first` along the
/// incoming one at `angle` from it, at a corner whose two boundaries leave
/// it `beta` apart (radians; mitcad#3125): by the law of sines in the
/// triangle the bevel cuts off, `first sin(angle) / sin(angle + beta)`.
pub(crate) fn chamfer_second(first: f64, angle: f64, beta: f64) -> Result<f64, String> {
    if !angle.is_finite() || angle <= 1e-9 {
        return Err("A corner chamfer's angle must be more than 0 degrees.".into());
    }
    if std::f64::consts::PI - angle - beta <= 1e-9 {
        return Err(
            "The chamfer's angle is too large for this corner: with the corner's own angle it \
             must stay under 180 degrees."
                .into(),
        );
    }
    Ok(first * angle.sin() / (angle + beta).sin())
}

pub(crate) fn corner_round<K: Kernel>(
    d: &SheetCornerRoundDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    if !d.radius.is_finite() || d.radius <= TOLERANCE {
        return Err("sheet corner radius must be positive".into());
    }
    let size = CornerSize::Round(d.radius);
    let name = ctx.feature_name(ctx.uid);
    // A lofted flange's or a contour roll's corners (mitcad#5792).
    if let Some(output) = developed_body_corners(ctx, d.body, &d.corners, size)
        .map_err(|reason| corner_refusal(&name, size, &reason))?
    {
        return Ok(output);
    }
    let (mut state, rules) = read(ctx, d.body)?;
    let corners = slots(&d.corners, &d.corner_slots, size);
    apply_all(ctx, &mut state, rules.thickness, corners)
        .map_err(|reason| corner_refusal(&name, size, &reason))?;
    publish(ctx, state, &rules, None)
}

pub(crate) fn corner_chamfer<K: Kernel>(
    d: &SheetCornerChamferDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let first = d.distances.first;
    let size = match (d.distances.second, d.distances.angle) {
        (Some(second), None) => CornerSize::Chamfer([first, second]),
        // A distance and an angle (mitcad#3125).
        (None, Some(angle)) => CornerSize::ChamferAngle(first, angle),
        _ => {
            return Err(
                "A corner chamfer takes a second distance or an angle, one of the two.".into(),
            );
        }
    };
    let distances = match size {
        CornerSize::Chamfer(both) => both.to_vec(),
        _ => vec![first],
    };
    if distances.iter().any(|v| !v.is_finite() || *v <= TOLERANCE) {
        return Err("sheet corner distances must be positive".into());
    }
    let name = ctx.feature_name(ctx.uid);
    // A lofted flange's or a contour roll's corners (mitcad#5792).
    if let Some(output) = developed_body_corners(ctx, d.body, &d.corners, size)
        .map_err(|reason| corner_refusal(&name, size, &reason))?
    {
        return Ok(output);
    }
    let (mut state, rules) = read(ctx, d.body)?;
    let corners = slots(&d.corners, &d.corner_slots, size);
    apply_all(ctx, &mut state, rules.thickness, corners)
        .map_err(|reason| corner_refusal(&name, size, &reason))?;
    publish(ctx, state, &rules, None)
}

/// Corner Round and Corner Chamfer trim a sheet's blank and build its body
/// from it again; a Lofted Flange's and a Contour Roll's bodies are their
/// features' own, which their blanks follow (mitcad#5373). On them
/// (mitcad#5792) each corner is trimmed on the body instead: its edge
/// through the thickness rounded or bevelled square to the facet or flat
/// region it lies on, and the sheet re-derived from the result
/// (`lofted_cut.rs`, `trimmed_corners`). A roll joined to a sheet's edge
/// too: its sheet's corners on the roll and on the sheet's flat faces; so
/// are a sheet's with a formed Swept Flange (mitcad#6670).
/// None for any other sheet.
fn developed_body_corners<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    corners: &[SheetCorner],
    size: CornerSize,
) -> Result<Option<FeatureOutput<K::Shape>>, String> {
    let Ok(state) = ctx.require_sheet(body) else {
        return Ok(None);
    };
    let rolled =
        super::roll::rolled_panel(&state).is_some() || super::swept::swept_chart(&state).is_some();
    if !rolled && super::lofted::lofted_panel(&state).is_none() {
        return Ok(None);
    }
    let (state, rules) = if rolled {
        read_rolled(ctx, body)?
    } else {
        read_any(ctx, body)?
    };
    let found = corners
        .iter()
        .map(|c| {
            let (a, b) = corner_sides(&state, c)?;
            // The vertex the two sides share, and a point of the incoming
            // side near it.
            let (a0, a1) = (a.curve.range.first, a.curve.range.last);
            let ends = |e: &MaterialEdge| -> Result<[[f64; 2]; 2], String> {
                Ok([
                    e.curve.point(e.curve.range.first)?,
                    e.curve.point(e.curve.range.last)?,
                ])
            };
            let (ea, eb) = (ends(a)?, ends(b)?);
            let near = |p: [f64; 2]| dist(p, eb[0]).min(dist(p, eb[1]));
            let (vertex, toward) = if near(ea[1]) <= near(ea[0]) {
                (ea[1], a0 + 0.9 * (a1 - a0))
            } else {
                (ea[0], a0 + 0.1 * (a1 - a0))
            };
            Ok(super::lofted::ChartCorner {
                panel: c.panel,
                vertex,
                incoming: a.curve.point(toward)?,
                size,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    super::lofted::trimmed_corners(ctx, body, state, &rules, &found).map(Some)
}

/// An ordinary Fillet or Chamfer on a valid sheet (mitcad#1765) whose edges
/// are all thickness edges at corners of its panels: the corners are rounded
/// or bevelled as Corner Round and Corner Chamfer do, in the developed
/// outline, so that the body stays a sheet whose flat pattern has them.
/// With a corner beside a bend the feature warns that it did so (the bend's
/// side is trimmed with the panel's) and a corner it cannot trim fails with
/// Corner Round's reason. Corners away from bends (mitcad#3456: the corners
/// at the back of a flange's relief) are taken when both sides of each are
/// straight free boundaries of its panel (no seam or bend joined to them):
/// the result is the ordinary feature's own shape, so it does not warn,
/// and a corner it cannot trim fails with the limit in words.
/// None where that does not apply: the ordinary feature and the
/// sheet-domain adapter then go on as before.
pub(crate) fn dressup_corners<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    edges: &[(crate::topo::EdgeName, CornerSize)],
) -> Result<Option<FeatureOutput<K::Shape>>, String> {
    // (Without a read of the sheet for other bodies, as the adapter.)
    let valid = ctx
        .env
        .sheets
        .get(&body)
        .is_some_and(|s| s.value.status() == "valid");
    if edges.is_empty() || !valid {
        return Ok(None);
    }
    let Ok((mut state, rules)) = read(ctx, body) else {
        return Ok(None);
    };
    let mut corners = Vec::with_capacity(edges.len());
    let mut beside = false;
    // Every corner between two straight boundaries no port joins.
    let mut free = true;
    for (index, (name, size)) in edges.iter().enumerate() {
        let Ok(curve) = ctx.kernel.edge_geometry(shape, name) else {
            return Ok(None);
        };
        let (start, end) = match curve {
            crate::datum::CurveGeometry::Line { start, end }
            | crate::datum::CurveGeometry::Other { start, end, .. } => (start, end),
            crate::datum::CurveGeometry::Circle { .. } => return Ok(None),
        };
        let Ok(found) = crate::sheet::pick::corner_at(&state, rules.thickness, start, end) else {
            return Ok(None);
        };
        let Ok(corner) = serde_json::from_value::<SheetCorner>(found["corner"].clone()) else {
            return Ok(None);
        };
        // (A corner at a bend's end, mitcad#5653, is beside it too.)
        beside |= tangent_to_bend(&state, &corner) || at_bend_end(&state, &corner);
        free &= found["straight"].as_bool() == Some(true) && !on_port(&state, &corner);
        corners.push((corner, index as u32 * 4, *size));
    }
    if !beside && !free {
        return Ok(None);
    }
    let name = ctx.feature_name(ctx.uid);
    if !beside {
        // Away from bends: the ordinary feature's shape, in the outline.
        let thickness = rules.thickness;
        return match apply_all(ctx, &mut state, thickness, corners)
            .and_then(|()| publish(ctx, state, &rules, None))
        {
            Ok(output) => Ok(Some(output)),
            Err(reason) => Err(corner_limit(&name, edges[0].1, &reason)),
        };
    }
    apply_all(ctx, &mut state, rules.thickness, corners)
        .map_err(|reason| corner_refusal(&name, edges[0].1, &reason))?;
    let output = publish(ctx, state, &rules, None)?;
    ctx.warn(match edges[0].1 {
        CornerSize::Round(_) => format!(
            "{name} rounds a corner beside a bend: rounded through the thickness in the sheet's \
             flat outline, as Corner Round does"
        ),
        CornerSize::Chamfer(_) | CornerSize::ChamferAngle(..) => format!(
            "{name} bevels a corner beside a bend: bevelled through the thickness in the sheet's \
             flat outline, as Corner Chamfer does"
        ),
    });
    Ok(Some(output))
}

/// Whether a side of the corner is its panel's tangent line to a bend.
fn tangent_to_bend(state: &SheetState, c: &SheetCorner) -> bool {
    let own = SheetDomainRef::Panel(c.panel);
    let Ok((a, b)) = corner_sides(state, c) else {
        return false;
    };
    [a, b].into_iter().any(|edge| {
        state.joins.iter().any(|port| {
            [(&port.first, &port.second), (&port.second, &port.first)]
                .iter()
                .any(|(side, other)| {
                    side.boundary.domain == own
                        && side.boundary.piece == edge.piece
                        && matches!(other.boundary.domain, SheetDomainRef::Bend(_))
                })
        })
    })
}

/// Whether a side of the corner is a side of a port (a seam or a bend's
/// tangent line), or cannot be found: such a corner away from bends is left
/// to the ordinary feature (mitcad#3456).
fn on_port(state: &SheetState, c: &SheetCorner) -> bool {
    let own = SheetDomainRef::Panel(c.panel);
    let Ok((a, b)) = corner_sides(state, c) else {
        return true;
    };
    [a, b].into_iter().any(|edge| {
        state.joins.iter().any(|port| {
            [&port.first, &port.second]
                .iter()
                .any(|side| side.boundary.domain == own && side.boundary.piece == edge.piece)
        })
    })
}

/// The two sides of a corner in its panel's chart, the incoming one first:
/// each side's boundary when its curve and piece name it alone, else the one
/// place in the panel's outline where an edge of the incoming curve runs
/// into an edge of the outgoing one (mitcad#5653). A corner is picked as two
/// sides meeting (`sheet_reference`), and a side split by a bend over part of
/// it keeps one piece number on its stretches on both sides of the bend
/// (mitcad#3726), so the meeting tells which stretch the corner is on.
fn corner_sides<'a>(
    state: &'a SheetState,
    c: &SheetCorner,
) -> Result<(&'a MaterialEdge, &'a MaterialEdge), String> {
    let side = |curve: &SheetCurveId, piece: Option<u32>| BoundaryRef {
        panel: c.panel,
        curve: curve.clone(),
        piece,
        range: None,
        at: None,
    };
    let a = boundary(state, &side(&c.incoming, c.incoming_piece));
    let b = boundary(state, &side(&c.outgoing, c.outgoing_piece));
    let error = match (a, b) {
        (Ok(a), Ok(b)) => return Ok((a, b)),
        (Err(e), _) | (_, Err(e)) => e,
    };
    let patch = chart(state, c.panel)?;
    let domain = SheetDomainRef::Panel(c.panel);
    // An edge of `curve` (its `piece` where named), itself or as the
    // piece it was split off from.
    let names = |edge: &MaterialEdge, curve: &SheetCurveId, piece: Option<u32>| {
        let matches = |p: &CurvePieceRef| &p.curve == curve && piece.is_none_or(|n| n == p.piece);
        matches(&edge.piece)
            || state
                .lineage
                .iter()
                .filter(|l| l.applies_to(domain, edge))
                .any(|l| l.aliases.iter().any(matches))
    };
    let mut meetings = patch.regions.iter().flat_map(|r| &r.loops).flat_map(|l| {
        l.edges
            .iter()
            .zip(l.edges.iter().cycle().skip(1))
            .filter(|(e, next)| {
                names(e, &c.incoming, c.incoming_piece)
                    && names(next, &c.outgoing, c.outgoing_piece)
            })
    });
    match (meetings.next(), meetings.next()) {
        (Some(found), None) => Ok(found),
        _ => Err(error),
    }
}

/// Why an ordinary Fillet or Chamfer `name` could not round or bevel the
/// corners of a sheet away from its bends (mitcad#3456), in words: the
/// corner trim's `reason`, a round or bevel larger than the corner's sides
/// as the limit it is.
fn corner_limit(name: &str, size: CornerSize, reason: &str) -> String {
    let round = matches!(size, CornerSize::Round(_));
    if reason.starts_with("sheet corner exceeds its adjacent material boundaries") {
        return if round {
            format!(
                "{name} cannot round a corner of the sheet through its thickness: the round is \
                 larger than the sides of the corner allow; make it smaller."
            )
        } else {
            format!(
                "{name} cannot bevel a corner of the sheet through its thickness: the chamfer is \
                 longer than the sides of the corner allow; make it smaller."
            )
        };
    }
    if reason == "sheet corner is degenerate" {
        return if round {
            format!("{name} cannot round a corner of the sheet: its two sides run on in one line.")
        } else {
            format!("{name} cannot bevel a corner of the sheet: its two sides run on in one line.")
        };
    }
    if round {
        format!("{name} cannot round a corner of the sheet through its thickness: {reason}")
    } else {
        format!("{name} cannot bevel a corner of the sheet through its thickness: {reason}")
    }
}

/// Why Corner Round, Corner Chamfer or an ordinary Fillet or Chamfer beside
/// a bend (`name`) could not trim a corner, in words (mitcad#5653): the
/// model's own sentences (what limits a corner beside a bend) as they are,
/// the corner trim's terse reasons as [`corner_limit`] words them.
fn corner_refusal(name: &str, size: CornerSize, reason: &str) -> String {
    if reason.chars().next().is_some_and(char::is_uppercase) {
        return reason.to_owned();
    }
    corner_limit(name, size, reason)
}

/// Whether the corner lies at the end of a bend whose panel side runs on
/// along the bend line (mitcad#5653, [`near_bend_end`]).
fn at_bend_end(state: &SheetState, c: &SheetCorner) -> bool {
    let Ok((edge, _)) = corner_sides(state, c) else {
        return false;
    };
    edge.curve
        .point(edge.curve.range.last)
        .is_ok_and(|vertex| near_bend_end(state, c.panel, vertex).is_some())
}

/// Each corner with the first slot of its tool's curves and its size.
fn slots(
    corners: &[SheetCorner],
    settled: &[crate::features::sheet_folded::CornerSlot],
    size: CornerSize,
) -> Vec<(SheetCorner, u32, CornerSize)> {
    corners
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let slot = settled
                .iter()
                .find(|s| s.corner == *c)
                .map_or(i as u32, |s| s.slot);
            (c.clone(), slot * 4, size)
        })
        .collect()
}

/// A corner's tool, in its panel's chart, and how it trims.
struct CornerTool {
    panel: PanelId,
    tool: MaterialRegion,
    /// A convex corner removes material, a concave one adds it.
    convex: bool,
    /// The bend beside the corner, opened while the tool cuts
    /// (mitcad#1765).
    bend: Option<BendId>,
    /// At a bend's end (mitcad#5653): the tool is material added to the
    /// bend, joined to the panel's side along the bend line.
    fill: Option<Fill>,
    /// The first slot of the tool's curves.
    slot: u32,
}

/// How near a corner's vertex may lie to the end of a bend's tangent line
/// to be the corner at the bend's end (mm, mitcad#5653): a Tear's slit
/// beside the bend's end is its clearance (0.00001 mm) wide and deep, and
/// its corners are that corner; a relief a user sizes is far larger.
const BEND_END: f64 = 1e-3;

/// The first generated slot of the strip along a panel's side that a fill at
/// a bend's end cuts and adds again (mitcad#5653), apart from the corner
/// tools' own slots.
const FILL_STRIP: u32 = 100_000;

/// The refusal of a fill whose new material does not meet the panel's side.
const FILL_APART: &str = "The corner at the bend's end cannot be rounded or chamfered: the added \
                          material would not meet the face's side along the bend line.";

/// The end of a bend's tangent line where the panel's side runs on along
/// the bend line (mitcad#5653), in the panel's chart.
#[derive(Debug, Clone)]
struct BendEnd {
    bend: BendId,
    /// The token of the panel's port to the bend that ends there.
    token: u32,
    /// The end of the port.
    vertex: [f64; 2],
    /// Unit, along the bend line away from the port.
    out: [f64; 2],
    /// How far from the vertex the panel's side in line begins (a Tear's
    /// slit) and ends.
    run: [f64; 2],
    /// The bend's side from the vertex (unit, the bend developed into the
    /// panel's plane) and its length.
    across: [f64; 2],
    side: f64,
    /// The bend's chart into the panel's, with the bend developed.
    map: Isometry2,
}

/// A fill at a bend's end: where it ends and how far along the panel's
/// side it reaches.
#[derive(Debug, Clone)]
struct Fill {
    end: BendEnd,
    reach: f64,
}

/// [`near_bend_end`]'s answer: the bend, the port's token, its end, the
/// unit direction out of the port along the line and the side's stretch.
type NearEnd = (BendId, u32, [f64; 2], [f64; 2], [f64; 2]);

/// The port of `panel` to a bend that ends within [`BEND_END`] of
/// `vertex`, where a straight side of the panel runs on along the bend line
/// beyond it, starting within [`BEND_END`] of the port's end: the bend, the
/// port's token, its end, the unit direction out of the port along the line
/// and the side's stretch along it from the end.
fn near_bend_end(state: &SheetState, panel: PanelId, vertex: [f64; 2]) -> Option<NearEnd> {
    let own = SheetDomainRef::Panel(panel);
    let patch = chart(state, panel).ok()?;
    for port in &state.joins {
        for (side, other) in [(&port.first, &port.second), (&port.second, &port.first)] {
            let SheetDomainRef::Bend(bend) = other.boundary.domain else {
                continue;
            };
            if side.boundary.domain != own {
                continue;
            }
            let Some((p, q)) = port_ends(state, side) else {
                continue;
            };
            for (at, far) in [(p, q), (q, p)] {
                if dist(at, vertex) > BEND_END || dist(at, far) <= TOLERANCE {
                    continue;
                }
                let out = unit(sub(at, far));
                // The panel's straight sides on the line beyond the end.
                let mut run: Option<[f64; 2]> = None;
                for e in patch
                    .regions
                    .iter()
                    .flat_map(|r| &r.loops)
                    .flat_map(|l| &l.edges)
                {
                    if !matches!(e.curve.geometry, SegmentGeometry::Line { .. }) {
                        continue;
                    }
                    let Ok((s, t)) = e.curve.ends() else {
                        continue;
                    };
                    if [s, t].iter().any(|x| cross(out, sub(*x, at)).abs() > 1e-6) {
                        continue;
                    }
                    let (u, v) = (dot(sub(s, at), out), dot(sub(t, at), out));
                    let (lo, hi) = (u.min(v), u.max(v));
                    if (-1e-9..=BEND_END).contains(&lo) && hi > BEND_END {
                        run = Some(run.map_or([lo, hi], |old| [old[0].min(lo), old[1].max(hi)]));
                    }
                }
                if let Some(run) = run {
                    return Some((bend, port.token, at, out, run));
                }
            }
        }
    }
    None
}

/// The corner at the end of a bend where the panel's side runs on along
/// the bend line ([`near_bend_end`]), with the bend's side there found with
/// the bend developed into the panel's plane; None for any other corner.
fn bend_end(
    state: &SheetState,
    thickness: f64,
    panel: PanelId,
    vertex: [f64; 2],
) -> Result<Option<BendEnd>, String> {
    let Some((bend, token, at, out, run)) = near_bend_end(state, panel, vertex) else {
        return Ok(None);
    };
    let mut work = state.clone();
    reconfigure(&mut work, thickness, panel, &BTreeMap::from([(bend, true)]))?;
    let fixed = chart(&work, panel)?.embedding.clone();
    let patch = work
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Bend(bend))
        .ok_or("the bend beside the corner has no material")?;
    let map = planar_map(&patch.embedding, &fixed)?;
    let mut side = None;
    for e in mapped_regions(&patch.regions, map)
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        if !matches!(e.curve.geometry, SegmentGeometry::Line { .. }) {
            continue;
        }
        let (p, q) = e.curve.ends()?;
        for (x, y) in [(p, q), (q, p)] {
            let d = unit(sub(y, x));
            if dist(x, at) <= 1e-6 && dist(x, y) > TOLERANCE && cross(d, out).abs() > 1e-9 {
                side = Some((d, dist(x, y)));
            }
        }
    }
    let (across, length) = side.ok_or(
        "The corner beside the bend cannot be rounded or chamfered: the bend's side there is not \
         straight.",
    )?;
    Ok(Some(BendEnd {
        bend,
        token,
        vertex: at,
        out,
        run,
        across,
        side: length,
        map,
    }))
}

/// How far a round or bevel of `size` runs along the incoming and the
/// outgoing side of a corner whose sides leave it `beta` apart.
fn amounts(size: CornerSize, beta: f64) -> Result<[f64; 2], String> {
    Ok(match size {
        CornerSize::Round(r) => {
            let tangent = r / (beta / 2.0).tan();
            [tangent, tangent]
        }
        CornerSize::Chamfer(distances) => distances,
        CornerSize::ChamferAngle(first, angle) => [first, chamfer_second(first, angle, beta)?],
    })
}

/// The outline of the material a round or bevel of `size` trims at
/// `vertex`, whose sides leave it along the unit `va` and `vb`, `beta`
/// apart, taking `amounts` along them.
fn corner_curves(
    vertex: [f64; 2],
    (va, vb): ([f64; 2], [f64; 2]),
    beta: f64,
    amounts: [f64; 2],
    size: CornerSize,
) -> Vec<SegmentGeometry> {
    let pa = add(vertex, scale(va, amounts[0]));
    let pb = add(vertex, scale(vb, amounts[1]));
    let mut curves = vec![SegmentGeometry::Line {
        start: vertex,
        end: pa,
    }];
    if let CornerSize::Round(r) = size {
        let centre = add(vertex, scale(unit(add(va, vb)), r / (beta / 2.0).sin()));
        let start = (pa[1] - centre[1]).atan2(pa[0] - centre[0]);
        let end = (pb[1] - centre[1]).atan2(pb[0] - centre[0]);
        let (start_angle, end_angle) = if cross(sub(pa, centre), sub(pb, centre)) > 0.0 {
            (start, end)
        } else {
            (end, start)
        };
        curves.push(SegmentGeometry::Arc {
            center: centre,
            radius: r,
            start_angle,
            end_angle,
        });
    } else {
        curves.push(SegmentGeometry::Line { start: pa, end: pb });
    }
    curves.push(SegmentGeometry::Line {
        start: pb,
        end: vertex,
    });
    curves
}

/// The tool of the corner at a bend's end (mitcad#5653): the inside corner
/// of the developed outline between the panel's side along the bend line
/// and the bend's side, whose round or bevel is material added to the bend.
fn fill_tool(
    feature: FeatureUid,
    slot: u32,
    size: CornerSize,
    panel: PanelId,
    end: BendEnd,
) -> Result<CornerTool, String> {
    let (va, vb) = (end.out, end.across);
    let beta = dot(va, vb).clamp(-1.0, 1.0).acos();
    if beta <= 1e-9 || std::f64::consts::PI - beta <= 1e-9 {
        return Err("sheet corner is degenerate".into());
    }
    let mut taken = amounts(size, beta)?;
    let limits = [
        (
            end.run[1],
            "The corner at the bend's end is larger than the side of the face beside it allows; \
             make it smaller.",
        ),
        (
            end.side,
            "The corner beside the bend is larger than the bend's straight side allows; make it \
             smaller.",
        ),
    ];
    for (amount, (length, refusal)) in taken.iter_mut().zip(limits) {
        if *amount > length + TOLERANCE {
            return Err(refusal.into());
        }
        if (*amount - length).abs() <= 1e-9 * length.max(1.0) {
            *amount = length;
        }
    }
    // The Tear's slit lies within the stretch the fill joins.
    if taken[0] <= end.run[0] + TOLERANCE {
        return Err(
            "The corner at the bend's end is too small for the slit beside the bend's end; make \
             it larger."
                .into(),
        );
    }
    let curves = corner_curves(end.vertex, (va, vb), beta, taken, size);
    Ok(CornerTool {
        panel,
        tool: region(feature, slot, curves)?,
        convex: false,
        bend: Some(end.bend),
        fill: Some(Fill {
            reach: taken[0],
            end,
        }),
        slot,
    })
}

/// The round beside a bend whose other side is an arc (mitcad#5653): the
/// round between the bend's side (`beside`, in the developed outline) and
/// that arc, removed across the bend; None where the corner is not of a
/// bend's side and an arc.
#[allow(clippy::too_many_arguments)]
fn beside_arc(
    feature: FeatureUid,
    slot: u32,
    size: CornerSize,
    panel: PanelId,
    beside: &[Option<(BendId, [f64; 2], f64)>; 2],
    (a, b): (&MaterialEdge, &MaterialEdge),
    vertex: [f64; 2],
) -> Result<Option<CornerTool>, String> {
    let arc = |e: &MaterialEdge| {
        matches!(
            e.curve.geometry,
            SegmentGeometry::Arc { .. } | SegmentGeometry::Circle { .. }
        )
    };
    let (found, other, outgoing) = match beside {
        [Some(found), None] if arc(b) => (*found, b, true),
        [None, Some(found)] if arc(a) => (*found, a, false),
        _ => return Ok(None),
    };
    let CornerSize::Round(r) = size else {
        return Err(
            "A corner beside a bend whose other side is curved can be rounded, not chamfered."
                .into(),
        );
    };
    let (bend, direction, reach) = found;
    let far = add(vertex, scale(direction, reach));
    let (tool, convex) = round_beside_arc(feature, slot, r, (vertex, far), other, outgoing)?;
    if !convex {
        return Err(INSIDE_BESIDE.into());
    }
    Ok(Some(CornerTool {
        panel,
        tool,
        convex,
        bend: Some(bend),
        fill: None,
        slot,
    }))
}

/// The refusal of an inside corner beside a bend that the panel's side
/// does not continue along the bend line.
const INSIDE_BESIDE: &str = "An inside corner beside a bend cannot be rounded or chamfered: that \
                             would add material across the bend.";

/// The side of the bend beside a corner (mitcad#1765), when `edge`, a
/// boundary of `panel` that ends or starts at `vertex`, is the panel's
/// tangent line to a bend: the bend, the unit direction of the bend's side
/// from the vertex in the panel's chart with the bend developed into its
/// plane, and how far the developed outline runs straight along it (the
/// bend's side, and the side of the panel beyond it where that goes on in
/// line). None for a free boundary.
fn bend_beside(
    state: &SheetState,
    thickness: f64,
    panel: PanelId,
    edge: &MaterialEdge,
    vertex: [f64; 2],
) -> Result<Option<(BendId, [f64; 2], f64)>, String> {
    let own = SheetDomainRef::Panel(panel);
    let mut bend = None;
    for port in &state.joins {
        for (side, other) in [(&port.first, &port.second), (&port.second, &port.first)] {
            if side.boundary.domain != own || side.boundary.piece != edge.piece {
                continue;
            }
            // A seam to a coplanar panel, or a bend's tangent line that
            // stops short of the corner, is not trimmed with it.
            let reaches = port_ends(state, side)
                .is_some_and(|(p, q)| dist(p, vertex) <= 1e-6 || dist(q, vertex) <= 1e-6);
            match other.boundary.domain {
                SheetDomainRef::Bend(b) if reaches && bend.is_none_or(|old| old == b) => {
                    bend = Some(b);
                }
                _ => return Err("sheet corner touches a tangent port".into()),
            }
        }
    }
    let Some(bend) = bend else {
        return Ok(None);
    };
    let mut work = state.clone();
    reconfigure(&mut work, thickness, panel, &BTreeMap::from([(bend, true)]))?;
    let fixed = chart(&work, panel)?.embedding.clone();
    let (j0, j1) = line(edge)?;
    let along = unit(sub(j1, j0));
    // Every straight boundary of the charts in the developed plane, in the
    // panel's chart, and the bend's side at the vertex.
    let mut lines = Vec::new();
    let mut side = None;
    for patch in &work.charts {
        let Ok(map) = planar_map(&patch.embedding, &fixed) else {
            continue;
        };
        for e in mapped_regions(&patch.regions, map)
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            if !matches!(e.curve.geometry, SegmentGeometry::Line { .. }) {
                continue;
            }
            let (p, q) = e.curve.ends()?;
            if dist(p, q) <= TOLERANCE {
                continue;
            }
            lines.push((p, q));
            if patch.domain != SheetDomainRef::Bend(bend) {
                continue;
            }
            for (at, far) in [(p, q), (q, p)] {
                let d = unit(sub(far, at));
                if dist(at, vertex) <= 1e-6 && cross(d, along).abs() > 1e-9 {
                    side = Some(d);
                }
            }
        }
    }
    let direction = side.ok_or(
        "The corner beside the bend cannot be rounded or chamfered: the bend's side there is not \
         straight.",
    )?;
    // The straight stretch from the vertex: the boundaries in line with the
    // bend's side, joined end to end.
    let mut spans: Vec<[f64; 2]> = lines
        .iter()
        .filter(|(p, q)| {
            [p, q]
                .iter()
                .all(|x| cross(direction, sub(**x, vertex)).abs() <= 1e-6)
        })
        .map(|(p, q)| {
            let (s, t) = (
                dot(sub(*p, vertex), direction),
                dot(sub(*q, vertex), direction),
            );
            [s.min(t), s.max(t)]
        })
        .collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut reach = 0.0_f64;
    for [s, t] in spans {
        if s <= reach + 1e-6 && t > reach {
            reach = t;
        }
    }
    Ok(Some((bend, direction, reach)))
}

/// A corner's tool in its panel's chart and whether it removes material
/// (a convex corner) or adds it, from the sheet before the feature: every
/// corner of a feature is found on its input, so that an earlier corner's
/// trim (which splits and renumbers the pieces of the curves) does not
/// change what a later one names (mitcad#280). A corner beside a bend is
/// one of the developed outline (see the module notes).
fn corner_tool(
    feature: FeatureUid,
    state: &SheetState,
    thickness: f64,
    c: &SheetCorner,
    slot: u32,
    size: CornerSize,
) -> Result<CornerTool, String> {
    let (a, b) = corner_sides(state, c)?;
    let (a, b) = (a.clone(), b.clone());
    let vertex = a.curve.point(a.curve.range.last)?;
    // The corner at a bend's end whose panel side runs on along the bend
    // line (mitcad#5653): material added to the bend.
    if let Some(end) = bend_end(state, thickness, c.panel, vertex)? {
        return fill_tool(feature, slot, size, c.panel, end);
    }
    // The bend beside a side before a round where a straight side meets an
    // arc (mitcad#5653): beside a bend the straight side is the bend's side
    // in the developed outline, not the panel's tangent line.
    let found = [
        bend_beside(state, thickness, c.panel, &a, vertex),
        bend_beside(state, thickness, c.panel, &b, vertex),
    ];
    let near_bend = found.iter().any(|f| matches!(f, Ok(Some(_))));
    // A round where a straight side meets an arc (mitcad#3520).
    if let CornerSize::Round(r) = size
        && !near_bend
        && let Some((tool, convex)) = round_line_arc(feature, slot, r, &a, &b)?
    {
        return Ok(CornerTool {
            panel: c.panel,
            tool,
            convex,
            bend: None,
            fill: None,
            slot,
        });
    }
    let [found_a, found_b] = found;
    let beside = [found_a?, found_b?];
    if let [Some(_), Some(_)] = beside {
        return Err("The corner lies between two bends; use Corner Relief there.".into());
    }
    if let Some(tool) = beside_arc(feature, slot, size, c.panel, &beside, (&a, &b), vertex)? {
        return Ok(tool);
    }
    let (a0, vertex) = line(&a)?;
    let (v1, b1) = line(&b)?;
    if dist(vertex, v1) > TOLERANCE {
        return Err(
            "sheet corner references must be ordered incoming and outgoing at one vertex".into(),
        );
    }
    // The two sides from the vertex: the panel's own boundaries, or the
    // side of the bend beside it in the developed outline.
    let mut va = unit(sub(a0, vertex));
    let mut vb = unit(sub(b1, vertex));
    let mut lengths = [norm(sub(a0, vertex)), norm(sub(b1, vertex))];
    let bend = match beside {
        [Some((bend, direction, reach)), None] => {
            va = direction;
            lengths[0] = reach;
            Some(bend)
        }
        [None, Some((bend, direction, reach))] => {
            vb = direction;
            lengths[1] = reach;
            Some(bend)
        }
        _ => None,
    };
    let beta = dot(va, vb).clamp(-1.0, 1.0).acos();
    // A side square to the bend line runs on straight into the bend's side:
    // no corner in the flat outline (mitcad#5653).
    if bend.is_some() && std::f64::consts::PI - beta <= 1e-9 {
        return Err(
            "The corner beside the bend cannot be rounded or chamfered: the side there runs on \
             straight into the bend's side, so the flat pattern has no corner there."
                .into(),
        );
    }
    let convex = cross(scale(va, -1.0), vb) > 0.0;
    if bend.is_some() && !convex {
        return Err(INSIDE_BESIDE.into());
    }
    if beta <= 1e-9 || std::f64::consts::PI - beta <= 1e-9 {
        return Err("sheet corner is degenerate".into());
    }
    let mut amounts = amounts(size, beta)?;
    // A corner may take a whole adjacent boundary, to its far vertex
    // (mitcad#242: a chamfer as long as the side of a joined face); within
    // the modelling tolerance it ends exactly there.
    // A round whose one side is shorter than its tangent length and ends
    // on an arc: the round takes that side whole and is tangent to the arc
    // beyond it (mitcad#280, a round next to an earlier round). Not beside
    // a bend: the bend's side is straight.
    if let (CornerSize::Round(r), None) = (size, bend) {
        let past = if amounts[1] > lengths[1] + TOLERANCE && amounts[0] <= lengths[0] + TOLERANCE {
            let next = neighbour(state, c.panel, &b, true)?;
            Some(round_past(
                feature,
                slot,
                r,
                (a0, vertex),
                b1,
                &next,
                convex,
            )?)
        } else if amounts[0] > lengths[0] + TOLERANCE && amounts[1] <= lengths[1] + TOLERANCE {
            let previous = neighbour(state, c.panel, &a, false)?;
            Some(round_past(
                feature,
                slot,
                r,
                (b1, vertex),
                a0,
                &previous,
                convex,
            )?)
        } else {
            None
        };
        if let Some((tool, convex)) = past {
            return Ok(CornerTool {
                panel: c.panel,
                tool,
                convex,
                bend,
                fill: None,
                slot,
            });
        }
    }
    for (side, (amount, length)) in amounts.iter_mut().zip(lengths).enumerate() {
        if *amount > length + TOLERANCE {
            if beside[side].is_some() {
                return Err(
                    "The corner beside the bend is larger than the bend's straight side allows; \
                     make it smaller."
                        .into(),
                );
            }
            return Err("sheet corner exceeds its adjacent material boundaries".into());
        }
        if (*amount - length).abs() <= 1e-9 * length.max(1.0) {
            *amount = length;
        }
    }
    let curves = corner_curves(vertex, (va, vb), beta, amounts, size);
    Ok(CornerTool {
        panel: c.panel,
        tool: region(feature, slot, curves)?,
        convex,
        bend,
        fill: None,
        slot,
    })
}

/// The edge after (`after`) or before `edge` in its contour of `panel`.
fn neighbour(
    state: &SheetState,
    panel: PanelId,
    edge: &MaterialEdge,
    after: bool,
) -> Result<MaterialEdge, String> {
    let patch = chart(state, panel)?;
    for contour in patch.regions.iter().flat_map(|r| &r.loops) {
        if let Some(i) = contour.edges.iter().position(|e| e == edge) {
            let n = contour.edges.len();
            let j = if after { (i + 1) % n } else { (i + n - 1) % n };
            return Ok(contour.edges[j].clone());
        }
    }
    Err("sheet corner's boundary is not in its panel's contour".into())
}

/// The angle of a point about a centre.
fn angle_of(centre: [f64; 2], p: [f64; 2]) -> f64 {
    (p[1] - centre[1]).atan2(p[0] - centre[0])
}

/// The arc of a circle from `p` to `q` that turns less than half a turn.
fn minor_arc(centre: [f64; 2], radius: f64, p: [f64; 2], q: [f64; 2]) -> SegmentGeometry {
    let (a, b) = (angle_of(centre, p), angle_of(centre, q));
    let ccw = (b - a).rem_euclid(std::f64::consts::TAU);
    let (start_angle, end_angle) = if ccw <= std::f64::consts::PI {
        (a, a + ccw)
    } else {
        (b, b + (a - b).rem_euclid(std::f64::consts::TAU))
    };
    SegmentGeometry::Arc {
        center: centre,
        radius,
        start_angle,
        end_angle,
    }
}

/// A round of radius `r` at the corner `vertex` between the line from
/// `far` (the side long enough) and a short side ending at `short_end`,
/// beyond which the contour continues on the arc `next`: the round's circle
/// is tangent to the long side's line and to the arc's circle, and the
/// tool is the material between the contour (the long side's end, the
/// short side, the arc up to the tangent point) and the round. Of the
/// circles tangent to both, the one touching the long side within it and
/// the arc within its extent, on the short side's side of the long line,
/// must be the only one.
fn round_past(
    feature: FeatureUid,
    slot: u32,
    r: f64,
    (far, vertex): ([f64; 2], [f64; 2]),
    short_end: [f64; 2],
    next: &MaterialEdge,
    convex: bool,
) -> Result<(MaterialRegion, bool), String> {
    let (centre, radius) = match next.curve.geometry {
        SegmentGeometry::Circle { center, radius, .. }
        | SegmentGeometry::Arc { center, radius, .. } => (center, radius),
        _ => return Err("sheet corner exceeds its adjacent material boundaries".into()),
    };
    let u = unit(sub(vertex, far));
    let length = norm(sub(vertex, far));
    // The normal of the long line towards the short side.
    let mut n = [-u[1], u[0]];
    if dot(n, sub(short_end, vertex)) < 0.0 {
        n = scale(n, -1.0);
    }
    let w = sub(add(vertex, scale(n, r)), centre);
    let on_arc = |p: [f64; 2]| {
        let (lo, hi) = (
            next.curve.range.first.min(next.curve.range.last),
            next.curve.range.first.max(next.curve.range.last),
        );
        // (Sampled: within half a step's chord of a sample.)
        let reach = radius * (hi - lo) / 4096.0 + 1e-6;
        (0..=2048).any(|k| {
            let t = lo + (hi - lo) * f64::from(k) / 2048.0;
            next.curve.point(t).is_ok_and(|q| dist(p, q) <= reach)
        })
    };
    let mut found = Vec::new();
    for d in [radius + r, (radius - r).abs()] {
        let b = dot(w, u);
        let disc = b * b - (dot(w, w) - d * d);
        if disc < 0.0 {
            continue;
        }
        for s in [-b - disc.sqrt(), -b + disc.sqrt()] {
            // On the long side, at or before the corner.
            if s > TOLERANCE || s < -length - TOLERANCE {
                continue;
            }
            let p = add(add(vertex, scale(u, s)), scale(n, r));
            let to = unit(sub(p, centre));
            let touch = add(centre, scale(to, radius));
            if (norm(sub(p, centre)) - d).abs() > 1e-9 * d.max(1.0) || !on_arc(touch) {
                continue;
            }
            found.push((p, add(vertex, scale(u, s)), touch));
        }
    }
    let [(p, t1, t2)] = found.as_slice() else {
        return Err(format!(
            "sheet corner exceeds its adjacent material boundaries ({} rounds tangent to the \
             arc beyond its short side)",
            found.len()
        ));
    };
    let curves = vec![
        SegmentGeometry::Line {
            start: *t1,
            end: vertex,
        },
        SegmentGeometry::Line {
            start: vertex,
            end: short_end,
        },
        minor_arc(centre, radius, short_end, *t2),
        minor_arc(*p, r, *t2, *t1),
    ];
    Ok((region(feature, slot, curves)?, convex))
}

/// A round of radius `r` at the corner between the incoming boundary `a`
/// and the outgoing `b` where one of them is straight and the other an arc
/// of a circle (mitcad#3520: the corners where a round notch meets a
/// panel's straight end), and whether it removes material: the round's
/// circle is tangent to the straight side's line within it and to the
/// arc's circle within the arc, in the smaller angle the two leave the
/// vertex at; the tool is the material between the straight side's end,
/// the arc up to the tangent point and the round. None where the corner is
/// not of a straight side and an arc.
fn round_line_arc(
    feature: FeatureUid,
    slot: u32,
    r: f64,
    a: &MaterialEdge,
    b: &MaterialEdge,
) -> Result<Option<(MaterialRegion, bool)>, String> {
    let arc_of = |e: &MaterialEdge| match e.curve.geometry {
        SegmentGeometry::Circle { center, radius, .. }
        | SegmentGeometry::Arc { center, radius, .. } => Some((center, radius)),
        _ => None,
    };
    let is_line = |e: &MaterialEdge| matches!(e.curve.geometry, SegmentGeometry::Line { .. });
    // The straight side, the arc, and whether the arc is the outgoing one.
    let (straight, arc, outgoing) = match (is_line(a), is_line(b)) {
        (true, false) if arc_of(b).is_some() => (a, b, true),
        (false, true) if arc_of(a).is_some() => (b, a, false),
        _ => return Ok(None),
    };
    let (s0, s1) = line(straight)?;
    let (vertex, far) = if outgoing { (s1, s0) } else { (s0, s1) };
    round_beside_arc(feature, slot, r, (vertex, far), arc, outgoing).map(Some)
}

/// The round of radius `r` at `vertex` between the straight side from
/// `vertex` to `far` and the arc `arc` (the outgoing side where `outgoing`),
/// as [`round_line_arc`] makes it, and whether it removes material. The
/// straight side is a panel's boundary, or beside a bend the bend's side in
/// the developed outline (mitcad#5653).
fn round_beside_arc(
    feature: FeatureUid,
    slot: u32,
    r: f64,
    (vertex, far): ([f64; 2], [f64; 2]),
    arc: &MaterialEdge,
    outgoing: bool,
) -> Result<(MaterialRegion, bool), String> {
    let (centre, radius) = match arc.curve.geometry {
        SegmentGeometry::Circle { center, radius, .. }
        | SegmentGeometry::Arc { center, radius, .. } => (center, radius),
        _ => return Err("sheet operation requires a straight material boundary".into()),
    };
    // The arc's direction away from the vertex (a point a little along it).
    let range = arc.curve.range;
    let step = (range.last - range.first) * 1e-4;
    let (at, near) = if outgoing {
        (
            arc.curve.point(range.first)?,
            arc.curve.point(range.first + step)?,
        )
    } else {
        (
            arc.curve.point(range.last)?,
            arc.curve.point(range.last - step)?,
        )
    };
    if dist(at, vertex) > TOLERANCE {
        return Err(
            "sheet corner references must be ordered incoming and outgoing at one vertex".into(),
        );
    }
    let along_line = unit(sub(far, vertex));
    let along_arc = unit(sub(near, vertex));
    let (va, vb) = if outgoing {
        (along_line, along_arc)
    } else {
        (along_arc, along_line)
    };
    let convex = cross(scale(va, -1.0), vb) > 0.0;
    // The round lies on the arc's side of the line, inside or outside the
    // arc's circle as the angle between them is.
    let mut n = [-along_line[1], along_line[0]];
    if dot(n, along_arc) < 0.0 {
        n = scale(n, -1.0);
    }
    let probe = add(
        vertex,
        scale(unit(add(along_line, along_arc)), 1e-3 * r.min(radius)),
    );
    let outside = norm(sub(probe, centre)) > radius;
    let d = if outside { radius + r } else { radius - r };
    if d <= TOLERANCE {
        return Err("sheet corner exceeds its adjacent material boundaries".into());
    }
    let length = norm(sub(far, vertex));
    let on_arc = |p: [f64; 2]| {
        let (lo, hi) = (range.first.min(range.last), range.first.max(range.last));
        let reach = radius * (hi - lo) / 4096.0 + 1e-6;
        (0..=2048).any(|k| {
            let t = lo + (hi - lo) * f64::from(k) / 2048.0;
            arc.curve.point(t).is_ok_and(|q| dist(p, q) <= reach)
        })
    };
    // The centre `vertex + t along_line + r n` at `d` from the arc's centre.
    let w = sub(add(vertex, scale(n, r)), centre);
    let half = dot(w, along_line);
    let disc = half * half - (dot(w, w) - d * d);
    let mut found = Vec::new();
    if disc >= 0.0 {
        for t in [-half - disc.sqrt(), -half + disc.sqrt()] {
            if t < TOLERANCE || t > length + TOLERANCE {
                continue;
            }
            let p = add(add(vertex, scale(along_line, t)), scale(n, r));
            let touch = add(centre, scale(unit(sub(p, centre)), radius));
            if on_arc(touch) {
                found.push((p, add(vertex, scale(along_line, t)), touch));
            }
        }
    }
    let [(p, t1, t2)] = found.as_slice() else {
        return Err(format!(
            "sheet corner exceeds its adjacent material boundaries ({} rounds tangent to the \
             straight side and the arc)",
            found.len()
        ));
    };
    let curves = vec![
        SegmentGeometry::Line {
            start: *t1,
            end: vertex,
        },
        minor_arc(centre, radius, vertex, *t2),
        minor_arc(*p, r, *t2, *t1),
    ];
    Ok((region(feature, slot, curves)?, convex))
}

/// The corners' tools found on the input (`corner_tool`), then each trims
/// its panel, or, beside a bend, every chart of its panel's plane with the
/// bend opened (as Sheet Cut cuts, mitcad#1765), or at a bend's end adds
/// its material to the bend (mitcad#5653).
fn apply_all<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    thickness: f64,
    corners: Vec<(SheetCorner, u32, CornerSize)>,
) -> Result<(), String> {
    let tools = corners
        .iter()
        .map(|(c, slot, size)| corner_tool(ctx.uid, state, thickness, c, *slot, *size))
        .collect::<Result<Vec<_>, String>>()?;
    for t in tools {
        if let Some(fill) = &t.fill {
            fill_bend_end(ctx, state, t.panel, &t.tool, fill, t.slot)?;
            continue;
        }
        let Some(bend) = t.bend else {
            trim(
                ctx,
                state,
                &[SheetDomainRef::Panel(t.panel)],
                if t.convex {
                    SheetTrimOperation::Difference
                } else {
                    SheetTrimOperation::Union
                },
                &[t.tool],
                &[Isometry2::IDENTITY],
            )?;
            continue;
        };
        let outcome = developed_cut(
            ctx,
            state,
            thickness,
            t.panel,
            &[bend],
            &[t.tool],
            "the corner",
        )?;
        if !outcome.removed.is_empty() {
            return Err(
                "The corner beside the bend would remove a whole wall or bend of the sheet; make \
                 it smaller."
                    .into(),
            );
        }
        *state = outcome.state;
    }
    Ok(())
}

/// The material of the corner at a bend's end added (mitcad#5653): the
/// panel's side along the stretch the fill takes made one boundary (a
/// strip along it cut and added again, which also closes a Tear's slit
/// there), the fill added to the bend's chart with the bend developed, and
/// the bend joined to the panel's side along that stretch ([`join_along`]).
fn fill_bend_end<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    panel: PanelId,
    tool: &MaterialRegion,
    fill: &Fill,
    slot: u32,
) -> Result<(), String> {
    let end = &fill.end;
    let reached = add(end.vertex, scale(end.out, fill.reach));
    // Into the panel: away from the bend's side.
    let mut inward = [-end.out[1], end.out[0]];
    if dot(inward, end.across) > 0.0 {
        inward = scale(inward, -1.0);
    }
    let width = 2.0 * BEND_END;
    let strip = polygon(
        ctx.uid,
        FILL_STRIP + slot,
        &[
            end.vertex,
            reached,
            add(reached, scale(inward, width)),
            add(end.vertex, scale(inward, width)),
        ],
    )?;
    let own = [SheetDomainRef::Panel(panel)];
    trim(
        ctx,
        state,
        &own,
        SheetTrimOperation::Difference,
        std::slice::from_ref(&strip),
        &[Isometry2::IDENTITY],
    )?;
    trim(
        ctx,
        state,
        &own,
        SheetTrimOperation::Union,
        &[strip],
        &[Isometry2::IDENTITY],
    )?;
    trim(
        ctx,
        state,
        &[SheetDomainRef::Bend(end.bend)],
        SheetTrimOperation::Union,
        std::slice::from_ref(tool),
        &[end.map],
    )?;
    join_along(state, panel, end, fill.reach)
}

/// A straight boundary on the bend line, in the panel's chart: the edge,
/// the two points its line's parameters run between, and its ends.
type OnLine = (MaterialEdge, [f64; 2], [f64; 2], [f64; 2], [f64; 2]);

/// The bend joined to the panel along the bend line from the bend's end
/// over `reach` (mitcad#5653): a port for each stretch where a straight
/// boundary of the panel and one of the bend lie on the line together, its
/// axial positions those of the port that ends there, carried on along the
/// line, its sides in the order of that port's.
fn join_along(
    state: &mut SheetState,
    panel: PanelId,
    end: &BendEnd,
    reach: f64,
) -> Result<(), String> {
    let own = SheetDomainRef::Panel(panel);
    let bend = SheetDomainRef::Bend(end.bend);
    let port = state
        .joins
        .iter()
        .find(|p| p.token == end.token)
        .cloned()
        .ok_or(FILL_APART)?;
    let panel_first = port.first.boundary.domain == own;
    let reference = if panel_first {
        &port.first
    } else {
        &port.second
    };
    let (p0, p1) = port_ends(state, reference).ok_or(FILL_APART)?;
    let axial = |t: f64| reference.axial.offset + reference.axial.scale * t;
    let (x0, x1) = (axial(reference.span.first), axial(reference.span.last));
    let d = sub(p1, p0);
    let length = dot(d, d);
    if length <= 0.0 {
        return Err(FILL_APART.into());
    }
    let axial_at = |x: [f64; 2]| x0 + (x1 - x0) * dot(sub(x, p0), d) / length;
    let along = |x: [f64; 2]| dot(sub(x, end.vertex), end.out);
    let on_line = |domain: SheetDomainRef, map: Isometry2| -> Vec<OnLine> {
        state
            .charts
            .iter()
            .filter(|p| p.domain == domain)
            .flat_map(|p| &p.regions)
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
            .filter_map(|e| {
                let SegmentGeometry::Line { start, end: stop } = e.curve.geometry else {
                    return None;
                };
                let a = map.point(e.curve.point(e.curve.range.first).ok()?);
                let b = map.point(e.curve.point(e.curve.range.last).ok()?);
                [a, b]
                    .iter()
                    .all(|x| cross(end.out, sub(*x, end.vertex)).abs() <= 1e-6)
                    .then(|| (e.clone(), map.point(start), map.point(stop), a, b))
            })
            .collect()
    };
    let on_panel = on_line(own, Isometry2::IDENTITY);
    let on_bend = on_line(bend, end.map);
    let side = |domain: SheetDomainRef,
                edge: &MaterialEdge,
                (s, q): ([f64; 2], [f64; 2]),
                ends: [[f64; 2]; 2]|
     -> Option<ShapePortSide> {
        let w = sub(q, s);
        let l2 = dot(w, w);
        if l2 <= 0.0 {
            return None;
        }
        let t = ends.map(|x| dot(sub(x, s), w) / l2);
        let x = ends.map(axial_at);
        let factor = (x[1] - x[0]) / (t[1] - t[0]);
        (factor.is_finite() && factor != 0.0).then(|| ShapePortSide {
            boundary: BoundaryPieceRef {
                domain,
                piece: edge.piece.clone(),
            },
            span: ParamSpan {
                first: t[0],
                last: t[1],
            },
            axial: AxialMap {
                offset: x[0] - factor * t[0],
                scale: factor,
            },
        })
    };
    let mut token = state
        .joins
        .iter()
        .map(|p| p.token)
        .max()
        .map_or(0, |t| t + 1);
    let increasing = port.axial_interval.first <= port.axial_interval.last;
    let mut joins = Vec::new();
    for (pe, ps, pq, pa, pb) in &on_panel {
        for (be, bs, bq, ba, bb) in &on_bend {
            let lo = along(*pa)
                .min(along(*pb))
                .max(along(*ba).min(along(*bb)))
                .max(0.0);
            let hi = along(*pa)
                .max(along(*pb))
                .min(along(*ba).max(along(*bb)))
                .min(reach);
            if hi - lo <= 1e-6 {
                continue;
            }
            let ends = [
                add(end.vertex, scale(end.out, lo)),
                add(end.vertex, scale(end.out, hi)),
            ];
            let (Some(panel_side), Some(bend_side)) = (
                side(own, pe, (*ps, *pq), ends),
                side(bend, be, (*bs, *bq), ends),
            ) else {
                continue;
            };
            let x = ends.map(axial_at);
            let axial_interval = if increasing {
                ParamSpan {
                    first: x[0].min(x[1]),
                    last: x[0].max(x[1]),
                }
            } else {
                ParamSpan {
                    first: x[0].max(x[1]),
                    last: x[0].min(x[1]),
                }
            };
            let (first, second) = if panel_first {
                (panel_side, bend_side)
            } else {
                (bend_side, panel_side)
            };
            joins.push(ShapePort {
                token,
                axial_interval,
                first,
                second,
            });
            token += 1;
        }
    }
    if joins.is_empty() {
        return Err(FILL_APART.into());
    }
    state.joins.extend(joins);
    Ok(())
}
