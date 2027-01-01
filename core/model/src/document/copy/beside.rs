// SPDX-License-Identifier: MIT
//! What is kept beside the timeline follows an occurrence made unique
//! (mitcad#6505). Analyses, annotations, comments, decals, selection sets,
//! print plates, point clouds, contact sets, Isolate, explode views and
//! drawings name occurrences by their paths, and bodies, faces, edges,
//! sketches and construction geometry by the features that made them. Make
//! Unique gives the occurrence a copy of its component, so a path through
//! it leads to the copy's parts from then on, and what is named at its end
//! is the copy's ([`DocState::follow_unique_beside`]). What is seen through
//! the component's other occurrences stays the original's.
//!
//! A reference that gives no path is read as its store reads it
//! ([`Seen`]):
//!
//! - as its component's only placement: the copy's when that placement led
//!   through the occurrence;
//! - as every placement of its body (an interference check's body, an
//!   obstacle, a drawing view's recorded body): the copy's body is named
//!   beside it when the body stays placed elsewhere as well;
//! - an analysed body as the placement it is analysed at, its first shown
//!   one ([`Standing`]).
//!
//! A pick on a body outside that took faces from the occurrence (a
//! Combine's target, a Derive's body) names them as the body has them now
//! ([`Brought::on_body`], as the looks of those faces).
//!
//! Image references, the direction of gravity, the CAM, mass overrides and
//! View › Show per occurrence follow the same way (mitcad#6507), and so do
//! the values joints have for a flexible occurrence alone (`beside/joints.rs`).
//! A Display State keeps for the copy's parts the light bulbs and folders
//! it keeps for the original's (mitcad#6508). A simulation study
//! (mitcad#6512, `document/follow_studies.rs`) studies the copy's body where
//! it studied the original's in the occurrence. The view goes on leaving out
//! what was unselectable in the occurrence, and the origins shown in it stay
//! shown (mitcad#6520). A sketch made in the occurrence is drawn there still,
//! as the copy's (mitcad#6523).

/// The values of joints: flexible occurrences' own, motion studies' and
/// Assembly Positions' (mitcad#6507).
mod joints;

use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::brought::{Brought, Scope};
use super::unique::Reach;
use super::{CopyNames, DocState, Ids, remap_keeping};
use crate::document::accepted_overlaps::follow_overlaps;
use crate::document::analysis_references::{AnalysisChange, follow_analysis};
use crate::document::follow_paths::renamed;
use crate::document::follow_studies::StudyStanding;
use crate::document::save_component::occurrence_path;
use crate::document::{
    CommentTarget, ComponentCopy, Document, InterferenceBody, Isolated, MassOverride, MassTarget,
    MeasurePick, SetMember, Unselectable,
};
use crate::drawing::annotate_def::ViewPick;
use crate::drawing::def::{DrawingSheet, DrawingView, Subject, SubjectBody};
use crate::drawing::review_def::SubjectScope;
use crate::drawing::shared::Shared;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::first_path;
use crate::placed_references::{About, PlacedReference};
use crate::print_plates::PlateTarget;

/// Where the bodies stand before Make Unique, for the references without a
/// path. Empty when nothing beside the timeline can name a body.
#[derive(Default)]
#[doc(hidden)]
pub struct Standing {
    /// The component of each body at the marker.
    owners: BTreeMap<BodyUid, ComponentUid>,
    /// The placement an analysis reads each body at: its first shown one,
    /// else its first ([`Document::print_placements`]).
    analysed: BTreeMap<BodyUid, Vec<OccurrenceUid>>,
    /// What the simulation studies name (mitcad#6512).
    pub(in crate::document) studies: StudyStanding,
}

impl Standing {
    pub(in crate::document) fn owner(&self, body: BodyUid) -> Option<ComponentUid> {
        self.owners.get(&body).copied()
    }

    /// The placement an analysis reads the body at.
    pub(in crate::document) fn analysed_at(&self, body: BodyUid) -> Option<&[OccurrenceUid]> {
        self.analysed.get(&body).map(Vec::as_slice)
    }
}

impl<K: Kernel> Document<K> {
    /// Where the bodies stand now ([`Standing`]).
    #[doc(hidden)]
    pub fn standing(&self) -> Standing {
        let state = &self.state;
        let mut standing = Standing::default();
        if !state.names_bodies_beside() {
            return standing;
        }
        standing.owners = self
            .result
            .owners
            .keys()
            .filter_map(|body| Some((*body, self.body_component(*body)?)))
            .collect();
        standing.studies = self.study_standing();
        if state.analyses.is_empty() {
            return standing;
        }
        let mut analysed: BTreeMap<BodyUid, (bool, Vec<OccurrenceUid>)> = BTreeMap::new();
        for instance in self.instances() {
            match analysed.entry(instance.body) {
                Entry::Vacant(first) => {
                    first.insert((instance.visible, instance.path));
                }
                Entry::Occupied(mut found) => {
                    if instance.visible && !found.get().0 {
                        found.insert((true, instance.path));
                    }
                }
            }
        }
        standing.analysed = analysed
            .into_iter()
            .map(|(body, (_, path))| (body, path))
            .collect();
        standing
    }
}

/// What a reference shows, seen where its path (or its store) says.
enum Seen<'a> {
    /// What the occurrence made unique places: the copy's now.
    Copy,
    /// Without a path: the same, and it through other occurrences as well.
    Both,
    /// A body outside that took names from the occurrence.
    Brought(Scope<'a>),
    /// What it showed before.
    Same,
}

/// Whether the placements of a component lead through the occurrence made
/// unique, and whether others do not.
#[derive(Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct Placed {
    through: bool,
    elsewhere: bool,
}

/// What the references beside the timeline follow.
pub(super) struct Beside<'a> {
    /// The design before Make Unique.
    pub source: &'a DocState,
    pub(super) reach: &'a Reach,
    pub copy: &'a ComponentCopy,
    /// The copied components, each with its copy.
    pub components: &'a BTreeMap<ComponentUid, ComponentUid>,
    pub names: &'a CopyNames,
    pub brought: &'a Brought<'a>,
    pub standing: &'a Standing,
    /// Where a component is placed in another, asked before
    /// ([`Beside::placed`]).
    pub places: Places,
}

/// The answers of [`Beside::placed`] so far.
#[derive(Default)]
#[doc(hidden)]
pub struct Places(RefCell<BTreeMap<(ComponentUid, ComponentUid), Placed>>);

impl Beside<'_> {
    /// A path that leads through the occurrence made unique goes on through
    /// the copy's parts; whether it changed.
    fn lead(&self, path: &mut OccurrencePath) -> bool {
        let Some(at) = path.0.iter().position(|o| self.reach.through.contains(o)) else {
            return false;
        };
        let mut changed = false;
        for occurrence in &mut path.0[at + 1..] {
            if let Some(copied) = self.copy.occurrences.get(occurrence) {
                *occurrence = *copied;
                changed = true;
            }
        }
        changed
    }

    fn owner(&self, about: About) -> Option<ComponentUid> {
        match about {
            About::Body(body) => self
                .standing
                .owners
                .get(&body)
                .copied()
                .or_else(|| Some(self.source.entry(body.feature)?.component)),
            About::Feature(feature) => Some(self.source.entry(feature)?.component),
        }
    }

    /// Where `from` places `component`, itself or inside what it places.
    fn placed(&self, from: ComponentUid, component: ComponentUid) -> Placed {
        if let Some(known) = self.places.0.borrow().get(&(from, component)) {
            return *known;
        }
        let assembly = &self.source.assembly;
        let mut placed = Placed {
            through: false,
            elsewhere: false,
        };
        if let Ok(above) = first_path(assembly, from, None) {
            for path in assembly.paths_to(component) {
                if let Some(below) = path.strip_prefix(above.as_slice()) {
                    if below.iter().any(|o| self.reach.through.contains(o)) {
                        placed.through = true;
                    } else {
                        placed.elsewhere = true;
                    }
                }
            }
        }
        self.places.0.borrow_mut().insert((from, component), placed);
        placed
    }

    /// What a reference shows whose path (none or an empty one: not given)
    /// leads from the component `from`.
    fn seen<'s>(
        &'s self,
        from: ComponentUid,
        path: Option<&OccurrencePath>,
        about: Option<About>,
    ) -> Seen<'s> {
        match path.filter(|path| !path.is_empty()) {
            Some(path) => {
                if self.reach.leads_into(path) {
                    return Seen::Copy;
                }
            }
            None => {
                if let Some(owner) = about.and_then(|about| self.owner(about))
                    && owner != from
                {
                    match self.placed(from, owner) {
                        Placed { through: false, .. } => {}
                        Placed {
                            elsewhere: false, ..
                        } => return Seen::Copy,
                        Placed { .. } => return Seen::Both,
                    }
                }
            }
        }
        self.outside(about)
    }

    /// What a reference shows that does not lead through the occurrence.
    fn outside(&self, about: Option<About>) -> Seen<'_> {
        let Some(About::Body(body)) = about else {
            return Seen::Same;
        };
        self.owner(About::Body(body))
            .and_then(|owner| self.brought.on_body(body, owner))
            .map_or(Seen::Same, Seen::Brought)
    }

    /// `item` with the names it holds as `ids` says; whether any changed.
    fn rename<T: Serialize + DeserializeOwned>(item: &mut T, ids: &Ids<'_>) -> bool {
        renamed(item, &|value: &mut Value| {
            let before = value.clone();
            remap_keeping(value, ids, &BTreeSet::new());
            *value != before
        })
    }

    /// `item` with the names of what it shows now; whether any changed.
    fn name<T: Serialize + DeserializeOwned>(&self, seen: &Seen<'_>, item: &mut T) -> bool {
        match seen {
            Seen::Copy => Self::rename(item, &Ids::Each(&self.names.uids)),
            Seen::Brought(scope) => Self::rename(item, &Ids::Came(*scope)),
            Seen::Both | Seen::Same => false,
        }
    }

    /// A reference with its path, both kept in `item`.
    fn item<T: Serialize + DeserializeOwned>(
        &self,
        from: ComponentUid,
        about: Option<About>,
        item: &mut T,
        path: fn(&mut T) -> &mut Option<OccurrencePath>,
    ) -> bool {
        let seen = self.seen(from, path(item).as_ref(), about);
        let led = path(item).as_mut().is_some_and(|path| self.lead(path));
        self.name(&seen, item) || led
    }

    /// References that stand for every placement of their body when they
    /// give no path: the copy's is put after one that is placed elsewhere
    /// too.
    fn each<T: Clone + Serialize + DeserializeOwned>(
        &self,
        from: ComponentUid,
        items: &mut Vec<T>,
        about: fn(&T) -> Option<About>,
        path: fn(&mut T) -> &mut Option<OccurrencePath>,
    ) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < items.len() {
            let named = about(&items[i]);
            if matches!(
                self.seen(from, path(&mut items[i]).as_ref(), named),
                Seen::Both
            ) {
                let mut copy = items[i].clone();
                if self.name(&Seen::Copy, &mut copy) {
                    i += 1;
                    items.insert(i, copy);
                    changed = true;
                }
            } else {
                changed |= self.item(from, named, &mut items[i], path);
            }
            i += 1;
        }
        changed
    }

    /// What a mass override is set on now, with the copy's own beside one
    /// that holds at every placement: the copied component and its bodies
    /// weigh what they did (mitcad#6507).
    fn mass_targets(&self, target: &MassTarget) -> Vec<MassTarget> {
        let led = |path: &[OccurrenceUid]| {
            let mut path = OccurrencePath(path.to_vec());
            self.lead(&mut path);
            path
        };
        match target {
            MassTarget::Component(component) => {
                let copied = self.components.get(component);
                std::iter::once(target.clone())
                    .chain(copied.map(|copied| MassTarget::Component(*copied)))
                    .collect()
            }
            MassTarget::Body(body) => {
                let mut targets = vec![target.clone()];
                let mut copied = *body;
                if self
                    .owner(About::Body(*body))
                    .is_some_and(|owner| self.components.contains_key(&owner))
                    && self.name(&Seen::Copy, &mut copied)
                {
                    targets.push(MassTarget::Body(copied));
                }
                targets
            }
            MassTarget::BodyAt(body, path) => {
                let was = OccurrencePath(path.clone());
                let seen = self.seen(ComponentUid::ROOT, Some(&was), Some(About::Body(*body)));
                let mut body = *body;
                self.name(&seen, &mut body);
                vec![MassTarget::BodyAt(body, led(path).0)]
            }
            MassTarget::Occurrence(path) => vec![MassTarget::Occurrence(led(path).0)],
        }
    }

    /// Geometry of the design with its path from the root beside it.
    fn geometry(&self, path: &mut Option<OccurrencePath>, geometry: &mut GeomRef) {
        let seen = self.seen(ComponentUid::ROOT, path.as_ref(), About::geometry(geometry));
        if let Some(path) = path {
            self.lead(path);
        }
        self.name(&seen, geometry);
    }

    fn comment(&self, target: &mut CommentTarget) {
        // A feature of the timeline is the original's still, and so is the
        // CAM.
        if target.feature.is_some() || target.is_cam() {
            return;
        }
        // A free point is in its component's coordinates, which the copy
        // has too.
        if let Some(component) = target.component {
            let through = match target.occurrence.as_ref().filter(|path| !path.is_empty()) {
                Some(path) => self.reach.leads_into(path),
                None => {
                    self.placed(ComponentUid::ROOT, component)
                        == Placed {
                            through: true,
                            elsewhere: false,
                        }
                }
            };
            if through && let Some(copied) = self.components.get(&component) {
                target.component = Some(*copied);
            }
        }
        let about = target
            .body
            .map(About::Body)
            .or_else(|| target.sketch.map(About::Feature));
        self.item(ComponentUid::ROOT, about, target, |target| {
            &mut target.occurrence
        });
    }

    fn member(&self, member: &mut SetMember) {
        let (about, path) = match member {
            SetMember::Body { body, occurrence } => (Some(About::Body(*body)), occurrence),
            SetMember::Occurrence { occurrence } => (None, occurrence),
            SetMember::Feature {
                feature,
                occurrence,
            } => (Some(About::Feature(*feature)), occurrence),
        };
        let seen = self.seen(ComponentUid::ROOT, Some(&*path), about);
        self.lead(path);
        self.name(&seen, member);
    }

    fn isolated(&self, item: &mut Isolated) {
        let mut path = occurrence_path(&item.occurrence).map(OccurrencePath);
        let seen = self.seen(
            ComponentUid::ROOT,
            path.as_ref(),
            item.body.map(About::Body),
        );
        if let Some(path) = &mut path
            && self.lead(path)
        {
            item.occurrence = path.to_string();
        }
        if let Some(body) = &mut item.body {
            self.name(&seen, body);
        }
    }

    /// A body, a sketch or an occurrence the view does not pick
    /// (mitcad#6520).
    fn unselectable(&self, item: &mut Unselectable) {
        let mut path = occurrence_path(&item.occurrence).map(OccurrencePath);
        let seen = self.seen(ComponentUid::ROOT, path.as_ref(), item.about());
        if let Some(path) = &mut path
            && self.lead(path)
        {
            item.occurrence = path.to_string();
        }
        if let Some(body) = &mut item.body {
            self.name(&seen, body);
        }
        if let Some(sketch) = &mut item.sketch {
            self.name(&seen, sketch);
        }
    }

    /// A pick of a drawing of `from`, with the second edge of where two
    /// edges cross, which has a body and a path of its own.
    fn view_pick(&self, from: ComponentUid, pick: &mut ViewPick) -> bool {
        let mut crossing = pick.crossing.take();
        let about = Some(About::Body(pick.body));
        let mut changed = self.item(from, about, pick, |pick| &mut pick.occurrence);
        if let Some(second) = crossing.as_deref_mut() {
            let about = Some(About::Body(second.body));
            changed |= self.item(from, about, second, |second| &mut second.occurrence);
        }
        pick.crossing = crossing;
        changed
    }

    /// The bodies a view of `from` records.
    fn view_bodies(&self, from: ComponentUid, bodies: &mut Vec<SubjectBody>) -> bool {
        self.each(
            from,
            bodies,
            |shown| Some(About::Body(shown.body)),
            |shown| &mut shown.occurrence,
        )
    }

    fn view(&self, from: ComponentUid, view: &mut DrawingView) -> bool {
        let mut changed = match &mut view.subject {
            Some(Subject::Occurrence { occurrence }) => self.lead(occurrence),
            Some(Subject::Bodies { bodies }) => self.view_bodies(from, bodies),
            Some(Subject::FlatPattern {
                body, occurrence, ..
            }) => {
                let seen = self.seen(from, occurrence.as_ref(), Some(About::Body(*body)));
                let led = occurrence.as_mut().is_some_and(|path| self.lead(path));
                self.name(&seen, body) || led
            }
            Some(Subject::Design | Subject::ModelSpace { .. } | Subject::DisplayState { .. })
            | None => false,
        };
        match &mut view.scope {
            Some(SubjectScope::Component {
                hidden,
                excluded,
                excluded_occurrences,
                ..
            }) => {
                changed |= self.view_bodies(from, hidden);
                changed |= self.view_bodies(from, excluded);
                for path in excluded_occurrences {
                    changed |= self.lead(path);
                }
            }
            Some(SubjectScope::Chosen) | None => {}
        }
        // With the curves its sketches project from its edges and what its
        // local sections' depths are measured to (mitcad#6460, mitcad#6651).
        let projected = view
            .sketches
            .iter_mut()
            .flat_map(|s| s.links.iter_mut().filter_map(|l| l.edge_mut()));
        let depths = view
            .local_sections
            .iter_mut()
            .filter_map(|s| s.depth_from.as_mut())
            .map(|d| &mut d.pick);
        let picks = view
            .annotations
            .iter_mut()
            .flat_map(|a| a.all_picks_mut())
            .chain(view.sketch.iter_mut().flat_map(|s| s.refs_mut()))
            .chain(projected)
            .chain(depths);
        for pick in picks {
            changed |= self.view_pick(from, pick);
        }
        for line in &mut view.lines {
            let about = line.body.map(About::Body);
            changed |= self.item(from, about, line, |line| &mut line.occurrence);
        }
        for mark in &mut view.hidden_marks {
            let about = Some(About::Body(mark.body));
            changed |= self.item(from, about, mark, |mark| &mut mark.occurrence);
        }
        for choice in &mut view.body_edges {
            let about = choice.body.map(About::Body);
            changed |= self.item(from, about, choice, |choice| &mut choice.occurrence);
        }
        for hidden in &mut view.hidden_placements {
            let about = hidden.body.map(About::Body);
            changed |= self.item(from, about, hidden, |hidden| &mut hidden.occurrence);
        }
        changed
    }

    /// A sheet of a drawing of `from`; whether anything changed.
    fn sheet(&self, from: ComponentUid, sheet: &mut DrawingSheet) -> bool {
        let mut changed = false;
        for view in &mut sheet.views {
            changed |= self.view(from, view);
        }
        for choice in &mut sheet.hatches {
            let about = choice.body.map(About::Body);
            changed |= self.item(from, about, choice, |choice| &mut choice.occurrence);
        }
        for link in &mut sheet.links {
            for end in link.ends_mut() {
                if let Some(pick) = end.pick_mut() {
                    changed |= self.view_pick(from, pick);
                }
            }
        }
        changed
    }
}

impl AnalysisChange for Beside<'_> {
    /// Also a reference of an image, of gravity or of the CAM (mitcad#6507).
    fn reference(&self, reference: &mut PlacedReference<'_>) {
        let seen = self.seen(
            ComponentUid::ROOT,
            reference.occurrence(),
            reference.about(),
        );
        if let Some(path) = reference.occurrence_mut() {
            self.lead(path);
        }
        if matches!(seen, Seen::Copy | Seen::Brought(_)) {
            let mut named = reference.named();
            if self.name(&seen, &mut named) {
                reference.set_named(named);
            }
        }
    }

    fn analysed<T: Serialize + DeserializeOwned>(&self, body: BodyUid, item: &mut T) {
        let through = self
            .standing
            .analysed_at(body)
            .is_some_and(|path| path.iter().any(|o| self.reach.through.contains(o)));
        let seen = if through {
            Seen::Copy
        } else {
            self.outside(Some(About::Body(body)))
        };
        self.name(&seen, item);
    }

    fn pick(&self, pick: &mut MeasurePick) {
        self.item(ComponentUid::ROOT, About::pick(pick), pick, |pick| {
            &mut pick.occurrence
        });
    }

    fn obstacles(&self, obstacles: &mut Vec<MeasurePick>) {
        self.each(ComponentUid::ROOT, obstacles, About::pick, |pick| {
            &mut pick.occurrence
        });
    }

    fn checked(&self, bodies: &mut Vec<InterferenceBody>) {
        self.each(
            ComponentUid::ROOT,
            bodies,
            |checked| Some(About::Body(checked.body)),
            |checked| &mut checked.occurrence,
        );
    }
}

impl DocState {
    /// Whether anything beside the timeline can name a body.
    fn names_bodies_beside(&self) -> bool {
        !(self.analyses.is_empty()
            && self.annotations.is_empty()
            && self.comments.is_empty()
            && self.notebook.pages.is_empty()
            && self.notebook.places.is_empty()
            && self.decals.is_empty()
            && self.selection_sets.is_empty()
            && self.accepted_overlaps.is_empty()
            && self.print_plates.is_empty()
            && self.display.isolated.is_empty()
            && self.display.unselectable.is_empty()
            && self.display_states.is_empty()
            && self.explode_views.is_empty()
            && self.drawings.is_empty()
            && self.image_references.is_empty()
            && self.gravity.is_none()
            && self.cam.setups.is_empty()
            && self.cam.nests.is_empty()
            && !self.has_masses()
            && self.simulation.is_empty())
    }

    /// After Make Unique: what is kept beside the timeline shows through
    /// the occurrence what it showed, the copy's now (the module
    /// documentation).
    pub(super) fn follow_unique_beside(&mut self, beside: &Beside<'_>) {
        let root = ComponentUid::ROOT;
        for analysis in &mut self.analyses {
            follow_analysis(&mut analysis.def, beside);
        }
        // Accepted overlaps (mitcad#7242).
        follow_overlaps(&mut self.accepted_overlaps, beside);
        for annotation in &mut self.annotations {
            for pick in annotation.picks_mut() {
                beside.pick(pick);
            }
        }
        for comment in &mut self.comments {
            beside.comment(&mut comment.target);
        }
        for target in self.notebook.targets_mut() {
            beside.comment(target);
        }
        for decal in &mut self.decals {
            beside.geometry(&mut decal.occurrence, &mut decal.face);
        }
        for member in self.selection_sets.iter_mut().flat_map(|s| &mut s.members) {
            beside.member(member);
        }
        for item in self.print_plates.iter_mut().flat_map(|p| &mut p.items) {
            match &mut item.target {
                PlateTarget::Occurrence(path) => {
                    let mut led = OccurrencePath(std::mem::take(path));
                    beside.lead(&mut led);
                    *path = led.0;
                }
                PlateTarget::Body(body) => {
                    let seen = beside.seen(root, None, Some(About::Body(*body)));
                    beside.name(&seen, body);
                }
            }
        }
        for path in self
            .point_clouds
            .iter_mut()
            .filter_map(|cloud| cloud.occurrence.as_mut())
            .chain(
                self.contact_sets
                    .iter_mut()
                    .flat_map(|s| &mut s.occurrences),
            )
        {
            beside.lead(path);
        }
        for item in self
            .display
            .isolated
            .iter_mut()
            .chain(self.display_states.iter_mut().flat_map(|s| &mut s.isolated))
        {
            beside.isolated(item);
        }
        self.follow_unselectable(&|item| beside.unselectable(item));
        self.follow_occurrence_origins(&|path| {
            beside.lead(path);
        });
        // A sketch made in the occurrence is the copy's now (mitcad#6523).
        self.follow_sketch_places(&|sketch, path| {
            let seen = beside.seen(root, Some(&*path), Some(About::Feature(*sketch)));
            beside.lead(path);
            beside.name(&seen, sketch);
        });
        for view in &mut self.explode_views {
            for step in &mut view.steps {
                for path in &mut step.occurrences {
                    beside.lead(path);
                }
                for body in &mut step.bodies {
                    let seen = beside.outside(Some(About::Body(*body)));
                    beside.name(&seen, body);
                }
                step.follow_placed_bodies(&mut |mut placed| {
                    let seen = if beside.reach.leads_into(&placed.occurrence) {
                        Seen::Copy
                    } else {
                        beside.outside(Some(About::Body(placed.body)))
                    };
                    beside.lead(&mut placed.occurrence);
                    beside.name(&seen, &mut placed.body);
                    Some(placed)
                });
                for axis in [&mut step.direction, &mut step.axis].into_iter().flatten() {
                    let Some(geometry) = &mut axis.geometry else {
                        continue;
                    };
                    // (An empty path is the view's component itself.)
                    let about = About::geometry(geometry);
                    let seen = if beside.reach.leads_into(&axis.occurrence) {
                        Seen::Copy
                    } else {
                        beside.outside(about)
                    };
                    beside.lead(&mut axis.occurrence);
                    beside.name(&seen, geometry);
                }
            }
        }
        for drawing in &mut self.drawings {
            let from = drawing.component;
            // The copied components' own drawings name the copy already
            // (`DocState::copy_drawings`).
            if !beside.source.assembly.exists(from) {
                continue;
            }
            Shared::change(drawing, |drawing| {
                let mut changed = drawing.change_sheets(|sheet| beside.sheet(from, sheet));
                for part in drawing.cut_sheet.iter_mut().flat_map(|cut| &mut cut.parts) {
                    let about = Some(About::Body(part.body));
                    changed |= beside.item(from, about, part, |part| &mut part.occurrence);
                }
                changed
            });
        }
        // Image references, the direction of gravity and the CAM
        // (mitcad#6507).
        for mut reference in self.placed_references_mut() {
            beside.reference(&mut reference);
        }
        // (What a link gives inside the copied component is the copy's own:
        // `source` has it as the design's own, mitcad#8185.)
        let own = &beside.source.mass_overrides;
        let before = std::mem::take(&mut self.mass_overrides);
        let followed = |all: &BTreeMap<MassTarget, MassOverride>, known: bool| {
            all.iter()
                .flat_map(|(target, value)| {
                    beside
                        .mass_targets(target)
                        .into_iter()
                        .map(move |target| (target, *value))
                })
                .filter(|(target, _)| {
                    (before.contains_key(target) || own.contains_key(target)) == known
                })
                .collect::<Vec<_>>()
        };
        self.mass_overrides = followed(&before, true)
            .into_iter()
            .chain(followed(own, false))
            .collect();
        // View › Show per occurrence, the Display States' too.
        self.lead_shown_scopes(&|path| beside.lead(path));
        // The Display States' light bulbs and folders (mitcad#6508), then
        // the origins hidden without a choice (mitcad#7679): the folders
        // copied take the place of a copy's whole entry.
        for saved in &mut self.display_states {
            saved.keep_for_copy(beside.copy, beside.components);
        }
        self.copy_saved_origins(beside.components);
        // Simulation studies (mitcad#6512).
        self.follow_studies(&beside.standing.studies, &|about, names, path| {
            let seen = beside.seen(root, Some(&*path), about);
            beside.lead(path);
            beside.name(&seen, names);
        });
        self.follow_unique_joints(beside);
    }
}
