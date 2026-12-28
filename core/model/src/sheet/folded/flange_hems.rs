// SPDX-License-Identifier: MIT
//! Hems that meet at an outside corner of one face (mitcad#7348;
//! reference/sheet-metal.md, "Hems that meet at a corner").
//!
//! A hem's leg lies back over the face it is folded over, so the legs of two
//! hems on edges that meet cover the same place at the corner. Each leg is cut
//! on the plane that bisects the corner, half the corner gap off it. The bends
//! lie outside the face, on either side of the corner: each runs on, square,
//! to where the two tangent lines cross, so its leg's root covers it only up
//! to the miter and the rest of its moving line is a free edge (curves `44`
//! before and `45` after the root's stretch `41` of the strip).
//!
//! A new hem miters a hem that stands on the sheet already ([`beside`]) as it
//! miters its own: that one's leg is cut in its chart ([`cut_leg`]). Only
//! where the two legs would lie on each other: a leg that was cut clear of
//! the corner, or that lies clear in height, stays as it is.

use super::*;
use crate::sheet::folded::develop::common_area;
use crate::sheet::folded::plane_trim::{chart_cut, cut_region};

/// The refusal of a gap of 0 between two legs.
pub(super) const NEEDS_GAP: &str = "Hems that meet at a corner need a Corner Gap above 0; at 0 \
     their legs would touch over their cut faces.";

fn half_turn(angle: f64) -> bool {
    (angle.abs() - PI).abs() < 1e-9
}

/// Whether the flange is a hem folded flat back over the face: a flat or an
/// open one, or the flange of half a turn at the edge that an import makes of
/// one.
pub(in crate::sheet::folded) fn folds_back(d: &SheetFlangeDef<f64>) -> bool {
    match &d.hem {
        Some(SheetHem::Flat { .. } | SheetHem::Open { .. }) => true,
        Some(_) => false,
        None => d.position == SheetPosition::Edge && half_turn(d.angle),
    }
}

/// A hem of the sheet that a new one meets at a corner.
pub(super) struct Standing {
    pub(super) leg: PanelId,
    /// Its edge as the flange's own edges are read, and its end there.
    pub(super) geometry: EdgeGeometry,
    pub(super) end: End,
}

impl Standing {
    /// What the new hem's leg (on the edge `own.0`, meeting this one at its
    /// end `own.1`) and this one's keep to.
    pub(super) fn mitre(&self, own: (&EdgeGeometry, End), gap: f64) -> [Keep; 2] {
        let (g, end) = own;
        let difference = sub(g.away(end), self.geometry.away(self.end));
        // (Never 0: the two edges make an outside corner.)
        let n = scale(difference, 1.0 / norm(difference));
        Keep::flipped(n, mitre_point(g, &self.geometry, g.point(end)), gap)
    }
}

/// The bend `b` as an edge's flange when it is a folded hem.
fn hem_edge(state: &SheetState, b: &BendDomain, thickness: f64) -> Option<EdgeGeometry> {
    let c = &b.folded_embedding;
    let folded = state.charts.iter().any(|p| {
        p.domain == SheetDomainRef::Bend(b.id) && matches!(p.embedding, SheetEmbedding::Cylinder(_))
    });
    if !folded || !half_turn(c.angle_extent) {
        return None;
    }
    let front = if c.inner_is_front {
        c.inside_radius
    } else {
        c.inside_radius + thickness
    };
    let (first, last) = (b.axial_interval.first, b.axial_interval.last);
    let start = add(c.centre, scale(c.axis, first.min(last)));
    let origin = add(start, scale(c.radial_start, front));
    let (sin, cos) = c.angle_extent.sin_cos();
    let radial = add(scale(c.radial_start, cos), scale(c.angular_direction, sin));
    Some(EdgeGeometry {
        origin,
        e: c.axis,
        width: (last - first).abs(),
        wall_origin: add(start, scale(radial, front)),
        wall_normal: if c.inner_is_front {
            scale(radial, -1.0)
        } else {
            radial
        },
        wall_x: sub(scale(c.angular_direction, cos), scale(c.radial_start, sin)),
        thickness,
        tangent_line: origin,
        into_bend: c.angular_direction,
        bend: Some(c.clone()),
    })
}

/// The hem of the sheet that a new hem on an edge of `panel` meets at its end
/// `own.1`: one on the next edge of an outside corner whose leg the new one's,
/// `length` long and square, would lie on.
pub(super) fn beside<K: Kernel>(
    kernel: &K,
    state: &SheetState,
    panel: PanelId,
    thickness: f64,
    own: (&EdgeGeometry, End),
    length: f64,
) -> Result<Option<Standing>, String> {
    let (g, end) = own;
    for b in &state.bends {
        let SheetDomainRef::Panel(leg) = b.moving.domain else {
            continue;
        };
        if b.stationary.domain != SheetDomainRef::Panel(panel) {
            continue;
        }
        let Some(geometry) = hem_edge(state, b, thickness) else {
            continue;
        };
        let met = [End::Start, End::End]
            .into_iter()
            .find(|at| norm(sub(geometry.point(*at), g.point(end))) <= MEET);
        let Some(at) = met else {
            continue;
        };
        // The legs' metal overlaps in height.
        let apart = dot(g.wall_normal, sub(geometry.root(), g.root())).abs();
        if !outside_corner(own, (&geometry, at))
            || dot(g.wall_normal, geometry.wall_normal) < 1.0 - 1e-9
            || apart >= thickness - TOLERANCE
        {
            continue;
        }
        let patch = chart(state, leg)?;
        let (frame, _) = plane(patch)?;
        let to_chart = |along: f64, out: f64| {
            let p = add(g.wall_origin, add(scale(g.e, along), scale(g.wall_x, out)));
            let p = sub(p, frame.origin);
            [dot(p, frame.x_axis), dot(p, frame.y_axis)]
        };
        let mut square = vec![
            to_chart(0.0, 0.0),
            to_chart(g.width, 0.0),
            to_chart(g.width, length),
            to_chart(0.0, length),
        ];
        let turn = g2::cross(g2::sub(square[1], square[0]), g2::sub(square[2], square[1]));
        if turn < 0.0 {
            square.reverse();
        }
        let common = common_area(
            kernel,
            &TrimDomain {
                domain: patch.domain,
                regions: patch.regions.clone(),
                to_operation: Isometry2::IDENTITY,
            },
            &[polygon(FeatureUid(0), 0, &square)?],
        )?;
        if common > TOLERANCE {
            return Ok(Some(Standing {
                leg,
                geometry,
                end: at,
            }));
        }
    }
    Ok(None)
}

/// Whether the hem `d` on one whole edge meets a hem of the sheet at a corner
/// ([`beside`]): it is then built as a hem on several edges is. A hem that
/// cannot be placed does not; its own refusal says why.
pub(in crate::sheet::folded) fn meets_hem<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
) -> bool {
    let whole = d.boundaries.is_empty()
        && d.profile.is_none()
        && d.corner.is_none()
        && d.offsets.is_none()
        && d.width.is_none()
        && !d.run
        && !d.relieve_ends;
    if !whole || !folds_back(d) {
        return false;
    }
    let meets = || -> Result<bool, String> {
        let steps = flange_steps(d, rules)?;
        let [step] = steps[..] else {
            return Ok(false);
        };
        if step.wall <= 0.0 {
            return Ok(false);
        }
        let metrics = BendMetrics::past_half_turn(step.angle, Some(step.radius), rules)?;
        let tangent = metrics.offset(d.position)?;
        let g = EdgeGeometry::new(state, &d.boundary, tangent, &metrics)?;
        for end in [End::Start, End::End] {
            let met = beside(
                ctx.kernel,
                state,
                d.boundary.panel,
                rules.thickness,
                (&g, end),
                step.wall,
            )?;
            if met.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    };
    meets().unwrap_or(false)
}

/// Cuts the leg `leg` of a hem of the sheet to what `keep` leaves it, its
/// tool's curves numbered from `slot`. Its bend stays whole: where the cut
/// shortens the leg's root the seam between the two shortens with it, and the
/// rest of the bend's moving line is a free edge. A refusal paints `places`.
pub(super) fn cut_leg<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    thickness: f64,
    leg: PanelId,
    keep: &Keep,
    slot: u32,
    places: &[NoticePlace],
) -> Result<(), String> {
    let gone = || {
        at_corner(
            "At a corner the leg of the hem that is there already would be cut away whole; make \
             the Corner Gap smaller.",
            places,
        )
    };
    let domain = SheetDomainRef::Panel(leg);
    let patch = chart(state, leg)?;
    let (frame, parity) = plane(patch)?;
    let on_plane = scale(keep.normal, keep.offset);
    let cut = chart_cut(&frame, parity, thickness, on_plane, keep.normal).map_err(|_| gone())?;
    let tool = cut_region(ctx.uid, slot, cut, bounds(patch)?)?;
    let before = state.clone();
    trim(
        ctx,
        state,
        &[domain],
        SheetTrimOperation::Difference,
        &[tool],
        &[Isometry2::IDENTITY],
    )?;
    if chart(state, leg)?.regions.is_empty() {
        return Err(gone());
    }
    let mut joins = Vec::with_capacity(before.joins.len());
    for port in &before.joins {
        let first = port.first.boundary.domain == domain;
        if !first && port.second.boundary.domain != domain {
            joins.push(port.clone());
            continue;
        }
        let side = if first { &port.first } else { &port.second };
        let whole = cut::rebind(&before, state, side).map(|bound| {
            let mut port = port.clone();
            if first {
                port.first = bound;
            } else {
                port.second = bound;
            }
            port
        });
        joins.push(
            whole
                .or_else(|| cut::shortened(&before, state, port, first))
                .ok_or_else(gone)?,
        );
    }
    state.joins = joins;
    Ok(())
}

/// The strip of a hem's bend that runs on past its leg's root: from `fixed`
/// on the panel's side to `0..width` on the moving one, its ends straight
/// across the developed length `allowance` (curves `40` and `42`), the root's
/// stretch `root` of the moving line the curve `41` and the free stretches
/// before and after it `44` and `45` (each plus `base`).
pub(super) fn run_on_strip(
    feature: FeatureUid,
    base: u32,
    allowance: f64,
    fixed: [f64; 2],
    width: f64,
    root: [f64; 2],
) -> Result<MaterialRegion, String> {
    let corners = [
        ([0.0, fixed[0]], 40),
        ([allowance, 0.0], 44),
        ([allowance, root[0]], 41),
        ([allowance, root[1]], 45),
        ([allowance, width], 42),
        ([0.0, fixed[1]], 43),
    ];
    let segments = (0..corners.len())
        .map(|i| (corners[i], corners[(i + 1) % corners.len()].0))
        .filter(|((start, _), end)| g2::dist(*start, *end) > TOLERANCE)
        .map(|((start, slot), end)| SheetSegment {
            id: SheetCurveId::Generated {
                feature,
                slot: base + slot,
            },
            geometry: SegmentGeometry::Line { start, end },
        })
        .collect();
    MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
}
