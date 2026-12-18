// SPDX-License-Identifier: MIT
//! Corner Seam and Rip on an existing sheet (mitcad#3123; reference/sheet-metal.md,
//! "Corner Seam and Rip").
//!
//! Both edit flat faces' material charts, as Sheet Cut to a plane does
//! (`plane_trim.rs`): a sheet's walls are cut normal to their surfaces (as
//! a laser cuts them), so the sheet stays a sheet, its bends untouched, and
//! the Flat Pattern holds the new outlines.
//!
//! **Corner Seam.** Two walls (flat panels) that meet, or nearly meet, at a
//! corner, each picked by the end that faces the other. The corner's line
//! is where the planes of their outside surfaces meet (the surface of each
//! wall away from the other wall). Each wall keeps to a half-space
//! ([`Half`]):
//!
//! - Symmetric: neither wall runs over the other; each ends the gap short
//!   of the other wall's inside surface.
//! - Overlap: the first wall runs on to the second's outside surface,
//!   over its end; the second ends the gap short of the first's inside
//!   surface. Reverse Overlap swaps them.
//! - Miter: both end on the plane bisecting the corner, half the gap off
//!   it each way (Flange's Bisect mitre, mitcad#1872).
//!
//! A wall is cut on the straight line of its chart where the half-space's
//! plane meets the surface that reaches further past it
//! ([`super::plane_trim::chart_cut`]). With Extend Corner each wall first
//! runs on: its picked end swept towards the corner line, square to that
//! line in the wall's plane, past the seam, then cut back. Where the cut
//! reaches the wall's bend (mitcad#3378) the bend is trimmed with it: the
//! bend is developed into the wall's plane, as a Sheet Cut across bends
//! does (`cut.rs`), and the cut's line runs on across it up to its far
//! tangent line ([`across_bends`]), so the panel the bend leaves keeps its
//! material; where such a trimmed bend meets a bend of the other wall at a
//! corner of that panel, the rules' corner relief is cut there as a flange
//! cuts it ([`super::relief::flange_corner_reliefs`]). A seam that would
//! cut where a wall joins a flat face in its plane, through a bend that is
//! not round, or remove a wall or its whole bend is refused in words. The
//! seam is recorded as a corner gap of the sheet
//! ([`crate::sheet::SheetGap`]), which a later flange on several edges
//! mitres across (mitcad#2098).
//!
//! **Rip.** A slit through one flat face, the gap wide, removed from the
//! face's chart: along a sketch line on the face across its whole extent
//! (Face Extents), between the two ends of a sketch line (Point to Point:
//! an end on the outline runs out through it, an end inside the material
//! ends square there), or from a point of a straight edge of the face
//! square to that edge across the face (Single Point: a vertex, sketch
//! point or construction point taken square onto the edge, a place along
//! the edge picked on it, or the edge's middle, mitcad#3378). Flat faces between
//! the same two surfaces that the face touches (no port joins them) are
//! ripped with it, each in its own chart, so a rip along the line where
//! they meet leaves the gap between them. A rip beside the wall a closing
//! flange's Open corner ends on (mitcad#1410) cuts the closed section
//! free there. A rip must not cut into a bend or a registered seam of a
//! face, and must leave the sheet one piece.

use super::cut::developed_cut;
use super::plane_trim::{ChartCut, boundary_points, chart_cut, cut_region};
use super::relief::{flange_corner_reliefs, own_relief};
use super::*;
use crate::features::sheet_seam::{SheetCornerSeamDef, SheetRipDef, SheetRipMode, SheetSeamType};
use crate::notice::NoticePlace;
use mitcad_vec3::{add, cross, dot, norm, scale, sub};

type V3 = [f64; 3];

/// A half-space `normal . p >= offset` (`normal` a unit vector) that a
/// wall's material keeps to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Half {
    pub normal: V3,
    pub offset: f64,
}

/// A flat wall as the sheet has it: its front surface's frame, the unit
/// vector from its front to its back, its thickness, and a point in the
/// middle of its material.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wall {
    pub frame: SketchFrame,
    pub material: V3,
    pub thickness: f64,
    pub centre: V3,
}

/// The corner two walls meet at: a point of its line (where the planes of
/// their outside surfaces meet) and the line's direction, and per wall the
/// direction from the line into it (in its plane), a point of its outside
/// and of its inside surface, and its unit normal from the outside to the
/// inside surface.
#[derive(Debug, Clone, Copy)]
pub(super) struct Corner {
    pub point: V3,
    pub along: V3,
    pub inward: [V3; 2],
    pub outer: [V3; 2],
    pub inner: [V3; 2],
    pub toward: [V3; 2],
}

fn unit(a: V3) -> Option<V3> {
    let l = norm(a);
    (l > 1e-12).then(|| scale(a, 1.0 / l))
}

/// The corner of two walls, or why they make none.
pub(super) fn corner(walls: [&Wall; 2]) -> Result<Corner, &'static str> {
    let mut outer = [[0.0; 3]; 2];
    let mut inner = [[0.0; 3]; 2];
    let mut toward = [[0.0; 3]; 2];
    let mut normal = [[0.0; 3]; 2];
    for i in 0..2 {
        let (w, other) = (walls[i], walls[1 - i]);
        let n = w.frame.normal();
        // The back's offset along `n` from the front.
        let back = w.thickness * dot(w.material, n);
        let (near, far) = (back.min(0.0), back.max(0.0));
        // The outside surface is the one away from the other wall.
        let (out, inside, to) = if dot(sub(other.centre, w.frame.origin), n) > 0.0 {
            (near, far, n)
        } else {
            (far, near, scale(n, -1.0))
        };
        outer[i] = add(w.frame.origin, scale(n, out));
        inner[i] = add(w.frame.origin, scale(n, inside));
        toward[i] = to;
        normal[i] = n;
    }
    let u = cross(normal[0], normal[1]);
    let size = dot(u, u);
    if size < 1e-12 {
        return Err("the two walls are parallel, so they meet at no corner");
    }
    let (h0, h1) = (dot(normal[0], outer[0]), dot(normal[1], outer[1]));
    let point = scale(
        add(
            scale(cross(normal[1], u), h0),
            scale(cross(u, normal[0]), h1),
        ),
        1.0 / size,
    );
    let along = scale(u, 1.0 / size.sqrt());
    let mut inward = [[0.0; 3]; 2];
    for i in 0..2 {
        let mut d = unit(cross(normal[i], along)).ok_or("the two walls meet at no corner")?;
        let side = dot(sub(walls[i].centre, point), d);
        if side.abs() < 1e-9 {
            return Err("a wall's material lies on the corner's line");
        }
        if side < 0.0 {
            d = scale(d, -1.0);
        }
        inward[i] = d;
    }
    Ok(Corner {
        point,
        along,
        inward,
        outer,
        inner,
        toward,
    })
}

/// What each wall keeps to for a seam of `seam` with `gap` between the
/// walls, or why there is no such seam.
pub(super) fn halves(
    corner: &Corner,
    seam: SheetSeamType,
    gap: f64,
) -> Result<[Half; 2], &'static str> {
    // Wall `i` ends `gap` short of the surface of wall `j` at `surface`.
    let short_of = |i: usize, j: usize, surface: V3, gap: f64| -> Result<Half, &'static str> {
        let n = corner.toward[j];
        if dot(corner.inward[i], n) < 1e-6 {
            return Err(
                "the walls run side by side, so neither can end against the other; choose Miter",
            );
        }
        Ok(Half {
            normal: n,
            offset: dot(n, surface) + gap,
        })
    };
    match seam {
        SheetSeamType::Miter => {
            let n = unit(sub(corner.inward[0], corner.inward[1]))
                .ok_or("the two walls lie over each other")?;
            let at = dot(n, corner.point);
            Ok([
                Half {
                    normal: n,
                    offset: at + gap / 2.0,
                },
                Half {
                    normal: scale(n, -1.0),
                    offset: -at + gap / 2.0,
                },
            ])
        }
        SheetSeamType::Symmetric => Ok([
            short_of(0, 1, corner.inner[1], gap)?,
            short_of(1, 0, corner.inner[0], gap)?,
        ]),
        SheetSeamType::Overlap | SheetSeamType::ReverseOverlap => {
            if gap <= TOLERANCE {
                return Err(
                    "a wall that runs over the other needs a gap above 0 between them, or the \
                     walls would touch over a face",
                );
            }
            // `p` runs on to the outside surface of `q`, which ends the gap
            // short of the inside surface of `p`.
            let (p, q) = if seam == SheetSeamType::Overlap {
                (0, 1)
            } else {
                (1, 0)
            };
            let mut out = [
                short_of(p, q, corner.outer[q], 0.0)?,
                short_of(q, p, corner.inner[p], gap)?,
            ];
            if p == 1 {
                out.swap(0, 1);
            }
            Ok(out)
        }
    }
}

/// The quadrilateral (counter-clockwise) a wall gains running on to the
/// seam: its end `a`–`b` swept `length` along the unit chart direction `e`.
pub(super) fn swept(a: [f64; 2], b: [f64; 2], e: [f64; 2], length: f64) -> [[f64; 2]; 4] {
    let c = [b[0] + e[0] * length, b[1] + e[1] * length];
    let d = [a[0] + e[0] * length, a[1] + e[1] * length];
    let points = [a, b, c, d];
    let area: f64 = (0..4)
        .map(|i| {
            let (p, q) = (points[i], points[(i + 1) % 4]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    if area < 0.0 { [a, d, c, b] } else { points }
}

/// The slot a rip takes away: the rectangle `gap` wide about the segment
/// `from`–`to` of a chart, counter-clockwise.
pub(super) fn slot(from: [f64; 2], to: [f64; 2], gap: f64) -> Option<[[f64; 2]; 4]> {
    let d = [to[0] - from[0], to[1] - from[1]];
    let l = d[0].hypot(d[1]);
    if l <= TOLERANCE {
        return None;
    }
    // The left of the direction, half the gap.
    let w = [-d[1] / l * gap / 2.0, d[0] / l * gap / 2.0];
    Some([
        [from[0] - w[0], from[1] - w[1]],
        [to[0] - w[0], to[1] - w[1]],
        [to[0] + w[0], to[1] + w[1]],
        [from[0] + w[0], from[1] + w[1]],
    ])
}

/// Whether the segment `p`–`q` runs into the inside of the slot about
/// `from`–`to`, `half` wide each way (not merely along its sides or ends).
pub(super) fn crosses(from: [f64; 2], to: [f64; 2], half: f64, p: [f64; 2], q: [f64; 2]) -> bool {
    let d = [to[0] - from[0], to[1] - from[1]];
    let l = d[0].hypot(d[1]);
    if l <= TOLERANCE {
        return false;
    }
    let u = [d[0] / l, d[1] / l];
    let local = |x: [f64; 2]| {
        let r = [x[0] - from[0], x[1] - from[1]];
        (u[0] * r[0] + u[1] * r[1], u[0] * r[1] - u[1] * r[0])
    };
    let (s0, n0) = local(p);
    let (s1, n1) = local(q);
    // The part of the segment (0..1) inside each open band, clipped.
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    let mut band = |a: f64, b: f64, min: f64, max: f64| {
        // a + (b - a) t within (min, max).
        let slope = b - a;
        if slope.abs() < 1e-15 {
            if !(a > min && a < max) {
                hi = -1.0;
            }
            return;
        }
        let (t0, t1) = ((min - a) / slope, (max - a) / slope);
        let (t0, t1) = (t0.min(t1), t0.max(t1));
        lo = lo.max(t0);
        hi = hi.min(t1);
    };
    band(s0, s1, TOLERANCE, l - TOLERANCE);
    band(n0, n1, -half + TOLERANCE, half - TOLERANCE);
    hi - lo > 1e-12
}

/// Where a wall or face is painted: its front face.
fn panel_place(body: BodyUid, panel: PanelId) -> NoticePlace {
    crate::sheet::wall_place(SheetDomainRef::Panel(panel)).in_body(&body.to_string())
}

/// A refusal about faces of the sheet: the person reads `said`, the faces
/// are painted, agents read which ones.
fn about(body: BodyUid, panels: &[PanelId], said: &str) -> String {
    let named: Vec<String> = panels
        .iter()
        .map(|p| format!("panel {} slot {}", p.feature, p.slot))
        .collect();
    crate::notice::FeatureError::new(said)
        .with_places(panels.iter().map(|p| panel_place(body, *p)))
        .with_detail(format!("{}: {said}", named.join(", ")))
        .text()
}

/// The ports (seams to bends or other panels) of `domain`: each side's ends
/// in the domain's chart, and the domain on the other side.
fn ports_of(
    state: &SheetState,
    domain: SheetDomainRef,
) -> Vec<([f64; 2], [f64; 2], SheetDomainRef)> {
    state
        .joins
        .iter()
        .filter_map(|port| {
            let (side, other) = if port.first.boundary.domain == domain {
                (&port.first, &port.second)
            } else if port.second.boundary.domain == domain {
                (&port.second, &port.first)
            } else {
                return None;
            };
            let (p, q) = port_ends(state, side)?;
            Some((p, q, other.boundary.domain))
        })
        .collect()
}

/// The bends joined to a panel.
fn bends_of(state: &SheetState, panel: PanelId) -> Vec<BendId> {
    let mut out = Vec::new();
    for (_, _, other) in ports_of(state, SheetDomainRef::Panel(panel)) {
        if let SheetDomainRef::Bend(bend) = other
            && !out.contains(&bend)
        {
            out.push(bend);
        }
    }
    out
}

/// A round bend's cylinder.
fn cylinder(state: &SheetState, bend: BendId) -> Option<&CylinderEmbedding> {
    match &state
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Bend(bend))?
        .embedding
    {
        SheetEmbedding::Cylinder(c) => Some(c),
        _ => None,
    }
}

/// The convex polygon `points` (counter-clockwise) clipped to the points
/// `p` with `normal · p <= offset`; it stays counter-clockwise.
pub(super) fn clipped(points: &[[f64; 2]], normal: [f64; 2], offset: f64) -> Vec<[f64; 2]> {
    let side = |p: [f64; 2]| normal[0] * p[0] + normal[1] * p[1] - offset;
    let mut out: Vec<[f64; 2]> = Vec::new();
    let push = |p: [f64; 2], out: &mut Vec<[f64; 2]>| {
        if out
            .last()
            .is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-9)
        {
            out.push(p);
        }
    };
    for (i, &p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        let (sp, sq) = (side(p), side(q));
        if sp <= 0.0 {
            push(p, &mut out);
        }
        if (sp < 0.0 && sq > 0.0) || (sp > 0.0 && sq < 0.0) {
            let t = sp / (sp - sq);
            push(
                [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t],
                &mut out,
            );
        }
    }
    if out.len() > 1
        && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) <= 1e-9
    {
        out.pop();
    }
    out
}

/// The corners of the region a [`ChartCut`] takes away, as
/// [`cut_region`] makes it (a quadrilateral far larger than the chart of
/// bounds `min`, `max`, counter-clockwise, its third side on the cut's
/// line).
pub(super) fn cut_corners(cut: ChartCut, (min, max): ([f64; 2], [f64; 2])) -> Vec<[f64; 2]> {
    let [a, b] = cut.normal;
    let c = cut.offset;
    let reach = 1.0 + 10.0 * (min[0].abs() + min[1].abs() + max[0].abs() + max[1].abs() + c.abs());
    let q = [a * c, b * c];
    let at = |s: f64, u: f64| [q[0] + s * a + u * b, q[1] + s * b - u * a];
    vec![
        at(-reach, -reach),
        at(-reach, reach),
        at(0.0, reach),
        at(0.0, -reach),
    ]
}

/// What a wall's seam cut takes away when it reaches the wall's bends
/// (mitcad#3378): the region beyond the cut's line on the wall and across
/// each bend, in the wall's chart with the bends developed into its plane,
/// up to each bend's far tangent line (a bend's developed width, its
/// neutral radius times its angle, past the seam between the wall and the
/// bend), so the panel beyond keeps its material. `ports` are the wall's
/// seams to the bends, their ends in the wall's chart. Err: why it cannot.
pub(super) fn across_bends(
    corners: Vec<[f64; 2]>,
    regions: &[MaterialRegion],
    ports: &[([f64; 2], [f64; 2], f64)],
) -> Result<Vec<[f64; 2]>, &'static str> {
    let mut points = corners;
    for &(p, q, width) in ports {
        let along = [q[0] - p[0], q[1] - p[1]];
        let l = along[0].hypot(along[1]);
        if l <= TOLERANCE {
            continue;
        }
        // Away from the wall's material, beside the seam's middle.
        let mut out = [along[1] / l, -along[0] / l];
        let middle = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        let beside =
            |k: f64| on_material(regions, [middle[0] + out[0] * k, middle[1] + out[1] * k]);
        if beside(1e-3) && !beside(-1e-3) {
            out = [-out[0], -out[1]];
        } else if !beside(-1e-3) {
            return Err("the wall has no material beside the seam to its bend");
        }
        points = clipped(&points, out, out[0] * p[0] + out[1] * p[1] + width);
        if points.len() < 3 {
            return Err("the seam leaves nothing of the wall's end to cut");
        }
    }
    Ok(points)
}

/// A flat panel as a [`Wall`], with its chart.
fn wall_of(
    state: &SheetState,
    panel: PanelId,
    thickness: f64,
) -> Result<(Wall, MaterialParity), String> {
    let patch = chart(state, panel)?;
    let (frame, parity) = plane(patch)?;
    let points = boundary_points(patch)?;
    if points.is_empty() {
        return Err("a wall has no material".into());
    }
    let n = points.len() as f64;
    let middle = [
        points.iter().map(|p| p[0]).sum::<f64>() / n,
        points.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let material = scale(frame.normal(), parity.sign());
    Ok((
        Wall {
            frame,
            material,
            thickness,
            centre: add(frame.point(middle), scale(material, thickness / 2.0)),
        },
        parity,
    ))
}

/// The cut of a chart by a half-space through both surfaces.
fn cut_of(wall: &Wall, parity: MaterialParity, half: &Half) -> Result<ChartCut, f64> {
    chart_cut(
        &wall.frame,
        parity,
        wall.thickness,
        scale(half.normal, half.offset),
        half.normal,
    )
}

/// Corner Seam (mitcad#3123; see the module documentation).
pub(crate) fn corner_seam<K: Kernel>(
    d: &SheetCornerSeamDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let thickness = rules.thickness;
    let gap = d.gap.unwrap_or(thickness);
    let panels = [d.edges[0].panel, d.edges[1].panel];
    let refuse = |said: &str| about(d.body, &panels, said);
    let mut walls = Vec::new();
    let mut ends = Vec::new();
    for edge in &d.edges {
        let (wall, parity) = wall_of(&state, edge.panel, thickness).map_err(|_| {
            about(
                d.body,
                &[edge.panel],
                "a corner seam joins two flat walls; a picked edge is not on a flat wall",
            )
        })?;
        let (a, b) = line(boundary(&state, edge)?).map_err(|_| {
            about(
                d.body,
                &[edge.panel],
                "a corner seam needs a straight edge at the end of each wall",
            )
        })?;
        walls.push((wall, parity));
        ends.push((a, b));
    }
    let corner = corner([&walls[0].0, &walls[1].0]).map_err(refuse)?;
    let keep = halves(&corner, d.seam, gap).map_err(refuse)?;
    // The walls whose bends the seam trimmed, with those bends.
    let mut trimmed: Vec<(usize, Vec<BendId>)> = Vec::new();
    for i in 0..2 {
        let (wall, _) = &walls[i];
        let (a, b) = ends[i];
        let depth = |p: [f64; 2]| dot(sub(wall.frame.point(p), corner.point), corner.inward[i]);
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if depth(middle) > dot(sub(wall.centre, corner.point), corner.inward[i]) {
            return Err(about(
                d.body,
                &[panels[i]],
                "a picked edge is not the end of its wall that faces the other wall; pick the \
                 ends of the two walls at the corner",
            ));
        }
    }
    for i in 0..2 {
        let (wall, parity) = walls[i];
        let panel = panels[i];
        let domain = SheetDomainRef::Panel(panel);
        if d.extend {
            let (a, b) = ends[i];
            let towards = scale(corner.inward[i], -1.0);
            let e = [
                dot(towards, wall.frame.x_axis),
                dot(towards, wall.frame.y_axis),
            ];
            let size = e[0].hypot(e[1]);
            if size < 1e-9 {
                return Err(refuse("a wall cannot run on towards the other wall"));
            }
            let e = [e[0] / size, e[1] / size];
            let reach = [a, b]
                .into_iter()
                .map(|p| dot(sub(wall.frame.point(p), corner.point), corner.inward[i]))
                .fold(0.0_f64, f64::max);
            let length = reach + 4.0 * thickness + gap + 1.0;
            let gained = polygon(ctx.uid, 20 * i as u32, &swept(a, b, e, length))?;
            trim(
                ctx,
                &mut state,
                &[domain],
                SheetTrimOperation::Union,
                &[gained],
                &[Isometry2::IDENTITY],
            )?;
        }
        let patch = chart(&state, panel)?;
        let cut = match cut_of(&wall, parity, &keep[i]) {
            Ok(cut) => cut,
            Err(distance) if distance < -TOLERANCE => {
                return Err(refuse(
                    "the seam would remove a wall whole; make the gap smaller",
                ));
            }
            Err(_) => continue,
        };
        let reach = boundary_points(patch)?
            .into_iter()
            .map(|p| cut.depth(p))
            .fold(f64::NEG_INFINITY, f64::max);
        if reach <= TOLERANCE {
            if !d.extend {
                ctx.warn_at(
                    "a wall ends short of the seam, so the corner is wider than the gap; turn \
                     on Extend Corner to run the walls on to the seam",
                    vec![panel_place(d.body, panel)],
                );
            }
            continue;
        }
        // The seams of the wall the cut reaches: to its bends, which the
        // seam trims with it (mitcad#3378); a seam to a flat face beside
        // the wall in its plane it cannot cut.
        let mut bends = Vec::new();
        let mut reached = Vec::new();
        for (p, q, other) in ports_of(&state, domain) {
            if cut.depth(p).max(cut.depth(q)) <= TOLERANCE {
                continue;
            }
            let SheetDomainRef::Bend(bend) = other else {
                return Err(about(
                    d.body,
                    &[panel],
                    "the seam would cut across where a wall joins a flat face beside it in its \
                     plane; a corner seam trims the walls and their bends only",
                ));
            };
            let Some(c) = cylinder(&state, bend) else {
                return Err(about(
                    d.body,
                    &[panel],
                    "the seam would cut into a bend of a wall that is not a round bend; only \
                     round bends can be trimmed with the seam",
                ));
            };
            reached.push((p, q, c.neutral_radius * c.angle_extent));
            if !bends.contains(&bend) {
                bends.push(bend);
            }
        }
        if bends.is_empty() {
            let tool = cut_region(ctx.uid, 10 + 20 * i as u32, cut, bounds(patch)?)?;
            trim(
                ctx,
                &mut state,
                &[domain],
                SheetTrimOperation::Difference,
                &[tool],
                &[Isometry2::IDENTITY],
            )?;
            if chart(&state, panel)?.regions.is_empty() {
                return Err(refuse(
                    "the seam would remove a wall whole; make the gap smaller",
                ));
            }
            continue;
        }
        // The wall's end and its bends cut in one, with the bends developed
        // into the wall's plane, as a Sheet Cut across bends (`cut.rs`): the
        // cut's line runs on across each bend to its far tangent line.
        let corners = across_bends(cut_corners(cut, bounds(patch)?), &patch.regions, &reached)
            .map_err(|why| {
                about(
                    d.body,
                    &[panel],
                    &format!("the seam cannot trim a wall's bend: {why}"),
                )
            })?;
        let tool = polygon(ctx.uid, 10 + 20 * i as u32, &corners)?;
        let outcome = developed_cut(
            ctx,
            &state,
            thickness,
            panel,
            &bends,
            &[tool],
            "the corner seam",
        )?;
        if outcome.removed.contains(&domain) {
            return Err(refuse(
                "the seam would remove a wall whole; make the gap smaller",
            ));
        }
        if !outcome.removed.is_empty() {
            return Err(about(
                d.body,
                &[panel],
                "the seam would remove the whole bend that joins a wall to the rest of the \
                 sheet; make the gap smaller",
            ));
        }
        state = outcome.state;
        trimmed.push((i, bends));
    }
    // The rules' corner relief where a trimmed bend meets a bend of the
    // other wall (mitcad#3378), as a flange cuts it at its corners. Two
    // Flanges' bends have it already: the later Flange cut it where its
    // bend met the earlier one (`bends.rs`, `flange_edges.rs`), at the
    // same place, which the trim does not move.
    if !trimmed.is_empty() && rules.relieves_flange_corners() {
        let by_flange = |bend: BendId| {
            ctx.feature_entry(bend.feature)
                .is_ok_and(|entry| matches!(entry.def, crate::features::FeatureDef::SheetFlange(_)))
        };
        let mut corners: Vec<[BendId; 2]> = Vec::new();
        for (i, own) in &trimmed {
            let theirs = bends_of(&state, panels[1 - i]);
            for &a in own {
                if own_relief(ctx, a) {
                    continue;
                }
                for &b in &theirs {
                    let parallel = match (cylinder(&state, a), cylinder(&state, b)) {
                        (Some(p), Some(q)) => norm(cross(p.axis, q.axis)) < 1e-6,
                        _ => true,
                    };
                    if a == b
                        || parallel
                        || (by_flange(a) && by_flange(b))
                        || corners.iter().any(|c| c.contains(&a) && c.contains(&b))
                    {
                        continue;
                    }
                    corners.push([a, b]);
                }
            }
        }
        state = flange_corner_reliefs(ctx, state, &rules, &corners)?;
    }
    // The seam is a corner gap of the sheet (mitcad#2098), along the
    // corner's line as far as the picked ends reach.
    let along: Vec<f64> = (0..2)
        .flat_map(|i| {
            let (a, b) = ends[i];
            let frame = walls[i].0.frame;
            [a, b].map(|p| dot(sub(frame.point(p), corner.point), corner.along))
        })
        .collect();
    let (lo, hi) = along
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
            (lo.min(*t), hi.max(*t))
        });
    state
        .gaps
        .retain(|g| !(g.panels.contains(&panels[0]) && g.panels.contains(&panels[1])));
    state.gaps.push(crate::sheet::SheetGap {
        panels,
        line: [
            add(corner.point, scale(corner.along, lo)),
            add(corner.point, scale(corner.along, hi)),
        ],
        width: gap,
    });
    publish_pieces(ctx, state, &rules, Some("the corner seam"))
}

/// The chart point of `frame` under a point (projected on its plane).
fn to_chart(frame: &SketchFrame, p: V3) -> [f64; 2] {
    let d = sub(p, frame.origin);
    [dot(d, frame.x_axis), dot(d, frame.y_axis)]
}

/// Whether two flat panels lie in one plane with their material between
/// the same two surfaces (their fronts may be on either surface).
pub(super) fn same_slab(
    a: (&SketchFrame, MaterialParity),
    b: (&SketchFrame, MaterialParity),
    thickness: f64,
) -> bool {
    let n = a.0.normal();
    if dot(n, b.0.normal()).abs() < 1.0 - 1e-9 {
        return false;
    }
    let slab = |f: &SketchFrame, p: MaterialParity| {
        let front = dot(f.origin, n);
        let back = dot(add(f.origin, scale(f.normal(), p.sign() * thickness)), n);
        (front.min(back), front.max(back))
    };
    let ((a0, a1), (b0, b1)) = (slab(a.0, a.1), slab(b.0, b.1));
    (a0 - b0).abs() <= 1e-6 && (a1 - b1).abs() <= 1e-6
}

/// Whether a chart point lies on the material of the regions.
fn on_material(regions: &[MaterialRegion], p: [f64; 2]) -> bool {
    regions.iter().any(|r| crate::sheet::flat::contains(r, p))
}

/// The rip's centre line in the face's chart: from its start to its end.
fn rip_line<K: Kernel>(
    d: &SheetRipDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    (frame, parity, thickness, gap): (&SketchFrame, MaterialParity, f64, f64),
    reach: f64,
) -> Result<([f64; 2], [f64; 2]), String> {
    let patch = chart(state, d.panel)?;
    // How far an end on the outline runs out past it.
    let run_out = gap + 1.0;
    match d.mode {
        SheetRipMode::FaceExtents | SheetRipMode::PointToPoint => {
            let line = d
                .line
                .as_ref()
                .ok_or("this rip runs along a sketch line on the face")?;
            let sketch = ctx.sketch(line.sketch)?;
            let crate::sketch::geometry::Curve2::Line { a, b } =
                crate::features::sketch::curve_of(&sketch.solved, line.curve)
                    .ok_or("the rip's sketch line is unavailable")?
            else {
                return Err(about(
                    d.body,
                    &[d.panel],
                    "a rip runs along a straight sketch line",
                ));
            };
            let (world_a, world_b) = (sketch.frame.point(*a), sketch.frame.point(*b));
            // On the front or the back surface of the face.
            let material = scale(frame.normal(), parity.sign());
            let depth = |p: V3| dot(sub(p, frame.origin), material);
            let (da, db) = (depth(world_a), depth(world_b));
            let near = |x: f64, y: f64| (x - y).abs() <= 1e-6;
            if !near(da, db) || !(near(da, 0.0) || near(da, thickness)) {
                return Err(about(
                    d.body,
                    &[d.panel],
                    "the rip's sketch line is not on a surface of the face it rips",
                ));
            }
            let project = |p: V3| {
                let delta = sub(p, frame.origin);
                [dot(delta, frame.x_axis), dot(delta, frame.y_axis)]
            };
            let (a, b) = (project(world_a), project(world_b));
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l <= TOLERANCE {
                return Err(about(
                    d.body,
                    &[d.panel],
                    "the rip's sketch line has no length",
                ));
            }
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let at = |p: [f64; 2], s: f64| [p[0] + u[0] * s, p[1] + u[1] * s];
            Ok(if d.mode == SheetRipMode::FaceExtents {
                (at(a, -reach), at(b, reach))
            } else {
                // An end on (or off) the outline runs out through it; one
                // inside the material ends square there.
                let out = |p: [f64; 2], s: f64| !on_material(&patch.regions, at(p, s * 1e-3));
                (
                    if out(a, -1.0) { at(a, -run_out) } else { a },
                    if out(b, 1.0) { at(b, run_out) } else { b },
                )
            })
        }
        SheetRipMode::SinglePoint => {
            let edge = d.edge.as_ref().ok_or("a single point rip needs its edge")?;
            let (a, b) = line(boundary(state, edge)?).map_err(|_| {
                about(
                    d.body,
                    &[d.panel],
                    "a single point rip starts from a straight edge of the face",
                )
            })?;
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            // The rip's point (mitcad#3378): a picked point taken square
            // onto the edge, a place on the edge, or its middle.
            let from = match (&d.point, d.at) {
                (Some(point), _) => {
                    let p = to_chart(frame, ctx.point(point)?);
                    (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]
                }
                (None, Some(at)) => at * l,
                (None, None) => l / 2.0,
            };
            let s = from + d.offset.unwrap_or(0.0);
            if !(s > gap / 2.0 && s < l - gap / 2.0) {
                return Err(about(
                    d.body,
                    &[d.panel],
                    "the rip's point lies off its edge, or so near an end of it that the rip \
                     would not fit: pick a point on the edge, away from its ends, or change the \
                     offset",
                ));
            }
            let p = [a[0] + u[0] * s, a[1] + u[1] * s];
            // Square to the edge, into the material.
            let n = [-u[1], u[0]];
            let inside = |k: f64| on_material(&patch.regions, [p[0] + n[0] * k, p[1] + n[1] * k]);
            let n = if inside(1e-3) {
                n
            } else if inside(-1e-3) {
                [-n[0], -n[1]]
            } else {
                return Err(about(
                    d.body,
                    &[d.panel],
                    "no material of the face lies beside the rip's point on its edge",
                ));
            };
            Ok((
                [p[0] - n[0] * run_out, p[1] - n[1] * run_out],
                [p[0] + n[0] * reach, p[1] + n[1] * reach],
            ))
        }
    }
}

/// Rip (mitcad#3123; see the module documentation).
pub(crate) fn rip<K: Kernel>(
    d: &SheetRipDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let thickness = rules.thickness;
    let gap = d.gap.unwrap_or(thickness);
    let patch = chart(&state, d.panel)?.clone();
    let (frame, parity) = plane(&patch).map_err(|_| {
        about(
            d.body,
            &[d.panel],
            "a rip goes through a flat face of the sheet",
        )
    })?;
    let (min, max) = bounds(&patch)?;
    let reach = 1.0 + 10.0 * (min[0].abs() + min[1].abs() + max[0].abs() + max[1].abs());
    let (from, to) = rip_line(d, ctx, &state, (&frame, parity, thickness, gap), reach)?;
    if (to[0] - from[0]).hypot(to[1] - from[1]) <= TOLERANCE {
        return Err(about(d.body, &[d.panel], "the rip has no length"));
    }
    // The face and the flat faces in its plane, of the same material,
    // that it touches (no port joins them): each
    // with the rip's line in its own chart.
    let ends = |f: &SketchFrame| (to_chart(f, frame.point(from)), to_chart(f, frame.point(to)));
    let own = boundary_points(&patch)?;
    let mut lines = vec![(d.panel, ends(&frame))];
    for other in &state.charts {
        let SheetDomainRef::Panel(id) = other.domain else {
            continue;
        };
        if id == d.panel {
            continue;
        }
        let Ok((f, p)) = plane(other) else {
            continue;
        };
        if !same_slab((&frame, parity), (&f, p), thickness) {
            continue;
        }
        let touches = boundary_points(other)?.into_iter().any(|q| {
            let q = to_chart(&frame, f.point(q));
            own.iter().any(|v| (v[0] - q[0]).hypot(v[1] - q[1]) <= 1e-6)
        });
        if touches {
            lines.push((id, ends(&f)));
        }
    }
    let domains: Vec<SheetDomainRef> = lines
        .iter()
        .map(|(p, _)| SheetDomainRef::Panel(*p))
        .collect();
    let ripped: Vec<PanelId> = lines.iter().map(|(p, _)| *p).collect();
    // No seam to a bend or another panel may be cut.
    for (panel, (a, b)) in &lines {
        if ports_of(&state, SheetDomainRef::Panel(*panel))
            .iter()
            .any(|(p, q, _)| crosses(*a, *b, gap / 2.0, *p, *q))
        {
            return Err(about(
                d.body,
                &ripped,
                "the rip would cut into a bend or a seam of the face to the rest of the sheet; \
                 rip only the flat material of a face",
            ));
        }
    }
    let area = |state: &SheetState| -> Result<f64, String> {
        let mut sum = 0.0;
        for domain in &domains {
            for region in &state
                .charts
                .iter()
                .find(|p| p.domain == *domain)
                .ok_or("a ripped face is unavailable")?
                .regions
            {
                sum += super::develop::region_area(region)?;
            }
        }
        Ok(sum)
    };
    let before = area(&state)?;
    for (k, (panel, (a, b))) in lines.iter().enumerate() {
        let corners =
            slot(*a, *b, gap).ok_or_else(|| about(d.body, &[*panel], "the rip has no length"))?;
        let tool = polygon(ctx.uid, 10 * k as u32, &corners)?;
        trim(
            ctx,
            &mut state,
            &[SheetDomainRef::Panel(*panel)],
            SheetTrimOperation::Difference,
            &[tool],
            &[Isometry2::IDENTITY],
        )?;
    }
    if domains.iter().any(|domain| {
        state
            .charts
            .iter()
            .find(|p| p.domain == *domain)
            .is_none_or(|p| p.regions.is_empty())
    }) {
        return Err(about(
            d.body,
            &ripped,
            "the rip would remove a face whole; make the gap smaller",
        ));
    }
    if before - area(&state)? <= 1e-9 {
        return Err(about(
            d.body,
            &ripped,
            "the rip does not cross the material of the face",
        ));
    }
    publish_pieces(ctx, state, &rules, Some("the rip"))
}

#[cfg(test)]
#[path = "seam_tests.rs"]
mod tests;
