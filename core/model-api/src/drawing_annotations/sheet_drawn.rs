// SPDX-License-Identifier: MIT
//! What is drawn on a sheet picked, snapped to and annotated (mitcad#5553;
//! reference/drawing-annotations.md, "Annotations of what is drawn on the
//! sheet"): the lines, arcs and circles the sheet's Line, Rectangle,
//! Circle and Arc drew there (sheet mm, outside the model) as a view's
//! edges are.
//!
//! - `drawing_pick` with `"view": 0` answers on them: a click near an end
//!   or a centre picks that point, else the line, arc or circle under it,
//!   as the type or want takes them (an Auto dimension's `alone` too);
//!   with `"want": "snap"` the point a click snaps to: an end or a corner,
//!   a line's middle, a centre, a quadrant, where two drawn curves cross or
//!   a drawn curve crosses a view's visible edge, else the nearest point on
//!   a drawn curve.
//! - `add_drawing_annotation` without a view (or `"view": 0`) whose picks
//!   are drawn picks (`{"item": 7, "point": "start"}`) or sheet points
//!   makes a linear, an angle, a radius or a diameter dimension, a center
//!   mark or a centerline of them ([`DrawnAnnotation`]): one line alone is
//!   its length, an arc its radius, a circle its diameter, two lines that
//!   cross an angle. It is laid out on every draw from the items as they
//!   are drawn then, so it follows them when they are edited or dragged.
//! - A note or a balloon there too (mitcad#5682): its arrow on the drawn
//!   point, line, arc or circle picked, its text where it is placed; a
//!   balloon's number is its `text`, the sheet's next one when none is
//!   given. Its arrow slides along what it points at.
//! - A drag of one snaps as a view's annotation's does (mitcad#5682,
//!   [`snap_moved_drawn`]): a dimension to the spacing of the dimension
//!   placed before it, a note's leader to 45 degrees, and everything to
//!   the sheet's grid while Snap to Grid is on.

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::internal::drawing::DIMENSION_TEXT;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::ViewCurve;
use mitcad_model_drawing::annotate::{
    self, Along, AnnotationType, Frame, PickPoint, Seen, SketchItem, ViewAnnotation, Want,
};
use mitcad_model_drawing::clip::ViewMap;
use mitcad_model_drawing::compose::Bounds;
use mitcad_model_drawing::def::{Drawing, DrawingDefaults};
use mitcad_model_drawing::drawn_def::{DRAWN_KINDS, DrawnAnnotation, DrawnPick, DrawnShape};
use mitcad_model_drawing::sheet::Group;
// Notes and balloons on what is drawn, and the drags' snaps (mitcad#5682).
use mitcad_model_drawing::drawn_def::drawn_leader;
use mitcad_model_drawing::{grid, spacing};

use super::super::ApiError;
use super::super::annotations::Units as WordUnits;
use super::super::drawing_spacing;
use super::super::drawings::Evaluated;
use super::{
    AddAnnotationCommand, Asked, CENTER_TEXT_OF_LINEAR, EditAnnotationCommand, PickInput,
    SECTOR_OF_ANGLE, add_annotation_notice, bounds_json, default_format, dimension_words,
    measured_text, noun, sheet_word_units, written_in,
};
// A balloon's next number and the spacing of the dimension before
// (mitcad#5682).
use super::super::drawing_spacing::DrawingSpacingOps;
use super::super::drawing_tables::DrawingTablesOps;
use super::super::drawings::{DrawingsOps, group_json};
use super::DrawingAnnotationsOps;

/// How near a click (sheet mm) a drawn point or curve must be to be
/// picked or snapped to: a view's reach.
const REACH: f64 = annotate::PICK_REACH;

/// Points closer than this (sheet mm) are one.
const SAME: f64 = 1e-9;

/// Why a view's pick is no pick of what is drawn on the sheet.
const NOT_ON_SHEET: &str = "an annotation of what is drawn on the sheet picks the lines and circles drawn there, \
     not the model's edges";

/// Why a pick of what is drawn on the sheet is no pick of a view.
pub(super) const NOT_ON_VIEW: &str = "a line or a circle drawn on the sheet is picked on the sheet: give the annotation no \
     view";

/// Why nothing drawn is under a click.
const NOTHING_DRAWN: &str =
    "nothing drawn on the sheet there: click a line, a circle or a corner drawn on the sheet";

/// What a drawn pick is as the layout sees it, on the sheet at 1:1.
fn seen_of(shape: DrawnShape) -> Seen {
    match shape {
        DrawnShape::Point(p) => Seen::Point(p),
        DrawnShape::Line(a, b) => Seen::Line(a, b),
        DrawnShape::Circle {
            center,
            radius,
            arc,
        } => Seen::Circle {
            center,
            radius,
            end_on: true,
            across: [1.0, 0.0],
            arc,
        },
    }
}

/// Whether an `add_drawing_annotation` is of what is drawn on the sheet:
/// no view (or view 0) and an annotation type it takes, with picks.
pub(crate) fn adds_on_sheet(c: &AddAnnotationCommand) -> bool {
    let on_sheet = match c.view {
        None => !c.picks.is_empty(),
        Some(view) => view == 0,
    };
    on_sheet
        && match Asked::of(&c.kind) {
            Some(Asked::Dimension) => true,
            Some(Asked::Type(kind)) => DRAWN_KINDS.contains(&kind),
            None => false,
        }
}

// --- Geometry of what is drawn ------------------------------------------------

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn on_circle(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

/// Whether an angle lies on an arc's sweep (none: a whole circle).
fn in_sweep(angle: f64, arc: Option<(f64, f64)>) -> bool {
    match arc {
        None => true,
        Some((start, end)) => (angle - start).rem_euclid(TAU) <= (end - start) + 1e-9,
    }
}

/// The point of a segment nearest `q`.
fn segment_foot(q: P2, a: P2, b: P2) -> P2 {
    let d = sub(b, a);
    let length = d[0] * d[0] + d[1] * d[1];
    if length < SAME {
        return a;
    }
    let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / length).clamp(0.0, 1.0);
    [a[0] + t * d[0], a[1] + t * d[1]]
}

/// A curve of the sheet: a drawn item's or a view's visible edge's.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Curve {
    Line(P2, P2),
    Circle {
        center: P2,
        radius: f64,
        arc: Option<(f64, f64)>,
    },
}

impl Curve {
    fn of(shape: DrawnShape) -> Option<Self> {
        match shape {
            DrawnShape::Point(_) => None,
            DrawnShape::Line(a, b) => Some(Self::Line(a, b)),
            DrawnShape::Circle {
                center,
                radius,
                arc,
            } => Some(Self::Circle {
                center,
                radius,
                arc,
            }),
        }
    }

    /// Its point nearest `q`.
    fn nearest(&self, q: P2) -> P2 {
        match *self {
            Self::Line(a, b) => segment_foot(q, a, b),
            Self::Circle {
                center,
                radius,
                arc,
            } => {
                let d = sub(q, center);
                let angle = d[1].atan2(d[0]);
                match arc {
                    Some((start, end)) if !in_sweep(angle, arc) => {
                        let (s, e) = (
                            on_circle(center, radius, start),
                            on_circle(center, radius, end),
                        );
                        if dist(q, s) <= dist(q, e) { s } else { e }
                    }
                    _ => on_circle(center, radius, angle),
                }
            }
        }
    }

    fn distance(&self, q: P2) -> f64 {
        dist(q, self.nearest(q))
    }

    /// Whether a point found on its whole line or circle lies on it.
    fn holds(&self, p: P2) -> bool {
        match *self {
            Self::Line(a, b) => dist(segment_foot(p, a, b), p) <= 1e-7,
            Self::Circle { center, arc, .. } => {
                let d = sub(p, center);
                in_sweep(d[1].atan2(d[0]), arc)
            }
        }
    }

    /// Where it and `other` cross, each point on both.
    fn crossings(&self, other: &Self) -> Vec<P2> {
        let found = match (*self, *other) {
            (Self::Line(a1, b1), Self::Line(a2, b2)) => {
                let d1 = sub(b1, a1);
                let d2 = sub(b2, a2);
                let cross = d1[0] * d2[1] - d1[1] * d2[0];
                if cross.abs() < 1e-12 {
                    Vec::new()
                } else {
                    let w = sub(a2, a1);
                    let t = (w[0] * d2[1] - w[1] * d2[0]) / cross;
                    vec![[a1[0] + t * d1[0], a1[1] + t * d1[1]]]
                }
            }
            (Self::Line(a, b), Self::Circle { center, radius, .. })
            | (Self::Circle { center, radius, .. }, Self::Line(a, b)) => {
                line_circle(a, b, center, radius)
            }
            (
                Self::Circle {
                    center: c1,
                    radius: r1,
                    ..
                },
                Self::Circle {
                    center: c2,
                    radius: r2,
                    ..
                },
            ) => circle_circle(c1, r1, c2, r2),
        };
        found
            .into_iter()
            .filter(|p| self.holds(*p) && other.holds(*p))
            .collect()
    }

    /// Its points for a mark drawn along it (`outline`).
    fn outline(&self) -> Vec<P2> {
        match *self {
            Self::Line(a, b) => vec![a, b],
            Self::Circle {
                center,
                radius,
                arc,
            } => {
                let (start, end) = arc.unwrap_or((0.0, TAU));
                let n = 48;
                (0..=n)
                    .map(|k| on_circle(center, radius, start + (end - start) * k as f64 / n as f64))
                    .collect()
            }
        }
    }
}

fn line_circle(a: P2, b: P2, center: P2, radius: f64) -> Vec<P2> {
    let d = sub(b, a);
    let f = sub(a, center);
    let qa = d[0] * d[0] + d[1] * d[1];
    if qa < SAME {
        return Vec::new();
    }
    let qb = 2.0 * (f[0] * d[0] + f[1] * d[1]);
    let qc = f[0] * f[0] + f[1] * f[1] - radius * radius;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < -1e-12 {
        return Vec::new();
    }
    let root = disc.max(0.0).sqrt();
    let mut out = Vec::new();
    for t in [(-qb - root) / (2.0 * qa), (-qb + root) / (2.0 * qa)] {
        let p = [a[0] + t * d[0], a[1] + t * d[1]];
        if !out.iter().any(|q| dist(*q, p) < 1e-9) {
            out.push(p);
        }
    }
    out
}

fn circle_circle(c1: P2, r1: f64, c2: P2, r2: f64) -> Vec<P2> {
    let d = dist(c1, c2);
    if d < SAME || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let u = [(c2[0] - c1[0]) / d, (c2[1] - c1[1]) / d];
    let m = [c1[0] + a * u[0], c1[1] + a * u[1]];
    if h < 1e-9 {
        return vec![m];
    }
    vec![
        [m[0] - h * u[1], m[1] + h * u[0]],
        [m[0] + h * u[1], m[1] - h * u[0]],
    ]
}

/// The lines, arcs and circles drawn on a sheet, with their ids.
fn drawn_curves(sketch: &[SketchItem]) -> Vec<(u32, Curve)> {
    sketch
        .iter()
        .filter_map(|item| {
            let shape = mitcad_model_drawing::drawn_def::drawn_shape(item)?;
            Some((item.id(), Curve::of(shape)?))
        })
        .collect()
}

/// The points of a drawn curve a click picks: a line's ends, an arc's
/// centre and ends, a circle's centre.
fn pick_points(id: u32, curve: &Curve) -> Vec<(DrawnPick, P2)> {
    match *curve {
        Curve::Line(a, b) => vec![
            (DrawnPick::at(id, PickPoint::Start), a),
            (DrawnPick::at(id, PickPoint::End), b),
        ],
        Curve::Circle {
            center,
            radius,
            arc,
        } => {
            let mut out = vec![(DrawnPick::at(id, PickPoint::Center), center)];
            if let Some((start, end)) = arc {
                out.push((
                    DrawnPick::at(id, PickPoint::Start),
                    on_circle(center, radius, start),
                ));
                out.push((
                    DrawnPick::at(id, PickPoint::End),
                    on_circle(center, radius, end),
                ));
            }
            out
        }
    }
}

/// What a click at `at` picks of what is drawn on the sheet, as `want`
/// takes it: the nearest point within reach first (where points are
/// taken), else the nearest line, arc or circle within reach; a Point's
/// want takes a circle's or an arc's centre by its rim too.
fn pick_drawn(sketch: &[SketchItem], at: P2, want: Want) -> Option<(DrawnPick, DrawnShape)> {
    let curves = drawn_curves(sketch);
    let points = matches!(
        want,
        Want::Any | Want::Dimension | Want::Point | Want::Datum | Want::Snap
    );
    let lines = matches!(
        want,
        Want::Any | Want::Dimension | Want::Line | Want::Straight | Want::Edge | Want::Datum
    );
    let circles = matches!(
        want,
        Want::Any
            | Want::Dimension
            | Want::Circle
            | Want::Round
            | Want::Edge
            | Want::Datum
            | Want::Point
    );
    if points {
        let nearest = curves
            .iter()
            .flat_map(|(id, c)| pick_points(*id, c))
            .map(|(pick, p)| (dist(p, at), pick, p))
            .filter(|(d, _, _)| *d <= REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, pick, p)) = nearest {
            return Some((pick, DrawnShape::Point(p)));
        }
    }
    let nearest = curves
        .iter()
        .filter(|(_, c)| match c {
            Curve::Line(..) => lines,
            Curve::Circle { .. } => circles,
        })
        .map(|(id, c)| (c.distance(at), *id, *c))
        .filter(|(d, _, _)| *d <= REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let (_, id, curve) = nearest;
    match (want, curve) {
        // A Point's want: a circle's centre by its rim.
        (Want::Point, Curve::Circle { center, .. }) => Some((
            DrawnPick::at(id, PickPoint::Center),
            DrawnShape::Point(center),
        )),
        (_, Curve::Line(a, b)) => Some((DrawnPick::whole(id), DrawnShape::Line(a, b))),
        (
            _,
            Curve::Circle {
                center,
                radius,
                arc,
            },
        ) => Some((
            DrawnPick::whole(id),
            DrawnShape::Circle {
                center,
                radius,
                arc,
            },
        )),
    }
}

/// A point a click snaps to on what is drawn on the sheet.
#[derive(Debug, Clone)]
struct DrawnSnap {
    at: P2,
    /// `end`, `middle`, `center`, `quadrant`, `intersection` or `nearest`.
    kind: &'static str,
    /// The drawn item it is on (the first of two that cross).
    item: u32,
    /// Which of its points, when it is one of them.
    point: Option<PickPoint>,
    /// The curves it lies on, for its marks.
    curves: Vec<Curve>,
}

/// The visible edges of the sheet's views within reach of `at`, on the
/// sheet: lines, and arcs and circles where the view's map keeps them
/// round (outside its breaks).
fn view_curves_near(drawing: &Drawing, si: usize, evaluated: &Evaluated, at: P2) -> Vec<Curve> {
    let mut out = Vec::new();
    for view in drawing.sheets[si].views.iter().filter(|v| !v.hidden) {
        let Some(i) = evaluated.index_of.get(&view.id) else {
            continue;
        };
        let placed = &evaluated.views[*i];
        let b = placed.sheet_box();
        if b.is_empty()
            || at[0] < b.min[0] - REACH
            || at[0] > b.max[0] + REACH
            || at[1] < b.min[1] - REACH
            || at[1] > b.max[1] + REACH
        {
            continue;
        }
        let map = &placed.map;
        let lines = |points: &[P2], out: &mut Vec<Curve>| {
            for pair in points.windows(2) {
                let curve = Curve::Line(map.at(pair[0]), map.at(pair[1]));
                if curve.distance(at) <= REACH {
                    out.push(curve);
                }
            }
        };
        for edge in placed.projection.edges.iter().filter(|e| e.visible) {
            match &edge.curve {
                ViewCurve::Line(a, b) => lines(&[*a, *b], &mut out),
                ViewCurve::Arc {
                    center,
                    radius,
                    start,
                    end,
                } if !map.in_break(*center) => {
                    let curve = Curve::Circle {
                        center: map.at(*center),
                        radius: radius * map.scale,
                        arc: (end - start < TAU - 1e-9).then_some((*start, *end)),
                    };
                    if curve.distance(at) <= REACH {
                        out.push(curve);
                    }
                }
                ViewCurve::Arc { .. } => {}
                ViewCurve::Polyline(points) => lines(points, &mut out),
                ViewCurve::Spline(spline) => lines(&spline.points, &mut out),
            }
        }
    }
    out
}

/// The point a click at `at` snaps to on what is drawn on the sheet: the
/// nearest end or corner, line's middle, centre, quadrant or crossing
/// (of two drawn curves, or of a drawn curve and a view's visible edge
/// near it) within reach, else the nearest point on a drawn curve within
/// reach. None where nothing drawn is that near.
fn snap_drawn(sketch: &[SketchItem], view_curves: &[Curve], at: P2) -> Option<DrawnSnap> {
    let all = drawn_curves(sketch);
    // The curves near the click: their crossings and nearest points. Every
    // curve's points (a circle's centre lies off its rim).
    let near: Vec<(u32, Curve)> = all
        .iter()
        .filter(|(_, c)| c.distance(at) <= REACH)
        .copied()
        .collect();
    let mut points: Vec<DrawnSnap> = Vec::new();
    for (id, curve) in &all {
        let mut add = |p: P2, kind: &'static str, point: Option<PickPoint>| {
            points.push(DrawnSnap {
                at: p,
                kind,
                item: *id,
                point,
                curves: vec![*curve],
            });
        };
        match *curve {
            Curve::Line(a, b) => {
                add(a, "end", Some(PickPoint::Start));
                add(b, "end", Some(PickPoint::End));
                add(
                    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                    "middle",
                    Some(PickPoint::Center),
                );
            }
            Curve::Circle {
                center,
                radius,
                arc,
            } => {
                add(center, "center", Some(PickPoint::Center));
                if let Some((start, end)) = arc {
                    add(
                        on_circle(center, radius, start),
                        "end",
                        Some(PickPoint::Start),
                    );
                    add(on_circle(center, radius, end), "end", Some(PickPoint::End));
                }
                for k in 0..4 {
                    let angle = f64::from(k) * TAU / 4.0;
                    if in_sweep(angle, arc) {
                        add(on_circle(center, radius, angle), "quadrant", None);
                    }
                }
            }
        }
    }
    // Where two drawn curves cross, and where a drawn curve crosses a
    // view's visible edge.
    for (k, (id, curve)) in near.iter().enumerate() {
        for (_, other) in &near[k + 1..] {
            for p in curve.crossings(other) {
                points.push(DrawnSnap {
                    at: p,
                    kind: "intersection",
                    item: *id,
                    point: None,
                    curves: vec![*curve, *other],
                });
            }
        }
        for edge in view_curves {
            for p in curve.crossings(edge) {
                points.push(DrawnSnap {
                    at: p,
                    kind: "intersection",
                    item: *id,
                    point: None,
                    curves: vec![*curve, *edge],
                });
            }
        }
    }
    let best = points
        .into_iter()
        .filter(|s| dist(s.at, at) <= REACH)
        .min_by(|a, b| dist(a.at, at).total_cmp(&dist(b.at, at)));
    if best.is_some() {
        return best;
    }
    // Else the nearest point on a drawn curve.
    let (id, curve) = near
        .iter()
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))?;
    Some(DrawnSnap {
        at: curve.nearest(at),
        kind: "nearest",
        item: *id,
        point: None,
        curves: vec![*curve],
    })
}

// --- drawing_pick on the sheet ------------------------------------------------

/// What a drawn item is, for the words of a pick on it: `line`, `arc` or
/// `circle` (a rectangle's side is a line).
fn item_kind(sketch: &[SketchItem], id: u32) -> &'static str {
    match sketch
        .iter()
        .find(|k| k.id() == id)
        .and_then(mitcad_model_drawing::drawn_def::drawn_shape)
    {
        Some(DrawnShape::Circle { arc: Some(_), .. }) => "arc",
        Some(DrawnShape::Circle { arc: None, .. }) => "circle",
        _ => "line",
    }
}

/// The marks of a drawn pick (`items` of the answer): a point and the
/// line, arc or circle it is on drawn narrower, or the line, arc or circle
/// picked whole (with a circle's or an arc's centre).
fn marks_of(shape: DrawnShape, on: Option<Curve>) -> Vec<Value> {
    let mut items = Vec::new();
    if let Some(curve) = on {
        items.push(json!({"outline": curve.outline()}));
    }
    match shape {
        DrawnShape::Point(p) => items.push(json!({"point": p})),
        DrawnShape::Line(a, b) => items.push(json!({"line": [a, b], "pen": "thin"})),
        DrawnShape::Circle {
            center,
            radius,
            arc,
        } => {
            items.push(match arc {
                Some((start, end)) => json!({"arc": {"center": center, "radius": radius,
                    "start": start, "end": end}, "pen": "thin"}),
                None => json!({"circle": {"center": center, "radius": radius}, "pen": "thin"}),
            });
            items.push(json!({"point": center}));
        }
    }
    items
}

/// The `drawing_pick` answer on what is drawn on the sheet (`"view": 0`,
/// mitcad#5553): the point a click snaps to (`"want": "snap"`), or what
/// it picks for an annotation of the type or want asked; `"pick": null`
/// where nothing drawn is in reach. The items `except` are left out.
pub(super) fn drawn_pick_json(
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    at: P2,
    (kind, want): (Option<AnnotationType>, Option<Want>),
    except: &[u32],
) -> Value {
    let all_items = drawing.sheet_sketch(si);
    let all = &all_items;
    let kept: Vec<SketchItem>;
    let sketch: &[SketchItem] = if except.is_empty() {
        all
    } else {
        kept = all
            .iter()
            .filter(|k| !except.contains(&k.id()))
            .cloned()
            .collect();
        &kept
    };
    let want = want
        .or_else(|| kind.map(AnnotationType::wants))
        .unwrap_or(Want::Dimension);
    if want == Want::Snap {
        let views = view_curves_near(drawing, si, evaluated, at);
        let Some(snap) = snap_drawn(sketch, &views, at) else {
            return json!({"view": 0, "pick": null});
        };
        let pick = match snap.point {
            Some(point) => json!(DrawnPick::at(snap.item, point)),
            None => json!(DrawnPick::whole(snap.item)),
        };
        let mut items: Vec<Value> = snap
            .curves
            .iter()
            .map(|c| json!({"outline": c.outline()}))
            .collect();
        items.push(json!({"point": snap.at}));
        return json!({
            "view": 0,
            "pick": pick,
            "seen": "point",
            "at": snap.at,
            "items": items,
            "drawn": snap.kind,
            "drawn_item": item_kind(sketch, snap.item),
        });
    }
    let Some((pick, shape)) = pick_drawn(sketch, at, want) else {
        return json!({"view": 0, "pick": null});
    };
    let whole = DrawnPick::whole(pick.item).resolve(sketch).ok();
    let on = match shape {
        DrawnShape::Point(_) => whole.and_then(Curve::of),
        _ => None,
    };
    let (seen, drawn) = match shape {
        DrawnShape::Point(_) => (
            "point",
            match (pick.point, whole) {
                (Some(PickPoint::Center), Some(DrawnShape::Line(..))) => "middle",
                (Some(PickPoint::Center), _) => "center",
                _ => "end",
            },
        ),
        DrawnShape::Line(..) => ("line", "line"),
        DrawnShape::Circle { arc: Some(_), .. } => ("circle", "arc"),
        DrawnShape::Circle { arc: None, .. } => ("circle", "circle"),
    };
    let point = match shape {
        DrawnShape::Point(p) => p,
        DrawnShape::Line(a, b) => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        DrawnShape::Circle { center, .. } => center,
    };
    let mut answer = json!({
        "view": 0,
        "pick": pick,
        "seen": seen,
        "at": point,
        "items": marks_of(shape, on),
        "drawn": drawn,
        "drawn_item": item_kind(sketch, pick.item),
    });
    // The Dimension tool's Auto: whether this pick makes one alone.
    if kind.is_none() && want == Want::Dimension {
        match chosen(
            sketch,
            Asked::Dimension,
            vec![pick],
            vec![shape],
            (None, None),
        ) {
            Ok(_) => answer["alone"] = json!(true),
            Err(why) => {
                answer["alone"] = json!(false);
                answer["next"] = json!(why);
            }
        }
    }
    answer
}

// --- What a command's picks make -----------------------------------------------

/// An annotation's type, picks, what they are and its direction, as its
/// picks choose them.
struct ChosenDrawn {
    kind: AnnotationType,
    picks: Vec<DrawnPick>,
    shapes: Vec<DrawnShape>,
    along: Option<Along>,
}

fn point_of(shape: DrawnShape) -> P2 {
    seen_of(shape).point()
}

/// The type and picks a command's drawn picks make: an Auto dimension's
/// as they choose it (a line alone its length, an arc its radius, a circle
/// its diameter, two lines that cross an angle, else a linear dimension
/// between their points), a type's as it takes them (a linear one's line
/// alone its ends; a radius's, a diameter's or a center mark's centre its
/// circle). Refused in words where they make none.
fn chosen(
    sketch: &[SketchItem],
    asked: Asked,
    picks: Vec<DrawnPick>,
    shapes: Vec<DrawnShape>,
    (at, along): (Option<P2>, Option<Along>),
) -> Result<ChosenDrawn, String> {
    // The same pick twice is one pick.
    let mut kept: Vec<(DrawnPick, DrawnShape)> = Vec::new();
    for (pick, shape) in picks.into_iter().zip(shapes) {
        if !kept.iter().any(|(p, _)| *p == pick) {
            kept.push((pick, shape));
        }
    }
    let ends = |pick: DrawnPick, a: P2, b: P2| {
        (
            vec![
                DrawnPick::at(pick.item, PickPoint::Start),
                DrawnPick::at(pick.item, PickPoint::End),
            ],
            vec![DrawnShape::Point(a), DrawnShape::Point(b)],
        )
    };
    let linear = |picks: Vec<DrawnPick>, shapes: Vec<DrawnShape>| -> Result<ChosenDrawn, String> {
        let (a, b) = (point_of(shapes[0]), point_of(shapes[1]));
        if dist(a, b) < 1e-9 {
            return Err("the picks lie on one point: nothing to measure between them".to_owned());
        }
        Ok(ChosenDrawn {
            kind: AnnotationType::Linear,
            picks,
            shapes,
            along: Some(along.unwrap_or_else(|| annotate::placed_along(a, b, at))),
        })
    };
    let alone = |kind: AnnotationType, pick: DrawnPick, shape: DrawnShape| ChosenDrawn {
        kind,
        picks: vec![pick],
        shapes: vec![shape],
        along: None,
    };
    // A circle's or an arc's centre as the circle (a radius, a diameter, a
    // center mark, a centerline's circle).
    let round = |pick: DrawnPick, shape: DrawnShape| -> Option<(DrawnPick, DrawnShape)> {
        match shape {
            DrawnShape::Circle { .. } => Some((pick, shape)),
            DrawnShape::Point(_) if pick.point == Some(PickPoint::Center) => {
                let whole = DrawnPick::whole(pick.item);
                match whole.resolve(sketch) {
                    Ok(circle @ DrawnShape::Circle { .. }) => Some((whole, circle)),
                    _ => None,
                }
            }
            _ => None,
        }
    };
    let lines_cross = |a: DrawnShape, b: DrawnShape| match (a, b) {
        (DrawnShape::Line(a1, b1), DrawnShape::Line(a2, b2)) => {
            let d1 = sub(b1, a1);
            let d2 = sub(b2, a2);
            let cross = d1[0] * d2[1] - d1[1] * d2[0];
            cross.abs() > 1e-6 * d1[0].hypot(d1[1]) * d2[0].hypot(d2[1])
        }
        _ => false,
    };
    match asked {
        Asked::Dimension => match kept.as_slice() {
            [(pick, DrawnShape::Line(a, b))] => {
                let (picks, shapes) = ends(*pick, *a, *b);
                linear(picks, shapes)
            }
            [(pick, shape @ DrawnShape::Circle { arc: Some(_), .. })] => {
                Ok(alone(AnnotationType::Radius, *pick, *shape))
            }
            [(pick, shape @ DrawnShape::Circle { arc: None, .. })] => {
                Ok(alone(AnnotationType::Diameter, *pick, *shape))
            }
            [(_, DrawnShape::Point(_))] => Err(
                "a point alone measures nothing: pick a second line, circle or point".to_owned(),
            ),
            [(p1, s1), (p2, s2)] if lines_cross(*s1, *s2) => Ok(ChosenDrawn {
                kind: AnnotationType::Angle,
                picks: vec![*p1, *p2],
                shapes: vec![*s1, *s2],
                along: None,
            }),
            [(p1, s1), (p2, s2)] => linear(vec![*p1, *p2], vec![*s1, *s2]),
            [] => Err("a dimension takes one pick or two".to_owned()),
            _ => Err(
                "a dimension of what is drawn on the sheet takes one pick (a line, an arc or a \
                 circle) or two"
                    .to_owned(),
            ),
        },
        Asked::Type(AnnotationType::Linear) => match kept.as_slice() {
            [(pick, DrawnShape::Line(a, b))] => {
                let (picks, shapes) = ends(*pick, *a, *b);
                linear(picks, shapes)
            }
            [(p1, s1), (p2, s2)] => linear(vec![*p1, *p2], vec![*s1, *s2]),
            _ => Err("a linear dimension takes two picks, or one line for its length".to_owned()),
        },
        Asked::Type(AnnotationType::Angle) => match kept.as_slice() {
            [(p1, s1), (p2, s2)] if lines_cross(*s1, *s2) => Ok(ChosenDrawn {
                kind: AnnotationType::Angle,
                picks: vec![*p1, *p2],
                shapes: vec![*s1, *s2],
                along: None,
            }),
            _ => Err("an angle is between two straight lines that are not parallel".to_owned()),
        },
        Asked::Type(
            kind @ (AnnotationType::Radius | AnnotationType::Diameter | AnnotationType::CenterMark),
        ) => match kept.as_slice() {
            [(pick, shape)] => round(*pick, *shape)
                .map(|(pick, shape)| alone(kind, pick, shape))
                .ok_or_else(|| "pick a circle or an arc drawn on the sheet".to_owned()),
            _ => Err("pick one circle or arc drawn on the sheet".to_owned()),
        },
        Asked::Type(AnnotationType::Centerline) => match kept.as_slice() {
            [
                (p1, s1 @ DrawnShape::Line(..)),
                (p2, s2 @ DrawnShape::Line(..)),
            ] if !lines_cross(*s1, *s2) => Ok(ChosenDrawn {
                kind: AnnotationType::Centerline,
                picks: vec![*p1, *p2],
                shapes: vec![*s1, *s2],
                along: None,
            }),
            [(p1, s1), (p2, s2)] => match (round(*p1, *s1), round(*p2, *s2)) {
                (Some((p1, s1)), Some((p2, s2))) => Ok(ChosenDrawn {
                    kind: AnnotationType::Centerline,
                    picks: vec![p1, p2],
                    shapes: vec![s1, s2],
                    along: None,
                }),
                _ => Err(
                    "a centerline runs through the centers of two circles or between two \
                     parallel lines"
                        .to_owned(),
                ),
            },
            _ => Err(
                "a centerline runs through the centers of two circles or between two parallel \
                 lines"
                    .to_owned(),
            ),
        },
        // A note's or a balloon's arrow (mitcad#5682): on one point, line,
        // arc or circle, whatever it is.
        Asked::Type(kind @ (AnnotationType::Note | AnnotationType::Balloon)) => {
            match kept.as_slice() {
                [(pick, shape)] => Ok(alone(kind, *pick, *shape)),
                _ => Err(format!(
                    "a {}'s arrow points at one line, circle or point drawn on the sheet",
                    noun(kind)
                )),
            }
        }
        Asked::Type(kind) => Err(format!(
            "a {} is of the model's edges: what is drawn on the sheet takes a dimension, a \
             center mark, a centerline, a note or a balloon",
            noun(kind)
        )),
    }
}

/// The drawn picks a command gives: each as given, or what is drawn
/// nearest its sheet point.
fn picks_of(
    sketch: &[SketchItem],
    inputs: &[PickInput],
    want: Want,
) -> Result<(Vec<DrawnPick>, Vec<DrawnShape>), ApiError> {
    let mut picks = Vec::with_capacity(inputs.len());
    let mut shapes = Vec::with_capacity(inputs.len());
    for input in inputs {
        let (pick, shape) = match input {
            PickInput::Drawn(pick) => {
                pick.check().map_err(ApiError)?;
                (*pick, pick.resolve(sketch).map_err(ApiError)?)
            }
            PickInput::Point(at) => {
                pick_drawn(sketch, *at, want).ok_or_else(|| ApiError(NOTHING_DRAWN.to_owned()))?
            }
            PickInput::Pick(_) => return Err(ApiError(NOT_ON_SHEET.to_owned())),
        };
        picks.push(pick);
        shapes.push(shape);
    }
    Ok((picks, shapes))
}

/// The box a dimension of these picks is placed beyond when no place is
/// given: the drawn items picked, a rectangle's side with its whole
/// rectangle.
fn picked_box(sketch: &[SketchItem], picks: &[DrawnPick]) -> Bounds {
    let rectangles: Vec<u32> = sketch
        .iter()
        .filter(|k| picks.iter().any(|p| p.item == k.id()))
        .filter_map(SketchItem::rectangle)
        .collect();
    let mut b = Bounds::empty();
    for item in sketch {
        let picked = picks.iter().any(|p| p.item == item.id())
            || item.rectangle().is_some_and(|r| rectangles.contains(&r));
        if !picked {
            continue;
        }
        let Some(curve) = mitcad_model_drawing::drawn_def::drawn_shape(item).and_then(Curve::of)
        else {
            continue;
        };
        for p in curve.outline() {
            b.add(p);
        }
    }
    b
}

/// A frame on the sheet at 1:1 for letters `text` high.
fn sheet_frame<'a>(
    map: &'a ViewMap,
    defaults: &DrawingDefaults,
    text: f64,
    around: Bounds,
) -> Frame<'a> {
    Frame {
        map,
        view_box: around,
        text,
        standard: defaults.standard,
        separator: defaults.decimal_separator,
        extension_gap: defaults.extension_gap(),
        marks: &[],
    }
}

fn identity() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0])
}

/// The annotation a new one's command makes on sheet `si` (not yet placed)
/// and what its picks are.
fn new_annotation(
    drawing: &Drawing,
    si: usize,
    c: &AddAnnotationCommand,
    id: u32,
) -> Result<(DrawnAnnotation, Vec<Seen>), ApiError> {
    let asked = Asked::of(&c.kind)
        .ok_or_else(|| ApiError(format!("unknown annotation type {}", c.kind)))?;
    let sketch = &drawing.sheet_sketch(si);
    let (picks, shapes) = picks_of(sketch, &c.picks, asked.wants())?;
    let chosen = chosen(sketch, asked, picks, shapes, (c.at, c.along)).map_err(ApiError)?;
    let kind = chosen.kind;
    let mut annotation = ViewAnnotation::new(id, kind, Vec::new());
    annotation.along = chosen.along;
    annotation.height = c.height;
    annotation.format = c
        .format
        .clone()
        .unwrap_or_else(|| default_format(kind, &[]));
    annotation.tolerance = c.tolerance.clone();
    // Its color, or the drawing's New Dimension Color (mitcad#6704).
    annotation.color = c.color_of(kind, &drawing.defaults);
    if (c.reverse_a.is_some() || c.reverse_b.is_some()) && kind != AnnotationType::Angle {
        return Err(ApiError(SECTOR_OF_ANGLE.to_owned()));
    }
    annotation.reverse_a = c.reverse_a.unwrap_or(false);
    annotation.reverse_b = c.reverse_b.unwrap_or(false);
    // An outline around its value (mitcad#7749); its check refuses one on
    // what is no dimension.
    annotation.inspection_outline = c.inspection_outline;
    // A note's text and style, a balloon's number (mitcad#5682); the
    // balloon's next number when none is given is the command's to set.
    if drawn_leader(kind) {
        annotation.text = c.text.clone();
        annotation.style = c.style.unwrap_or_default();
    }
    let seen: Vec<Seen> = chosen.shapes.iter().map(|s| seen_of(*s)).collect();
    Ok((
        DrawnAnnotation {
            drawn: chosen.picks,
            annotation,
        },
        seen,
    ))
}

/// Why an `add_drawing_annotation` of what is drawn on the sheet gives a
/// field it does not take, if it does.
fn refused_add(c: &AddAnnotationCommand) -> Option<String> {
    let kind = Asked::of(&c.kind).map_or(AnnotationType::Linear, Asked::kind);
    if c.series.is_some() {
        return Some("a baseline or chain is of a view's edges".to_owned());
    }
    if c.table.is_some() || c.balloons {
        return Some(format!("a {} has no table settings", noun(kind)));
    }
    if !c.points.is_empty() || c.has_pen() {
        return Some(format!(
            "a {} is drawn from its picks: it takes no points or pen",
            noun(kind)
        ));
    }
    if c.has_drawn_fields() {
        return Some(
            "only a line or an arc drawn in a view takes references, and only a hatch an angle \
             and a spacing"
                .to_owned(),
        );
    }
    // A note's or a balloon's text (mitcad#5682).
    if drawn_leader(kind) {
        if c.letter.is_some()
            || c.frame.is_some()
            || c.finish.is_some()
            || c.weld.is_some()
            || c.terminator.is_some()
            || c.edge_break.is_some()
            || c.tolerance.is_some()
            || (c.style.is_some() && kind == AnnotationType::Balloon)
        {
            return Some(format!(
                "a {} of what is drawn on the sheet has its text, a height and a place only",
                noun(kind)
            ));
        }
        return leader_text_refused(kind, c.text.as_deref());
    }
    if c.text.is_some()
        || c.letter.is_some()
        || c.frame.is_some()
        || c.finish.is_some()
        || c.weld.is_some()
        || c.terminator.is_some()
        || c.edge_break.is_some()
    {
        return Some(format!(
            "a {} of what is drawn on the sheet has a value's format, a tolerance and a \
             height only",
            noun(kind)
        ));
    }
    if c.reference.is_some() || c.along.is_some_and(Along::by_edge) {
        return Some(
            "a dimension of what is drawn on the sheet measures along the sheet's x or y or \
             aligned"
                .to_owned(),
        );
    }
    None
}

/// Why a note's or a balloon's text on what is drawn on the sheet is
/// refused, if it is (mitcad#5682): a note needs its words; a balloon's
/// number, when given, is not blank.
fn leader_text_refused(kind: AnnotationType, text: Option<&str>) -> Option<String> {
    let blank = text.is_some_and(|t| t.trim().is_empty());
    match kind {
        AnnotationType::Note if text.is_none() || blank => Some("a note needs its text".to_owned()),
        AnnotationType::Balloon if blank => Some(
            "a balloon's number is not blank: give it one, or none for the sheet's next".to_owned(),
        ),
        _ => None,
    }
}

/// The number a balloon on what is drawn on sheet `si` takes when none is
/// given (mitcad#5682): one more than the highest the sheet shows, its
/// parts lists' rows and its other balloons on what is drawn.
fn next_balloon_number<K: Kernel>(doc: &Document<K>, drawing: &Drawing, si: usize) -> u32 {
    let sheet = &drawing.sheets[si];
    let mut highest = sheet
        .drawn_annotations
        .iter()
        .filter(|a| a.annotation.kind == AnnotationType::Balloon)
        .filter_map(|a| a.annotation.text.as_deref()?.trim().parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let lists: Vec<(u32, &ViewAnnotation)> = sheet
        .views
        .iter()
        .flat_map(|v| {
            v.annotations
                .iter()
                .filter(|a| a.kind == AnnotationType::PartsList)
                .map(move |a| (v.id, a))
        })
        .collect();
    if !lists.is_empty() {
        let evaluated = doc.evaluate_views(drawing, si);
        for (view_id, list) in lists {
            let rows = doc
                .view_at(drawing, si, &evaluated, view_id)
                .and_then(|view| doc.parts_list_of(list, view_id, &view));
            if let Ok(rows) = rows {
                let last = rows.items.iter().map(|(_, _, n)| *n).max().unwrap_or(0);
                highest = highest.max(last);
            }
        }
    }
    highest + 1
}

/// Its value's words, for a grid text's place.
fn value_words(
    annotation: &ViewAnnotation,
    seen: &[Seen],
    units: Option<WordUnits>,
    defaults: &DrawingDefaults,
) -> Option<annotate::ValueText> {
    let value = annotate::measure(annotation, seen).ok()??;
    Some(dimension_words(annotation, value, units?, defaults, None).0)
}

/// Placed through `at` (on the sheet's grid with `grid`): its sector
/// (an angle's, unless its rays' ways are given) and its line and text.
fn place(
    annotation: &mut ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    at: P2,
    keep_sector: bool,
) {
    if !keep_sector {
        annotate::place_sector(annotation, seen, frame, at);
    }
    annotate::placed_at(annotation, seen, frame, at);
}

/// `add_drawing_annotation` of what is drawn on the sheet `c.sheet`
/// (mitcad#5553): one annotation, one undo step.
pub(super) fn add_drawn_annotation<K: Kernel>(
    doc: &mut Document<K>,
    old: Drawing,
    c: &AddAnnotationCommand,
    id: u32,
) -> Result<Value, ApiError> {
    let si = c.sheet;
    if si >= old.sheets.len() {
        return Err(ApiError(format!("{} has no sheet {si}", old.name)));
    }
    if let Some(why) = refused_add(c) {
        return Err(ApiError(why));
    }
    let (mut drawn, seen) = new_annotation(&old, si, c, id)?;
    // A balloon given no number: the sheet's next (mitcad#5682).
    if drawn.annotation.kind == AnnotationType::Balloon && drawn.annotation.text.is_none() {
        drawn.annotation.text = Some(next_balloon_number(doc, &old, si).to_string());
    }
    let sketch = &old.sheet_sketch(si);
    let map = identity();
    let around = picked_box(sketch, &drawn.drawn);
    let frame = sheet_frame(&map, &old.defaults, DIMENSION_TEXT, around);
    let lettered = sheet_frame(
        &map,
        &old.defaults,
        old.defaults.text(drawn.annotation.height),
        around,
    );
    let kind = drawn.annotation.kind;
    // Snap to Grid (mitcad#4276): a linear dimension's line and text on
    // the sheet's grid.
    let grid = c
        .on_grid
        .then(|| old.defaults.snapping_grid())
        .flatten()
        .filter(|_| kind == AnnotationType::Linear);
    // Its text kept in the middle, its line's middle on the grid
    // (mitcad#7441).
    let centers = old.defaults.center_dimension_text;
    if let Some(at) = c.at {
        let at = match grid {
            Some(step) if centers => {
                grid::place_centered(&drawn.annotation, &seen, &frame, at, [0.0, 0.0], step)
            }
            Some(step) => grid::on_grid(at, [0.0, 0.0], step),
            None => at,
        };
        let keep = c.reverse_a.is_some() || c.reverse_b.is_some();
        place(&mut drawn.annotation, &seen, &frame, at, keep);
    }
    annotate::measure(&drawn.annotation, &seen).map_err(ApiError)?;
    if let Some(step) = grid.filter(|_| !centers) {
        let units = sheet_word_units(doc, &old, si);
        let words = value_words(&drawn.annotation, &seen, units, &old.defaults);
        grid::linear_text(
            &mut drawn.annotation,
            &seen,
            &lettered,
            words.as_ref(),
            [0.0, 0.0],
            step,
        );
    }
    // Drawn from its picks: refused where they cannot draw it.
    let shown = drawn.annotation.with_drawing_defaults(&old.defaults);
    annotate::lay_out(&shown, &seen, &lettered, None, &[]).map_err(ApiError)?;
    drawn.check().map_err(ApiError)?;
    let mut changed = old.clone();
    changed.sheets[si].drawn_annotations.push(drawn);
    doc.set_drawing(
        old.uid,
        format!("Add {} {id} to {}", noun(kind), old.name),
        changed,
    )?;
    Ok(json!({"drawing": old.uid, "annotation": id, "annotations": [id], "balloons": []}))
}

/// Why an `edit_drawing_annotation` of an annotation of what is drawn on
/// the sheet gives a field it does not take, if it does.
fn refused_edit(
    c: &EditAnnotationCommand,
    kind: AnnotationType,
    takes_reach: bool,
) -> Option<String> {
    if c.kind.is_some() || c.view.is_some() {
        return Some(
            "an annotation of what is drawn on the sheet is re-attached to other lines or \
             circles drawn there: give its picks alone"
                .to_owned(),
        );
    }
    if c.points.is_some()
        || c.pen.is_some()
        || c.width.is_some()
        || (c.pattern.is_some() && !takes_reach)
    {
        return Some(format!(
            "a {} is drawn from its picks: it has no points or pen",
            noun(kind)
        ));
    }
    if c.reach.is_some() && !takes_reach {
        return Some("only a center mark or a centerline has ends of its own".to_owned());
    }
    if c.hidden.is_some() {
        return Some("only an annotation on a view is hidden or shown again".to_owned());
    }
    if c.has_drawn_fields() || c.rectangle.is_some() {
        return Some(
            "only a line or an arc drawn in a view takes references, and only a hatch an angle \
             and a spacing"
                .to_owned(),
        );
    }
    // A note's or a balloon's text, a note's style and the arrow's slide
    // along what it points at (mitcad#5682).
    if drawn_leader(kind) {
        if c.letter.is_some()
            || c.frame.is_some()
            || c.finish.is_some()
            || c.weld.is_some()
            || c.table.is_some()
            || c.terminator.is_some()
            || c.edge_break.is_some()
            || c.add_missing_balloons
            || c.tolerance.is_some()
            || c.format.is_some()
            || c.arrows.is_some()
            || c.sets_sector()
            || c.along.is_some()
            || c.reference.is_some()
            || (c.style.is_some() && kind == AnnotationType::Balloon)
        {
            return Some(format!(
                "a {} of what is drawn on the sheet has its text, a height, a place and its \
                 arrow's place only",
                noun(kind)
            ));
        }
        // Text left out keeps the one it has.
        return leader_text_refused(kind, c.text.as_deref()).filter(|_| c.text.is_some());
    }
    if c.slide.is_some()
        || c.text.is_some()
        || c.letter.is_some()
        || c.frame.is_some()
        || c.finish.is_some()
        || c.weld.is_some()
        || c.table.is_some()
        || c.terminator.is_some()
        || c.edge_break.is_some()
        || c.add_missing_balloons
    {
        return Some(format!(
            "a {} of what is drawn on the sheet has a value's format, a tolerance, a height, \
             a color and a place only",
            noun(kind)
        ));
    }
    if c.reference.is_some() || c.along.is_some_and(Along::by_edge) {
        return Some(
            "a dimension of what is drawn on the sheet measures along the sheet's x or y or \
             aligned"
                .to_owned(),
        );
    }
    None
}

/// `edit_drawing_annotation` of an annotation of what is drawn on the
/// sheet `si` (mitcad#5553): its picks, direction, words, color, arrows,
/// sector, ends and place; one undo step.
pub(super) fn edit_drawn_annotation<K: Kernel>(
    doc: &mut Document<K>,
    old: Drawing,
    c: &EditAnnotationCommand,
    si: usize,
) -> Result<Value, ApiError> {
    let id = c.annotation;
    let mut changed = old.clone();
    let sketch = old.sheet_sketch(si);
    let words_units = sheet_word_units(doc, &old, si);
    let entry = changed.sheets[si]
        .drawn_annotations
        .iter_mut()
        .find(|a| a.id() == id)
        .ok_or_else(|| ApiError(format!("{} has no annotation {id}", old.name)))?;
    let kind = entry.annotation.kind;
    if let Some(why) = refused_edit(c, kind, entry.annotation.takes_reach()) {
        return Err(ApiError(why));
    }
    if c.center_text && kind != AnnotationType::Linear {
        return Err(ApiError(CENTER_TEXT_OF_LINEAR.to_owned()));
    }
    // The sheet's grid while Center Dimension Text keeps its text in the
    // middle (mitcad#7441).
    let centering = old
        .defaults
        .centering_grid()
        .filter(|_| kind == AnnotationType::Linear);
    let on_grid = centering.filter(|_| c.on_grid);
    let origin = [0.0, 0.0];
    let only_moved = c.picks.is_none()
        && c.along.is_none()
        && c.format.is_none()
        && c.tolerance.is_none()
        && c.line_offset.is_none()
        && c.text_offset.is_none()
        && c.height.is_none()
        && !c.sets_color()
        && c.arrows.is_none()
        && c.reach.is_none()
        && c.pattern.is_none()
        && c.text.is_none()
        && c.style.is_none()
        && !c.sets_sector()
        && c.inspection_outline.is_none()
        && !c.sets_note_box()
        && !c.center_text;
    // Re-attached to other drawn picks: of the same kind.
    if let Some(inputs) = &c.picks {
        // A leader's arrow on its new pick's point nearest its text
        // (mitcad#5682), not where it slid to on the old one.
        if drawn_leader(kind) {
            entry.annotation.at = None;
            entry.annotation.tip_along = None;
        }
        let (picks, shapes) = picks_of(&sketch, inputs, kind.wants())?;
        let made = chosen(
            &sketch,
            Asked::Type(kind),
            picks,
            shapes,
            (c.at, entry.annotation.along),
        )
        .map_err(ApiError)?;
        entry.drawn = made.picks;
        if made.along.is_some() {
            entry.annotation.along = made.along;
        }
    }
    let annotation = &mut entry.annotation;
    if let Some(color) = c.color {
        annotation.color = color;
    }
    // Its texts' color apart from its lines (mitcad#5680); the check
    // refuses one on a center mark or a centerline.
    if let Some(text_color) = c.text_color {
        annotation.text_color = text_color;
    }
    // A note's text and style, a balloon's number (mitcad#5682).
    if let Some(text) = &c.text {
        annotation.text = Some(text.clone());
    }
    if let Some(style) = c.style {
        annotation.style = style.unwrap_or_default();
    }
    c.apply_note_box(annotation);
    if let Some(along) = c.along {
        if along != annotation.along.unwrap_or(along) {
            annotation.line_offset = None;
            annotation.text_offset = None;
        }
        annotation.turn = None;
        annotation.along = Some(along);
    }
    if let Some(format) = &c.format {
        format.apply(&mut annotation.format);
    }
    if let Some(tolerance) = &c.tolerance {
        annotation.tolerance.clone_from(tolerance);
    }
    if let Some(offset) = c.line_offset {
        annotation.line_offset = match kind {
            AnnotationType::Angle => offset.map(|v| v.max(2.0)),
            _ => offset,
        };
    }
    if let Some(offset) = c.text_offset {
        annotation.text_offset = offset;
    }
    // Center Text (mitcad#7441); its line to the grid below.
    if c.center_text {
        annotation.text_offset = None;
    }
    if let Some(height) = c.height {
        annotation.height = height;
    }
    if let Some(reach) = &c.reach {
        match reach {
            Some(edit) => edit.apply(&mut annotation.reach),
            None => annotation.reach = annotate::CenterReach::default(),
        }
    }
    if let Some(pattern) = c.pattern {
        annotation.pattern = pattern;
    }
    if let Some(arrows) = c.arrows {
        if arrows.is_some() && !kind.takes_arrows() {
            return Err(ApiError(
                "only a linear, a diameter or an angle dimension has its arrows inside or \
                 outside by choice"
                    .to_owned(),
            ));
        }
        annotation.arrows = arrows;
    }
    // An outline around its value (mitcad#7749); its check refuses one on
    // what is no dimension.
    if let Some(on) = c.inspection_outline {
        annotation.inspection_outline = on;
    }
    if c.sets_sector() {
        if kind != AnnotationType::Angle {
            return Err(ApiError(SECTOR_OF_ANGLE.to_owned()));
        }
        if c.supplementary && (c.reverse_a.is_some() || c.reverse_b.is_some()) {
            return Err(ApiError(
                "the supplementary angle is flipped from the sector it measures: give it \
                 without the rays' ways"
                    .to_owned(),
            ));
        }
        if let Some(reverse) = c.reverse_a {
            annotation.reverse_a = reverse;
        }
        if let Some(reverse) = c.reverse_b {
            annotation.reverse_b = reverse;
        }
    }
    if c.at.is_some()
        || c.shift.is_some()
        || c.supplementary
        || c.picks.is_some()
        || c.slide.is_some()
        || (c.center_text && centering.is_some())
    {
        let seen: Vec<Seen> = entry
            .drawn
            .iter()
            .map(|p| p.resolve(&sketch).map(seen_of))
            .collect::<Result<_, _>>()
            .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?;
        let map = identity();
        let around = picked_box(&sketch, &entry.drawn);
        let annotation = &mut entry.annotation;
        let frame = sheet_frame(&map, &old.defaults, DIMENSION_TEXT, around);
        if let Some(at) = c.at {
            let at = match on_grid {
                Some(step) => grid::place_centered(annotation, &seen, &frame, at, origin, step),
                None => at,
            };
            annotate::placed_at(annotation, &seen, &frame, at);
        }
        if c.supplementary {
            annotate::flip_supplementary(annotation, &seen, &frame).map_err(ApiError)?;
        }
        if let Some(d) = c.shift {
            let words = matches!(
                kind,
                AnnotationType::Linear | AnnotationType::Radius | AnnotationType::Diameter
            )
            .then(|| value_words(annotation, &seen, words_units, &old.defaults))
            .flatten();
            let height = old.defaults.text(annotation.height);
            let lettered = sheet_frame(&map, &old.defaults, height, around);
            // Its text kept in the middle, its line on the grid
            // (mitcad#7441).
            let centered = on_grid.and_then(|step| {
                let words = words.as_ref();
                grid::move_centered(annotation, &seen, &lettered, words, d, origin, step)
            });
            match &words {
                _ if centered.is_some() => {}
                Some(words) => annotate::moved(annotation, &seen, &lettered, Some(words), d),
                None => annotate::moved(annotation, &seen, &frame, None, d),
            }
        }
        // Re-attached, or Center Text (mitcad#7441): from where its line is
        // now.
        if let Some(step) = centering
            && (c.center_text
                || (c.on_grid && c.picks.is_some() && c.at.is_none() && c.shift.is_none()))
        {
            grid::center_text(annotation, &seen, &frame, origin, step);
        }
        // A note's or a balloon's arrow slid along the line, arc or circle
        // it points at, its text or circle staying (mitcad#5682); a slide
        // that cannot move it changes nothing and says why, as a view's.
        if let Some(d) = c.slide {
            let on_point = matches!(seen.first(), Some(Seen::Point(_)));
            let before = annotation.clone();
            if !on_point {
                annotate::slid(annotation, &seen, &frame, d);
            }
            if *annotation == before {
                let warning = if on_point {
                    "the arrow is on a point and cannot slide"
                } else {
                    "the arrow cannot slide further along its edge"
                };
                if only_moved && c.at.is_none() && c.shift.is_none() && c.picks.is_none() {
                    return Ok(json!({"drawing": old.uid, "annotation": id, "warning": warning}));
                }
            }
        }
    }
    entry.check().map_err(ApiError)?;
    let verb = if only_moved && (c.at.is_some() || c.shift.is_some() || c.slide.is_some()) {
        "Move"
    } else {
        "Edit"
    };
    doc.set_drawing(
        old.uid,
        format!("{verb} {} {id} of {}", noun(kind), old.name),
        changed,
    )?;
    Ok(json!({"drawing": old.uid, "annotation": id}))
}

// --- On the sheet -------------------------------------------------------------

/// A sheet's annotations of what is drawn on it, laid out from the items
/// as they are drawn now: their groups and their entries for the
/// `drawing` query (`"view": null`, their `drawn` picks), a broken one
/// (an item it picks gone) listed with why at the sheet's lower left, a
/// warning.
pub(super) fn lay_out_drawn(
    drawing: &Drawing,
    si: usize,
    units: WordUnits,
    groups: &mut Vec<Group>,
    entries: &mut Vec<Value>,
    warnings: &mut Vec<String>,
) {
    let sheet = &drawing.sheets[si];
    // What is drawn on the sheet, from its paper space (mitcad#4734).
    let paper = drawing.sheet_sketch(si);
    let defaults = &drawing.defaults;
    let map = identity();
    // Those inspection balloons number (mitcad#6963).
    let inspected = super::inspection::inspected(drawing, si);
    let mut broken_at = [5.0, 20.0];
    for drawn in &sheet.drawn_annotations {
        let annotation = &drawn.annotation;
        let mut entry = serde_json::to_value(annotation).unwrap_or(Value::Null);
        entry["view"] = Value::Null;
        entry["drawn"] = json!(drawn.drawn);
        entry["hidden"] = json!(false);
        entry["shown"] = json!(true);
        super::color_rows(&mut entry, Some(annotation.kind));
        let laid = drawn
            .shapes(&paper)
            .map(|shapes| shapes.into_iter().map(seen_of).collect::<Vec<Seen>>())
            .and_then(|seen| {
                let around = picked_box(&paper, &drawn.drawn);
                let frame = sheet_frame(&map, defaults, defaults.text(annotation.height), around);
                let value = annotate::measure(annotation, &seen)?;
                // A balloon's number is its own (mitcad#5682).
                let number = (annotation.kind == AnnotationType::Balloon)
                    .then_some(annotation.text.as_deref())
                    .flatten();
                written_in(
                    annotation,
                    &frame,
                    &seen,
                    value,
                    number,
                    units,
                    &[],
                    defaults,
                    None,
                )
            });
        match laid {
            Ok((laid, value, text, warning)) => {
                entry["broken"] = json!(false);
                if inspected.contains(&annotation.id) {
                    super::inspection::write_entry(
                        &mut entry,
                        annotation,
                        value,
                        &text,
                        units,
                        defaults,
                        None,
                        &[],
                    );
                }
                if let Some(value) = value {
                    entry["value"] = json!(value);
                    entry["measured"] =
                        json!(measured_text(annotation, value, units, defaults, None));
                }
                entry["label"] = json!(text);
                if let Some(warning) = warning {
                    entry["warning"] = json!(warning);
                    add_annotation_notice(&mut entry, &annotation.id, &warning);
                }
                entry["box"] = bounds_json(&laid.bounds);
                if let Some(text_box) = &laid.text_box {
                    entry["text_box"] = bounds_json(text_box);
                }
                groups.push(laid.group);
            }
            Err(error) => {
                entry["broken"] = json!(true);
                entry["error"] = json!(error);
                add_annotation_notice(&mut entry, &annotation.id, &error);
                let at = broken_at;
                entry["box"] = json!([[at[0], at[1] - 6.0], [at[0] + 14.0, at[1]]]);
                broken_at = [at[0], at[1] + 8.0];
                warnings.push(format!(
                    "annotation {} on the sheet: {error}",
                    annotation.id
                ));
            }
        }
        entries.push(entry);
    }
}

// --- drawing_snap -------------------------------------------------------------

/// `drawing_snap` of a new annotation of what is drawn on the sheet: its
/// placing click as given, or on the sheet's grid while Snap to Grid is
/// on and the click is not free; with what it makes there for the preview
/// (its type, a linear one's ends and direction, an angle's corner and
/// rays) and its value's words. Off the grid, unless free, it snaps to
/// the spacing of the dimension placed before it (mitcad#5682), as a
/// view's dimension's click does.
pub(crate) fn snap_new_drawn<K: Kernel>(
    doc: &Document<K>,
    c: &AddAnnotationCommand,
    at: P2,
    grid: Option<f64>,
    free: bool,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&c.drawing)?;
    let si = c.sheet;
    if si >= drawing.sheets.len() {
        return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
    }
    let (mut drawn, seen) = new_annotation(drawing, si, c, drawing.next_annotation_id())?;
    let sketch = &drawing.sheet_sketch(si);
    let map = identity();
    let around = picked_box(sketch, &drawn.drawn);
    let frame = sheet_frame(&map, &drawing.defaults, DIMENSION_TEXT, around);
    let mut from = None;
    // Its text kept in the middle (mitcad#7441).
    let centers =
        drawing.defaults.center_dimension_text && drawn.annotation.kind == AnnotationType::Linear;
    let (to, snap) = match grid {
        Some(step) if centers => (
            grid::place_centered(&drawn.annotation, &seen, &frame, at, [0.0, 0.0], step),
            None,
        ),
        Some(step) => (
            grid::snap_place(&drawn.annotation, &seen, &frame, at, [0.0, 0.0], step),
            None,
        ),
        None if free => (at, None),
        None => {
            let snap = spacing::snap_place(&drawn.annotation, &seen, &frame, at, |family| {
                let (step, other) = spacing_before(doc, drawing, family, None)?;
                from = Some(other);
                Some(step)
            });
            (snap.map_or(at, |s| s.to), snap)
        }
    };
    let keep = c.reverse_a.is_some() || c.reverse_b.is_some();
    place(&mut drawn.annotation, &seen, &frame, to, keep);
    let units = sheet_word_units(doc, drawing, si);
    let lettered = sheet_frame(
        &map,
        &drawing.defaults,
        drawing.defaults.text(drawn.annotation.height),
        around,
    );
    if let Some(step) = grid
        && drawn.annotation.kind == AnnotationType::Linear
        && !centers
    {
        let words = value_words(&drawn.annotation, &seen, units, &drawing.defaults);
        grid::linear_text(
            &mut drawn.annotation,
            &seen,
            &lettered,
            words.as_ref(),
            [0.0, 0.0],
            step,
        );
    }
    let placed = &drawn.annotation;
    let mut value = drawing_spacing::answer("at", to, placed, &seen, &frame, snap.zip(from));
    if let Some(step) = grid {
        value["snapped"] = json!(true);
        value["grid"] = json!(step);
        if placed.kind == AnnotationType::Linear
            && let Some(text) = annotate::placing_point(placed, &seen, &frame)
        {
            value["text_at"] = json!(text);
        }
    }
    drawing_spacing::made(&mut value, placed, &seen, &frame);
    if let Some(units) = units
        && let Ok(measured) = annotate::measure(placed, &seen)
        && let Ok((_, measured, label, _)) = written_in(
            placed,
            &lettered,
            &seen,
            measured,
            None,
            units,
            &[],
            &drawing.defaults,
            None,
        )
    {
        value["label"] = json!(label);
        if let Some(measured) = measured {
            value["value"] = json!(measured);
        }
    }
    Ok(value)
}

// --- Drags' snaps (mitcad#5682) -------------------------------------------------

/// What an annotation of what is drawn on the sheet is drawn from now: its
/// picks as the layout sees them and the box it is placed beyond; none
/// for a broken one.
fn drawn_seen(sketch: &[SketchItem], drawn: &DrawnAnnotation) -> Option<(Vec<Seen>, Bounds)> {
    let seen = drawn
        .shapes(sketch)
        .ok()?
        .into_iter()
        .map(seen_of)
        .collect();
    Some((seen, picked_box(sketch, &drawn.drawn)))
}

/// The spacing of the dimension of a family placed by hand last among the
/// dimensions of what is drawn on the drawing's sheets (the highest id,
/// `except` left out), stacked with the others of its sheet, and its id.
fn drawn_spacing(
    drawing: &Drawing,
    family: spacing::Family,
    except: Option<u32>,
) -> Option<(f64, u32)> {
    let map = identity();
    let mut placed: Vec<(u32, usize)> = Vec::new();
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        for a in &sheet.drawn_annotations {
            if Some(a.id()) != except && drawing_spacing::placed_by_hand(&a.annotation) {
                placed.push((a.id(), si));
            }
        }
    }
    placed.sort_unstable_by_key(|p| std::cmp::Reverse(p.0));
    for (id, si) in placed {
        let sheet = &drawing.sheets[si];
        let paper = drawing.sheet_sketch(si);
        let gauge_of = |a: &DrawnAnnotation| -> Option<spacing::Gauge> {
            let (seen, around) = drawn_seen(&paper, a)?;
            let frame = sheet_frame(&map, &drawing.defaults, DIMENSION_TEXT, around);
            spacing::gauge(&a.annotation, &seen, &frame)
        };
        let Some(own) = sheet
            .drawn_annotations
            .iter()
            .find(|a| a.id() == id)
            .and_then(gauge_of)
        else {
            continue;
        };
        if own.family != family {
            continue;
        }
        let others: Vec<spacing::Gauge> = sheet
            .drawn_annotations
            .iter()
            .filter(|a| {
                a.id() != id
                    && Some(a.id()) != except
                    && drawing_spacing::placed_by_hand(&a.annotation)
            })
            .filter_map(gauge_of)
            .collect();
        return Some((spacing::spacing(&own, &others), id));
    }
    None
}

/// The spacing a dimension of what is drawn on the sheet snaps to
/// (mitcad#5682): that of the dimension of its family placed last in the
/// drawing, a view's or one of what is drawn (the higher id), and that
/// dimension's id.
fn spacing_before<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    family: spacing::Family,
    except: Option<u32>,
) -> Option<(f64, u32)> {
    let viewed = doc.dimension_spacing(drawing, family, except);
    let drawn = drawn_spacing(drawing, family, except);
    match (viewed, drawn) {
        (Some(v), Some(d)) => Some(if d.1 > v.1 { d } else { v }),
        (v, d) => v.or(d),
    }
}

/// An annotation of what is drawn on the sheet where a drag puts it, as
/// the sheet draws it, for the drag's preview: its group and its box.
fn drawn_preview<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    placed: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
) -> Option<Value> {
    let units = sheet_word_units(doc, drawing, si)?;
    let value = annotate::measure(placed, seen).ok()?;
    let number = (placed.kind == AnnotationType::Balloon)
        .then_some(placed.text.as_deref())
        .flatten();
    let (laid, ..) = written_in(
        placed,
        frame,
        seen,
        value,
        number,
        units,
        &[],
        &drawing.defaults,
        None,
    )
    .ok()?;
    Some(json!({"group": group_json(&laid.group), "box": bounds_json(&laid.bounds)}))
}

/// `drawing_snap` of a drag (`move`) of annotation `id` of what is drawn
/// on sheet `si` (mitcad#5682), as a view's annotation's drag snaps: a
/// dimension to the spacing of the dimension placed before it (and to
/// multiples of it), or to the sheet's grid while Snap to Grid is on
/// (`grid`); a note's leader to multiples of 45 degrees, its text on the
/// grid's line across it; a balloon's circle to the grid, with its
/// preview; `free` (Shift or Alt): as dragged, the grid's step none;
/// `centers`: Center Dimension Text keeps a linear dimension's text in the
/// middle on the grid (mitcad#7441).
/// None when `id` is no annotation of what is drawn on that sheet.
pub(crate) fn snap_moved_drawn<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    id: u32,
    delta: P2,
    (free, centers): (bool, bool),
    step: Option<f64>,
) -> Option<Value> {
    let sheet = &drawing.sheets[si];
    let drawn = sheet.drawn_annotations.iter().find(|a| a.id() == id)?;
    let unsnapped = json!({"move": delta, "snapped": false});
    // A broken one moves as dragged.
    let Some((seen, around)) = drawn_seen(&drawing.sheet_sketch(si), drawn) else {
        return Some(unsnapped);
    };
    let annotation = &drawn.annotation;
    let kind = annotation.kind;
    let defaults = &drawing.defaults;
    let map = identity();
    let frame = sheet_frame(&map, defaults, DIMENSION_TEXT, around);
    let lettered = sheet_frame(&map, defaults, defaults.text(annotation.height), around);
    // The sheet's grid runs from its corner.
    let origin = [0.0, 0.0];
    if drawing_spacing::led(kind) {
        let (snap, on_grid) = match step {
            None if free => (None, false),
            Some(step) => {
                match grid::snap_leader(annotation, &seen, &lettered, &[], delta, origin, step) {
                    Some(snap) => (Some(snap), true),
                    None => (
                        annotate::snap_leader(annotation, &seen, &lettered, &[], delta),
                        false,
                    ),
                }
            }
            None => (
                annotate::snap_leader(annotation, &seen, &lettered, &[], delta),
                false,
            ),
        };
        let gridded = match (snap, step) {
            (None, Some(step)) => {
                grid::snap_move(annotation, &seen, &lettered, None, delta, origin, step)
            }
            _ => None,
        };
        let to = snap.map_or(gridded.unwrap_or(delta), |s| s.to);
        let mut placed = annotation.clone();
        annotate::moved(&mut placed, &seen, &lettered, None, to);
        let mut value = json!({
            "move": to,
            "snapped": snap.is_some() || gridded.is_some(),
            "text_offset": placed.text_offset,
        });
        if let Some(snap) = snap {
            value["angle"] = json!(snap.angle);
        }
        if let Some(step) = step
            && (on_grid || gridded.is_some())
        {
            value["grid"] = json!(step);
        }
        return Some(value);
    }
    if !drawing_spacing::spaced(kind) {
        // A balloon's circle on the sheet's grid, else as dragged, with its
        // preview; a center mark or a centerline has no place of its own.
        let gridded = step.and_then(|step| {
            grid::snap_move(annotation, &seen, &lettered, None, delta, origin, step)
                .map(|to| (to, step))
        });
        let to = gridded.map_or(delta, |(to, _)| to);
        let mut placed = annotation.clone();
        annotate::moved(&mut placed, &seen, &lettered, None, to);
        let mut value = match gridded {
            Some((to, step)) => drawing_spacing::on_the_grid("move", to, step),
            None => unsnapped,
        };
        value["text_offset"] = json!(placed.text_offset);
        if kind == AnnotationType::Balloon
            && let Some(preview) = drawn_preview(doc, drawing, si, &placed, &seen, &lettered)
        {
            value["preview"] = preview;
        }
        return Some(value);
    }
    // A linear, radius or diameter dimension's text from where it is
    // drawn, as the edit's drag has it.
    let units = sheet_word_units(doc, drawing, si);
    let words = matches!(
        kind,
        AnnotationType::Linear | AnnotationType::Radius | AnnotationType::Diameter
    )
    .then(|| value_words(annotation, &seen, units, defaults))
    .flatten();
    let mut from = None;
    let mut placed = annotation.clone();
    let centered = step.filter(|_| centers).and_then(|step| {
        let words = words.as_ref();
        grid::move_centered(&mut placed, &seen, &lettered, words, delta, origin, step)
    });
    let (to, snap) = match step {
        Some(_) if centered.is_some() => (centered.unwrap_or(delta), None),
        Some(step) => {
            let to = match &words {
                Some(words) => grid::snap_move(
                    annotation,
                    &seen,
                    &lettered,
                    Some(words),
                    delta,
                    origin,
                    step,
                ),
                None => grid::snap_move(annotation, &seen, &frame, None, delta, origin, step),
            };
            (to.unwrap_or(delta), None)
        }
        None if free => (delta, None),
        None => {
            let snap = spacing::snap_move(annotation, &seen, &frame, delta, |family| {
                let (spaced, other) = spacing_before(doc, drawing, family, Some(id))?;
                from = Some(other);
                Some(spaced)
            });
            (snap.map_or(delta, |s| s.to), snap)
        }
    };
    match &words {
        _ if centered.is_some() => {}
        Some(words) => annotate::moved(&mut placed, &seen, &lettered, Some(words), to),
        None => annotate::moved(&mut placed, &seen, &frame, None, to),
    }
    let mut value = drawing_spacing::answer("move", to, &placed, &seen, &frame, snap.zip(from));
    if let Some(step) = step {
        value["snapped"] = json!(true);
        value["grid"] = json!(step);
    }
    // The dimension itself where it goes, snapped or free: the sheet draws
    // it there while it is dragged.
    if let Some(preview) = drawn_preview(doc, drawing, si, &placed, &seen, &lettered) {
        value["preview"] = preview;
    }
    Some(value)
}
