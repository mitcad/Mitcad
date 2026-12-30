// SPDX-License-Identifier: MIT
//! Modeled Threads of the design's library components (mitcad#6716,
//! `crate::modeled_threads`): which components offer the choice, and a
//! library's design read with its threads modeled, for a copy, for a
//! component linked with its components and for a placement's preview
//! (mitcad#7715). A derived part evaluates its design so itself
//! (`features/derived_part.rs`). And how many of a component's threads stay
//! cosmetic all the same.

use super::{DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::library::LibraryRef;
use crate::modeled_threads::{DesignThreads, kept_count, kept_text, modeled};

/// Refuses Modeled Threads for a design (named `label`) that has no
/// cosmetic thread to model in its row and values.
pub(super) fn check_modeled_threads(design: &DocState, label: &str) -> Result<(), ModelError> {
    if DesignThreads::of(design).choice {
        return Ok(());
    }
    Err(invalid(format!("{label} has no cosmetic thread to model")))
}

impl DocState {
    /// The threads of the design `design` as the component `component`
    /// made of it has them: only a library's component, inserted or placed
    /// by BUILD, offers to model them.
    pub(super) fn component_threads(
        &self,
        component: ComponentUid,
        design: &DocState,
    ) -> DesignThreads {
        let mut threads = DesignThreads::of(design);
        threads.choice &= self.is_library_component(component);
        threads
    }

    pub(super) fn is_library_component(&self, component: ComponentUid) -> bool {
        self.assembly
            .component(component)
            .is_some_and(|c| c.library.is_some() || c.build.is_some())
    }

    /// Whether a component has its threads modeled (Modeled Threads).
    pub fn has_modeled_threads(&self, component: ComponentUid) -> bool {
        if let Some(part) = self.options_part(component) {
            return matches!(
                self.entry(part).map(|entry| &entry.def),
                Some(FeatureDef::DerivedPart(def)) if def.modeled_threads
            );
        }
        self.assembly
            .component(component)
            .and_then(|c| c.link.as_ref()?.tree.as_ref()?.options.as_ref())
            .is_some_and(|options| options.modeled_threads)
    }

    /// The library reference of a library part linked as its bodies in its
    /// row, or with its components, that has no options of its own yet,
    /// where those bodies record cosmetic threads: the part offers to model
    /// them. None for any other component.
    pub(super) fn linked_threads_choice(&self, component: ComponentUid) -> Option<&LibraryRef> {
        if self.options_part(component).is_some() {
            return None;
        }
        let c = self.assembly.component(component)?;
        let link = c.link.as_ref()?;
        let tree = link.tree.as_ref();
        if c.build.is_some() || tree.is_some_and(|tree| tree.options.is_some()) {
            return None;
        }
        let library = c.library.as_ref()?;
        let threaded = |def: &FeatureDef| match def {
            FeatureDef::Base(def) => def
                .bodies
                .iter()
                .filter_map(|body| body.source.as_ref()?.threads.as_ref())
                .any(|threads| !threads.cosmetic.is_empty()),
            _ => false,
        };
        let own = self.entry(link.feature).is_some_and(|e| threaded(&e.def));
        let inside = || {
            tree.is_some_and(|tree| {
                self.features
                    .iter()
                    .any(|entry| tree.holds(entry.component) && threaded(&entry.def))
            })
        };
        (own || inside()).then_some(library)
    }
}

impl<K: Kernel> Document<K> {
    /// The library's design `design` (read from `file`) with its threads
    /// modeled when `on`; None when they stay as they are. A line for those
    /// that stay cosmetic goes to `messages`.
    pub(super) fn with_modeled_threads(
        &self,
        design: &DocState,
        on: bool,
        file: &str,
        messages: &mut Vec<String>,
    ) -> Result<Option<DocState>, ModelError> {
        if !on {
            return Ok(None);
        }
        let mut read = self.linked_read(design, file);
        let made = modeled(design, &mut |state| read.recompute(state))?;
        messages.extend(kept_text(made.cosmetic));
        Ok(Some(made.state))
    }

    /// The library's design `design` (named `name`) as placing it makes it:
    /// with its threads modeled when `on`, and how many of them stay
    /// cosmetic then (None when off). Refused as the insert is for a design
    /// without a cosmetic thread.
    pub(super) fn threads_as_placed(
        &self,
        design: DocState,
        name: &str,
        on: bool,
    ) -> Result<(DocState, Option<usize>), ModelError> {
        if !on {
            return Ok((design, None));
        }
        check_modeled_threads(&design, name)?;
        let mut read = self.linked_read(&design, name);
        let made = modeled(&design, &mut |state| read.recompute(state))?;
        Ok((made.state, Some(made.cosmetic)))
    }

    /// How many threads of `component` stay cosmetic after the command that
    /// runs now, which made it with its threads modeled: a derived part's
    /// warning says it, a line of the command for a copy and for a component
    /// linked with its components.
    pub fn threads_left_cosmetic(&self, component: ComponentUid) -> usize {
        let lines = match self.state.options_part(component) {
            Some(part) => self.warnings(part),
            None => self.link_messages.as_slice(),
        };
        lines.iter().filter_map(|line| kept_count(line)).sum()
    }

    /// How many threads of `component` are cosmetic though its choice is to
    /// have them modeled; None while the choice is off. For the queries: a
    /// component linked with its components keeps no count, so its design is
    /// evaluated for it.
    pub fn cosmetic_threads(&self, component: ComponentUid) -> Result<Option<usize>, ModelError> {
        if !self.state.has_modeled_threads(component) {
            return Ok(None);
        }
        if self.state.options_part(component).is_some() {
            return Ok(Some(self.threads_left_cosmetic(component)));
        }
        let Some(configured) = self
            .component_options(component)
            .and_then(|options| options.configured)
        else {
            return Ok(None);
        };
        let name = self.state.assembly.name(component);
        let mut read = self.linked_read(&configured.state, &name);
        let made = modeled(&configured.state, &mut |state| read.recompute(state))?;
        Ok(Some(made.cosmetic))
    }
}
