// SPDX-License-Identifier: MIT
//! Section hatching per body (mitcad#3135; reference/drawing-views.md, "Section hatching
//! per body"): the command `edit_drawing_hatch`, the `drawing_hatch` query,
//! the bodies a section leaves whole, and each body's pattern on a sheet.
//!
//! A sheet keeps its choices (`DrawingSheet::hatches`, `hatch_def`) by the
//! model's names: a body where an occurrence places it, or an occurrence.
//! When the sheet is drawn:
//! - a section (and its details and broken views) leaves whole the bodies
//!   the choices say are not sectioned, and those a library component
//!   says are not (`Document::not_sectioned_by_library`) unless the
//!   choices section them again: the kernel draws them in their outline
//!   and gives them no cut faces (`ViewSpec::uncut`);
//! - each body cut in a hatched view gets one pattern for every view of
//!   the sheet: what the choices fix, else one that no body whose cut
//!   faces touch its own has (`mitcad_model_drawing::hatching`).

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_annotations::ViewAt;
use super::drawings::{Evaluated, Shown};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::compose::hatch_views;
use mitcad_model_drawing::def::{Drawing, DrawingSheet};
use mitcad_model_drawing::hatch_def::{HatchAngle, HatchChoice, body_hatch};
use mitcad_model_drawing::hatching::Fixed;

/// A field given (`Some`), given as null (`Some(None)`: back to the
/// drawing's own) or left out (`None`).
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// `edit_drawing_hatch`: a direction, a spacing or not sectioned for the
/// cut faces of a body or of the bodies an occurrence places, on the
/// sheet of a view; or (`reset`) the drawing's own again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditHatchCommand {
    drawing: String,
    /// A view of the sheet: where `at` is, and what must show the body or
    /// occurrence named.
    view: u32,
    /// A sheet point on the view: the body whose cut face (else edge) a
    /// click there picks, and `of` what (the body, its occurrence).
    #[serde(default)]
    at: Option<P2>,
    #[serde(default)]
    of: Option<HatchOf>,
    /// Instead of `at`: what is named, as a pick names it.
    #[serde(default)]
    body: Option<BodyUid>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    /// 45 or 135 degrees; null: the drawing's own again.
    #[serde(default, deserialize_with = "given")]
    angle: Option<Option<HatchAngle>>,
    /// Between the hatch lines, paper mm; null: the drawing's own again.
    #[serde(default, deserialize_with = "given")]
    spacing: Option<Option<f64>>,
    /// False: not sectioned; true: sectioned; null: as its library
    /// component says.
    #[serde(default, deserialize_with = "given")]
    sectioned: Option<Option<bool>>,
    /// The drawing's own hatching again: the choice removed.
    #[serde(default)]
    reset: bool,
}

/// The `drawing_hatch` query: the body under a sheet point of a view (its
/// cut face, else its nearest edge), and the sheet's choices for it and
/// for its occurrence.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HatchQuery {
    drawing: String,
    view: u32,
    at: P2,
}

/// What of the body picked at `at` a choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum HatchOf {
    /// The body.
    #[default]
    Body,
    /// Every body of its occurrence (a component placed in the view).
    Component,
}

/// Whether a view point lies inside a cut face (its loops even-odd).
fn inside(face: &[Vec<P2>], p: P2) -> bool {
    let mut crossings = 0;
    for lp in face {
        for i in 0..lp.len() {
            let a = lp[i];
            let b = lp[(i + 1) % lp.len()];
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                crossings += 1;
            }
        }
    }
    crossings % 2 == 1
}

/// The body whose cut face holds a view point, none where the view cuts
/// none.
pub(super) fn cut_body_at<'v>(view: &'v ViewAt<'_>, point: P2) -> Option<&'v Shown> {
    let projection = &view.placed.projection;
    projection
        .cuts
        .iter()
        .enumerate()
        .filter(|(_, face)| inside(face, point))
        .find_map(|(k, _)| projection.cut_source(k).and_then(|i| view.shown.get(i)))
}

/// The document's methods of this module used across the api (mitcad#777).
pub(super) trait DrawingHatchesOps<K: Kernel> {
    /// `edit_drawing_hatch`: one undo step (`Edit hatching on Sheet1 of
    /// Drawing1`, `Reset hatching on Sheet1 of Drawing1`).
    fn edit_drawing_hatch(&mut self, c: EditHatchCommand) -> Result<Value, ApiError>;

    /// The `drawing_hatch` query.
    fn drawing_hatch_json(&self, q: &HatchQuery) -> Result<Value, ApiError>;

    /// Whether a section on `sheet` cuts a body it shows: the sheet's
    /// choice, else not when its library component says so.
    fn sectioned(&self, sheet: &DrawingSheet, s: &Shown) -> bool;

    /// The bodies of `shown` (by their index) a section on `sheet` leaves
    /// whole.
    fn uncut_of(&self, sheet: &DrawingSheet, shown: &[Shown]) -> Vec<usize>;

    /// Gives the cut faces of a sheet's views worked out their bodies'
    /// patterns: one per body for every view, touching bodies apart.
    fn hatch_sheet(&self, sheet: &DrawingSheet, evaluated: &mut Evaluated);
}

/// The document's own helpers of this module.
trait DrawingHatchesLocal<K: Kernel> {
    /// The body under sheet point `at` of view `id`: the one whose cut
    /// face holds it, else the one whose edge lies nearest it; with the
    /// occurrences that place it (empty: drawn where it is).
    fn hatch_body_at(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        id: u32,
        at: P2,
    ) -> Result<(BodyUid, OccurrencePath), ApiError>;
}

impl<K: Kernel> DrawingHatchesLocal<K> for Document<K> {
    fn hatch_body_at(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        id: u32,
        at: P2,
    ) -> Result<(BodyUid, OccurrencePath), ApiError> {
        let seen = self.view_at(drawing, si, evaluated, id).map_err(ApiError)?;
        // A body left whole has no cut face: its edge is picked.
        let point = seen.placed.map.view_point(at);
        let cut = cut_body_at(&seen, point).map(|s| (s.body, OccurrencePath(s.path.clone())));
        if let Some(found) = cut {
            return Ok(found);
        }
        let pick = self.edge_pick_at(&seen, at).ok_or_else(|| {
            ApiError(
                notice::FeatureError::new("there is no body of the view there")
                    .with_detail(format!(
                        "no body of view {id} at {:.2}, {:.2}",
                        at[0], at[1]
                    ))
                    .text(),
            )
        })?;
        Ok((pick.body, pick.occurrence.clone().unwrap_or_default()))
    }
}

impl<K: Kernel> DrawingHatchesOps<K> for Document<K> {
    fn edit_drawing_hatch(&mut self, c: EditHatchCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if old.cut_sheet.is_some() {
            return Err(ApiError(format!(
                "{} is a cut sheet: its parts are not cut by sections",
                old.name
            )));
        }
        let (si, _) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        let evaluated = self.evaluate_views(&old, si);
        let (body, occurrence) = match c.at {
            Some(at) => {
                if c.body.is_some() || c.occurrence.is_some() {
                    return Err(ApiError(
                        "a body is given by `at` or by `body` and `occurrence`, not both"
                            .to_owned(),
                    ));
                }
                let (body, path) = self.hatch_body_at(&old, si, &evaluated, c.view, at)?;
                let occurrence = Some(path).filter(|p| !p.is_empty());
                match c.of.unwrap_or_default() {
                    HatchOf::Body => (Some(body), occurrence),
                    HatchOf::Component => {
                        if occurrence.is_none() {
                            return Err(ApiError(
                                notice::FeatureError::new(
                                    "the body lies in no component of the view: choose the body",
                                )
                                .with_detail(format!(
                                    "the body {body} lies in no component of the view"
                                ))
                                .text(),
                            ));
                        }
                        (None, occurrence)
                    }
                }
            }
            None => {
                if c.of.is_some() {
                    return Err(ApiError("`of` goes with `at`".to_owned()));
                }
                (c.body, c.occurrence.clone().filter(|p| !p.is_empty()))
            }
        };
        let mut choice = HatchChoice {
            body,
            occurrence,
            angle: None,
            spacing: None,
            sectioned: None,
        };
        choice.check().map_err(ApiError)?;
        let sheet = &old.sheets[si];
        let existing = sheet.hatches.iter().position(|h| h.same_target(&choice));
        let mut changed = old.clone();
        let hatches = &mut changed.sheets[si].hatches;
        let removed = json!({"drawing": old.uid, "sheet": si, "hatch": null});
        if c.reset {
            if c.angle.is_some() || c.spacing.is_some() || c.sectioned.is_some() {
                return Err(ApiError(
                    "a reset takes no angle, spacing or sectioned: the drawing's own hatching comes back"
                        .to_owned(),
                ));
            }
            let Some(k) = existing else {
                return Ok(removed);
            };
            hatches.remove(k);
            self.set_drawing(
                old.uid,
                format!("Reset hatching on {} of {}", sheet.name, old.name),
                changed,
            )?;
            return Ok(removed);
        }
        if c.angle.is_none() && c.spacing.is_none() && c.sectioned.is_none() {
            return Err(ApiError(
                "give the hatching's angle, spacing or sectioned, or reset it".to_owned(),
            ));
        }
        if let Some(k) = existing {
            choice = sheet.hatches[k].clone();
        }
        if let Some(angle) = c.angle {
            choice.angle = angle;
        }
        if let Some(spacing) = c.spacing {
            choice.spacing = spacing;
        }
        if let Some(sectioned) = c.sectioned {
            choice.sectioned = sectioned;
        }
        choice.check().map_err(ApiError)?;
        // What is named must be in the view: a body it shows (where the
        // occurrence places it), or an occurrence of its bodies.
        let shown: Vec<&Shown> = evaluated
            .view_shown
            .get(&c.view)
            .map(|own| own.iter().filter_map(|k| evaluated.shown.get(*k)).collect())
            .unwrap_or_default();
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
        // Everything back to the drawing's own: no choice is kept.
        if choice.is_empty() {
            let Some(k) = existing else {
                return Ok(removed);
            };
            hatches.remove(k);
            self.set_drawing(
                old.uid,
                format!("Reset hatching on {} of {}", sheet.name, old.name),
                changed,
            )?;
            return Ok(removed);
        }
        match existing {
            Some(k) => hatches[k] = choice.clone(),
            None => hatches.push(choice.clone()),
        }
        self.set_drawing(
            old.uid,
            format!("Edit hatching on {} of {}", sheet.name, old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "sheet": si, "hatch": choice}))
    }

    fn drawing_hatch_json(&self, q: &HatchQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&q.drawing)?;
        if drawing.cut_sheet.is_some() {
            return Err(ApiError(format!(
                "{} is a cut sheet: its parts are not cut by sections",
                drawing.name
            )));
        }
        let (si, _) = drawing
            .find_view(q.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", drawing.name, q.view)))?;
        let evaluated = self.evaluate_views(drawing, si);
        let (body, path) = self.hatch_body_at(drawing, si, &evaluated, q.view, q.at)?;
        let sheet = &drawing.sheets[si];
        let own = sheet
            .hatches
            .iter()
            .find(|h| h.body == Some(body) && h.path() == path.0.as_slice());
        let component = sheet
            .hatches
            .iter()
            .find(|h| h.body.is_none() && !path.is_empty() && h.path() == path.0.as_slice());
        let chosen = body_hatch(&sheet.hatches, body, &path.0);
        let library = self.not_sectioned_by_library(body, &path.0);
        Ok(json!({
            "body": body,
            "occurrence": Some(&path).filter(|p| !p.is_empty()),
            // The sheet's choices for the body and for its occurrence.
            "body_choice": own,
            "component_choice": component,
            // Whether a library component leaves it unsectioned, and
            // whether the sheet's sections cut it.
            "library_not_sectioned": library,
            "sectioned": chosen.sectioned.unwrap_or(!library),
        }))
    }

    fn sectioned(&self, sheet: &DrawingSheet, s: &Shown) -> bool {
        body_hatch(&sheet.hatches, s.body, &s.path)
            .sectioned
            .unwrap_or_else(|| !self.not_sectioned_by_library(s.body, &s.path))
    }

    fn uncut_of(&self, sheet: &DrawingSheet, shown: &[Shown]) -> Vec<usize> {
        shown
            .iter()
            .enumerate()
            .filter(|(_, s)| !self.sectioned(sheet, s))
            .map(|(i, _)| i)
            .collect()
    }

    fn hatch_sheet(&self, sheet: &DrawingSheet, evaluated: &mut Evaluated) {
        // The bodies each view drawn projected, in order.
        let mut own: Vec<Vec<usize>> = vec![Vec::new(); evaluated.views.len()];
        for (id, index) in &evaluated.index_of {
            if let (Some(slot), Some(shown)) = (own.get_mut(*index), evaluated.view_shown.get(id)) {
                slot.clone_from(shown);
            }
        }
        let fixed: BTreeMap<usize, Fixed> = evaluated
            .shown
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let chosen = body_hatch(&sheet.hatches, s.body, &s.path);
                (chosen.angle.is_some() || chosen.spacing.is_some()).then_some((
                    i,
                    Fixed {
                        angle: chosen.angle,
                        spacing: chosen.spacing,
                    },
                ))
            })
            .collect();
        hatch_views(
            &mut evaluated.views,
            |view, source| own.get(view).and_then(|o| o.get(source)).copied(),
            &fixed,
        );
    }
}
