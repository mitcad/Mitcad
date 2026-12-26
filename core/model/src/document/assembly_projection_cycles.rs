// SPDX-License-Identifier: MIT
//! Circular references of assembly projections through other designs
//! (mitcad#3557, a follow-up of mitcad#3496).
//!
//! A projection linked to an assembly makes the design depend on the
//! geometry it was projected from: a body of the assembly itself, of a
//! design the assembly links, or of a design linked inside one of those. A
//! design linked with its components comes in as components without links
//! of their own (`link_tree.rs`), so which design a body there belongs to
//! is read from the linked design's file, following the occurrences the
//! link tree made for the design's. The reference is circular when that
//! geometry is made from the design itself:
//!
//! - the body is the design's, another placement of it, directly in the
//!   assembly or inside another design it links;
//! - the body belongs to a design linked as one set of bodies (without its
//!   components) that links the design somewhere in it: which of its bodies
//!   come from where cannot be told, so it counts as made from it;
//! - the body's design follows assembly projections of its own (its own
//!   bodies depend on their sources), and one of their sources is, in the
//!   same sense, made from the design: A projects from B, whose geometry
//!   follows a projection of A.
//!
//! A design's own bodies are taken not to depend on the designs it links
//! (an assembly's plate is not made from the part placed on it), so the
//! plain case, a design projecting the holder's own geometry, is no cycle.
//!
//! The walk reads the definitions of the designs it meets from their files
//! (without their B-rep data), each once per check; a design that cannot be
//! read, or a link the design does not follow (outside its project, a
//! library part), brings in nothing more.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::DocState;
use super::components::{followed_link, normalized};
use crate::features::FeatureDef;
use crate::ids::OccurrenceUid;

/// How deep links inside linked designs are followed for a body: deeper
/// (or a design that links itself round) counts as the whole design.
const MAX_DEPTH: usize = 32;

/// The holder's side of a design edited in place (mitcad#3557), kept while
/// the mode lasts, for the check at Link to Assembly that the picked
/// geometry is not made from the design through other designs.
#[doc(hidden)]
pub struct HolderDesign {
    /// The holder's definition when the mode began.
    pub state: DocState,
    /// The holder's folder.
    pub base: Option<PathBuf>,
    /// The file of the design edited in place, as the holder follows its
    /// link.
    pub design: Option<PathBuf>,
}

impl HolderDesign {
    /// Whether the geometry of the body at `path` in the holder is made
    /// from the design edited in place.
    #[doc(hidden)]
    pub fn made_from_design(&self, path: &[OccurrenceUid]) -> bool {
        let Some(design) = self.design.as_deref() else {
            return false;
        };
        made_from(
            &mut Designs::default(),
            &self.state,
            self.base.as_deref(),
            path,
            design,
        )
    }
}

/// The designs a check has read, by their files (None: not readable).
#[derive(Default)]
#[doc(hidden)]
pub struct Designs {
    read: BTreeMap<PathBuf, Option<Arc<DocState>>>,
}

impl Designs {
    fn state(&mut self, file: &Path) -> Option<Arc<DocState>> {
        self.read
            .entry(file.to_path_buf())
            .or_insert_with(|| {
                let text = std::fs::read_to_string(file).ok()?;
                crate::file::load_state(&text)
                    .ok()
                    .map(|(state, _)| Arc::new(state))
            })
            .clone()
    }
}

/// What a body's geometry is made of.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Made {
    /// The bodies of a design's own components: of the design in that file,
    /// or (None) of the assembly the check starts in.
    Own(Option<PathBuf>),
    /// A whole linked design: its own bodies and the designs it links.
    Whole(PathBuf),
    /// Nothing that is followed (a library part, a link outside the
    /// project, a placement that is not there).
    Nothing,
}

/// Whether the geometry of the body at `path` in `holder` (an assembly in
/// memory whose folder is `base`) is made from the design in the file
/// `design` (see the module documentation).
#[doc(hidden)]
pub fn made_from(
    designs: &mut Designs,
    holder: &DocState,
    base: Option<&Path>,
    path: &[OccurrenceUid],
    design: &Path,
) -> bool {
    let mut walk = Walk {
        designs,
        design: normalized(design),
        seen: BTreeSet::new(),
    };
    let start = walk.owner(holder, base, None, path, 0);
    walk.reaches(holder, base, start)
}

struct Walk<'a> {
    designs: &'a mut Designs,
    design: PathBuf,
    seen: BTreeSet<Made>,
}

impl Walk<'_> {
    /// Whose geometry the body at `path` in `state` is: `file` is the
    /// design's file (None: the assembly in memory), `base` its folder.
    fn owner(
        &mut self,
        state: &DocState,
        base: Option<&Path>,
        file: Option<&Path>,
        path: &[OccurrenceUid],
        depth: usize,
    ) -> Made {
        let a = &state.assembly;
        for (i, o) in path.iter().enumerate() {
            let Some(def) = a.occurrence(*o).and_then(|o| a.component(o.component)) else {
                return Made::Nothing;
            };
            if def.library.is_some() {
                return Made::Nothing;
            }
            let Some(link) = &def.link else {
                continue;
            };
            let Ok(linked) = followed_link(&link.path, base) else {
                return Made::Nothing;
            };
            let whole = Made::Whole(linked.clone());
            // Linked as one set of bodies, or shown by its envelope: which
            // part of the design a body is cannot be told.
            let Some(tree) = link.tree.as_ref().filter(|_| link.envelope.is_none()) else {
                return whole;
            };
            if depth >= MAX_DEPTH {
                return whole;
            }
            // The rest of the path, as the linked design has it: below the
            // component the linked one stands for (mitcad#2429), the
            // occurrences the link tree made for the design's.
            let mut inner: Vec<OccurrenceUid> = tree.top.iter().map(|t| t.occurrence).collect();
            for o in &path[i + 1..] {
                match tree.occurrences.iter().find(|l| l.occurrence == *o) {
                    Some(l) => inner.push(l.source),
                    None => return whole,
                }
            }
            let Some(linked_state) = self.designs.state(&linked) else {
                return whole;
            };
            return self.owner(
                &linked_state,
                linked.parent(),
                Some(&linked),
                &inner,
                depth + 1,
            );
        }
        Made::Own(file.map(Path::to_path_buf))
    }

    /// Whether `start` is made from the design, through the designs it
    /// links and the sources of their assembly projections.
    fn reaches(&mut self, holder: &DocState, holder_base: Option<&Path>, start: Made) -> bool {
        let mut stack = vec![start];
        while let Some(made) = stack.pop() {
            if !self.seen.insert(made.clone()) {
                continue;
            }
            match made {
                Made::Nothing => {}
                Made::Whole(file) => {
                    if file == self.design {
                        return true;
                    }
                    stack.push(Made::Own(Some(file.clone())));
                    let Some(state) = self.designs.state(&file) else {
                        continue;
                    };
                    for c in &state.assembly.components {
                        if c.library.is_some() {
                            continue;
                        }
                        if let Some(link) = &c.link
                            && let Ok(linked) = followed_link(&link.path, file.parent())
                        {
                            stack.push(Made::Whole(linked));
                        }
                    }
                }
                Made::Own(file) => {
                    if file.as_deref() == Some(self.design.as_path()) {
                        return true;
                    }
                    let (sources, base) = match &file {
                        Some(f) => match self.designs.state(f) {
                            Some(state) => (
                                projection_sources(&state),
                                f.parent().map(Path::to_path_buf),
                            ),
                            None => continue,
                        },
                        None => (
                            projection_sources(holder),
                            holder_base.map(Path::to_path_buf),
                        ),
                    };
                    for (assembly, path) in sources {
                        let Ok(file) = followed_link(&assembly, base.as_deref()) else {
                            continue;
                        };
                        let Some(state) = self.designs.state(&file) else {
                            continue;
                        };
                        let owner = self.owner(&state, file.parent(), Some(&file), &path, 0);
                        stack.push(owner);
                    }
                }
            }
        }
        false
    }
}

/// Where a design's assembly projections come from: the assembly's path
/// as recorded and the source's placement in it.
fn projection_sources(state: &DocState) -> Vec<(String, Vec<OccurrenceUid>)> {
    state
        .features
        .iter()
        .filter_map(|entry| match &entry.def {
            FeatureDef::Sketch(def) => Some(&def.assembly_projections),
            _ => None,
        })
        .flatten()
        .map(|p| (p.assembly.clone(), p.occurrence.0.clone()))
        .collect()
}
