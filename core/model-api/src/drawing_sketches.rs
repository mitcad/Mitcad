// SPDX-License-Identifier: MIT
//! Parametric sketches under a drawing view (mitcad#5811;
//! reference/drawing-annotations.md, "Drawing sketches"): the commands
//! `add_drawing_sketch`, `edit_drawing_sketch` and `delete_drawing_sketch`,
//! each one undo step, the query `drawing_sketch`, and the sketches as the
//! sheet draws them.
//!
//! What a view keeps is `mitcad_model::drawing::view_sketch_def`: the
//! design sketch's entities, constraints and dimensions in true-size view
//! coordinates, solved by the sketch solver; nothing of it reaches the
//! design's timeline. Here they meet the view: a click's sheet point goes
//! into the sketch through the view's map and turn, a projected curve
//! follows the edge it was projected from (`seen_pick`, as an annotation's
//! pick is found again) or, on a model space view, the drafted line, arc
//! or circle (`Drawing::drafted_curve`, mitcad#6831), a projected line's width and pattern are the
//! view's own line style of that edge (`DrawingView::lines`,
//! `edit_drawing_line`'s), and the sheet draws the solved curves at the
//! view's scale with their pens, leaves out the hidden and construction
//! ones, and hatches the closed areas the view's visible edges and the
//! sketch's curves (hidden ones too) bound.

use std::f64::consts::TAU;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_annotations::{Annotated, ViewAt, drawn_item, seen_pick};
use super::drawing_sketch_breaks as breaks;
use super::drawing_view_sketch as view_sketch;
use super::drawings::view_map;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::drafting::DraftedItem;
use mitcad_model::expr::{Unit, evaluate, with_decimal_points};
use mitcad_model::ids::EntityUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::solve::{Solved, measure_in};
use mitcad_model::sketch::{
    ConstraintKind, ConstraintUid, Dimension, DimensionKind, EntityKind, Ref, ValueRange,
};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{
    self, PenPattern, PenWidth, Seen, SketchItem, SketchPen, ViewPick,
};
use mitcad_model_drawing::clip::ViewMap;
use mitcad_model_drawing::def::{Drawing, DrawingView, LineStyle};
use mitcad_model_drawing::hatch_def::HatchAngle;
use mitcad_model_drawing::sheet::Group;
use mitcad_model_drawing::view_sketch_def::{
    LinkSource, REDUNDANT, SKETCH_HATCH_SPACING, SketchHatch, SketchItemId, SketchLink, ViewSketch,
    check_hatch_spacing,
};

/// A projected curve whose edge the view no longer shows.
const LOST: &str = "a line it projected is no longer in the view: it stays where it was, and what holds to it \
     holds to it there";
/// A sketch on a view that cannot be drawn.
const VIEW_NOT_DRAWN: &str =
    "its view cannot be drawn, so its projected lines stay where they were";
/// What a projection cannot take.
const NOT_PROJECTABLE: &str =
    "only an edge the view sees as a line, a circle or an arc can be projected";
/// An edge asked of a view of the 2D drafting, which shows none
/// (mitcad#6831).
const NO_EDGES_THERE: &str = "a view of the 2D drafting shows no edges of the model: project a drafted line, arc or circle \
     by a click on it";
/// A drafted item asked of a view of the model (mitcad#6831).
const NO_DRAFTING_THERE: &str =
    "the view shows the model, not the 2D drafting: project an edge of it";
/// Line Type on a curve projected from the drafting (mitcad#6831).
const DRAFTED_LINE_TYPE: &str = "a line projected from the 2D drafting is drawn as the drafting draws it: change its line \
     type in the model space";
/// A projected curve's point moved or deleted by hand.
const PROJECTED_STAYS: &str =
    "a projected line follows its edge in the view: it cannot be moved by hand";
/// A point given in the gap of a view's break (mitcad#6318).
const IN_BREAK: &str =
    "the view leaves this part out: give a point beside the gap where it is broken";
/// The most of a view's edges [`AddSketchCommand::project`] projects.
const MOST_PROJECTED: usize = 400;

fn yes() -> bool {
    true
}

/// The warning of a view with more lines than are projected at once.
fn too_many() -> String {
    format!(
        "the view draws more than {MOST_PROJECTED} lines: none was projected; project the ones \
         it needs"
    )
}

/// A point of an edit: a sheet point (mm) or a point the sketch has
/// (`"p3"`).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(untagged)]
pub(super) enum PointArg {
    At(P2),
    Point(Ref),
}

/// A driving dimension's value: a number (millimetres, or degrees for an
/// angle) or what is written (`"10 mm"`, `"0.5 in"`, `"width / 2"`), in
/// the design's units where no unit is written.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum ValueArg {
    Number(f64),
    Text(String),
}

impl ValueArg {
    /// Its text as the sketch keeps it.
    fn text(&self, angular: bool) -> String {
        match self {
            Self::Number(n) if angular => format!("{n} deg"),
            Self::Number(n) => format!("{n} mm"),
            Self::Text(text) => text.trim().to_owned(),
        }
    }
}

/// `add_drawing_sketch`: a new, empty sketch under a view, with
/// (`project`) the lines, circles and arcs the view draws projected into it
/// as linked reference curves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddSketchCommand {
    drawing: String,
    view: u32,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    project: bool,
}

/// `edit_drawing_sketch`: edits applied in order, then the sketch solved;
/// one undo step, refused as a whole when the sketch no longer solves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditSketchCommand {
    drawing: String,
    view: u32,
    sketch: u32,
    #[serde(default)]
    edits: Vec<SketchEdit>,
    #[serde(default)]
    name: Option<String>,
    /// Drawn on the sheet, or not (its eye in the Drawings panel).
    #[serde(default)]
    shown: Option<bool>,
}

/// `delete_drawing_sketch`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteSketchCommand {
    drawing: String,
    view: u32,
    sketch: u32,
}

/// The `drawing_sketch` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SketchQuery {
    drawing: String,
    view: u32,
    sketch: u32,
    /// `"sketch"`: answered in the `sketch` query's form (mitcad#5837,
    /// `drawing_sketch_editor.rs`).
    #[serde(default)]
    form: Option<String>,
}

/// One edit of `edit_drawing_sketch`. Points are sheet points (mm) where
/// they are clicked; lengths and positions in the sketch are true size.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum SketchEdit {
    Line {
        points: [PointArg; 2],
        #[serde(default)]
        construction: bool,
    },
    Circle {
        center: PointArg,
        /// A sheet point on it.
        through: P2,
        #[serde(default)]
        construction: bool,
    },
    /// Counter-clockwise about its centre from `start`, to where `end` lies
    /// from the centre.
    Arc {
        center: PointArg,
        start: PointArg,
        end: P2,
        #[serde(default)]
        construction: bool,
    },
    /// Four lines between two opposite corners, along the sketch's axes,
    /// held horizontal and vertical.
    Rectangle {
        corners: [P2; 2],
        #[serde(default)]
        construction: bool,
    },
    /// An edge of the view as a linked reference curve: the one a click at
    /// `at` picks, or `pick`. On a model space view a drafted line, arc,
    /// circle or polyline segment: the one at `at`, or `drafted`
    /// (mitcad#6831).
    Project {
        #[serde(default)]
        at: Option<P2>,
        #[serde(default)]
        pick: Option<Box<ViewPick>>,
        #[serde(default)]
        drafted: Option<DraftedItem>,
    },
    Constraint {
        constraint: ConstraintKind,
    },
    Dimension {
        dimension: DimensionKind,
        /// Left out: what it measures now.
        #[serde(default)]
        value: Option<ValueArg>,
        #[serde(default)]
        driven: bool,
        /// Where its value is shown, a sheet point.
        #[serde(default)]
        text: Option<P2>,
    },
    SetValue {
        dimension: ConstraintUid,
        value: ValueArg,
    },
    /// A point dragged to a sheet point; the sketch solved from there.
    Move {
        point: Ref,
        to: P2,
    },
    /// Items by their ids, or what a click at `at` (a sheet point) picks: a
    /// point or a curve within reach, else the hatch drawn there.
    Delete {
        #[serde(default)]
        items: Vec<String>,
        #[serde(default)]
        at: Option<P2>,
    },
    /// A curve's width or pattern, each where given: the sketch's own, or
    /// a projected line's in the view. The curves by their ids, or the one
    /// a click at `at` picks.
    Pen {
        #[serde(default)]
        curves: Vec<Ref>,
        #[serde(default)]
        at: Option<P2>,
        #[serde(default)]
        width: Option<PenWidth>,
        #[serde(default)]
        pattern: Option<PenPattern>,
    },
    /// Its own curves left out of the sheet, still bounding hatches; or
    /// shown again. Left out, `hidden` turns each the other way.
    Hide {
        #[serde(default)]
        curves: Vec<Ref>,
        #[serde(default)]
        at: Option<P2>,
        #[serde(default)]
        hidden: Option<bool>,
    },
    Construction {
        #[serde(default)]
        curves: Vec<Ref>,
        #[serde(default)]
        at: Option<P2>,
        #[serde(default = "yes")]
        construction: bool,
    },
    /// A constraint of a kind (`coincident`, `horizontal`, `vertical`,
    /// `parallel`, `perpendicular`, `collinear`, `tangent`, `equal`,
    /// `concentric`) between what clicks at sheet points pick, in order.
    Constrain {
        kind: String,
        at: Vec<P2>,
    },
    /// A dimension between what clicks pick: one line its length, one
    /// circle its diameter, one arc its radius, two points their distance,
    /// a point and a line their distance, two lines their distance when
    /// parallel, else their angle. Left out, `value` is what it measures.
    DimensionAt {
        at: Vec<P2>,
        #[serde(default)]
        value: Option<ValueArg>,
        #[serde(default)]
        text: Option<P2>,
    },
    /// Hatch Fill: the closed area around a sheet point.
    Hatch {
        at: P2,
        #[serde(default)]
        angle: Option<HatchAngle>,
        /// Paper mm.
        #[serde(default)]
        spacing: Option<f64>,
    },
}

/// Which view a sketch lies in: a drafted item its curves follow is found
/// through the drawing (mitcad#6831).
#[derive(Clone, Copy)]
pub(super) struct SketchOn<'d> {
    pub(super) drawing: &'d Drawing,
    /// The sheet.
    pub(super) si: usize,
    pub(super) view: u32,
}

/// The view a sketch lies in, as an edit needs it: its definition, its map
/// to the sheet and, when drawn, how it sees the model.
struct Place<'v, 'e> {
    on: SketchOn<'v>,
    view: &'v DrawingView,
    map: ViewMap,
    at: Option<&'v ViewAt<'e>>,
}

impl Place<'_, '_> {
    /// A sheet point in the sketch's coordinates. Refused in the gap of a
    /// break (mitcad#6318): nothing is drawn in the part it leaves out.
    fn sketch_point(&self, sketch: &ViewSketch, p: P2) -> Result<P2, String> {
        let at = self.text_point(sketch, p)?;
        if breaks::removed(&self.map, self.map.view_point(p)) {
            return Err(IN_BREAK.to_owned());
        }
        Ok(at)
    }

    /// [`Self::sketch_point`] for where a dimension's value is shown,
    /// which may lie in the gap of a break.
    fn text_point(&self, sketch: &ViewSketch, p: P2) -> Result<P2, String> {
        if !(p[0].is_finite() && p[1].is_finite()) {
            return Err("a point is two numbers of millimeters".to_owned());
        }
        Ok(sketch.from_view(self.map.view_point(p)))
    }
}

/// What an edit made, for its answer.
#[derive(Default)]
struct Made {
    entities: Vec<String>,
    /// What an edge projected before is in the sketch already.
    reused: Vec<String>,
    constraints: Vec<ConstraintUid>,
    hatches: Vec<String>,
    removed: Vec<String>,
}

/// A point of the sketch from an edit's point: an existing one, or a new
/// one at a sheet point.
fn point_of(
    sketch: &mut ViewSketch,
    place: &Place<'_, '_>,
    arg: PointArg,
    made: &mut Made,
) -> Result<EntityUid, String> {
    match arg {
        PointArg::Point(r) => match sketch.entity(r.uid()) {
            Some(e) if e.is_point() && r.is_point() => Ok(r.uid()),
            _ => Err(format!("the sketch has no point {r}")),
        },
        PointArg::At(p) => {
            let id = sketch.add_point(place.sketch_point(sketch, p)?);
            made.entities.push(Ref::Point(id).to_string());
            Ok(id)
        }
    }
}

/// Where a point of the sketch is (its coordinates).
fn point_at(sketch: &ViewSketch, id: EntityUid) -> Option<P2> {
    match sketch.entity(id).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => Some(*at),
        _ => None,
    }
}

fn set_point(sketch: &mut ViewSketch, id: EntityUid, to: P2) {
    if let Some(e) = sketch.entities.iter_mut().find(|e| e.id == id)
        && let EntityKind::Point { at } = &mut e.kind
    {
        *at = to;
    }
}

fn new_curve(
    sketch: &mut ViewSketch,
    kind: EntityKind,
    construction: bool,
    made: &mut Made,
) -> EntityUid {
    let id = sketch.add_curve(kind);
    if construction {
        let _ = sketch.set_construction(id, true);
    }
    made.entities.push(Ref::Curve(id).to_string());
    id
}

/// A drafted curve (its view's coordinates) as a view sees an edge
/// (mitcad#6831); None for a curve that is no line, arc or circle.
pub(super) fn seen_drafted(curve: &Curve2) -> Option<Seen> {
    let round = |center: &P2, radius: &f64, arc: Option<(f64, f64)>| Seen::Circle {
        center: *center,
        radius: *radius,
        end_on: true,
        across: [1.0, 0.0],
        arc,
    };
    match curve {
        Curve2::Line { a, b } => Some(Seen::Line(*a, *b)),
        Curve2::Circle { center, radius, .. } => Some(round(center, radius, None)),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => Some(round(center, radius, Some((*start, *end)))),
        _ => None,
    }
}

/// The curve a pick's edge is seen as, made in the sketch as fixed
/// reference geometry.
fn projected(sketch: &mut ViewSketch, seen: &Seen) -> Result<EntityUid, String> {
    let curve = match &as_line(seen) {
        Seen::Line(a, b) => {
            let (a, b) = (sketch.from_view(*a), sketch.from_view(*b));
            let start = sketch.add_point(a);
            let end = sketch.add_point(b);
            sketch.add_curve(EntityKind::Line {
                start,
                end,
                centerline: false,
            })
        }
        Seen::Circle {
            center,
            radius,
            end_on: true,
            arc,
            ..
        } => {
            let c = sketch.from_view(*center);
            let center = sketch.add_point(c);
            match arc {
                None => sketch.add_curve(EntityKind::Circle {
                    center,
                    radius: *radius,
                    start: 0.0,
                }),
                Some((from, to)) => {
                    let turn = sketch.turn.to_radians();
                    let on = |t: f64| {
                        [
                            c[0] + radius * (t - turn).cos(),
                            c[1] + radius * (t - turn).sin(),
                        ]
                    };
                    let start = sketch.add_point(on(*from));
                    let end = sketch.add_point(on(*to));
                    sketch.add_curve(EntityKind::Arc { center, start, end })
                }
            }
        }
        _ => return Err(NOT_PROJECTABLE.to_owned()),
    };
    sketch.make_reference(curve);
    Ok(curve)
}

/// A circle or an arc seen edge on as the straight line the view draws
/// (mitcad#7745: a sketch snaps to that line's ends and middle); anything
/// else as it is.
fn as_line(seen: &Seen) -> Seen {
    seen.edge_on_line()
        .map_or(*seen, |[from, to]| Seen::Line(from, to))
}

/// A projected curve moved where its edge is seen now; Err when the edge
/// is seen as another kind of curve.
fn follow(sketch: &mut ViewSketch, curve: EntityUid, seen: &Seen) -> Result<(), ()> {
    let kind = sketch.entity(curve).map(|e| e.kind.clone()).ok_or(())?;
    let turn = sketch.turn.to_radians();
    match (kind, &as_line(seen)) {
        (EntityKind::Line { start, end, .. }, Seen::Line(a, b)) => {
            let (a, b) = (sketch.from_view(*a), sketch.from_view(*b));
            set_point(sketch, start, a);
            set_point(sketch, end, b);
        }
        (
            EntityKind::Circle { center: c, .. },
            Seen::Circle {
                center,
                radius,
                end_on: true,
                arc: None,
                ..
            },
        ) => {
            let at = sketch.from_view(*center);
            set_point(sketch, c, at);
            if let Some(e) = sketch.entities.iter_mut().find(|e| e.id == curve)
                && let EntityKind::Circle { radius: r, .. } = &mut e.kind
            {
                *r = *radius;
            }
        }
        (
            EntityKind::Arc {
                center: c,
                start,
                end,
            },
            Seen::Circle {
                center,
                radius,
                end_on: true,
                arc: Some((from, to)),
                ..
            },
        ) => {
            let at = sketch.from_view(*center);
            let on = |t: f64| {
                [
                    at[0] + radius * (t - turn).cos(),
                    at[1] + radius * (t - turn).sin(),
                ]
            };
            set_point(sketch, c, at);
            set_point(sketch, start, on(*from));
            set_point(sketch, end, on(*to));
        }
        _ => return Err(()),
    }
    Ok(())
}

/// The sketch's projected curves moved where the view sees their edges now
/// (`at`: the view as drawn, None when it cannot be), those of a model
/// space view where it shows their drafted items (mitcad#6831, `on`): the
/// warnings, in words, of those that are not found, each once.
pub(super) fn refresh_links<K: Kernel>(
    doc: &Document<K>,
    on: SketchOn<'_>,
    at: Option<&ViewAt<'_>>,
    sketch: &mut ViewSketch,
) -> Vec<String> {
    if sketch.links.is_empty() {
        return Vec::new();
    }
    let links: Vec<SketchLink> = sketch.links.clone();
    let mut lost = false;
    let mut undrawn = false;
    for link in &links {
        let seen = match (&link.source, at) {
            (LinkSource::Drafted(item), _) => on
                .drawing
                .drafted_curve(on.si, on.view, item)
                .ok()
                .and_then(|curve| seen_drafted(&curve)),
            (LinkSource::Edge(pick), Some(at)) => seen_pick(doc, at, pick).ok(),
            (LinkSource::Edge(_), None) => {
                undrawn = true;
                continue;
            }
        };
        let found = seen.and_then(|seen| follow(sketch, link.curve.uid(), &seen).ok());
        lost |= found.is_none();
    }
    let mut warnings = Vec::new();
    if undrawn {
        warnings.push(VIEW_NOT_DRAWN.to_owned());
    }
    if lost {
        warnings.push(LOST.to_owned());
    }
    warnings
}

/// A driving dimension's value (mm, radians) as its text says, with the
/// design's parameters and units.
fn value_of<K: Kernel>(
    doc: &Document<K>,
    d: &Dimension<String>,
    text: &str,
) -> Result<f64, String> {
    let unit = if d.kind.is_angular() {
        Unit::RAD
    } else {
        Unit::MM
    };
    let params = doc.parameters();
    let value = evaluate(
        &with_decimal_points(text),
        params.table(),
        &params.context(),
        unit,
    )
    .map(|q| q.value)
    .map_err(|e| format!("“{text}” is not a value: {}", e.message()))?;
    let fits = match d.kind.range() {
        ValueRange::Positive => value > 0.0,
        ValueRange::NotNegative => value >= 0.0,
        ValueRange::Sweep => value > 0.0 && value < TAU,
        ValueRange::Angle | ValueRange::Signed => true,
    };
    if !value.is_finite() || !fits {
        return Err(format!(
            "“{text}” does not fit: a length, a radius or a sweep is more than zero"
        ));
    }
    Ok(value)
}

/// Solves the sketch with the design's values.
fn solve<K: Kernel>(doc: &Document<K>, sketch: &mut ViewSketch) -> Result<Solved, String> {
    sketch.solve(&|d, text| value_of(doc, d, text))
}

/// [`solve`] for the design sketch's commands on a drawing sketch
/// (mitcad#5837, `drawing_sketch_editor.rs`).
pub(super) fn solve_view_sketch<K: Kernel>(
    doc: &Document<K>,
    sketch: &mut ViewSketch,
) -> Result<Solved, String> {
    solve(doc, sketch)
}

/// A projected line's style in the view: its edge's [`LineStyle`] with the
/// given width or pattern, the view's own (wide, continuous) for what is
/// not given and not chosen before.
fn set_edge_style(
    lines: &mut Vec<LineStyle>,
    pick: &ViewPick,
    width: Option<PenWidth>,
    pattern: Option<PenPattern>,
) -> Result<(), String> {
    let mut style = LineStyle {
        body: Some(pick.body),
        occurrence: pick.occurrence.clone().filter(|p| !p.is_empty()),
        edge: pick.edge.clone(),
        width: PenWidth::Thick,
        pattern: PenPattern::Continuous,
        shown: true,
        color: None,
        plain: false,
    };
    if style.edge.is_none() {
        return Err(NOT_PROJECTABLE.to_owned());
    }
    let existing = lines.iter().position(|l| l.same_target(&style));
    if let Some(k) = existing {
        style.width = lines[k].width;
        style.pattern = lines[k].pattern;
        // Left out of the view or in a color (mitcad#5933): kept.
        // Only width and pattern change here: the line's own colour and
        // whether it is shown stay (mitcad#5933).
        style.shown = lines[k].shown;
        style.color = lines[k].color;
    }
    style.width = width.unwrap_or(style.width);
    style.pattern = pattern.unwrap_or(style.pattern);
    style.check()?;
    match existing {
        Some(k) => lines[k] = style,
        None => lines.push(style),
    }
    Ok(())
}

/// The curves `refs` names, each a curve of the sketch.
fn curves_of(sketch: &ViewSketch, refs: &[Ref]) -> Result<Vec<EntityUid>, String> {
    if refs.is_empty() {
        return Err("no curve is given".to_owned());
    }
    refs.iter()
        .map(|r| sketch.curve(r.uid()).map(|e| e.id))
        .collect()
}

/// The curves given by their ids, and the one a click at `at` picks.
fn curves_given(
    sketch: &ViewSketch,
    place: &Place<'_, '_>,
    refs: &[Ref],
    at: Option<P2>,
) -> Result<Vec<EntityUid>, String> {
    let mut curves = if refs.is_empty() && at.is_some() {
        Vec::new()
    } else {
        curves_of(sketch, refs)?
    };
    if let Some(at) = at {
        curves.push(picked(sketch, place, at, Want::Curve)?.uid());
    }
    Ok(curves)
}

/// How near a click picks a curve, and a point before it, paper mm (as the
/// sheet's picks, `annotate::PICK_REACH` and `POINT_REACH`).
const CURVE_REACH: f64 = 3.0;
const POINT_REACH: f64 = 2.0;

/// What a click on a sketch picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A point near it, else a curve.
    Any,
    Point,
    Curve,
}

/// The distance of `p` from a sketch's curve as its stored positions draw
/// it (its own coordinates).
fn distance_to(sketch: &ViewSketch, kind: &EntityKind, p: P2) -> Option<f64> {
    let at = |id: EntityUid| point_at(sketch, id);
    match kind {
        EntityKind::Line { start, end, .. } => {
            let (a, b) = (at(*start)?, at(*end)?);
            let d = [b[0] - a[0], b[1] - a[1]];
            let length = d[0] * d[0] + d[1] * d[1];
            let t = if length > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            Some((a[0] + t * d[0] - p[0]).hypot(a[1] + t * d[1] - p[1]))
        }
        EntityKind::Circle { center, radius, .. } => {
            let c = at(*center)?;
            Some(((p[0] - c[0]).hypot(p[1] - c[1]) - radius).abs())
        }
        EntityKind::Arc { center, start, end } => {
            let (c, s, e) = (at(*center)?, at(*start)?, at(*end)?);
            let radius = (s[0] - c[0]).hypot(s[1] - c[1]);
            let angle = |q: P2| (q[1] - c[1]).atan2(q[0] - c[0]);
            let (from, to, t) = (angle(s), angle(e), angle(p));
            let sweep = (to - from).rem_euclid(TAU);
            if (t - from).rem_euclid(TAU) <= sweep {
                Some(((p[0] - c[0]).hypot(p[1] - c[1]) - radius).abs())
            } else {
                let to_end = |q: P2| (q[0] - p[0]).hypot(q[1] - p[1]);
                Some(to_end(s).min(to_end(e)))
            }
        }
        _ => None,
    }
}

/// A sketch's line, circle or arc as its stored positions draw it, in its
/// view.
fn stored_item(sketch: &ViewSketch, kind: &EntityKind) -> Option<SketchItem> {
    let at = |id: EntityUid| point_at(sketch, id);
    let curve = match kind {
        EntityKind::Line { start, end, .. } => Curve2::Line {
            a: at(*start)?,
            b: at(*end)?,
        },
        EntityKind::Circle {
            center,
            radius,
            start,
        } => Curve2::Circle {
            center: at(*center)?,
            radius: *radius,
            start: *start,
        },
        EntityKind::Arc { center, start, end } => {
            let (c, s, e) = (at(*center)?, at(*start)?, at(*end)?);
            Curve2::Arc {
                center: c,
                radius: (s[0] - c[0]).hypot(s[1] - c[1]),
                start: (s[1] - c[1]).atan2(s[0] - c[0]),
                end: (e[1] - c[1]).atan2(e[0] - c[0]),
            }
        }
        _ => return None,
    };
    item_of(sketch, &curve, SketchPen::default())
}

/// What of the sketch a click at the sheet point `at` picks: the nearest
/// point within reach (unless a curve is wanted), else the nearest curve.
fn picked(sketch: &ViewSketch, place: &Place<'_, '_>, at: P2, want: Want) -> Result<Ref, String> {
    let p = place.sketch_point(sketch, at)?;
    let scale = if place.map.scale > 0.0 {
        place.map.scale
    } else {
        1.0
    };
    // In a view with breaks as the sheet draws it (mitcad#6318): what a
    // break leaves out is not hit, and what it moves together is hit where
    // it is drawn.
    let broken = |kind: &EntityKind| -> Option<f64> {
        if let EntityKind::Point { at: point } = kind {
            let v = sketch.to_view(*point);
            let s = place.map.at(v);
            return (!breaks::removed(&place.map, v))
                .then(|| (s[0] - at[0]).hypot(s[1] - at[1]) / scale);
        }
        let item = stored_item(sketch, kind)?;
        breaks::pieces(&item, &place.map)
            .iter()
            .map(|piece| breaks::piece_distance(piece, &place.map, at) / scale)
            .min_by(f64::total_cmp)
    };
    let nearest = |reach: f64, points: bool| -> Option<(f64, EntityUid)> {
        sketch
            .entities
            .iter()
            .filter(|e| e.is_point() == points)
            .filter_map(|e| {
                let d = match &e.kind {
                    kind if !place.map.breaks.is_empty() => broken(kind)?,
                    EntityKind::Point { at } => (at[0] - p[0]).hypot(at[1] - p[1]),
                    kind => distance_to(sketch, kind, p)?,
                };
                (d <= reach / scale).then_some((d, e.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    if want != Want::Curve
        && let Some((_, id)) = nearest(POINT_REACH, true)
    {
        return Ok(Ref::Point(id));
    }
    if want != Want::Point
        && let Some((_, id)) = nearest(CURVE_REACH, false)
    {
        return Ok(Ref::Curve(id));
    }
    Err(match want {
        Want::Point => "no point of the sketch is there".to_owned(),
        _ => "nothing of the sketch is there".to_owned(),
    })
}

/// The hatch of the sketch a click at the sheet point `at` lies in
/// (mitcad#6157): in the area the sheet hatches, its holes left out; of
/// several there, the one drawn last. None in a view that is not drawn.
fn hatch_at<K: Kernel>(
    doc: &Document<K>,
    sketch: &ViewSketch,
    place: &Place<'_, '_>,
    at: P2,
) -> Option<u32> {
    if sketch.hatches.is_empty() || place.view.hidden {
        return None;
    }
    let seen = place.at?;
    // What bounds the hatches on the sheet, with this sketch as the edits
    // before this one left it.
    let mut view = place.view.clone();
    if let Some(own) = view.sketches.iter_mut().find(|s| s.id == sketch.id) {
        *own = sketch.clone();
        own.off = false;
    }
    let mut bounds: Vec<SketchItem> = view
        .sketch
        .iter()
        .map(|item| drawn_item(doc, seen, item))
        .collect();
    bounds.extend(drawn_sketches(doc, place.on, &view, Some(seen)).bounds());
    let curves = view_sketch::bounding_curves(&seen.placed.projection.edges, &bounds);
    let mut areas = None;
    let p = place.map.view_point(at);
    // Nothing is hatched in the gap of a break (mitcad#6318).
    if breaks::removed(&place.map, p) {
        return None;
    }
    sketch
        .hatches
        .iter()
        .rev()
        .find(|h| {
            view_sketch::hatch_area(&curves, &mut areas, sketch.to_view(h.at))
                .is_some_and(|loops| view_sketch::in_area(&loops, p))
        })
        .map(|h| h.id)
}

/// A constraint of a kind between what clicks pick.
fn constraint_at(
    sketch: &ViewSketch,
    place: &Place<'_, '_>,
    kind: &str,
    at: &[P2],
) -> Result<ConstraintKind, String> {
    let pick = |k: usize, want: Want| -> Result<Ref, String> {
        let p = at
            .get(k)
            .ok_or_else(|| "click the items the constraint holds".to_owned())?;
        picked(sketch, place, *p, want)
    };
    let value = match kind {
        "coincident" => {
            let point = pick(0, Want::Point)?;
            let other = pick(1, Want::Any)?;
            json!({"type": kind, "point": point.to_string(), "entity": other.to_string()})
        }
        "horizontal" | "vertical" => match at.len() {
            1 => json!({"type": kind, "line": pick(0, Want::Curve)?.to_string()}),
            _ => json!({"type": format!("{kind}_points"),
                        "a": pick(0, Want::Point)?.to_string(),
                        "b": pick(1, Want::Point)?.to_string()}),
        },
        "parallel" | "perpendicular" | "collinear" | "tangent" | "equal" | "concentric" => {
            json!({"type": kind, "a": pick(0, Want::Curve)?.to_string(),
                   "b": pick(1, Want::Curve)?.to_string()})
        }
        _ => return Err(format!("“{kind}” is no constraint a click makes")),
    };
    serde_json::from_value(value).map_err(|_| {
        "the clicked items do not take this constraint: pick lines, circles or points as it needs"
            .to_owned()
    })
}

/// The dimension clicks pick (see [`SketchEdit::DimensionAt`]).
fn dimension_at(
    sketch: &ViewSketch,
    place: &Place<'_, '_>,
    at: &[P2],
) -> Result<DimensionKind, String> {
    let picks: Vec<Ref> = at
        .iter()
        .map(|p| picked(sketch, place, *p, Want::Any))
        .collect::<Result<_, _>>()?;
    let kind_of = |r: &Ref| sketch.entity(r.uid()).map(|e| e.kind.clone());
    let value = match picks.as_slice() {
        [one] | [one, _] if picks.len() == 1 || picks[0] == picks[1] => match kind_of(one) {
            Some(EntityKind::Line { .. }) => json!({"type": "length", "line": one.to_string()}),
            Some(EntityKind::Circle { .. }) => {
                json!({"type": "diameter", "curve": one.to_string()})
            }
            Some(EntityKind::Arc { .. }) => json!({"type": "radius", "curve": one.to_string()}),
            _ => return Err("a point alone has no size: click a second item".to_owned()),
        },
        [a, b] => match (kind_of(a), kind_of(b)) {
            (Some(EntityKind::Point { .. }), Some(EntityKind::Point { .. })) => {
                json!({"type": "distance", "a": a.to_string(), "b": b.to_string()})
            }
            (Some(EntityKind::Point { .. }), Some(EntityKind::Line { .. })) => {
                json!({"type": "point_line_distance", "point": a.to_string(), "line": b.to_string()})
            }
            (Some(EntityKind::Line { .. }), Some(EntityKind::Point { .. })) => {
                json!({"type": "point_line_distance", "point": b.to_string(), "line": a.to_string()})
            }
            (
                Some(EntityKind::Line { start, end, .. }),
                Some(EntityKind::Line {
                    start: s2, end: e2, ..
                }),
            ) => {
                let direction = |s: EntityUid, e: EntityUid| -> Option<P2> {
                    let (p, q) = (point_at(sketch, s)?, point_at(sketch, e)?);
                    let d = [q[0] - p[0], q[1] - p[1]];
                    let n = d[0].hypot(d[1]);
                    (n > 0.0).then(|| [d[0] / n, d[1] / n])
                };
                let parallel = match (direction(start, end), direction(s2, e2)) {
                    (Some(u), Some(v)) => (u[0] * v[1] - u[1] * v[0]).abs() < 1e-6,
                    _ => false,
                };
                if parallel {
                    json!({"type": "line_distance", "a": a.to_string(), "b": b.to_string()})
                } else {
                    json!({"type": "angle", "a": a.to_string(), "b": b.to_string()})
                }
            }
            _ => return Err("these two items take no dimension a click makes".to_owned()),
        },
        _ => return Err("click one or two items to dimension".to_owned()),
    };
    serde_json::from_value(value)
        .map_err(|_| "these items take no dimension a click makes".to_owned())
}

/// The drafted line, arc or circle a click at the sheet point `at` picks
/// on a model space view (mitcad#6831): the nearest one within an edge
/// pick's reach, or `reach` (paper mm), with how the view shows it.
pub(super) fn drafted_at(
    on: SketchOn<'_>,
    map: &ViewMap,
    at: P2,
    reach: Option<f64>,
) -> Result<Option<(DraftedItem, Seen)>, String> {
    let scale = if map.scale > 0.0 { map.scale } else { 1.0 };
    let reach = reach.unwrap_or(annotate::PICK_REACH) / scale;
    let found = on
        .drawing
        .drafted_curve_near(on.si, on.view, map.view_point(at), reach)?;
    Ok(found.and_then(|(item, curve)| Some((item, seen_drafted(&curve)?))))
}

/// What a projection on a model space view takes (mitcad#6831): the
/// drafted item given, or the one a click picks.
fn drafted_of(
    place: &Place<'_, '_>,
    at: Option<P2>,
    drafted: Option<DraftedItem>,
) -> Result<(LinkSource, Seen), String> {
    let on = place.on;
    let (item, seen) = match (at, drafted) {
        (Some(_), Some(_)) => {
            return Err(
                "a drafted line to project is given by a click or by what names it, not both"
                    .to_owned(),
            );
        }
        (Some(at), None) => drafted_at(on, &place.map, at, None)?.ok_or_else(|| {
            "no drafted line, arc or circle is there: a text, a hatch, a dimension, an ellipse \
             or a spline is not projected"
                .to_owned()
        })?,
        (None, Some(item)) => {
            let curve = on.drawing.drafted_curve(on.si, on.view, &item)?;
            let seen = seen_drafted(&curve).ok_or_else(|| NOT_PROJECTABLE.to_owned())?;
            (item, seen)
        }
        (None, None) => {
            return Err("give the drafted line to project: a click on it".to_owned());
        }
    };
    Ok((LinkSource::Drafted(item), seen))
}

/// The edge a projection takes: the pick given, or the one a click picks.
fn pick_of<K: Kernel>(
    doc: &Document<K>,
    place: &Place<'_, '_>,
    at: Option<P2>,
    pick: Option<ViewPick>,
) -> Result<(LinkSource, Seen), String> {
    let view = place.at.ok_or_else(|| {
        "the view cannot be drawn, so none of its edges can be projected".to_owned()
    })?;
    let pick = match (at, pick) {
        (Some(_), Some(_)) => {
            return Err(
                "an edge to project is given by a click or by its pick, not both".to_owned(),
            );
        }
        (Some(at), None) => doc
            .edge_pick_at(view, at)
            .ok_or_else(|| "no edge of the view is there".to_owned())?,
        (None, Some(pick)) => pick,
        (None, None) => {
            return Err("give the edge to project: a click on it or its pick".to_owned());
        }
    };
    if pick.edge.is_none() || pick.point.is_some() {
        return Err(NOT_PROJECTABLE.to_owned());
    }
    // A free-form edge is not its chord (mitcad#6952).
    if doc.sees_free_form(view, &pick) {
        return Err(NOT_PROJECTABLE.to_owned());
    }
    let seen = seen_pick(doc, view, &pick)?;
    Ok((LinkSource::Edge(Box::new(pick)), seen))
}

/// Projects an edge or a drafted item (what names it and how it is seen)
/// unless it is already: its curve.
fn project_edge(
    sketch: &mut ViewSketch,
    source: LinkSource,
    seen: &Seen,
) -> Result<(EntityUid, bool), String> {
    if let Some(link) = sketch.links.iter().find(|l| l.source == source) {
        return Ok((link.curve.uid(), false));
    }
    let curve = projected(sketch, seen)?;
    sketch.links.push(SketchLink {
        curve: Ref::Curve(curve),
        source,
    });
    Ok((curve, true))
}

/// One edit applied to the sketch (and to the view's line styles,
/// `lines`).
fn apply<K: Kernel>(
    doc: &Document<K>,
    sketch: &mut ViewSketch,
    lines: &mut Vec<LineStyle>,
    place: &Place<'_, '_>,
    edit: SketchEdit,
    made: &mut Made,
) -> Result<(), String> {
    match edit {
        SketchEdit::Line {
            points,
            construction,
        } => {
            let start = point_of(sketch, place, points[0], made)?;
            let end = point_of(sketch, place, points[1], made)?;
            if start == end {
                return Err("a line runs between two points".to_owned());
            }
            new_curve(
                sketch,
                EntityKind::Line {
                    start,
                    end,
                    centerline: false,
                },
                construction,
                made,
            );
        }
        SketchEdit::Circle {
            center,
            through,
            construction,
        } => {
            let center = point_of(sketch, place, center, made)?;
            let c = point_at(sketch, center).unwrap_or_default();
            let p = place.sketch_point(sketch, through)?;
            let radius = (p[0] - c[0]).hypot(p[1] - c[1]);
            if radius.is_nan() || radius <= 1e-9 {
                return Err("a circle has a size: its point lies on its center".to_owned());
            }
            new_curve(
                sketch,
                EntityKind::Circle {
                    center,
                    radius,
                    start: 0.0,
                },
                construction,
                made,
            );
        }
        SketchEdit::Arc {
            center,
            start,
            end,
            construction,
        } => {
            let center = point_of(sketch, place, center, made)?;
            let start = point_of(sketch, place, start, made)?;
            let c = point_at(sketch, center).unwrap_or_default();
            let s = point_at(sketch, start).unwrap_or_default();
            let e = place.sketch_point(sketch, end)?;
            let radius = (s[0] - c[0]).hypot(s[1] - c[1]);
            let toward = (e[1] - c[1]).atan2(e[0] - c[0]);
            if radius.is_nan() || radius <= 1e-9 || center == start {
                return Err("an arc has a size: its start lies on its center".to_owned());
            }
            let end_point =
                sketch.add_point([c[0] + radius * toward.cos(), c[1] + radius * toward.sin()]);
            made.entities.push(Ref::Point(end_point).to_string());
            new_curve(
                sketch,
                EntityKind::Arc {
                    center,
                    start,
                    end: end_point,
                },
                construction,
                made,
            );
        }
        SketchEdit::Rectangle {
            corners,
            construction,
        } => {
            let a = place.sketch_point(sketch, corners[0])?;
            let b = place.sketch_point(sketch, corners[1])?;
            if (a[0] - b[0]).abs() < 1e-9 || (a[1] - b[1]).abs() < 1e-9 {
                return Err("a rectangle has a width and a height".to_owned());
            }
            let ps: Vec<EntityUid> = [a, [b[0], a[1]], b, [a[0], b[1]]]
                .into_iter()
                .map(|p| {
                    let id = sketch.add_point(p);
                    made.entities.push(Ref::Point(id).to_string());
                    id
                })
                .collect();
            for k in 0..4 {
                let line = new_curve(
                    sketch,
                    EntityKind::Line {
                        start: ps[k],
                        end: ps[(k + 1) % 4],
                        centerline: false,
                    },
                    construction,
                    made,
                );
                let held = if k % 2 == 0 {
                    ConstraintKind::Horizontal { line }
                } else {
                    ConstraintKind::Vertical { line }
                };
                made.constraints.push(sketch.add_constraint(held));
            }
        }
        SketchEdit::Project { at, pick, drafted } => {
            let on = place.on;
            let (source, seen) = if on.drawing.shows_drafting(on.si, on.view) {
                if pick.is_some() {
                    return Err(NO_EDGES_THERE.to_owned());
                }
                drafted_of(place, at, drafted)?
            } else {
                if drafted.is_some() {
                    return Err(NO_DRAFTING_THERE.to_owned());
                }
                pick_of(doc, place, at, pick.map(|p| *p))?
            };
            let (curve, new) = project_edge(sketch, source, &seen)?;
            // Projected before: used again, nothing new (mitcad#6318), as
            // the design sketch's Project answers it.
            let answered = if new {
                &mut made.entities
            } else {
                &mut made.reused
            };
            if let Some(e) = sketch.entity(curve) {
                for p in e.kind.points() {
                    answered.push(Ref::Point(p).to_string());
                }
            }
            answered.push(Ref::Curve(curve).to_string());
        }
        SketchEdit::Constraint { constraint } => {
            made.constraints.push(sketch.add_constraint(constraint));
        }
        SketchEdit::Dimension {
            dimension,
            value,
            driven,
            text,
        } => {
            let angular = dimension.is_angular();
            let written = match (driven, value) {
                (true, Some(_)) => {
                    return Err("a driven dimension measures: it takes no value".to_owned());
                }
                (true, None) => None,
                (false, Some(v)) => Some(v.text(angular)),
                (false, None) => {
                    // What it measures now, as its value.
                    let solved = solve(doc, sketch)?;
                    let measured = measure_in(&dimension, &solved, &sketch.constraints)
                        .ok_or_else(|| "the dimension cannot be measured".to_owned())?;
                    Some(if angular {
                        format!("{} deg", trimmed(measured.to_degrees()))
                    } else {
                        format!("{} mm", trimmed(measured))
                    })
                }
            };
            let id = sketch.add_dimension(dimension, written);
            if let Some(t) = text {
                let at = place.text_point(sketch, t)?;
                if let Some(d) = sketch.dimensions.iter_mut().find(|d| d.id == id) {
                    d.text = Some(at);
                }
            }
            made.constraints.push(id);
        }
        SketchEdit::SetValue { dimension, value } => {
            let d = sketch
                .dimensions
                .iter_mut()
                .find(|d| d.id == dimension)
                .ok_or_else(|| format!("the sketch has no dimension {dimension}"))?;
            if d.value.is_none() {
                return Err("a driven dimension measures: it takes no value".to_owned());
            }
            d.value = Some(value.text(d.kind.is_angular()));
        }
        SketchEdit::Move { point, to } => {
            let id = point.uid();
            match sketch.entity(id) {
                Some(e) if e.is_point() && e.reference => {
                    return Err(PROJECTED_STAYS.to_owned());
                }
                Some(e) if e.is_point() => {}
                _ => return Err(format!("the sketch has no point {point}")),
            }
            let at = place.sketch_point(sketch, to)?;
            set_point(sketch, id, at);
        }
        SketchEdit::Delete { items, at } => {
            let mut ids: Vec<SketchItemId> = items
                .iter()
                .map(|text| text.parse::<SketchItemId>())
                .collect::<Result<_, _>>()?;
            if let Some(at) = at {
                // A point or a line within reach first, else the hatch there.
                ids.push(match picked(sketch, place, at, Want::Any) {
                    Ok(r) => SketchItemId::Entity(r),
                    Err(nothing) => hatch_at(doc, sketch, place, at)
                        .map(SketchItemId::Hatch)
                        .ok_or(nothing)?,
                });
            }
            if ids.is_empty() {
                return Err("nothing is given to delete".to_owned());
            }
            // A projected curve goes as a whole, its points with it.
            for id in &ids {
                if let SketchItemId::Entity(r) = id
                    && r.is_point()
                    && sketch.entity(r.uid()).is_some_and(|e| e.reference)
                {
                    return Err(PROJECTED_STAYS.to_owned());
                }
            }
            made.removed.extend(sketch.remove(&ids)?);
        }
        SketchEdit::Pen {
            curves,
            at,
            width,
            pattern,
        } => {
            if width.is_none() && pattern.is_none() {
                return Err("give a width or a pattern".to_owned());
            }
            for curve in curves_given(sketch, place, &curves, at)? {
                match sketch.link(curve).map(|l| l.source.clone()) {
                    // A projected line: the view's own style of its edge.
                    Some(LinkSource::Edge(pick)) => set_edge_style(lines, &pick, width, pattern)?,
                    // The drafting's own (mitcad#6831).
                    Some(LinkSource::Drafted(_)) => return Err(DRAFTED_LINE_TYPE.to_owned()),
                    None => sketch.set_pen(curve, width, pattern),
                }
            }
        }
        SketchEdit::Hide { curves, at, hidden } => {
            for curve in curves_given(sketch, place, &curves, at)? {
                if sketch.link(curve).is_some() {
                    return Err(
                        "a projected line is the view's own: only the sketch's own lines are \
                         hidden"
                            .to_owned(),
                    );
                }
                let now = sketch.is_hidden(curve);
                sketch.set_hidden(curve, hidden.unwrap_or(!now));
            }
        }
        SketchEdit::Construction {
            curves,
            at,
            construction,
        } => {
            for curve in curves_given(sketch, place, &curves, at)? {
                sketch.set_construction(curve, construction)?;
            }
        }
        SketchEdit::Constrain { kind, at } => {
            let constraint = constraint_at(sketch, place, &kind, &at)?;
            made.constraints.push(sketch.add_constraint(constraint));
        }
        SketchEdit::DimensionAt { at, value, text } => {
            let dimension = dimension_at(sketch, place, &at)?;
            return apply(
                doc,
                sketch,
                lines,
                place,
                SketchEdit::Dimension {
                    dimension,
                    value,
                    driven: false,
                    text,
                },
                made,
            );
        }
        SketchEdit::Hatch { at, angle, spacing } => {
            let spacing = spacing.unwrap_or(SKETCH_HATCH_SPACING);
            check_hatch_spacing(spacing)?;
            let id = sketch.next_hatch();
            let at = place.sketch_point(sketch, at)?;
            sketch.hatches.push(SketchHatch {
                id,
                at,
                angle: angle.unwrap_or_default(),
                spacing,
            });
            made.hatches.push(format!("h{id}"));
        }
    }
    Ok(())
}

/// A number written without a needless tail of digits.
fn trimmed(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The document's methods of this module used across the api.
pub(super) trait DrawingSketchesOps<K: Kernel> {
    /// `add_drawing_sketch`: one undo step (`Add Sketch1 to view 1 of
    /// Drawing1`).
    fn add_drawing_sketch(&mut self, c: AddSketchCommand) -> Result<Value, ApiError>;

    /// `edit_drawing_sketch`: one undo step (`Edit Sketch1 in view 1 of
    /// Drawing1`).
    fn edit_drawing_sketch(&mut self, c: EditSketchCommand) -> Result<Value, ApiError>;

    /// `delete_drawing_sketch`: one undo step.
    fn delete_drawing_sketch(&mut self, c: DeleteSketchCommand) -> Result<Value, ApiError>;

    /// The `drawing_sketch` query.
    fn drawing_sketch_json(&self, q: &SketchQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> DrawingSketchesOps<K> for Document<K> {
    fn add_drawing_sketch(&mut self, c: AddSketchCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if old.cut_sheet.is_some() {
            return Err(ApiError(format!(
                "{} is a cut sheet: its parts take no sketches",
                old.name
            )));
        }
        let (si, view) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        let id = view.sketches.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let taken = |name: &str| view.sketches.iter().any(|s| s.name == name);
        let name = match c.name.as_deref().map(str::trim) {
            Some("") => {
                return Err(ApiError("a sketch's name is not empty".to_owned()));
            }
            Some(name) if taken(name) => {
                return Err(ApiError(format!("the view has a sketch called {name}")));
            }
            Some(name) => name.to_owned(),
            None => (id..)
                .map(|n| format!("Sketch{n}"))
                .find(|n| !taken(n))
                .unwrap_or_default(),
        };
        let mut sketch = ViewSketch::new(id, name.clone());
        let mut warnings: Vec<String> = Vec::new();
        if c.project && old.shows_drafting(si, c.view) {
            // The drafted lines, arcs and circles a model space view shows
            // (mitcad#6831): one more than are projected tells of too many.
            let curves = old
                .drafted_curves(si, c.view, MOST_PROJECTED + 1)
                .map_err(ApiError)?;
            if curves.len() > MOST_PROJECTED {
                warnings.push(too_many());
            } else {
                for (item, curve) in curves {
                    if let Some(seen) = seen_drafted(&curve) {
                        let _ = project_edge(&mut sketch, LinkSource::Drafted(item), &seen);
                    }
                }
            }
        } else if c.project {
            let evaluated = self.evaluate_views(&old, si);
            let at = self.view_at(&old, si, &evaluated, c.view).map_err(|_| {
                ApiError("the view cannot be drawn, so it cannot be projected".to_owned())
            })?;
            let map = view_map(&old.sheets[si], view);
            // Each line, circle and arc it draws, picked at its middle.
            let edges: Vec<P2> = at
                .placed
                .projection
                .edges
                .iter()
                .filter(|e| e.visible)
                .filter_map(|e| match &e.curve {
                    mitcad_model::drawing::ViewCurve::Line(a, b) => {
                        Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
                    }
                    mitcad_model::drawing::ViewCurve::Arc {
                        center,
                        radius,
                        start,
                        end,
                    } => {
                        let t = (start + end) / 2.0;
                        Some([center[0] + radius * t.cos(), center[1] + radius * t.sin()])
                    }
                    _ => None,
                })
                .collect();
            if edges.len() > MOST_PROJECTED {
                warnings.push(too_many());
            } else {
                for middle in edges {
                    let Some(pick) = self.edge_pick_at(&at, map.at(middle)) else {
                        continue;
                    };
                    if pick.edge.is_none() || pick.point.is_some() {
                        continue;
                    }
                    if let Ok(seen) = seen_pick(self, &at, &pick) {
                        // An edge seen as no line, circle or arc is left out.
                        let source = LinkSource::Edge(Box::new(pick));
                        let _ = project_edge(&mut sketch, source, &seen);
                    }
                }
            }
        }
        let mut changed = old.clone();
        let i = changed.sheets[si]
            .view_index(c.view)
            .expect("the view is on its sheet");
        changed.sheets[si].views[i].sketches.push(sketch);
        let label = match old.model_space_number(c.view) {
            Some(n) => format!("Add {name} to Model Space View {n} of {}", old.name),
            None => format!("Add {name} to view {} of {}", c.view, old.name),
        };
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({
            "drawing": old.uid,
            "view": c.view,
            "sketch": id,
            "name": name,
            "warnings": warnings,
        }))
    }

    fn edit_drawing_sketch(&mut self, c: EditSketchCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, view) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        let k = view
            .sketches
            .iter()
            .position(|s| s.id == c.sketch)
            .ok_or_else(|| ApiError(format!("view {} has no sketch {}", c.view, c.sketch)))?;
        let mut sketch = view.sketches[k].clone();
        let before = sketch.name.clone();
        let mut lines = view.lines.clone();
        let mut made = Made::default();
        let (status, warnings) = {
            let evaluated = self.evaluate_views(&old, si);
            let at = self.view_at(&old, si, &evaluated, c.view).ok();
            let place = Place {
                on: SketchOn {
                    drawing: &old,
                    si,
                    view: c.view,
                },
                view,
                map: view_map(&old.sheets[si], view),
                at: at.as_ref(),
            };
            let warnings = refresh_links(self, place.on, place.at, &mut sketch);
            for edit in c.edits {
                apply(self, &mut sketch, &mut lines, &place, edit, &mut made).map_err(ApiError)?;
            }
            sketch.check().map_err(ApiError)?;
            let solved = solve(self, &mut sketch).map_err(ApiError)?;
            // A constraint or dimension the others hold already is not
            // added (as in a design's sketch).
            if made.constraints.iter().any(|k| {
                solved
                    .status
                    .redundant
                    .contains(&mitcad_model::sketch::solve::SolverItem::Constraint(*k))
            }) {
                return Err(ApiError(REDUNDANT.to_owned()));
            }
            (solved.status, warnings)
        };
        if let Some(name) = c.name.as_deref().map(str::trim) {
            if name.is_empty() {
                return Err(ApiError("a sketch's name is not empty".to_owned()));
            }
            if view
                .sketches
                .iter()
                .any(|s| s.id != c.sketch && s.name == name)
            {
                return Err(ApiError(format!("the view has a sketch called {name}")));
            }
            sketch.name = name.to_owned();
        }
        if let Some(shown) = c.shown {
            sketch.off = !shown;
        }
        let mut changed = old.clone();
        let i = changed.sheets[si]
            .view_index(c.view)
            .expect("the view is on its sheet");
        let target = &mut changed.sheets[si].views[i];
        target.sketches[k] = sketch;
        target.lines = lines;
        let label = match old.model_space_number(c.view) {
            Some(n) => format!("Edit {before} in Model Space View {n} of {}", old.name),
            None => format!("Edit {before} in view {} of {}", c.view, old.name),
        };
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({
            "drawing": old.uid,
            "view": c.view,
            "sketch": c.sketch,
            "entities": made.entities,
            "reused": made.reused,
            "constraints": made.constraints.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "hatches": made.hatches,
            "removed": made.removed,
            "dof": status.dof,
            "warnings": warnings,
        }))
    }

    fn delete_drawing_sketch(&mut self, c: DeleteSketchCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, view) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        let k = view
            .sketches
            .iter()
            .position(|s| s.id == c.sketch)
            .ok_or_else(|| ApiError(format!("view {} has no sketch {}", c.view, c.sketch)))?;
        let name = view.sketches[k].name.clone();
        let mut changed = old.clone();
        let i = changed.sheets[si]
            .view_index(c.view)
            .expect("the view is on its sheet");
        changed.sheets[si].views[i].sketches.remove(k);
        let label = match old.model_space_number(c.view) {
            Some(n) => format!("Delete {name} from Model Space View {n} of {}", old.name),
            None => format!("Delete {name} from view {} of {}", c.view, old.name),
        };
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "view": c.view, "sketch": c.sketch}))
    }

    fn drawing_sketch_json(&self, q: &SketchQuery) -> Result<Value, ApiError> {
        // In the `sketch` query's form (mitcad#5837).
        if let Some(form) = q.form.as_deref() {
            if form != "sketch" {
                return Err(ApiError(format!(
                    "form “{form}”: the query answers in its own form, or with \"sketch\" in the \
                     sketch query's"
                )));
            }
            return self.drawing_sketch_as_sketch_json(
                &super::drawing_sketch_editor::SketchAddress {
                    drawing: q.drawing.clone(),
                    view: q.view,
                    sketch: q.sketch,
                },
            );
        }
        let drawing = self.find_drawing(&q.drawing)?;
        let (si, view) = drawing
            .find_view(q.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", drawing.name, q.view)))?;
        let mut sketch = view
            .sketches
            .iter()
            .find(|s| s.id == q.sketch)
            .cloned()
            .ok_or_else(|| ApiError(format!("view {} has no sketch {}", q.view, q.sketch)))?;
        let map = view_map(&drawing.sheets[si], view);
        let evaluated = self.evaluate_views(drawing, si);
        let at = self.view_at(drawing, si, &evaluated, q.view).ok();
        let on = SketchOn {
            drawing,
            si,
            view: q.view,
        };
        let mut warnings = refresh_links(self, on, at.as_ref(), &mut sketch);
        let solved = match solve(self, &mut sketch) {
            Ok(solved) => Some(solved),
            Err(e) => {
                warnings.push(e);
                None
            }
        };
        let on_sheet = |p: P2| map.at(sketch.to_view(p));
        let turn = sketch.turn.to_radians();
        let curves: Vec<Value> = sketch
            .entities
            .iter()
            .filter(|e| !e.is_point())
            .map(|e| {
                let curve = solved.as_ref().and_then(|s| s.curves.get(&e.id));
                let (width, pattern) = match sketch.link(e.id).and_then(SketchLink::edge) {
                    Some(pick) => view
                        .lines
                        .iter()
                        .find(|l| {
                            l.body == Some(pick.body)
                                && l.path() == pick.path()
                                && l.edge == pick.edge
                        })
                        .map_or((PenWidth::Thick, PenPattern::Continuous), |l| {
                            (l.width, l.pattern)
                        }),
                    None => sketch.pen(e.id),
                };
                let mut entry = json!({
                    "id": Ref::Curve(e.id).to_string(),
                    "kind": e.kind,
                    "reference": e.reference,
                    "construction": e.construction,
                    "hidden": sketch.is_hidden(e.id),
                    "width": width,
                    "pattern": pattern,
                });
                match curve {
                    Some(Curve2::Line { a, b }) => {
                        entry["line"] = json!([on_sheet(*a), on_sheet(*b)]);
                    }
                    Some(Curve2::Circle { center, radius, .. }) => {
                        entry["arc"] = json!({"center": on_sheet(*center),
                            "radius": radius * map.scale, "start": 0.0, "end": TAU});
                    }
                    Some(Curve2::Arc {
                        center,
                        radius,
                        start,
                        end,
                    }) => {
                        entry["arc"] = json!({"center": on_sheet(*center),
                            "radius": radius * map.scale, "start": start + turn, "end": end + turn});
                    }
                    _ => {}
                }
                // What the view's breaks leave of it (mitcad#6318).
                if !map.breaks.is_empty()
                    && let Some(item) =
                        curve.and_then(|c| item_of(&sketch, c, SketchPen::default()))
                {
                    entry["pieces"] = breaks::pieces(&item, &map)
                        .iter()
                        .map(|p| breaks::piece_json(p, &map))
                        .collect();
                }
                entry
            })
            .collect();
        let points: Vec<Value> = sketch
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Point { at } => {
                    let mut entry = json!({
                        "id": Ref::Point(e.id).to_string(),
                        "at": at,
                        "sheet": on_sheet(*at),
                        "reference": e.reference,
                        "fixed": e.fixed,
                    });
                    // In a part the view leaves out: neither drawn nor hit
                    // (mitcad#6318).
                    if breaks::removed(&map, sketch.to_view(*at)) {
                        entry["in_break"] = json!(true);
                    }
                    Some(entry)
                }
                _ => None,
            })
            .collect();
        let dimensions: Vec<Value> = sketch
            .dimensions
            .iter()
            .map(|d| {
                let measured = solved
                    .as_ref()
                    .and_then(|s| measure_in(&d.kind, s, &sketch.constraints));
                json!({
                    "id": d.id.to_string(),
                    "dimension": d.kind,
                    "value": d.value,
                    "driven": d.value.is_none(),
                    "measured": measured,
                    "text": d.text.map(on_sheet),
                })
            })
            .collect();
        let hatches: Vec<Value> = sketch
            .hatches
            .iter()
            .map(|h| {
                json!({"id": format!("h{}", h.id), "at": on_sheet(h.at),
                            "angle": h.angle, "spacing": h.spacing})
            })
            .collect();
        // The editing overlays of an open sketch (mitcad#5832).
        let (marks, free) = super::drawing_sketch_marks::overlays(&sketch, solved.as_ref(), &map);
        let status = solved.as_ref().map(|s| &s.status);
        Ok(json!({
            "drawing": drawing.uid,
            "view": q.view,
            "sketch": sketch.id,
            "name": sketch.name,
            "shown": !sketch.off,
            // On a view of the 2D drafting (mitcad#6831): Project takes
            // drafted lines there, not edges.
            "model_space": drawing.shows_drafting(si, q.view),
            // With the view's breaks (mitcad#6318).
            "map": breaks::map_json(&map, sketch.turn),
            "curves": curves,
            "points": points,
            "constraints": sketch.constraints,
            "dimensions": dimensions,
            "hatches": hatches,
            "marks": marks,
            "free": free,
            "dof": status.map(|s| s.dof),
            "solved": status.is_some(),
            "warnings": warnings,
        }))
    }
}

/// A view's parametric sketches solved for drawing it, each with the
/// warnings of what of it is broken.
pub(super) struct DrawnSketches {
    sketches: Vec<(ViewSketch, Option<Solved>, Vec<String>)>,
}

impl DrawnSketches {
    pub(super) fn is_empty(&self) -> bool {
        self.sketches.is_empty()
    }

    /// The sketches' curves that bound hatches, in view coordinates: every
    /// curve but construction and projected ones (whose edges the view
    /// draws), hidden ones too. One projected from a block reference's
    /// contents bounds them itself (mitcad#6831): the view's own curves
    /// leave block references out.
    pub(super) fn bounds(&self) -> Vec<SketchItem> {
        let mut out = Vec::new();
        for (sketch, solved, _) in &self.sketches {
            let Some(solved) = solved else {
                continue;
            };
            for e in sketch.entities.iter().filter(|e| !e.is_point()) {
                let in_block = sketch
                    .link(e.id)
                    .and_then(SketchLink::drafted)
                    .is_some_and(|item| !item.references.is_empty());
                if e.construction || (e.reference && !in_block) {
                    continue;
                }
                if let Some(item) = solved
                    .curves
                    .get(&e.id)
                    .and_then(|c| item_of(sketch, c, SketchPen::default()))
                {
                    out.push(item);
                }
            }
        }
        out
    }
}

/// A sketch's solved curve as a line or an arc drawn in its view (view
/// coordinates); None for a curve of another kind.
pub(super) fn item_of(sketch: &ViewSketch, curve: &Curve2, pen: SketchPen) -> Option<SketchItem> {
    match curve {
        Curve2::Line { a, b } => Some(SketchItem::Line {
            id: 0,
            from: sketch.to_view(*a),
            to: sketch.to_view(*b),
            pen,
            refs: Vec::new(),
            rectangle: None,
        }),
        Curve2::Circle { center, radius, .. } => Some(SketchItem::Arc {
            id: 0,
            center: sketch.to_view(*center),
            radius: *radius,
            start: 0.0,
            end: TAU,
            pen,
            refs: Vec::new(),
        }),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let mut end = *end;
            while end <= *start {
                end += TAU;
            }
            Some(SketchItem::Arc {
                id: 0,
                center: sketch.to_view(*center),
                radius: *radius,
                start: sketch.angle_to_view(*start),
                end: sketch.angle_to_view(end),
                pen,
                refs: Vec::new(),
            })
        }
        _ => None,
    }
}

/// A view's sketches solved as the view sees the model now (`at`, None
/// when it cannot be drawn); none for a hidden view or one without
/// sketches.
pub(super) fn drawn_sketches<K: Kernel>(
    doc: &Document<K>,
    on: SketchOn<'_>,
    view: &DrawingView,
    at: Option<&ViewAt<'_>>,
) -> DrawnSketches {
    let sketches = if view.hidden {
        Vec::new()
    } else {
        view.sketches
            .iter()
            .filter(|s| !s.off)
            .map(|s| {
                let mut sketch = s.clone();
                let mut warnings = refresh_links(doc, on, at, &mut sketch);
                let solved = match solve(doc, &mut sketch) {
                    Ok(solved) => Some(solved),
                    Err(e) => {
                        warnings.push(e);
                        None
                    }
                };
                (sketch, solved, warnings)
            })
            .collect()
    };
    DrawnSketches { sketches }
}

/// A view's sketches laid out on the sheet (mitcad#5811): each one group
/// (`view-sketch`, `V<view>S<sketch>`) of its own curves with their pens,
/// hidden and construction ones left out, and its hatches, the areas
/// `edges` (the view's projection, when it is drawn) and `bounds` (what is
/// drawn in the view and the sketches' curves) close; a warning for what
/// is broken.
pub(super) fn lay_out_sketches(
    drawn: &DrawnSketches,
    view: &DrawingView,
    map: &ViewMap,
    edges: Option<&[mitcad_model::drawing::ViewEdge]>,
    bounds: &[SketchItem],
    out: &mut Annotated,
) {
    let mut curves = None;
    let mut areas = None;
    for (sketch, solved, warnings) in &drawn.sketches {
        let mut group = Group::new("view-sketch");
        group.id = Some(format!("V{}S{}", view.id, sketch.id));
        let mut problems: Vec<String> = warnings.clone();
        if let Some(solved) = solved {
            for e in sketch.entities.iter().filter(|e| !e.is_point()) {
                if e.construction || e.reference || sketch.is_hidden(e.id) {
                    continue;
                }
                let (width, pattern) = sketch.pen(e.id);
                let Some(item) = solved
                    .curves
                    .get(&e.id)
                    .and_then(|c| item_of(sketch, c, SketchPen::new(width, pattern)))
                else {
                    continue;
                };
                // Cut at the view's breaks as its own lines are
                // (mitcad#6318).
                group.items.extend(breaks::lay_out_curve(
                    &item,
                    map,
                    SketchPen::new(width, pattern),
                ));
            }
        }
        for h in &sketch.hatches {
            let Some(edges) = edges else {
                problems.push(
                    "its view cannot be drawn, so its hatches have no area to fill".to_owned(),
                );
                continue;
            };
            let found = curves.get_or_insert_with(|| view_sketch::bounding_curves(edges, bounds));
            match view_sketch::hatch_area(found, &mut areas, sketch.to_view(h.at)) {
                Some(loops) => {
                    let loops = breaks::loops_beside(loops, map);
                    let laid = annotate::lay_out_hatch(h.id, &loops, map, h.angle, h.spacing);
                    group.items.extend(laid.group.items);
                }
                None => problems.push(format!("a hatch of it: {}", view_sketch::NO_AREA)),
            }
        }
        for problem in problems {
            out.warnings
                .push(format!("{} on view {}: {problem}", sketch.name, view.id));
        }
        out.groups.push(group);
    }
}
