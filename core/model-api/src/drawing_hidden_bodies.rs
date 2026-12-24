// SPDX-License-Identifier: MIT
//! Bodies and components a drawing's view alone hides (mitcad#6258;
//! reference/drawing-views.md, "Bodies and components hidden in a view"):
//! the `hidden_placements`, `hide_placements` and `show_placements` of
//! `edit_drawing_view`, which Hide Body, Hide Component and Show Hidden in
//! a view's menu send, and the query `drawing_body_at` that menu asks what
//! lies under the pointer.
//!
//! A view keeps what it hides (`DrawingView::hidden_placements`) by the
//! model's names: a body where an occurrence places it, or an occurrence
//! with everything it places. It is a layer over the subject of the view's
//! family: `DrawingsOps::evaluate_views` works out the subject's bodies
//! ([`DrawingHiddenBodiesOps::view_bodies`]), then takes out the hidden
//! ones before it projects the rest. The view's Bill of Materials and its
//! annotations still know them (`Evaluated::view_listed`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawings::{Shown, path_from};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::ExplodePart;
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::def::{Drawing, DrawingSheet, DrawingView, HiddenPlacement, Subject};

/// The views `hide_placements` and `show_placements` change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum InViews {
    /// The view named alone (In This View).
    #[default]
    This,
    /// Every view of the drawing that draws what is named, on all its
    /// sheets (In All Views).
    All,
    /// All of them but the view named (In All Other Views).
    Others,
}

/// What an `edit_drawing_view` changes of what views alone hide.
pub(super) struct HiddenEdit<'a> {
    pub(super) all: Option<&'a [HiddenPlacement]>,
    pub(super) hide: Option<&'a [HiddenPlacement]>,
    pub(super) show: Option<&'a [HiddenPlacement]>,
    pub(super) in_views: Option<InViews>,
}

impl HiddenEdit<'_> {
    /// Whether the command changes any of it.
    pub(super) fn asked(&self) -> bool {
        self.all.is_some() || self.hide.is_some() || self.show.is_some() || self.in_views.is_some()
    }

    /// Its undo step when the command does nothing else: `Hide a component
    /// in view 2 of Drawing1`, `Show bodies in all views of Drawing1`.
    pub(super) fn label(&self, id: u32, drawing: &str) -> String {
        if let Some(all) = self.all {
            return if all.is_empty() {
                format!("Show all bodies and components in view {id} of {drawing}")
            } else {
                format!("Edit what view {id} of {drawing} hides")
            };
        }
        let named: Vec<&HiddenPlacement> =
            self.hide.into_iter().chain(self.show).flatten().collect();
        let bodies = named.iter().filter(|p| p.body.is_some()).count();
        let what = match (bodies, named.len() - bodies) {
            (1, 0) => "a body",
            (0, 1) => "a component",
            (_, 0) => "bodies",
            (0, _) => "components",
            _ => "bodies and components",
        };
        let verb = match (self.hide.is_some(), self.show.is_some()) {
            (true, false) => "Hide",
            (false, true) => "Show",
            _ => "Hide and show",
        };
        match self.in_views.unwrap_or_default() {
            InViews::This => format!("{verb} {what} in view {id} of {drawing}"),
            InViews::All => format!("{verb} {what} in all views of {drawing}"),
            InViews::Others => format!("{verb} {what} in all views but view {id} of {drawing}"),
        }
    }
}

/// The answer of an `edit_drawing_view` that changed what views alone hide:
/// what the view named hides now, and the views changed.
pub(super) fn answer(drawing: &Drawing, id: u32, changed: &[u32]) -> Value {
    let hidden = drawing
        .find_view(id)
        .map(|(_, v)| v.hidden_placements.clone())
        .unwrap_or_default();
    json!({
        "drawing": drawing.uid,
        "view": id,
        "hidden_placements": hidden,
        "changed_views": changed,
    })
}

/// Whether an explode view's step moves only what the view alone hides, of
/// `shown`, every body of its subject: it then draws none of its trail
/// lines.
pub(super) fn hides_part(view: &DrawingView, part: &ExplodePart, shown: &[Shown]) -> bool {
    if view.hidden_placements.is_empty() {
        return false;
    }
    let mut moved = shown
        .iter()
        .filter(|s| match part {
            ExplodePart::Occurrence(o) => !o.is_empty() && s.path.starts_with(o),
            ExplodePart::Body(b) => s.path.is_empty() && s.body == *b,
        })
        .peekable();
    moved.peek().is_some() && moved.all(|s| view.hides(s.body, &s.path))
}

/// Adds to the views the `drawing` query lists what those they alone hide
/// are called (`hidden_placement_names`, in the order of
/// `hidden_placements`): a body's name with its occurrence's, an
/// occurrence's name; `gone` for one the design has no more, which its
/// menu leaves out.
pub(super) fn add_names<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    views: &mut [Value],
) {
    for value in views {
        let hidden: Vec<HiddenPlacement> = value
            .get("hidden_placements")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        if hidden.is_empty() {
            continue;
        }
        let names: Vec<Value> = hidden
            .iter()
            .map(|h| {
                let gone = !path_from(doc.assembly(), component, h.path())
                    || h.body.is_some_and(|b| doc.body_shape(b).is_none());
                json!({
                    "name": h.body.map(|b| doc.body_name(b)),
                    "occurrence_name": occurrence_name(doc, h.path()),
                    "gone": gone,
                })
            })
            .collect();
        value["hidden_placement_names"] = Value::Array(names);
    }
}

/// The name of the occurrence a path leads to (`Bracket:1`), none for the
/// drawing's component itself.
fn occurrence_name<K: Kernel>(doc: &Document<K>, path: &[OccurrenceUid]) -> Option<String> {
    path.last().map(|o| doc.assembly().occurrence_name(*o))
}

/// The `drawing_body_at` query: the body of a view under a sheet point, as
/// Hide Body and Hide Component name it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BodyAtQuery {
    drawing: String,
    view: u32,
    at: P2,
    /// Bodies picked on the view (of the edges picked with Ctrl+click):
    /// when the body there is one of them, the answer names them all.
    #[serde(default)]
    picked: Vec<HiddenPlacement>,
}

/// The document's methods of this module used across the api (mitcad#777).
pub(super) trait DrawingHiddenBodiesOps<K: Kernel> {
    /// The bodies of a view's subject, what it alone hides among them, with
    /// what of the subject is gone (`DrawingsOps::subject_shown`), but for
    /// what the view hides: that is not missing in it.
    fn view_bodies(
        &self,
        component: ComponentUid,
        sheet: &DrawingSheet,
        view: &DrawingView,
    ) -> Result<(Vec<Shown>, Vec<String>), String>;

    /// Changes what views of `changed` alone hide, as an
    /// `edit_drawing_view` of the view `id` asks: the views changed, in the
    /// drawing's order. Refused when it names nothing the view shows.
    fn change_hidden(
        &self,
        changed: &mut Drawing,
        id: u32,
        edit: &HiddenEdit<'_>,
    ) -> Result<Vec<u32>, ApiError>;

    /// The `drawing_body_at` query's answer.
    fn drawing_body_at_json(&self, q: &BodyAtQuery) -> Result<Value, ApiError>;
}

/// Whether a view with these bodies draws what `target` names.
fn draws(shown: &[Shown], target: &HiddenPlacement) -> bool {
    shown.iter().any(|s| target.covers(s.body, &s.path))
}

/// A target with an empty occurrence path as none, as the view keeps it.
fn plain(target: &HiddenPlacement) -> HiddenPlacement {
    HiddenPlacement {
        body: target.body,
        occurrence: target.occurrence.clone().filter(|p| !p.is_empty()),
    }
}

/// `target`, which a view was asked to change, is not there in plain words,
/// the ids for agents (mitcad#1612).
fn refused(words: &str, view: u32, target: &HiddenPlacement) -> ApiError {
    ApiError(
        notice::FeatureError::new(format!("the view {words} {}", target.target_words()))
            .with_detail(format!("view {view} {words} {}", target.target_text()))
            .text(),
    )
}

impl<K: Kernel> DrawingHiddenBodiesOps<K> for Document<K> {
    fn view_bodies(
        &self,
        component: ComponentUid,
        sheet: &DrawingSheet,
        view: &DrawingView,
    ) -> Result<(Vec<Shown>, Vec<String>), String> {
        let subject = sheet.subject(view.id);
        let all = self.subject_shown(component, &subject);
        let Subject::Bodies { bodies } = &subject else {
            return all;
        };
        if view.hidden_placements.is_empty() {
            return all;
        }
        // What is gone of the bodies it does draw.
        let drawn = Subject::Bodies {
            bodies: bodies
                .iter()
                .filter(|b| !view.hides_recorded(b))
                .cloned()
                .collect(),
        };
        let gone = match self.subject_shown(component, &drawn) {
            Ok((_, gone)) => gone,
            // Nothing of them is left.
            Err(first) => {
                if all.is_err() {
                    return Err(first);
                }
                vec![first]
            }
        };
        // Everything it hides is gone and it draws nothing else: it shows
        // nothing, which is no fault.
        Ok((all.map(|(shown, _)| shown).unwrap_or_default(), gone))
    }

    fn change_hidden(
        &self,
        changed: &mut Drawing,
        id: u32,
        edit: &HiddenEdit<'_>,
    ) -> Result<Vec<u32>, ApiError> {
        let (si, _) = changed
            .find_view(id)
            .ok_or_else(|| ApiError(format!("{} has no view {id}", changed.name)))?;
        if !changed.sheets[si].hides_placements(id) {
            return Err(ApiError(
                "a view of a Flat Pattern or of the model space hides no bodies of its own"
                    .to_owned(),
            ));
        }
        if edit.all.is_some() && (edit.hide.is_some() || edit.show.is_some()) {
            return Err(ApiError(
                "give either all that the view hides or what to hide and show, not both".to_owned(),
            ));
        }
        if edit.in_views.is_some() && edit.hide.is_none() && edit.show.is_none() {
            return Err(ApiError(
                "the views to change are given with what to hide or show in them".to_owned(),
            ));
        }
        for target in [edit.all, edit.hide, edit.show]
            .into_iter()
            .flatten()
            .flatten()
        {
            target.check().map_err(ApiError)?;
        }
        let component = changed.component;
        let bodies_of = |sheet: &DrawingSheet, view: &DrawingView| {
            self.view_bodies(component, sheet, view)
                .map(|(shown, _)| shown)
                .unwrap_or_default()
        };
        // All it hides, given at once: what it names must be in the view,
        // or hidden in it already (kept while its body is gone).
        if let Some(all) = edit.all {
            let sheet: &DrawingSheet = &changed.sheets[si];
            let view = sheet.view(id).expect("found above");
            let shown = bodies_of(sheet, view);
            let mut new = view.clone();
            new.hidden_placements.clear();
            for target in all.iter().map(plain) {
                if !draws(&shown, &target) && !view.hidden_placements.contains(&target) {
                    return Err(refused("does not show", id, &target));
                }
                new.hide_placement(&target);
            }
            if new.hidden_placements == view.hidden_placements {
                return Ok(Vec::new());
            }
            let i = sheet.view_index(id).expect("found above");
            changed.sheets[si].views[i].hidden_placements = new.hidden_placements;
            return Ok(vec![id]);
        }
        let hide: Vec<HiddenPlacement> = edit.hide.into_iter().flatten().map(plain).collect();
        let show: Vec<HiddenPlacement> = edit.show.into_iter().flatten().map(plain).collect();
        let scope = edit.in_views.unwrap_or_default();
        // What is named on the view itself must be there.
        if scope != InViews::Others {
            let sheet: &DrawingSheet = &changed.sheets[si];
            let view = sheet.view(id).expect("found above");
            let shown = bodies_of(sheet, view);
            if let Some(target) = hide.iter().find(|t| !draws(&shown, t)) {
                return Err(refused("does not show", id, target));
            }
            if scope == InViews::This {
                for target in &show {
                    if view.hidden_placements.iter().any(|h| target.holds(h)) {
                        continue;
                    }
                    // Hidden with the component it lies in.
                    if view.hidden_placements.iter().any(|h| h.holds(target)) {
                        return Err(ApiError(
                            "the component it lies in is hidden in the view: show the component"
                                .to_owned(),
                        ));
                    }
                    return Err(refused("does not hide", id, target));
                }
            }
        }
        let mut views = Vec::new();
        for k in 0..changed.sheets.len() {
            let sheet: &DrawingSheet = &changed.sheets[k];
            let mut edited: Vec<(usize, Vec<HiddenPlacement>)> = Vec::new();
            for (i, view) in sheet.views.iter().enumerate() {
                let takes = match scope {
                    InViews::This => view.id == id,
                    InViews::All => true,
                    InViews::Others => view.id != id,
                };
                if !takes || !sheet.hides_placements(view.id) {
                    continue;
                }
                let mut new = view.clone();
                let mut any = false;
                for target in &show {
                    any |= new.show_placement(target);
                }
                if !hide.is_empty() {
                    let shown = bodies_of(sheet, view);
                    for target in hide.iter().filter(|t| draws(&shown, t)) {
                        any |= new.hide_placement(target);
                    }
                }
                if any && new.hidden_placements != view.hidden_placements {
                    views.push(view.id);
                    edited.push((i, new.hidden_placements));
                }
            }
            // A sheet without a change stays shared (mitcad#4828).
            for (i, hidden) in edited {
                changed.sheets[k].views[i].hidden_placements = hidden;
            }
        }
        Ok(views)
    }

    fn drawing_body_at_json(&self, q: &BodyAtQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&q.drawing)?;
        let nothing = || json!({"drawing": drawing.uid, "view": q.view, "body": null});
        if drawing.cut_sheet.is_some() || drawing.find_linked(q.view).is_some() {
            return Ok(nothing());
        }
        let (si, _) = drawing
            .find_view(q.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", drawing.name, q.view)))?;
        if !drawing.sheets[si].hides_placements(q.view) {
            return Ok(nothing());
        }
        let evaluated = self.evaluate_views(drawing, si);
        let Ok(seen) = self.view_at(drawing, si, &evaluated, q.view) else {
            return Ok(nothing());
        };
        let Some(found) = self.body_at(&seen, q.at) else {
            return Ok(nothing());
        };
        let own = HiddenPlacement {
            body: Some(found.body),
            occurrence: (!found.path.is_empty()).then(|| OccurrencePath(found.path.clone())),
        };
        // The bodies picked with it, each once; those the view draws.
        let mut bodies: Vec<HiddenPlacement> = Vec::new();
        let picked: Vec<HiddenPlacement> = q.picked.iter().map(plain).collect();
        if picked.contains(&own) {
            for p in picked {
                if p.body.is_some() && !bodies.contains(&p) && draws(&seen.shown, &p) {
                    bodies.push(p);
                }
            }
        } else {
            bodies.push(own.clone());
        }
        // The occurrences they lie in.
        let mut components: Vec<HiddenPlacement> = Vec::new();
        for p in &bodies {
            let component = HiddenPlacement {
                body: None,
                occurrence: p.occurrence.clone(),
            };
            if component.occurrence.is_some() && !components.contains(&component) {
                components.push(component);
            }
        }
        // How many other views of the drawing draw any of them now: In All
        // Other Views has something to do there.
        let others = |targets: &[HiddenPlacement]| {
            drawing
                .sheets
                .iter()
                .flat_map(|sheet| sheet.views.iter().map(move |v| (sheet, v)))
                .filter(|(sheet, v)| v.id != q.view && sheet.hides_placements(v.id))
                .filter(|(sheet, v)| {
                    self.view_bodies(drawing.component, sheet, v)
                        .is_ok_and(|(shown, _)| {
                            shown.iter().any(|s| {
                                !v.hides(s.body, &s.path)
                                    && targets.iter().any(|t| t.covers(s.body, &s.path))
                            })
                        })
                })
                .count()
        };
        Ok(json!({
            "drawing": drawing.uid,
            "view": q.view,
            "body": own.body,
            "occurrence": own.occurrence,
            "name": found.name,
            "occurrence_name": occurrence_name(self, &found.path),
            "bodies": bodies,
            "components": components,
            "other_views": {"bodies": others(&bodies), "components": others(&components)},
        }))
    }
}
