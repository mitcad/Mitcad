// SPDX-License-Identifier: MIT
//! Library components and configuration tables (mitcad#64, mitcad#63):
//! inserting a library's component in a configuration row, linked (its
//! bodies read again from the commit chosen for it) or as a copy; changing
//! a linked part's version or row; the configuration table of a design and
//! applying a row; the parts list of the design (a bill of materials).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::components::{LookedParts, digest, file_label};
use super::copy::{CopySource, LeftOut};
use super::link_tree::{TreeRead, TreeUpdate};
use super::linked_looks::SourceLook;
use super::linked_masses::wants_masses;
use super::linked_policy::LinkedPolicies;
use super::mount_size::SizeChoice;
use super::mounts::{Inserted, SourceMount};
use super::timeline_entries::TimelineEntryKind;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, LinkTree};
use crate::configurations::{ConfigurationRow, Configurations};
use crate::features::{BaseBody, BaseDef, FeatureDef};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::library::{
    LibraryRef, LibraryRequest, LibrarySource, SupplierPart, designation, row_standard,
    row_supplier_parts,
};
use mitcad_model_base::internal::configurations::apply_values;

/// A library component to insert: the library, the version, the
/// component and its configuration row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryPart {
    pub library: String,
    pub url: String,
    /// A commit, or a tag the library's repository has; the commit is
    /// recorded.
    pub rev: String,
    pub component: String,
    /// The row; the table's default when None.
    pub config: Option<String>,
    /// The standard the part is named by when its row names several
    /// (mitcad#949: `DIN 912`, the Standard filter's); empty: the row's
    /// first.
    pub standard: String,
    /// One part of a library design of several parts (mitcad#2909): its
    /// id in the manifest's `parts`. None: every part, each a component of
    /// its own (a design without parts: the whole design).
    pub part: Option<String>,
}

impl LibraryPart {
    /// What the resolver is asked for this part's design.
    pub(super) fn request(&self) -> LibraryRequest {
        LibraryRequest {
            library: self.library.clone(),
            url: self.url.clone(),
            rev: self.rev.clone(),
            component: self.component.clone(),
        }
    }
}

/// A change of a linked library part: another version, another row, or
/// both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryChange {
    pub component: ComponentUid,
    pub rev: Option<String>,
    pub config: Option<String>,
}

/// A row of the parts list ([`Document::parts_list`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PartsListRow {
    pub component: ComponentUid,
    pub name: String,
    /// The designation a library gives the part, else the component's
    /// name.
    pub designation: String,
    /// How many times the design places it (through every occurrence of
    /// the components it is in).
    pub quantity: usize,
    pub linked: bool,
    pub library: Option<LibraryRef>,
    /// Who sells it, the article number and the product page (mitcad#375).
    pub supplier: String,
    pub part_number: String,
    pub supplier_url: String,
    /// The suppliers' articles of its row (mitcad#949), the user's own
    /// part numbers of its size first (mitcad#6168): those the user has
    /// now, not kept in the design.
    pub supplier_parts: Vec<SupplierPart>,
    /// What a library part with other values than its row sets is changed
    /// from (mitcad#8163): `designation` says it too, and the row's number,
    /// page and articles are not given.
    pub modified: Option<super::Modified>,
}

/// New bodies of a linked component: the component, its link (its chosen
/// parts and what failed in its design as read now), the new digest, the
/// bodies, the mount frames (mitcad#525) and what the design gives each
/// body (mitcad#1921; none for an envelope), the purchased items
/// (mitcad#2941) and the flow data (mitcad#7193) of the design, and the
/// sketches and construction geometry of a design without bodies
/// (mitcad#3537).
pub(super) type LinkUpdate = (
    ComponentUid,
    ExternalLink,
    String,
    Vec<BaseBody>,
    Vec<SourceMount>,
    Vec<SourceLook>,
    super::given_facts::GivenFacts,
    Option<super::link_references::ReferenceUpdate>,
);

/// A library component's design in a row: the row applied to a copy of
/// its parameters.
struct Configured {
    state: DocState,
    row: Option<ConfigurationRow>,
}

impl<K: Kernel> Document<K> {
    /// Reads a library component through the resolver.
    pub(super) fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let resolver = self.link_resolver().ok_or_else(|| {
            "no component libraries are set up here (libraries are read by the application \
             and mitcad-cli)"
                .to_owned()
        })?;
        resolver.library_source(request)
    }

    /// The `piping` block of a library component (mitcad#7161), which the
    /// source of a placed part keeps.
    pub(super) fn library_piping(&self, request: &LibraryRequest) -> Option<serde_json::Value> {
        self.link_resolver()?.library_piping(request)
    }

    /// The design of a library component with the row `config` (else the
    /// table's default row) applied.
    fn configured(source: &LibrarySource, config: Option<&str>) -> Result<Configured, ModelError> {
        let (mut state, _) = crate::file::load_state_in(&source.text, &source.store)
            .map_err(|e| invalid(format!("{} in {}: {e}", source.path, source.library)))?;
        let table = state.configurations.clone();
        let row = match config {
            Some(name) => Some(table.row(name).cloned().ok_or_else(|| {
                invalid(format!(
                    "{} has no configuration {name} (its rows: {})",
                    source.name,
                    row_names(&table)
                ))
            })?),
            None => table.default_row().cloned(),
        };
        if let Some(row) = &row {
            apply_values(&mut state.parameters, row)
                .map_err(|e| invalid(format!("{} {}: {e}", source.name, row.name)))?;
            // Its bindings follow the row's parameters (mitcad#800), as a
            // part with options's do (`part_options::configure_state`): a
            // screw's row of another finish shows that finish, a row of
            // another drive cuts that drive (mitcad#6003).
            state.settle_bindings();
        }
        Ok(Configured { state, row })
    }

    /// A library component's design in its row and the name its component
    /// takes (mitcad#525: a mount placement's preview).
    pub(super) fn library_design(
        &self,
        part: &LibraryPart,
    ) -> Result<(DocState, String), ModelError> {
        let source = self.library_source(&part.request()).map_err(invalid)?;
        let configured = Self::configured(&source, part.config.as_deref())?;
        let designation = designation(
            &source,
            &configured.state,
            configured.row.as_ref(),
            &part.standard,
        );
        let name = if designation.is_empty() {
            source.name.clone()
        } else {
            designation
        };
        Ok((configured.state, name))
    }

    /// A library component's design read through the resolver, as its
    /// options read it (a part cut to length with its length an option,
    /// mitcad#4462), with the source read.
    pub(super) fn library_options_design(
        &self,
        request: &LibraryRequest,
    ) -> Result<(LibrarySource, DocState), ModelError> {
        let source = self.library_source(request).map_err(invalid)?;
        let (state, _) = crate::file::load_state_in(&source.text, &source.store)
            .map_err(|e| invalid(format!("{} in {}: {e}", source.path, source.library)))?;
        let state = crate::part_options::with_cut_length_option(&state, source.build.as_ref())
            .unwrap_or(state);
        Ok((source, state))
    }

    /// The `configure` query's answer on a library component's design
    /// before it is inserted (mitcad#2691: what the library command
    /// `library_configure` answers, read through the resolver as
    /// [`Document::insert_library`] reads it): its options in the row
    /// `part.config` (the default row when None) with `values` tried
    /// ({option: a text option's text, a number in mm or rad, a constant
    /// expression, or true or false}), the combination's `designation`,
    /// and `component`, `library` and `rev` (the commit read). A value
    /// tried is not moved; one that breaks a rule is `refused`. Nothing
    /// changes.
    pub fn library_part_configure(
        &self,
        part: &LibraryPart,
        values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, ModelError> {
        let request = LibraryRequest {
            library: part.library.clone(),
            url: part.url.clone(),
            rev: part.rev.clone(),
            component: part.component.clone(),
        };
        let (source, state) = self.library_options_design(&request)?;
        let mut tried = Vec::new();
        for (name, value) in values {
            // A boolean option's true and false are 1 and 0.
            let value = match value {
                serde_json::Value::Bool(on) => serde_json::json!(u8::from(*on)),
                other => other.clone(),
            };
            let value = crate::part_options::command_value(&state.parameters, name, &value)
                .map_err(|e| invalid(format!("{}: {e}", source.name)))?;
            tried.push((name.clone(), value));
        }
        let pinned: std::collections::BTreeSet<String> =
            tried.iter().map(|(name, _)| name.clone()).collect();
        let naming = library_naming(&source, &part.standard);
        let mut answer = crate::part_options::configure_json(
            &state,
            &source.name,
            part.config.as_deref(),
            &tried,
            &pinned,
            &BTreeMap::new(),
            Some(&naming),
        )
        .map_err(|e| invalid(format!("{}: {e}", source.name)))?;
        answer["component"] = serde_json::json!(source.component);
        answer["library"] = serde_json::json!(source.library);
        answer["rev"] = serde_json::json!(source.rev);
        Ok(answer)
    }

    /// The bodies of a configured library component, named after its
    /// designation when it has one body, its mount frames (mitcad#525),
    /// and what it gives each body (mitcad#1921: its material and
    /// appearance, the images of its own appearances read from the
    /// library at the commit `source` was read at, `request`'s library).
    fn library_bodies(
        &self,
        configured: &Configured,
        designation: &str,
        source: &LibrarySource,
        request: &LibraryRequest,
    ) -> Result<LookedParts, ModelError> {
        let texture_request = LibraryRequest {
            rev: source.rev.clone(),
            ..request.clone()
        };
        let resolver = self.link_resolver();
        let (mut bodies, mounts, looks) = match &resolver {
            Some(resolver) => {
                let origin = CopySource::Library {
                    resolver: &**resolver,
                    request: &texture_request,
                };
                self.design_parts_looked(&configured.state, &source.path, &origin)?
            }
            None => {
                let (bodies, mounts) = self.design_parts(&configured.state, &source.path)?;
                (bodies, mounts, Vec::new())
            }
        };
        if bodies.len() == 1 && !designation.is_empty() {
            bodies[0].name = Some(designation.to_owned());
        }
        Ok((bodies, mounts, looks))
    }

    /// A configured library component whose components are joined
    /// (mitcad#2911, [`super::link_tree::library_keeps_components`]) read
    /// to link with its components, as a whole design file is
    /// (mitcad#2209): the images of its appearances from the commit
    /// `source` was read at; `existing` the linked component and its
    /// record when it is read again. A design of one component placed in
    /// an empty root comes in as that component (mitcad#2429).
    fn library_tree(
        &self,
        configured: &Configured,
        source: &LibrarySource,
        request: &LibraryRequest,
        existing: Option<(ComponentUid, &LinkTree)>,
    ) -> Result<TreeRead, ModelError> {
        let resolver = self
            .link_resolver()
            .ok_or_else(|| invalid("no component libraries are set up here"))?;
        let texture_request = LibraryRequest {
            rev: source.rev.clone(),
            ..request.clone()
        };
        let origin = CopySource::Library {
            resolver: &*resolver,
            request: &texture_request,
        };
        let top = match existing {
            Some((_, tree)) => super::link_tree::top_now(tree, &configured.state),
            None => super::link_tree::single_component(&configured.state),
        };
        self.design_tree(
            &configured.state,
            &source.path,
            &origin,
            None,
            existing,
            top.as_ref(),
        )
    }

    /// Inserts a library's component (Insert Component from a library):
    /// linked by default (read only; its bodies read from the commit
    /// recorded for it), or a copy of its design in the row with its
    /// history. The library, the commit, the row, the licence and the
    /// designation are recorded on the new component either way.
    pub fn insert_library_component(
        &mut self,
        part: &LibraryPart,
        options: &super::InsertOptions,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.insert_library(part, options)
            .map(|inserted| (inserted.component, inserted.occurrence))
    }

    /// [`Document::insert_library_component`], with the mount frames the
    /// new component has and the joint a mount placement made
    /// (mitcad#525); in the size its hole's diameter chooses when the
    /// placement asks for it (mitcad#6398).
    pub fn insert_library(
        &mut self,
        part: &LibraryPart,
        options: &super::InsertOptions,
    ) -> Result<Inserted, ModelError> {
        // A ring or a key on its groove follows its size (mitcad#6397).
        let source = super::mounts::MountSource::Library(part);
        let bound = self.bound_to_groove(source, options)?;
        let options = bound.as_ref().unwrap_or(options);
        let (SizeChoice { size, problem }, taken) = match &options.mount {
            Some(mount) => {
                let given =
                    options
                        .parameters
                        .as_ref()
                        .map(|parameters| super::mounts::MountOptions {
                            parameters,
                            config: None,
                        });
                // Its frame that fits, when asked for (mitcad#7310).
                let taken = self.choose_frame(source, given, mount)?;
                (self.size_of_taken(source, given, &taken)?, Some(taken))
            }
            None => (SizeChoice::default(), None),
        };
        let (mount, chosen) = taken.map_or((None, None), |t| (Some(t.mount), t.chosen));
        let options = &super::InsertOptions {
            mount,
            ..options.clone()
        };
        let mut inserted = match size {
            Some(size) => {
                let part = LibraryPart {
                    config: size.config.clone(),
                    ..part.clone()
                };
                let sized = super::InsertOptions {
                    parameters: size.parameters.clone(),
                    ..options.clone()
                };
                let mut inserted = self.insert_library_reusing(&part, &sized, true)?;
                if let Some(plan) = &mut inserted.plan {
                    plan.size = Some(size);
                }
                inserted
            }
            None => self.insert_library_reusing(part, options, true)?,
        };
        if let Some(plan) = &mut inserted.plan {
            plan.size_problem = problem;
            plan.chosen = chosen;
        }
        // A library component's origins and mount frames hidden unless
        // asked for (mitcad#3997), in the insert's own step.
        let shown = options.show_origins.unwrap_or(false);
        self.set_inserted_origins(&inserted.made(), shown);
        Ok(inserted)
    }

    /// [`Document::insert_library`]; with `parameters`, `reuse` places
    /// another occurrence of a component of the same part, version and
    /// option values when the design has one (mitcad#2691,
    /// `component_reuse.rs`). Replace Component makes its own.
    pub(super) fn insert_library_reusing(
        &mut self,
        part: &LibraryPart,
        options: &super::InsertOptions,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        if let Some(parameters) = &options.parameters {
            return self.insert_library_with_options(part, options, parameters, reuse);
        }
        // Linked with its threads modeled (mitcad#6716): with options, which
        // have the choice, none of its values its own.
        if options.link && options.modeled_threads {
            return self.insert_library_with_options(part, options, &BTreeMap::new(), reuse);
        }
        super::components::check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let request = LibraryRequest {
            library: part.library.clone(),
            url: part.url.clone(),
            rev: part.rev.clone(),
            component: part.component.clone(),
        };
        let resolver = self
            .link_resolver()
            .ok_or_else(|| invalid("no component libraries are set up here"))?;
        let source = resolver.library_source(&request).map_err(invalid)?;
        // A design of several parts, linked (mitcad#2909): a component of
        // each part, each made by a derived part of the one source the
        // design keeps, so that they share their options.
        if options.link && !source.parts.is_empty() {
            return self.insert_library_read(part, options, &BTreeMap::new(), &source, reuse);
        }
        if part.part.is_some() {
            // Refused with the reason for a design without parts.
            super::design_parts::chosen_parts(&source, part.part.as_deref())?;
            return Err(invalid(
                "only a linked insert takes one part of a library design of several parts; a \
                 copy takes the whole design",
            ));
        }
        // Textures come from the same commit even if a tag or HEAD moves.
        let texture_request = LibraryRequest {
            rev: source.rev.clone(),
            ..request
        };
        let mut configured = Self::configured(&source, part.config.as_deref())?;
        // A copy's own thread features and tapped holes modeled
        // (mitcad#6716).
        let mut kept = Vec::new();
        if options.modeled_threads {
            super::check_modeled_threads(&configured.state, &source.name)?;
            if let Some(state) =
                self.with_modeled_threads(&configured.state, true, &source.path, &mut kept)?
            {
                configured.state = state;
            }
        }
        let designation = designation(
            &source,
            &configured.state,
            configured.row.as_ref(),
            &part.standard,
        );
        let mut reference = library_ref(
            &source,
            configured.row.as_ref(),
            &designation,
            &part.standard,
        );
        // Linked in its row, a design with options keeps them to change
        // (mitcad#5555); a copy has the design's own parameters.
        reference.options =
            options.link && super::component_options::design_has_options(&configured.state);
        let wanted = options.name.clone().unwrap_or_else(|| {
            if designation.is_empty() {
                source.name.clone()
            } else {
                designation.clone()
            }
        });
        // Its components joined by joints (a hinge), read only, with the
        // joints, as a whole design file linked (mitcad#2911, mitcad#2209).
        let mut tree = None;
        // Its mount frames (mitcad#525): a linked part's are joint origins
        // of its own where the design has them; a copy has the design's.
        let (bodies, mounts) =
            if options.link && super::link_tree::library_keeps_components(&configured.state) {
                let mut read = self.library_tree(&configured, &source, &texture_request, None)?;
                let bodies = std::mem::take(&mut read.root);
                let looks = std::mem::take(&mut read.root_looks);
                // Kept in the read too: the frames of its parts ride on
                // the components built for them (mitcad#4955).
                let mounts = read.mounts.clone();
                tree = Some(read);
                (Some((bodies, looks)), mounts)
            } else if options.link {
                // With the materials and appearances the design gives its
                // bodies (mitcad#1921).
                let (bodies, mounts, looks) =
                    self.library_bodies(&configured, &designation, &source, &texture_request)?;
                (Some((bodies, looks)), mounts)
            } else if options.mount.is_some() {
                (None, self.design_mounts(&configured.state, &source.path)?)
            } else {
                (None, Vec::new())
            };
        // What failed in it (mitcad#7200, mitcad#7658).
        let failures = if options.link {
            self.take_link_failures(None)
        } else {
            None
        };
        let listed = super::mounts::listed_mounts(&configured.state);
        let plan = match &options.mount {
            Some(mount) => Some(self.plan_mount(&mounts, mount, &wanted)?),
            None => None,
        };
        // Read as its one component: where the design's root places it,
        // moved by the insert's placement (mitcad#2429).
        let dropped = match tree.as_ref().and_then(|read| read.top) {
            Some(top) => options.transform.after(&top.placement),
            None => options.transform,
        };
        let transform = plan.as_ref().map_or(dropped, |p| p.placement);
        let digest = part_digest(&source, configured.row.as_ref());
        let file = library_file(&source);
        // The part's purchased items in its row (mitcad#2941): linked, all
        // of its design's; copied, its root's, its components keeping
        // theirs. Its flow data in the row go with them (mitcad#7193).
        let given = if options.link {
            configured.state.whole_facts()
        } else {
            configured.state.inserted_facts(ComponentUid::ROOT)
        };
        // Its design's policy, as a design file brings it (mitcad#6600): a
        // copy is one of the design's root.
        let policy = if options.link {
            super::linked_policy::whole_design_policy(&configured.state)
        } else {
            configured.state.assembly.root_policy
        };
        // And the overlaps its design accepts (mitcad#7242).
        let overlaps = if options.link {
            configured.state.overlaps_for_links()
        } else {
            Vec::new()
        };
        // And its mass overrides (mitcad#8185).
        let masses = if options.link {
            self.masses_to_link(&configured.state, &source.path, tree.is_none())?
        } else {
            Vec::new()
        };
        // A copy has them as its own: what it links is copied without the
        // link.
        let own = if options.link {
            None
        } else {
            Some(self.unlinked_source(&configured.state, &source.path)?)
        };
        // What a copy's row sets, to tell a changed one without the library
        // (mitcad#8163).
        let row_dimensions = if options.link {
            Vec::new()
        } else {
            let piping = self.library_piping(&texture_request);
            let length = super::modified_parts::cut_length(source.build.as_ref(), piping.as_ref());
            let row = configured.row.as_ref();
            configured.state.row_dimensions(row, length.as_deref())
        };
        let label = format!("Insert {wanted}");
        let mut left_out = LeftOut::default();
        let inserted = self.apply(|state| {
            let position = state.marker;
            let name = match &options.name {
                Some(name) => {
                    state.check_component_name(name, ComponentUid(u32::MAX))?;
                    name.clone()
                }
                None => state.free_component_name(&wanted),
            };
            let made = state.assembly.create(Some(&name), None);
            state.assembly.set_policy(made, policy);
            let occurrence = state.assembly.place(made, parent, transform);
            let frames = match bodies {
                Some((bodies, looks)) => {
                    let base = BaseDef {
                        source: Some(file.clone()),
                        // With its components: the root may have no
                        // bodies of its own (mitcad#2911).
                        linked_tree: tree.is_some(),
                        ..BaseDef::new(bodies)
                    };
                    let single = base.bodies.len() == 1;
                    let added = state.add_feature_in(&FeatureDef::Base(base), None, made)?;
                    state.give_new_link_looks(added.uid, &looks)?;
                    if single && !designation.is_empty() {
                        let mut taken = state.body_names.values().cloned().collect();
                        let name = crate::exchange::unique_name(&designation, &mut taken);
                        state
                            .body_names
                            .insert(crate::ids::BodyUid::new(added.uid, 0), name);
                    } else if tree.is_none() {
                        // Several: their names in the design (mitcad#6286).
                        state.give_new_link_names(added.uid);
                    }
                    let mut frames = super::mounts::add_linked_mounts(state, made, &mounts)?;
                    let tree = match &tree {
                        Some(read) => Some(state.build_link_tree(made, read, &file)?),
                        None => None,
                    };
                    // Frames of the design's parts ride on them (mitcad#4955).
                    super::mounts::frame_paths(state, made, &mut frames);
                    let component = state.assembly.component_mut(made).expect("made");
                    component.link = Some(ExternalLink {
                        path: source.path.clone(),
                        digest,
                        feature: added.uid,
                        envelope: None,
                        frames: Vec::new(),
                        // Its bodies took what the design gives them
                        // (mitcad#1921).
                        looks: true,
                        grain: true,
                        given: Vec::new(),
                        parts: None,
                        unlinked: Vec::new(),
                        tree,
                        board: None,
                        references: None,
                        policy: true,
                        overlaps,
                        masses,
                        failures: failures.unwrap_or_default(),
                        // By its designation.
                        naming: None,
                    });
                    frames
                }
                None => {
                    let (_, copy) = state.copy_component_mapped(
                        own.as_ref().map_or(&configured.state, |own| &*own.state),
                        &[],
                        made,
                        None,
                        CopySource::Library {
                            resolver: &*resolver,
                            request: &texture_request,
                        },
                    )?;
                    if let Some(c) = state.assembly.component_mut(made) {
                        c.row_dimensions = configured
                            .state
                            .copied_row_dimensions(&row_dimensions, &copy.parameters);
                    }
                    left_out = copy.kept.left_out;
                    if let Some(own) = &own {
                        let root = ComponentUid::ROOT;
                        left_out = left_out.and(own.left_out_of(root, &copy, &state.assembly));
                    }
                    super::mounts::copied_mounts(state, made, &listed, &copy)
                }
            };
            let component = state.assembly.component_mut(made).expect("made");
            component.library = Some(reference);
            if options.link {
                component.take_given(given);
            } else {
                component.take_given_copy(given);
            }
            let joint = match &plan {
                Some(plan) => Some(super::mounts::attach_mount(
                    state, parent, occurrence, &frames, plan,
                )?),
                None => None,
            };
            // A mount shows as its joint (mitcad#6671).
            if joint.is_none() {
                state.record_inserted_copy(
                    position,
                    TimelineEntryKind::InsertFromLibrary,
                    occurrence,
                );
            }
            let inserted = Inserted {
                component: made,
                occurrence,
                joint,
                frames,
                plan,
                moves: Vec::new(),
                broken: None,
                reused: false,
                others: Vec::new(),
            };
            Ok((label, inserted))
        })?;
        // Threads that stay cosmetic (mitcad#6716).
        self.link_messages.extend(kept);
        // What a copy leaves out (mitcad#6935).
        self.link_messages.extend(left_out.lines());
        self.say_failures(inserted.component);
        Ok(inserted)
    }

    /// Changes linked library parts to other versions or rows, as one undo
    /// step; returns one line per part. A part whose name is its old
    /// designation is renamed after the new one. What uses its faces, edges
    /// and vertices stays on them (`linked_faces.rs`), with a line for each
    /// feature and annotation whose geometry is gone. A copied part does not
    /// follow its library and is refused.
    pub fn update_library_parts(
        &mut self,
        changes: &[LibraryChange],
    ) -> Result<Vec<String>, ModelError> {
        if changes.is_empty() {
            return Err(invalid("no library parts to change"));
        }
        // The parts of a library design inserted together take the same
        // version and row (mitcad#2909).
        let changes = &super::design_parts::with_fellow_parts(&self.state, changes);
        // Parts linked with their components and options take the version
        // as the source they keep (mitcad#2948).
        let (trees, others): (Vec<_>, Vec<_>) = changes.iter().cloned().partition(|c| {
            super::link_tree_options::is_library_tree_with_options(&self.state, c.component)
        });
        // Parts with options follow their sources (mitcad#801).
        let (options, plain): (Vec<_>, Vec<_>) = others
            .into_iter()
            .partition(|c| self.state.options_part(c.component).is_some());
        match (trees.is_empty(), options.is_empty(), plain.is_empty()) {
            (false, true, true) => self.update_library_tree_options(&trees),
            (true, false, true) => self.update_options_parts(&options),
            (true, true, _) => self.update_plain_library_parts(&plain),
            // Several kinds at once (mitcad#8203): one undo step all the
            // same, and a refusal of one leaves all as they were.
            _ => {
                let depth = self.undo_depth();
                let lines = self.as_one_step(|doc| {
                    let mut lines = Vec::new();
                    if !trees.is_empty() {
                        lines.extend(doc.update_library_tree_options(&trees)?);
                    }
                    if !options.is_empty() {
                        lines.extend(doc.update_options_parts(&options)?);
                    }
                    if !plain.is_empty() {
                        lines.extend(doc.update_plain_library_parts(&plain)?);
                    }
                    Ok(lines)
                })?;
                self.merge_undo(depth, "Update Library Components");
                Ok(lines)
            }
        }
    }

    /// [`Document::update_library_parts`] of parts without options.
    fn update_plain_library_parts(
        &mut self,
        changes: &[LibraryChange],
    ) -> Result<Vec<String>, ModelError> {
        let mut planned = Vec::new();
        // The lines of what failed in the parts' designs (mitcad#7200).
        let mut failed = Vec::new();
        for change in changes {
            let component = self
                .state
                .assembly
                .component(change.component)
                .ok_or_else(|| invalid(format!("component {} does not exist", change.component)))?;
            let (Some(old), Some(link)) = (component.library.clone(), component.link.clone())
            else {
                return Err(invalid(match component.library {
                    Some(_) => format!(
                        "{} is a copy of a library part: it does not follow the library; insert \
                         the part again for another version or size",
                        component.name
                    ),
                    None => format!("{} is not a part of a library", component.name),
                }));
            };
            let request = LibraryRequest {
                library: old.library.clone(),
                url: old.url.clone(),
                rev: change.rev.clone().unwrap_or_else(|| old.rev.clone()),
                component: old.component.clone(),
            };
            let source = self
                .library_source(&request)
                .map_err(|e| invalid(format!("{}: {e}", component.name)))?;
            let config = change.config.clone().or_else(|| old.config.clone());
            let configured = Self::configured(&source, config.as_deref())
                .map_err(|e| invalid(format!("{}: {e}", component.name)))?;
            // The standard it was named by stays where the new row has it
            // (mitcad#949).
            let designation = designation(
                &source,
                &configured.state,
                configured.row.as_ref(),
                &old.standard,
            );
            let mut reference = library_ref(
                &source,
                configured.row.as_ref(),
                &designation,
                &old.standard,
            );
            // Its options in the new version (mitcad#5555).
            reference.options = super::component_options::design_has_options(&configured.state);
            // A part linked with its components reads them again in place
            // (mitcad#2911): its joints keep their uids, so that a flexible
            // occurrence keeps its own values of them.
            let (bodies, mounts, looks, tree) = match &link.tree {
                Some(tree) => {
                    let existing = Some((change.component, tree));
                    let read = self
                        .library_tree(&configured, &source, &request, existing)
                        .map_err(|e| invalid(format!("{}: {e}", component.name)))?;
                    (Vec::new(), Vec::new(), Vec::new(), Some(read))
                }
                None => {
                    let (bodies, mounts, looks) =
                        self.library_bodies(&configured, &designation, &source, &request)?;
                    (bodies, mounts, looks, None)
                }
            };
            let failures = self.take_link_failures(None).unwrap_or_default();
            failed.extend(self.state.failure_lines(change.component, &failures));
            let digest = part_digest(&source, configured.row.as_ref());
            let file = library_file(&source);
            let rename = !old.designation.is_empty()
                && component.name == old.designation
                && designation != old.designation;
            let mut text = format!("{}:", component.name);
            if reference.rev != old.rev {
                text.push_str(&format!(
                    " version {} -> {}",
                    old.version_text(),
                    reference.version_text()
                ));
            }
            if reference.config != old.config {
                text.push_str(&format!(
                    " size {} -> {}",
                    old.config.as_deref().unwrap_or("-"),
                    reference.config.as_deref().unwrap_or("-")
                ));
            }
            if text.ends_with(':') {
                text.push_str(" unchanged");
            }
            // Its purchased items in the new version and row (mitcad#2941),
            // and its flow data there (mitcad#7193).
            let given = configured.state.whole_facts();
            // Its design policy at the version (mitcad#6600).
            let policy = self.policy_to_take(
                &configured.state,
                change.component,
                &link,
                source.rev != old.rev,
            )?;
            planned.push((
                change.component,
                link,
                reference,
                bodies,
                digest,
                rename,
                text,
                mounts,
                looks,
                tree.map(|read| (read, file)),
                given,
                policy,
                failures,
            ));
        }
        let label = match planned.as_slice() {
            [(uid, _, reference, ..)] => {
                let name = self.state.assembly.name(*uid);
                format!("Update {name} to {}", part_label(reference))
            }
            _ => "Update Library Components".to_owned(),
        };
        let mut lines: Vec<String> = planned.iter().map(|p| p.6.clone()).collect();
        let mut next = self.state_to_edit();
        {
            let state = &mut next;
            for (
                uid,
                link,
                reference,
                mut bodies,
                digest,
                rename,
                _,
                mounts,
                mut looks,
                tree,
                given,
                policy,
                failures,
            ) in planned
            {
                if let Some((read, file)) = tree {
                    // With its components (mitcad#2911): bodies, placements,
                    // joints and mount frames in place, with a line for
                    // each part or own value that went.
                    let update = TreeUpdate {
                        component: uid,
                        digest: digest.clone(),
                        file,
                        read: Some(read),
                        envelopes: Vec::new(),
                        options: None,
                        failures: Vec::new(),
                    };
                    state.update_link_tree(update, &mut lines)?;
                } else {
                    // Its mount frames follow the version and row (mitcad#525).
                    super::mounts::update_linked_mounts(state, uid, &mounts)?;
                    let position = state.require(link.feature)?;
                    let mut entry = (*state.features[position]).clone();
                    if let FeatureDef::Base(base) = &mut entry.def {
                        // Several bodies keep their numbers by where they
                        // come from, as those of a linked design do
                        // (mitcad#7934); the one body of a part is the one
                        // it had.
                        if base.bodies.len() > 1 || bodies.len() > 1 {
                            super::linked_numbers::keep_source_numbers(
                                &base.bodies,
                                &mut bodies,
                                &mut looks,
                            );
                        }
                        // Materials, appearances and grain directions
                        // follow the source (mitcad#1921, mitcad#7659).
                        state.give_linked_looks(link.feature, &base.bodies, &mut bodies, &looks);
                        // So do the names of several (mitcad#6286); one
                        // body goes by the designation, below.
                        if bodies.len() > 1 {
                            state.give_linked_names(link.feature, &base.bodies, &bodies);
                        }
                        base.bodies = bodies;
                        base.source = Some(format!(
                            "{} {}",
                            reference.library,
                            file_label(&reference.path)
                        ));
                    }
                    state.features[position] = Arc::new(entry);
                }
                let body = crate::ids::BodyUid::new(link.feature, 0);
                if rename
                    && state.body_names.get(&body) == Some(&old_designation(&state.assembly, uid))
                {
                    let mut taken = state.body_names.values().cloned().collect();
                    let name = crate::exchange::unique_name(&reference.designation, &mut taken);
                    state.body_names.insert(body, name);
                }
                let new_name = rename.then(|| state.free_component_name(&reference.designation));
                let component = state.assembly.component_mut(uid).expect("checked");
                if let Some(name) = new_name {
                    component.name = name;
                }
                if let Some(l) = component.link.as_mut() {
                    l.digest = digest;
                    l.path = reference.path.clone();
                    // Its bodies took the source's materials (mitcad#1921).
                    l.looks = true;
                    // What failed in it now (mitcad#7658).
                    l.failures = failures;
                    l.grain = true;
                }
                component.library = Some(reference);
                component.take_given(given);
                state.take_linked_policies(policy);
            }
        }
        // What uses the faces of the parts stays on them, as Update Link
        // keeps it (mitcad#7934).
        lines.extend(self.follow_updated_faces(&self.state, &mut next)?);
        lines.extend(failed);
        self.apply(|state| {
            *state = next;
            Ok((label, lines))
        })
    }

    /// Reads the linked library parts again from the commits recorded for
    /// them (part of [`Document::update_links`]): the new bodies of those
    /// whose design or row differs from what was saved, and one message per
    /// part that changed or could not be read. A part linked with its
    /// components (mitcad#2911) is read with them, into `trees`. The
    /// purchased items and flow data an unchanged part gives components that do not keep
    /// them yet go into `facts` (mitcad#2950), the design policies the parts
    /// give into `policies` (mitcad#6600: an unchanged part's for a link
    /// that did not take it yet), and the names an unchanged part's design
    /// gives relationships that did not record them into `names`
    /// (mitcad#7367).
    pub(super) fn library_link_updates(
        &self,
        messages: &mut Vec<String>,
        trees: &mut Vec<TreeUpdate>,
        facts: &mut Vec<super::given_facts::StaleFacts>,
        policies: &mut LinkedPolicies,
        names: &mut super::linked_feature_names::LinkedFeatureNames,
    ) -> Result<Vec<LinkUpdate>, ModelError> {
        let parts: Vec<(ComponentUid, String, ExternalLink, LibraryRef)> = self
            .state
            .assembly
            .components
            .iter()
            // Parts with options are read from their sources (mitcad#801),
            // those linked with their components too (mitcad#2948).
            .filter(|c| self.state.options_part(c.uid).is_none())
            .filter(|c| !super::link_tree_options::is_library_tree_with_options(&self.state, c.uid))
            .filter_map(|c| Some((c.uid, c.name.clone(), c.link.clone()?, c.library.clone()?)))
            .collect();
        let mut updates = Vec::new();
        for (uid, name, link, library) in parts {
            let request = LibraryRequest {
                library: library.library.clone(),
                url: library.url.clone(),
                rev: library.rev.clone(),
                component: library.component.clone(),
            };
            let source = match self.library_source(&request) {
                Ok(source) => source,
                // A subscriber library that is not on this computer
                // (mitcad#6093): what is missing, in words. What getting it
                // takes is the application's to say, which knows whether it
                // shows these libraries.
                Err(_)
                    if crate::library::is_part_library_license(&library.license)
                        && !self
                            .link_resolver()
                            .is_some_and(|resolver| resolver.installed(&request)) =>
                {
                    messages.push(format!(
                        "{name}: its library is not on this computer; it keeps the bodies saved \
                         with the design"
                    ));
                    continue;
                }
                Err(e) => {
                    messages.push(format!(
                        "{name}: library {} {} ({}) cannot be read ({e}); it keeps the bodies \
                         saved with the design",
                        library.library,
                        library.version_text(),
                        crate::library::shown_url(&library.url)
                    ));
                    continue;
                }
            };
            let configured = match Self::configured(&source, library.config.as_deref()) {
                Ok(configured) => configured,
                Err(e) => {
                    messages.push(format!(
                        "{name}: {e}; it keeps the bodies saved with the design"
                    ));
                    continue;
                }
            };
            let digest = part_digest(&source, configured.row.as_ref());
            // Unchanged: read only for the materials of a link made before
            // them (mitcad#1923); a link shown by its envelope has none.
            let once = digest == link.digest;
            // Its design policy (mitcad#6600): a changed part's once it is
            // taken, below; that of an unchanged one now, for a link that
            // did not take it yet.
            let mut policy = self.policy_to_take(&configured.state, uid, &link, !once)?;
            if once && let Some(taken) = policy.take() {
                let from = format!("{} {}", library.library, library.version_text());
                messages.extend(self.state.taken_policy_line(&taken, &from));
                policies.push(taken);
            }
            if once && self.state.feature_names_wanted(&link) {
                let from = format!("{} {}", library.library, library.version_text());
                self.state.unrecorded_feature_names(
                    uid,
                    &link,
                    &configured.state,
                    &from,
                    names,
                    messages,
                );
            }
            // Or for the grain directions of one saved before its bodies took
            // them (mitcad#7659).
            let grain = once && super::linked_looks::wants_grain(&link, &source.text);
            // Or for the record of its bodies that its design's mass
            // overrides go by (mitcad#8185).
            let masses = once && link.envelope.is_none() && wants_masses(&link, &source.text);
            if once && (link.looks || link.envelope.is_some()) && !grain && !masses {
                // A part placed before its components kept its design's
                // purchased items (mitcad#2941) takes them, without its
                // bodies read again (mitcad#2950).
                let stale = self.state.stale_facts(uid, &link, &configured.state);
                let from = format!("{} {}", library.library, library.version_text());
                messages.extend(self.state.facts_taken(uid, &stale, &from));
                facts.extend(stale);
                continue;
            }
            // Linked with its components (mitcad#2911): read with them, in
            // place.
            if let Some(tree) = &link.tree {
                let read = self.library_tree(&configured, &source, &request, Some((uid, tree)));
                // What failed in it (mitcad#7200, mitcad#7658).
                let failures = self.take_link_failures(None).unwrap_or_default();
                let failed = self.state.failure_lines(uid, &failures);
                match read {
                    Ok(read) => {
                        if !(once && link.looks) {
                            messages.push(format!(
                                "{name} is updated from {} {}",
                                library.library,
                                library.version_text()
                            ));
                        } else if read.gives_grain() {
                            let from = format!("{} {}", library.library, library.version_text());
                            messages.push(super::linked_looks::grain_line(&name, &from));
                        }
                        policies.extend(policy);
                        trees.push(TreeUpdate {
                            component: uid,
                            digest,
                            file: library_file(&source),
                            read: Some(read),
                            envelopes: Vec::new(),
                            options: None,
                            failures,
                        });
                    }
                    Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                    Err(e) => messages.push(format!(
                        "{name}: {e}; it keeps the bodies saved with the design"
                    )),
                }
                messages.extend(failed);
                continue;
            }
            let read = self.library_bodies(&configured, &library.designation, &source, &request);
            let failures = self.take_link_failures(None).unwrap_or_default();
            let failed = self.state.failure_lines(uid, &failures);
            match read {
                Ok((bodies, mounts, looks)) => {
                    if !once {
                        messages.push(format!(
                            "{name} is updated from {} {}",
                            library.library,
                            library.version_text()
                        ));
                    } else {
                        let from = format!("{} {}", library.library, library.version_text());
                        messages
                            .extend(super::linked_looks::taken_line(&name, &link, &looks, &from));
                    }
                    // Its purchased items (mitcad#2941) and its flow data
                    // (mitcad#7193) in its row.
                    let given = configured.state.whole_facts();
                    policies.extend(policy);
                    let link = link.with_failures(failures);
                    updates.push((uid, link, digest, bodies, mounts, looks, given, None));
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => messages.push(format!(
                    "{name}: {e}; it keeps the bodies saved with the design"
                )),
            }
            messages.extend(failed);
        }
        self.library_tree_grain_updates(messages, trees)?;
        Ok(updates)
    }

    /// The parts of the design (its components other than the root) with
    /// how many times each is placed, a library part under its
    /// designation; in the order the components were made.
    pub fn parts_list(&self) -> Vec<PartsListRow> {
        // Placements of each component in the design: an occurrence counts
        // as many times as its parent is placed (the root once), those a
        // Remove Component step ended not (mitcad#8216). A component with
        // none left is no part of the design at the marker.
        let a = &*self.state.live_assembly();
        let mut memo = BTreeMap::new();
        let own_numbers = crate::part_numbers::current();
        a.components
            .iter()
            .filter(|c| a.ended().is_empty() || !self.state.is_removed(c.uid))
            .map(|c| {
                // A BUILD part (mitcad#375): its source's record; a part
                // with options (mitcad#801): its combination's; a changed
                // copy (mitcad#8163): what it is changed from.
                let build = self.library_list_entry(c.uid);
                let modified = build.as_ref().and_then(|b| b.modified.clone());
                let library = build
                    .as_ref()
                    .map(|b| b.library.clone())
                    .or_else(|| c.library.clone());
                let given = build
                    .as_ref()
                    .map(|b| b.designation.clone())
                    .or_else(|| c.library.as_ref().map(|l| l.designation.clone()))
                    .filter(|d| !d.is_empty())
                    // A BUILD end cap's plate (mitcad#2243).
                    .or_else(|| self.end_cap_designation(c.uid))
                    // A frame's plate (mitcad#7286).
                    .or_else(|| self.frame_plate_designation(c.uid))
                    // A part converted to features keeps it (mitcad#1815).
                    .or_else(|| self.stored_text(c.uid, "Designation"));
                // A pipe's size, material and cut length (mitcad#7161).
                let given = match self.placed_pipe(c.uid) {
                    Some(pipe) => {
                        let name = given.unwrap_or_else(|| c.name.clone());
                        Some(pipe.designation(&name, true))
                    }
                    None => given,
                };
                // No article is of a changed part, the user's own neither.
                let supplier_parts = if modified.is_some() {
                    Vec::new()
                } else {
                    own_and_library_articles(&own_numbers, given.as_deref(), library.as_ref())
                };
                PartsListRow {
                    component: c.uid,
                    name: c.name.clone(),
                    designation: given.unwrap_or_else(|| c.name.clone()),
                    quantity: super::purchased_items::placements(a, c.uid, &mut memo, 0),
                    linked: c.link.is_some(),
                    // The component's own Supplier first, then its
                    // library's (mitcad#3538); the library's stays in its
                    // Library set and the suppliers' articles.
                    supplier: self
                        .own_text(c.uid, "Supplier")
                        .or_else(|| {
                            library
                                .as_ref()
                                .map(|l| l.supplier.trim().to_owned())
                                .filter(|s| !s.is_empty())
                        })
                        .or_else(|| self.stored_text(c.uid, "Supplier"))
                        .unwrap_or_default(),
                    // The component's own number first, then its entry's
                    // (mitcad#2138); an empty one counts as none.
                    part_number: self
                        .stored_text(c.uid, "Part number")
                        .or_else(|| entry_part_number(build.as_ref(), library.as_ref()))
                        .unwrap_or_default(),
                    supplier_url: library
                        .as_ref()
                        .map(|l| l.supplier_url.clone())
                        .unwrap_or_default(),
                    supplier_parts,
                    library,
                    modified,
                }
            })
            .collect()
    }

    /// The part number a library or BUILD part's entry gives it (its BUILD
    /// or options entry's, else its library's), whatever number of its
    /// own the component has: what the read-only `Library/Part number`
    /// row shows (mitcad#2138). None for another component or an empty
    /// number.
    #[doc(hidden)]
    pub fn library_part_number(&self, component: ComponentUid) -> Option<String> {
        let build = self.library_list_entry(component);
        let library = build.as_ref().map(|b| b.library.clone()).or_else(|| {
            self.state
                .assembly
                .component(component)
                .and_then(|c| c.library.clone())
        });
        entry_part_number(build.as_ref(), library.as_ref())
    }

    /// A component's own stored text `key` (of any set): its `Part
    /// number`, which comes first in the parts list (mitcad#2138): one
    /// brought in from the web gets its file name's first part
    /// (mitcad#1579), and a user may give any component one; its
    /// `Designation` and `Supplier`, which a part converted to features
    /// keeps from its library (mitcad#1815).
    /// A value of the component's own sets comes before one its Library
    /// set keeps (mitcad#3538).
    pub(super) fn stored_text(&self, component: ComponentUid, key: &str) -> Option<String> {
        use crate::properties::{LIBRARY_SET, PropertyOwner, same_name};
        self.own_text(component, key).or_else(|| {
            self.state
                .properties
                .sets(PropertyOwner::Component(component))
                .iter()
                .filter(|group| same_name(&group.name, LIBRARY_SET))
                .flat_map(|group| group.properties.iter())
                .find(|p| same_name(&p.key, key))
                .and_then(|p| plain_text(&p.value))
        })
    }

    /// A component's own stored text `key` in a set other than its
    /// Library set (mitcad#3538): what the user gave it, never what a
    /// library gave.
    #[doc(hidden)]
    pub fn own_text(&self, component: ComponentUid, key: &str) -> Option<String> {
        self.owner_stored_text(crate::properties::PropertyOwner::Component(component), key)
    }

    /// Any owner's own stored text `key` (`Key` in any set but the
    /// Library set): a text or a whole number, trimmed; none when empty
    /// (mitcad#3538: a body listed on its own has its own Part number). A
    /// text that refers to other values filled in (mitcad#4504), then not
    /// trimmed, so that it reads as in Property Sets (mitcad#6155: a file
    /// name keeps the spaces at its ends).
    #[doc(hidden)]
    pub fn owner_stored_text(
        &self,
        owner: crate::properties::PropertyOwner,
        key: &str,
    ) -> Option<String> {
        use crate::properties::{LIBRARY_SET, PropertyValue, same_name};
        let property = self
            .state
            .properties
            .sets(owner)
            .iter()
            .filter(|group| !same_name(&group.name, LIBRARY_SET))
            .flat_map(|group| group.properties.iter())
            .find(|p| same_name(&p.key, key))?;
        let value = &property.value;
        match value {
            // With the text's decimals (mitcad#5675).
            PropertyValue::Text(text) if super::property_references::refers(value) => {
                let style = super::physical_decimals::ValueStyle::shown(
                    crate::drawing::DecimalSeparator::Point,
                );
                let filled = self
                    .filled_property(owner, property, style)
                    .map_or_else(|| text.clone(), |f| f.text);
                (!filled.trim().is_empty()).then_some(filled)
            }
            _ => plain_text(value),
        }
    }
}

/// A stored text or whole number as text, trimmed; none when empty.
fn plain_text(value: &crate::properties::PropertyValue) -> Option<String> {
    use crate::properties::PropertyValue;
    match value {
        PropertyValue::Text(text) => Some(text.trim().to_owned()),
        PropertyValue::Integer(number) => Some(number.to_string()),
        _ => None,
    }
    .filter(|text| !text.is_empty())
}

/// The part number of a library or BUILD part's entry: its BUILD or
/// options entry's, else its library's; an empty one counts as none at
/// every step (mitcad#2138).
fn entry_part_number(
    build: Option<&crate::build::part_info::ListEntry>,
    library: Option<&LibraryRef>,
) -> Option<String> {
    let given = |number: &str| Some(number.trim().to_owned()).filter(|n| !n.is_empty());
    build
        .and_then(|b| given(&b.part_number))
        .or_else(|| library.and_then(|l| given(&l.part_number)))
}

/// The suppliers' articles of a part listed as `designation` (None for a
/// component named by its own name only): the user's own part numbers of
/// its size (mitcad#6168), then those its library gave.
fn own_and_library_articles(
    own: &crate::part_numbers::PartNumbers,
    designation: Option<&str>,
    library: Option<&LibraryRef>,
) -> Vec<SupplierPart> {
    let given = library
        .map(|l| l.supplier_parts.clone())
        .unwrap_or_default();
    if own.is_empty() {
        return given;
    }
    // The library's suppliers, as its articles name them.
    let known: Vec<(String, String)> = given
        .iter()
        .map(|p| (p.supplier.clone(), p.supplier_name.clone()))
        .collect();
    let names = designation
        .into_iter()
        .chain(library.map(|l| l.designation.as_str()));
    crate::part_numbers::merged(own.articles(names, &known), given)
}

/// The names of a table's rows, for messages.
pub(super) fn row_names(table: &Configurations) -> String {
    if table.rows.is_empty() {
        return "none".to_owned();
    }
    let names: Vec<&str> = table.rows.iter().map(|r| r.name.as_str()).collect();
    if names.len() > 12 {
        format!("{}, ... ({} in all)", names[..12].join(", "), names.len())
    } else {
        names.join(", ")
    }
}

/// What a part's link records: the source's text and the row, so that a
/// row whose values changed in another version counts as a change.
fn part_digest(source: &LibrarySource, row: Option<&ConfigurationRow>) -> String {
    let row = row.map_or_else(String::new, |r| {
        serde_json::to_string(r).expect("a row serializes")
    });
    digest(&format!("{}\n{row}", source.text))
}

/// What a linked library part's base features say they come from, and its
/// messages name: the library and the design's file (`mitcad-hinges
/// box.mitcad`).
fn library_file(source: &LibrarySource) -> String {
    format!("{} {}", source.library, file_label(&source.path))
}

fn library_ref(
    source: &LibrarySource,
    row: Option<&ConfigurationRow>,
    designation: &str,
    standard: &str,
) -> LibraryRef {
    let row_name = row.map(|r| r.name.as_str());
    LibraryRef {
        library: source.library.clone(),
        url: source.url.clone(),
        rev: source.rev.clone(),
        label: source.label.clone(),
        component: source.component.clone(),
        path: source.path.clone(),
        config: row.map(|r| r.name.clone()),
        license: source.license.clone(),
        authors: source.authors.clone(),
        designation: designation.to_owned(),
        supplier: source.supplier.clone().unwrap_or_default(),
        part_number: row
            .and_then(|r| r.part_number.clone())
            .or_else(|| source.part_number.clone())
            .unwrap_or_default(),
        supplier_url: row
            .and_then(|r| r.supplier_url.clone())
            .or_else(|| source.supplier_url.clone())
            .unwrap_or_default(),
        standard: row_standard(source, row_name, standard),
        supplier_parts: row_supplier_parts(source, row_name),
        // Not for print services (mitcad#2214): copied at insert and
        // update, so that the design keeps it without the library.
        non_printable: source.non_printable,
        // Not sectioned in drawings (mitcad#3135), kept the same way.
        not_sectioned: source.not_sectioned,
        part: None,
        options: false,
    }
}

/// How a library component read through the resolver is named in its
/// combinations, by the standard `chosen` (empty: its row's first).
pub(super) fn library_naming<'a>(
    source: &'a LibrarySource,
    chosen: &'a str,
) -> crate::part_options::Naming<'a> {
    crate::part_options::Naming {
        pattern: &source.designation,
        standard: &source.standard,
        name: &source.name,
        fallback: if source.standard.trim().is_empty() {
            "{name} {config}"
        } else {
            "{standard} {config}"
        },
        rows: Some(&source.rows),
        chosen,
    }
}

/// A part's version and row for an undo label: `v1.1.0, M5x20`.
fn part_label(reference: &LibraryRef) -> String {
    let version = if reference.label.is_empty() {
        reference.rev.chars().take(7).collect()
    } else {
        reference.label.clone()
    };
    match &reference.config {
        Some(config) => format!("{version}, {config}"),
        None => version,
    }
}

/// The designation a component's library reference has.
fn old_designation(assembly: &crate::assembly::Assembly, uid: ComponentUid) -> String {
    assembly
        .component(uid)
        .and_then(|c| c.library.as_ref())
        .map(|l| l.designation.clone())
        .unwrap_or_default()
}
