// SPDX-License-Identifier: MIT
//! What an Extrude Join's material in a flat face's plane gives up to stay
//! sheet metal (mitcad#5177), before the adapter unites it with the face:
//!
//! - material that fills a relief of a bend leaving a face of the plane, or
//!   runs on past a bend's end beside it, becomes the face's less that
//!   relief: the sheet rules' corner reliefs and the bends' reliefs are cut
//!   from it again where a Flange cuts them
//!   (`folded::relief::{corner_relief_tools, bend_relief_tools}`);
//! - where it runs into another wall with no bend between them (it lies on
//!   one side of that wall's thickness and touches its material), it is
//!   ripped from that wall by the sheet's corner gap, the sheet's thickness
//!   as Corner Seam's default: cut back square to its own face so that its
//!   front and back stay the gap short of the wall, and the place is
//!   recorded as a corner gap of the sheet (mitcad#2098), as Convert to
//!   Sheet Metal's rips and Corner Seam record theirs.
//!
//! Only the added material is cut; the sheet before the Join keeps all its
//! material. The body becomes the re-derived sheet, which must be the
//! Join's result less what was cut ([`expected`]).

use super::*;
use crate::sheet::folded::develop::region_area;
use mitcad_vec3::{add, cross, scale, unit};

/// How near (mm) the added material must come to a wall's surface to run
/// into it: well under the import's geometric tolerance (0.01 mm), well
/// over the kernel's.
const TOUCH: f64 = 1e-4;

/// The generated curves of what a Join's material gives up start here, far
/// from the outline's own numbers (`regions`, `added_regions`,
/// `settled_regions`).
pub(super) const FIRST_SLOT: u32 = 2_000_000;

/// The remark of a Join whose material ran into another wall and was
/// ripped from it.
pub(super) const RIPPED: &str = "The added material runs into another wall of the sheet with no \
                                 bend between them: it is ripped from that wall by the sheet's \
                                 corner gap, the sheet's thickness, so the body stays sheet metal.";

/// The remark of a Join whose material filled a bend's relief.
pub(super) const RELIEVED: &str = "The added material fills a relief beside a bend: the relief is \
                                   cut again, so the body stays sheet metal.";

/// A place where a Join's material was ripped from a wall.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rip {
    /// The wall it ran into.
    pub wall: PanelId,
    /// The line where it touched the wall, in the folded sheet.
    pub line: [V3; 2],
    /// A point of the material kept beside the gap, in the chart of the
    /// plane's lead face: the face it was united with holds it.
    pub beside: [f64; 2],
}

/// What a Join's material in one plane gave up.
#[derive(Debug, Default)]
pub(super) struct GivenUp {
    /// The regions cut from it, in the chart of the plane's lead face.
    pub tools: Vec<MaterialRegion>,
    /// Where it was ripped from walls.
    pub rips: Vec<Rip>,
    /// Whether a relief was cut again.
    pub relieved: bool,
}

/// The material `added` (regions in the chart of `stationary`, the lead
/// face of its plane) that an Extrude Join adds to `state`, less the
/// reliefs it fills and the corner gaps from the walls it runs into (see
/// the module notes). `added` is left as it was where nothing is cut or the
/// kernel cannot cut it; all of it may go (material that only filled a
/// relief). `slot` numbers the kept curves the trim makes; `tool_slot` the
/// cut regions' curves.
#[allow(clippy::too_many_arguments)]
pub(super) fn give_up<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
    stationary: &SheetPatch,
    added: &mut Vec<MaterialRegion>,
    slot: &mut u32,
    tool_slot: &mut u32,
) -> GivenUp {
    let SheetEmbedding::Plane {
        front_frame,
        front_to_back_sign,
    } = &stationary.embedding
    else {
        return GivenUp::default();
    };
    let f = front_frame.normal().map(|v| v * front_to_back_sign.sign());
    let thickness = rules.thickness;
    let gap = thickness;
    let mut given = GivenUp::default();
    // The faces of the plane and the domains a bend joins to one of them.
    let mut plane: Vec<(PanelId, Isometry2)> = Vec::new();
    for patch in &state.charts {
        if let SheetDomainRef::Panel(id) = patch.domain
            && let Ok(map) = planar_map(&patch.embedding, &stationary.embedding)
        {
            plane.push((id, map));
        }
    }
    let bent = bent_to(state, &plane.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    // The reliefs it fills.
    for &(panel, map) in &plane {
        let mut found =
            crate::sheet::folded::bend_relief_tools(ctx, state, rules, panel, tool_slot);
        found.extend(crate::sheet::folded::corner_relief_tools(
            ctx, state, rules, panel, tool_slot,
        ));
        for tool in mapped_regions(&found, map) {
            // (Measured only: its curves take no numbers from the kept ones.)
            let mut scratch = *slot;
            if common_area(ctx, stationary.domain, added, &tool, &mut scratch) > SQUARE_MINIMUM_AREA
            {
                given.tools.push(tool);
                given.relieved = true;
            }
        }
    }
    // The walls it runs into.
    for region in added.iter() {
        for wall in &state.charts {
            let SheetDomainRef::Panel(id) = wall.domain else {
                continue;
            };
            if plane.iter().any(|(p, _)| *p == id) || bent.contains(&id) {
                continue;
            }
            let Some((cut, rip)) = rip_from(front_frame, f, (thickness, gap), region, wall, id)
            else {
                continue;
            };
            let Ok(tool) = crate::sheet::folded::polygon(ctx.uid, *tool_slot, &cut) else {
                continue;
            };
            *tool_slot += cut.len() as u32 + 1;
            given.tools.push(tool);
            given.rips.push(rip);
        }
    }
    if given.tools.is_empty() {
        return given;
    }
    // Cut, one region at a time.
    let mut kept = added.clone();
    for tool in &given.tools {
        let Ok(next) = cut_from(ctx, stationary.domain, &kept, tool, slot) else {
            return GivenUp::default();
        };
        kept = next;
    }
    // (All of it may go: material that only filled a relief, or lay within
    // the gap. The sheet is then as it was.)
    *added = kept;
    given
}

/// The faces a bend joins to one of the faces `plane`.
fn bent_to(state: &SheetState, plane: &[PanelId]) -> Vec<PanelId> {
    let mut out = Vec::new();
    for bend in &state.bends {
        let seamed: Vec<PanelId> = state
            .joins
            .iter()
            .filter_map(|p| {
                let (a, b) = (p.first.boundary.domain, p.second.boundary.domain);
                match (a, b) {
                    (SheetDomainRef::Bend(id), SheetDomainRef::Panel(panel))
                    | (SheetDomainRef::Panel(panel), SheetDomainRef::Bend(id))
                        if id == bend.id =>
                    {
                        Some(panel)
                    }
                    _ => None,
                }
            })
            .collect();
        if seamed.iter().any(|p| plane.contains(p)) {
            out.extend(seamed);
        }
    }
    out
}

/// The area `regions` (in the chart of `domain`) share with `tool`; zero
/// where the kernel cannot tell.
fn common_area<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    regions: &[MaterialRegion],
    tool: &MaterialRegion,
    slot: &mut u32,
) -> f64 {
    if regions.is_empty() {
        return 0.0;
    }
    let Ok(common) = ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
        operation: SheetTrimOperation::Intersection,
        domains: &[TrimDomain {
            domain,
            regions: regions.to_vec(),
            to_operation: Isometry2::IDENTITY,
        }],
        tools: std::slice::from_ref(tool),
        seams: &[],
        tolerance: TOLERANCE,
    }) else {
        return 0.0;
    };
    let mut area = 0.0;
    for d in &common.domains {
        if let Ok(found) = settled_regions(ctx.uid, slot, &d.regions) {
            for r in &found {
                area += region_area(r).unwrap_or(0.0);
            }
        }
    }
    area
}

/// `regions` (in the chart of `domain`) less `tool`: their curves keep
/// their identities, the tool's curves are the tool's; slivers are dropped.
fn cut_from<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    domain: SheetDomainRef,
    regions: &[MaterialRegion],
    tool: &MaterialRegion,
    slot: &mut u32,
) -> Result<Vec<MaterialRegion>, Failure> {
    if regions.is_empty() {
        return Ok(Vec::new());
    }
    let result = kernel(ctx.kernel.sheet_trim_domain(&SheetTrimSpec {
        operation: SheetTrimOperation::Difference,
        domains: &[TrimDomain {
            domain,
            regions: regions.to_vec(),
            to_operation: Isometry2::IDENTITY,
        }],
        tools: std::slice::from_ref(tool),
        seams: &[],
        tolerance: TOLERANCE,
    }))?;
    let mut out = Vec::new();
    for d in &result.domains {
        for region in kept_regions(ctx.uid, slot, &d.regions)? {
            if region_area(&region)? > SQUARE_MINIMUM_AREA {
                out.push(region);
            }
        }
    }
    Ok(out)
}

/// A trim's result regions with every curve's identity kept: the trimmed
/// regions' own and the tool's; a curve of neither gets a generated one.
fn kept_regions(
    feature: FeatureUid,
    slot: &mut u32,
    regions: &[TrimRegion],
) -> Result<Vec<MaterialRegion>, String> {
    let mut out = Vec::new();
    for r in regions {
        let mut loops = Vec::new();
        for l in &r.loops {
            let mut edges = Vec::new();
            for e in &l.edges {
                let piece = e
                    .lineage
                    .first()
                    .map(|s| match &s.source {
                        TrimSource::Domain { boundary } => boundary.piece.clone(),
                        TrimSource::Tool { piece } => piece.clone(),
                    })
                    .unwrap_or_else(|| {
                        *slot += 1;
                        CurvePieceRef {
                            curve: SheetCurveId::Generated {
                                feature,
                                slot: 1_000_000 + *slot,
                            },
                            piece: 0,
                        }
                    });
                edges.push(MaterialEdge {
                    piece,
                    curve: e.curve.clone(),
                });
            }
            loops.push(MaterialLoop { edges });
        }
        let mut region = MaterialRegion { loops };
        crate::sheet::folded::develop::orient(&mut region)?;
        out.push(region);
    }
    Ok(out)
}

/// Points along the curves of a region's loops, in its chart.
fn samples(region: &MaterialRegion) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for edge in region.loops.iter().flat_map(|l| &l.edges) {
        let (a, b) = (edge.curve.range.first, edge.curve.range.last);
        for k in 0..=8 {
            if let Ok(p) = edge.curve.point(a + (b - a) * f64::from(k) / 8.0) {
                out.push(p);
            }
        }
    }
    out
}

/// Where the added material `region` (in the chart of the face whose
/// front surface is `frame`, `f` its direction from front to back, the
/// sheet `thickness` thick) runs into the wall `wall` (the face `id`): the
/// region to cut from it (a convex polygon, counter-clockwise) and the
/// rip; none where it does not run into that wall from one side.
///
/// It runs into the wall where all of it lies on one side of the wall's
/// thickness and some of it touches the wall's surface on that side over
/// the wall's material. What is cut lies past the line, square to its own
/// face, beyond which its front or back would come nearer to that surface
/// than `gap`.
pub(super) fn rip_from(
    frame: &crate::profile::SketchFrame,
    f: V3,
    (thickness, gap): (f64, f64),
    region: &MaterialRegion,
    wall: &SheetPatch,
    id: PanelId,
) -> Option<(Vec<[f64; 2]>, Rip)> {
    let SheetEmbedding::Plane {
        front_frame: other,
        front_to_back_sign,
    } = &wall.embedding
    else {
        return None;
    };
    let n = frame.normal();
    let m = other.normal();
    if dot(n, m).abs() > 1.0 - 1e-6 {
        return None;
    }
    // Heights from the wall's front surface towards its back.
    let towards = m.map(|v| v * front_to_back_sign.sign());
    let height = |p: V3| dot(sub(p, other.origin), towards);
    let chart = samples(region);
    let on_front = |p: [f64; 2]| {
        add(
            frame.origin,
            add(scale(frame.x_axis, p[0]), scale(frame.y_axis, p[1])),
        )
    };
    let points: Vec<V3> = chart
        .iter()
        .flat_map(|p| {
            let q = on_front(*p);
            [q, add(q, scale(f, thickness))]
        })
        .collect();
    if points.is_empty() {
        return None;
    }
    let low = points
        .iter()
        .map(|p| height(*p))
        .fold(f64::INFINITY, f64::min);
    let high = points
        .iter()
        .map(|p| height(*p))
        .fold(f64::NEG_INFINITY, f64::max);
    // Before the wall's front surface (towards it: +1), or behind its back
    // (-1); the surface it touches.
    let (side, near) = if high.abs() <= TOUCH {
        (1.0, 0.0)
    } else if (low - thickness).abs() <= TOUCH {
        (-1.0, thickness)
    } else {
        return None;
    };
    let on_wall = |p: V3| {
        let d = sub(p, other.origin);
        let at = [dot(d, other.x_axis), dot(d, other.y_axis)];
        let e = 1e-2;
        [-e, 0.0, e].iter().any(|u| {
            [-e, 0.0, e].iter().any(|v| {
                wall.regions
                    .iter()
                    .any(|r| crate::sheet::flat::contains(r, [at[0] + u, at[1] + v]))
            })
        })
    };
    let touching: Vec<V3> = points
        .iter()
        .copied()
        .filter(|p| (height(*p) - near).abs() <= TOUCH && on_wall(*p))
        .collect();
    if touching.is_empty() {
        return None;
    }
    // The line: side * height of the front point (u, v) is
    // side * (c + a u + b v), of the back point that plus side * d; both
    // must stay at most side * near - gap.
    let c = dot(sub(frame.origin, other.origin), towards);
    let (a, b) = (dot(frame.x_axis, towards), dot(frame.y_axis, towards));
    let d = thickness * dot(f, towards);
    let (na, nb) = (side * a, side * b);
    let length = na.hypot(nb);
    if length < 1e-9 {
        return None;
    }
    let normal = [na / length, nb / length];
    let offset = (side * near - gap - side * c - (side * d).max(0.0)) / length;
    // What lies past it, within the region's bounds and a margin.
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &chart {
        for i in 0..2 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    let margin = 2.0 * (thickness + gap) + 1.0;
    let corners = [
        [min[0] - margin, min[1] - margin],
        [max[0] + margin, min[1] - margin],
        [max[0] + margin, max[1] + margin],
        [min[0] - margin, max[1] + margin],
    ];
    let cut = clipped(&corners, normal, offset);
    if cut.len() < 3 {
        return None;
    }
    // The line where it touched the wall, along the two faces' common
    // direction.
    let along = unit(cross(n, m))?;
    let key = |p: &V3| dot(*p, along);
    let first = touching
        .iter()
        .copied()
        .min_by(|p, q| key(p).total_cmp(&key(q)))?;
    let last = touching
        .iter()
        .copied()
        .max_by(|p, q| key(p).total_cmp(&key(q)))?;
    // The kept material beside the gap: the middle of the contact on the
    // line, a little back from it.
    let middle = scale(
        touching.iter().fold([0.0; 3], |s, p| add(s, *p)),
        1.0 / touching.len() as f64,
    );
    let r = sub(middle, frame.origin);
    let at = [dot(r, frame.x_axis), dot(r, frame.y_axis)];
    let back = normal[0] * at[0] + normal[1] * at[1] - offset + 1e-2;
    let beside = [at[0] - back * normal[0], at[1] - back * normal[1]];
    Some((
        cut,
        Rip {
            wall: id,
            line: [first, last],
            beside,
        },
    ))
}

/// The convex polygon `polygon` (counter-clockwise) cut to where
/// `normal . p >= offset`, counter-clockwise, without repeated corners.
pub(super) fn clipped(polygon: &[[f64; 2]], normal: [f64; 2], offset: f64) -> Vec<[f64; 2]> {
    let side = |p: [f64; 2]| normal[0] * p[0] + normal[1] * p[1] - offset;
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut push = |p: [f64; 2]| {
        if out
            .last()
            .is_none_or(|q: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9)
        {
            out.push(p);
        }
    };
    for k in 0..polygon.len() {
        let (p, q) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            let t = sp / (sp - sq);
            push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    while out.len() > 1 {
        let (p, q) = (out[0], out[out.len() - 1]);
        if (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9 {
            break;
        }
        out.pop();
    }
    out
}

/// The Join's result `shape` less what its material gave up (`cut`, each
/// a region and the chart it lies in): the result with the material of
/// each region through the sheet's `thickness` taken away, except what the
/// body `before` the Join had there.
pub(super) fn expected<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    thickness: f64,
    before: &K::Shape,
    shape: &K::Shape,
    cut: &[SheetPatch],
) -> Result<K::Shape, Failure> {
    use crate::kernel::BooleanOp;
    let mut out = shape.clone();
    for patch in cut {
        let prism = kernel(ctx.kernel.sheet_shape(
            &SheetShapeSpec {
                thickness,
                patches: std::slice::from_ref(patch),
                ports: &[],
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        ))?;
        for solid in &prism.solids {
            // The prism less the body before: only added material goes.
            let less = kernel(ctx.kernel.boolean(BooleanOp::Cut, &[&solid.shape], before))?;
            let tools: Vec<K::Shape> = if less.touched.first() == Some(&false) {
                vec![solid.shape.clone()]
            } else {
                less.pieces.into_iter().map(|p| p.shape).collect()
            };
            for tool in &tools {
                let next = kernel(ctx.kernel.boolean(BooleanOp::Cut, &[&out], tool))?;
                match next.pieces.as_slice() {
                    [one] => out = one.shape.clone(),
                    [] if next.touched.first() == Some(&false) => {}
                    _ => {
                        return Err(Failure::Reason(
                            "what the added material gives up to stay sheet metal splits the body"
                                .into(),
                        ));
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_clipped_to_a_half_plane() {
        let square = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let half = clipped(&square, [1.0, 0.0], 1.0);
        assert_eq!(half, vec![[1.0, 0.0], [4.0, 0.0], [4.0, 4.0], [1.0, 4.0]]);
        // Through a corner: no corner twice.
        let corner = clipped(&square, [1.0, 0.0], 0.0);
        assert_eq!(corner.len(), 4);
        // Past it: nothing.
        assert!(clipped(&square, [1.0, 0.0], 5.0).is_empty());
    }

    /// A wall's chart: the plane y = 2 (front), material towards +y
    /// (y in [2, 4]), x in [-100, 10], z in [4, 32].
    fn wall() -> SheetPatch {
        let frame = crate::profile::SketchFrame {
            origin: [0.0, 2.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        // The frame's normal is x cross z = -y: material along +y is the
        // negative side.
        let region =
            crate::sheet::folded::rectangle(FeatureUid(9), 0, [-100.0, 4.0], [10.0, 32.0]).unwrap();
        SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: FeatureUid(9),
                slot: 0,
            }),
            regions: vec![region],
            embedding: SheetEmbedding::Plane {
                front_frame: frame,
                front_to_back_sign: MaterialParity::Negative,
            },
        }
    }

    /// A flange wall's front plane x = 4 (chart (u, v) at (4, u, v)),
    /// material towards -x.
    fn face() -> (crate::profile::SketchFrame, V3) {
        (
            crate::profile::SketchFrame {
                origin: [4.0, 0.0, 0.0],
                x_axis: [0.0, 1.0, 0.0],
                y_axis: [0.0, 0.0, 1.0],
            },
            [-1.0, 0.0, 0.0],
        )
    }

    fn id() -> PanelId {
        PanelId {
            feature: FeatureUid(9),
            slot: 0,
        }
    }

    #[test]
    fn material_up_to_a_wall_is_cut_back_the_gap_from_it() {
        let (frame, f) = face();
        // y in [-10, 2], z in [4, 32]: touches the wall's front y = 2.
        let region =
            crate::sheet::folded::rectangle(FeatureUid(10), 0, [-10.0, 4.0], [2.0, 32.0]).unwrap();
        let (cut, rip) = rip_from(&frame, f, (2.0, 2.0), &region, &wall(), id()).unwrap();
        // Everything past y = 0 goes.
        let low = cut.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        assert!((low - 0.0).abs() < 1e-9, "{cut:?}");
        assert_eq!(rip.wall, id());
        // The contact along z at y = 2.
        for p in rip.line {
            assert!((p[1] - 2.0).abs() < 1e-9, "{rip:?}");
        }
        assert!((rip.beside[0] + 0.01).abs() < 1e-9, "{rip:?}");
    }

    #[test]
    fn material_clear_of_a_wall_or_beside_its_material_is_not_cut() {
        let (frame, f) = face();
        // 1 mm short of the wall.
        let short =
            crate::sheet::folded::rectangle(FeatureUid(10), 0, [-10.0, 4.0], [1.0, 32.0]).unwrap();
        assert!(rip_from(&frame, f, (2.0, 2.0), &short, &wall(), id()).is_none());
        // Touching the wall's plane where the wall has no material (z past
        // its top).
        let above =
            crate::sheet::folded::rectangle(FeatureUid(10), 0, [-10.0, 40.0], [2.0, 60.0]).unwrap();
        assert!(rip_from(&frame, f, (2.0, 2.0), &above, &wall(), id()).is_none());
        // Into the wall's thickness: not from one side.
        let into =
            crate::sheet::folded::rectangle(FeatureUid(10), 0, [-10.0, 4.0], [3.0, 32.0]).unwrap();
        assert!(rip_from(&frame, f, (2.0, 2.0), &into, &wall(), id()).is_none());
    }
}
