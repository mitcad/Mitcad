// SPDX-License-Identifier: MIT
//! An entity placed by a block reference (mitcad#4747): the map from a
//! block's coordinates to where a reference puts them ([`Placement`], an
//! affine map, since a reference may scale x and y differently), and an
//! entity's kind mapped by it ([`place_kind`]), for Explode, the block
//! editor and the snaps into references.
//!
//! A reference scaled alike along x and y (mirrored or not) is a
//! [`Similarity`]: its entities go through [`EntityKind::transform`], the
//! one per-kind mapping of the drafting (mitcad#4741), with text mirrored
//! as the reference shows it. Only what such a map cannot keep is refused:
//! a region, an entity MitCad does not read, a viewport and a table (its
//! drawn block is the file's).
//!
//! One scaled unequally maps only what stays the same kind under such a
//! map: lines, polylines without arcs or widths, points, construction
//! lines, splines, leaders, solids, wipeouts and solid hatches of straight
//! edges; anything else is refused in words.

use mitcad_geom2d::geometry::P2;

use super::Similarity;
use crate::entity::{Boundary, Common, EntityKind, HatchEdge, Insert};

/// How close two lengths are to be the same (a reference's scales).
const SAME: f64 = 1e-9;

/// An affine map of the plane: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

/// What a map that keeps shapes does: its scale and whether it mirrors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conformal {
    pub scale: f64,
    pub mirrored: bool,
}

impl Placement {
    pub const IDENTITY: Placement = Placement {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// The map of a reference's copy in column `col` and row `row`: the
    /// block's base point to the reference's point, scaled, turned (as the
    /// renderer draws it).
    pub fn of_insert(insert: &Insert, base: P2, col: u32, row: u32) -> Placement {
        let (s, c) = insert.rotation.sin_cos();
        let [sx, sy] = insert.scale;
        let dx = f64::from(col) * insert.column_spacing - sx * base[0];
        let dy = f64::from(row) * insert.row_spacing - sy * base[1];
        Placement {
            a: c * sx,
            b: s * sx,
            c: -s * sy,
            d: c * sy,
            e: insert.at[0] + c * dx - s * dy,
            f: insert.at[1] + s * dx + c * dy,
        }
    }

    /// From its six numbers `[a, b, c, d, e, f]`.
    pub fn of_array(v: [f64; 6]) -> Placement {
        Placement {
            a: v[0],
            b: v[1],
            c: v[2],
            d: v[3],
            e: v[4],
            f: v[5],
        }
    }

    pub fn to_array(self) -> [f64; 6] {
        [self.a, self.b, self.c, self.d, self.e, self.f]
    }

    pub fn apply(&self, p: P2) -> P2 {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// A direction mapped (without the move).
    pub fn vector(&self, v: P2) -> P2 {
        [self.a * v[0] + self.c * v[1], self.b * v[0] + self.d * v[1]]
    }

    /// This map, then `outer`.
    pub fn then(&self, outer: &Placement) -> Placement {
        Placement {
            a: outer.a * self.a + outer.c * self.b,
            b: outer.b * self.a + outer.d * self.b,
            c: outer.a * self.c + outer.c * self.d,
            d: outer.b * self.c + outer.d * self.d,
            e: outer.a * self.e + outer.c * self.f + outer.e,
            f: outer.b * self.e + outer.d * self.f + outer.f,
        }
    }

    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// The map back; None when it flattens the plane.
    pub fn inverse(&self) -> Option<Placement> {
        let det = self.determinant();
        if !det.is_finite() || det.abs() < 1e-300 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Placement {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }

    /// Its scale and mirroring when it keeps shapes (scales alike along
    /// every direction); None otherwise or when it flattens the plane.
    pub fn conformal(&self) -> Option<Conformal> {
        let sx = self.a.hypot(self.b);
        let sy = self.c.hypot(self.d);
        let tolerance = SAME * sx.max(sy).max(1.0);
        if !(sx.is_finite() && sx > 0.0)
            || (sx - sy).abs() > tolerance
            || (self.a * self.c + self.b * self.d).abs() > tolerance * sx
        {
            return None;
        }
        Some(Conformal {
            scale: sx,
            mirrored: self.determinant() < 0.0,
        })
    }

    /// The map as a similarity when it keeps shapes ([`Placement::conformal`]);
    /// None when it scales x and y differently.
    pub fn similarity(&self) -> Option<Similarity> {
        self.conformal()?;
        Some(Similarity {
            a: self.a,
            b: self.b,
            c: self.c,
            d: self.d,
            e: self.e,
            f: self.f,
        })
    }

    /// The direction angle a direction at `angle` takes.
    pub fn angle(&self, angle: f64) -> f64 {
        let v = self.vector([angle.cos(), angle.sin()]);
        v[1].atan2(v[0])
    }
}

impl From<Similarity> for Placement {
    fn from(m: Similarity) -> Placement {
        Placement {
            a: m.a,
            b: m.b,
            c: m.c,
            d: m.d,
            e: m.e,
            f: m.f,
        }
    }
}

/// Why an entity cannot be placed by a map that does not keep shapes.
fn unequal() -> String {
    "A block reference scaled differently along x and y can only be broken into lines, \
     straight polylines, points, splines and solid fills; its block has circles, arcs, \
     texts or other shapes."
        .to_string()
}

/// Why a kind is kept in its block, in words.
fn kept_in_block(kind: &EntityKind) -> String {
    format!(
        "A block's {} cannot be placed out of its block.",
        kind_words(kind)
    )
}

/// An entity's kind mapped by `m`. A block reference's extent is left to
/// be worked out again (`Drafting::place`); a hatch keeps no link to the
/// entities its boundary came from; a dimension is drawn anew where it is
/// now. Refused, in words, for a kind the map cannot keep (see the
/// module).
pub fn place_kind(kind: &EntityKind, m: &Placement) -> Result<EntityKind, String> {
    match m.similarity() {
        Some(s) => place_similar(kind, &s),
        None => place_affine(kind, m),
    }
}

/// An entity's common properties placed by `m`: its extended data's
/// points and lengths (by a map that keeps shapes) and the places its
/// annotative representations are moved apart by.
pub fn place_common(common: &mut Common, m: &Placement) {
    match m.similarity() {
        Some(s) => super::transform_common(common, &s),
        None => {
            if let Some(a) = common.annotative.as_deref_mut() {
                for rep in &mut a.scales {
                    rep.offset = rep.offset.map(|v| m.vector(v));
                }
            }
        }
    }
}

/// By a similarity: the drafting's own transform, text mirrored as the
/// reference shows it.
fn place_similar(kind: &EntityKind, m: &Similarity) -> Result<EntityKind, String> {
    if kind.refuses(m).is_some() || matches!(kind, EntityKind::Viewport(_) | EntityKind::Table(_)) {
        return Err(kept_in_block(kind));
    }
    let mut out = kind.clone();
    if !out.transform(m, true) {
        return Err(kept_in_block(kind));
    }
    match &mut out {
        EntityKind::Insert(i) => i.extent = None,
        EntityKind::Hatch(h) => {
            h.associative = false;
            for l in &mut h.loops {
                l.sources.clear();
            }
        }
        // Its drawn lines were in the block's place: the dimension is
        // drawn anew where it is now.
        EntityKind::Dimension(d) => {
            d.block = None;
            d.measurement = None;
        }
        EntityKind::ArcDimension(d) => {
            d.dimension.block = None;
            d.dimension.measurement = None;
        }
        _ => {}
    }
    Ok(out)
}

/// By a map that scales x and y differently: only the kinds that stay
/// what they are.
fn place_affine(kind: &EntityKind, m: &Placement) -> Result<EntityKind, String> {
    let mut out = kind.clone();
    match &mut out {
        EntityKind::Line(l) => {
            l.start = m.apply(l.start);
            l.end = m.apply(l.end);
        }
        EntityKind::Polyline(p) => {
            let frame = p.curve.as_ref().map_or(&[][..], |c| &c.frame[..]);
            let curved = p.width != 0.0
                || p.vertices
                    .iter()
                    .chain(frame)
                    .any(|v| v.bulge != 0.0 || v.start_width != 0.0 || v.end_width != 0.0);
            if curved {
                return Err(unequal());
            }
            for v in &mut p.vertices {
                v.at = m.apply(v.at);
            }
            // A spline fit's frame goes with it; tangents do not stay
            // tangents under such a map (mitcad#5221).
            if let Some(c) = p.curve.as_mut() {
                for v in &mut c.frame {
                    v.at = m.apply(v.at);
                }
                c.tangents.clear();
            }
            if p.curve.as_ref().is_some_and(|c| c.frame.is_empty()) {
                p.curve = None;
            }
        }
        EntityKind::Spline(s) => {
            for p in s.control.iter_mut().chain(s.fit.iter_mut()) {
                *p = m.apply(*p);
            }
            // Its end directions follow; its fit tolerance scales by the
            // map's mean factor (mitcad#5220).
            for t in [&mut s.start_tangent, &mut s.end_tangent]
                .into_iter()
                .flatten()
            {
                let d = m.vector(*t);
                let n = d[0].hypot(d[1]);
                if n.is_finite() && n > 0.0 {
                    *t = [d[0] / n, d[1] / n];
                }
            }
            s.fit_tolerance *= (m.a * m.d - m.b * m.c).abs().sqrt();
        }
        EntityKind::Point(p) => {
            p.at = m.apply(p.at);
            p.angle = m.angle(p.angle);
        }
        EntityKind::XLine(l) | EntityKind::Ray(l) => {
            l.base = m.apply(l.base);
            let d = m.vector(l.direction);
            let n = d[0].hypot(d[1]);
            if !(n.is_finite() && n > 0.0) {
                return Err("A construction line of the block has no direction there.".into());
            }
            l.direction = [d[0] / n, d[1] / n];
        }
        EntityKind::Hatch(h) => {
            let patterned = !h.solid && !h.pattern_lines.is_empty();
            if patterned || hatch_curved(h) {
                return Err(unequal());
            }
            for l in &mut h.loops {
                place_straight_boundary(&mut l.boundary, m);
                l.sources.clear();
            }
            h.associative = false;
            for s in &mut h.seeds {
                *s = m.apply(*s);
            }
        }
        EntityKind::Leader(l) => {
            for v in &mut l.vertices {
                *v = m.apply(*v);
            }
        }
        // Its frame follows (mitcad#5316).
        EntityKind::Wipeout(w) => w.map(&|p| m.apply(p)),
        EntityKind::Solid(s) | EntityKind::Trace(s) => {
            for p in &mut s.corners {
                *p = m.apply(*p);
            }
        }
        EntityKind::Circle(_)
        | EntityKind::Arc(_)
        | EntityKind::Ellipse(_)
        | EntityKind::Text(_)
        | EntityKind::AttDef(_)
        | EntityKind::MText(_)
        | EntityKind::Dimension(_)
        | EntityKind::Insert(_) => return Err(unequal()),
        other => return Err(kept_in_block(other)),
    }
    Ok(out)
}

/// A kind as a message names it.
fn kind_words(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Image(_) => "image",
        EntityKind::MLine(_) => "multiline",
        EntityKind::Region(_) => "region",
        EntityKind::Tolerance(_) => "geometric tolerance",
        EntityKind::ArcDimension(_) => "arc length dimension",
        EntityKind::MLeader(_) => "multileader",
        EntityKind::Table(_) => "table",
        EntityKind::Viewport(_) => "viewport",
        EntityKind::PdfUnderlay(_) => "PDF underlay",
        _ => "entity of a kind MitCad keeps as the file has it",
    }
}

/// Whether a hatch's boundary has arcs or curves.
fn hatch_curved(h: &crate::entity::Hatch) -> bool {
    h.loops.iter().any(|l| match &l.boundary {
        Boundary::Polyline { vertices, .. } => vertices.iter().any(|v| v.bulge != 0.0),
        Boundary::Edges { edges } => edges
            .iter()
            .any(|e| matches!(e, HatchEdge::Arc { .. } | HatchEdge::Ellipse { .. })),
    })
}

/// A hatch loop's straight boundary mapped (its arcs refused before).
fn place_straight_boundary(boundary: &mut Boundary, m: &Placement) {
    match boundary {
        Boundary::Polyline { vertices, .. } => {
            for v in vertices {
                v.at = m.apply(v.at);
            }
        }
        Boundary::Edges { edges } => {
            for edge in edges {
                match edge {
                    HatchEdge::Line { start, end } => {
                        *start = m.apply(*start);
                        *end = m.apply(*end);
                    }
                    HatchEdge::Spline { control, .. } => {
                        for p in control {
                            *p = m.apply(*p);
                        }
                    }
                    HatchEdge::Arc { .. } | HatchEdge::Ellipse { .. } => {}
                }
            }
        }
    }
}
