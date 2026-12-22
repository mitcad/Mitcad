// SPDX-License-Identifier: MIT
//! Drawing Only designs (mitcad#5815, `crate::policy`, "Drawing only"): a
//! design for schematics and other drawings that hold no model geometry of
//! their own, kept with the assembly it is for.
//!
//! - **Policy**: an owner whose policy is Drawing Only gains no sketch,
//!   feature (construction geometry and assembly features too) or
//!   component, on any route: a JSON command, a direct call, an import into
//!   the design. Only an importer replaying a file into a design of its own
//!   ([`Document::without_policy_checks`]) is not held. What it holds from
//!   before the policy was set stays, listed as violations.
//! - **Linked into an assembly**: Insert Component, linked, takes such a
//!   design although it has no bodies, sketches or construction geometry
//!   (an ordinary empty design is still refused): its linked component
//!   holds an empty base feature and the design's purchased items, and
//!   Update Link reads the design again as a design linked without bodies
//!   (`link_references.rs`). The component keeps the Drawing Only policy.
//! - **Bill of Materials**: such a component, with no bodies and nothing
//!   placed in it ([`Document::is_drawing_container`]), is no physical part:
//!   the list leaves it out and its BOM Structure is worked out as Phantom;
//!   its purchased items count once per placement.
//! - **Views of the assembly**: the design keeps no link to the assemblies
//!   that use it (no reverse dependency, no cycle). Its drawings show views
//!   of their drawings as linked drawing views marked `containing`, found
//!   by the file's path alone and read only
//!   ([`Document::designs_using`], [`Document::using_design_file`]).

use std::path::{Path, PathBuf};

use super::components::{file_label, followed_link, link_root, normalized, relative_path};
use super::{DocState, Document};
use crate::features::FeatureDef;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::policy::{self, Setting};

/// The most files the search for designs that use a design reads.
const MAX_SCANNED: usize = 4000;
/// The deepest folder below the project's root it looks into.
const MAX_DEPTH: usize = 12;

/// A design that links another (mitcad#5815): an assembly that places a
/// Drawing Only design, whose drawings that design's sheets may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsingDesign {
    /// Its file relative to the folder of the design it uses, with `/`
    /// between the names: what a linked view of it keeps.
    pub path: String,
    /// The file, absolute.
    pub file: PathBuf,
    /// The file's name (`frame.mitcad`).
    pub label: String,
    /// Its components that link the design.
    pub components: Vec<String>,
    /// Its drawings with their views, as the drawing book offers a linked
    /// design's (not cut sheets).
    pub drawings: Vec<super::SourceDrawing>,
}

/// Whether a design read to be linked is a Drawing Only one with nothing
/// else to link (mitcad#5815): its root Drawing Only, no component placed
/// in it and no feature that makes a body. It is linked as a design
/// without bodies, with nothing of its own to show.
pub(super) fn drawing_only_source(source: &DocState) -> bool {
    if !source.assembly.root_policy.drawing_only || super::link_tree::has_components(source) {
        return false;
    }
    let active = &source.features[..source.marker.min(source.features.len())];
    !active
        .iter()
        .filter(|f| !f.suppressed)
        .any(|f| match &f.def {
            FeatureDef::Base(base) => !base.bodies.is_empty(),
            def => def.info().creates_bodies(),
        })
}

/// Whether any owner of `state` is Drawing Only.
fn has_drawing_only(state: &DocState) -> bool {
    state.assembly.root_policy.drawing_only
        || state
            .assembly
            .components
            .iter()
            .any(|c| c.policy.drawing_only)
}

/// The designs below `root` (the project's root, or the folder of a design
/// in no project) other than `own` whose text names `name`, at most
/// [`MAX_SCANNED`] files read, hidden folders left out.
fn candidates(root: &Path, own: &Path, name: &str) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut open = vec![(root.to_path_buf(), 0usize)];
    let mut read = 0usize;
    while let Some((folder, depth)) = open.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for path in entries {
            let hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'));
            if hidden {
                continue;
            }
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    open.push((path, depth + 1));
                }
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("mitcad") {
                continue;
            }
            if normalized(&path) == own {
                continue;
            }
            if read >= MAX_SCANNED {
                return out;
            }
            read += 1;
            if let Ok(text) = std::fs::read_to_string(&path)
                && text.contains(name)
            {
                out.push((path, text));
            }
        }
    }
    out
}

impl<K: Kernel> Document<K> {
    /// Why `next` gives a Drawing Only owner model geometry (mitcad#5815): a
    /// sketch, a feature or a component it did not hold, refused in words;
    /// None when it adds none. [`Document::check_policy`] asks it on every
    /// route but an importer's replay, also while the design policy's own
    /// checks are off.
    pub(crate) fn drawing_only_refusal(&self, next: &DocState) -> Option<String> {
        if !has_drawing_only(next) {
            return None;
        }
        let policy_of = |c: ComponentUid| {
            if next.assembly.exists(c) {
                next.assembly.policy(c)
            } else {
                self.state.assembly.policy(c)
            }
        };
        let before = policy::violations(&self.state.assembly, &self.state.features, &policy_of);
        let after = policy::violations(&next.assembly, &next.features, &policy_of);
        policy::new_violations(&before, &after)
            .into_iter()
            .find(|v| {
                policy_of(v.owner).drawing_only
                    && matches!(
                        v.setting,
                        Setting::Sketches | Setting::Features | Setting::Components
                    )
            })
            .map(|v| next.refusal(&v))
    }

    /// Whether a component is a Drawing Only design's container
    /// (mitcad#5815): its policy Drawing Only, no bodies and nothing placed
    /// in it. The Bill of Materials lists no part for it, only its
    /// purchased items.
    pub fn is_drawing_container(&self, component: ComponentUid) -> bool {
        !component.is_root()
            && self.policy(component).drawing_only
            && self.component_bodies(component).is_empty()
            && self.state.assembly.children(component).next().is_none()
    }

    /// The designs that link the design file `own` (mitcad#5815): each
    /// design file of its project (or, outside a project, of its folder and
    /// the folders below it) with a linked component whose link is followed
    /// to `own`, read from its file as it is now, in the order of their
    /// paths. What a Drawing Only design's sheets may show views of.
    pub fn designs_using(&self, own: &Path) -> Vec<UsingDesign> {
        let Ok(own) = std::path::absolute(own).map(|p| normalized(&p)) else {
            return Vec::new();
        };
        let (Some(folder), Some(name)) = (own.parent(), own.file_name().and_then(|n| n.to_str()))
        else {
            return Vec::new();
        };
        let Some(root) = link_root(folder) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (file, text) in candidates(&root, &own, name) {
            let Ok((state, _)) = crate::file::load_state(&text) else {
                continue;
            };
            let base = file.parent();
            let components: Vec<String> = state
                .assembly
                .components
                .iter()
                .filter(|c| c.library.is_none())
                .filter(|c| {
                    c.link
                        .as_ref()
                        .and_then(|l| followed_link(&l.path, base).ok())
                        .is_some_and(|f| f == own)
                })
                .map(|c| c.name.clone())
                .collect();
            if components.is_empty() {
                continue;
            }
            let file = normalized(&file);
            let path =
                relative_path(&file, folder).unwrap_or_else(|| file.to_string_lossy().into_owned());
            out.push(UsingDesign {
                label: file_label(&path),
                path,
                file,
                components,
                drawings: super::drawing_book::offered(&state),
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    /// The file of a design that uses this one (mitcad#5815, a linked view
    /// marked `containing`): `path` followed from `base` (left out: the
    /// folder the design was read from) within its project, as a link is.
    /// In words why not: not followed or not there.
    pub fn using_design_file(&self, path: &str, base: Option<&Path>) -> Result<PathBuf, String> {
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let file = followed_link(path, base.as_deref())
            .map_err(|why| format!("{}: {}", file_label(path), why.problem()))?;
        if !file.is_file() {
            return Err(format!("{} is not there", file_label(path)));
        }
        Ok(file)
    }
}
