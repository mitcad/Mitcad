// SPDX-License-Identifier: MIT
//! The name of a component linked from a design file (mitcad#7917).
//!
//! An insert names it by the name it is given, else by the design's
//! Component name (the name of its root component, unless that is the
//! default `Root`), else by the design's file name without the extension.
//! [`ExternalLink::naming`] records which: a name given in this design
//! ([`LinkNaming::Own`], also by Rename, a formula or Replace Component)
//! stays whatever the design is called, one from the design
//! ([`LinkNaming::Source`]) follows it. Nothing is told from the name or the
//! path themselves.
//!
//! - **Following.** Whatever reads the design again and takes a changed file
//!   takes its Component name with it, on the way of its policy
//!   (`linked_policy.rs`): Update Link, Update All Links, opening, Edit in
//!   Place, chosen parts, options and an envelope. While the design has no
//!   Component name before and after, the name given stays, also when the
//!   file was renamed or moved. One that lost its Component name gives its
//!   file's name of now. A design that cannot be read or taken leaves the
//!   name.
//! - **Unique.** The name given is made free as any other
//!   ([`DocState::free_component_name`]); [`SourceName::given`] keeps it
//!   without that number, and only another name given makes it free again.
//!   What tells a component from others of its design (a configuration row,
//!   per-occurrence values, `Envelope`) follows the name in it.
//! - **Unknown.** A link saved before the record keeps its name until
//!   [`Document::use_source_name`] (Use Source Name). Library parts are named
//!   by their designations and circuit boards by their files: neither has a
//!   record.

use std::path::Path;

use super::component_options::file_stem;
use super::component_reuse::with_values;
use super::components::{NotFollowed, followed_link};
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ComponentDef, ExternalLink, LinkNaming, ROOT_NAME, SourceName};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::notice::FeatureError;

/// The Component name of a design: its root's, unless that is the default.
pub(super) fn design_name(design: &DocState) -> Option<String> {
    let name = design.assembly.root_name.trim();
    (!name.is_empty() && name != ROOT_NAME).then(|| name.to_owned())
}

/// What a design calls the component linking it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DesignName {
    /// Its Component name; None when it has none.
    pub source: Option<String>,
    /// That name, or without one its file's.
    pub base: String,
}

impl DesignName {
    /// That of `design`, read from the file `path`.
    pub(super) fn of(design: &DocState, path: &str) -> Self {
        Self::new(design_name(design), path)
    }

    fn new(source: Option<String>, path: &str) -> Self {
        let base = source.clone().unwrap_or_else(|| file_stem(path));
        Self { source, base }
    }

    /// The record of a component that an insert names `given`, before it is
    /// made free; `own`: by a name it was told.
    pub(super) fn naming(&self, own: bool, given: &str) -> LinkNaming {
        if own {
            return LinkNaming::Own;
        }
        LinkNaming::Source(SourceName {
            source: self.source.clone(),
            base: self.base.clone(),
            given: given.to_owned(),
        })
    }
}

impl SourceName {
    /// The name a component named so has from its design as `now` names it:
    /// what follows the old name in the one given stays behind the new one.
    fn renamed(&self, now: DesignName) -> Self {
        let rest = self.given.strip_prefix(self.base.as_str()).unwrap_or("");
        Self {
            given: format!("{}{rest}", now.base),
            source: now.source,
            base: now.base,
        }
    }

    /// The name it has once the design of the file `path` was read with the
    /// Component name `source`: the same while that is the same, whatever
    /// the file is called now.
    fn following(&self, source: Option<&String>, path: &str) -> Self {
        if self.source.as_ref() == source {
            return self.clone();
        }
        self.renamed(DesignName::new(source.cloned(), path))
    }
}

impl ComponentDef {
    /// Whether it is linked from a design file, whose name it can follow
    /// (mitcad#7917): not a library part, a circuit board or a part BUILD
    /// made.
    pub fn links_design(&self) -> bool {
        self.library.is_none()
            && self.build.is_none()
            && self.link.as_ref().is_some_and(|link| link.board.is_none())
    }

    fn naming(&self) -> Option<&LinkNaming> {
        self.link.as_ref()?.naming.as_ref()
    }

    fn source_name(&self) -> Option<&SourceName> {
        match self.naming()? {
            LinkNaming::Source(name) => Some(name),
            LinkNaming::Own => None,
        }
    }

    /// Where the name of a component linked from a design file is from
    /// (mitcad#7917): `source` (its design, which it follows), `own` (given
    /// in this design) or `unknown` (linked before that was recorded); None
    /// for any other component.
    pub fn name_from(&self) -> Option<&'static str> {
        self.links_design().then(|| match self.naming() {
            Some(LinkNaming::Source(_)) => "source",
            Some(LinkNaming::Own) => "own",
            None => "unknown",
        })
    }
}

impl DocState {
    /// The record of how the linked component `component` was named.
    pub(super) fn link_naming(&self, component: ComponentUid) -> Option<LinkNaming> {
        self.assembly.component(component)?.naming().cloned()
    }

    fn set_link_naming(&mut self, component: ComponentUid, naming: Option<LinkNaming>) {
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            link.naming = naming;
        }
    }

    /// Whether the name of `component` follows its linked design's.
    pub(super) fn follows_source_name(&self, component: ComponentUid) -> bool {
        self.assembly
            .component(component)
            .is_some_and(|c| c.source_name().is_some())
    }

    /// What the name of a component that follows its design's starts with;
    /// None for any other.
    pub(super) fn source_name_base(&self, component: ComponentUid) -> Option<&str> {
        let name = self.assembly.component(component)?.source_name()?;
        Some(name.base.as_str())
    }

    /// Whether the name of the linked component `component` is known to be
    /// one given in this design.
    pub(super) fn has_own_name(&self, component: ComponentUid) -> bool {
        matches!(
            self.assembly.component(component).and_then(|c| c.naming()),
            Some(LinkNaming::Own)
        )
    }

    /// `component` was given its name in this design (Rename, a formula):
    /// one linked from a design file no longer follows that.
    pub(super) fn keep_own_name(&mut self, component: ComponentUid) {
        if self
            .assembly
            .component(component)
            .is_some_and(ComponentDef::links_design)
        {
            self.set_link_naming(component, Some(LinkNaming::Own));
        }
    }

    /// The model names `component` `given`, made free: one that follows its
    /// design's name goes on following it.
    pub(super) fn name_by_model(&mut self, component: ComponentUid, given: &str) {
        let Some(c) = self.assembly.component_mut(component) else {
            return;
        };
        c.name.clear();
        if let Some(LinkNaming::Source(name)) = c.link.as_mut().and_then(|l| l.naming.as_mut()) {
            given.clone_into(&mut name.given);
        }
        let free = self.free_component_name(given);
        if let Some(c) = self.assembly.component_mut(component) {
            c.name = free;
        }
    }

    /// The name `component` has once its linked design was read with the
    /// Component name `source`; None when it stays as it is recorded.
    fn followed_source_name(
        &self,
        component: ComponentUid,
        source: Option<&String>,
    ) -> Option<SourceName> {
        let c = self.assembly.component(component)?;
        let now = c.source_name()?;
        let next = now.following(source, &c.link.as_ref()?.path);
        (next != *now).then_some(next)
    }

    /// Whether the linked component `component` is called otherwise with the
    /// Component name `source` of its design.
    pub(super) fn source_name_changes(
        &self,
        component: ComponentUid,
        source: Option<&String>,
    ) -> bool {
        self.followed_source_name(component, source)
            .is_some_and(|next| {
                self.assembly
                    .component(component)
                    .and_then(|c| c.source_name())
                    .is_some_and(|now| now.given != next.given)
            })
    }

    /// The linked components take the Component names their designs were read
    /// with, those whose names follow them.
    pub(super) fn follow_source_names(&mut self, names: &[(ComponentUid, Option<String>)]) {
        let changed: Vec<(ComponentUid, SourceName, bool)> = names
            .iter()
            .filter_map(|(component, source)| {
                let next = self.followed_source_name(*component, source.as_ref())?;
                let other = self.source_name_changes(*component, source.as_ref());
                Some((*component, next, other))
            })
            .collect();
        // The old names go first, so that two designs that trade names give
        // each its own.
        for (component, _, other) in &changed {
            if *other && let Some(c) = self.assembly.component_mut(*component) {
                c.name.clear();
            }
        }
        for (component, next, other) in changed {
            let given = next.given.clone();
            self.set_link_naming(component, Some(LinkNaming::Source(next)));
            if other {
                self.name_by_model(component, &given);
            }
        }
    }

    /// `component` replaces one named as `was` and keeps its name: a name of
    /// this design from now on, unless both follow designs of one name.
    pub(super) fn keep_replaced_name(&mut self, component: ComponentUid, was: Option<LinkNaming>) {
        let Some(now) = self.link_naming(component) else {
            return;
        };
        let kept = match (was, now) {
            (Some(LinkNaming::Source(was)), LinkNaming::Source(now)) if was.base == now.base => {
                LinkNaming::Source(SourceName {
                    given: was.given,
                    ..now
                })
            }
            _ => LinkNaming::Own,
        };
        self.set_link_naming(component, Some(kept));
    }
}

/// How the envelope's component of a file (`envelope.rs`), named after the
/// one linked by `link` with `named`, was named: as that one.
pub(super) fn twin_naming(
    link: &ExternalLink,
    named: impl FnOnce(&str) -> String,
) -> Option<LinkNaming> {
    Some(match link.naming.as_ref()? {
        LinkNaming::Own => LinkNaming::Own,
        LinkNaming::Source(name) => LinkNaming::Source(SourceName {
            given: named(&name.given),
            ..name.clone()
        }),
    })
}

impl<K: Kernel> Document<K> {
    /// The new component `made` of a design linked with options, which the
    /// model named `given` after a component named as `was`
    /// (`component_reuse.rs`), is named as that one was. The design was read
    /// again for it, and may have another Component name now.
    pub(super) fn name_as_variant(
        &mut self,
        made: ComponentUid,
        was: Option<&LinkNaming>,
        given: &str,
    ) -> Result<(), ModelError> {
        let design = self
            .options_source(made)
            .and_then(|source| self.state.library_sources.get(source))
            .and_then(|source| source.state().ok());
        self.apply_with(|state| {
            let label = format!("Rename {}", state.assembly.name(made));
            let naming = was.map(|was| match was {
                LinkNaming::Own => LinkNaming::Own,
                LinkNaming::Source(name) => LinkNaming::Source(SourceName {
                    given: given.to_owned(),
                    ..name.clone()
                }),
            });
            state.set_link_naming(made, naming);
            if let Some(design) = &design {
                state.follow_source_names(&[(made, design_name(design))]);
            }
            Ok((label, (), false))
        })
    }

    /// Use Source Name (mitcad#7917): the component linked from a design
    /// file is called as that design is now (its Component name, else its
    /// file's name), in all its occurrences, and follows it from then on. A
    /// name of its own and its formula go. One undo step, none when it is
    /// so already. `base` is the design file's folder; left out, the folder
    /// the design was read from. Refused, the name kept, for a component not
    /// linked from a design file and while the design cannot be read.
    /// Returns the name.
    pub fn use_source_name(
        &mut self,
        component: ComponentUid,
        base: Option<&Path>,
    ) -> Result<String, ModelError> {
        let c = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
        // The assembly around a design edited in place only shows.
        if c.in_place {
            self.state.editable(component)?;
        }
        let link = c.link.clone().filter(|_| c.links_design()).ok_or_else(|| {
            invalid("only a component linked from a design file can take its name from its source")
        })?;
        let now = self.name_in_file(&link, base)?;
        let given = match &link.naming {
            Some(LinkNaming::Source(name)) => name.renamed(now.clone()).given,
            _ => self.automatic_link_name(component, &link, &now.base),
        };
        let naming = now.naming(false, &given);
        let formula = self.state.name_formulas.components.contains_key(&component);
        if link.naming.as_ref() == Some(&naming) && !formula {
            return Ok(self.state.assembly.name(component));
        }
        let same = matches!(&link.naming, Some(LinkNaming::Source(name)) if name.given == given);
        self.apply_with(|state| {
            let label = format!("Use Source Name of {}", state.assembly.name(component));
            state.name_formulas.components.remove(&component);
            state.set_link_naming(component, Some(naming));
            // The number it has stays with the name.
            if !same {
                state.name_by_model(component, &given);
            }
            Ok((label, state.assembly.name(component), false))
        })
    }

    /// What the file `link` names calls the component linking it now.
    fn name_in_file(
        &self,
        link: &ExternalLink,
        base: Option<&Path>,
    ) -> Result<DesignName, ModelError> {
        let base = self
            .link_base(base)
            .or_else(|| self.link_folder(&link.path));
        let refused = |words: &str, detail: String| {
            invalid(FeatureError::new(words).with_detail(detail).text())
        };
        let file = followed_link(&link.path, base.as_deref()).map_err(|why| match why {
            NotFollowed::Outside => refused(
                "the linked design is outside the project, so its name cannot be read; move its \
                 file into the project first",
                format!("{} is outside the project", link.path),
            ),
            NotFollowed::NoFolder => refused(
                "the design is not saved yet, so its links have no folder to start from; save \
                 the design first",
                format!("no folder to follow {} from", link.path),
            ),
        })?;
        let unread = |e: String| {
            refused(
                "the linked design's file cannot be read, so the component keeps its name",
                format!("cannot read {}: {e}", file.display()),
            )
        };
        let text = std::fs::read_to_string(&file).map_err(|e| unread(e.to_string()))?;
        let (design, _) =
            crate::file::load_state_at(&text, &file).map_err(|e| unread(e.to_string()))?;
        Ok(DesignName::of(&design, &link.path))
    }

    /// The name an insert would give `component`, linked by `link` to a
    /// design called `base`, before it is made free: with its per-occurrence
    /// values when it has variants, or its configuration row beside another
    /// component of the design.
    fn automatic_link_name(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
        base: &str,
    ) -> String {
        if !self.component_variants(component).is_empty() {
            return with_values(base, &self.per_occurrence_texts_of(component));
        }
        let options = link.tree.as_ref().and_then(|tree| tree.options.as_ref());
        match options {
            Some(options) => super::link_tree_options::tree_name(
                &self.state,
                base,
                &link.path,
                options.config.as_deref(),
                Some(component),
            ),
            None => base.to_owned(),
        }
    }
}
