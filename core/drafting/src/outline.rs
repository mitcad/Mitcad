// SPDX-License-Identifier: MIT
//! What an entity takes on the plane (mitcad#4733): its curves on
//! `mitcad-geom2d`, its area or its box, from which its extent for the
//! spatial index and the exact tests of the queries come.
//!
//! Texts are found by the box their layout takes (mitcad#4744) in their
//! style's font, width factor and slant (mitcad#5015: the box they are
//! drawn in, [`Entity::outline`] with the style's [`TextFace`] the entity
//! keeps), dimensions by a box of their points until the dimension
//! drawing (mitcad#4745) gives their exact outlines; a block
//! reference by the rectangle its block's entities take
//! ([`crate::Tables::insert_extent`]), a tolerance by its frames' box
//! ([`crate::Tables::tolerance_extent`]). A region's body and an unknown
//! entity are not read: they take no place.

use std::f64::consts::TAU;
use std::sync::Arc;

use mitcad_geom2d::geometry::{Curve2, Nurbs, P2, angle_after, dist, norm, polygon_contains};

use crate::entity::{
    Boundary, Dimension, Ellipse, Entity, EntityKind, HatchEdge, Insert, MText, Text, TextFace,
    Vertex,
};
use crate::query::Spatial;
use crate::rect::{
    Extent, Rect, curve_touches_rect, distance_to_line, distance_to_polygon_area,
    line_touches_rect, polygon_touches_rect,
};
use crate::shx::FontLibrary;
use crate::store::StoreItem;
use crate::text::fonts::{FontMetrics, shape_metrics, sheet_metrics};
use crate::text::layout::{Laid, Look, Run, lay_out_text};

/// A letter's width over its height, for the boxes of texts.
pub(crate) const LETTER_WIDTH: f64 = 0.6;

/// What an entity takes on the plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// Curves (lines, arcs, ellipses, splines). A wide polyline's reach
    /// `half_width` to each side where it is widest and cover `bands`, the
    /// rings its width fills (mitcad#6196, `crate::wide`; empty without a
    /// width).
    Curves {
        curves: Vec<Curve2>,
        half_width: f64,
        bands: Vec<Vec<P2>>,
    },
    /// A filled area (a hatch): its boundary's curves and, for the test of
    /// a point inside, the boundary loops as polygons, even-odd.
    Area {
        boundary: Vec<Curve2>,
        rings: Vec<Vec<P2>>,
    },
    /// A polygon's area (a wipeout, the box of a text, a dimension or a
    /// block reference).
    Polygon(Vec<P2>),
    Point(P2),
    /// A construction line (both ways) or a ray (from `base` on).
    Infinite {
        base: P2,
        direction: P2,
        ray: bool,
    },
    /// Nothing to find (an empty text, a polyline without vertices).
    Nothing,
}

/// The arc (or line, without bulge) of a polyline segment from `p` to `q`
/// with DXF's bulge: the tangent of a quarter of its included angle,
/// positive counter-clockwise.
pub fn bulge_segment(p: P2, q: P2, bulge: f64) -> Curve2 {
    // One formula with the polylines of `mitcad-geom2d` (mitcad#4742).
    mitcad_geom2d::bulge::segment(p, q, bulge)
}

/// The segments of a chain of vertices with bulges.
pub fn bulge_curves(vertices: &[Vertex], closed: bool) -> Vec<Curve2> {
    let n = vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let segments = if closed { n } else { n - 1 };
    (0..segments)
        .map(|i| {
            let (v, w) = (&vertices[i], &vertices[(i + 1) % n]);
            bulge_segment(v.at, w.at, v.bulge)
        })
        .collect()
}

/// An ellipse or an elliptical arc on geom2d's curves.
pub fn ellipse_curve(e: &Ellipse) -> Curve2 {
    let major = norm(e.major_axis);
    let minor = major * e.ratio;
    let rotation = e.major_axis[1].atan2(e.major_axis[0]);
    let end = angle_after(e.start, e.end);
    if end - e.start >= TAU - 1e-12 {
        Curve2::Ellipse {
            center: e.center,
            major,
            minor,
            rotation,
        }
    } else {
        Curve2::EllipticalArc {
            center: e.center,
            major,
            minor,
            rotation,
            start: e.start,
            end,
        }
    }
}

/// A spline on geom2d's curves, when its knots fit its control points
/// and degree; else None (the caller takes its control polygon).
pub fn spline_curve(degree: u32, knots: &[f64], control: &[P2], weights: &[f64]) -> Option<Curve2> {
    let degree = degree as usize;
    let fits = degree >= 1
        && control.len() > degree
        && knots.len() == control.len() + degree + 1
        && (weights.is_empty() || weights.len() == control.len())
        && knots.windows(2).all(|k| k[0] <= k[1])
        && knots[degree] < knots[control.len()];
    fits.then(|| {
        Curve2::Nurbs(Nurbs {
            degree,
            control: control.to_vec(),
            weights: weights.to_vec(),
            knots: knots.to_vec(),
        })
    })
}

/// The lines of a chain of points.
pub(crate) fn chain(points: &[P2], closed: bool) -> Vec<Curve2> {
    let vertices: Vec<Vertex> = points.iter().map(|p| Vertex::at(*p)).collect();
    bulge_curves(&vertices, closed)
}

/// The corners of a box `width` by `height` whose lower left corner is
/// at `offset` from `at`, turned by `rotation` about `at`.
pub(crate) fn turned_box(at: P2, offset: P2, width: f64, height: f64, rotation: f64) -> Vec<P2> {
    let (s, c) = rotation.sin_cos();
    let turn = |x: f64, y: f64| {
        let (x, y) = (x + offset[0], y + offset[1]);
        [at[0] + x * c - y * s, at[1] + x * s + y * c]
    };
    vec![
        turn(0.0, 0.0),
        turn(width, 0.0),
        turn(width, height),
        turn(0.0, height),
    ]
}

/// The widths a text's box is measured with: its style's shape fonts as
/// the shared font library finds them ([`TextFace`], mitcad#5015), else
/// the sheets' font (a TrueType font is drawn stretched to the widths
/// the sheets' font lays out, `crate::text::fonts`).
fn face_metrics(face: Option<&TextFace>) -> Arc<dyn FontMetrics> {
    face.and_then(|f| shape_metrics(FontLibrary::shared(), &f.font, &f.big_font, None))
        .map_or_else(sheet_metrics, |m| m as Arc<dyn FontMetrics>)
}

/// The box of a single-line text, as the text layout places its letters
/// (mitcad#4744) in its style's font (`face`, mitcad#5015) at its own
/// width factor and slanted by its own oblique angle.
pub(crate) fn text_box(t: &Text, face: Option<&TextFace>) -> Outline {
    match lay_out_text(t, &*face_metrics(face)) {
        Some(laid) => Outline::Polygon(drawn_box(&laid, false)),
        None => Outline::Nothing,
    }
}

/// The box of a multiline text, as the text layout wraps and places its
/// lines in its style's font, width factor and oblique angle (`face`,
/// mitcad#5015; upright at width factor 1 in the sheets' font without
/// one).
pub(crate) fn mtext_box(m: &MText, face: Option<&TextFace>) -> Outline {
    // The style's look as `Tables::text_face` took it, checked there.
    let look = face.map_or_else(Look::default, |f| Look {
        width_factor: f.width_factor,
        oblique: f.oblique,
    });
    // Kept between picks and views (mitcad#5321).
    match crate::text::cache::laid_mtext(m, &face_metrics(face), &look).as_deref() {
        // A background mask's area is the text's too (mitcad#5222).
        Some(laid) => match m.mask.as_deref() {
            Some(mask) => Outline::Polygon(laid.grown_corners(mask.border(m.height)).to_vec()),
            None => Outline::Polygon(drawn_box(laid, true)),
        },
        None => Outline::Nothing,
    }
}

/// The box a laid-out text is drawn in: its layout's box when its letters
/// are upright; with slanted letters the hull of each run's box slanted
/// over its baseline as the letters are (a single-line text's
/// parallelogram), with the layout's box (`with_box`: a multiline text's,
/// as wide as it wraps).
pub(crate) fn drawn_box(laid: &Laid, with_box: bool) -> Vec<P2> {
    let slant = |r: &Run| {
        if r.oblique.is_finite() && r.oblique != 0.0 {
            r.oblique.tan() * r.height
        } else {
            0.0
        }
    };
    if laid.runs.iter().all(|r| slant(r) == 0.0) {
        return laid.corners();
    }
    let mut local: Vec<P2> = Vec::with_capacity(laid.runs.len() * 4 + 4);
    for r in &laid.runs {
        let (x, y, w, h) = (r.at[0], r.at[1], r.width, r.height);
        let s = slant(r);
        local.extend([[x, y], [x + w, y], [x + w + s, y + h], [x + s, y + h]]);
    }
    if with_box || local.is_empty() {
        let (x0, y0) = (laid.min[0], laid.min[1]);
        let (x1, y1) = (x0 + laid.size[0], y0 + laid.size[1]);
        local.extend([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    }
    convex_hull(local)
        .into_iter()
        .map(|p| laid.place(p))
        .collect()
}

/// The convex hull of points, counter-clockwise (Andrew's monotone
/// chain); the points themselves when fewer than three.
pub(crate) fn convex_hull(mut points: Vec<P2>) -> Vec<P2> {
    points.retain(|p| p[0].is_finite() && p[1].is_finite());
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut hull: Vec<P2> = Vec::with_capacity(points.len() * 2);
    // The lower chain from left to right, then the upper one back; each
    // chain's last point is the next one's first.
    for &p in &points {
        hull_push(&mut hull, p, 0);
    }
    hull.pop();
    let start = hull.len();
    for &p in points.iter().rev() {
        hull_push(&mut hull, p, start);
    }
    hull.pop();
    hull
}

/// Adds a point to a hull's chain from `start` on, the points before it
/// that would turn it clockwise taken out.
fn hull_push(hull: &mut Vec<P2>, p: P2, start: usize) {
    while hull.len() >= start + 2 {
        let (o, a) = (hull[hull.len() - 2], hull[hull.len() - 1]);
        let cross = (a[0] - o[0]) * (p[1] - o[1]) - (a[1] - o[1]) * (p[0] - o[0]);
        if cross > 0.0 {
            break;
        }
        hull.pop();
    }
    hull.push(p);
}

/// The box of a dimension's points.
fn dimension_box(d: &Dimension) -> Outline {
    let points = [
        Some(d.definition),
        Some(d.text_at),
        d.p13,
        d.p14,
        d.p15,
        d.p16,
    ];
    match Rect::of_points(points.into_iter().flatten()) {
        Some(r) => Outline::Polygon(r.corners().to_vec()),
        None => Outline::Nothing,
    }
}

/// A hatch loop's curves.
pub(crate) fn loop_curves(boundary: &Boundary) -> Vec<Curve2> {
    match boundary {
        Boundary::Polyline { vertices, closed } => bulge_curves(vertices, *closed),
        Boundary::Edges { edges } => edges.iter().filter_map(edge_curve).collect(),
    }
}

pub(crate) fn edge_curve(edge: &HatchEdge) -> Option<Curve2> {
    Some(match edge {
        HatchEdge::Line { start, end } => Curve2::Line { a: *start, b: *end },
        HatchEdge::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            ccw,
        } => {
            // Clockwise from start to end is counter-clockwise from end to
            // start.
            let (from, to) = if *ccw {
                (*start_angle, *end_angle)
            } else {
                (*end_angle, *start_angle)
            };
            let end = angle_after(from, to);
            if end - from >= TAU - 1e-12 {
                Curve2::Circle {
                    center: *center,
                    radius: *radius,
                    start: from,
                }
            } else {
                Curve2::Arc {
                    center: *center,
                    radius: *radius,
                    start: from,
                    end,
                }
            }
        }
        HatchEdge::Ellipse {
            center,
            major_axis,
            ratio,
            start,
            end,
            ccw,
        } => {
            let (from, to) = if *ccw { (*start, *end) } else { (*end, *start) };
            ellipse_curve(&Ellipse {
                center: *center,
                major_axis: *major_axis,
                ratio: *ratio,
                start: from,
                end: to,
            })
        }
        HatchEdge::Spline {
            degree,
            knots,
            control,
            weights,
        } => spline_curve(*degree, knots, control, weights)?,
    })
}

/// The points along curves, for a polygon of a loop.
fn ring(curves: &[Curve2]) -> Vec<P2> {
    chain_runs(
        curves
            .iter()
            .map(|c| {
                let (t0, t1) = c.domain();
                c.sample(t0, t1)
            })
            .collect(),
    )
}

/// Runs of points joined end to end into one ring (mitcad#4746): each run
/// turned to go on from where the one before it ended, so that a loop's
/// clockwise edges (a geom2d curve runs counter-clockwise) and edges
/// listed against the loop's direction join all the same.
pub(crate) fn chain_runs(mut runs: Vec<Vec<P2>>) -> Vec<P2> {
    // The first run goes towards the second.
    let turn_first = match (runs.first(), runs.get(1)) {
        (Some(a), Some(b)) => match (a.first(), a.last(), b.first(), b.last()) {
            (Some(s), Some(e), Some(ns), Some(ne)) => {
                let to_next = |p: P2| dist(p, *ns).min(dist(p, *ne));
                to_next(*s) < to_next(*e)
            }
            _ => false,
        },
        _ => false,
    };
    if turn_first {
        runs[0].reverse();
    }
    let mut out: Vec<P2> = Vec::new();
    for mut run in runs {
        if let (Some(last), Some(s), Some(e)) = (
            out.last().copied(),
            run.first().copied(),
            run.last().copied(),
        ) && dist(last, e) < dist(last, s)
        {
            run.reverse();
        }
        for p in run {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
    out
}

impl EntityKind {
    /// What the entity takes on the plane.
    pub fn outline(&self) -> Outline {
        match self {
            EntityKind::Line(l) => Outline::Curves {
                curves: vec![Curve2::Line {
                    a: l.start,
                    b: l.end,
                }],
                half_width: 0.0,
                bands: Vec::new(),
            },
            EntityKind::Polyline(p) => {
                if p.vertices.len() == 1 {
                    return Outline::Point(p.vertices[0].at);
                }
                let widest = p
                    .vertices
                    .iter()
                    .map(|v| v.start_width.max(v.end_width))
                    .fold(p.width, f64::max);
                match bulge_curves(&p.vertices, p.closed) {
                    curves if curves.is_empty() => Outline::Nothing,
                    curves => Outline::Curves {
                        curves,
                        half_width: (widest / 2.0).max(0.0),
                        bands: crate::wide::outline_bands(p),
                    },
                }
            }
            EntityKind::Circle(c) => Outline::Curves {
                curves: vec![Curve2::Circle {
                    center: c.center,
                    radius: c.radius,
                    start: 0.0,
                }],
                half_width: 0.0,
                bands: Vec::new(),
            },
            EntityKind::Arc(a) => Outline::Curves {
                curves: vec![Curve2::Arc {
                    center: a.center,
                    radius: a.radius,
                    start: a.start_angle,
                    end: angle_after(a.start_angle, a.end_angle),
                }],
                half_width: 0.0,
                bands: Vec::new(),
            },
            EntityKind::Ellipse(e) => Outline::Curves {
                curves: vec![ellipse_curve(e)],
                half_width: 0.0,
                bands: Vec::new(),
            },
            EntityKind::Spline(s) => {
                let curves = match spline_curve(s.degree, &s.knots, &s.control, &s.weights) {
                    Some(c) => vec![c],
                    None if s.control.len() >= 2 => chain(&s.control, s.closed),
                    None => chain(&s.fit, s.closed),
                };
                if curves.is_empty() {
                    return Outline::Nothing;
                }
                Outline::Curves {
                    curves,
                    half_width: 0.0,
                    bands: Vec::new(),
                }
            }
            EntityKind::Point(p) => Outline::Point(p.at),
            EntityKind::XLine(l) => Outline::Infinite {
                base: l.base,
                direction: l.direction,
                ray: false,
            },
            EntityKind::Ray(l) => Outline::Infinite {
                base: l.base,
                direction: l.direction,
                ray: true,
            },
            EntityKind::Text(t) => text_box(t, None),
            EntityKind::MText(m) => mtext_box(m, None),
            EntityKind::Hatch(h) => {
                let loops: Vec<Vec<Curve2>> =
                    h.loops.iter().map(|l| loop_curves(&l.boundary)).collect();
                let rings: Vec<Vec<P2>> = loops.iter().map(Vec::as_slice).map(ring).collect();
                let boundary: Vec<Curve2> = loops.into_iter().flatten().collect();
                if boundary.is_empty() {
                    return Outline::Nothing;
                }
                Outline::Area { boundary, rings }
            }
            EntityKind::Dimension(d) => dimension_box(d),
            EntityKind::Leader(l) => match chain(&l.vertices, false) {
                curves if curves.is_empty() => Outline::Nothing,
                curves => Outline::Curves {
                    curves,
                    half_width: 0.0,
                    bands: Vec::new(),
                },
            },
            EntityKind::Insert(i) => match i.extent {
                Some(r) => Outline::Polygon(r.corners().to_vec()),
                None => Outline::Point(i.at),
            },
            EntityKind::Wipeout(w) if w.boundary.is_empty() => Outline::Nothing,
            EntityKind::Wipeout(w) => Outline::Polygon(w.hidden()),
            EntityKind::AttDef(a) => a.outline(),
            EntityKind::Solid(s) | EntityKind::Trace(s) => s.outline(),
            EntityKind::Image(i) => i.outline(),
            EntityKind::MLine(m) => m.outline(),
            EntityKind::Tolerance(t) => t.outline(),
            EntityKind::ArcDimension(d) => d.outline(),
            EntityKind::MLeader(m) => m.outline(),
            EntityKind::Table(t) => t.outline(),
            EntityKind::Viewport(v) => v.outline(),
            EntityKind::PdfUnderlay(u) => u.outline(),
            // A proxy entity is its graphics, read only (mitcad#4752).
            EntityKind::Unknown(raw) => match crate::proxy::curves(raw) {
                curves if curves.is_empty() => Outline::Nothing,
                curves => Outline::Curves {
                    curves,
                    half_width: 0.0,
                    bands: Vec::new(),
                },
            },
            // A region is its loops' curves (mitcad#5218); one whose body
            // was not read takes no place and is found by nothing.
            EntityKind::Region(r) => r.outline(),
        }
    }
}

impl Outline {
    /// Its extent for the spatial index.
    pub fn extent(&self) -> Extent {
        match self {
            Outline::Curves {
                curves,
                half_width,
                bands,
            } => match Extent::of_curves(curves) {
                Extent::Rect(r) if *half_width > 0.0 => {
                    // A sharp corner's tip reaches farther than the width.
                    let r = r.inflate(*half_width);
                    let filled = Rect::of_points(bands.iter().flatten().copied());
                    Extent::of(Some(filled.map_or(r, |b| r.union(&b))))
                }
                e => e,
            },
            Outline::Area { boundary, .. } => Extent::of_curves(boundary),
            Outline::Polygon(points) => Extent::of(Rect::of_points(points.iter().copied())),
            Outline::Point(p) => Extent::of(Some(Rect { min: *p, max: *p })),
            Outline::Infinite { .. } => Extent::Unbounded,
            Outline::Nothing => Extent::Empty,
        }
    }

    /// The distance of `p` from it (zero inside an area).
    pub fn distance(&self, p: P2) -> f64 {
        match self {
            Outline::Curves { curves, bands, .. } => {
                let d = curves
                    .iter()
                    .map(|c| c.closest(p).1)
                    .fold(f64::INFINITY, f64::min);
                bands
                    .iter()
                    .map(|ring| distance_to_polygon_area(ring, p))
                    .fold(d, f64::min)
            }
            Outline::Area { boundary, rings } => {
                if inside_rings(rings, p) {
                    return 0.0;
                }
                boundary
                    .iter()
                    .map(|c| c.closest(p).1)
                    .fold(f64::INFINITY, f64::min)
            }
            Outline::Polygon(points) => distance_to_polygon_area(points, p),
            Outline::Point(q) => dist(p, *q),
            Outline::Infinite {
                base,
                direction,
                ray,
            } => distance_to_line(p, *base, *direction, *ray),
            Outline::Nothing => f64::INFINITY,
        }
    }

    /// Whether it touches the rectangle.
    pub fn touches(&self, r: &Rect) -> bool {
        match self {
            Outline::Curves { curves, bands, .. } => {
                curves.iter().any(|c| curve_touches_rect(c, r))
                    || bands.iter().any(|ring| polygon_touches_rect(ring, r))
            }
            Outline::Area { boundary, rings } => {
                boundary.iter().any(|c| curve_touches_rect(c, r)) || inside_rings(rings, r.center())
            }
            Outline::Polygon(points) => polygon_touches_rect(points, r),
            Outline::Point(p) => r.contains(*p),
            Outline::Infinite {
                base,
                direction,
                ray,
            } => line_touches_rect(*base, *direction, *ray, r),
            Outline::Nothing => false,
        }
    }
}

/// Inside loops by the even-odd rule over all of them.
fn inside_rings(rings: &[Vec<P2>], p: P2) -> bool {
    rings
        .iter()
        .filter(|ring| ring.len() >= 3 && polygon_contains(ring, p))
        .count()
        % 2
        == 1
}

impl Entity {
    /// What the entity takes on the plane: its kind's outline, a text's
    /// box in its style's font and look ([`Entity::text_face`],
    /// mitcad#5015).
    pub fn outline(&self) -> Outline {
        let Some(face) = self.text_face.as_deref() else {
            return self.kind.outline();
        };
        match &self.kind {
            EntityKind::Text(t) => text_box(t, Some(face)),
            EntityKind::MText(m) => mtext_box(m, Some(face)),
            EntityKind::AttDef(a) => a.outline_in(Some(face)),
            EntityKind::MLeader(m) => m.outline_in(Some(face)),
            kind => kind.outline(),
        }
    }
}

impl StoreItem for Entity {
    fn handle(&self) -> crate::handle::Handle {
        self.handle
    }

    /// An annotative object's with all its representations
    /// (mitcad#4901).
    fn extent(&self) -> Extent {
        if self.common.annotative.is_some() {
            return crate::annotation::extent(self);
        }
        self.outline().extent()
    }
}

impl Entity {
    /// A clipped block reference that shows something, with what it shows
    /// (mitcad#5314); None for anything else. One that shows nothing is
    /// found at its insertion point, as a reference of an empty block.
    fn shown_clip(&self) -> Option<(&Insert, &crate::xref::clip::ClipArea)> {
        match (&self.kind, self.clip_area.as_deref()) {
            (EntityKind::Insert(insert), Some(area)) if !area.is_empty() => Some((insert, area)),
            _ => None,
        }
    }

    /// The distance of `p` from what the entity itself takes: a clipped
    /// reference's from what it shows.
    fn own_distance(&self, p: P2) -> f64 {
        match self.shown_clip() {
            Some((insert, area)) => area.distance(insert, p),
            None => self.outline().distance(p),
        }
    }

    /// Whether what the entity itself takes touches `r`.
    fn own_touches(&self, r: &Rect) -> bool {
        match self.shown_clip() {
            Some((insert, area)) => area.touches(insert, r),
            None => self.outline().touches(r),
        }
    }
}

impl Spatial for Entity {
    /// An annotative object is found by any of its representations; a
    /// clipped block reference by what it shows (mitcad#5314).
    fn distance(&self, p: P2) -> f64 {
        let own = self.own_distance(p);
        if self.common.annotative.is_none() {
            return own;
        }
        crate::annotation::other_representations(self)
            .iter()
            .map(|e| e.outline().distance(p))
            .fold(own, f64::min)
    }

    fn touches(&self, r: &Rect) -> bool {
        self.own_touches(r)
            || (self.common.annotative.is_some()
                && crate::annotation::other_representations(self)
                    .iter()
                    .any(|e| e.outline().touches(r)))
    }
}
