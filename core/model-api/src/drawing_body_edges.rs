// SPDX-License-Identifier: MIT
//! Hidden Edges and Tangent Edges per body in a drawing's view (mitcad#5158;
//! reference/drawing-views.md, "Hidden and tangent edges per body"): the
//! command `edit_drawing_body_edges`, which the Shows list's Hidden and
//! Tangent columns send.
//!
//! A view keeps its choices (`DrawingView::body_edges`) by the model's
//! names: a body where an occurrence places it, or an occurrence for every
//! body it places. When the view is drawn (`DrawingsOps::evaluate_views`)
//! it is projected with hidden (tangent) lines where any body it shows
//! wants them, so that every body still hides the others' lines, and each
//! body keeps only the hidden (tangent) lines it wants
//! (`mitcad_model_drawing::compose::BodyLines`).

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::ApiError;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model_drawing::def::BodyEdges;

/// A field given (`Some`), given as null (`Some(None)`: back to the view's
/// own) or left out (`None`).
fn given<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<bool>>, D::Error> {
    Option::<bool>::deserialize(d).map(Some)
}

/// `edit_drawing_body_edges`: whether the hidden and the tangent lines of a
/// body, or of every body an occurrence places, are drawn in a view; or
/// (`reset`) the view's own Hidden Edges and Tangent Edges again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditBodyEdgesCommand {
    drawing: String,
    /// A base view, or another view with a style of its own.
    view: u32,
    #[serde(default)]
    body: Option<BodyUid>,
    /// The occurrence path that places `body`; alone, every body it
    /// places.
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    /// True: its hidden lines drawn; false: not; null: as the view's
    /// Hidden Edges.
    #[serde(default, deserialize_with = "given")]
    hidden: Option<Option<bool>>,
    /// True: its tangent lines drawn; false: not; null: as the view's
    /// Tangent Edges.
    #[serde(default, deserialize_with = "given")]
    tangent: Option<Option<bool>>,
    /// The view's own Hidden Edges and Tangent Edges again: the choice
    /// removed (an occurrence's with those within it).
    #[serde(default)]
    reset: bool,
}

/// The document's methods of this module used across the api (mitcad#777).
pub(super) trait DrawingBodyEdgesOps<K: Kernel> {
    /// `edit_drawing_body_edges`: one undo step (`Edit hidden and tangent
    /// edges in view 1 of Drawing1`, `Use view style in view 1 of
    /// Drawing1`); none when nothing changes.
    fn edit_drawing_body_edges(&mut self, c: EditBodyEdgesCommand) -> Result<Value, ApiError>;
}

impl<K: Kernel> DrawingBodyEdgesOps<K> for Document<K> {
    fn edit_drawing_body_edges(&mut self, c: EditBodyEdgesCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if old.cut_sheet.is_some() {
            return Err(ApiError(format!(
                "{} is a cut sheet: its parts are drawn as cut lines",
                old.name
            )));
        }
        let (si, view) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        // A view that takes its parent's style takes its body choices too.
        if view.style.is_none() && view.kind.parent().is_some() {
            return Err(ApiError(
                "the view takes its parent's style: choose its hidden and tangent edges in the \
                 parent view"
                    .to_owned(),
            ));
        }
        let mut choice = BodyEdges {
            body: c.body,
            occurrence: c.occurrence.clone().filter(|p| !p.is_empty()),
            hidden: None,
            tangent: None,
        };
        if choice.body.is_none() && choice.path().is_empty() {
            return Err(ApiError(
                "a choice of hidden and tangent edges names a body or an occurrence".to_owned(),
            ));
        }
        let mut changed = old.clone();
        let i = changed.sheets[si]
            .view_index(c.view)
            .expect("the view is on its sheet");
        let own = &mut changed.sheets[si].views[i].body_edges;
        let existing = own.iter().position(|b| b.same_target(&choice));
        // An occurrence's choice holds for all of it: the same choices of
        // the bodies and occurrences within it go.
        let within = |b: &BodyEdges, target: &BodyEdges| {
            target.body.is_none() && !b.same_target(target) && b.lies_within(target.path())
        };
        if c.reset {
            if c.hidden.is_some() || c.tangent.is_some() {
                return Err(ApiError(
                    "a reset takes no hidden or tangent: the view's own come back".to_owned(),
                ));
            }
            own.retain(|b| !b.same_target(&choice) && !within(b, &choice));
            if *own == view.body_edges {
                return Ok(json!({"drawing": old.uid, "view": c.view, "body_edges": own}));
            }
            let answer = json!({"drawing": old.uid, "view": c.view, "body_edges": own});
            self.set_drawing(
                old.uid,
                format!("Use view style in view {} of {}", c.view, old.name),
                changed,
            )?;
            return Ok(answer);
        }
        if c.hidden.is_none() && c.tangent.is_none() {
            return Err(ApiError(
                "give hidden or tangent, or reset the choice".to_owned(),
            ));
        }
        // What is named must be in the view: a body it shows (where the
        // occurrence places it), or an occurrence of its bodies.
        let sheet = &old.sheets[si];
        let (shown, _) = self
            .subject_shown(old.component, &sheet.subject(c.view))
            .map_err(ApiError)?;
        if !shown.iter().any(|s| choice.rank(s.body, &s.path).is_some()) {
            // In plain words, the ids for agents (mitcad#1612).
            return Err(ApiError(
                notice::FeatureError::new(format!(
                    "the view does not show {}",
                    choice.target_words()
                ))
                .with_detail(format!(
                    "view {} does not show {}",
                    c.view,
                    choice.target_text()
                ))
                .text(),
            ));
        }
        if let Some(k) = existing {
            choice.hidden = own[k].hidden;
            choice.tangent = own[k].tangent;
        }
        if let Some(hidden) = c.hidden {
            choice.hidden = hidden;
        }
        if let Some(tangent) = c.tangent {
            choice.tangent = tangent;
        }
        // The same fields of what lies within an occurrence follow it; a
        // choice left choosing nothing goes.
        for b in own.iter_mut().filter(|b| within(b, &choice)) {
            if c.hidden.is_some() {
                b.hidden = None;
            }
            if c.tangent.is_some() {
                b.tangent = None;
            }
        }
        match existing {
            Some(k) => own[k] = choice.clone(),
            None => own.push(choice.clone()),
        }
        own.retain(|b| b.hidden.is_some() || b.tangent.is_some());
        if *own == view.body_edges {
            return Ok(json!({"drawing": old.uid, "view": c.view, "body_edges": own}));
        }
        let answer = json!({"drawing": old.uid, "view": c.view, "body_edges": own});
        self.set_drawing(
            old.uid,
            format!(
                "Edit hidden and tangent edges in view {} of {}",
                c.view, old.name
            ),
            changed,
        )?;
        Ok(answer)
    }
}
