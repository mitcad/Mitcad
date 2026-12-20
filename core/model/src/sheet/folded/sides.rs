// SPDX-License-Identifier: MIT
//! One side face where a flange's trim continues the panel's outline in a
//! line (mitcad#3877). A bend relief at a concave corner (`relieve_ends`)
//! is cut inside the flange's span with its side on the line of the
//! corner's other side: the planar Boolean leaves the relief's side and the
//! outline's side as two straight edges meeting end to end on one line, and
//! each edge would be a side face of its own, two coplanar faces where the
//! material has one plane side. The two edges become one edge over both.
//!
//! Only a pair of the trim's own making is joined: one edge the trim's
//! tools made alone (its lineage has tool sources only) and one that holds
//! the panel's outline (a domain source). Outline edges that were separate
//! before the trim stay separate (collinear sketch lines keep their faces),
//! and so do edges joined to another domain and the pieces the caller binds
//! next (`keep`: the flange's port line).

use super::bends::is_joined;
use super::*;
use crate::sketch::geometry as g2;

/// Joins, in each loop of `domain`'s chart, every pair of adjacent straight
/// edges on one line where one is a side the latest trim's tools made alone
/// and the other holds the panel's outline (see the module). The joined
/// edge keeps the outline edge's piece and direction; its lineage carries
/// both edges' aliases and sources, so a reference to either still
/// resolves to it.
pub(super) fn merge_continued_sides(
    state: &mut SheetState,
    domain: SheetDomainRef,
    keep: &[CurvePieceRef],
) {
    while let Some(((r, l, i), edge, record)) = continued_pair(state, domain, keep) {
        let Some(chart) = state.charts.iter_mut().find(|p| p.domain == domain) else {
            return;
        };
        let edges = &mut chart.regions[r].loops[l].edges;
        let n = edges.len();
        edges[i] = edge;
        edges.remove((i + 1) % n);
        state.lineage.push(record);
    }
}

/// Where an edge comes from in the latest trim: its tools alone, or the
/// panel's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Tool,
    Outline,
}

/// The origin of `edge` and its latest lineage record; none for an edge
/// that must stay as it is (joined, kept, without a trim's record).
fn origin<'a>(
    state: &'a SheetState,
    domain: SheetDomainRef,
    edge: &MaterialEdge,
    keep: &[CurvePieceRef],
) -> Option<(Origin, &'a CurveLineage)> {
    let record = state
        .lineage
        .iter()
        .rev()
        .find(|l| l.applies_to(domain, edge))?;
    if record.sources.is_empty()
        || keep.contains(&edge.piece)
        || record.aliases.iter().any(|a| keep.contains(a))
        || is_joined(state, domain, edge)
    {
        return None;
    }
    let tool = record
        .sources
        .iter()
        .all(|s| matches!(s.source, TrimSource::Tool { .. }));
    Some((if tool { Origin::Tool } else { Origin::Outline }, record))
}

/// Whether the straight edge `b` goes on from the end of the straight edge
/// `a` in the same direction on `a`'s line.
pub(super) fn continues(a: &MaterialEdge, b: &MaterialEdge) -> Option<([f64; 2], [f64; 2])> {
    let (a0, a1) = line(a).ok()?;
    let (b0, b1) = line(b).ok()?;
    let da = g2::unit(g2::sub(a1, a0));
    let db = g2::unit(g2::sub(b1, b0));
    (g2::dist(a1, b0) <= TOLERANCE
        && g2::cross(da, db).abs() <= 1e-9
        && g2::dot(da, db) > 0.0
        && g2::cross(da, g2::sub(b1, a0)).abs() <= TOLERANCE)
        .then_some((a0, b1))
}

/// The first pair to join: its place (region, loop, the first edge's
/// position), the joined edge and its lineage record.
fn continued_pair(
    state: &SheetState,
    domain: SheetDomainRef,
    keep: &[CurvePieceRef],
) -> Option<((usize, usize, usize), MaterialEdge, CurveLineage)> {
    let chart = state.charts.iter().find(|p| p.domain == domain)?;
    for (r, region) in chart.regions.iter().enumerate() {
        for (l, lp) in region.loops.iter().enumerate() {
            let n = lp.edges.len();
            // (A loop of three straight edges has no two on one line.)
            if n <= 3 {
                continue;
            }
            for i in 0..n {
                let (a, b) = (&lp.edges[i], &lp.edges[(i + 1) % n]);
                let Some((start, end)) = continues(a, b) else {
                    continue;
                };
                let (Some((oa, ra)), Some((ob, rb))) = (
                    origin(state, domain, a, keep),
                    origin(state, domain, b, keep),
                ) else {
                    continue;
                };
                let outline = match (oa, ob) {
                    (Origin::Tool, Origin::Outline) => b,
                    (Origin::Outline, Origin::Tool) => a,
                    _ => continue,
                };
                // The outline edge's direction of parameters, so that a
                // reference to its range still holds.
                let forward = outline.curve.range.first <= outline.curve.range.last;
                let (geometry, range) = if forward {
                    (
                        SegmentGeometry::Line { start, end },
                        ParamSpan {
                            first: 0.0,
                            last: 1.0,
                        },
                    )
                } else {
                    (
                        SegmentGeometry::Line {
                            start: end,
                            end: start,
                        },
                        ParamSpan {
                            first: 1.0,
                            last: 0.0,
                        },
                    )
                };
                let edge = MaterialEdge {
                    piece: outline.piece.clone(),
                    curve: BoundedCurve2 { geometry, range },
                };
                let mut aliases = vec![a.piece.clone(), b.piece.clone()];
                aliases.extend(ra.aliases.iter().cloned());
                aliases.extend(rb.aliases.iter().cloned());
                canonical_aliases(&mut aliases);
                let mut sources = ra.sources.clone();
                sources.extend(rb.sources.iter().cloned());
                let record = CurveLineage {
                    boundary: BoundaryPieceRef {
                        domain,
                        piece: edge.piece.clone(),
                    },
                    curve_generation: CurveLineage::generation(&edge.curve),
                    aliases,
                    sources,
                };
                return Some(((r, l, i), edge, record));
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "sides_tests.rs"]
mod tests;
