// SPDX-License-Identifier: MIT
//! The materials and appearances of BUILD parts' bodies (mitcad#6280):
//! what a part's source gives its bodies follows the part's row and
//! options, in the undo step of the command that changes them
//! (`build_place`, `build_edit`, `set_component_parameters`, another
//! version of the source, a parameter of the design that an option is
//! bound to).
//!
//! - A source that binds its bodies' looks to its parameters
//!   (mitcad#800: a body made of `Material`, a text option) gives them as
//!   it gives an inserted component with options its own (mitcad#1923,
//!   `linked_looks.rs`): the source in the part's combination is
//!   evaluated, and each body takes what the body there has. A body that
//!   has no material there takes the one of the `build` block, as every
//!   BUILD part's (mitcad#1817).
//! - Any other source gives one material to the whole part
//!   (`build/library_material.rs`): its bodies', else its `build` block's
//!   for the row the part's options choose. A new part has it from the
//!   placing (`parts::inherit_appearance` in `mitcad-model-build`).
//!
//! A body that no longer has what its source gave it before the command
//! (a material or an appearance set by hand or bound in this design)
//! keeps its own.

use super::component_options::{configured_part, library_origin};
use super::linked_looks::PartLooks;
use super::{DocState, Document, ModelError};
use crate::assembly::LinkLook;
use crate::build::LibrarySourceDef;
use crate::build::part_info::part_option_values;
use crate::features::FeatureDef;
use crate::features::derived_part::DerivedPartDef;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

/// The definition and the source of the derived part `part`.
fn made_of(state: &DocState, part: FeatureUid) -> Option<(&DerivedPartDef, &LibrarySourceDef)> {
    let FeatureDef::DerivedPart(def) = &state.entry(part)?.def else {
        return None;
    };
    Some((def, state.library_sources.get(def.source)?))
}

/// Whether the derived part `part` is made of the same version of its
/// source, in the same row and values, in both states; a value of the
/// parameter `but` may differ.
fn made_alike(a: &DocState, b: &DocState, part: FeatureUid, but: Option<&str>) -> bool {
    let (Some((def, source)), Some((other, theirs))) = (made_of(a, part), made_of(b, part)) else {
        return false;
    };
    let values = |def: &DerivedPartDef, state: &DocState| {
        let mut values = part_option_values(def, &state.parameters);
        if let Some(but) = but {
            values.remove(but);
        }
        values
    };
    def.config == other.config
        && source.id == theirs.id
        && source.library.rev == theirs.library.rev
        && source.design == theirs.design
        && values(def, a) == values(other, b)
}

/// Whether two combinations of one design give their bodies the same
/// looks: they differ in sizes only (a length), so neither is evaluated.
fn looks_alike(a: &DocState, b: &DocState) -> bool {
    a.body_attributes == b.body_attributes
        && a.component_materials == b.component_materials
        && a.component_appearances == b.component_appearances
        && a.assembly == b.assembly
        && a.features
            .iter()
            .map(|f| f.suppressed)
            .eq(b.features.iter().map(|f| f.suppressed))
}

/// A combination of a source read by a command, and what it gives.
struct ReadLooks {
    source: LibrarySourceDef,
    design: DocState,
    looks: PartLooks,
}

impl<K: Kernel> Document<K> {
    /// The bodies of the BUILD parts whose row, options or source the step
    /// to `next` changes, or that it makes, take what their source gives
    /// them now (see the module). Called by the document's `apply` before
    /// the step is kept. A source that cannot be read or evaluated leaves
    /// the bodies as they are: the part itself says why it fails.
    pub(super) fn follow_build_looks(&self, next: &mut DocState) -> Result<(), ModelError> {
        let changed: Vec<FeatureUid> = next
            .assembly
            .components
            .iter()
            .filter_map(|c| c.build.as_ref()?.part)
            .filter(|part| made_of(next, *part).is_some())
            .filter(|part| !made_alike(&self.state, next, *part, None))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        // The design before the step, to name what the sources gave then.
        let mut earlier = self.state.clone();
        let mut read: Vec<ReadLooks> = Vec::new();
        for part in changed {
            let Some(source) = made_of(next, part).map(|(_, source)| source.clone()) else {
                continue;
            };
            if !source.design.state().is_ok_and(|d| d.binds_looks()) {
                // Another length is no other material.
                if !made_alike(&self.state, next, part, source.length_parameter()) {
                    follow_material(&mut earlier, next, part);
                }
                continue;
            }
            let Ok(now) = configured_part(next, part, &source, None) else {
                continue;
            };
            let before = made_of(&self.state, part)
                .map(|(_, old)| old.clone())
                .and_then(|old| {
                    let then = configured_part(&self.state, part, &old, None).ok()?;
                    Some((old, then))
                });
            if before
                .as_ref()
                .is_some_and(|(old, then)| old.design == source.design && looks_alike(then, &now))
            {
                continue;
            }
            let Some(looks) = self.source_looks(&source, now, &mut read)? else {
                continue;
            };
            let was = match before {
                Some((old, then)) => match self.source_looks(&old, then, &mut read)? {
                    Some(given) => earlier.take_build_looks(part, &old, &given),
                    None => Vec::new(),
                },
                None => Vec::new(),
            };
            let given = next.take_build_looks(part, &source, &looks);
            next.follow_build_part_looks(part, &was, &given);
        }
        Ok(())
    }

    /// What `source` gives the bodies of a part made in the combination
    /// `design`; None when that cannot be read. Parts of a command in
    /// combinations of the same looks (the members of a frame) read it
    /// once.
    fn source_looks(
        &self,
        source: &LibrarySourceDef,
        design: DocState,
        read: &mut Vec<ReadLooks>,
    ) -> Result<Option<PartLooks>, ModelError> {
        if let Some(found) = read
            .iter()
            .find(|r| r.source.design == source.design && looks_alike(&r.design, &design))
        {
            return Ok(Some(found.looks.clone()));
        }
        match self.part_looks(&design, source, &library_origin(source), &[]) {
            Ok(looks) => {
                read.push(ReadLooks {
                    source: source.clone(),
                    design,
                    looks: looks.clone(),
                });
                Ok(Some(looks))
            }
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            Err(_) => Ok(None),
        }
    }
}

/// The bodies of `part` made of the material its source gave it in
/// `earlier` are made of the one it gives in `next`. Nothing is brought
/// into the design when no body is.
fn follow_material(earlier: &mut DocState, next: &mut DocState, part: FeatureUid) {
    let Some(before) = earlier.library_material_of(part) else {
        return;
    };
    let follows = next
        .body_attributes
        .iter()
        .any(|(uid, a)| uid.feature == part && a.material.as_ref() == Some(&before));
    if follows {
        next.follow_library_material(part, Some(&before));
    }
}

impl DocState {
    /// What a source that binds its bodies' looks gives the bodies of the
    /// BUILD part `part`, by the ids of this design, brought in as they
    /// are needed: `looks`, and the `build` block's material for a body
    /// without one.
    fn take_build_looks(
        &mut self,
        part: FeatureUid,
        source: &LibrarySourceDef,
        looks: &PartLooks,
    ) -> Vec<LinkLook> {
        let mut given = self.take_build_part_looks(part, looks);
        if given.is_empty() {
            given.resize(Self::library_part_body_count(source), LinkLook::default());
        }
        if given.iter().any(|look| look.material.is_none())
            && let Some(block) = self.library_part_block(part, source)
            && let Some(material) =
                self.library_block_material(&block, &source.library.library, None)
        {
            for look in &mut given {
                if look.material.is_none() {
                    look.material = Some(material.clone());
                }
            }
        }
        given
    }
}
