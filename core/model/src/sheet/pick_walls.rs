// SPDX-License-Identifier: MIT
//! Walls of a sheet's flat faces that carry an ordinary feature's names, as
//! picks (mitcad#7820).
//!
//! An Extrude names the wall it cuts into a sheet, or the side of the
//! material it joins, by itself (`F5:side(c1)`), and the wall keeps that name
//! until a sheet feature builds the body again. The sheet's state has the
//! wall's boundary all along, so the pick is told by where it lies: a wall is
//! a face whose edges on the sheet's front and on its back run along the same
//! boundary pieces of flat panels ([`wall`]), an edge on one runs along such
//! pieces ([`edge`]). A wall whose rim a later rounding or bevel took is told
//! by the sheet's record of the cut's walls (`SheetState::cut_walls`).
//!
//! The kernel joins the collinear edges and coplanar walls an ordinary
//! feature leaves, the panel's chart keeps the pieces apart (a side drawn by
//! two sketches): an edge or wall along several pieces answers them all in
//! `boundaries`, in the order of the panel's outline, so that a flange goes
//! along the whole edge picked.
//!
//! A boundary where a bend or another panel joins on is no wall, whatever
//! the faces there are named.

use super::super::rederive::bend_walls::{Stretch, inside, on_surface};
use super::super::rederive::planar_curve;
use super::*;
use crate::features::curve_loop::{point_at, range};
use crate::kernel::Curve3;
use crate::topo::{FaceName, TopoName};

/// A boundary piece of a flat panel: an edge of one of its contours.
#[derive(Clone, Copy)]
struct Piece<'a> {
    panel: PanelId,
    patch: &'a SheetPatch,
    contour: &'a MaterialLoop,
    index: usize,
}

impl<'a> Piece<'a> {
    fn edge(&self) -> &'a MaterialEdge {
        &self.contour.edges[self.index]
    }

    fn is(&self, edge: &MaterialEdge) -> bool {
        std::ptr::eq(self.edge(), edge)
    }

    /// How far the body's point `at` lies from the wall along the piece.
    fn away(&self, at: [f64; 3], thickness: f64) -> f64 {
        away(self.patch, self.edge(), at, thickness)
    }
}

/// How far the body's point `at` lies from the wall along `edge` of a chart.
fn away(patch: &SheetPatch, edge: &MaterialEdge, at: [f64; 3], thickness: f64) -> f64 {
    let Some((uv, depth)) = chart_coordinates(&patch.embedding, at, thickness) else {
        return f64::INFINITY;
    };
    let outside = (-depth).max(depth - thickness).max(0.0);
    Stretch::of(&edge.curve).map_or(f64::INFINITY, |s| s.distance(uv).hypot(outside))
}

/// The boundary pieces an edge of the body runs along, on the sheet's front
/// or back.
struct Run<'a> {
    back: bool,
    middle: [f64; 3],
    pieces: Vec<Piece<'a>>,
}

/// Whether a bend or another panel joins on along `edge` of a domain.
fn joined(state: &SheetState, domain: SheetDomainRef, edge: &MaterialEdge) -> bool {
    state.joins.iter().any(|port| {
        [&port.first, &port.second]
            .iter()
            .any(|side| side.boundary.domain == domain && side.boundary.piece == edge.piece)
    })
}

/// The flat panel a chart is, with its front's frame.
fn flat(patch: &SheetPatch) -> Option<(PanelId, &crate::profile::SketchFrame)> {
    match (patch.domain, &patch.embedding) {
        (SheetDomainRef::Panel(panel), SheetEmbedding::Plane { front_frame, .. }) => {
            Some((panel, front_frame))
        }
        _ => None,
    }
}

/// An edge of the body laid into a flat panel's chart.
struct Laid {
    back: bool,
    points: Vec<[f64; 2]>,
    stretch: Stretch,
}

/// The edge of the body in the chart `patch`, None where it does not lie on
/// that panel's front or back.
fn laid(patch: &SheetPatch, curve: &Curve3, thickness: f64) -> Option<Laid> {
    let (_, frame) = flat(patch)?;
    let (back, points) = on_surface(&patch.embedding, &inside(curve)?, thickness)?;
    let geometry = planar_curve(curve, frame).ok()?;
    Some(Laid {
        back,
        points,
        stretch: Stretch::of(&BoundedCurve2::from_geometry(geometry).ok()?)?,
    })
}

impl Laid {
    /// Which of the edge's points lie on the chart's `edge`; None where
    /// neither runs along the other.
    fn along(&self, edge: &MaterialEdge) -> Option<Vec<bool>> {
        let stretch = Stretch::of(&edge.curve)?;
        let held: Vec<bool> = self.points.iter().map(|p| stretch.holds(*p)).collect();
        let ParamSpan { first, last } = edge.curve.range;
        let runs = held.iter().all(|on| *on)
            || [0.1, 0.5, 0.9].iter().all(|share| {
                edge.curve
                    .point(first + share * (last - first))
                    .is_ok_and(|p| self.stretch.holds(p))
            });
        runs.then_some(held)
    }
}

/// The pieces the body's edge `curve` runs along; None where a part of it
/// runs along none, or along the boundaries of two panels at once.
fn run<'a>(state: &'a SheetState, thickness: f64, curve: &Curve3) -> Option<Run<'a>> {
    let mut side = None;
    let mut found: Vec<(Piece<'a>, Vec<bool>)> = Vec::new();
    for patch in &state.charts {
        let Some((panel, _)) = flat(patch) else {
            continue;
        };
        let Some(laid) = laid(patch, curve, thickness) else {
            continue;
        };
        for (contour, index, edge) in edges(patch) {
            let Some(held) = laid.along(edge) else {
                continue;
            };
            if joined(state, patch.domain, edge) {
                continue;
            }
            // (Pieces that meet at one of the points share that one.)
            let shared =
                |other: &[bool]| other.iter().zip(&held).filter(|(a, b)| **a && **b).count();
            if *side.get_or_insert(laid.back) != laid.back
                || found
                    .iter()
                    .any(|(piece, other)| piece.panel != panel && shared(other) > 1)
            {
                return None;
            }
            let piece = Piece {
                panel,
                patch,
                contour,
                index,
            };
            found.push((piece, held));
        }
    }
    let count = found.first()?.1.len();
    if !(0..count).all(|k| found.iter().any(|(_, held)| held[k])) {
        return None;
    }
    let (first, last) = range(curve)?;
    Some(Run {
        back: side?,
        middle: point_at(curve, 0.5 * (first + last)),
        pieces: found.into_iter().map(|(piece, _)| piece).collect(),
    })
}

/// The pieces the wall `face` with the boundary `curves` runs along, and the
/// middle of its first edge on the front (none for a wall told by the
/// record); None for a face that is no wall of a flat panel.
fn wall_pieces<'a>(
    state: &'a SheetState,
    thickness: f64,
    face: &FaceName,
    curves: &[Curve3],
) -> Option<(Vec<Piece<'a>>, Option<[f64; 3]>)> {
    // The edges on a front and on a back, by their points alone first: a
    // front face with thousands of holes has none on a back.
    let on = |curve: &Curve3, side: bool| {
        inside(curve).is_some_and(|points| {
            state
                .charts
                .iter()
                .filter(|patch| flat(patch).is_some())
                .filter_map(|patch| on_surface(&patch.embedding, &points, thickness))
                .any(|(back, _)| back == side)
        })
    };
    if curves.iter().any(|c| on(c, false)) && curves.iter().any(|c| on(c, true)) {
        let (mut front, mut back): (Vec<Piece<'a>>, Vec<Piece<'a>>) = (Vec::new(), Vec::new());
        let mut middle = None;
        for curve in curves {
            let Some(run) = run(state, thickness, curve) else {
                continue;
            };
            if !run.back && middle.is_none() {
                middle = Some(run.middle);
            }
            let list = if run.back { &mut back } else { &mut front };
            for piece in run.pieces {
                if !list.iter().any(|p| p.is(piece.edge())) {
                    list.push(piece);
                }
            }
        }
        let within = |a: &[Piece<'a>], b: &[Piece<'a>]| {
            a.iter().all(|piece| b.iter().any(|p| p.is(piece.edge())))
        };
        if !front.is_empty() && within(&front, &back) && within(&back, &front) {
            return Some((front, middle));
        }
    }
    let recorded = recorded(state, face);
    (!recorded.is_empty()).then_some((recorded, None))
}

/// The pieces of flat panels the sheet's record tells for the cut's wall
/// `face`.
fn recorded<'a>(state: &'a SheetState, face: &FaceName) -> Vec<Piece<'a>> {
    let mut found = Vec::new();
    for wall in state.cut_walls.iter().filter(|w| face.matches(&w.face)) {
        let Some(patch) = state.charts.iter().find(|p| p.domain == wall.domain) else {
            continue;
        };
        let Some((panel, _)) = flat(patch) else {
            continue;
        };
        for (contour, index, edge) in edges(patch) {
            if edge.piece.curve == wall.curve && !joined(state, patch.domain, edge) {
                found.push(Piece {
                    panel,
                    patch,
                    contour,
                    index,
                });
            }
        }
    }
    found
}

/// The pieces of `pieces` that go on from `chosen` before and after it in
/// its contour, in the contour's order.
fn chain<'a>(pieces: &[Piece<'a>], chosen: &Piece<'a>) -> Vec<Piece<'a>> {
    let n = chosen.contour.edges.len();
    let along = |index: usize| pieces.iter().any(|p| p.is(&chosen.contour.edges[index]));
    let mut before = 0;
    while before + 1 < n && along((chosen.index + n - before - 1) % n) {
        before += 1;
    }
    let mut after = 0;
    while before + after + 1 < n && along((chosen.index + after + 1) % n) {
        after += 1;
    }
    let first = chosen.index + n - before;
    (0..=before + after)
        .map(|k| Piece {
            index: (first + k) % n,
            ..*chosen
        })
        .collect()
}

fn nearest<'a>(pieces: &[Piece<'a>], at: [f64; 3], thickness: f64) -> Option<Piece<'a>> {
    pieces
        .iter()
        .min_by(|a, b| a.away(at, thickness).total_cmp(&b.away(at, thickness)))
        .copied()
}

/// The reference sheet features take for a piece.
fn reference_of(state: &SheetState, piece: &Piece<'_>) -> BoundaryRef {
    let edge = piece.edge();
    let count = edges(piece.patch)
        .filter(|(_, _, e)| e.piece.curve == edge.piece.curve)
        .count();
    picked_reference(state, piece.panel, &edge.piece.curve, count, Some(edge))
}

/// The answer for the piece `chosen` of `pieces`, picked at `at`, or loaded
/// by an edit as `stored`.
fn answered(
    state: &SheetState,
    thickness: f64,
    pieces: &[Piece<'_>],
    chosen: &Piece<'_>,
    at: Option<[f64; 3]>,
    stored: Option<&BoundaryRef>,
) -> Result<Value, String> {
    let domain = SheetDomainRef::Panel(chosen.panel);
    let edge = chosen.edge();
    let ParamSpan { first, last } = edge.curve.range;
    let middle = edge.curve.point(0.5 * (first + last))?;
    let (frame, _) = crate::sheet::folded::plane(chosen.patch)?;
    let mut answer = boundary(
        state,
        thickness,
        domain,
        &edge.piece.curve,
        Some(frame.point(middle)),
        None,
    )?;
    answer["body"] = json!(state.body);
    answer["domain"] = json!(domain);
    answer["flat_face"] = json!(true);
    // Where the pick lies, not the piece's middle.
    if let Some(fields) = answer.as_object_mut() {
        fields.remove("along");
    }
    if is_line(edge)
        && let Some(uv) = chart_uv(chosen.patch, at, thickness)
        && let Some(along) = share_along(edge.curve.ends()?, uv)
    {
        answer["along"] = json!(along);
    }
    match stored {
        Some(stored) => answer["boundary"] = json!(stored),
        None => {
            let run = chain(pieces, chosen);
            if run.len() > 1 {
                let all: Vec<BoundaryRef> = run.iter().map(|p| reference_of(state, p)).collect();
                answer["boundaries"] = json!(all);
            }
        }
    }
    Ok(answer)
}

/// The piece an edit's `stored` boundary names among `pieces`; None where it
/// names another, an error where it is gone.
fn kept<'a>(
    state: &SheetState,
    pieces: &[Piece<'a>],
    stored: &BoundaryRef,
) -> Result<Option<Piece<'a>>, String> {
    let edge = crate::sheet::folded::boundary(state, stored)?;
    Ok(pieces.iter().find(|p| p.is(edge)).copied())
}

/// The answer of `sheet_reference` for the body's edge `curve` where it runs
/// along the walls of a flat panel: `boundary`, the piece nearest the point
/// picked (without one, the edge's middle), `boundaries` where it runs along
/// several, `surface` and `flat_face`. None for any other edge.
pub(crate) fn edge(
    state: &SheetState,
    thickness: f64,
    curve: &Curve3,
    at: Option<[f64; 3]>,
) -> Option<Result<Value, String>> {
    let run = run(state, thickness, curve)?;
    let chosen = nearest(&run.pieces, at.unwrap_or(run.middle), thickness)?;
    Some(
        answered(state, thickness, &run.pieces, &chosen, at, None).map(|mut answer| {
            answer["surface"] = json!(if run.back { "back" } else { "front" });
            answer
        }),
    )
}

/// How far (in thicknesses, at least of 1 mm) a point picked on a wall that
/// runs on through a bend may lie off a panel's part of it.
const OFF_WALL: f64 = 0.05;

/// The answer of `sheet_reference` for the body's face `name` with the
/// boundary `curves` where it is a wall of a flat panel, as [`edge`]'s. A
/// wall that runs on through a bend into another panel is the panel's or the
/// bend's the point picked lies on; without a point it answers `flat_face`
/// alone. None for any other face.
pub(crate) fn wall(
    state: &SheetState,
    thickness: f64,
    name: &FaceName,
    curves: &[Curve3],
    at: Option<[f64; 3]>,
    stored: Option<&BoundaryRef>,
) -> Option<Result<Value, String>> {
    let (pieces, middle) = wall_pieces(state, thickness, name, curves)?;
    let first = pieces.first()?;
    if let Some(stored) = stored.filter(|_| at.is_none()) {
        match kept(state, &pieces, stored) {
            Ok(Some(piece)) => {
                return Some(answered(
                    state,
                    thickness,
                    &pieces,
                    &piece,
                    at,
                    Some(stored),
                ));
            }
            Ok(None) => {}
            Err(error) => return Some(Err(error)),
        }
    }
    let several = pieces.iter().any(|p| p.panel != first.panel);
    let Some(at) = at else {
        if several {
            return Some(Ok(json!({"body": state.body, "flat_face": true})));
        }
        // Pieces of one curve: which is left open, as on a wall with the
        // sheet's own name.
        let curve = &first.edge().piece.curve;
        if pieces.iter().all(|p| &p.edge().piece.curve == curve) {
            let domain = SheetDomainRef::Panel(first.panel);
            return Some(boundary(state, thickness, domain, curve, None, None).map(
                |mut answer| {
                    answer["body"] = json!(state.body);
                    answer["domain"] = json!(domain);
                    answer["flat_face"] = json!(true);
                    answer
                },
            ));
        }
        let chosen = middle.map_or(Some(*first), |m| nearest(&pieces, m, thickness))?;
        return Some(answered(state, thickness, &pieces, &chosen, None, None));
    };
    let chosen = nearest(&pieces, at, thickness)?;
    let near = OFF_WALL * thickness.max(1.0);
    if several && chosen.away(at, thickness) > near {
        let bend = state.charts.iter().find(|patch| {
            matches!(patch.domain, SheetDomainRef::Bend(_))
                && edges(patch).any(|(_, _, e)| away(patch, e, at, thickness) <= near)
        });
        if let Some(bend) = bend {
            return Some(Ok(json!({"body": state.body, "domain": bend.domain})));
        }
    }
    Some(answered(state, thickness, &pieces, &chosen, Some(at), None))
}

/// The name the body has for the wall along `stored`, where it has it by
/// another name than the sheet's: among the body's named `edges`, the one on
/// the front along that boundary, and of its two faces the wall (`curves`
/// gives a face's boundary). None where the body has no such wall.
pub(crate) fn name_on_body(
    state: &SheetState,
    thickness: f64,
    stored: &BoundaryRef,
    edges: &[(TopoName, Curve3)],
    curves: &dyn Fn(&FaceName) -> Vec<Curve3>,
) -> Option<FaceName> {
    let wanted = crate::sheet::folded::boundary(state, stored).ok()?;
    let patch = chart(state, SheetDomainRef::Panel(stored.panel)).ok()?;
    edges.iter().find_map(|(name, curve)| {
        let TopoName::Edge(edge) = name else {
            return None;
        };
        laid(patch, curve, thickness)
            .filter(|laid| !laid.back)?
            .along(wanted)?;
        edge.faces()
            .iter()
            .find(|face| {
                wall_pieces(state, thickness, face, &curves(face))
                    .is_some_and(|(pieces, _)| pieces.iter().any(|p| p.is(wanted)))
            })
            .cloned()
    })
}

#[cfg(test)]
#[path = "pick_walls_tests.rs"]
mod tests;
