// SPDX-License-Identifier: MIT
//! Sheet Cut to a plane (mitcad#2675): the free ends of flat faces trimmed
//! to a plane through their own thickness.
//!
//! Each selected panel is cut along one straight line of its chart, so its
//! new wall stands at right angles to the material, as a laser cuts it, and
//! the line lies where the plane meets the surface that reaches further
//! past it: what the panel keeps lies on the plane's kept side on both its
//! front and its back. On a wall inclined to the plane one surface's edge
//! lies on the plane and the other's short of it by the thickness times the
//! cosine of the angle between the wall and the plane's normal; a wall at
//! right angles to the plane is cut on the plane on both. The cut is a
//! domain edit of the panel's chart, so the sheet stays valid and its Flat
//! Pattern holds the new outline. The first scope trims free ends only: a
//! line that would reach the panel's bend (or any seam to the rest of the
//! sheet) or take the whole panel is refused.

use super::*;
use crate::features::sheet_cut::SheetCutDef;
use crate::notice::NoticePlace;
use mitcad_vec3::{dot, norm, scale, sub};

/// The half-plane of a panel's chart that a trim takes away: the points
/// `p` with `normal · p < offset`, `normal` a unit vector of the chart
/// (the direction into the kept material).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChartCut {
    pub normal: [f64; 2],
    pub offset: f64,
}

impl ChartCut {
    /// How far `p` lies inside the part taken away (negative: kept).
    pub fn depth(&self, p: [f64; 2]) -> f64 {
        self.offset - (self.normal[0] * p[0] + self.normal[1] * p[1])
    }
}

/// Where a panel is cut so that its material keeps to the side of the
/// plane through `point` that `keep` (a unit normal) points to on both its
/// surfaces. The panel's chart lies on `frame` (the front surface), its
/// back a thickness along `parity`'s side of the frame's normal. `Err`
/// with the distance (along `keep`, negative: past the plane) at which the
/// whole panel lies when it is parallel to the plane: no line cuts it.
pub(crate) fn chart_cut(
    frame: &SketchFrame,
    parity: MaterialParity,
    thickness: f64,
    point: [f64; 3],
    keep: [f64; 3],
) -> Result<ChartCut, f64> {
    let (a, b) = (dot(keep, frame.x_axis), dot(keep, frame.y_axis));
    // The front keeps `keep · q >= keep · point`; the back lies a thickness
    // along `sign * normal` from it, so the surface that reaches further
    // past the plane sets the line.
    let across = thickness * parity.sign() * dot(keep, frame.normal());
    let c = dot(keep, sub(point, frame.origin)) + (-across).max(0.0);
    let size = a.hypot(b);
    if size < 1e-12 {
        return Err(-c);
    }
    Ok(ChartCut {
        normal: [a / size, b / size],
        offset: c / size,
    })
}

/// Points of a panel's boundary, enough to tell which side of a line its
/// material lies on: the ends of straight pieces, samples along curved
/// ones.
pub(crate) fn boundary_points(patch: &SheetPatch) -> Result<Vec<[f64; 2]>, String> {
    let mut points = Vec::new();
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        let steps: u32 = match edge.curve.geometry {
            SegmentGeometry::Line { .. } => 1,
            _ => 32,
        };
        let (first, last) = (edge.curve.range.first, edge.curve.range.last);
        for k in 0..=steps {
            let t = first + (last - first) * f64::from(k) / f64::from(steps);
            points.push(edge.curve.point(t)?);
        }
    }
    Ok(points)
}

/// The region a [`ChartCut`] takes away, as a quadrilateral far larger
/// than the panel (its bounds `min`, `max`), counter-clockwise, its curves
/// numbered `slot` on; the side on the cut's line is its third curve.
pub(crate) fn cut_region(
    feature: FeatureUid,
    slot: u32,
    cut: ChartCut,
    (min, max): ([f64; 2], [f64; 2]),
) -> Result<MaterialRegion, String> {
    let [a, b] = cut.normal;
    let c = cut.offset;
    let reach = 1.0 + 10.0 * (min[0].abs() + min[1].abs() + max[0].abs() + max[1].abs() + c.abs());
    let q = [a * c, b * c];
    let at = |s: f64, u: f64| [q[0] + s * a + u * b, q[1] + s * b - u * a];
    polygon(
        feature,
        slot,
        &[
            at(-reach, -reach),
            at(-reach, reach),
            at(0.0, reach),
            at(0.0, -reach),
        ],
    )
}

/// Where a selected panel is painted: its front face.
fn panel_place(body: BodyUid, panel: PanelId) -> NoticePlace {
    crate::sheet::wall_place(SheetDomainRef::Panel(panel)).in_body(&body.to_string())
}

/// The refusal about one selected panel: the person reads `said`, the
/// panel is painted, agents read which one.
fn about_panel(body: BodyUid, panel: PanelId, said: &str) -> String {
    crate::notice::placed(
        said,
        panel_place(body, panel),
        format!("panel {} slot {}: {said}", panel.feature, panel.slot),
    )
}

/// The refusal of a plane that leaves a selected panel nothing.
const WHOLE: &str = "the plane would remove a selected face whole; Sheet Cut to a plane trims only \
                     the free ends of flat faces, so turn Flip to keep the face's side of the \
                     plane, or pick another plane";

/// Sheet Cut to a plane (mitcad#2675; see the module documentation).
pub(crate) fn plane_trim<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let reference = d
        .plane
        .as_ref()
        .ok_or("a sheet cut to a plane needs its plane")?;
    if d.panels.is_empty() {
        return Err("a sheet cut to a plane needs the flat faces to trim".into());
    }
    let datum = ctx.plane(reference)?;
    let normal = datum.normal();
    let length = norm(normal);
    if length <= 1e-12 {
        return Err("the plane has no normal".into());
    }
    // The plane's normal points to the side taken away, `flip` the other.
    let side = if d.flip { 1.0 } else { -1.0 };
    let keep = scale(normal, side / length);
    let (mut state, rules) = read(ctx, d.body)?;
    let thickness = rules.thickness;
    for (k, panel) in d.panels.iter().enumerate() {
        let patch = chart(&state, *panel)?;
        let (frame, parity) = plane(patch)?;
        let cut = match chart_cut(&frame, parity, thickness, datum.origin, keep) {
            Ok(cut) => cut,
            Err(distance) if distance < -TOLERANCE => {
                return Err(about_panel(d.body, *panel, WHOLE));
            }
            Err(_) => {
                ctx.warn_at(
                    "a selected face lies parallel to the plane on its kept side; it stays as it \
                     is",
                    vec![panel_place(d.body, *panel)],
                );
                continue;
            }
        };
        let reach = boundary_points(patch)?
            .into_iter()
            .map(|p| cut.depth(p))
            .fold(f64::NEG_INFINITY, f64::max);
        if reach <= TOLERANCE {
            ctx.warn_at(
                "the plane does not reach the material of a selected face; it stays as it is",
                vec![panel_place(d.body, *panel)],
            );
            continue;
        }
        // Only a free end is trimmed: no seam of the panel (its bend, or a
        // panel it is joined to) may lie in the part taken away.
        let domain = SheetDomainRef::Panel(*panel);
        for port in &state.joins {
            let (side, other) = if port.first.boundary.domain == domain {
                (&port.first, &port.second)
            } else if port.second.boundary.domain == domain {
                (&port.second, &port.first)
            } else {
                continue;
            };
            let Some((p, q)) = port_ends(&state, side) else {
                continue;
            };
            if cut.depth(p).max(cut.depth(q)) > TOLERANCE {
                return Err(about_panel(
                    d.body,
                    *panel,
                    match other.boundary.domain {
                        SheetDomainRef::Bend(_) => {
                            "the plane would cut into the bend of a selected face; Sheet Cut to a \
                             plane trims only the free ends of flat faces, so pick a plane that \
                             leaves the bend whole, or turn Flip to keep the bend's side of it"
                        }
                        SheetDomainRef::Panel(_) => {
                            "the plane would cut where a selected face joins the rest of the \
                             sheet; Sheet Cut to a plane trims only the free ends of flat faces"
                        }
                    },
                ));
            }
        }
        let tool = cut_region(ctx.uid, 10 * k as u32, cut, bounds(patch)?)?;
        trim(
            ctx,
            &mut state,
            &[domain],
            SheetTrimOperation::Difference,
            &[tool],
            &[Isometry2::IDENTITY],
        )?;
        if chart(&state, *panel)?.regions.is_empty() {
            return Err(about_panel(d.body, *panel, WHOLE));
        }
    }
    publish_pieces(ctx, state, &rules, None)
}

#[cfg(test)]
#[path = "plane_trim_tests.rs"]
mod tests;
