// SPDX-License-Identifier: MIT
//! The transforms of the modify commands (mitcad#4741): a similarity of
//! the plane ([`Similarity`]: a move, a turn, a uniform scale, a mirror and
//! what they make together) and what it does to each entity kind
//! ([`EntityKind::transform`]), exactly: an arc stays an arc with its
//! angles turned (or swapped by a mirror), an ellipse keeps its ratio with
//! its parameters reversed by a mirror, a spline's control and fit points
//! move with its knots and weights as they are, a polyline's bulges change
//! sign in a mirror and its widths scale, a block reference's scale and
//! turn take the mirror (its x scale negative), a hatch's loops, pattern
//! lines and seeds go with it. Other applications' extended data follows
//! DXF's rules for its world points, displacements, directions, distances
//! and scale factors (groups 1011, 1012, 1013, 1041, 1042).
//!
//! Text in a mirror follows the drawing's `$MIRRTEXT`: 0 (the default)
//! keeps it readable (its alignment point mirrored, its justification
//! kept, its baseline along the mirrored one, reading left to right), 1
//! mirrors it (backwards or upside down, as the mirror line makes it).
//!
//! What cannot be moved exactly is refused before anything changes
//! ([`EntityKind::refuses`]): a region (its body is the file's) and an
//! entity MitCad does not read, and a sheet's viewport in a turn or a
//! mirror (its window stays upright). The sketch's mirror rules
//! (`core/sketch/src/modify.rs`) are the specification of what a mirror
//! keeps; the curves are `mitcad-geom2d`'s.
//!
//! These are the drafting's only per-kind transforms: Move, Rotate, Scale,
//! Mirror and Align ([`crate::modify::transform`]), the hot grip's modes
//! (mitcad#4739), a block reference's entities placed out of its block
//! ([`place_kind`], mitcad#4747; an affine [`Placement`] that scales x and y
//! differently keeps only the kinds that stay what they are) and a paste's
//! move and scale by the units (mitcad#4750) all go through them. An
//! entity's own [`Entity::transform`] also maps its extended data and the
//! places its annotative representations were moved apart by (mitcad#4901).

use std::f64::consts::{PI, TAU};

use mitcad_geom2d::geometry::{P2, norm, unit};
use serde::{Deserialize, Serialize};

use crate::entity::{
    Attrib, Boundary, Common, DimKind, Dimension, Entity, EntityKind, HatchEdge, Insert, Text,
    Vertex,
};
use crate::kinds::MLeaderContent;
use crate::raw::{Attached, RawGroup};

mod placement;

pub use placement::{Conformal, Placement, place_common, place_kind};

/// A similarity of the plane: `x' = a x + c y + e`, `y' = b x + d y + f`,
/// its linear part a turn and a uniform scale, with or without a mirror.
/// Saved as an annotative representation's map since its context data
/// was read (`ScaleRep::moved`, mitcad#5015).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Similarity {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Similarity {
    pub const IDENTITY: Similarity = Similarity {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// A move by `by`.
    pub fn translation(by: P2) -> Similarity {
        Similarity {
            e: by[0],
            f: by[1],
            ..Similarity::IDENTITY
        }
    }

    /// A turn by `angle` (radians, counter-clockwise) about `about`.
    pub fn rotation(about: P2, angle: f64) -> Similarity {
        let (s, c) = angle.sin_cos();
        Similarity::linear_about(about, c, s, -s, c)
    }

    /// A scale by `factor` about `about`.
    pub fn scaling(about: P2, factor: f64) -> Similarity {
        Similarity::linear_about(about, factor, 0.0, 0.0, factor)
    }

    /// The mirror in the line through `p` and `q`; None when they are the
    /// same point.
    pub fn mirror(p: P2, q: P2) -> Option<Similarity> {
        let dx = q[0] - p[0];
        let dy = q[1] - p[1];
        let length = dx.hypot(dy);
        if length.is_nan() || length <= 0.0 || !length.is_finite() {
            return None;
        }
        let (ux, uy) = (dx / length, dy / length);
        let a = ux * ux - uy * uy;
        let b = 2.0 * ux * uy;
        Some(Similarity::linear_about(p, a, b, b, -a))
    }

    /// The linear map `(a, b; c, d)` keeping `about` where it is.
    fn linear_about(about: P2, a: f64, b: f64, c: f64, d: f64) -> Similarity {
        Similarity {
            a,
            b,
            c,
            d,
            e: about[0] - (a * about[0] + c * about[1]),
            f: about[1] - (b * about[0] + d * about[1]),
        }
    }

    /// This map, then `outer`.
    pub fn then(&self, outer: &Similarity) -> Similarity {
        let o = outer;
        Similarity {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }

    /// Whether it only moves (its linear part the identity): lengths and
    /// angles are then kept exactly as they are.
    pub fn is_translation(&self) -> bool {
        self.a == 1.0 && self.b == 0.0 && self.c == 0.0 && self.d == 1.0
    }

    /// A point mapped.
    pub fn apply(&self, p: P2) -> P2 {
        if self.is_translation() {
            return [p[0] + self.e, p[1] + self.f];
        }
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// A vector mapped (the move left out).
    pub fn vector(&self, v: P2) -> P2 {
        if self.is_translation() {
            return v;
        }
        [self.a * v[0] + self.c * v[1], self.b * v[0] + self.d * v[1]]
    }

    /// A direction mapped, of unit length.
    pub fn direction(&self, v: P2) -> P2 {
        if self.is_translation() {
            return v;
        }
        unit(self.vector(v))
    }

    /// How much it scales lengths.
    pub fn factor(&self) -> f64 {
        if self.is_translation() {
            return 1.0;
        }
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// Whether it mirrors (turns the plane over).
    pub fn mirrors(&self) -> bool {
        self.a * self.d - self.b * self.c < 0.0
    }

    /// The angle the x axis is turned to.
    fn turn(&self) -> f64 {
        self.b.atan2(self.a)
    }

    /// A direction's angle mapped, from 0 to 2π (kept as it is by a move).
    pub fn angle(&self, theta: f64) -> f64 {
        if self.is_translation() {
            return theta;
        }
        let mapped = if self.mirrors() {
            self.turn() - theta
        } else {
            self.turn() + theta
        };
        norm_angle(mapped)
    }

    /// A length scaled.
    pub fn length(&self, l: f64) -> f64 {
        if self.is_translation() {
            l
        } else {
            l * self.factor()
        }
    }
}

/// An angle from 0 to 2π.
pub fn norm_angle(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// The angle a text's baseline takes where its mirrored baseline points
/// along `mirrored`, kept readable: the way that reads left to right (up
/// when the baseline is upright).
fn readable(mirrored: f64) -> f64 {
    let (s, c) = mirrored.sin_cos();
    if c > 1e-9 || (c.abs() <= 1e-9 && s > 0.0) {
        norm_angle(mirrored)
    } else {
        norm_angle(mirrored + PI)
    }
}

/// An arc's start and end angles (counter-clockwise from start to end)
/// mapped: turned, or swapped by a mirror.
fn arc_angles(m: &Similarity, start: f64, end: f64) -> (f64, f64) {
    if m.is_translation() {
        (start, end)
    } else if m.mirrors() {
        (m.angle(end), m.angle(start))
    } else {
        (m.angle(start), m.angle(end))
    }
}

/// An ellipse's parameters mapped: a mirror reverses them (the minor axis
/// changes side).
fn ellipse_params(m: &Similarity, start: f64, end: f64) -> (f64, f64) {
    if !m.mirrors() || end - start >= TAU - 1e-12 {
        (start, end)
    } else {
        (norm_angle(-end), norm_angle(-start))
    }
}

/// A text's rotation and flags (DXF 71: 2 backwards, 4 upside down)
/// mapped, by `$MIRRTEXT` in a mirror.
fn text_turn(m: &Similarity, rotation: f64, flags: &mut u8, mirror_text: bool) -> f64 {
    let mapped = m.angle(rotation);
    if !m.mirrors() {
        return mapped;
    }
    if !mirror_text {
        return readable(mapped);
    }
    // Mirrored: backwards along the opposite way, or upside down along the
    // mirrored baseline, whichever has the baseline reading left to right.
    if mapped.cos() < 0.0 {
        *flags ^= 2;
        norm_angle(mapped + PI)
    } else {
        *flags ^= 4;
        mapped
    }
}

fn map_text(t: &mut Text, m: &Similarity, mirror_text: bool) {
    t.at = m.apply(t.at);
    if let Some(p) = t.align_at.as_mut() {
        *p = m.apply(*p);
    }
    t.height = m.length(t.height);
    t.rotation = text_turn(m, t.rotation, &mut t.flags, mirror_text);
}

fn map_vertices(vertices: &mut [Vertex], m: &Similarity) {
    let mirrors = m.mirrors();
    for v in vertices {
        v.at = m.apply(v.at);
        if mirrors {
            v.bulge = -v.bulge;
        }
        v.start_width = m.length(v.start_width);
        v.end_width = m.length(v.end_width);
    }
}

fn map_dimension(d: &mut Dimension, m: &Similarity) {
    d.definition = m.apply(d.definition);
    d.text_at = m.apply(d.text_at);
    for p in [&mut d.p13, &mut d.p14, &mut d.p15, &mut d.p16]
        .into_iter()
        .flatten()
    {
        *p = m.apply(*p);
    }
    // DXF 50 (a linear dimension's line) is an angle of the plane; 52 (the
    // extension lines') is from the dimension line and 53 (the text's) from
    // its own place: those two turn with it and change sign in a mirror.
    if !m.is_translation() {
        if d.kind == DimKind::Linear {
            d.rotation = m.angle(d.rotation);
        }
        if m.mirrors() {
            d.oblique = -d.oblique;
            d.text_rotation = -d.text_rotation;
        }
    }
    // An angle measured stays; a length scales.
    let angular = matches!(d.kind, DimKind::Angular | DimKind::Angular3Point);
    if !angular && let Some(v) = d.measurement.as_mut() {
        *v = m.length(*v);
    }
    d.leader_length = m.length(d.leader_length);
}

/// A block reference's turn, scale and array spacing mapped: in a mirror
/// its x scale and column spacing change sign, its turn the mirrored one
/// and a half turn.
fn map_insert(i: &mut Insert, m: &Similarity) {
    i.at = m.apply(i.at);
    if m.is_translation() {
        return;
    }
    let s = m.factor();
    if m.mirrors() {
        i.rotation = norm_angle(m.angle(i.rotation) + PI);
        i.scale = [-s * i.scale[0], s * i.scale[1]];
        i.column_spacing *= -s;
    } else {
        i.rotation = m.angle(i.rotation);
        i.scale = [s * i.scale[0], s * i.scale[1]];
        i.column_spacing *= s;
    }
    i.row_spacing *= s;
}

fn map_attrib(a: &mut Attrib, m: &Similarity) {
    a.at = m.apply(a.at);
    a.height = m.length(a.height);
    if !m.is_translation() {
        // An attribute has no flags of its own: it stays readable.
        let mapped = m.angle(a.rotation);
        a.rotation = if m.mirrors() {
            readable(mapped)
        } else {
            mapped
        };
    }
}

pub(crate) fn map_edge(edge: &mut HatchEdge, m: &Similarity) {
    match edge {
        HatchEdge::Line { start, end } => {
            *start = m.apply(*start);
            *end = m.apply(*end);
        }
        HatchEdge::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            ccw,
        } => {
            *center = m.apply(*center);
            *radius = m.length(*radius);
            // The edge runs from its start to its end; a mirror keeps the
            // run and turns its sense.
            *start_angle = m.angle(*start_angle);
            *end_angle = m.angle(*end_angle);
            if m.mirrors() {
                *ccw = !*ccw;
            }
        }
        HatchEdge::Ellipse {
            center,
            major_axis,
            start,
            end,
            ccw,
            ..
        } => {
            *center = m.apply(*center);
            *major_axis = m.vector(*major_axis);
            if m.mirrors() {
                *start = -*start;
                *end = -*end;
                *ccw = !*ccw;
            }
        }
        HatchEdge::Spline { control, .. } => {
            for p in control {
                *p = m.apply(*p);
            }
        }
    }
}

impl EntityKind {
    /// Why this entity cannot take `m` exactly, in words; None when it
    /// can.
    pub fn refuses(&self, m: &Similarity) -> Option<&'static str> {
        match self {
            // A region whose body was not read (mitcad#5218): its loops
            // are not known.
            EntityKind::Region(r) if r.loops.is_empty() => {
                Some("A region’s shape is kept as its file has it")
            }
            EntityKind::Unknown(_) => Some("An entity MitCad does not read keeps its place"),
            EntityKind::Viewport(_) if m.mirrors() || m.b != 0.0 || m.a < 0.0 => {
                Some("A sheet’s viewport stays upright")
            }
            // A page is placed by a point, scales and a turn (mitcad#5219).
            EntityKind::PdfUnderlay(_) if m.mirrors() => Some("A PDF underlay is not mirrored"),
            _ => None,
        }
    }

    /// Maps the entity by `m` exactly; `mirror_text` is the drawing's
    /// `$MIRRTEXT`. False (nothing changed) for what
    /// [`EntityKind::refuses`] refuses.
    pub fn transform(&mut self, m: &Similarity, mirror_text: bool) -> bool {
        if self.refuses(m).is_some() {
            return false;
        }
        match self {
            EntityKind::Line(l) => {
                l.start = m.apply(l.start);
                l.end = m.apply(l.end);
            }
            EntityKind::Polyline(p) => {
                map_vertices(&mut p.vertices, m);
                p.width = m.length(p.width);
                // A fitted polyline's frame and its vertices' tangents
                // (mitcad#5221) go with it.
                if let Some(c) = p.curve.as_mut() {
                    map_vertices(&mut c.frame, m);
                    for t in c.tangents.iter_mut().flatten() {
                        *t = m.angle(*t);
                    }
                }
            }
            EntityKind::Circle(c) => {
                c.center = m.apply(c.center);
                c.radius = m.length(c.radius);
            }
            EntityKind::Arc(a) => {
                a.center = m.apply(a.center);
                a.radius = m.length(a.radius);
                (a.start_angle, a.end_angle) = arc_angles(m, a.start_angle, a.end_angle);
            }
            EntityKind::Ellipse(e) => {
                e.center = m.apply(e.center);
                e.major_axis = m.vector(e.major_axis);
                (e.start, e.end) = ellipse_params(m, e.start, e.end);
            }
            EntityKind::Spline(s) => {
                for p in s.control.iter_mut().chain(s.fit.iter_mut()) {
                    *p = m.apply(*p);
                }
                // Its end directions and fit tolerance follow
                // (mitcad#5220).
                for t in [&mut s.start_tangent, &mut s.end_tangent]
                    .into_iter()
                    .flatten()
                {
                    *t = m.direction(*t);
                }
                s.fit_tolerance = m.length(s.fit_tolerance);
            }
            EntityKind::Point(p) => {
                p.at = m.apply(p.at);
                p.angle = m.angle(p.angle);
            }
            EntityKind::XLine(l) | EntityKind::Ray(l) => {
                l.base = m.apply(l.base);
                l.direction = m.direction(l.direction);
            }
            EntityKind::Text(t) => map_text(t, m, mirror_text),
            EntityKind::AttDef(a) => map_text(&mut a.text, m, mirror_text),
            EntityKind::MText(t) => {
                t.at = m.apply(t.at);
                t.height = m.length(t.height);
                t.width = m.length(t.width);
                // Its box's height and its columns (mitcad#5222).
                t.defined_height = m.length(t.defined_height);
                if let Some(c) = t.columns.as_deref_mut() {
                    c.width = m.length(c.width);
                    c.gutter = m.length(c.gutter);
                    for h in &mut c.heights {
                        *h = m.length(*h);
                    }
                }
                if !m.is_translation() {
                    let mapped = m.angle(t.rotation);
                    // A multiline text has no backwards form: readable.
                    t.rotation = if m.mirrors() {
                        readable(mapped)
                    } else {
                        mapped
                    };
                }
            }
            EntityKind::Hatch(h) => {
                for l in &mut h.loops {
                    match &mut l.boundary {
                        Boundary::Polyline { vertices, .. } => map_vertices(vertices, m),
                        Boundary::Edges { edges } => {
                            for edge in edges {
                                map_edge(edge, m);
                            }
                        }
                    }
                }
                h.angle = m.angle(h.angle);
                h.scale = m.length(h.scale);
                for line in &mut h.pattern_lines {
                    line.angle = m.angle(line.angle);
                    line.base = m.apply(line.base);
                    line.offset = m.vector(line.offset);
                    for dash in &mut line.dashes {
                        *dash = m.length(*dash);
                    }
                }
                for p in &mut h.seeds {
                    *p = m.apply(*p);
                }
            }
            EntityKind::Dimension(d) => map_dimension(d, m),
            EntityKind::ArcDimension(d) => {
                map_dimension(&mut d.dimension, m);
                (d.start_angle, d.end_angle) = arc_angles(m, d.start_angle, d.end_angle);
                if let Some(p) = d.p17.as_mut() {
                    *p = m.apply(*p);
                }
            }
            EntityKind::Leader(l) => {
                for p in &mut l.vertices {
                    *p = m.apply(*p);
                }
            }
            EntityKind::Insert(i) => {
                map_insert(i, m);
                for a in &mut i.attributes {
                    map_attrib(a, m);
                }
            }
            // Its frame follows: a turned wipeout keeps its turn
            // (mitcad#5316).
            EntityKind::Wipeout(w) => w.map(&|p| m.apply(p)),
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                for p in &mut s.corners {
                    *p = m.apply(*p);
                }
                s.thickness = m.length(s.thickness);
            }
            EntityKind::Image(i) => {
                i.at = m.apply(i.at);
                i.u = m.vector(i.u);
                i.v = m.vector(i.v);
            }
            EntityKind::MLine(l) => {
                l.start = m.apply(l.start);
                l.scale = m.length(l.scale);
                for v in &mut l.vertices {
                    v.at = m.apply(v.at);
                    v.direction = m.direction(v.direction);
                    v.miter = m.direction(v.miter);
                    for e in &mut v.elements {
                        for x in e.params.iter_mut().chain(e.fill.iter_mut()) {
                            *x = m.length(*x);
                        }
                    }
                }
            }
            EntityKind::Tolerance(t) => {
                t.at = m.apply(t.at);
                if !m.is_translation() {
                    let mapped = m.angle(t.direction[1].atan2(t.direction[0]));
                    let turned = if m.mirrors() {
                        readable(mapped)
                    } else {
                        mapped
                    };
                    t.direction = [turned.cos(), turned.sin()];
                }
            }
            EntityKind::MLeader(l) => {
                l.arrow_size = m.length(l.arrow_size);
                l.landing_gap = m.length(l.landing_gap);
                l.scale = m.length(l.scale);
                for branch in &mut l.leaders {
                    branch.landing = m.apply(branch.landing);
                    branch.direction = m.vector(branch.direction);
                    branch.dogleg_length = m.length(branch.dogleg_length);
                    for line in &mut branch.lines {
                        for p in line {
                            *p = m.apply(*p);
                        }
                    }
                }
                match &mut l.content {
                    MLeaderContent::Nothing => {}
                    MLeaderContent::Text {
                        at,
                        height,
                        width,
                        rotation,
                        ..
                    } => {
                        *at = m.apply(*at);
                        *height = m.length(*height);
                        *width = m.length(*width);
                        if !m.is_translation() {
                            let mapped = m.angle(*rotation);
                            *rotation = if m.mirrors() {
                                readable(mapped)
                            } else {
                                mapped
                            };
                        }
                    }
                    MLeaderContent::Block {
                        at,
                        scale,
                        rotation,
                        ..
                    } => {
                        let mut placed = Insert {
                            block: crate::handle::Handle::NONE,
                            at: *at,
                            scale: *scale,
                            rotation: *rotation,
                            columns: 1,
                            rows: 1,
                            column_spacing: 0.0,
                            row_spacing: 0.0,
                            attributes: Vec::new(),
                            extent: None,
                        };
                        map_insert(&mut placed, m);
                        *at = placed.at;
                        *scale = placed.scale;
                        *rotation = placed.rotation;
                    }
                }
            }
            EntityKind::Table(t) => {
                t.at = m.apply(t.at);
                if !m.is_translation() {
                    let mapped = m.angle(t.direction[1].atan2(t.direction[0]));
                    let turned = if m.mirrors() {
                        readable(mapped)
                    } else {
                        mapped
                    };
                    t.direction = [turned.cos(), turned.sin()];
                    for h in t.row_heights.iter_mut().chain(t.column_widths.iter_mut()) {
                        *h = m.length(*h);
                    }
                }
            }
            EntityKind::Viewport(v) => {
                // Moved and scaled only (refused above otherwise): the
                // window on the sheet grows, the model it shows stays.
                v.center = m.apply(v.center);
                v.width = m.length(v.width);
                v.height = m.length(v.height);
            }
            EntityKind::Region(r) => {
                // Its loops (mitcad#5218); a mirror turns their sense, so
                // each is run the other way to keep its area on its left.
                // Its body (in the entity or the data storage) is written
                // anew from them.
                for l in &mut r.loops {
                    for e in &mut l.edges {
                        map_edge(e, m);
                    }
                    if m.mirrors() {
                        crate::region::reverse_loop(l);
                    }
                }
                r.body.clear();
                r.stored.clear();
            }
            EntityKind::PdfUnderlay(u) => {
                // Moved, scaled and turned (mirroring refused above).
                u.at = m.apply(u.at);
                let k = m.length(1.0);
                u.scale = [u.scale[0] * k, u.scale[1] * k];
                u.rotation = m.angle(u.rotation);
            }
            EntityKind::Unknown(_) => return false,
        }
        true
    }
}

impl Entity {
    /// Maps the entity by `m` exactly ([`EntityKind::transform`]), with
    /// what its common properties hold ([`transform_common`]). False, with
    /// nothing changed, for what [`EntityKind::refuses`] refuses.
    pub fn transform(&mut self, m: &Similarity, mirror_text: bool) -> bool {
        if !self.kind.transform(m, mirror_text) {
            return false;
        }
        transform_common(&mut self.common, m);
        true
    }
}

/// What an entity's common properties hold mapped by `m`: its extended
/// data ([`transform_xdata`]), the places its annotative
/// representations were moved apart by (each representation's own sizes
/// follow from the entity's, `crate::annotation::at_representation`) and
/// the map of each representation's context data object (mitcad#5015:
/// `ScaleRep::moved`, the object's points and sizes as
/// `crate::annotation::context_object` gives them). A representation's
/// own block (a dimension's) is mapped where the dimension's is
/// ([`crate::modify::transform`]).
pub fn transform_common(common: &mut Common, m: &Similarity) {
    transform_xdata(&mut common.attached, m);
    let Some(a) = common.annotative.as_deref_mut() else {
        return;
    };
    for rep in &mut a.scales {
        if !m.is_translation() {
            rep.offset = rep.offset.map(|v| m.vector(v));
        }
        if !rep.context.is_none() {
            rep.moved = moved_then(rep.moved, m);
        }
    }
}

/// A context data object's map `before` (None: not moved), then `m`;
/// None when they make no move (within rounding), so that an object
/// moved there and back is written as the file had it.
pub fn moved_then(before: Option<Similarity>, m: &Similarity) -> Option<Similarity> {
    let next = before.unwrap_or(Similarity::IDENTITY).then(m);
    let still = (next.a - 1.0).abs() <= 1e-12
        && next.b.abs() <= 1e-12
        && next.c.abs() <= 1e-12
        && (next.d - 1.0).abs() <= 1e-12
        && next.e.abs() <= 1e-9
        && next.f.abs() <= 1e-9;
    (!still).then_some(next)
}

/// Other applications' extended data mapped by DXF's rules: a world
/// point (1011, 1021) mapped, a world displacement (1012, 1022) turned and
/// scaled, a world direction (1013, 1023) turned, a distance (1041) and a
/// scale factor (1042) scaled. Groups whose values do not read stay as
/// they are.
pub fn transform_xdata(attached: &mut Attached, m: &Similarity) {
    if m.is_translation() && m.e == 0.0 && m.f == 0.0 {
        return;
    }
    for x in &mut attached.xdata {
        let groups = &mut x.groups;
        let mut i = 0;
        while i < groups.len() {
            let code = groups[i].0;
            match code {
                1011..=1013 => {
                    let j = i + 1;
                    let paired = j < groups.len() && groups[j].0 == code + 10;
                    let x_value = groups[i].1.trim().parse::<f64>().ok();
                    let y_value = if paired {
                        groups[j].1.trim().parse::<f64>().ok()
                    } else {
                        None
                    };
                    if let (Some(px), Some(py)) = (x_value, y_value) {
                        let p = [px, py];
                        let q = match code {
                            1011 => m.apply(p),
                            1012 => m.vector(p),
                            _ => {
                                if norm(p) > 0.0 {
                                    m.direction(p)
                                } else {
                                    p
                                }
                            }
                        };
                        groups[i] = RawGroup(code, number_text(q[0]));
                        groups[j] = RawGroup(code + 10, number_text(q[1]));
                        i = j;
                    }
                }
                1041 | 1042 => {
                    if let Ok(v) = groups[i].1.trim().parse::<f64>() {
                        groups[i] = RawGroup(code, number_text(m.length(v)));
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// A real number as a group's text: the shortest text that reads back
/// the same.
fn number_text(v: f64) -> String {
    format!("{v}")
}

#[cfg(test)]
mod tests;
