// SPDX-License-Identifier: MIT
//! Edit in Place (mitcad#2321, GitHub mitcad/Mitcad#598): a linked
//! component edited inside the assembly that holds it, its changes going
//! to the linked design's own file.
//!
//! Two documents take part: the holder, whose component is linked from a
//! design file, and that design's own document. The holder gives the
//! assembly around the component ([`Document::in_place_context`]): every
//! other body as it is placed now, in the component's coordinates. The
//! linked design shows it while it is edited in place
//! ([`Document::begin_in_place`]): a component of its own (`in_place`, read
//! only, see `DocState::editable`) holding those bodies in a base feature,
//! so that they are drawn, picked and measured as any other geometry. That
//! feature is first in the timeline and not in the timeline the user sees
//! (mitcad#2353, [`Document::in_place_leading`]): the timeline query and
//! the positions of commands are the design's own. It
//! is runtime only: a save leaves it out ([`Document::saved_state`]), undo
//! does not go back past the steps made in the mode, and
//! [`Document::end_in_place`] takes it out of the state and of every step.
//!
//! A pick of that geometry cannot go with the design, which must still open
//! on its own: after each command in the mode, what the design's features
//! refer to in the assembly is frozen where it is now, as Save Component as
//! Design freezes what a component refers to outside it
//! (`save_component.rs`): a sketch on one of its faces lies on a fixed
//! plane, a projection keeps its curves unlinked, a body read becomes a
//! hidden copy ([`Document::freeze_in_place_picks`], in the command's undo
//! step, with a line in words for each). A cut scope's exclusions of the
//! assembly go without a line (mitcad#6250): an automatic cut never reaches
//! it (`features/extrude_scope.rs`). A joint to the assembly cannot be
//! frozen and is refused. A projection made with Link to Assembly is not
//! frozen: it stays linked to the assembly's file (mitcad#3496,
//! `assembly_projections.rs`), for which the mode keeps where each body
//! shown is in the holder ([`InPlaceSource`]).
//!
//! A component inside a design linked with its components (mitcad#2209), a
//! sub-assembly of it, is edited in place too (mitcad#3657): the design
//! edited is the linked design's own file, with the assembly around the
//! linked design as its context and that component active in it
//! ([`InPlaceContext::inner`]); when the mode ends, the linked design takes
//! the edit as a whole.
//!
//! When the mode ends, the holder takes the design's bodies as Update Link
//! does, in one undo step `Edit in Place <name>`
//! ([`Document::take_in_place_edit`]); its link records the file's digest
//! when the source design is saved. Pending edits stay outside the holder.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use super::assembly_projection_cycles::HolderDesign;
use super::components::{digest, followed_link};
use super::link_updates::{LinkRead, LinksUpdated};
use super::save_component::{CutKind, CutReference};
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, inverse};
use crate::exchange::ImportBody;
use crate::features::extrude_scope::CutScope;
use crate::features::{BaseDef, FeatureDef, FeatureEntry, PatternObjects};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The assembly around a linked component, as the holder gives it to the
/// linked design edited in place.
pub struct InPlaceContext<S> {
    /// The linked component in the holder.
    pub component: ComponentUid,
    /// Its name in the holder.
    pub name: String,
    /// The holder's other bodies as they are placed now, in the
    /// component's coordinates (where its first occurrence places it).
    pub bodies: Vec<ImportBody<S>>,
    /// Where each of `bodies` is in the holder, in the same order, for
    /// projections linked to the assembly (mitcad#3496).
    pub sources: Vec<InPlaceSource<S>>,
    /// The occurrence of the component the bodies are placed around (its
    /// first), from the holder's root, and its names.
    pub edited: Vec<OccurrenceUid>,
    pub edited_name: String,
    /// The holder's file, when the application gives it: projections
    /// linked to the assembly record it.
    pub file: Option<std::path::PathBuf>,
    /// The holder's definition, its folder and the design's file as it
    /// links it: Link to Assembly refuses geometry made from the design
    /// through other designs (mitcad#3557).
    pub holder: Option<Arc<HolderDesign>>,
    /// A component inside a design linked with its components edited in
    /// place (mitcad#3657): the design's own component it stands for,
    /// active while the design is edited. None: the design's root.
    pub inner: Option<ComponentUid>,
}

/// Where a body of the assembly shown around a design edited in place is
/// in the holder (mitcad#3496).
#[derive(Clone)]
pub struct InPlaceSource<S> {
    /// The occurrences from the holder's root to the body's component.
    pub path: Vec<OccurrenceUid>,
    /// Their names joined by `/`.
    pub path_name: String,
    /// The body in the holder.
    pub body: BodyUid,
    /// Its shape as the holder has it, in its component's coordinates:
    /// its faces and edges have the holder's names.
    pub shape: S,
    /// What took it into the design's coordinates.
    pub transform: Transform,
    /// It is part of another placement of the design itself (a second
    /// component linked from the same file): a projection linked to it
    /// would be a circular reference.
    pub circular: bool,
}

/// The holder's side of a design edited in place, kept while the mode
/// lasts for projections linked to the assembly (mitcad#3496).
#[doc(hidden)]
pub struct InPlaceLinks<S> {
    pub component: ComponentUid,
    pub edited: Vec<OccurrenceUid>,
    pub edited_name: String,
    pub file: Option<std::path::PathBuf>,
    pub sources: Vec<InPlaceSource<S>>,
    pub holder: Option<Arc<HolderDesign>>,
}

/// A design edited in place (runtime only, never saved or undone).
#[derive(Debug, Clone, PartialEq)]
pub struct InPlaceMode {
    /// The holder's name, as the user knows it (its file's name).
    pub holder: String,
    /// The linked component's name in the holder.
    pub name: String,
    /// The component here that shows the assembly around the design.
    pub component: ComponentUid,
    /// Its occurrence, in the root.
    pub occurrence: OccurrenceUid,
    /// Its base feature, holding the assembly's bodies; None when the
    /// assembly has no other body.
    pub feature: Option<FeatureUid>,
    /// The revision as the mode began: the same revision when it ends
    /// means nothing was changed (or every change undone).
    pub revision: u64,
}

impl<K: Kernel> Document<K> {
    /// The link of a component that may be edited in place (mitcad#2321): a
    /// design linked from a file, shown in full; for a component inside a
    /// design linked with its components (mitcad#2209), that design's link
    /// (mitcad#3657). Refused with the reason in words for anything else: a
    /// library part, a design linked with options (its options are its own)
    /// and one shown by its envelope.
    fn in_place_link(&self, component: ComponentUid) -> Result<&ExternalLink, ModelError> {
        let a = &self.state.assembly;
        if !a.exists(component) || component.is_root() {
            return Err(invalid(format!(
                "{} is not a linked design; only a design linked from a file is edited in place",
                a.name(component)
            )));
        }
        let name = a.name(component);
        // A component inside a design linked with its components: that
        // design is edited, with the component active (mitcad#3657).
        if let Some(linked) = a.linked_in(component).filter(|l| *l != component) {
            let gone = a
                .component(linked)
                .and_then(|c| c.link.as_ref())
                .and_then(|l| l.tree.as_ref())
                .is_some_and(|tree| {
                    tree.components
                        .iter()
                        .filter(|c| c.component == component)
                        .all(|c| c.gone)
                });
            if gone {
                return Err(invalid(format!(
                    "{name} is no longer in the design of {}; Update Link reads it again",
                    a.name(linked)
                )));
            }
            return self.in_place_link(linked);
        }
        let def = a.component(component).expect("exists");
        let Some(link) = def.link.as_ref() else {
            return Err(invalid(format!(
                "{name} is not a linked design; only a design linked from a file is edited in place"
            )));
        };
        if def.library.is_some() {
            return Err(invalid(format!(
                "{name} is a library part; it changes only in its library"
            )));
        }
        // A board changes in its own file (mitcad#2648).
        if link.board.is_some() {
            return Err(invalid(format!(
                "{name} is a linked circuit board; it changes in its board file, and Update Link \
                 reads it again"
            )));
        }
        if self.state.options_part(component).is_some()
            || link
                .tree
                .as_ref()
                .is_some_and(|tree| tree.options.is_some())
        {
            return Err(invalid(format!(
                "{name} is linked with options; change the placement options, or open the shared source design"
            )));
        }
        if link.envelope.is_some() {
            return Err(invalid(format!(
                "{name} is shown by its envelope; show it in full first"
            )));
        }
        Ok(link)
    }

    /// The assembly around a linked component, to edit its design in place
    /// (mitcad#2321): the holder's other visible bodies as they are placed
    /// now, in the coordinates of the component where its first occurrence
    /// places it (of the design's root, where the component stands for
    /// the design's one component, mitcad#2429). The bodies of the component's own occurrences are left
    /// out. Refused for a component that is not edited in place
    /// ([`Document::in_place_link`]).
    pub fn in_place_context(
        &self,
        component: ComponentUid,
    ) -> Result<InPlaceContext<K::Shape>, ModelError> {
        let link = self.in_place_link(component)?;
        // A component inside a design linked with its components
        // (mitcad#3657): the assembly around that design, which is edited
        // with the component active.
        let clicked = component;
        let inner = self.in_place_inner(clicked);
        let component = self.in_place_holder(clicked);
        // A component that stands for its design's one component
        // (mitcad#2429) lies where the design's root places that one.
        let top = link
            .tree
            .as_ref()
            .and_then(|t| t.top)
            .map_or(Transform::IDENTITY, |t| t.placement);
        let a = &self.state.assembly;
        let path = crate::links::first_path(a, component, None).map_err(invalid)?;
        let into = top.after(&inverse(&self.path_transform(&path)));
        let own = |o: &OccurrenceUid| a.occurrence(*o).is_some_and(|o| o.component == component);
        // Another component linked from the design's own file (mitcad#3496):
        // what is in it is the design itself.
        let base = self.source_directory();
        let file_of = |path: &str| {
            followed_link(path, base.as_deref())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| path.to_owned())
        };
        let own_file = file_of(&link.path);
        let same_design = |o: &OccurrenceUid| {
            a.occurrence(*o)
                .and_then(|o| a.component(o.component))
                .and_then(|c| c.link.as_ref())
                .is_some_and(|l| file_of(&l.path) == own_file)
        };
        let mut bodies = Vec::new();
        let mut sources = Vec::new();
        for instance in self.instances() {
            if !instance.visible || instance.path.iter().any(own) {
                continue;
            }
            let Some(shape) = self.body_shape(instance.body) else {
                continue;
            };
            let transform = into.after(&instance.transform);
            let placed = if transform.is_identity() {
                shape.clone()
            } else {
                self.kernel()
                    .transform_shape(shape, &transform, None)
                    .map_err(|e| invalid(format!("{}: {e}", instance.name)))?
            };
            sources.push(InPlaceSource {
                circular: instance.path.iter().any(same_design),
                path: instance.path.clone(),
                path_name: instance.path_name.clone(),
                body: instance.body,
                shape: shape.clone(),
                transform,
            });
            bodies.push(ImportBody {
                name: Some(instance.name),
                color: None,
                face_colors: Vec::new(),
                shape: placed,
            });
        }
        // The design's file as the holder follows its link (mitcad#3557).
        let design = followed_link(&link.path, base.as_deref()).ok();
        Ok(InPlaceContext {
            component,
            name: a.name(clicked),
            bodies,
            sources,
            edited_name: a.path_name(&path),
            edited: path,
            file: None,
            holder: Some(Arc::new(HolderDesign {
                state: self.state.clone(),
                base,
                design,
            })),
            inner,
        })
    }

    /// The linked component whose design is edited in place for
    /// `component`: itself, or the design linked with its components that
    /// holds it (mitcad#3657).
    fn in_place_holder(&self, component: ComponentUid) -> ComponentUid {
        let a = &self.state.assembly;
        let mut at = component;
        // A tree never holds its own component; bounded all the same.
        for _ in 0..64 {
            match a.linked_in(at) {
                Some(linked) if linked != at => at = linked,
                _ => break,
            }
        }
        at
    }

    /// The design's own component that a component inside a design linked
    /// with its components stands for (mitcad#3657), when that design is the
    /// one edited; None for a linked design itself.
    fn in_place_inner(&self, component: ComponentUid) -> Option<ComponentUid> {
        let a = &self.state.assembly;
        let linked = a.linked_in(component).filter(|l| *l != component)?;
        if self.in_place_holder(component) != linked {
            return None;
        }
        let tree = a.component(linked)?.link.as_ref()?.tree.as_ref()?;
        tree.components
            .iter()
            .find(|c| c.component == component && !c.gone)
            .map(|c| c.source)
    }

    /// Starts editing this design in place in `holder` (its name as the
    /// user knows it): the assembly around it (`context`) shown in a read
    /// only component of its own, and the root active. No undo step, and
    /// a design that was saved stays so. Refused while it is edited in
    /// place already.
    pub fn begin_in_place(
        &mut self,
        context: InPlaceContext<K::Shape>,
        holder: &str,
    ) -> Result<InPlaceMode, ModelError> {
        if let Some(mode) = &self.in_place {
            return Err(invalid(format!(
                "this design is edited in place in {} already; finish there first",
                mode.holder
            )));
        }
        let mut next = self.state_to_edit();
        let name = next.free_component_name(&format!("{holder} (assembly)"));
        let made = next.assembly.create(Some(&name), None);
        if let Some(c) = next.assembly.component_mut(made) {
            c.in_place = true;
        }
        let occurrence = next
            .assembly
            .place(made, ComponentUid::ROOT, Transform::IDENTITY);
        // A design saved with an exclusion of the assembly around it
        // (mitcad#6250) may name the occurrence just made: it is none of
        // the design's, so it goes.
        change_cut_scopes(&mut next, &|scope| {
            scope.drop_exclusions_at(&|path| path.first() == Some(&occurrence));
        });
        // A sub-assembly edited from the assembly around its design
        // (mitcad#3657): active, as the component the user is in.
        if let Some(inner) = context.inner
            && !inner.is_root()
            && next.assembly.exists(inner)
        {
            next.assembly.active = inner;
        }
        let feature = if context.bodies.is_empty() {
            None
        } else {
            let bodies = self.base_bodies(&context.bodies)?;
            let uid = next.new_uid();
            let def = FeatureDef::Base(BaseDef {
                source: Some(format!("the assembly around {} in {holder}", context.name)),
                ..BaseDef::new(bodies)
            });
            let entry = FeatureEntry {
                uid,
                name: name.clone(),
                suppressed: false,
                component: made,
                def,
            };
            // First in the timeline (mitcad#2353): the timeline the user
            // sees starts after it ([`Document::in_place_leading`]), so
            // that its positions are the design's own.
            next.features.insert(0, Arc::new(entry));
            next.marker += 1;
            Some(uid)
        };
        self.replace_quietly(next)?;
        let mode = InPlaceMode {
            holder: holder.to_owned(),
            name: context.name,
            component: made,
            occurrence,
            feature,
            revision: self.revision,
        };
        self.in_place_checkpoint = Some(self.checkpoint(String::new()));
        self.in_place = Some(mode.clone());
        self.in_place_links = Some(Arc::new(InPlaceLinks {
            component: context.component,
            edited: context.edited,
            edited_name: context.edited_name,
            file: context.file,
            sources: context.sources,
            holder: context.holder,
        }));
        Ok(mode)
    }

    /// The design edited in place, while it is (mitcad#2321).
    pub fn in_place_mode(&self) -> Option<&InPlaceMode> {
        self.in_place.as_ref()
    }

    /// The features at the start of the timeline that show the assembly
    /// around the design edited in place (mitcad#2353): its base feature,
    /// which [`Document::begin_in_place`] puts first; none outside the
    /// mode. The timeline the user sees leaves them out and starts after
    /// them: its positions (the marker, an insert or reorder position) are
    /// these plus this number in [`Document::features`].
    pub fn in_place_leading(&self) -> usize {
        self.in_place.as_ref().map_or(0, |mode| {
            self.state
                .features
                .iter()
                .take_while(|f| f.component == mode.component)
                .count()
        })
    }

    /// Freezes what the design's features refer to in the assembly around
    /// it while it is edited in place (mitcad#2321), as Save Component as
    /// Design freezes what a component refers to outside it: run after
    /// each command, the freezing is part of that command's undo step.
    /// Returns a line in words for each reference frozen (or left out);
    /// none outside the mode. A joint or a pattern of the assembly's
    /// occurrence cannot be frozen: refused. The command's steps are the
    /// caller's to take back then, as when a cancel stops the freezing: it
    /// runs the command and this under [`Document::taken_back_if_failed`]
    /// (mitcad#6784), as Redo is gone once the command made its first step.
    pub fn freeze_in_place_picks(&mut self) -> Result<Vec<String>, ModelError> {
        let Some(mode) = self.in_place.clone() else {
            return Ok(Vec::new());
        };
        let around = mode.occurrence;
        if self.state.assembly.occurrence(around).is_none() {
            return Ok(Vec::new());
        }
        // Joints and patterns that place the assembly's occurrence.
        let joined = self.state.features[..self.state.marker]
            .iter()
            .filter(|f| f.component != mode.component)
            .find(|f| {
                let patterned = match &f.def {
                    FeatureDef::PatternAtPoints(p) => match &p.objects {
                        PatternObjects::Components { occurrences } => {
                            occurrences.iter().any(|path| path.0.contains(&around))
                        }
                        _ => false,
                    },
                    _ => false,
                };
                patterned || crate::joints::occurrences_used(&f.def).contains(&around)
            })
            .map(|f| f.name.clone());
        if let Some(name) = joined {
            return Err(invalid(format!(
                "{name} would join or place the assembly around the design, which it cannot \
                 while edited in place; make joints to the assembly in the assembly itself"
            )));
        }
        let inside: BTreeSet<ComponentUid> = std::iter::once(ComponentUid::ROOT)
            .chain(
                self.state
                    .assembly
                    .components
                    .iter()
                    .map(|c| c.uid)
                    .filter(|c| *c != mode.component),
            )
            .collect();
        let is_outside = |p: &[OccurrenceUid]| p.first() == Some(&around);
        let mut next = self.state_to_edit();
        let mut references = Vec::new();
        self.freeze_scoped(&mut next, None, &is_outside, &inside, &mut references)?;
        // What is noted is not all that changes: a cut scope loses its
        // exclusions of the assembly without a line (mitcad#6250). Without
        // a note no feature is added, only definitions differ.
        let same = next.features.len() == self.state.features.len()
            && next
                .features
                .iter()
                .zip(&self.state.features)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b);
        if references.is_empty() && same {
            return Ok(Vec::new());
        }
        let depth = self.undo_depth();
        let label = self.undo_label().unwrap_or("Edit in Place").to_owned();
        let named = label.clone();
        self.apply(move |state| {
            *state = next;
            Ok((named, ()))
        })?;
        if depth > 0 {
            self.merge_undo(depth - 1, &label);
        }
        Ok(references.iter().map(in_place_notice).collect())
    }

    /// Takes back changes made since the last explicit source save, or
    /// since entering this mode. A lending tab keeps its earlier edits.
    pub fn discard_in_place_changes(&mut self) -> Result<(), ModelError> {
        let Some(checkpoint) = self.in_place_checkpoint.as_ref() else {
            return Err(invalid("no source edit is active"));
        };
        let state = checkpoint.state.clone();
        let result = self.compute(&state)?;
        let checkpoint = self
            .in_place_checkpoint
            .as_ref()
            .expect("retained checkpoint");
        self.state = state;
        self.revision = checkpoint.revision;
        self.saved_revision = checkpoint.saved_revision;
        self.undo = checkpoint.undo.clone();
        self.redo = checkpoint.redo.clone();
        self.keep_saved_numbers();
        self.preview = None;
        self.set_result(result);
        Ok(())
    }

    /// Ends editing this design in place (mitcad#2321): the assembly
    /// around it goes from the state and from every undo and redo step,
    /// without an undo step; a design that was saved stays so. Returns
    /// whether the design changed in the mode (false also when every
    /// change was undone); false outside it.
    pub fn end_in_place(&mut self) -> Result<bool, ModelError> {
        let Some(mode) = self.in_place.clone() else {
            return Ok(false);
        };
        let changed = self.revision != mode.revision;
        let state = without_context(&self.state, &mode);
        self.replace_quietly(state)?;
        for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            if step.state.assembly.component(mode.component).is_some() {
                step.state = without_context(&step.state, &mode);
            }
        }
        self.in_place = None;
        self.in_place_checkpoint = None;
        self.in_place_links = None;
        Ok(changed)
    }

    /// The state a save writes: while the design is edited in place, without
    /// the assembly around it (mitcad#2321).
    pub(crate) fn saved_state(&self) -> Cow<'_, DocState> {
        let mut saved = match &self.in_place {
            Some(mode) => Cow::Owned(without_context(&self.state, mode)),
            None => Cow::Borrowed(&self.state),
        };
        let found_edges = self.found_edges_to_save(&saved);
        if !found_edges.is_empty() {
            saved.to_mut().found_edges = Arc::new(found_edges);
        }
        // Where the features' edges were (mitcad#4547).
        let edge_places = self.edge_places_to_save(&saved);
        if !edge_places.is_empty() {
            saved.to_mut().edge_places = Arc::new(edge_places);
        }
        saved
    }

    /// Whether an undo or redo step may be taken while the design is edited
    /// in place (mitcad#2321): only the steps made in the mode, whose
    /// states show the assembly.
    pub(super) fn in_place_step_allowed(&self, state: &DocState) -> bool {
        self.in_place
            .as_ref()
            .is_none_or(|mode| state.assembly.component(mode.component).is_some())
    }

    /// Read the saved source into the holder in one undo step. Use the
    /// same file contents for the geometry and the link's digest.
    pub fn take_in_place_edit(
        &mut self,
        component: ComponentUid,
        base: Option<&Path>,
    ) -> Result<LinksUpdated, ModelError> {
        let link = self.in_place_link(component)?.clone();
        // A component inside a design linked with its components: that
        // design takes the edit as a whole (mitcad#3657).
        let component = self.in_place_holder(component);
        let name = self.state.assembly.name(component);
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let resolved = followed_link(&link.path, base.as_deref())
            .map_err(|why| invalid(format!("{name}: {}", why.problem())))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("{name}: cannot read {} ({e})", link.path)))?;
        let updated_from = format!("{name} is updated from {}", link.path);
        let source = crate::file::load_state_at(&text, &resolved)
            .map(|(state, _)| state)
            .map_err(|e| invalid(e.to_string()));
        // The design's properties as edited (mitcad#4504): its root's, or
        // its one component's.
        let linked = match &source {
            Ok(design) if link.board.is_none() && link.parts.is_none() => {
                let top = super::link_tree::single_component(design)
                    .map_or(crate::ids::ComponentUid::ROOT, |top| top.component);
                vec![(
                    component,
                    super::linked_properties::design_properties(design, top),
                )]
            }
            _ => Vec::new(),
        };
        let digest = digest(&text);
        // And its design policy (mitcad#6600).
        let policy = source.as_ref().ok().and_then(|design| {
            super::linked_policy::policy_to_take(design, component, &link, digest != link.digest)
        });
        // And its user parameters, linked as a skeleton (mitcad#6566).
        let given = match &source {
            Ok(design) => vec![(
                component,
                super::linked_parameters::design_parameters(design, &text),
            )],
            Err(_) => Vec::new(),
        };
        let read = LinkRead {
            component,
            source,
            resolved: &resolved,
            digest,
            once: false,
        };
        let mut messages = Vec::new();
        let mut trees = Vec::new();
        let mut updates = Vec::new();
        self.read_linked_design(link, read, &mut messages, &mut trees, &mut updates)?;
        for line in &mut messages {
            if *line == updated_from {
                *line = format!("{name} takes the edits made in place");
            }
        }
        if updates.is_empty() && trees.is_empty() {
            return Ok(LinksUpdated {
                updated: Vec::new(),
                messages,
                layers_left_out: Vec::new(),
                ..LinksUpdated::default()
            });
        }
        let label = format!("Edit in Place {name}");
        let before = self.state.clone();
        let mut next = self.state_to_edit();
        super::link_updates::apply_link_updates(&mut next, updates)?;
        let mut more = super::link_tree::apply_tree_updates(&mut next, trees)?;
        next.take_linked_properties(linked);
        next.take_linked_policies(policy);
        next = next.with_linked_parameters(given, &mut more);
        next.prune_library_sources(&before);
        // The references to the linked bodies' faces stay on their faces
        // (mitcad#3087).
        more.extend(self.follow_linked_faces(&before, &mut next)?);
        let more = self.apply(|state| {
            *state = next;
            Ok((label, more))
        })?;
        messages.extend(more);
        Ok(LinksUpdated {
            updated: vec![component],
            messages,
            layers_left_out: Vec::new(),
            ..LinksUpdated::default()
        })
    }

    /// Makes `state` the state without an undo step, computed first; a
    /// design that matched its saved file still does (the change is the
    /// assembly shown while it is edited in place, which a save leaves out).
    fn replace_quietly(&mut self, state: DocState) -> Result<(), ModelError> {
        let result = self.compute(&state)?;
        let saved = self.saved_revision == Some(self.revision);
        self.state = state;
        self.revision = self.new_revision();
        self.preview = None;
        if saved {
            self.saved_revision = Some(self.revision);
        }
        // A changed design's; one that matches its file stays as the file
        // is (mitcad#6877).
        self.keep_saved_numbers();
        self.set_result(result);
        Ok(())
    }
}

/// Changes the stored cut scopes of a state's features, active or not
/// (Extrude, Revolve, Hole, Combine); a feature whose scope stays as it was
/// is left alone.
fn change_cut_scopes(state: &mut DocState, change: &dyn Fn(&mut CutScope)) {
    for feature in &mut state.features {
        let Some(stored) = feature.def.stored_cut_scope() else {
            continue;
        };
        let mut scope = stored.clone();
        change(&mut scope);
        if scope == *stored {
            continue;
        }
        if let Some(slot) = Arc::make_mut(feature).def.cut_scope_mut() {
            *slot = Some(scope);
        }
    }
}

/// A state without the assembly shown while the design is edited in place:
/// its component, occurrence, base feature, what was set on its bodies and
/// what the features' cut scopes name of it (mitcad#6250); the counters of
/// new components, occurrences and features back where they were when
/// nothing was made after it.
fn without_context(state: &DocState, mode: &InPlaceMode) -> DocState {
    let mut s = state.clone();
    let c = mode.component;
    let gone: BTreeSet<FeatureUid> = s
        .features
        .iter()
        .filter(|f| f.component == c)
        .map(|f| f.uid)
        .collect();
    if !gone.is_empty() {
        let before_marker = s.features[..s.marker]
            .iter()
            .filter(|f| gone.contains(&f.uid))
            .count();
        s.features.retain(|f| !gone.contains(&f.uid));
        s.marker -= before_marker;
        s.body_names.retain(|b, _| !gone.contains(&b.feature));
        s.body_attributes.retain(|b, _| !gone.contains(&b.feature));
        s.feature_visibility.retain(|f, _| !gone.contains(f));
        s.datum_display_sizes.retain(|f, _| !gone.contains(f));
        s.datum_screen_sizes.retain(|f| !gone.contains(f));
    }
    // Every feature's, also one after the marker or whose scope is dormant,
    // which the freezing after a command does not reach.
    change_cut_scopes(&mut s, &|scope| {
        scope.drop_places_at(&|path| path.first() == Some(&mode.occurrence));
    });
    s.assembly.occurrences.retain(|o| o.component != c);
    s.assembly.components.retain(|x| x.uid != c);
    if s.assembly.active == c {
        s.assembly.active = ComponentUid::ROOT;
    }
    if s.assembly.next_component == c.0 + 1 {
        s.assembly.next_component = c.0;
    }
    if s.assembly.next_occurrence == mode.occurrence.0 + 1 {
        s.assembly.next_occurrence = mode.occurrence.0;
    }
    if let Some(f) = mode.feature
        && s.next_uid == f.0 + 1
    {
        s.next_uid = f.0;
    }
    s
}

/// A line in words for a reference to the assembly frozen while the design
/// is edited in place (mitcad#2321).
fn in_place_notice(reference: &CutReference) -> String {
    let name = &reference.feature_name;
    let what = match reference.kind {
        CutKind::SketchPlane => "its plane on the assembly",
        CutKind::Projection => "its projection of the assembly",
        CutKind::Construction => "its geometry on the assembly",
        CutKind::Body => "a body of the assembly it reads",
        CutKind::MadeBodies => "the bodies the assembly made in it",
        CutKind::CutTarget => "its cut of the assembly",
        CutKind::Joint => "its joint to the assembly",
        CutKind::Point => "its point on the assembly",
        CutKind::Axis => "its axis on the assembly",
        CutKind::Profile => "its profiles of the assembly's sketch",
        CutKind::Path => "its path along the assembly's curve",
        CutKind::Mate => "its mate in the assembly",
    };
    if reference.frozen {
        format!("{name}: {what} is fixed where it is now; it will not follow the assembly")
    } else if let Some(reason) = &reference.reason {
        // Why (mitcad#5456).
        format!("{name}: {what} is left out ({reason}); the design must open on its own")
    } else {
        format!("{name}: {what} is left out; the design must open on its own")
    }
}
