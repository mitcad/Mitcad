// SPDX-License-Identifier: MIT
//! Widths and patterns chosen in a drawing's view for the lines of a
//! projected edge, of a body, or of the bodies an occurrence places
//! (mitcad#1546; reference/drawing-views.md, "Line styles in drawing views"): the command
//! `edit_drawing_line`, and the pens a view's choices give its lines when
//! the sheet is drawn. Lines left out of a view and lines in a color of
//! their own, several edges edited at once, and automatic centre marks
//! hidden one by one (mitcad#5933; reference/drawing-views.md, "Hidden
//! lines and center marks in drawing views"): `show_drawing_lines`,
//! `hide_drawing_center_mark`, `show_drawing_center_marks`.
//!
//! A view keeps its choices (`DrawingView::lines`) by the model's names: an
//! edge by its body (where an occurrence places it) and its topological
//! name, so that the choice follows the model as an annotation's pick does.
//! When the view is drawn, each chosen edge is found again by its name
//! (`Kernel::edge_geometry`), seen as the view sees it, and the projected
//! lines of its body that lie on it take its pen
//! (`mitcad_model_drawing::compose::LinePens`); the kernel's hidden-line
//! removal keeps no edge names, so the lines are matched by where they lie.
//! A chosen edge that is gone, or a body the view no longer shows, is a
//! warning of the view; the choice is kept.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_annotations::{edge_turns, placed_curve, points_turns, sampled_edge};
use super::drawings::{ListedBody, Shown};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Transform;
use mitcad_model_drawing::annotate::{self, AnnotationColor, PenPattern, PenWidth, SketchPen};
use mitcad_model_drawing::compose::{EdgeSeen, LineChoice, LinePens};
use mitcad_model_drawing::def::{Drawing, DrawingView, HiddenMark, LineStyle};
use mitcad_model_drawing::sheet::Pen;
use mitcad_model_drawing::{P2, ViewSpec};

/// How far (view mm) a projected line may lie from a chosen edge and be one
/// of its lines; a view projected from a triangulation allows its
/// deflection.
const LINE_TOLERANCE: f64 = 1e-3;

/// [`LINE_TOLERANCE`] of the lines of a projection made with `spec`, from a
/// triangulation when `polygonal`: as far as the quick path's lines may lie
/// (mitcad#1671).
pub(super) fn line_tolerance(spec: &ViewSpec, polygonal: bool) -> f64 {
    if polygonal {
        spec.quick_deviation()
            .unwrap_or(spec.deflection)
            .max(LINE_TOLERANCE)
    } else {
        LINE_TOLERANCE
    }
}

/// How far (sheet mm) from an automatic centre mark's or centreline's
/// line a point may lie and pick it (mitcad#5933), unless the command
/// gives its own `within`.
const MARK_WITHIN: f64 = 1.5;

/// `edit_drawing_line`: a width and a pattern for the lines of an edge, a
/// body or an occurrence in one view, their color and whether they are
/// drawn (mitcad#5933), or (`reset`) the view's own again; of several
/// edges at once with `edges`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditLineCommand {
    drawing: String,
    view: u32,
    /// A sheet point on the view: the edge a click there picks, and `of`
    /// what (its line, its body's lines, its occurrence's).
    #[serde(default)]
    at: Option<P2>,
    #[serde(default)]
    of: Option<LineOf>,
    /// Instead of `at`: what is named, as a pick names it.
    #[serde(default)]
    body: Option<BodyUid>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    edge: Option<EdgeName>,
    /// Instead of the above: several edges of the view, each by its body,
    /// occurrence and name, given the same choice in one undo step
    /// (mitcad#5933).
    #[serde(default)]
    edges: Vec<EdgeTarget>,
    #[serde(default)]
    width: Option<PenWidth>,
    #[serde(default)]
    pattern: Option<PenPattern>,
    /// Whether its lines are drawn (mitcad#5933).
    #[serde(default)]
    shown: Option<bool>,
    /// `auto` (the sheet's ink) or an annotation color (mitcad#5933).
    #[serde(default)]
    color: Option<String>,
    /// The view's own lines again: the choice removed.
    #[serde(default)]
    reset: bool,
}

/// One edge of `edit_drawing_line`'s `edges`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EdgeTarget {
    body: BodyUid,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    edge: EdgeName,
}

/// What of the edge picked at `at` a line style is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum LineOf {
    /// The edge's lines.
    #[default]
    Edge,
    /// Every line of its body.
    Body,
    /// Every line of the bodies its occurrence (a component placed in the
    /// view) places.
    Component,
}

/// `show_drawing_lines` and `show_drawing_center_marks` (mitcad#5933): a
/// view of a drawing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ViewOnlyCommand {
    drawing: String,
    view: u32,
}

/// `hide_drawing_center_mark` (mitcad#5933): one of a view's automatic
/// centre marks or centrelines, by a sheet point on it or by the circle's
/// edge or the round face it is drawn on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HideCenterMarkCommand {
    drawing: String,
    view: u32,
    #[serde(default)]
    at: Option<P2>,
    /// How far from `at` (sheet mm) its line may lie.
    #[serde(default)]
    within: Option<f64>,
    #[serde(default)]
    body: Option<BodyUid>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    edge: Option<EdgeName>,
    #[serde(default)]
    face: Option<FaceName>,
}

/// The `drawing_center_mark` query (mitcad#5933): the automatic centre
/// mark or centreline a view draws at a sheet point, for a menu to offer
/// Hide on it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CenterMarkQuery {
    drawing: String,
    view: u32,
    at: P2,
    #[serde(default)]
    within: Option<f64>,
}

/// The pen of a chosen width and pattern.
fn pen_of(line: &LineStyle) -> Pen {
    annotate::sketch_pen(SketchPen::new(line.width, line.pattern))
}

/// A line's color as a command gives it: `auto` (None) or an annotation
/// color's name.
fn color_of(text: &str) -> Result<Option<AnnotationColor>, ApiError> {
    if text == "auto" {
        return Ok(None);
    }
    AnnotationColor::ALL
        .into_iter()
        .find(|c| c.key() == text)
        .map(Some)
        .ok_or_else(|| {
            ApiError(format!(
                "a line's color is auto, red, yellow, green, cyan, blue, magenta or gray, not {text}"
            ))
        })
}

/// The choice whose look a new choice for `style`'s target starts from
/// (mitcad#5933: a line hidden or colored alone keeps its width and
/// pattern): of the choices that name more than it does, the closest (an
/// edge's body's, then its occurrences' from the deepest; an occurrence's
/// shallower occurrence's).
fn inherited<'l>(lines: &'l [LineStyle], style: &LineStyle) -> Option<&'l LineStyle> {
    match style.body {
        Some(body) => lines
            .iter()
            .filter(|l| l.edge.is_none() && !l.same_target(style))
            .filter_map(|l| l.rank(body, style.path()).map(|rank| (rank, l)))
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, l)| l),
        None => lines
            .iter()
            .filter(|l| {
                l.body.is_none()
                    && l.path().len() < style.path().len()
                    && style.path().starts_with(l.path())
            })
            .max_by_key(|l| l.path().len()),
    }
}

/// Whether the choice `line` names what `reset` (a body's or an
/// occurrence's) covers: an edge of the body, a body or a deeper occurrence
/// the occurrence places (mitcad#5933: Reset to View Style of Its Body or
/// Its Component brings their lines back).
fn covered_by(reset: &LineStyle, line: &LineStyle) -> bool {
    if reset.edge.is_some() || line.same_target(reset) {
        return false;
    }
    match line.body {
        Some(body) => reset.rank(body, line.path()).is_some(),
        None => reset.body.is_none() && line.path().starts_with(reset.path()),
    }
}

/// The document's methods of this module used across the api (mitcad#777).
pub(super) trait DrawingLinesOps<K: Kernel> {
    /// `edit_drawing_line`: one undo step (`Edit line in view 1 of
    /// Drawing1`, `Reset line in view 1 of Drawing1`; `Edit lines …`,
    /// `Reset lines …` for several edges; `Hide edge in view 1 of
    /// Drawing1`, `Show edge …` when edges are only left out or drawn
    /// again, mitcad#6952).
    fn edit_drawing_line(&mut self, c: EditLineCommand) -> Result<Value, ApiError>;

    /// `show_drawing_lines` (mitcad#5933, *Show All Lines*): every line a
    /// view's choices leave out drawn again, one undo step (`Show all lines
    /// in view 1 of Drawing1`); nothing to show changes nothing.
    fn show_drawing_lines(&mut self, c: ViewOnlyCommand) -> Result<Value, ApiError>;

    /// `hide_drawing_center_mark` (mitcad#5933): one automatic centre mark
    /// or centreline of a view not drawn, one undo step (`Hide center mark
    /// in view 1 of Drawing1`).
    fn hide_drawing_center_mark(&mut self, c: HideCenterMarkCommand) -> Result<Value, ApiError>;

    /// `show_drawing_center_marks` (mitcad#5933, *Show All Center
    /// Marks*): the automatic centre marks and centrelines hidden one by
    /// one drawn again, one undo step (`Show all center marks in view 1 of
    /// Drawing1`); none hidden changes nothing.
    fn show_drawing_center_marks(&mut self, c: ViewOnlyCommand) -> Result<Value, ApiError>;

    /// The `drawing_center_mark` query (mitcad#5933): `drawing`, `view`
    /// and `mark` (as `hide_drawing_center_mark` would keep it; null where
    /// the view draws no automatic mark there or its Center Marks is off).
    fn drawing_center_mark_json(&self, q: &CenterMarkQuery) -> Result<Value, ApiError>;

    /// The pens a view's choices give its lines (`shown`: the bodies it
    /// projected, in order; `listed`: every body of its subject when it
    /// alone hides some, mitcad#6258; `polygonal`: projected from a
    /// triangulation), with a warning for each choice it cannot find.
    fn line_pens(
        &self,
        view: &DrawingView,
        shown: &[Shown],
        listed: &[ListedBody],
        spec: &ViewSpec,
        polygonal: bool,
    ) -> (LinePens, Vec<String>);
}

/// A drawing with a view, refused on a cut sheet: the drawing, the view's
/// sheet and its index on it.
fn view_of(old: &Drawing, view: u32) -> Result<(usize, usize), ApiError> {
    if old.cut_sheet.is_some() {
        return Err(ApiError(format!(
            "{} is a cut sheet: its parts' lines are cut lines",
            old.name
        )));
    }
    let (si, _) = old
        .find_view(view)
        .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, view)))?;
    let i = old.sheets[si]
        .view_index(view)
        .expect("the view is on its sheet");
    Ok((si, i))
}

impl<K: Kernel> DrawingLinesOps<K> for Document<K> {
    fn edit_drawing_line(&mut self, c: EditLineCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, vi) = view_of(&old, c.view)?;
        let evaluated = self.evaluate_views(&old, si);
        let several = !c.edges.is_empty();
        // What the choice is for: each target's body, occurrence and edge.
        let targets: Vec<(Option<BodyUid>, Option<OccurrencePath>, Option<EdgeName>)> = if several {
            if c.at.is_some()
                || c.of.is_some()
                || c.body.is_some()
                || c.occurrence.is_some()
                || c.edge.is_some()
            {
                return Err(ApiError(
                    "several edges are given by `edges` alone, not with `at`, `of`, `body`, \
                         `occurrence` or `edge`"
                        .to_owned(),
                ));
            }
            c.edges
                .iter()
                .map(|e| {
                    (
                        Some(e.body),
                        e.occurrence.clone().filter(|p| !p.is_empty()),
                        Some(e.edge.clone()),
                    )
                })
                .collect()
        } else {
            match c.at {
                Some(at) => {
                    if c.body.is_some() || c.occurrence.is_some() || c.edge.is_some() {
                        return Err(ApiError(
                            "a line is given by `at` or by `body`, `occurrence` and `edge`, \
                                 not both"
                                .to_owned(),
                        ));
                    }
                    let seen = self
                        .view_at(&old, si, &evaluated, c.view)
                        .map_err(ApiError)?;
                    let pick = self.line_pick_at(&seen, at).ok_or_else(|| {
                        ApiError(format!(
                            "no edge of view {} at {:.2}, {:.2}",
                            c.view, at[0], at[1]
                        ))
                    })?;
                    let occurrence = pick.occurrence.clone().filter(|p| !p.is_empty());
                    vec![match c.of.unwrap_or_default() {
                        LineOf::Edge => (Some(pick.body), occurrence, pick.edge.clone()),
                        LineOf::Body => (Some(pick.body), occurrence, None),
                        LineOf::Component => {
                            if occurrence.is_none() {
                                return Err(ApiError(format!(
                                    "the body {} lies in no component of the view: choose \
                                         the body",
                                    pick.body
                                )));
                            }
                            (None, occurrence, None)
                        }
                    }]
                }
                None => {
                    if c.of.is_some() {
                        return Err(ApiError("`of` goes with `at`".to_owned()));
                    }
                    vec![(
                        c.body,
                        c.occurrence.clone().filter(|p| !p.is_empty()),
                        c.edge.clone(),
                    )]
                }
            }
        };
        let color = c.color.as_deref().map(color_of).transpose()?;
        let look_given = c.width.is_some() || c.pattern.is_some() || color.is_some();
        let given = look_given || c.shown.is_some();
        // Hide Edge and Show Edge… (mitcad#6952): only whether edges are
        // drawn.
        let many = targets.len() > 1;
        let visibility = c
            .shown
            .filter(|_| !look_given && targets.iter().all(|(_, _, edge)| edge.is_some()));
        if c.reset && given {
            return Err(ApiError(
                "a reset takes no width, pattern, color or visibility: the view's own lines \
                 come back"
                    .to_owned(),
            ));
        }
        if !c.reset && !given {
            return Err(ApiError(
                "give the line's width or pattern, its color or whether it is shown, or reset it"
                    .to_owned(),
            ));
        }
        // What is named must be in the view: a body it shows (where the
        // occurrence places it), its edge, or an occurrence of its bodies.
        let shown: Vec<&Shown> = evaluated
            .view_shown
            .get(&c.view)
            .map(|own| own.iter().filter_map(|k| evaluated.shown.get(*k)).collect())
            .unwrap_or_default();
        let mut changed = old.clone();
        let lines = &mut changed.sheets[si].views[vi].lines;
        let mut answers: Vec<Value> = Vec::new();
        for (body, occurrence, edge) in targets {
            let mut style = LineStyle {
                body,
                occurrence,
                edge,
                width: PenWidth::Thick,
                pattern: PenPattern::Continuous,
                shown: true,
                color: None,
                plain: true,
            };
            style.check().map_err(ApiError)?;
            let existing = lines.iter().position(|l| l.same_target(&style));
            if c.reset {
                if let Some(k) = existing {
                    lines.remove(k);
                }
                // Its body's or its component's lines all back
                // (mitcad#5933).
                for line in lines.iter_mut().filter(|l| covered_by(&style, l)) {
                    line.shown = true;
                }
                answers.push(Value::Null);
                continue;
            }
            if !shown.iter().any(|s| style.rank(s.body, &s.path).is_some()) {
                // In plain words, the ids for agents (mitcad#1612).
                return Err(ApiError(
                    notice::FeatureError::new(format!(
                        "the view does not show {}",
                        style.target_words()
                    ))
                    .with_detail(format!(
                        "view {} does not show {}",
                        c.view,
                        style.target_text()
                    ))
                    .text(),
                ));
            }
            if let (Some(body), Some(edge)) = (style.body, &style.edge) {
                // On a Flat Pattern view, an edge of its developed solid
                // (mitcad#2280).
                let shape = shown
                    .iter()
                    .find(|s| s.body == body && s.path.as_slice() == style.path())
                    .and_then(|s| self.shown_shape(s).ok())
                    .or_else(|| self.body_shape(body).cloned())
                    .ok_or_else(|| {
                        ApiError(
                            notice::FeatureError::new("the body is gone")
                                .with_detail(format!("the body {body} is gone"))
                                .text(),
                        )
                    })?;
                self.kernel().edge_geometry(&shape, edge).map_err(|_| {
                    ApiError(
                        notice::FeatureError::new("the body has no such edge")
                            .at(notice::NoticePlace::edge(edge.to_string())
                                .in_body(&body.to_string()))
                            .with_detail(format!("the body {body} has no edge {edge}"))
                            .text(),
                    )
                })?;
            }
            // A choice kept keeps what is not given; a new one starts as
            // its lines are drawn (mitcad#5933).
            let from = match existing {
                Some(k) => Some(&lines[k]),
                None => inherited(lines, &style),
            };
            if let Some(from) = from {
                style.width = from.width;
                style.pattern = from.pattern;
                style.color = from.color;
                style.plain = from.plain;
                if existing.is_some() {
                    style.shown = from.shown;
                }
            }
            style.width = c.width.unwrap_or(style.width);
            style.pattern = c.pattern.unwrap_or(style.pattern);
            style.shown = c.shown.unwrap_or(style.shown);
            if let Some(color) = color {
                style.color = color;
            }
            style.plain &= !look_given;
            // An edge drawn again that was only hidden, with nothing else
            // hiding it, needs no choice (mitcad#6952): its lines are its
            // body's or the view's.
            if style.plain
                && style.shown
                && style.edge.is_some()
                && inherited(lines, &style).is_none_or(|l| l.shown)
            {
                if let Some(k) = existing {
                    lines.remove(k);
                }
                answers.push(Value::Null);
                continue;
            }
            answers.push(json!(style));
            match existing {
                Some(k) => lines[k] = style,
                None => lines.push(style),
            }
        }
        if changed != old {
            let step = match (visibility, c.reset, several) {
                (Some(false), ..) if many => {
                    format!("Hide edges in view {} of {}", c.view, old.name)
                }
                (Some(false), ..) => format!("Hide edge in view {} of {}", c.view, old.name),
                (Some(true), ..) if many => {
                    format!("Show edges in view {} of {}", c.view, old.name)
                }
                (Some(true), ..) => format!("Show edge in view {} of {}", c.view, old.name),
                (None, false, false) => format!("Edit line in view {} of {}", c.view, old.name),
                (None, true, false) => format!("Reset line in view {} of {}", c.view, old.name),
                (None, false, true) => format!("Edit lines in view {} of {}", c.view, old.name),
                (None, true, true) => format!("Reset lines in view {} of {}", c.view, old.name),
            };
            self.set_drawing(old.uid, step, changed)?;
        }
        if several {
            return Ok(json!({"drawing": old.uid, "view": c.view, "lines": answers}));
        }
        let line = answers.into_iter().next().unwrap_or(Value::Null);
        Ok(json!({"drawing": old.uid, "view": c.view, "line": line}))
    }

    fn show_drawing_lines(&mut self, c: ViewOnlyCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, vi) = view_of(&old, c.view)?;
        let mut changed = old.clone();
        let mut count = 0;
        for line in changed.sheets[si].views[vi]
            .lines
            .iter_mut()
            .filter(|l| !l.shown)
        {
            line.shown = true;
            count += 1;
        }
        if count > 0 {
            self.set_drawing(
                old.uid,
                format!("Show all lines in view {} of {}", c.view, old.name),
                changed,
            )?;
        }
        Ok(json!({"drawing": old.uid, "view": c.view, "shown": count}))
    }

    fn hide_drawing_center_mark(&mut self, c: HideCenterMarkCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, vi) = view_of(&old, c.view)?;
        if !old.sheets[si].views[vi].center_marks {
            return Err(ApiError(
                "the view draws no automatic center marks: its Center Marks is off".to_owned(),
            ));
        }
        let mark = match c.at {
            Some(at) => {
                if c.body.is_some()
                    || c.occurrence.is_some()
                    || c.edge.is_some()
                    || c.face.is_some()
                {
                    return Err(ApiError(
                        "a center mark is given by `at` or by `body` with its `edge` or `face`, \
                         not both"
                            .to_owned(),
                    ));
                }
                let within = c.within.unwrap_or(MARK_WITHIN);
                if !(within.is_finite() && within > 0.0) {
                    return Err(ApiError("`within` is a distance above 0".to_owned()));
                }
                let evaluated = self.evaluate_views(&old, si);
                let seen = self
                    .view_at(&old, si, &evaluated, c.view)
                    .map_err(ApiError)?;
                self.automatic_mark_at(&seen, at, within).ok_or_else(|| {
                    ApiError(
                        notice::FeatureError::new(
                            "no automatic center mark or centerline of the view lies there",
                        )
                        .with_detail(format!(
                            "no automatic center mark of view {} at {:.2}, {:.2}",
                            c.view, at[0], at[1]
                        ))
                        .text(),
                    )
                })?
            }
            None => {
                let body = c.body.ok_or_else(|| {
                    ApiError(
                        "give a point on the center mark, or its body with its edge or face"
                            .to_owned(),
                    )
                })?;
                HiddenMark {
                    body,
                    occurrence: c.occurrence.clone().filter(|p| !p.is_empty()),
                    edge: c.edge.clone(),
                    face: c.face.clone(),
                }
            }
        };
        mark.check().map_err(ApiError)?;
        let mut changed = old.clone();
        let hidden = &mut changed.sheets[si].views[vi].hidden_marks;
        if !hidden.contains(&mark) {
            hidden.push(mark.clone());
            self.set_drawing(
                old.uid,
                format!("Hide center mark in view {} of {}", c.view, old.name),
                changed,
            )?;
        }
        Ok(json!({"drawing": old.uid, "view": c.view, "mark": mark}))
    }

    fn show_drawing_center_marks(&mut self, c: ViewOnlyCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, vi) = view_of(&old, c.view)?;
        let mut changed = old.clone();
        let count = std::mem::take(&mut changed.sheets[si].views[vi].hidden_marks).len();
        if count > 0 {
            self.set_drawing(
                old.uid,
                format!("Show all center marks in view {} of {}", c.view, old.name),
                changed,
            )?;
        }
        Ok(json!({"drawing": old.uid, "view": c.view, "shown": count}))
    }

    fn drawing_center_mark_json(&self, q: &CenterMarkQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&q.drawing)?;
        let (si, vi) = view_of(drawing, q.view)?;
        let within = q.within.unwrap_or(MARK_WITHIN);
        if !(within.is_finite() && within > 0.0) {
            return Err(ApiError("`within` is a distance above 0".to_owned()));
        }
        let mut mark = None;
        if drawing.sheets[si].views[vi].center_marks {
            let evaluated = self.evaluate_views(drawing, si);
            if let Ok(seen) = self.view_at(drawing, si, &evaluated, q.view) {
                mark = self.automatic_mark_at(&seen, q.at, within);
            }
        }
        Ok(json!({"drawing": drawing.uid, "view": q.view, "mark": mark}))
    }

    fn line_pens(
        &self,
        view: &DrawingView,
        shown: &[Shown],
        listed: &[ListedBody],
        spec: &ViewSpec,
        polygonal: bool,
    ) -> (LinePens, Vec<String>) {
        let mut pens = LinePens {
            tolerance: line_tolerance(spec, polygonal),
            // A revolved cross-section in narrow lines (mitcad#4013).
            narrow: view.kind.is_revolved(),
            ..LinePens::default()
        };
        let mut warnings = Vec::new();
        if view.lines.is_empty() {
            return (pens, warnings);
        }
        // A choice's pen, its color and whether its lines are drawn
        // (mitcad#5933).
        let choice_of = |line: &LineStyle| LineChoice {
            pen: pen_of(line),
            color: line.color,
            shown: line.shown,
            plain: line.plain,
        };
        // Each body's pen: of the choices that name it, the closest (the
        // body's own, then its deepest occurrence's).
        for (i, s) in shown.iter().enumerate() {
            let best = view
                .lines
                .iter()
                .filter(|l| l.edge.is_none())
                .filter_map(|l| l.rank(s.body, &s.path).map(|rank| (rank, l)))
                .min_by_key(|(rank, _)| *rank);
            if let Some((_, line)) = best {
                pens.bodies.push((i, choice_of(line)));
            }
        }
        for line in view.lines.iter().filter(|l| l.edge.is_none()) {
            // Of what the view alone hides (mitcad#6258): kept, not lost.
            if !shown
                .iter()
                .chain(listed.iter().map(|l| &l.shown))
                .any(|s| line.rank(s.body, &s.path).is_some())
            {
                warnings.push(
                    notice::FeatureError::new(format!(
                        "the view no longer shows {}: its line style is kept",
                        line.target_words()
                    ))
                    .with_detail(format!(
                        "the view no longer shows {}: its line style is kept",
                        line.target_text()
                    ))
                    .text(),
                );
            }
        }
        // Each edge's lines: those of its body that lie on it as the view
        // sees it now.
        for line in &view.lines {
            let (Some(body), Some(edge)) = (line.body, &line.edge) else {
                continue;
            };
            // An edge only hidden (mitcad#6952) loses nothing when it goes:
            // no warning, and hidden still when it comes back.
            let only_hidden = line.plain && !line.shown;
            let Some(i) = shown
                .iter()
                .position(|s| s.body == body && s.path.as_slice() == line.path())
            else {
                if only_hidden
                    || listed
                        .iter()
                        .any(|l| l.shown.body == body && l.shown.path.as_slice() == line.path())
                {
                    continue;
                }
                warnings.push(
                    notice::FeatureError::new(format!(
                        "the view no longer shows {}: its line style is kept",
                        line.target_words()
                    ))
                    .with_detail(format!(
                        "the view no longer shows {}: its line style is kept",
                        line.target_text()
                    ))
                    .text(),
                );
                continue;
            };
            // Of a Flat Pattern's developed solid on its view (mitcad#2280).
            let shape = self.shown_shape(&shown[i]).ok();
            let curve = shape
                .as_ref()
                .and_then(|shape| self.kernel().edge_geometry(shape, edge).ok());
            let (Some(shape), Some(curve)) = (shape, curve) else {
                if !only_hidden {
                    warnings.push(format!(
                        "{} is gone: its line style is kept",
                        line.target_text()
                    ));
                }
                continue;
            };
            let placed = placed_curve(&curve, &shown[i].transform);
            // Every line of an edge that is no line and no circle by the
            // points along it (mitcad#6952: a closed one, one hidden in
            // part, an arc it lies on), by its ends where the kernel samples
            // none.
            let along = match &placed {
                CurveGeometry::Other { .. } => sampled_edge(self.kernel(), &shape, edge),
                _ => Vec::new(),
            };
            // On an angled section, where each leg that shows it draws it
            // (mitcad#6999); a body left whole where it lies.
            let whole = spec.uncut.contains(&i);
            for points in &along {
                let lying: Vec<Vec3> = points
                    .iter()
                    .map(|p| shown[i].transform.apply_point(*p))
                    .collect();
                let turns = if whole {
                    vec![Transform::IDENTITY]
                } else {
                    points_turns(spec, &lying)
                };
                for turn in turns {
                    let seen = lying
                        .iter()
                        .map(|p| spec.project(turn.apply_point(*p)))
                        .collect();
                    pens.edges.push((i, EdgeSeen::Along(seen), choice_of(line)));
                }
            }
            if !along.is_empty() {
                continue;
            }
            let turns = if whole {
                vec![Transform::IDENTITY]
            } else {
                edge_turns(spec, &placed)
            };
            for turn in turns {
                let placed = placed_curve(&placed, &turn);
                let seen = match &placed {
                    CurveGeometry::Other { start, end, .. } => {
                        EdgeSeen::Ends(spec.project(*start), spec.project(*end))
                    }
                    _ => {
                        match annotate::seen_curve(
                            &placed,
                            None,
                            |p| spec.project(p),
                            spec.toward_eye,
                        ) {
                            Ok(seen) => EdgeSeen::Seen(seen),
                            Err(_) => continue,
                        }
                    }
                };
                pens.edges.push((i, seen, choice_of(line)));
            }
        }
        (pens, warnings)
    }
}
