// SPDX-License-Identifier: MIT
//! Solids whose every section parallel to the root is known: edge stock,
//! skins, control surfaces and what is cut away for them (`docs/wings.md`,
//! "Parts made of sections"). A section is one or more closed loops of
//! curves, each known point by point; the first loop is the outside, the
//! others are holes in it.
//!
//! The faces go through the exact sections, straight between two where the
//! solid is straight and else as a cubic through four, halved until they are
//! as near the exact sections between them as a conforming rib's are
//! ([`crate::envelope::conforming`]).

use std::rc::Rc;

use mitcad_model_base::segments::NamedSegment;
use mitcad_sketch::airfoil::FIT_TOLERANCE;
use mitcad_sketch::geometry::Nurbs;
use mitcad_vec3::Vec3;
use mitcad_vec3::vec2::{self, Vec2};

use crate::cut::{Closing, Cutter, Trimmed};
use crate::envelope::{RibSurface, between, bezier};
use crate::fit::{CurveFn, fit, line, segment, stations_between};
use crate::layout::Plane;
use crate::spec::{RibShape, Side};
use crate::wing::Wing;

/// Two ends of a section's curves nearer to each other than this are one
/// point, mm.
const JOINED: f64 = 1e-6;

/// How often the parts of a solid are made finer.
const ROUNDS: usize = 9;

/// A half that is off by more than this share of what the whole was comes no
/// nearer in halves of its own.
const NO_NEARER: f64 = 0.8;

/// A plane end of a solid.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelFace {
    pub plane: Plane,
    /// Each closed and counter-clockwise: the outside, then the holes.
    pub loops: Vec<Vec<NamedSegment>>,
}

/// Surfaces and two plane faces that close into a solid.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelSolid {
    pub surfaces: Vec<RibSurface>,
    /// Nearer the root and farther from it.
    pub faces: [LevelFace; 2],
    /// How far the surfaces were found from the exact sections at most, mm.
    pub deviation: f64,
}

/// A point of a curve by its share, 0 to 1, of the way along it.
type Along<'a> = Rc<dyn Fn(f64) -> Result<Vec2, String> + 'a>;

/// A curve of a loop.
#[derive(Clone)]
pub(crate) struct Edge<'a> {
    pub name: String,
    pub from: Vec2,
    pub to: Vec2,
    /// None: straight.
    curve: Option<(Along<'a>, Vec<f64>)>,
}

pub(crate) type Loop<'a> = Vec<Edge<'a>>;

impl<'a> Edge<'a> {
    pub fn straight(name: impl Into<String>, from: Vec2, to: Vec2) -> Self {
        Self {
            name: name.into(),
            from,
            to,
            curve: None,
        }
    }

    pub fn is_straight(&self) -> bool {
        self.curve.is_none()
    }

    pub fn at(&self, share: f64) -> Result<Vec2, String> {
        match &self.curve {
            None => Ok(vec2::lerp(self.from, self.to, share)),
            Some((curve, _)) => curve(share),
        }
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The same curve with its ends put on two points they lie on already but
    /// for rounding.
    pub fn between(mut self, from: Vec2, to: Vec2) -> Self {
        (self.from, self.to) = (from, to);
        self
    }

    /// The same curve from its end to its start.
    pub fn turned(self) -> Self {
        let curve = self.curve.map(|(curve, knots)| {
            let back: Along<'a> = Rc::new(move |share| curve(1.0 - share));
            (back, knots.iter().rev().map(|k| 1.0 - k).collect())
        });
        Self {
            name: self.name,
            from: self.to,
            to: self.from,
            curve,
        }
    }

    /// A curve of the wing's surface or of its offset: the side `side` of
    /// what `cut` leaves, between two of its own parameters.
    pub fn along_side(
        name: impl Into<String>,
        cut: &Rc<Trimmed<'a>>,
        side: Side,
        [from, to]: [f64; 2],
    ) -> Result<Self, String> {
        let i = match side {
            Side::Upper => 0,
            Side::Lower => 1,
        };
        let range = cut.range[i];
        // The corners to the last bit where the piece ends in them.
        let end = |w: f64, corner: usize| {
            if w == range[corner] {
                Ok(cut.corners[i][corner])
            } else {
                cut.curves[i].at(w)
            }
        };
        let (start, stop) = (end(from, 0)?, end(to, 1)?);
        let knots = cut.knots.iter().map(|k| (k - from) / (to - from)).collect();
        let of = Rc::clone(cut);
        let curve: Along<'a> = Rc::new(move |share| of.curves[i].at(from + share * (to - from)));
        Ok(Self {
            name: name.into(),
            from: start,
            to: stop,
            curve: Some((curve, knots)),
        })
    }

    /// The whole side of what `cut` leaves.
    pub fn side(
        name: impl Into<String>,
        cut: &Rc<Trimmed<'a>>,
        side: Side,
    ) -> Result<Self, String> {
        let i = match side {
            Side::Upper => 0,
            Side::Lower => 1,
        };
        Self::along_side(name, cut, side, cut.range[i])
    }
}

/// The straight pieces that close an outline, as edges with `prefix` before
/// their names.
pub(crate) fn closed_by<'a>(pieces: &[Closing], prefix: &str) -> Vec<Edge<'a>> {
    pieces
        .iter()
        .map(|p| Edge::straight(format!("{prefix}{}", p.name), p.from, p.to))
        .collect()
}

/// The envelope's section at `z` less what `shape` leaves out.
pub(crate) fn section<'a>(
    wing: &'a Wing,
    z: f64,
    shape: &RibShape,
) -> Result<Rc<Trimmed<'a>>, String> {
    section_on(wing, None, z, shape)
}

/// The same of the surface of one panel alone, which goes on straight past
/// its ends (None: of the whole wing).
pub(crate) fn section_on<'a>(
    wing: &'a Wing,
    panel: Option<usize>,
    z: f64,
    shape: &RibShape,
) -> Result<Rc<Trimmed<'a>>, String> {
    Trimmed::new(Cutter::level(wing, z).on(panel), shape).map(Rc::new)
}

/// The outline of a section, counter-clockwise from the nose along the lower
/// side.
pub(crate) fn outline<'a>(cut: &Rc<Trimmed<'a>>, prefix: &str) -> Result<Loop<'a>, String> {
    let mut edges = vec![Edge::side(format!("{prefix}lower"), cut, Side::Lower)?];
    edges.extend(closed_by(&cut.rear, prefix));
    edges.push(Edge::side(format!("{prefix}upper"), cut, Side::Upper)?.turned());
    edges.extend(closed_by(&cut.front, prefix));
    Ok(edges)
}

/// Whether each edge starts where the one before ends.
fn closes(edges: &[Edge<'_>]) -> bool {
    !edges.is_empty()
        && (0..edges.len()).all(|i| {
            let next = &edges[(i + 1) % edges.len()];
            vec2::distance(edges[i].to, next.from) <= JOINED
        })
}

/// A part of the solid between two places along z, with sections at even
/// distances: two of a straight part, four of a cubic one.
#[derive(Debug, Clone, Copy)]
struct Part {
    from: f64,
    to: f64,
    sections: usize,
    /// How far the cubic part this one is a half of was from the exact
    /// sections; infinite for one that is no half.
    whole: f64,
}

impl Part {
    fn at(&self, share: f64) -> f64 {
        self.from + (self.to - self.from) * share
    }

    fn places(&self) -> Vec<f64> {
        let last = (self.sections - 1) as f64;
        (0..self.sections)
            .map(|i| match i {
                0 => self.from,
                i if i + 1 == self.sections => self.to,
                i => self.at(i as f64 / last),
            })
            .collect()
    }
}

/// A section as it is made: every edge with its spline, None of a straight
/// one.
struct Row<'a> {
    loops: Vec<Loop<'a>>,
    splines: Vec<Vec<Option<Nurbs>>>,
}

impl Row<'_> {
    fn point(&self, l: usize, e: usize, share: f64) -> Vec2 {
        match &self.splines[l][e] {
            Some(spline) => spline.point(share),
            None => vec2::lerp(self.loops[l][e].from, self.loops[l][e].to, share),
        }
    }

    /// The edge's control points.
    fn control(&self, l: usize, e: usize) -> Vec<Vec2> {
        match &self.splines[l][e] {
            Some(spline) => spline.control.clone(),
            None => vec![self.loops[l][e].from, self.loops[l][e].to],
        }
    }

    fn face(&self, z: f64) -> LevelFace {
        let loops = self
            .loops
            .iter()
            .zip(&self.splines)
            .map(|(edges, splines)| {
                edges
                    .iter()
                    .zip(splines)
                    .map(|(edge, spline)| match spline {
                        Some(spline) => segment(edge.name.clone(), spline),
                        None => line(edge.name.clone(), edge.from, edge.to),
                    })
                    .collect()
            })
            .collect();
        LevelFace {
            plane: level(z),
            loops,
        }
    }
}

/// The plane parallel to the root at `z`, with the coordinates of the wing's
/// sections.
pub(crate) fn level(z: f64) -> Plane {
    Plane {
        origin: [0.0, 0.0, z],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    }
}

/// What gives the section at a place along z.
pub(crate) type SectionAt<'a, 'b> = &'b dyn Fn(f64) -> Result<Vec<Loop<'a>>, String>;

/// The error of a part whose sections are not all of one kind; `what` is the
/// part, as "the skin".
fn changes(what: &str) -> String {
    format!(
        "the nose or the tail of {what} changes its kind along the span: change its thickness, \
         its part of the chord or its panels a little"
    )
}

/// The sections of all the parts on common knots.
fn rows<'a>(
    parts: &[Part],
    section: SectionAt<'a, '_>,
    tolerance: f64,
    what: &str,
) -> Result<Vec<Vec<Row<'a>>>, String> {
    let mut made: Vec<(f64, Rc<Vec<Loop<'a>>>)> = Vec::new();
    let mut at = |z: f64| -> Result<Rc<Vec<Loop<'a>>>, String> {
        if let Some((_, loops)) = made.iter().find(|(there, _)| *there == z) {
            return Ok(Rc::clone(loops));
        }
        let loops = section(z)?;
        if !loops.iter().all(|edges| closes(edges)) {
            return Err(format!(
                "{what} has a section that does not close: change its thickness or its part of \
                 the chord"
            ));
        }
        let loops = Rc::new(loops);
        made.push((z, Rc::clone(&loops)));
        Ok(loops)
    };
    let sections: Vec<Vec<Rc<Vec<Loop<'a>>>>> = parts
        .iter()
        .map(|part| part.places().into_iter().map(&mut at).collect())
        .collect::<Result<_, String>>()?;
    let first = sections
        .first()
        .and_then(|part| part.first())
        .cloned()
        .ok_or_else(|| changes(what))?;
    let kind = |loops: &Vec<Loop<'a>>| -> Vec<Vec<(String, bool)>> {
        loops
            .iter()
            .map(|edges| {
                edges
                    .iter()
                    .map(|e| (e.name.clone(), e.is_straight()))
                    .collect()
            })
            .collect()
    };
    let wanted = kind(&first);
    if made.iter().any(|(_, loops)| kind(loops) != wanted) {
        return Err(changes(what));
    }
    // Every curved edge is fitted over all the sections at once: neighbors
    // share its knots, and two parts the section between them.
    let mut splines: Vec<Vec<Vec<Option<Nurbs>>>> =
        vec![wanted.iter().map(|l| vec![None; l.len()]).collect(); made.len()];
    for (l, edges) in first.iter().enumerate() {
        for (e, edge) in edges.iter().enumerate() {
            let Some((_, knots)) = &edge.curve else {
                continue;
            };
            let curves: Vec<_> = made
                .iter()
                .map(|(_, loops)| {
                    let edge = &loops[l][e];
                    move |share: f64| edge.at(share)
                })
                .collect();
            let curves: Vec<CurveFn<'_>> = curves.iter().map(|f| f as CurveFn<'_>).collect();
            let fitted = fit(&curves, stations_between(knots, 0.0, 1.0), tolerance)?;
            for ((mut spline, (_, loops)), out) in fitted.into_iter().zip(&made).zip(&mut splines) {
                let edge = &loops[l][e];
                spline.control[0] = edge.from;
                if let Some(last) = spline.control.last_mut() {
                    *last = edge.to;
                }
                out[l][e] = Some(spline);
            }
        }
    }
    Ok(parts
        .iter()
        .map(|part| {
            part.places()
                .iter()
                .filter_map(|z| {
                    let i = made.iter().position(|(there, _)| there == z)?;
                    Some(Row {
                        loops: Vec::clone(&made[i].1),
                        splines: splines[i].clone(),
                    })
                })
                .collect()
        })
        .collect())
}

/// How far `p` is from an edge near its share `at`.
fn away(edge: &Edge<'_>, p: Vec2, mut at: f64) -> Result<f64, String> {
    const STEP: f64 = 1e-5;
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let gap = vec2::sub(p, edge.at(at)?);
        best = best.min(vec2::norm(gap));
        let (low, high) = ((at - STEP).max(0.0), (at + STEP).min(1.0));
        let slope = vec2::scale(vec2::sub(edge.at(high)?, edge.at(low)?), 1.0 / (high - low));
        let speed = vec2::dot(slope, slope);
        if speed <= 0.0 {
            break;
        }
        at = (at + vec2::dot(gap, slope) / speed).clamp(0.0, 1.0);
    }
    Ok(best)
}

/// How far a part's surfaces are from the exact sections between its own.
fn deviation(part: &Part, rows: &[Row<'_>], section: SectionAt<'_, '_>) -> Result<f64, String> {
    const ROUND: usize = 32;
    let shares: &[f64] = if part.sections == 2 {
        &[0.5]
    } else {
        &[1.0 / 6.0, 0.5, 5.0 / 6.0]
    };
    let mut far = 0.0f64;
    for share in shares {
        let exact = section(part.at(*share))?;
        let alike = exact.len() == rows[0].loops.len()
            && exact
                .iter()
                .zip(&rows[0].loops)
                .all(|(a, b)| a.len() == b.len());
        if !alike {
            return Ok(f64::INFINITY);
        }
        for (l, edges) in exact.iter().enumerate() {
            for (e, edge) in edges.iter().enumerate() {
                let there = |s: f64| {
                    let row: Vec<Vec2> = rows.iter().map(|row| row.point(l, e, s)).collect();
                    between(&row, *share)
                };
                for (s, corner) in [(0.0, edge.from), (1.0, edge.to)] {
                    far = far.max(vec2::distance(there(s), corner));
                }
                if edge.is_straight() {
                    continue;
                }
                for k in 1..ROUND {
                    let s = k as f64 / ROUND as f64;
                    far = far.max(away(edge, there(s), s)?);
                }
            }
        }
    }
    Ok(far)
}

/// The surfaces between a part's sections; the `k`-th part's names are
/// numbered from the second on.
fn surfaces(part: &Part, k: usize, rows: &[Row<'_>]) -> Vec<RibSurface> {
    let planes: Vec<Plane> = part.places().into_iter().map(level).collect();
    let v_degree = part.sections as u32 - 1;
    let mut out = Vec::new();
    for (l, edges) in rows[0].loops.iter().enumerate() {
        for (e, edge) in edges.iter().enumerate() {
            let lines: Vec<Vec<Vec2>> = rows.iter().map(|row| row.control(l, e)).collect();
            let nu = lines[0].len();
            let mut poles: Vec<Vec3> = Vec::with_capacity(nu * planes.len());
            for i in 0..nu {
                let row: Vec<Vec3> = planes
                    .iter()
                    .zip(&lines)
                    .map(|(plane, line)| plane.point(line[i]))
                    .collect();
                poles.extend(bezier(&row));
            }
            let (u_degree, (u_knots, u_mults)) = match &rows[0].splines[l][e] {
                Some(spline) => (spline.degree as u32, spline.distinct_knots()),
                None => (1, (vec![0.0, 1.0], vec![2, 2])),
            };
            let name = if k == 0 {
                edge.name.clone()
            } else {
                format!("{}_{}", edge.name, k + 1)
            };
            out.push(RibSurface {
                name,
                u_degree,
                v_degree,
                nu,
                nv: planes.len(),
                poles,
                u_knots,
                u_mults,
                v_knots: vec![0.0, 1.0],
                v_mults: vec![v_degree + 1; 2],
            });
        }
    }
    out
}

/// The solid with these sections from the first to the last of `places`,
/// with an edge at each one between; `what` is what an error calls it.
pub(crate) fn solid<'a>(
    places: &[f64],
    chord: f64,
    section: SectionAt<'a, '_>,
    what: &str,
) -> Result<LevelSolid, String> {
    let mut parts: Vec<Part> = places
        .windows(2)
        .map(|w| Part {
            from: w[0],
            to: w[1],
            sections: 2,
            whole: f64::INFINITY,
        })
        .collect();
    if parts.is_empty() || parts.iter().any(|p| p.to - p.from <= JOINED) {
        return Err(format!(
            "{what} has no length: let it end farther from where it starts"
        ));
    }
    let tolerance = 2.0 * FIT_TOLERANCE * chord;
    let mut round = 0;
    let (rows, deviation) = loop {
        let rows = rows(&parts, section, FIT_TOLERANCE * chord, what)?;
        let far = parts
            .iter()
            .zip(&rows)
            .map(|(part, rows)| deviation(part, rows, section))
            .collect::<Result<Vec<f64>, _>>()?;
        round += 1;
        let done = |part: &Part, far: f64| {
            far <= tolerance || (far.is_finite() && far > NO_NEARER * part.whole)
        };
        if round > ROUNDS || parts.iter().zip(&far).all(|(part, far)| done(part, *far)) {
            break (rows, far.into_iter().fold(0.0, f64::max));
        }
        let mut finer = Vec::with_capacity(2 * parts.len());
        for (part, far) in parts.iter().zip(&far) {
            if done(part, *far) {
                finer.push(*part);
            } else if part.sections == 2 {
                finer.push(Part {
                    sections: 4,
                    ..*part
                });
            } else {
                let half = part.at(0.5);
                let part = Part {
                    whole: *far,
                    ..*part
                };
                finer.push(Part { to: half, ..part });
                finer.push(Part { from: half, ..part });
            }
        }
        parts = finer;
    };
    if !deviation.is_finite() {
        return Err(changes(what));
    }
    let surfaces = parts
        .iter()
        .zip(&rows)
        .enumerate()
        .flat_map(|(k, (part, rows))| surfaces(part, k, rows))
        .collect();
    let (Some(first), Some(last)) = (
        rows.first().and_then(|r| r.first()),
        rows.last().and_then(|r| r.last()),
    ) else {
        return Err(changes(what));
    };
    Ok(LevelSolid {
        surfaces,
        faces: [first.face(places[0]), last.face(places[places.len() - 1])],
        deviation,
    })
}

/// The area inside a loop, positive when it runs counter-clockwise.
pub fn loop_area(segments: &[NamedSegment]) -> f64 {
    let points: Vec<Vec2> = segments
        .iter()
        .flat_map(|s| crate::planar::dots(&s.geometry))
        .collect();
    (0..points.len())
        .map(|i| 0.5 * vec2::cross(points[i], points[(i + 1) % points.len()]))
        .sum()
}

impl LevelFace {
    /// The area of the face: its outside less its holes.
    pub fn area(&self) -> f64 {
        self.loops
            .iter()
            .enumerate()
            .map(|(i, one)| {
                let area = loop_area(one).abs();
                if i == 0 { area } else { -area }
            })
            .sum()
    }
}

/// The places a solid from `from` to `to` has edges at: its ends and the
/// wing's stations between them.
pub(crate) fn with_stations(wing: &Wing, from: f64, to: f64, more: &[f64]) -> Vec<f64> {
    const LEAST: f64 = 1e-3;
    let mut places = vec![from, to];
    let inner = wing
        .stations()
        .iter()
        .map(|s| s.z)
        .chain(more.iter().copied());
    for z in inner {
        if z > from + LEAST && z < to - LEAST && places.iter().all(|p| (p - z).abs() > LEAST) {
            places.push(z);
        }
    }
    places.sort_by(f64::total_cmp);
    places
}

/// A shape that leaves nothing out.
pub(crate) fn whole() -> RibShape {
    RibShape {
        thickness: 1.0,
        mode: crate::spec::RibMode::Conforming,
        orientation: crate::spec::Orientation::Root,
        chord_start_ratio: 0.0,
        chord_end_ratio: 1.0,
        leading_edge_setback: 0.0,
        trailing_edge_setback: 0.0,
        upper_allowance: 0.0,
        lower_allowance: 0.0,
        clearance: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A curve that is known only point by point is turned with its knots.
    #[test]
    fn a_turned_edge_runs_the_other_way() {
        let curve: Along<'_> = Rc::new(|t| Ok([4.0 * t, t * t]));
        let edge = Edge {
            name: "a".to_owned(),
            from: [0.0, 0.0],
            to: [4.0, 1.0],
            curve: Some((curve, vec![0.0, 0.25, 1.0])),
        }
        .turned();
        assert_eq!((edge.from, edge.to), ([4.0, 1.0], [0.0, 0.0]));
        assert_eq!(edge.at(0.25).unwrap(), [3.0, 0.5625]);
        assert_eq!(edge.curve.unwrap().1, [0.0, 0.75, 1.0]);
    }
}
