// SPDX-License-Identifier: MIT
//! Thickness-normal sheet Cut across bends (mitcad#208, production form
//! mitcad#209).
//!
//! The named bends are developed while the fixed panel stays in place; every
//! chart in that panel's plane is trimmed by the tool regions in one
//! operation whose seams are the registered ports, so a contour crossing a
//! tangent line splits both sides of the seam at the same axial position.
//! Charts keep their coordinates, so restoring the input configuration only
//! restores the embeddings: the cut is folded with the material. A domain the
//! tools cover completely is removed with its ports and bend record; material
//! the cut disconnects becomes several bodies ([`super::publish_pieces`]).
//! Corner reliefs ([`super::relief`]) are the same operation with generated
//! tool contours.

use mitcad_vec3::{add, sub};

use super::develop::{bend_record, domain_label, loop_area, planar_map, reconfigure};
use super::*;
use crate::features::sheet_cut::SheetCutDef;
use mitcad_vec3::dot;
use std::collections::BTreeMap;

/// A trimmed edge before its identity is settled.
struct Pending {
    token: u32,
    edge: MaterialEdge,
    record: CurveLineage,
}

/// What [`settle`] installed.
pub(crate) struct Settled {
    /// The piece of each result edge token, for the trim's seam ports.
    pub tokens: BTreeMap<(SheetDomainRef, u32), CurvePieceRef>,
    /// Domains the tools covered completely; their charts are removed.
    pub removed: BTreeSet<SheetDomainRef>,
    /// Whether any boundary of the result comes from a tool.
    pub used_tools: bool,
}

/// Replaces the regions of every trimmed domain, keeps each fragment's proven
/// aliases, numbers fragments of one curve so every boundary piece of a chart
/// is unique, and keeps exteriors counter-clockwise. A domain without
/// material left is removed from the charts and reported.
pub(crate) fn settle(
    state: &mut SheetState,
    inputs: &[TrimDomain],
    result: &SheetTrimResult,
) -> Result<Settled, String> {
    if result.domains.len() != inputs.len() {
        return Err("sheet trim omitted a requested material domain".into());
    }
    let input_lineage = state.lineage.clone();
    let mut settled = Settled {
        tokens: BTreeMap::new(),
        removed: BTreeSet::new(),
        used_tools: false,
    };
    for output in &result.domains {
        let input = inputs
            .iter()
            .find(|d| d.domain == output.domain)
            .ok_or("sheet trim returned ambiguous domain membership")?;
        if output.regions.is_empty() {
            settled.removed.insert(output.domain);
            continue;
        }
        let mut regions: Vec<Vec<Vec<Pending>>> = Vec::new();
        for r in &output.regions {
            let mut loops = Vec::new();
            for l in &r.loops {
                let mut edges = Vec::new();
                for edge in &l.edges {
                    if edge.lineage.is_empty() {
                        return Err("sheet trim returned a boundary without provenance".into());
                    }
                    let mut aliases: Vec<_> = edge
                        .lineage
                        .iter()
                        .map(|s| match &s.source {
                            TrimSource::Domain { boundary } => boundary.piece.clone(),
                            TrimSource::Tool { piece } => {
                                settled.used_tools = true;
                                piece.clone()
                            }
                        })
                        .collect();
                    canonical_aliases(&mut aliases);
                    let piece = aliases[0].clone();
                    for source in &edge.lineage {
                        if let TrimSource::Domain { boundary } = &source.source {
                            aliases.extend(inherited_aliases(
                                &input_lineage,
                                boundary.domain,
                                &input.regions,
                                &boundary.piece,
                                source.span,
                                None,
                            )?);
                        }
                    }
                    canonical_aliases(&mut aliases);
                    edges.push(Pending {
                        token: edge.token,
                        edge: MaterialEdge {
                            piece: piece.clone(),
                            curve: edge.curve.clone(),
                        },
                        record: CurveLineage {
                            boundary: BoundaryPieceRef {
                                domain: output.domain,
                                piece,
                            },
                            curve_generation: String::new(),
                            aliases,
                            sources: edge.lineage.clone(),
                        },
                    });
                }
                loops.push(edges);
            }
            regions.push(loops);
        }
        // Fragments of one curve get distinct piece numbers, ordered by their
        // midpoints: a reference to the curve alone is then ambiguous, as it
        // must be. (Lines come back with their own normalized parameters.)
        #[allow(clippy::type_complexity)]
        let mut by_curve: BTreeMap<String, Vec<(f64, f64, usize, usize, usize)>> = BTreeMap::new();
        for (r, loops) in regions.iter().enumerate() {
            for (l, edges) in loops.iter().enumerate() {
                for (e, p) in edges.iter().enumerate() {
                    let range = p.edge.curve.range;
                    let mid = p.edge.curve.point((range.first + range.last) / 2.0)?;
                    by_curve
                        .entry(serde_json::to_string(&p.edge.piece.curve).expect("curve id"))
                        .or_default()
                        .push((mid[0], mid[1], r, l, e));
                }
            }
        }
        for fragments in by_curve.values_mut() {
            let pieces: BTreeSet<u32> = fragments
                .iter()
                .map(|(_, _, r, l, e)| regions[*r][*l][*e].edge.piece.piece)
                .collect();
            if pieces.len() == fragments.len() {
                continue;
            }
            fragments.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            for (k, (_, _, r, l, e)) in fragments.iter().enumerate() {
                let p = &mut regions[*r][*l][*e];
                p.edge.piece.piece = k as u32;
                p.record.boundary.piece.piece = k as u32;
                if !p.record.aliases.contains(&p.edge.piece) {
                    p.record.aliases.push(p.edge.piece.clone());
                    canonical_aliases(&mut p.record.aliases);
                }
            }
        }
        let mut settled_regions = Vec::new();
        for loops in regions {
            let mut settled_loops = Vec::new();
            for (index, mut edges) in loops.into_iter().enumerate() {
                let mut material = MaterialLoop {
                    edges: edges.iter().map(|p| p.edge.clone()).collect(),
                };
                if (loop_area(&material)? > 0.0) != (index == 0) {
                    material.edges.reverse();
                    edges.reverse();
                    for e in &mut material.edges {
                        e.curve.range = e.curve.range.reversed();
                    }
                }
                for (p, edge) in edges.into_iter().zip(&material.edges) {
                    let mut record = p.record;
                    record.curve_generation = CurveLineage::generation(&edge.curve);
                    state.lineage.push(record);
                    settled
                        .tokens
                        .insert((output.domain, p.token), edge.piece.clone());
                }
                settled_loops.push(material);
            }
            settled_regions.push(MaterialRegion {
                loops: settled_loops,
            });
        }
        state
            .charts
            .iter_mut()
            .find(|p| p.domain == output.domain)
            .ok_or("sheet trim returned an unknown material domain")?
            .regions = settled_regions;
    }
    let removed = &settled.removed;
    state.charts.retain(|p| !removed.contains(&p.domain));
    state
        .lineage
        .retain(|l| !removed.contains(&l.boundary.domain));
    Ok(settled)
}

fn port_side(
    tokens: &BTreeMap<(SheetDomainRef, u32), CurvePieceRef>,
    axial: ParamSpan,
    side: &TrimEndpointSpan,
) -> Result<ShapePortSide, String> {
    let piece = tokens
        .get(&(side.domain, side.edge_token))
        .ok_or("a trimmed seam refers to an unknown boundary")?
        .clone();
    let scale = (axial.last - axial.first) / (side.range.last - side.range.first);
    if !scale.is_finite() || scale == 0.0 {
        return Err("a trimmed seam has a degenerate parameter map".into());
    }
    Ok(ShapePortSide {
        boundary: BoundaryPieceRef {
            domain: side.domain,
            piece,
        },
        span: side.range,
        axial: AxialMap {
            offset: axial.first - scale * side.range.first,
            scale,
        },
    })
}

/// A seam outside the cut must survive whole. The trim returns lines with
/// their own normalized parameters, so the seam's ends are found again on
/// the settled boundary of the same piece and its span and axial map are
/// rebuilt for them; a boundary the cut shortened or split is refused.
pub(super) fn rebind(
    before: &SheetState,
    after: &SheetState,
    side: &ShapePortSide,
) -> Option<ShapePortSide> {
    let edges = |state: &SheetState| -> Vec<MaterialEdge> {
        state
            .charts
            .iter()
            .filter(|p| p.domain == side.boundary.domain)
            .flat_map(|p| &p.regions)
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
            .filter(|e| e.piece.curve == side.boundary.piece.curve)
            .cloned()
            .collect()
    };
    let old: Vec<_> = edges(before)
        .into_iter()
        .filter(|e| {
            let (lo, hi) = (
                e.curve.range.first.min(e.curve.range.last),
                e.curve.range.first.max(e.curve.range.last),
            );
            e.piece == side.boundary.piece
                && side.span.first.min(side.span.last) >= lo - 1e-9
                && side.span.first.max(side.span.last) <= hi + 1e-9
        })
        .collect();
    let [old] = old.as_slice() else {
        return None;
    };
    let (p0, p1) = (
        old.curve.point(side.span.first).ok()?,
        old.curve.point(side.span.last).ok()?,
    );
    // Fragments of the same curve elsewhere in the chart may have been
    // renumbered; the seam is found again by position on any of them.
    for edge in edges(after) {
        let SegmentGeometry::Line { start, end } = edge.curve.geometry else {
            continue;
        };
        let d = crate::sketch::geometry::sub(end, start);
        let len = crate::sketch::geometry::dot(d, d);
        let at = |p: [f64; 2]| {
            crate::sketch::geometry::dot(crate::sketch::geometry::sub(p, start), d) / len
        };
        let (t0, t1) = (at(p0), at(p1));
        let (lo, hi) = (
            edge.curve.range.first.min(edge.curve.range.last),
            edge.curve.range.first.max(edge.curve.range.last),
        );
        let on = |t: f64, p: [f64; 2]| {
            t >= lo - 1e-9
                && t <= hi + 1e-9
                && edge
                    .curve
                    .point(t)
                    .is_ok_and(|q| crate::sketch::geometry::dist(p, q) <= TOLERANCE)
        };
        if len > 0.0 && on(t0, p0) && on(t1, p1) {
            let a0 = side.axial.offset + side.axial.scale * side.span.first;
            let a1 = side.axial.offset + side.axial.scale * side.span.last;
            let scale = (a1 - a0) / (t1 - t0);
            return Some(ShapePortSide {
                boundary: BoundaryPieceRef {
                    domain: side.boundary.domain,
                    piece: edge.piece.clone(),
                },
                span: ParamSpan {
                    first: t0,
                    last: t1,
                },
                axial: AxialMap {
                    offset: a0 - scale * t0,
                    scale,
                },
            });
        }
    }
    None
}

/// A seam to material outside the cut plane whose side in the plane the
/// cut shortened (mitcad#280: a cut ending on the seam's line, removing
/// material on the cut side only): the seam over the one stretch of its
/// line that boundary still has, the other side's boundary keeping the rest
/// as a free edge. None when the boundary no longer lies along the seam in
/// one stretch.
pub(super) fn shortened(
    before: &SheetState,
    after: &SheetState,
    port: &ShapePort,
    cut_first: bool,
) -> Option<ShapePort> {
    use crate::sketch::geometry::{dist, dot, sub};
    let (cut, other) = if cut_first {
        (&port.first, &port.second)
    } else {
        (&port.second, &port.first)
    };
    // The other side lies outside the cut plane: it must be unchanged.
    let regions = |s: &SheetState| {
        s.charts
            .iter()
            .find(|p| p.domain == other.boundary.domain)
            .map(|p| p.regions.clone())
    };
    if regions(before).is_none() || regions(before) != regions(after) {
        return None;
    }
    let old = before
        .charts
        .iter()
        .filter(|p| p.domain == cut.boundary.domain)
        .flat_map(|p| &p.regions)
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .find(|e| e.piece == cut.boundary.piece)?;
    let (p0, p1) = (
        old.curve.point(cut.span.first).ok()?,
        old.curve.point(cut.span.last).ok()?,
    );
    let d = sub(p1, p0);
    let len = dot(d, d);
    if len <= 0.0 {
        return None;
    }
    let s = |q: [f64; 2]| dot(sub(q, p0), d) / len;
    let off = |q: [f64; 2]| {
        let t = s(q);
        dist(q, [p0[0] + t * d[0], p0[1] + t * d[1]])
    };
    let axial = |side: &ShapePortSide, t: f64| side.axial.offset + side.axial.scale * t;
    let (a0, a1) = (axial(cut, cut.span.first), axial(cut, cut.span.last));
    let mut found = None;
    for edge in after
        .charts
        .iter()
        .filter(|p| p.domain == cut.boundary.domain)
        .flat_map(|p| &p.regions)
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .filter(|e| e.piece.curve == cut.boundary.piece.curve)
    {
        let SegmentGeometry::Line { start, end } = edge.curve.geometry else {
            continue;
        };
        let (q0, q1) = (
            edge.curve.point(edge.curve.range.first).ok()?,
            edge.curve.point(edge.curve.range.last).ok()?,
        );
        if off(q0) > TOLERANCE || off(q1) > TOLERANCE {
            continue;
        }
        let (lo, hi) = (s(q0).min(s(q1)).max(0.0), s(q0).max(s(q1)).min(1.0));
        if hi - lo <= 1e-9 {
            continue;
        }
        if found.is_some() {
            return None;
        }
        // The edge's own parameters at the stretch's ends.
        let e = sub(end, start);
        let t = |s: f64| {
            let q = [p0[0] + s * d[0], p0[1] + s * d[1]];
            dot(sub(q, start), e) / dot(e, e)
        };
        let (t_lo, t_hi) = (t(lo), t(hi));
        let (x_lo, x_hi) = (a0 + (a1 - a0) * lo, a0 + (a1 - a0) * hi);
        let scale = (x_hi - x_lo) / (t_hi - t_lo);
        let cut_side = ShapePortSide {
            boundary: BoundaryPieceRef {
                domain: cut.boundary.domain,
                piece: edge.piece.clone(),
            },
            span: ParamSpan {
                first: t_lo,
                last: t_hi,
            },
            axial: AxialMap {
                offset: x_lo - scale * t_lo,
                scale,
            },
        };
        let param = |x: f64| (x - other.axial.offset) / other.axial.scale;
        let other_side = ShapePortSide {
            span: ParamSpan {
                first: param(x_lo),
                last: param(x_hi),
            },
            ..other.clone()
        };
        let interval = if port.axial_interval.first <= port.axial_interval.last {
            ParamSpan {
                first: x_lo.min(x_hi),
                last: x_lo.max(x_hi),
            }
        } else {
            ParamSpan {
                first: x_lo.max(x_hi),
                last: x_lo.min(x_hi),
            }
        };
        let (first, second) = if cut_first {
            (cut_side, other_side)
        } else {
            (other_side, cut_side)
        };
        found = Some(ShapePort {
            token: port.token,
            axial_interval: interval,
            first,
            second,
        });
    }
    found
}

/// The result of [`developed_cut`]: the input configuration with the cut
/// material, possibly disconnected.
pub(crate) struct CutOutcome {
    pub state: SheetState,
    pub removed: BTreeSet<SheetDomainRef>,
    pub used_tools: bool,
}

/// Removes `tools` (regions in the chart coordinates of `stationary`) from
/// every chart in that panel's plane once `open` bends are developed, then
/// restores the input configuration. `what` names the operation in errors.
pub(crate) fn developed_cut<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    thickness: f64,
    stationary: PanelId,
    open: &[BendId],
    tools: &[MaterialRegion],
    what: &str,
) -> Result<CutOutcome, String> {
    let mut targets = BTreeMap::new();
    for bend in open {
        bend_record(state, *bend, thickness)?;
        targets.insert(*bend, true);
    }
    let mut work = state.clone();
    reconfigure(&mut work, thickness, stationary, &targets)?;
    let fixed_embedding = chart(&work, stationary)?.embedding.clone();
    // Every chart developed into the fixed plane is cut in one operation.
    let domains: Vec<TrimDomain> = work
        .charts
        .iter()
        .filter_map(|p| {
            planar_map(&p.embedding, &fixed_embedding)
                .ok()
                .map(|to_operation| TrimDomain {
                    domain: p.domain,
                    regions: p.regions.clone(),
                    to_operation,
                })
        })
        .collect();
    let inside = |domain: SheetDomainRef| domains.iter().any(|d| d.domain == domain);
    let seams: Vec<TrimSeam> = work
        .joins
        .iter()
        .filter(|p| inside(p.first.boundary.domain) && inside(p.second.boundary.domain))
        .map(|p| {
            let side = |s: &ShapePortSide| TrimSeamSide {
                boundary: s.boundary.clone(),
                span: s.span,
                axial: s.axial,
            };
            TrimSeam {
                token: p.token,
                first: side(&p.first),
                second: side(&p.second),
                axial_interval: p.axial_interval,
            }
        })
        .collect();
    let result = ctx
        .kernel
        .sheet_trim_domain(&SheetTrimSpec {
            operation: SheetTrimOperation::Difference,
            domains: &domains,
            tools,
            seams: &seams,
            tolerance: TOLERANCE,
        })
        .map_err(|e| e.to_string())?;
    let before = work.clone();
    let settled = settle(&mut work, &domains, &result)?;
    if work.charts.is_empty() {
        return Err(format!("{what} removes all material of the sheet"));
    }
    // A seam to material outside the cut plane must survive whole: cutting it
    // needs that bend opened as well.
    let mut joins = Vec::new();
    for port in work
        .joins
        .iter()
        .filter(|p| !(inside(p.first.boundary.domain) && inside(p.second.boundary.domain)))
    {
        let rebound = match (
            rebind(&before, &work, &port.first),
            rebind(&before, &work, &port.second),
        ) {
            (Some(first), Some(second)) => Some(ShapePort {
                first,
                second,
                ..port.clone()
            }),
            // The cut ends on the seam and shortened it on the cut side
            // only (mitcad#280): the rest of the other side's boundary
            // becomes a free edge.
            _ => shortened(&before, &work, port, inside(port.first.boundary.domain)),
        };
        let Some(rebound) = rebound else {
            let (cut, folded) = if inside(port.first.boundary.domain) {
                (port.first.boundary.domain, port.second.boundary.domain)
            } else {
                (port.second.boundary.domain, port.first.boundary.domain)
            };
            return Err(format!(
                "{what} reaches the seam between {} and {}; open {} for it",
                domain_label(cut),
                domain_label(folded),
                match folded {
                    SheetDomainRef::Bend(_) => "that bend",
                    SheetDomainRef::Panel(_) => "the bend between them",
                }
            ));
        };
        joins.push(rebound);
    }
    let first_token = joins.iter().map(|p| p.token).max().map_or(0, |v| v + 1);
    for (next, port) in (first_token..).zip(&result.ports) {
        joins.push(ShapePort {
            token: next,
            axial_interval: port.axial_interval,
            first: port_side(&settled.tokens, port.axial_interval, &port.first)?,
            second: port_side(&settled.tokens, port.axial_interval, &port.second)?,
        });
    }
    work.joins = joins;
    for message in result.diagnostics {
        ctx.warn(message);
    }
    // Restore the input configuration: only embeddings change. A bend whose
    // material is gone loses its record and any open state with it.
    for patch in &mut work.charts {
        patch.embedding = state
            .charts
            .iter()
            .find(|p| p.domain == patch.domain)
            .ok_or("the cut changed the material domains")?
            .embedding
            .clone();
    }
    let removed = &settled.removed;
    work.bends = state
        .bends
        .iter()
        .filter(|b| !removed.contains(&SheetDomainRef::Bend(b.id)))
        .cloned()
        .collect();
    work.opened
        .retain(|o| !removed.contains(&SheetDomainRef::Bend(o.bend)));
    work.opened_panels
        .retain(|o| !removed.contains(&SheetDomainRef::Panel(o.panel)));
    Ok(CutOutcome {
        state: work,
        removed: settled.removed,
        used_tools: settled.used_tools,
    })
}

/// The cut's profiles, each sketch's regions once in its own coordinates
/// with the sketch's frame.
fn sketch_regions<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<Vec<(SketchFrame, Vec<MaterialRegion>)>, String> {
    let mut sketches: Vec<FeatureUid> = d.profiles.iter().map(|p| p.sketch).collect();
    sketches.sort();
    sketches.dedup();
    let mut found = Vec::new();
    for sketch_uid in sketches {
        // Another component's sketch through its link (mitcad#3553).
        let link = crate::features::extrude::sketch_link(&d.profiles, sketch_uid);
        let sketch = ctx.linked_sketch(sketch_uid, link)?;
        // A changed sketch keeps resolving the regions as extrusions do
        // (all pieces of a split one, with a warning; mitcad#407; a stored
        // piece inside an area found whole left out, mitcad#4410), so a
        // dimension edit that changes adjacency keeps the cut.
        let mine = d.profiles.iter().filter(|p| p.sketch == sketch_uid);
        let mut regions = Vec::new();
        for region in found_profiles_of(ctx, &sketch, sketch_uid, mine)? {
            regions.push(MaterialRegion::from_legacy(&sheet_region(
                sketch_uid, &region,
            ))?);
        }
        found.push((sketch.frame, regions));
    }
    Ok(found)
}

/// The cut profiles in the chart coordinates of the fixed panel. Each
/// sketch lies on that panel or in a plane parallel to it, at any offset
/// (mitcad#4772): its profiles are projected along the panel's normal (with
/// the bends developed the panel does not move, so its input chart serves).
fn sketch_tools(
    sketches: &[(SketchFrame, Vec<MaterialRegion>)],
    stationary: PanelId,
    state: &SheetState,
) -> Result<Vec<MaterialRegion>, String> {
    let (frame, _) = plane(chart(state, stationary)?)?;
    let mut tools = Vec::new();
    for (sketch, regions) in sketches {
        let Some(to_chart) = sketch_parallel_map(*sketch, frame) else {
            return Err(
                "the cut's sketch is not parallel to the face it cuts: draw it on that \
                        face or on a plane parallel to it"
                    .into(),
            );
        };
        tools.extend(mapped_regions(regions, to_chart));
    }
    Ok(tools)
}

/// Maps a sketch on either material surface of a panel into its chart.
pub(super) fn sketch_surface_map(
    sketch: SketchFrame,
    panel: SketchFrame,
    parity: MaterialParity,
    thickness: f64,
) -> Option<Isometry2> {
    let offset = dot(sub(sketch.origin, panel.origin), panel.normal()) * parity.sign();
    if offset.abs() > 1e-6 && (offset - thickness).abs() > 1e-6 {
        return None;
    }
    sketch_parallel_map(sketch, panel)
}

/// Maps a sketch on a panel's plane or on any plane parallel to it, in
/// front of the panel, behind it or between its surfaces (mitcad#4772),
/// into the panel's chart: its points projected along the panel's normal.
/// None when the sketch is not parallel to the panel.
pub(super) fn sketch_parallel_map(sketch: SketchFrame, panel: SketchFrame) -> Option<Isometry2> {
    if dot(sketch.normal(), panel.normal()).abs() < 1.0 - 1e-9 {
        return None;
    }
    let origin = sub(sketch.origin, panel.origin);
    let uv = |v| [dot(v, panel.x_axis), dot(v, panel.y_axis)];
    Some(Isometry2 {
        origin: uv(origin),
        x_axis: uv(sketch.x_axis),
        y_axis: uv(sketch.y_axis),
    })
}

/// The bends of `open` each fixed panel of a cut with two faces develops
/// (mitcad#4772): each bend goes with the panel nearer to it through the
/// sheet's `seams` (counted in material domains crossed), with the first
/// on a tie or where neither reaches it. A channel's two flanges each take
/// the bend that joins it to the web.
pub(super) fn bends_by_panel(
    seams: &[(SheetDomainRef, SheetDomainRef)],
    first: PanelId,
    second: PanelId,
    open: &[BendId],
) -> (Vec<BendId>, Vec<BendId>) {
    let steps = |from: PanelId| -> BTreeMap<SheetDomainRef, usize> {
        let start = SheetDomainRef::Panel(from);
        let mut seen = BTreeMap::from([(start, 0usize)]);
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            let next_step = seen[&at] + 1;
            for (a, b) in seams {
                let next = if *a == at {
                    *b
                } else if *b == at {
                    *a
                } else {
                    continue;
                };
                if let std::collections::btree_map::Entry::Vacant(e) = seen.entry(next) {
                    e.insert(next_step);
                    queue.push_back(next);
                }
            }
        }
        seen
    };
    let (from_first, from_second) = (steps(first), steps(second));
    let mut sides = (Vec::new(), Vec::new());
    for bend in open {
        let domain = SheetDomainRef::Bend(*bend);
        match (from_first.get(&domain), from_second.get(&domain)) {
            (None, Some(_)) => sides.1.push(*bend),
            (Some(a), Some(b)) if b < a => sides.1.push(*bend),
            _ => sides.0.push(*bend),
        }
    }
    sides
}

/// How a hole's axis, `depth` deep from its start (None: through all),
/// passes a panel parallel to the one it starts on (mitcad#5234).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PanelCrossing {
    /// The panel's material lies behind the start or past the depth.
    Missed,
    /// The axis goes through the panel's whole thickness within the depth.
    Through,
    /// The hole starts or ends inside the panel's thickness: no domain cut.
    Partly,
}

/// How the axis at `origin` along `direction` passes the material of the
/// panel whose front lies at `front` with `normal` into its material,
/// `thickness` thick, when the axis is along that normal (`None` when it is
/// not: the hole crosses the panel at a slant, which no domain cut makes).
pub(crate) fn panel_crossing(
    origin: [f64; 3],
    direction: [f64; 3],
    front: [f64; 3],
    normal: [f64; 3],
    thickness: f64,
    depth: Option<f64>,
) -> Option<PanelCrossing> {
    let along = dot(direction, normal);
    if along.abs() < 1.0 - 1e-9 {
        return None;
    }
    let q = dot(sub(origin, front), normal);
    let (a, b) = (-q / along, (thickness - q) / along);
    let (near, far) = (a.min(b), a.max(b));
    let depth = depth.unwrap_or(f64::INFINITY);
    Some(if far <= TOLERANCE || near >= depth - TOLERANCE {
        PanelCrossing::Missed
    } else if near >= -TOLERANCE && far <= depth + TOLERANCE {
        PanelCrossing::Through
    } else {
        PanelCrossing::Partly
    })
}

/// A simple hole through a sheet as a cut of its material domain
/// (mitcad#211): when `body` is a valid sheet and every axis starts on the
/// front or back surface of one planar panel, normal to it and into the
/// material, as deep as the sheet at least (`depth` None: through all),
/// its circles are removed from the panel's plane as `sheet_cut` removes
/// regions, so the body stays a sheet whose later features use its
/// domains. A hole deeper than the sheet goes on through the panels
/// parallel to it that its axes pass within its depth (mitcad#5234: a
/// bracket's holes drilled from one side wall through the opposite one):
/// their circles are removed from those panels too, numbered after the
/// first panel's. Where such a hole reaches other material (a bend, a
/// panel at a slant, a panel it ends inside), which the volume it removes
/// tells against the hole's tool, it does not apply. `None` where it does
/// not apply (the hole is then an ordinary cut, which leaves the body's
/// sheet meaning invalid).
pub(crate) fn hole_cut<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    tool: &K::Shape,
    positions: &[crate::kernel::Axis],
    diameter: f64,
    depth: Option<f64>,
) -> Result<Option<FeatureOutput<K::Shape>>, String> {
    if ctx.sheet(body).is_none_or(|s| s.value.status() != "valid") {
        return Ok(None);
    }
    let Ok((state, rules)) = read(ctx, body) else {
        return Ok(None);
    };
    let thickness = rules.thickness;
    if depth.is_some_and(|d| d < thickness - TOLERANCE) || positions.is_empty() {
        return Ok(None);
    }
    let mut found = None;
    for patch in &state.charts {
        let SheetDomainRef::Panel(id) = patch.domain else {
            continue;
        };
        let Ok((frame, parity)) = plane(patch) else {
            continue;
        };
        let n = frame.normal().map(|c| c * parity.sign());
        let on = positions.iter().all(|a| {
            let q = dot(sub(a.origin, frame.origin), n);
            let into = dot(a.direction, n);
            (q.abs() <= 1e-6 && into > 1.0 - 1e-9)
                || ((q - thickness).abs() <= 1e-6 && into < -1.0 + 1e-9)
        });
        if on {
            found = Some((id, frame, n));
            break;
        }
    }
    let Some((panel, frame, n)) = found else {
        return Ok(None);
    };
    // The circles of the holes at `which` on a panel whose front frame has
    // `origin` and axes `x` and `y`, their curves numbered from `first`.
    let feature = ctx.uid;
    let circles = |origin: [f64; 3],
                   x: [f64; 3],
                   y: [f64; 3],
                   which: &[usize],
                   first: usize|
     -> Result<Vec<MaterialRegion>, String> {
        let mut tools = Vec::new();
        for &k in which {
            let o = sub(positions[k].origin, origin);
            let center = [dot(o, x), dot(o, y)];
            tools.push(MaterialRegion::from_legacy(&SheetRegion {
                loops: vec![SheetLoop {
                    segments: vec![SheetSegment {
                        id: SheetCurveId::Generated {
                            feature,
                            slot: (first + k) as u32,
                        },
                        geometry: SegmentGeometry::Circle {
                            center,
                            radius: diameter / 2.0,
                            start: 0.0,
                        },
                    }],
                }],
            })?);
        }
        Ok(tools)
    };
    let all: Vec<usize> = (0..positions.len()).collect();
    let tools = circles(frame.origin, frame.x_axis, frame.y_axis, &all, 0)?;
    // A hole the sheet's domains cannot take (one reaching a bend) is an
    // ordinary cut, as before.
    let Ok(outcome) = developed_cut(ctx, &state, thickness, panel, &[], &tools, "the hole") else {
        return Ok(None);
    };
    if !outcome.used_tools {
        return Ok(None);
    }
    let mut next = outcome.state;
    // A hole deeper than the sheet: the panels parallel to the first that
    // its axes go through (mitcad#5234), each plane once (one cut takes
    // every chart in its plane), the first panel's plane already cut.
    let deeper = depth.is_none_or(|d| d > thickness + TOLERANCE);
    if deeper {
        let slab = |origin: [f64; 3], normal: [f64; 3]| {
            let q = dot(sub(origin, frame.origin), n);
            let far = q + thickness * dot(normal, n);
            (q.min(far), q.max(far))
        };
        let mut cut_slabs = vec![(0.0, thickness)];
        let mut further = 0;
        for patch in &state.charts {
            let SheetDomainRef::Panel(id) = patch.domain else {
                continue;
            };
            let Ok((other, parity)) = plane(patch) else {
                continue;
            };
            let normal = other.normal().map(|c| c * parity.sign());
            if dot(normal, n).abs() < 1.0 - 1e-9 {
                continue;
            }
            let (low, high) = slab(other.origin, normal);
            if cut_slabs
                .iter()
                .any(|(l, h)| low < h - TOLERANCE && high > l + TOLERANCE)
            {
                continue;
            }
            let mut through = Vec::new();
            for (k, a) in positions.iter().enumerate() {
                // A hole ending inside the panel's thickness is no domain
                // cut: where it reaches the panel's material, the volumes
                // below tell, and it is an ordinary cut.
                if panel_crossing(
                    a.origin,
                    a.direction,
                    other.origin,
                    normal,
                    thickness,
                    depth,
                ) == Some(PanelCrossing::Through)
                {
                    through.push(k);
                }
            }
            if through.is_empty() {
                continue;
            }
            further += 1;
            let tools = circles(
                other.origin,
                other.x_axis,
                other.y_axis,
                &through,
                further * positions.len(),
            )?;
            let Ok(outcome) = developed_cut(ctx, &next, thickness, id, &[], &tools, "the hole")
            else {
                return Ok(None);
            };
            if outcome.used_tools {
                next = outcome.state;
            }
            cut_slabs.push((low, high));
        }
    }
    let Ok(output) = publish_pieces(ctx, next, &rules, None) else {
        return Ok(None);
    };
    // What a deeper hole removes is what its tool takes from the body:
    // where it is less, the hole reached material no panel's cut took (a
    // bend, a panel at a slant) and is an ordinary cut. A kernel that
    // measures no volumes takes the domain cut as it is.
    if deeper && removes_less(ctx, shape, tool, &output, diameter, thickness) == Ok(true) {
        return Ok(None);
    }
    Ok(Some(output))
}

/// Whether `output` removes less from `shape` than the hole's `tool` takes
/// from it, by more than a hundredth of one hole through the sheet
/// (mitcad#5234).
fn removes_less<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    tool: &K::Shape,
    output: &FeatureOutput<K::Shape>,
    diameter: f64,
    thickness: f64,
) -> Result<bool, String> {
    let volume = |s: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(s)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let before = volume(shape)?;
    let mut after = 0.0;
    for change in &output.changes {
        if let BodyChange::Set(_, s) = change {
            after += volume(s)?;
        }
    }
    let common = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Intersect, &[shape], tool)
        .map_err(|e| e.to_string())?;
    let mut taken = 0.0;
    for piece in &common.pieces {
        taken += volume(&piece.shape)?;
    }
    let least = 0.01 * std::f64::consts::PI * (diameter / 2.0).powi(2) * thickness;
    Ok(taken - (before - after) > least)
}

pub(crate) fn cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    // A Lofted Flange's sheet (mitcad#2575): cut through a flat facet; a
    // Contour Roll's (mitcad#5356) through a flat region.
    // One with a Swept Flange (mitcad#6670) through a flat part of it.
    if super::lofted::is_lofted(ctx, d.body)
        || super::roll::is_rolled(ctx, d.body)
        || super::swept::is_swept(ctx, d.body)
    {
        return super::lofted::sheet_cut(d, ctx);
    }
    let (state, rules) = read(ctx, d.body)?;
    if d.profiles.is_empty() {
        return Err("no profiles selected".into());
    }
    let stationary = d
        .stationary
        .ok_or("a developed sheet cut names its stationary panel")?;
    // A second face (mitcad#4772): the same profiles projected onto it, each
    // face developed with the bends nearer to it.
    let (first_bends, second_bends) = match d.second_stationary {
        Some(second) => {
            let (a, b) = (chart(&state, stationary)?, chart(&state, second)?);
            if planar_map(&a.embedding, &b.embedding).is_ok() {
                return Err(
                    "the sheet cut's two faces lie in one plane: one of them cuts both".into(),
                );
            }
            let seams: Vec<_> = state
                .joins
                .iter()
                .map(|p| (p.first.boundary.domain, p.second.boundary.domain))
                .collect();
            bends_by_panel(&seams, stationary, second, &d.open_bends)
        }
        None => (d.open_bends.clone(), Vec::new()),
    };
    let sketches = sketch_regions(d, ctx)?;
    let tools = sketch_tools(&sketches, stationary, &state)?;
    let outcome = developed_cut(
        ctx,
        &state,
        rules.thickness,
        stationary,
        &first_bends,
        &tools,
        "the cut",
    )?;
    let mut next = outcome.state;
    let mut reached = vec![outcome.used_tools];
    if let Some(second) = d.second_stationary {
        if chart(&next, second).is_err() {
            return Err("the cut on its first face takes away its second face whole".into());
        }
        let tools = sketch_tools(&sketches, second, &next)?;
        let outcome = developed_cut(
            ctx,
            &next,
            rules.thickness,
            second,
            &second_bends,
            &tools,
            "the cut",
        )?;
        next = outcome.state;
        reached.push(outcome.used_tools);
    }
    if reached.iter().all(|r| !r) {
        ctx.warn("the cut profiles do not reach the sheet material");
    } else if reached.iter().any(|r| !r) {
        ctx.warn("the cut profiles do not reach the material of one of its two faces");
    }
    publish_pieces(ctx, next, &rules, None)
}

/// A straight sheet cut (mitcad#242): the profiles swept along the
/// sketch's normal (against it with `flip`) from the sketch's plane, as
/// far as the extent, are cut from the folded sheet. Where the result is
/// still the sheet's material changed through its thickness (the cut stays
/// in panels normal to its direction), the domains are re-derived from it
/// as for an ordinary feature, so the cut is an ordinary domain edit. Where
/// it crosses a bend or an inclined panel its walls follow the sweep, which
/// the domains cannot hold: the cut is kept as an overlay of the sheet,
/// cut from the solid every later sheet feature rebuilds.
pub(crate) fn straight_cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (frame, profiles) = straight_profiles(d, ctx)?;
    let direction = frame.normal().map(|v| if d.flip { -v } else { v });
    straight_cut_on(ctx, d.body, frame, profiles, direction, d.extent.as_ref())
}

/// A straight cut's sketch frame and its profiles in it.
pub(crate) fn straight_profiles<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<
    (
        crate::profile::SketchFrame,
        Vec<(crate::topo::RegionKey, SheetRegion)>,
    ),
    String,
> {
    let sketch_uid = d.profiles.first().ok_or("no profiles selected")?.sketch;
    // Another component's sketch through its link (mitcad#3553).
    let link = crate::features::extrude::sketch_link(&d.profiles, sketch_uid);
    let sketch = ctx.linked_sketch(sketch_uid, link)?;
    let frame = sketch.frame;
    let profiles = found_profiles_of(ctx, &sketch, sketch_uid, &d.profiles)?
        .into_iter()
        .map(|region| (region.key.clone(), sheet_region(sketch_uid, &region)))
        .collect();
    Ok((frame, profiles))
}

/// The regions a cut profile means in its evaluated sketch, as extrusions
/// find them (the main one under the referenced key, the other pieces of a
/// split one under their own), warning when the key changed (mitcad#407).
pub(super) fn found_profiles<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sketch: &crate::features::SketchOutput,
    sketch_uid: FeatureUid,
    key: &crate::topo::RegionKey,
) -> Result<Vec<crate::profile::ProfileRegion>, String> {
    let found = sketch
        .found(key)
        .ok_or_else(|| format!("cut profile {key} is unavailable"))?;
    if let Some(warning) = found.warning(key, &ctx.feature_name(sketch_uid)) {
        ctx.warn(warning);
    }
    Ok(found.profiles(key))
}

/// The regions the cut profiles `profiles` of the sketch `sketch_uid` mean
/// together ([`found_profiles`] of each, warning as it does), each region
/// once, as Extrude takes them (`extrude::found_regions`): a stored piece
/// of a face sketch's area that lies in an area another profile finds
/// whole now is left out, so that the cut takes the area alone
/// (mitcad#4410, mitcad#4490).
pub(super) fn found_profiles_of<'p, K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sketch: &crate::features::SketchOutput,
    sketch_uid: FeatureUid,
    profiles: impl IntoIterator<Item = &'p crate::features::ProfileRef>,
) -> Result<Vec<crate::profile::ProfileRegion>, String> {
    let mut regions: Vec<crate::profile::ProfileRegion> = Vec::new();
    for profile in profiles {
        for region in found_profiles(ctx, sketch, sketch_uid, &profile.region)? {
            if !regions.iter().any(|r| r.loops == region.loops) {
                regions.push(region);
            }
        }
    }
    crate::features::extrude::without_pieces_within(sketch, &mut regions);
    Ok(regions)
}

/// A sketch region as a sheet region, its segments named in the sketch.
pub(super) fn sheet_region(
    sketch: FeatureUid,
    region: &crate::profile::ProfileRegion,
) -> SheetRegion {
    SheetRegion {
        loops: region
            .loops
            .iter()
            .map(|l| SheetLoop {
                segments: l
                    .segments
                    .iter()
                    .map(|s| SheetSegment {
                        id: SheetCurveId::Sketch {
                            sketch,
                            segment: s.key.clone(),
                        },
                        geometry: s.geometry.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The straight cut of `profiles` in `frame` along `direction` from the
/// frame's plane on the sheet `body` (also the copies a pattern or mirror
/// makes, [`crate::sheet::replay`]).
pub(crate) fn straight_cut_on<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    frame: crate::profile::SketchFrame,
    profiles: Vec<(crate::topo::RegionKey, SheetRegion)>,
    direction: [f64; 3],
    extent: Option<&crate::features::sheet_cut::SheetCutExtent<f64>>,
) -> Result<FeatureOutput<K::Shape>, String> {
    use crate::features::sheet_cut::SheetCutExtent;
    // A Lofted Flange's sheet (mitcad#2575) follows the cut as it follows
    // an ordinary feature's, or refuses it in words: it keeps no overlay.
    // So does a Contour Roll's (mitcad#5356), and one with a Swept Flange
    // (mitcad#6670).
    let rolled = super::roll::is_rolled(ctx, body) || super::swept::is_swept(ctx, body);
    let lofted = rolled || super::lofted::is_lofted(ctx, body);
    let (mut state, rules) = if rolled {
        super::read_rolled(ctx, body)?
    } else if lofted {
        read_any(ctx, body)?
    } else {
        read(ctx, body)?
    };
    let current = ctx.body(body)?;
    let bounds = match extent {
        Some(SheetCutExtent::ThroughAll | SheetCutExtent::Symmetric) => Some(
            ctx.kernel
                .bounding_box(&current)
                .map_err(|e| e.to_string())?
                .ok_or("the sheet has no extent")?,
        ),
        _ => None,
    };
    let (start, end) = straight_range(extent, bounds.as_ref(), frame.origin, direction)?
        .ok_or("the sheet lies behind the straight cut's sketch")?;
    let mut overlay = SheetOverlay {
        feature: ctx.uid,
        kind: SheetOverlayKind::Straight {
            frame,
            profiles,
            direction,
            start,
            end,
        },
        removed: 0.0,
    };
    let tool = straight_tool(ctx, &overlay)?;
    let cut = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Cut, &[&current], &tool)
        .map_err(|e| e.to_string())?;
    let mut output = FeatureOutput::default();
    if !cut.touched.first().copied().unwrap_or(false) {
        ctx.warn("the cut profiles do not reach the sheet material");
        output.changes.push(BodyChange::Set(body, current));
        state.shape_generation.clear();
        output.sheets.insert(body, SheetChange::Set(state));
        return Ok(output);
    }
    let [piece] = cut.pieces.as_slice() else {
        return Err(format!(
            "the straight cut leaves {} pieces of the sheet",
            cut.pieces.len()
        ));
    };
    let result = piece.shape.clone();
    let volume = |shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    overlay.removed = volume(&current)? - volume(&result)?;
    if lofted {
        let mut next = super::lofted::rederived(ctx, state, rules.thickness, &current, &result)
            .map_err(super::lofted::refusal)?;
        next.shape_generation.clear();
        output.changes.push(BodyChange::Set(body, result));
        output.sheets.insert(body, SheetChange::Set(next));
        return Ok(output);
    }
    let warnings = ctx.warnings.len();
    let derived =
        crate::sheet::rederive::rederive_from(ctx, state.clone(), &rules, &current, &result);
    ctx.warnings.truncate(warnings);
    let mut next = match derived {
        Ok(derived) => derived,
        Err(_) => {
            state.overlays.push(overlay);
            state
        }
    };
    next.shape_generation.clear();
    output.changes.push(BodyChange::Set(body, result));
    output.sheets.insert(body, SheetChange::Set(next));
    Ok(output)
}

/// The copies of one straight cut cut at once (a pattern of a straight
/// sheet cut, mitcad#288): the tools of the copies that keep clear of every
/// seam between a panel and a bend (their boxes do not reach the seam's line
/// on the front or the back surface) cut from the sheet in one boolean, and the domains
/// re-derived once from the result. Returns the result and the indices of
/// the copies left out, which are cut one by one after it (a copy reaching
/// a bend stays an overlay of its own, as it does alone). None when the
/// copies cannot be taken together: no copy clear of the seams, a copy that
/// does not reach the material, a result in several pieces, or a result the
/// re-derivation does not take; the copies are then all cut one by one.
#[allow(clippy::type_complexity)]
pub(crate) fn straight_cuts_at_once<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    cuts: Vec<(
        crate::profile::SketchFrame,
        Vec<(crate::topo::RegionKey, SheetRegion)>,
        [f64; 3],
    )>,
    extent: Option<&crate::features::sheet_cut::SheetCutExtent<f64>>,
) -> Result<Option<(K::Shape, SheetState, Vec<usize>)>, String> {
    let (state, rules) = read(ctx, body)?;
    let current = ctx.body(body)?;
    let bounds = ctx
        .kernel
        .bounding_box(&current)
        .map_err(|e| e.to_string())?
        .ok_or("the sheet has no extent")?;
    // The seams between panels and bends, as lines in model space, on the
    // front and the back surface.
    let mut seams: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for port in &state.joins {
        for (here, there) in [(&port.first, &port.second), (&port.second, &port.first)] {
            let (SheetDomainRef::Panel(panel), SheetDomainRef::Bend(_)) =
                (here.boundary.domain, there.boundary.domain)
            else {
                continue;
            };
            let Ok((frame, parity)) = plane(chart(&state, panel)?) else {
                continue;
            };
            let Some((a, b)) = port_ends(&state, here) else {
                return Ok(None);
            };
            let back = frame.normal().map(|v| v * parity.sign() * rules.thickness);
            seams.push((frame.point(a), frame.point(b)));
            seams.push((add(frame.point(a), back), add(frame.point(b), back)));
        }
    }
    let grow = 1.0e-4;
    let mut tools = Vec::new();
    let mut left = Vec::new();
    for (index, (frame, profiles, direction)) in cuts.into_iter().enumerate() {
        // Each copy's sweep by the rule a cut alone takes
        // ([`straight_range`]), so that the copies cut at once and one by
        // one agree.
        let Some((start, end)) = straight_range(extent, Some(&bounds), frame.origin, direction)?
        else {
            return Ok(None);
        };
        let overlay = SheetOverlay {
            feature: ctx.uid,
            kind: SheetOverlayKind::Straight {
                frame,
                profiles,
                direction,
                start,
                end,
            },
            removed: 0.0,
        };
        let tool = straight_tool(ctx, &overlay)?;
        let Some(boxed) = ctx.kernel.bounding_box(&tool).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let min = boxed.min.map(|v| v - grow);
        let max = boxed.max.map(|v| v + grow);
        if seams
            .iter()
            .any(|(a, b)| segment_meets_box(*a, *b, min, max))
        {
            left.push(index);
        } else {
            tools.push(tool);
        }
    }
    if tools.is_empty() {
        return Ok(None);
    }
    let Ok(tool) = ctx.kernel.compound(&tools) else {
        return Ok(None);
    };
    let cut = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Cut, &[&current], &tool)
        .map_err(|e| e.to_string())?;
    let [piece] = cut.pieces.as_slice() else {
        return Ok(None);
    };
    if !cut.touched.first().copied().unwrap_or(false) {
        return Ok(None);
    }
    let result = piece.shape.clone();
    let warnings = ctx.warnings.len();
    let derived =
        crate::sheet::rederive::rederive_from(ctx, state.clone(), &rules, &current, &result);
    ctx.warnings.truncate(warnings);
    let Ok(mut next) = derived else {
        return Ok(None);
    };
    next.shape_generation.clear();
    Ok(Some((result, next, left)))
}

/// Where a straight cut's sweep along `direction` (a unit vector) starts
/// and ends, measured from the sketch's plane through `origin`, on a sheet
/// whose box is `bounds` (needed by All and Symmetric): one signed rule for
/// a cut alone, its overlay and the copies a pattern or mirror makes, one
/// by one or at once.
/// - Distance: from the plane to the distance (positive).
/// - All: from the plane to past the sheet's farthest point ahead of it (a
///   quarter more and 1 mm); None when the whole sheet lies behind it.
/// - Symmetric (mitcad#4697): the same both ways, from past the farthest
///   point behind the plane to past the farthest ahead, each end at least
///   1 mm off the plane, so that a sketch between two walls, centred or
///   not, cuts both.
pub(crate) fn straight_range(
    extent: Option<&crate::features::sheet_cut::SheetCutExtent<f64>>,
    bounds: Option<&crate::kernel::BoundingBox>,
    origin: [f64; 3],
    direction: [f64; 3],
) -> Result<Option<(f64, f64)>, String> {
    use crate::features::sheet_cut::SheetCutExtent;
    // The sheet's box projected on the direction: its nearest and
    // farthest reach from the plane.
    let reach = |bounds: Option<&crate::kernel::BoundingBox>| -> Result<(f64, f64), String> {
        let bounds = bounds.ok_or("the sheet has no extent")?;
        Ok(bounds
            .corners()
            .map(|c| dot(sub(c, origin), direction))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            }))
    };
    match extent {
        Some(SheetCutExtent::Distance { distance }) => {
            if !distance.is_finite() || *distance <= TOLERANCE {
                return Err("a straight sheet cut's distance must be positive".into());
            }
            Ok(Some((0.0, *distance)))
        }
        Some(SheetCutExtent::ThroughAll) => {
            let (_, ahead) = reach(bounds)?;
            if ahead <= 0.0 {
                return Ok(None);
            }
            Ok(Some((0.0, ahead * 1.25 + 1.0)))
        }
        Some(SheetCutExtent::Symmetric) => {
            let (behind, ahead) = reach(bounds)?;
            if !behind.is_finite() || !ahead.is_finite() {
                return Err("the sheet has no extent".into());
            }
            Ok(Some((
                behind.min(0.0) * 1.25 - 1.0,
                ahead.max(0.0) * 1.25 + 1.0,
            )))
        }
        None => Err("a straight sheet cut needs an extent".into()),
    }
}

/// Whether the segment `a`-`b` meets the box `min`-`max` (slabs).
fn segment_meets_box(a: [f64; 3], b: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..3 {
        let d = b[k] - a[k];
        if d.abs() <= f64::EPSILON {
            if a[k] < min[k] || a[k] > max[k] {
                return false;
            }
            continue;
        }
        let (mut lo, mut hi) = ((min[k] - a[k]) / d, (max[k] - a[k]) / d);
        if lo > hi {
            std::mem::swap(&mut lo, &mut hi);
        }
        t0 = t0.max(lo);
        t1 = t1.min(hi);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// The tool of a straight cut kept as an overlay (and the sweep of a
/// projected one, mitcad#6262).
pub(in crate::sheet) fn straight_tool<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    overlay: &SheetOverlay,
) -> Result<K::Shape, String> {
    let SheetOverlayKind::Straight {
        frame,
        profiles,
        direction,
        start,
        end,
    } = &overlay.kind
    else {
        return Err("not a straight cut".into());
    };
    let regions: Vec<crate::profile::ProfileRegion> = profiles
        .iter()
        .map(|(key, region)| crate::profile::ProfileRegion {
            key: key.clone(),
            loops: region
                .loops
                .iter()
                .map(|l| crate::profile::ProfileLoop {
                    segments: l
                        .segments
                        .iter()
                        .map(|s| crate::profile::ProfileSegment {
                            key: match &s.id {
                                SheetCurveId::Sketch { segment, .. } => segment.clone(),
                                SheetCurveId::Generated { .. } => {
                                    "c1".parse().expect("a segment key")
                                }
                            },
                            geometry: s.geometry.clone(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    ctx.kernel
        .extrude(&crate::kernel::ExtrudeSpec {
            feature: overlay.feature,
            frame: *frame,
            regions: &regions,
            direction: *direction,
            start: *start,
            end: *end,
        })
        .map_err(|e| e.to_string())
}

/// The pieces of material a feature removed and added.
pub(crate) type Change<S> = (Vec<S>, Vec<S>);

/// The material an earlier feature changed in `body`: the pieces it
/// removed and those it added (exact booleans of the body before it and
/// its result), moved by `placement`.
pub(crate) fn feature_change<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
    body: BodyUid,
    placement: &crate::transform::Transform,
) -> Result<Change<K::Shape>, String> {
    let name = ctx.feature_name(feature);
    let before = ctx
        .body_before(feature, body)
        .ok_or_else(|| format!("{name} has no body before it"))?;
    let after = ctx
        .env
        .history
        .iter()
        .find(|r| r.uid == feature)
        .and_then(|r| r.shape_set(body))
        .cloned()
        .ok_or_else(|| format!("{name} has no result"))?;
    let volume = |shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let least = 1e-9 * volume(&before)?.abs().max(1.0);
    let mut removed = Vec::new();
    let mut added = Vec::new();
    for (into, from, less) in [
        (&mut removed, &before, &after),
        (&mut added, &after, &before),
    ] {
        let difference = ctx
            .kernel
            .boolean(crate::kernel::BooleanOp::Cut, &[from], less)
            .map_err(|e| e.to_string())?;
        for piece in difference.pieces {
            if volume(&piece.shape)? > least {
                into.push(if placement.is_identity() {
                    piece.shape
                } else {
                    ctx.kernel
                        .transform_shape(&piece.shape, placement, None)
                        .map_err(|e| e.to_string())?
                });
            }
        }
    }
    Ok((removed, added))
}

/// A rebuilt sheet with its overlays made on it again, in order. An
/// overlay that would remove more than it did when it was made (material
/// added after it, in its way) is refused.
pub(crate) fn with_overlays<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    mut shape: K::Shape,
) -> Result<K::Shape, String> {
    use crate::kernel::BooleanOp;
    let volume = |ctx: &EvalContext<'_, K>, shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    for overlay in &state.overlays {
        // A bead is pressed again where its panel lies now (mitcad#2645),
        // with checks of its own.
        if let SheetOverlayKind::Bead(bead) = &overlay.kind {
            shape = super::bead::remade(ctx, state, overlay, bead, shape)?;
            continue;
        }
        // A punch likewise (mitcad#3121).
        if let SheetOverlayKind::Punch(punch) = &overlay.kind {
            shape = super::punch::remade(ctx, state, overlay, punch, shape)?;
            continue;
        }
        let tools: Vec<(BooleanOp, K::Shape)> = match &overlay.kind {
            SheetOverlayKind::Straight { .. } => {
                vec![(BooleanOp::Cut, straight_tool(ctx, overlay)?)]
            }
            SheetOverlayKind::Change { placement, source } => {
                // A copy's change is read from the body it was made on
                // (mitcad#1462).
                let body = source.unwrap_or(state.body);
                let (removed, added) = feature_change(ctx, overlay.feature, body, placement)?;
                removed
                    .into_iter()
                    .map(|s| (BooleanOp::Cut, s))
                    .chain(added.into_iter().map(|s| (BooleanOp::Join, s)))
                    .collect()
            }
            SheetOverlayKind::Bead(_) | SheetOverlayKind::Punch(_) => Vec::new(),
        };
        let before = volume(ctx, &shape)?;
        for (operation, tool) in tools {
            let result = ctx
                .kernel
                .boolean(operation, &[&shape], &tool)
                .map_err(|e| e.to_string())?;
            if !result.touched.first().copied().unwrap_or(false) {
                continue;
            }
            let pieces: Vec<_> = result
                .pieces
                .into_iter()
                .filter(|p| !p.sources.is_empty())
                .collect();
            let [piece] = pieces.as_slice() else {
                return Err(format!(
                    "the overlay of {} leaves {} pieces of the rebuilt sheet",
                    overlay.feature,
                    pieces.len()
                ));
            };
            shape = piece.shape.clone();
        }
        let after = volume(ctx, &shape)?;
        if before - after > overlay.removed + 1e-6 * overlay.removed.abs().max(1.0) {
            return Err(format!(
                "{} would also change material added after it ({:.6} mm3 more)",
                overlay.feature,
                before - after - overlay.removed
            ));
        }
    }
    Ok(shape)
}

#[cfg(test)]
#[path = "straight_range_4697_tests.rs"]
mod straight_range_tests;

#[cfg(test)]
#[path = "cut_parallel_4772_tests.rs"]
mod parallel_tests;

#[cfg(test)]
mod hole_through_panels_tests {
    //! A hole drilled from one side wall of a bracket on through the
    //! opposite one (mitcad#5234): the walls 1.2 thick, the first from
    //! x = 68.8 to 70, the hole starting at x = 70 along -x.
    use super::{PanelCrossing, panel_crossing};

    const START: [f64; 3] = [70.0, 100.8, 12.8];
    const ALONG: [f64; 3] = [-1.0, 0.0, 0.0];

    /// The opposite wall, from x = -70 to -68.8 (its front at -70, its
    /// material along +x), or one at `front` with `normal`.
    fn crossing(front: [f64; 3], normal: [f64; 3], depth: Option<f64>) -> Option<PanelCrossing> {
        panel_crossing(START, ALONG, front, normal, 1.2, depth)
    }

    #[test]
    fn a_hole_deep_enough_goes_through_the_opposite_wall() {
        let wall = [-70.0, 0.0, 0.0];
        let x = [1.0, 0.0, 0.0];
        assert_eq!(crossing(wall, x, Some(155.0)), Some(PanelCrossing::Through));
        assert_eq!(crossing(wall, x, None), Some(PanelCrossing::Through));
        // Its front taken from the other side gives the same material.
        assert_eq!(
            crossing([-68.8, 0.0, 0.0], [-1.0, 0.0, 0.0], Some(155.0)),
            Some(PanelCrossing::Through)
        );
        // Ending inside the wall's thickness, or short of it.
        assert_eq!(crossing(wall, x, Some(139.4)), Some(PanelCrossing::Partly));
        assert_eq!(crossing(wall, x, Some(100.0)), Some(PanelCrossing::Missed));
        // A wall behind the start.
        assert_eq!(
            crossing([80.0, 0.0, 0.0], x, None),
            Some(PanelCrossing::Missed)
        );
        // A panel the axis crosses at a slant is no domain cut.
        let slant = [
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
        ];
        assert_eq!(crossing(wall, slant, None), None);
    }
}
