// SPDX-License-Identifier: MIT
//! Base views that no longer show all of what they stand for (mitcad#3649,
//! GitHub mitcad/Mitcad#1244; reference/drawing-views.md, "Out-of-date views"): the
//! drawing query's `out_of_date`, `missing` and `gone` of a view, the
//! sheets' and the `drawings` query's summaries, the scopes the commands
//! record, and the review marks an export draws when asked to
//! (`include_view_warnings`).
//!
//! A view placed with the whole component records the bodies shown then
//! and keeps them (mitcad#1293); its scope ([`SubjectScope`],
//! `review_def`) remembers what else the component held and what was
//! taken out of the view on purpose, so that a placement added to the
//! component since can be told apart: it is `missing`. Its recorded bodies
//! or occurrences deleted since are `gone` (the view's warnings say so as
//! before). Nothing here changes a view: it keeps what it records until it
//! is edited or updated (Update from Model).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::drawings::{Evaluated, path_from};
use mitcad_model::Document;
use mitcad_model::exchange::BodyKind;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{AnnotationColor, group_bounds};
use mitcad_model_drawing::compose::Bounds;
use mitcad_model_drawing::def::{Drawing, DrawingSheet, DrawingView, Subject, SubjectBody};
use mitcad_model_drawing::review_def::{self, Placed, SubjectScope};
use mitcad_model_drawing::sheet::{Anchor, Group, Item, Pen, Sheet, text_width};

/// A recorded body of a view that is gone: the body, or the occurrence
/// that placed it.
pub(super) struct Gone {
    pub(super) body: SubjectBody,
    /// Its occurrence is gone (else the body is).
    pub(super) occurrence: bool,
}

/// What a view of recorded bodies (a base view, or a section without a
/// parent) shows of what it stands for.
pub(super) struct ViewReview {
    /// Its scope's key (`component`, `chosen`), none for a view of a design
    /// file written before scopes.
    pub(super) scope: Option<&'static str>,
    /// Warn When View Is Out of Date: on unless a whole component's view
    /// turned it off.
    pub(super) warn: bool,
    /// The placements added since it was recorded that the 3D view shows
    /// and that were not taken out of it on purpose: what Update from Model
    /// would add.
    pub(super) missing: Vec<Placed>,
    /// Its recorded bodies and occurrences that are gone.
    pub(super) gone: Vec<Gone>,
    /// Hidden on the sheet (mitcad#2620): reported, not marked.
    pub(super) hidden: bool,
}

impl ViewReview {
    pub(super) fn out_of_date(&self) -> bool {
        !self.missing.is_empty() || !self.gone.is_empty()
    }

    /// Whether the sheet, its tab and the view's panel say so.
    pub(super) fn marked(&self) -> bool {
        self.warn && !self.hidden && self.out_of_date()
    }
}

/// The placements of a drawing's component, none when it is not placed.
pub(super) fn live<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Vec<Placed> {
    doc.component_placements(component).unwrap_or_default()
}

/// What a view of recorded bodies shows of what it stands for; none for
/// other views (an occurrence's follows it, a Flat Pattern is one body).
pub(super) fn view_review<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    live: &[Placed],
    view: &DrawingView,
) -> Option<ViewReview> {
    let Some(Subject::Bodies { bodies }) = &view.subject else {
        return None;
    };
    // Empty bodies show nothing, so they are not missing.
    let empty = |p: &Placed| {
        doc.body_shape(p.body)
            .is_some_and(|shape| matches!(doc.kernel().body_kind(shape), Ok(BodyKind::Empty)))
    };
    let missing = match &view.scope {
        Some(scope) => review_def::new_placements(bodies, scope, live)
            .into_iter()
            // What the view alone hides is not missing (mitcad#6258).
            .filter(|p| !empty(p) && !view.hides(p.body, &p.path))
            .collect(),
        None => Vec::new(),
    };
    let assembly = doc.assembly();
    let mut gone: Vec<Gone> = Vec::new();
    for b in bodies {
        // Hidden in the view, it is not missed when it is gone (mitcad#6258).
        if view.hides_recorded(b) {
            continue;
        }
        if live.iter().any(|p| review_def::covers(b, p.body, &p.path)) {
            continue;
        }
        match &b.occurrence {
            // A body no occurrence places is drawn where it is.
            None if doc.body_shape(b.body).is_some() => {}
            Some(o) if !o.is_empty() && !path_from(assembly, component, &o.0) => {
                gone.push(Gone {
                    body: b.clone(),
                    occurrence: true,
                });
            }
            _ => gone.push(Gone {
                body: b.clone(),
                occurrence: false,
            }),
        }
    }
    Some(ViewReview {
        scope: view.scope.as_ref().map(SubjectScope::key),
        warn: view.scope.as_ref().is_none_or(|s| match s {
            SubjectScope::Component { warn, .. } => *warn,
            SubjectScope::Chosen => true,
        }),
        missing,
        gone,
        hidden: view.hidden,
    })
}

/// What each view of recorded bodies of a drawing shows of what it stands
/// for, by view id (unique in the drawing): its component's placements
/// worked out once.
pub(super) fn drawing_reviews<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
) -> BTreeMap<u32, ViewReview> {
    if drawing.cut_sheet.is_some() {
        return BTreeMap::new();
    }
    let subjects: Vec<&DrawingView> = drawing
        .sheets
        .iter()
        .flat_map(|s| &s.views)
        .filter(|v| matches!(v.subject, Some(Subject::Bodies { .. })))
        .collect();
    if subjects.is_empty() {
        return BTreeMap::new();
    }
    let live = live(doc, drawing.component);
    subjects
        .into_iter()
        .filter_map(|v| view_review(doc, drawing.component, &live, v).map(|r| (v.id, r)))
        .collect()
}

fn subject_body_json(b: &SubjectBody) -> Value {
    json!({"body": b.body, "occurrence": b.occurrence.as_ref().map(ToString::to_string)})
}

/// A view's review in the drawing query: its scope (`component`, `chosen`,
/// null), Warn When View Is Out of Date, whether it is out of date, the
/// placements it does not show (`missing`, each `{body, occurrence}`) and
/// its recorded bodies or occurrences that are gone (`gone`, with
/// `what`: `body` or `occurrence`).
pub(super) fn review_fields(value: &mut Value, review: &ViewReview) {
    value["scope"] = json!(review.scope);
    value["warn_out_of_date"] = json!(review.warn);
    value["out_of_date"] = json!(review.out_of_date());
    value["missing"] = json!(
        review
            .missing
            .iter()
            .map(|p| subject_body_json(&p.subject_body()))
            .collect::<Vec<_>>()
    );
    value["gone"] = json!(
        review
            .gone
            .iter()
            .map(|g| {
                let mut row = subject_body_json(&g.body);
                row["what"] = json!(if g.occurrence { "occurrence" } else { "body" });
                row
            })
            .collect::<Vec<_>>()
    );
}

/// The base view a view of a sheet takes its subject from, when that one
/// is out of date and marked (a projected, section or detail view): traced
/// to it, its omissions not counted again.
pub(super) fn stale_source(
    sheet: &DrawingSheet,
    id: u32,
    reviews: &BTreeMap<u32, ViewReview>,
) -> Option<u32> {
    let source = sheet.subject_view(id)?;
    (source != id && reviews.get(&source).is_some_and(ViewReview::out_of_date)).then_some(source)
}

/// Adds the review of each view to a sheet's views as the drawing query
/// lists them (`id` each): a view of recorded bodies its own fields, a view
/// from an out-of-date one `out_of_date_from` (its base view's id) and,
/// when that is on another sheet (mitcad#6961), `out_of_date_from_sheet`
/// (the sheet's place, from 0).
pub(super) fn add_review(
    views: &mut [Value],
    sheet: &DrawingSheet,
    reviews: &BTreeMap<u32, ViewReview>,
) {
    for value in views {
        let Some(id) = value
            .get("id")
            .or_else(|| value.get("view"))
            .and_then(Value::as_u64)
            .map(|id| id as u32)
        else {
            continue;
        };
        if let Some(review) = reviews.get(&id) {
            review_fields(value, review);
        } else if let Some(source) = stale_source(sheet, id, reviews) {
            value["out_of_date_from"] = json!(source);
            if let Some(elsewhere) = sheet.view_elsewhere(source) {
                value["out_of_date_from_sheet"] = json!(elsewhere.sheet);
            }
        }
    }
}

/// The review a view of the sheet is marked with: its own, or that of its
/// base view when its parent is on another sheet (mitcad#6961), where no
/// mark on this sheet says so. None for one that is not marked: its warning
/// off, hidden, up to date, or marked at a view of the sheet it comes from.
fn marked_with<'a>(
    sheet: &DrawingSheet,
    view: &DrawingView,
    reviews: &'a BTreeMap<u32, ViewReview>,
) -> Option<&'a ViewReview> {
    if let Some(review) = reviews.get(&view.id) {
        return review.marked().then_some(review);
    }
    if view.hidden {
        return None;
    }
    sheet.parent_elsewhere(view.id)?;
    let source = sheet.subject_view(view.id)?;
    sheet.view_elsewhere(source)?;
    reviews.get(&source).filter(|r| r.warn && r.out_of_date())
}

/// A sheet's summary for its tab: the views on it marked out of date
/// (their warning on, not hidden), in sheet order; a view whose
/// out-of-date base view is on another sheet too (mitcad#6961).
pub(super) fn sheet_summary(sheet: &DrawingSheet, reviews: &BTreeMap<u32, ViewReview>) -> Value {
    json!(
        sheet
            .views
            .iter()
            .filter(|v| marked_with(sheet, v, reviews).is_some())
            .map(|v| v.id)
            .collect::<Vec<_>>()
    )
}

/// The size of a review mark's text, mm of paper.
const MARK_TEXT: f64 = 2.5;
/// The gap between a view's box and its mark, mm.
const MARK_GAP: f64 = 2.0;

/// What a review mark says: how many bodies the view does not show and
/// how many of its recorded ones are gone, in words, without names.
pub(super) fn mark_text(review: &ViewReview) -> String {
    let count = |n: usize, one: &str, many: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    };
    let mut parts: Vec<String> = Vec::new();
    if !review.missing.is_empty() {
        parts.push(count(
            review.missing.len(),
            "body not shown",
            "bodies not shown",
        ));
    }
    if !review.gone.is_empty() {
        parts.push(count(
            review.gone.len(),
            "recorded body gone",
            "recorded bodies gone",
        ));
    }
    format!("Out of date: {}", parts.join(", "))
}

fn overlaps(a: &Bounds, b: &Bounds) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.min[0] < b.max[0]
        && b.min[0] < a.max[0]
        && a.min[1] < b.max[1]
        && b.min[1] < a.max[1]
}

/// Where a mark of this size goes beside a view's box: above it at its
/// left, above at its right, at the left of its top, at the right of its
/// top, below at its left; the first that stays on the sheet clear of the
/// sheet's other items (its frame aside), else the first on the sheet.
fn mark_place(view: &Bounds, size: [f64; 2], sheet: &Sheet, taken: &[Bounds]) -> Bounds {
    let [w, h] = size;
    let candidates = [
        [view.min[0], view.max[1] + MARK_GAP],
        [view.max[0] - w, view.max[1] + MARK_GAP],
        [view.min[0] - MARK_GAP - w, view.max[1] - h],
        [view.max[0] + MARK_GAP, view.max[1] - h],
        [view.min[0], view.min[1] - MARK_GAP - h],
    ];
    let boxes: Vec<Bounds> = candidates
        .iter()
        .map(|at| Bounds {
            min: *at,
            max: [at[0] + w, at[1] + h],
        })
        .collect();
    let on_sheet = |b: &Bounds| {
        b.min[0] >= 0.0 && b.min[1] >= 0.0 && b.max[0] <= sheet.width && b.max[1] <= sheet.height
    };
    let obstacles: Vec<Bounds> = sheet
        .groups
        .iter()
        // The frame and its zones' marks (mitcad#6959) go around the sheet.
        .filter(|g| g.class != "frame" && g.class != "zones")
        .map(group_bounds)
        .chain(taken.iter().copied())
        .collect();
    boxes
        .iter()
        .find(|b| on_sheet(b) && !obstacles.iter().any(|o| overlaps(b, o)))
        .or_else(|| boxes.iter().find(|b| on_sheet(b)))
        .copied()
        .unwrap_or(boxes[0])
}

/// Draws a review mark beside each out-of-date view of a drawn sheet whose
/// warning is on (`include_view_warnings` of `export_drawing`): a warning
/// triangle with "!" and what the view leaves out, in red, as a group of
/// its own (`view-warning`) outside the drawing's annotations. Returns how
/// many it drew.
pub(super) fn draw_review_marks(
    sheet: &mut Sheet,
    drawing_sheet: &DrawingSheet,
    evaluated: &Evaluated,
    reviews: &BTreeMap<u32, ViewReview>,
) -> usize {
    let mut taken: Vec<Bounds> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    for view in &drawing_sheet.views {
        let Some(review) = marked_with(drawing_sheet, view, reviews) else {
            continue;
        };
        let Some(i) = evaluated.index_of.get(&view.id) else {
            continue;
        };
        let b = evaluated.views[*i].sheet_box();
        if b.is_empty() {
            continue;
        }
        let text = mark_text(review);
        let side = MARK_TEXT * 1.6;
        let size = [side + 1.0 + text_width(&text, MARK_TEXT), side];
        let at = mark_place(&b, size, sheet, &taken);
        taken.push(at);
        let mut group = Group::new("view-warning");
        group.id = Some(format!("W{}", view.id));
        group.color = Some(AnnotationColor::Red);
        let [x, y] = at.min;
        group.items.push(Item::Polyline {
            pen: Pen::Thin,
            points: vec![[x, y], [x + side, y], [x + side / 2.0, y + side]],
            closed: true,
        });
        group.text(
            [x + side / 2.0, y + 0.45],
            MARK_TEXT * 0.7,
            0.0,
            Anchor::Middle,
            "!",
        );
        group.text(
            [x + side + 1.0, y + (side - MARK_TEXT) / 2.0],
            MARK_TEXT,
            0.0,
            Anchor::Start,
            text,
        );
        groups.push(group);
    }
    let drawn = groups.len();
    sheet.groups.extend(groups);
    drawn
}

/// The scope a view placed now records with its subject: a whole
/// component's when it takes the whole component (`design`, its placements
/// worked out here), chosen bodies' for a list of bodies, none for an
/// occurrence or a Flat Pattern. The subject comes back as it is recorded.
pub(super) fn placed_scope<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    asked: &Subject,
    recorded: Subject,
) -> (Subject, Option<SubjectScope>) {
    match asked {
        Subject::Design => {
            let (bodies, scope) = review_def::recorded(&live(doc, component), None);
            (Subject::Bodies { bodies }, Some(scope))
        }
        Subject::Bodies { .. } => (recorded, Some(SubjectScope::Chosen)),
        _ => (recorded, None),
    }
}

/// A base view's scope after its subject was edited from `before` to
/// `after`: Update from Model (`design`) records the whole component again,
/// keeping what was taken out on purpose; an edited list of bodies (its
/// Shows) changes what was taken out; another subject has none.
pub(super) fn edited_scope<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    view: &DrawingView,
    asked: &Subject,
) -> (Option<Subject>, Option<SubjectScope>) {
    let live = live(doc, component);
    match asked {
        Subject::Design => {
            let (bodies, scope) = review_def::recorded(&live, view.scope.as_ref());
            (Some(Subject::Bodies { bodies }), Some(scope))
        }
        Subject::Bodies { bodies: after } => {
            let before: &[SubjectBody] = match &view.subject {
                Some(Subject::Bodies { bodies }) => bodies,
                _ => &[],
            };
            // A view of an occurrence or a Flat Pattern given a list of
            // bodies: they are chosen.
            let scope = if matches!(view.subject, Some(Subject::Bodies { .. })) {
                review_def::reviewed(before, after, view.scope.as_ref(), &live)
            } else {
                SubjectScope::Chosen
            };
            (None, Some(scope))
        }
        _ => (None, None),
    }
}

/// The scopes of a drawing laid out for keeping (`add_drawing`'s
/// `layout`): the whole design's, its placements not recorded known, when
/// it was laid out from the bodies shown; chosen bodies' otherwise.
pub(super) fn laid_out_scopes<K: Kernel>(doc: &Document<K>, drawing: &mut Drawing, whole: bool) {
    let live = if whole {
        live(doc, drawing.component)
    } else {
        Vec::new()
    };
    for view in drawing.sheets.iter_mut().flat_map(|s| s.views.iter_mut()) {
        let Some(Subject::Bodies { bodies }) = &view.subject else {
            continue;
        };
        view.scope = Some(if whole {
            SubjectScope::Component {
                hidden: live
                    .iter()
                    .filter(|p| {
                        !bodies
                            .iter()
                            .any(|b| review_def::covers(b, p.body, &p.path))
                    })
                    .map(Placed::subject_body)
                    .collect(),
                excluded: Vec::new(),
                excluded_occurrences: Vec::new(),
                warn: true,
            }
        } else {
            SubjectScope::Chosen
        });
    }
}

/// Warn When View Is Out of Date turned on or off on a whole component's
/// view; refused for other views, which have no such warning to turn off.
pub(super) fn set_warning(view: &mut DrawingView, on: bool) -> Result<(), String> {
    match &mut view.scope {
        Some(SubjectScope::Component { warn, .. }) => {
            *warn = on;
            Ok(())
        }
        _ => Err(
            "only a base view placed with the whole design or component warns when it \
                  is out of date: update it from the model first"
                .to_owned(),
        ),
    }
}
