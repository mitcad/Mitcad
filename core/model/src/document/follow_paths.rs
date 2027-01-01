// SPDX-License-Identifier: MIT
//! The stores beside the timeline that name occurrences by their paths and
//! bodies by their ids follow the edits that change those (mitcad#1318):
//! print plate items (mitcad#1050), comment targets (mitcad#1119), the
//! drawings' recorded bodies, picks, hatchings and cut sheet parts
//! (mitcad#1293, mitcad#6460: `drawing/model_refs.rs`), selection
//! set members (mitcad#2219; those of moved features and bodies follow in
//! the moves themselves, `DocState::follow_set_members`), the
//! components point clouds are placed in (mitcad#2265), decals' faces
//! with their occurrences (mitcad#2244, mitcad#2527) and, in
//! `document/follow_placed.rs`, image references, gravity, the CAM, mass
//! overrides, View › Show per occurrence and the values of joints in
//! flexible occurrences (mitcad#6507), which follow renames there too
//! (mitcad#6508). So do simulation studies (`document/follow_studies.rs`),
//! and renames reach Isolate, the light bulbs of Display States, analyses,
//! explode views and contact sets as well (mitcad#6512), the bodies of
//! accepted overlaps follow both (mitcad#7242), and unselectable
//! items and the shown origins of occurrences (mitcad#6520). The places where
//! sketches were made follow the moves there (mitcad#6523). Reparent Occurrence, Move Features into a Component
//! (also with an explicit destination, mitcad#2555, and Move History into
//! Component) and Save Component as Design with Replace call
//! [`DocState::follow`] in the undo step of their change, beside their own
//! rewrites of links, joint origins, Isolate and contact sets. Make Unique,
//! which gives an occurrence other parts and other names inside, has its own
//! (`document/copy/beside.rs`, mitcad#6505).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::DocState;
use super::accepted_overlaps::follow_overlaps;
use super::analysis_references::{RenamedAnalysis, follow_analysis};
use super::comments::CommentTarget;
use super::copy::Standing;
use super::decals::Decal;
use super::follow_placed::lead;
use crate::drawing::shared::{Shared, SharedDrawing};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::placed_references::About;
use crate::print_plates::PlateTarget;

/// What changed, for [`DocState::follow`].
#[doc(hidden)]
pub enum Follow<'a> {
    /// An occurrence moved to another parent (Reparent Occurrence): a path
    /// from the root that leads through `old` (its path before) leads
    /// through `new` (after). Plate items, comment targets, selection set
    /// members, point clouds' and decals' occurrences, explode views'
    /// steps (`DocState::follow_explode_moved`) and what
    /// `DocState::follow_placed_paths` lists; the drawings follow in the
    /// move's plan, which checks them.
    Moved {
        old: &'a [OccurrenceUid],
        new: &'a [OccurrenceUid],
    },
    /// Bodies of `source` went into a new component placed in it by
    /// `occurrence` (Move Features into a Component, Move History into
    /// Component): a path that placed one of them in `source` goes on
    /// through the occurrence. Comment targets, decals on their faces,
    /// drawings' recorded bodies and picks; plate items name bodies by id,
    /// and the occurrences that held them still do.
    Into {
        source: ComponentUid,
        occurrence: OccurrenceUid,
        bodies: &'a [BodyUid],
    },
    /// References renamed (Save Component as Design with Replace): renames
    /// the references in a JSON value in place (body ids, face, edge and
    /// vertex names, occurrence paths as text) and tells whether any
    /// changed. Plate items of bodies, comment targets, selection set
    /// members, decals' faces and occurrences, drawings' recorded bodies,
    /// picks, hatch choices and links between views, and image references,
    /// gravity, the CAM, mass overrides and View › Show per occurrence
    /// (`DocState::rename_placed`, mitcad#6508), and Isolate, the light
    /// bulbs of Display States, analyses, explode views, contact sets and
    /// simulation studies (mitcad#6512). An occurrence that goes
    /// because its bodies become its parent's is told apart before
    /// (`DocState::take_in`).
    Renamed(&'a dyn Fn(&mut Value) -> bool),
    /// Bodies of a component went to a chosen destination (Move Features
    /// into a Component with an explicit destination, mitcad#2555): an
    /// existing component, or a new one placed under a chosen parent. The
    /// source and the destination each have one placement in the design,
    /// `from` and `to` their paths from the root. A path that placed one of
    /// the bodies in the source places it at the destination: from the
    /// root `to` itself, from a drawing's component the part of `to` below
    /// it. What the destination is not below stays as it was, and the view
    /// then reports the body it no longer finds. The same stores as
    /// [`Follow::Into`].
    Destination {
        bodies: &'a [BodyUid],
        from: &'a [OccurrenceUid],
        to: &'a [OccurrenceUid],
    },
}

impl DocState {
    /// Plate items, comment targets and drawings' recorded bodies and picks
    /// follow `change` (see [`Follow`]). What cannot be read back after a
    /// rename stays as it was: the item, comment or view then reports what
    /// it no longer finds.
    #[doc(hidden)]
    pub fn follow(&mut self, change: &Follow<'_>) {
        match change {
            Follow::Moved { old, new } => {
                let moved = |path: &mut Vec<OccurrenceUid>| {
                    if path.starts_with(old) {
                        let rest = path.split_off(old.len());
                        path.clear();
                        path.extend_from_slice(new);
                        path.extend(rest);
                    }
                };
                for plate in &mut self.print_plates {
                    for item in &mut plate.items {
                        if let PlateTarget::Occurrence(path) = &mut item.target {
                            moved(path);
                        }
                    }
                }
                let targets = self.comments.iter_mut().map(|c| &mut c.target);
                for target in targets.chain(self.notebook.targets_mut()) {
                    if let Some(path) = target.occurrence.as_mut() {
                        moved(&mut path.0);
                    }
                }
                // Selection set members (mitcad#2219).
                self.follow_set_paths(old, new);
                // Accepted overlaps' bodies (mitcad#7242).
                self.follow_overlap_paths(old, new);
                // Point clouds placed in it or below it (mitcad#2265): the
                // placement is in the component, which stays where it is in
                // the design, so the points do too.
                for cloud in &mut self.point_clouds {
                    if let Some(path) = cloud.occurrence.as_mut() {
                        moved(&mut path.0);
                    }
                }
                // Decals on faces of bodies placed through it (mitcad#2527):
                // their paths are from the root, as point clouds' are.
                for decal in &mut self.decals {
                    if let Some(path) = decal.occurrence.as_mut() {
                        moved(&mut path.0);
                    }
                }
                // Explode views' steps, paths from their components
                // (mitcad#2328).
                self.follow_explode_moved(old, new);
                // Image references, gravity, the CAM, mass overrides and
                // View › Show per occurrence (mitcad#6507).
                self.follow_placed_paths(old, new);
                // The Display States' Isolate (mitcad#6508); the display's
                // own is in the move's plan.
                self.follow_saved_isolated(&|item| {
                    let Some(mut path) = item.path() else {
                        return false;
                    };
                    let led = lead(&mut path, old, new);
                    if led {
                        item.occurrence = OccurrencePath(path).to_string();
                    }
                    led
                });
            }
            Follow::Into {
                source,
                occurrence,
                bodies,
            } => {
                let assembly = &self.assembly;
                let through = |from: ComponentUid, path: &[OccurrenceUid]| {
                    path_component(assembly, from, path)
                        .is_ok_and(|c| c == *source)
                        .then(|| {
                            let mut path = path.to_vec();
                            path.push(*occurrence);
                            path
                        })
                };
                follow_body_paths(
                    self.comments
                        .iter_mut()
                        .map(|c| &mut c.target)
                        .chain(self.notebook.targets_mut()),
                    &mut self.decals,
                    &mut self.drawings,
                    bodies,
                    &through,
                );
            }
            Follow::Destination { bodies, from, to } => {
                let assembly = &self.assembly;
                // `from` is the source's only path from the root, so a path
                // from `component` to the source is its end, and what is
                // above it is where `component` is placed.
                let placed = |component: ComponentUid,
                              path: &[OccurrenceUid]|
                 -> Option<Vec<OccurrenceUid>> {
                    let above = from.strip_suffix(path)?;
                    if !path_component(assembly, ComponentUid::ROOT, above)
                        .is_ok_and(|c| c == component)
                    {
                        return None;
                    }
                    Some(to.strip_prefix(above)?.to_vec())
                };
                follow_body_paths(
                    self.comments
                        .iter_mut()
                        .map(|c| &mut c.target)
                        .chain(self.notebook.targets_mut()),
                    &mut self.decals,
                    &mut self.drawings,
                    bodies,
                    &placed,
                );
            }
            Follow::Renamed(rename) => {
                self.follow_renamed(*rename, &|_| true, &Standing::default());
            }
        }
    }

    /// [`Follow::Renamed`], the drawings and explode views only of the
    /// components `shows` tells to show what is renamed (Save Component as
    /// Design with Replace: a component that was in the replaced one and is
    /// placed elsewhere too keeps its bodies, and its drawings theirs).
    /// `standing` is where the bodies stood before, for what names one
    /// without a path; empty when a name changes alike everywhere.
    #[doc(hidden)]
    pub fn follow_renamed(
        &mut self,
        rename: &dyn Fn(&mut Value) -> bool,
        shows: &dyn Fn(ComponentUid) -> bool,
        standing: &Standing,
    ) {
        for plate in &mut self.print_plates {
            for item in &mut plate.items {
                if let PlateTarget::Body(uid) = &mut item.target {
                    let mut value = Value::String(uid.to_string());
                    if rename(&mut value)
                        && let Some(new) = value.as_str().and_then(|t| t.parse().ok())
                    {
                        *uid = new;
                    }
                }
            }
        }
        let targets = self.comments.iter_mut().map(|c| &mut c.target);
        for target in targets.chain(self.notebook.targets_mut()) {
            renamed(target, rename);
        }
        // Selection set members (mitcad#2219).
        for set in &mut self.selection_sets {
            for member in &mut set.members {
                renamed(member, rename);
            }
        }
        // Decals' faces and occurrences (mitcad#2527), without their names
        // and images.
        for decal in &mut self.decals {
            let mut place = (decal.face.clone(), decal.occurrence.clone());
            renamed(&mut place, rename);
            (decal.face, decal.occurrence) = place;
        }
        // A drawing, and a sheet of one, without a renamed body stays
        // shared (mitcad#4828).
        for drawing in &mut self.drawings {
            if !shows(drawing.component) {
                continue;
            }
            Shared::change(drawing, |drawing| {
                drawing.change_model_refs(|reference| reference.rename(rename))
            });
        }
        // Image references, gravity, the CAM, mass overrides and View ›
        // Show per occurrence (mitcad#6508).
        self.rename_placed(rename);
        self.rename_shown(rename, shows);
        self.rename_analyses(rename, standing);
        // Simulation studies (mitcad#6512). They name faces apart from the
        // body: it stands beside them here, as elsewhere (mitcad#7689).
        self.follow_studies(&standing.studies, &|about, names, path| match about {
            Some(About::Body(body)) if standing.studies.knows(body) => {
                let mut beside = json!({"body": body, "names": names.take()});
                renamed_at(&mut beside, path, rename);
                *names = beside["names"].take();
            }
            _ => {
                renamed_at(names, path, rename);
            }
        });
    }

    /// Isolate, unselectable items, the shown origins, the Display States'
    /// light bulbs, explode views and contact sets through a rename
    /// (mitcad#6512).
    fn rename_shown(
        &mut self,
        rename: &dyn Fn(&mut Value) -> bool,
        shows: &dyn Fn(ComponentUid) -> bool,
    ) {
        self.follow_isolated(&|item| renamed(item, rename));
        // What the view does not pick, and the shown origins (mitcad#6520).
        self.follow_unselectable(&|item| {
            renamed(item, rename);
        });
        self.follow_occurrence_origins(&|path| {
            let mut item = (path.clone(),);
            if renamed(&mut item, rename) {
                *path = item.0;
            }
        });
        for saved in &mut self.display_states {
            let bulbs: Vec<(BodyUid, bool)> = saved
                .bodies
                .iter()
                .filter_map(|(body, shown)| {
                    let mut new = *body;
                    renamed(&mut new, rename).then_some((new, *shown))
                })
                .collect();
            for (body, shown) in bulbs {
                saved.bodies.entry(body).or_insert(shown);
            }
        }
        for view in &mut self.explode_views {
            if !shows(view.component) {
                continue;
            }
            for step in &mut view.steps {
                rename_paths(&mut step.occurrences, rename);
                let mut bodies: Vec<BodyUid> = Vec::with_capacity(step.bodies.len());
                for mut body in std::mem::take(&mut step.bodies) {
                    renamed(&mut body, rename);
                    if !bodies.contains(&body) {
                        bodies.push(body);
                    }
                }
                step.bodies = bodies;
                step.follow_placed_bodies(&mut |mut placed| {
                    renamed(&mut placed, rename);
                    Some(placed)
                });
                for axis in [&mut step.direction, &mut step.axis].into_iter().flatten() {
                    renamed(axis, rename);
                }
            }
        }
        for set in &mut self.contact_sets {
            rename_paths(&mut set.occurrences, rename);
        }
    }

    /// The analyses through a rename (mitcad#6512). One that could not be
    /// kept with its new names stays as it was, and says what is gone.
    fn rename_analyses(&mut self, rename: &dyn Fn(&mut Value) -> bool, standing: &Standing) {
        let mut analyses = std::mem::take(&mut self.analyses);
        let mut overlaps = std::mem::take(&mut self.accepted_overlaps);
        let stays = |old: BodyUid, new: BodyUid| {
            standing.owner(old).is_some_and(|owner| {
                self.assembly.exists(owner)
                    && self
                        .entry(new.feature)
                        .is_none_or(|made| made.component != owner)
            })
        };
        let change = RenamedAnalysis {
            rename,
            standing,
            stays: &stays,
        };
        for analysis in &mut analyses {
            let was = analysis.clone();
            follow_analysis(&mut analysis.def, &change);
            if analysis.check().is_err() {
                *analysis = was;
            }
        }
        // The bodies of accepted overlaps (mitcad#7242), as a check's.
        follow_overlaps(&mut overlaps, &change);
        self.accepted_overlaps = overlaps;
        self.analyses = analyses;
    }
}

/// Occurrence paths renamed, each listed once; one that is the root's now
/// goes.
fn rename_paths(paths: &mut Vec<OccurrencePath>, rename: &dyn Fn(&mut Value) -> bool) {
    let mut followed: Vec<OccurrencePath> = Vec::with_capacity(paths.len());
    for path in std::mem::take(paths) {
        let mut item = (path,);
        renamed(&mut item, rename);
        if !item.0.is_empty() && !followed.contains(&item.0) {
            followed.push(item.0);
        }
    }
    *paths = followed;
}

/// A body's new path for its old one, from the root or from the component
/// given (a drawing's); `None` keeps the old one.
type PathMap<'a> = dyn Fn(ComponentUid, &[OccurrenceUid]) -> Option<Vec<OccurrenceUid>> + 'a;

/// Comment targets (the Notebook's too), decals on faces and drawings'
/// recorded bodies and picks of `bodies` take the paths `map` gives for their old ones (from
/// the root, or from a drawing's component, as the first argument says);
/// `None` leaves a path as it was. A body a drawing records without a path
/// is found wherever the design places it; a decal without one still finds
/// the body's only placement.
fn follow_body_paths<'a>(
    targets: impl Iterator<Item = &'a mut CommentTarget>,
    decals: &mut [Decal],
    drawings: &mut [SharedDrawing],
    bodies: &[BodyUid],
    map: &PathMap<'_>,
) {
    for target in targets {
        if target.body.is_some_and(|b| bodies.contains(&b))
            && let Some(path) = target.occurrence.as_mut()
            && let Some(new) = map(ComponentUid::ROOT, &path.0)
        {
            path.0 = new;
        }
    }
    // Decals on faces of the moved bodies (mitcad#2527), their paths from
    // the root.
    for decal in decals {
        if let GeomRef::Face { body, .. } = &decal.face
            && bodies.contains(body)
            && let Some(path) = decal.occurrence.as_mut()
            && let Some(new) = map(ComponentUid::ROOT, &path.0)
        {
            path.0 = new;
        }
    }
    // A drawing, and a sheet of one, that keeps no path of the bodies stays
    // shared (mitcad#4828): each is changed on a copy kept only when a path
    // changed. A recorded body without a path is found wherever it is
    // placed; a pick without one is on the body in the drawing's component.
    for drawing in drawings {
        let from = drawing.component;
        Shared::change(drawing, |drawing| {
            drawing.change_model_refs(|reference| {
                reference
                    .body
                    .as_deref()
                    .is_some_and(|body| bodies.contains(body))
                    && reference.repath(|path| map(from, path))
            })
        });
    }
}

/// `item` with the references `rename` renames in its JSON form; as it was
/// when it does not read back. Whether it was renamed.
pub(super) fn renamed<T: Serialize + DeserializeOwned>(
    item: &mut T,
    rename: &dyn Fn(&mut Value) -> bool,
) -> bool {
    let Ok(mut value) = serde_json::to_value(&*item) else {
        return false;
    };
    if rename(&mut value)
        && let Ok(new) = serde_json::from_value(value)
    {
        *item = new;
        return true;
    }
    false
}

/// The names in `item`, seen at `path`, and the path renamed together:
/// `rename` reads a name by the path beside it. Whether anything changed.
pub(super) fn renamed_at<T: Serialize + DeserializeOwned>(
    item: &mut T,
    path: &mut OccurrencePath,
    rename: &dyn Fn(&mut Value) -> bool,
) -> bool {
    let Ok(names) = serde_json::to_value(&*item) else {
        return false;
    };
    let mut both = (names, path.clone());
    if renamed(&mut both, rename)
        && let Ok(new) = serde_json::from_value(both.0)
    {
        *item = new;
        *path = both.1;
        return true;
    }
    false
}
