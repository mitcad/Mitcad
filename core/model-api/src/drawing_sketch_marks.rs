// SPDX-License-Identifier: MIT
//! The editing overlays of an open drawing sketch (mitcad#5832;
//! reference/drawing-annotations.md, "Drawing sketches: editing overlays"):
//! what the `drawing_sketch` query answers as `marks` and `free`.
//!
//! `marks` has the form of the 2D drafting constraints' marks
//! (`mitcad_drafting::constraint::marks::Marks`, the `constraints` of
//! `drafting_view`), in sheet millimetres, so that the application draws,
//! picks and edits them with the same code (`app/drawings/
//! DraftConstraintMarks.hpp`): each geometric constraint's symbol beside
//! each object it holds (a coincidence at its point only), each dimension
//! as what it measures (a distance from one point to another along a
//! direction, an angle about its centre, a circle's radius or diameter)
//! with its value as its label, and the fully constrained curves' outlines.
//! `free` lists the sketch's own curves the constraints and dimensions do
//! not yet hold in place (the under-constrained ones).
//!
//! Everything is mapped through the view's map and the sketch's turn
//! point by point, so the marks lie right at every view scale and turn,
//! and beyond the view's breaks; what lies in a part a break leaves out has
//! none (mitcad#6318).

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_4;

use serde_json::{Value, json};

use super::drawing_sketch_breaks::{pieces, removed};
use super::drawing_sketches::item_of;
use mitcad_model::drawing::{ViewCurve, ViewSpline};
use mitcad_model::ids::EntityUid;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::solve::{Solved, SolverItem, measure_in};
use mitcad_model::sketch::spline_handles::handle_tip;
use mitcad_model::sketch::{ConstraintKind, DimensionKind, Ref};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::SketchPen;
use mitcad_model_drawing::clip::ViewMap;
use mitcad_model_drawing::view_sketch_def::ViewSketch;

/// The most pieces a fully constrained curve's outline is drawn in.
const OUTLINE_PIECES: usize = 64;

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norm(a: P2) -> f64 {
    a[0].hypot(a[1])
}

fn unit(a: P2) -> Option<P2> {
    let n = norm(a);
    (n > 1e-12).then(|| scale(a, 1.0 / n))
}

fn angle_of(v: P2) -> f64 {
    v[1].atan2(v[0])
}

/// The foot of `p` on the infinite line through `a` and `b`.
fn foot(p: P2, a: P2, b: P2) -> P2 {
    let d = sub(b, a);
    let l = dot(d, d);
    if l < 1e-24 {
        return a;
    }
    add(a, scale(d, dot(sub(p, a), d) / l))
}

/// Where two infinite lines meet; None for parallel ones.
fn meet(a: (P2, P2), b: (P2, P2)) -> Option<P2> {
    let da = sub(a.1, a.0);
    let db = sub(b.1, b.0);
    let det = cross(da, db);
    if det.abs() < 1e-12 * norm(da).max(1.0) * norm(db).max(1.0) {
        return None;
    }
    let t = cross(sub(b.0, a.0), db) / det;
    Some(add(a.0, scale(da, t)))
}

/// A number for a label: at most three decimals, no needless tail.
fn number(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The sketch's solved geometry seen on the sheet.
struct OnSheet<'a> {
    solved: &'a Solved,
    sketch: &'a ViewSketch,
    /// The view's map: its breaks closed.
    map: &'a ViewMap,
    /// Sheet millimetres per sketch millimetre.
    scale: f64,
}

impl OnSheet<'_> {
    /// A point of the sketch on the sheet.
    fn at(&self, p: P2) -> P2 {
        self.map.at(self.sketch.to_view(p))
    }

    /// Whether a point of the sketch lies in a part the view's breaks
    /// leave out (mitcad#6318).
    fn removed(&self, p: P2) -> bool {
        removed(self.map, self.sketch.to_view(p))
    }

    /// Whether everything `refs` names lies in what the breaks leave out:
    /// there is then nothing on the sheet to mark.
    fn all_removed(&self, refs: &[Ref]) -> bool {
        !self.map.breaks.is_empty()
            && !refs.is_empty()
            && refs.iter().all(|r| match r {
                Ref::Curve(id) => self.pieces(*id).is_some_and(|p| p.is_empty()),
                Ref::Point(_) | Ref::Mid(_) | Ref::Tip(_) => {
                    self.anchor(*r).is_some_and(|p| self.removed(p))
                }
            })
    }

    /// What the view's breaks leave of a curve, in view coordinates; None
    /// for a curve of another kind than a line, a circle and an arc.
    fn pieces(&self, id: EntityUid) -> Option<Vec<ViewCurve>> {
        let item = item_of(self.sketch, self.curve(id)?, SketchPen::default())?;
        Some(pieces(&item, self.map))
    }

    fn curve(&self, id: EntityUid) -> Option<&Curve2> {
        self.solved.curves.get(&id)
    }

    fn line(&self, id: EntityUid) -> Option<(P2, P2)> {
        match self.curve(id)? {
            Curve2::Line { a, b } => Some((*a, *b)),
            _ => None,
        }
    }

    /// A circle's or an arc's centre and radius.
    fn round(&self, id: EntityUid) -> Option<(P2, f64)> {
        match self.curve(id)? {
            Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
                Some((*center, *radius))
            }
            _ => None,
        }
    }

    /// The point a reference stands at in the sketch: a point, a curve's
    /// middle, a whole circle's rim at 45°.
    fn anchor(&self, r: Ref) -> Option<P2> {
        match r {
            Ref::Point(id) => self.solved.points.get(&id).copied(),
            Ref::Mid(id) => self.curve(id)?.middle(),
            // A handle's tip (mitcad#6707).
            Ref::Tip(h) => handle_tip(&self.solved.fit_handles, h),
            Ref::Curve(id) => {
                let curve = self.curve(id)?;
                match curve {
                    Curve2::Circle { center, radius, .. } => Some(add(
                        *center,
                        [radius * FRAC_PI_4.cos(), radius * FRAC_PI_4.sin()],
                    )),
                    _ => curve.middle().or_else(|| {
                        let (t0, t1) = curve.domain();
                        Some(curve.point((t0 + t1) / 2.0))
                    }),
                }
            }
        }
    }

    /// A direction of the sketch as an angle on the sheet: turned with the
    /// sketch, the same on every side of a break.
    fn angle(&self, direction: P2) -> f64 {
        let along = unit(direction).unwrap_or([1.0, 0.0]);
        angle_of(sub(
            self.sketch.to_view(along),
            self.sketch.to_view([0.0, 0.0]),
        ))
    }

    fn point(&self, p: P2) -> Value {
        json!(self.at(p))
    }

    fn linear(&self, a: P2, b: P2, direction: P2) -> Value {
        json!({"type": "linear", "a": self.point(a), "b": self.point(b),
               "angle": self.angle(direction)})
    }

    /// The angle about `center` from the direction `from` turning
    /// counter-clockwise by `sweep` (radians, the sketch's sense), its
    /// objects `reach` (sketch mm) from it.
    fn angular(&self, center: P2, from: P2, sweep: f64, reach: f64) -> Value {
        // The view's map and the sketch's turn keep the sense of turning.
        json!({"type": "angular", "center": self.point(center),
               "start": self.angle(from), "sweep": sweep,
               "reach": reach.max(1e-6) * self.scale})
    }

    /// What a dimension measures, as the sheet shows it; None for a kind
    /// the overlay does not draw.
    fn shape(&self, kind: &DimensionKind, measured: Option<f64>) -> Option<Value> {
        match kind {
            DimensionKind::Distance { a, b } => {
                let (pa, pb) = (self.anchor(*a)?, self.anchor(*b)?);
                Some(self.linear(pa, pb, sub(pb, pa)))
            }
            DimensionKind::HorizontalDistance { a, b, .. } => {
                Some(self.linear(self.anchor(*a)?, self.anchor(*b)?, [1.0, 0.0]))
            }
            DimensionKind::VerticalDistance { a, b, .. } => {
                Some(self.linear(self.anchor(*a)?, self.anchor(*b)?, [0.0, 1.0]))
            }
            DimensionKind::PointLineDistance { point, line } => {
                let p = self.anchor(*point)?;
                let (a, b) = self.line(*line)?;
                let f = foot(p, a, b);
                let d = sub(b, a);
                Some(self.linear(p, f, [-d[1], d[0]]))
            }
            DimensionKind::LineDistance { a, b } => {
                let (a0, a1) = self.line(*a)?;
                let (b0, b1) = self.line(*b)?;
                let p = scale(add(a0, a1), 0.5);
                let f = foot(p, b0, b1);
                let d = sub(a1, a0);
                Some(self.linear(p, f, [-d[1], d[0]]))
            }
            DimensionKind::Length { line } => {
                let (a, b) = self.line(*line)?;
                Some(self.linear(a, b, sub(b, a)))
            }
            DimensionKind::TangentDistance { circle, line, .. } => {
                let (center, radius) = self.round(*circle)?;
                let (a, b) = self.line(*line)?;
                let f = foot(center, a, b);
                let towards = unit(sub(f, center)).unwrap_or([0.0, -1.0]);
                let near = add(center, scale(towards, radius));
                Some(self.linear(near, f, towards))
            }
            DimensionKind::ConcentricDistance { a, b } => {
                let (center, ra) = self.round(*a)?;
                let (_, rb) = self.round(*b)?;
                let along = [FRAC_PI_4.cos(), FRAC_PI_4.sin()];
                Some(self.linear(
                    add(center, scale(along, ra)),
                    add(center, scale(along, rb)),
                    along,
                ))
            }
            DimensionKind::Angle { a, b, .. } => {
                let la = self.line(*a)?;
                let lb = self.line(*b)?;
                let center = meet(la, lb)
                    .unwrap_or_else(|| scale(add(add(la.0, la.1), add(lb.0, lb.1)), 0.25));
                // Each line's ray from the centre towards its far end.
                let ray = |(p, q): (P2, P2)| {
                    if norm(sub(q, center)) >= norm(sub(p, center)) {
                        sub(q, p)
                    } else {
                        sub(p, q)
                    }
                };
                let (ra, mut rb) = (ray(la), ray(lb));
                let mut sweep = cross(ra, rb).atan2(dot(ra, rb));
                // The angle the dimension holds, not its supplement.
                if let Some(m) = measured
                    && (sweep.abs() - m).abs() > (std::f64::consts::PI - sweep.abs() - m).abs()
                {
                    rb = scale(rb, -1.0);
                    sweep = cross(ra, rb).atan2(dot(ra, rb));
                }
                let reach = [la.0, la.1, lb.0, lb.1]
                    .iter()
                    .map(|p| norm(sub(*p, center)))
                    .fold(0.0, f64::max);
                Some(self.angular(center, ra, sweep, reach))
            }
            DimensionKind::Radius { curve } | DimensionKind::Diameter { curve } => {
                let (center, radius) = self.round(*curve)?;
                Some(json!({"type": "round", "center": self.point(center),
                            "radius": radius * self.scale,
                            "diameter": matches!(kind, DimensionKind::Diameter { .. })}))
            }
            DimensionKind::ArcLength { arc } | DimensionKind::ArcAngle { arc } => {
                match self.curve(*arc)? {
                    Curve2::Arc {
                        center,
                        radius,
                        start,
                        end,
                    } => Some(self.angular(
                        *center,
                        [start.cos(), start.sin()],
                        end - start,
                        *radius,
                    )),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// A curve's outlines on the sheet as flat points: one, or one for
    /// each piece the view's breaks leave of it.
    fn outlines(&self, id: EntityUid) -> Vec<Vec<f64>> {
        if self.map.breaks.is_empty() {
            return self.outline(id).into_iter().collect();
        }
        let flat =
            |points: &[P2]| -> Vec<f64> { points.iter().flat_map(|p| self.map.at(*p)).collect() };
        self.pieces(id)
            .unwrap_or_default()
            .iter()
            .filter_map(|piece| match piece {
                ViewCurve::Line(a, b) => Some(flat(&[*a, *b])),
                // Whole on one side of the breaks.
                ViewCurve::Arc { .. } => self.outline(id),
                ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                    Some(flat(points))
                }
            })
            .collect()
    }

    /// A curve's outline on the sheet as flat points.
    fn outline(&self, id: EntityUid) -> Option<Vec<f64>> {
        let curve = self.curve(id)?;
        let (t0, t1) = curve.domain();
        let mut points = curve.sample(t0, t1);
        if points.len() > OUTLINE_PIECES + 1 {
            let step = points.len() as f64 / OUTLINE_PIECES as f64;
            let last = *points.last()?;
            points = (0..OUTLINE_PIECES)
                .map(|k| points[(k as f64 * step) as usize])
                .chain(std::iter::once(last))
                .collect();
        }
        if points.len() < 2 {
            return None;
        }
        Some(points.iter().flat_map(|p| self.at(*p)).collect())
    }
}

/// The state a constraint or a dimension is drawn in.
fn state_of(solved: &Solved, id: mitcad_model::sketch::ConstraintUid) -> Option<&'static str> {
    let item = SolverItem::Constraint(id);
    if solved
        .status
        .conflicts
        .iter()
        .any(|set| set.contains(&item))
    {
        Some("conflicting")
    } else if solved.status.redundant.contains(&item) {
        Some("redundant")
    } else {
        None
    }
}

/// A constraint's kind as the sketch names it (`horizontal`, `parallel`).
fn kind_name<T: serde::Serialize>(kind: &T) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

/// A dimension's label and the expression its editor starts with.
fn label(value: Option<&str>, measured: Option<f64>, angular: bool) -> (String, String) {
    let shown = measured.map(|m| {
        if angular {
            format!("{}°", number(m.to_degrees()))
        } else {
            number(m)
        }
    });
    match value {
        Some(text) => {
            let plain = text.trim();
            let label = match &shown {
                // A value written with names shows what it gives too.
                Some(shown) if plain.chars().any(char::is_alphabetic) && !is_unit_only(plain) => {
                    format!("{plain} = {shown}")
                }
                Some(shown) => shown.clone(),
                None => plain.to_owned(),
            };
            (label, plain.to_owned())
        }
        None => {
            let shown = shown.unwrap_or_else(|| "?".to_owned());
            (format!("({shown})"), shown)
        }
    }
}

/// Whether a value is a number with at most a unit after it (`10 mm`,
/// `0.5 in`, `30 deg`).
fn is_unit_only(text: &str) -> bool {
    let number_end = text
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | ' ')))
        .unwrap_or(text.len());
    number_end > 0
        && text[number_end..]
            .trim()
            .chars()
            .all(|c| c.is_alphabetic() || c == '°')
}

/// The overlays of a solved drawing sketch (module docs): its `marks` and
/// its `free` curves. Without a solution (`solved` None) the marks are
/// empty and say that the sketch's constraints do not hold (`unmet` 1).
pub(super) fn overlays(
    sketch: &ViewSketch,
    solved: Option<&Solved>,
    map: &ViewMap,
) -> (Value, Value) {
    let Some(solved) = solved else {
        let marks = json!({"symbols_shown": true, "dynamic_shown": true, "symbols": [],
                           "dynamic": [], "groups": 1, "unmet": 1, "fully": 0});
        return (marks, json!([]));
    };
    let on = OnSheet {
        solved,
        sketch,
        map,
        scale: map.scale,
    };
    let mut symbols = Vec::new();
    for c in sketch.constraints.iter().filter(|c| c.active) {
        let kind = kind_name(&c.kind);
        let refs = match &c.kind {
            // A coincidence at its point.
            ConstraintKind::Coincident { point, .. }
            | ConstraintKind::SegmentCoincident { point, .. } => vec![*point],
            other => other.refs(),
        };
        let state = state_of(solved, c.id);
        let mut seen = BTreeSet::new();
        for r in refs {
            if !seen.insert(r.to_string()) {
                continue;
            }
            let Some(p) = on.anchor(r) else { continue };
            // Not in a part the view leaves out (mitcad#6318).
            if on.removed(p) {
                continue;
            }
            let mut symbol = json!({"constraint": c.id.to_string(), "kind": kind,
                                    "entity": r.to_string(), "at": on.point(p)});
            if let Some(state) = state {
                symbol["state"] = json!(state);
            }
            symbols.push(symbol);
        }
    }
    let mut dynamic = Vec::new();
    for d in sketch.dimensions.iter().filter(|d| d.active) {
        if on.all_removed(&d.kind.refs()) {
            continue;
        }
        let measured = measure_in(&d.kind, solved, &sketch.constraints);
        let Some(shape) = on.shape(&d.kind, measured) else {
            continue;
        };
        let (text, expression) = label(d.value.as_deref(), measured, d.kind.is_angular());
        let mut mark = json!({"constraint": d.id.to_string(), "kind": kind_name(&d.kind),
                              "name": d.id.to_string(), "expression": expression,
                              "text": text, "shape": shape,
                              "driven": d.value.is_none()});
        if let Some(t) = d.text {
            mark["text_at"] = on.point(t);
        }
        if let Some(state) = state_of(solved, d.id) {
            mark["state"] = json!(state);
        }
        dynamic.push(mark);
    }
    let own_curves = || {
        sketch
            .entities
            .iter()
            .filter(|e| !e.is_point() && !e.reference)
    };
    // Each curve's outlines: more than one where a break cuts it.
    let outlines: Vec<Vec<Vec<f64>>> = own_curves()
        .filter(|e| solved.status.fully_constrained.contains(&e.id))
        .map(|e| on.outlines(e.id))
        .filter(|o| !o.is_empty())
        .collect();
    let fully = outlines.len();
    let fully_constrained: Vec<Vec<f64>> = outlines.into_iter().flatten().collect();
    let free: Vec<String> = own_curves()
        .filter(|e| !solved.status.fully_constrained.contains(&e.id))
        .map(|e| Ref::Curve(e.id).to_string())
        .collect();
    let any = !sketch.constraints.is_empty() || !sketch.dimensions.is_empty();
    let marks = json!({
        "symbols_shown": true,
        "dynamic_shown": true,
        "symbols": symbols,
        "dynamic": dynamic,
        "fully": fully,
        "fully_constrained": fully_constrained,
        "groups": usize::from(any),
        "unmet": 0,
    });
    (marks, json!(free))
}

#[cfg(test)]
mod tests {
    use super::{is_unit_only, label, number};

    #[test]
    fn labels_show_the_value_and_keep_the_text_to_edit() {
        assert_eq!(number(10.0), "10");
        assert_eq!(number(12.34567), "12.346");
        assert_eq!(number(-0.0001), "0");
        assert!(is_unit_only("10 mm"));
        assert!(is_unit_only("0.5 in"));
        assert!(!is_unit_only("width / 2"));
        assert_eq!(
            label(Some("10 mm"), Some(10.0), false),
            ("10".to_owned(), "10 mm".to_owned())
        );
        assert_eq!(
            label(Some("width / 2"), Some(20.0), false),
            ("width / 2 = 20".to_owned(), "width / 2".to_owned())
        );
        assert_eq!(
            label(None, Some(std::f64::consts::FRAC_PI_2), true),
            ("(90°)".to_owned(), "90°".to_owned())
        );
    }
}
