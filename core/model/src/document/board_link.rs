// SPDX-License-Identifier: MIT
//! Printed circuit boards linked from their `.kicad_pcb` files
//! (mitcad#2648): Insert Board places a component that shows the board's
//! design (`board_design.rs`) as a design linked with its components shows
//! a design file (`link_tree.rs`, mitcad#2209): read only, the board's
//! bodies in the linked component, each footprint a component of its own
//! placed in it. The link records the options it is read with
//! ([`BoardLink`]): reading the file again (`update_links` when the design
//! opens, Update Link while it is open) keeps them and the component's
//! placement, and takes what changed. Its digest covers the file's text,
//! the options, the project file beside it and the size and time of each
//! 3D model file the board uses with its options (those of the parts left
//! out of the bill of materials when they come in, mitcad#3193), so that a
//! changed model or project file is read again too.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::board_design::{
    BoardDesign, ModelReach, board_design, board_model_folders, board_models,
};
use super::components::{check_transform, digest, file_label, followed_link, recorded_link_path};
use super::copy::CopySource;
use super::link_updates::{BoardLayersLeftOut, LinkRead, LinksUpdated};
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{BoardLink, ExternalLink};
use crate::features::{BaseDef, FeatureDef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::properties::{PropertyGroup, PropertyOwner, Source, same_name};
use crate::transform::Transform;

/// Whether a path names a board file (`.kicad_pcb`).
pub fn is_board_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("kicad_pcb"))
}

/// What Insert Board is asked for.
#[derive(Debug, Clone)]
pub struct BoardInsert {
    /// Which holes, and whether the copper and the silkscreen come in.
    pub options: BoardLink,
    /// Its placement in the active component.
    pub transform: Transform,
    /// The component's name; the file's name when None.
    pub name: Option<String>,
    /// The folder a relative path is relative to (the design file's).
    pub base: Option<PathBuf>,
    /// Only 3D models inside these folders are read (an agent's
    /// connection: its folders for designs); None: wherever they are.
    pub model_folders: Option<Vec<PathBuf>>,
}

impl Default for BoardInsert {
    fn default() -> Self {
        Self {
            options: BoardLink::default(),
            transform: Transform::IDENTITY,
            name: None,
            base: None,
            model_folders: None,
        }
    }
}

/// What Insert Board made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardInserted {
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
    pub name: String,
    /// The footprints placed as components, and of them those a box of
    /// the courtyard stands for.
    pub parts: usize,
    pub boxes: usize,
    pub holes: usize,
    /// What did not come in as the file has it, one line each.
    pub messages: Vec<String>,
    /// The copper and silkscreen layers asked for that could not be built
    /// and are left out (mitcad#3009): `copper_top`, `copper_bottom`,
    /// `silkscreen_top`, `silkscreen_bottom`.
    pub layers_left_out: Vec<String>,
}

/// The environment's variables, for the 3D models' paths.
fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The digest of a linked board: of its text, the options it is read
/// with, the project file beside it (mitcad#3141) and the size and time
/// of each 3D model file it uses.
pub(super) fn board_digest(text: &str, file: &Path, options: &BoardLink) -> String {
    let mut all = String::with_capacity(text.len() + 64);
    all.push_str(text);
    all.push_str(&format!(
        "\noptions {} {} {}",
        options.holes.as_str(),
        options.copper,
        options.silkscreen
    ));
    // The stand-ins and the parts left out of the bill of materials
    // (mitcad#3193) only when not as a board stored before them reads, so
    // that its digest stays.
    if !options.stand_ins {
        all.push_str(" no-stand-ins");
    }
    if options.bom_excluded {
        all.push_str(" bom-excluded");
    }
    // The project file beside it, whose text variables its texts take
    // (mitcad#3141).
    if let Ok(project) = std::fs::read_to_string(file.with_extension("kicad_pro")) {
        all.push_str("\nproject ");
        all.push_str(&project);
    }
    if let Ok(board) = mitcad_pcb::parse_board(text) {
        let dir = file.parent().unwrap_or(Path::new("."));
        // The models found as the board's design finds them (mitcad#3110).
        let mapped = board_model_folders();
        let reach = ModelReach {
            env: &environment,
            mapped: &mapped,
            folders: None,
        };
        for model in board_models(&board, dir, &reach, options) {
            let meta = std::fs::metadata(&model).ok();
            let size = meta.as_ref().map_or(0, |m| m.len());
            let time = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            all.push_str(&format!("\nmodel {} {size} {time}", model.display()));
        }
    }
    digest(&all)
}

/// The digest a linked file has now: a design's text's, or a board's
/// ([`board_digest`]).
pub(super) fn current_digest(file: &Path, link: &ExternalLink) -> std::io::Result<String> {
    let text = std::fs::read_to_string(file)?;
    Ok(match &link.board {
        Some(options) => board_digest(&text, file, options),
        None => digest(&text),
    })
}

/// A component's properties from a board's file (source `pcb`) in the
/// board's design `source`; none for a design file's component.
pub(super) fn board_properties(source: &DocState, component: ComponentUid) -> Vec<PropertyGroup> {
    source
        .properties
        .sets(PropertyOwner::Component(component))
        .iter()
        .filter_map(|group| {
            let properties: Vec<_> = group
                .properties
                .iter()
                .filter(|p| p.source == Source::Pcb)
                .cloned()
                .collect();
            (!properties.is_empty()).then(|| PropertyGroup {
                name: group.name.clone(),
                properties,
            })
        })
        .collect()
}

impl DocState {
    /// A linked board's bodies (the base feature `feature`) take the names
    /// the board's design gives them (`Copper top`, `Silkscreen bottom`, …;
    /// mitcad#3006), as an import's bodies take theirs: the link carries
    /// them on its bodies, which would otherwise be listed as `Body<n>`.
    /// Read again, the bodies are named anew (a layer added or left out
    /// moves the bodies after it); a body without a name has none.
    pub(super) fn name_board_bodies(&mut self, feature: FeatureUid) {
        let Some(FeatureDef::Base(base)) = self.entry(feature).map(|f| &f.def) else {
            return;
        };
        let names: Vec<(BodyUid, Option<String>)> = (0u32..)
            .zip(&base.bodies)
            .map(|(i, body)| {
                (
                    BodyUid::new(feature, body.number.unwrap_or(i)),
                    body.name.clone().filter(|n| !n.trim().is_empty()),
                )
            })
            .collect();
        self.body_names.retain(|uid, _| uid.feature != feature);
        for (uid, name) in names {
            if let Some(name) = name {
                self.body_names.insert(uid, name);
            }
        }
    }

    /// A linked board's component takes the properties the file gives it
    /// (`read`): a value the user changed stays (it keeps the file's as its
    /// source value), and one the file no longer gives goes unless the user
    /// changed it. Properties of other sources are left alone; a design
    /// file's component (no properties from a board) changes nothing.
    pub(super) fn follow_board_properties(
        &mut self,
        component: ComponentUid,
        read: &[PropertyGroup],
    ) {
        let owner = PropertyOwner::Component(component);
        let given = |set: &str, key: &str| {
            read.iter().any(|g| {
                same_name(&g.name, set) && g.properties.iter().any(|p| same_name(&p.key, key))
            })
        };
        let gone: Vec<(String, String)> = self
            .properties
            .sets(owner)
            .iter()
            .flat_map(|g| {
                g.properties
                    .iter()
                    .filter(|p| p.source == Source::Pcb && !p.edited())
                    .map(|p| (g.name.clone(), p.key.clone()))
            })
            .filter(|(set, key)| !given(set, key))
            .collect();
        for (set, key) in gone {
            self.properties.remove(owner, &set, &key);
        }
        for group in read {
            for property in &group.properties {
                match self.properties.get(owner, &group.name, &property.key) {
                    Some(old) if old.edited() => {
                        let mut kept = old.clone();
                        kept.imported = Some(property.value.clone());
                        self.properties.put(owner, &group.name, kept);
                    }
                    _ => self.properties.put(owner, &group.name, property.clone()),
                }
            }
        }
    }
}

/// A board file read with its options: its design and the link's digest.
pub(super) struct BoardRead {
    pub design: BoardDesign,
    pub digest: String,
}

impl<K: Kernel> Document<K> {
    /// The board's design from its file's text (`file`: where it is).
    pub(super) fn board_from_text(
        &self,
        text: &str,
        file: &Path,
        options: &BoardLink,
    ) -> Result<BoardDesign, ModelError> {
        self.board_within(text, file, options, None)
    }

    /// [`Document::board_from_text`], its models read only inside
    /// `folders` when given.
    fn board_within(
        &self,
        text: &str,
        file: &Path,
        options: &BoardLink,
        folders: Option<&[PathBuf]>,
    ) -> Result<BoardDesign, ModelError> {
        let mapped = board_model_folders();
        let reach = ModelReach {
            env: &environment,
            mapped: &mapped,
            folders,
        };
        board_design(&self.kernel, text, file, options, reach).map_err(invalid)
    }

    /// A board file read with `options`.
    pub(super) fn read_board(
        &self,
        file: &Path,
        options: &BoardLink,
    ) -> Result<BoardRead, ModelError> {
        self.read_board_within(file, options, None)
    }

    /// [`Document::read_board`], its models read only inside `folders`
    /// when given.
    fn read_board_within(
        &self,
        file: &Path,
        options: &BoardLink,
        folders: Option<&[PathBuf]>,
    ) -> Result<BoardRead, ModelError> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| invalid(format!("the board file cannot be read ({e})")))?;
        let design = self.board_within(&text, file, options, folders)?;
        Ok(BoardRead {
            digest: board_digest(&text, file, options),
            design,
        })
    }

    /// Insert Board (mitcad#2648): the board of a `.kicad_pcb` file linked
    /// as a component placed in the active component, each footprint that
    /// is a part of its bill of materials a component in it (see the module
    /// docs). One undo step, `Insert <file>`.
    pub fn insert_board(
        &mut self,
        path: &str,
        insert: &BoardInsert,
    ) -> Result<BoardInserted, ModelError> {
        check_transform(&insert.transform)?;
        if !is_board_path(path) {
            return Err(invalid(
                "Insert Board takes a circuit board's file (.kicad_pcb)",
            ));
        }
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let base = insert.base.as_deref();
        let resolved = std::path::absolute(super::components::resolve_path(path, base))
            .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))?;
        let label = file_label(path);
        let read = self
            .read_board_within(&resolved, &insert.options, insert.model_folders.as_deref())
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        let origin = CopySource::Document(resolved.parent());
        let mut tree = self.design_tree(&read.design.state, path, &origin, None, None, None)?;
        let bodies = std::mem::take(&mut tree.root);
        let looks = std::mem::take(&mut tree.root_looks);
        let stem = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Board")
            .to_owned();
        let wanted = insert.name.clone().unwrap_or(stem);
        let recorded = recorded_link_path(path, &resolved, base);
        let options = insert.options;
        let digest = read.digest;
        let (component, occurrence, name) = self.apply(|state| {
            let name = match &insert.name {
                Some(name) => {
                    state.check_component_name(name, ComponentUid(u32::MAX))?;
                    name.clone()
                }
                None => state.free_component_name(&wanted),
            };
            let made = state.assembly.create(Some(&name), None);
            let occurrence = state.assembly.place(made, parent, insert.transform);
            let base = BaseDef {
                source: Some(label.clone()),
                linked_tree: true,
                ..BaseDef::new(bodies)
            };
            let added = state.add_feature_in(&FeatureDef::Base(base), None, made)?;
            state.name_board_bodies(added.uid);
            state.give_new_link_looks(added.uid, &looks)?;
            let tree = state.build_link_tree(made, &tree, &label)?;
            state.assembly.component_mut(made).expect("made").link = Some(ExternalLink {
                path: recorded,
                digest,
                feature: added.uid,
                envelope: None,
                frames: Vec::new(),
                looks: true,
                given: Vec::new(),
                parts: None,
                unlinked: Vec::new(),
                tree: Some(tree),
                board: Some(options),
                references: None,
            });
            Ok((format!("Insert {label}"), (made, occurrence, name)))
        })?;
        Ok(BoardInserted {
            component,
            occurrence,
            name,
            parts: read.design.parts,
            boxes: read.design.boxes,
            holes: read.design.holes,
            messages: read.design.messages,
            layers_left_out: read
                .design
                .layers_left_out
                .iter()
                .map(|k| (*k).to_owned())
                .collect(),
        })
    }

    /// The options a linked board is read with (None for another
    /// component).
    pub fn board_options(&self, component: ComponentUid) -> Option<BoardLink> {
        self.state
            .assembly
            .component(component)?
            .link
            .as_ref()?
            .board
    }

    /// A linked board read again with other options (which holes, the
    /// copper, the silkscreen), kept from now on: one undo step `Board
    /// Options of <name>`; nothing changes, and there is no undo step, when
    /// it is read with them already. The file is followed as Update Link
    /// follows it (`base`: the design file's folder; None: the folder the
    /// design was read from); a file that is not followed or cannot be read
    /// is refused, the board as it was.
    pub fn set_board_options(
        &mut self,
        component: ComponentUid,
        options: BoardLink,
        base: Option<&Path>,
    ) -> Result<LinksUpdated, ModelError> {
        let a = &self.state.assembly;
        if !a.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        let name = a.name(component);
        let Some(link) = a
            .component(component)
            .and_then(|c| c.link.clone())
            .filter(|l| l.board.is_some())
        else {
            return Err(invalid(format!(
                "{name} is not a linked circuit board; only a board inserted from its file has \
                 board options"
            )));
        };
        if link.board == Some(options) {
            return Ok(LinksUpdated {
                updated: Vec::new(),
                messages: vec![format!("{name} is read with these options already")],
                layers_left_out: Vec::new(),
                ..LinksUpdated::default()
            });
        }
        let base = self.link_base(base);
        let resolved = followed_link(&link.path, base.as_deref())
            .map_err(|why| invalid(format!("{name}: {}", why.problem())))?;
        let read = self
            .read_board(&resolved, &options)
            .map_err(|e| invalid(format!("{name}: {e}")))?;
        let mut messages: Vec<String> = read
            .design
            .messages
            .iter()
            .map(|m| format!("{name}: {m}"))
            .collect();
        // The layers that could not be built (mitcad#3161), the lines
        // above saying why.
        let left_out: Vec<String> = read
            .design
            .layers_left_out
            .iter()
            .map(|k| (*k).to_owned())
            .collect();
        let mut trees = Vec::new();
        let mut updates = Vec::new();
        let mut taken = link.clone();
        taken.board = Some(options);
        self.read_linked_design(
            taken,
            LinkRead {
                component,
                source: Ok(read.design.state),
                resolved: &resolved,
                digest: read.digest,
                once: false,
            },
            &mut messages,
            &mut trees,
            &mut updates,
        )?;
        if trees.is_empty() {
            // The board could not be taken: the line above says why.
            return Err(invalid(messages.join("; ")));
        }
        let label = format!("Board Options of {name}");
        let more = self.apply(|state| {
            if let Some(l) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            {
                l.board = Some(options);
            }
            let more = super::link_tree::apply_tree_updates(state, trees)?;
            Ok((label, more))
        })?;
        messages.extend(more);
        let layers_left_out = if left_out.is_empty() {
            Vec::new()
        } else {
            vec![BoardLayersLeftOut {
                component,
                layers: left_out,
            }]
        };
        Ok(LinksUpdated {
            updated: vec![component],
            messages,
            layers_left_out,
            ..LinksUpdated::default()
        })
    }
}
