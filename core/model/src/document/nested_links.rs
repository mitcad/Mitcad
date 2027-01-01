// SPDX-License-Identifier: MIT
//! The files that a linked design links in turn (mitcad#8096, GitHub
//! mitcad/Mitcad#2105): whether a part linked inside a linked subassembly is
//! out of date in the design that links the subassembly.
//!
//! The subassembly's own file does not change when the part's does, so its
//! link's digest cannot tell. The component made here for each of its
//! components records the file that one is linked from there and the digest
//! of the design its bodies are from ([`LinkedComponent::nested`]), whatever
//! read the subassembly: an insert, Update Link, an opening, or Edit in
//! Place of the part, which takes the part's edit before the subassembly's
//! file has it.
//!
//! A link saved before the record takes it from its unchanged file when it
//! is next opened, with the names of its relationships
//! (`linked_feature_names.rs`). A subassembly that was itself saved before
//! the record does not say what its own linked designs link; those count as
//! not linked further until it is saved again.
//!
//! [`LinkedComponent::nested`]: crate::assembly::LinkedComponent::nested

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use super::board_link::digest_of_file;
use super::components::{digest, followed_link, followed_within, link_root};
use super::{DocState, Document};
use crate::assembly::{ExternalLink, NestedLink};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;

/// A component inside a linked design whose own file that design links, as
/// the `links` query reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedLinkState {
    /// The component here, inside the linked design.
    pub component: ComponentUid,
    pub name: String,
    /// The linked component of this design it is part of.
    pub linked_in: ComponentUid,
    /// The file it is linked from, there and in the project.
    pub file: PathBuf,
    /// The file is not the design its bodies here are from.
    pub changed: bool,
    /// The digest of the design they are from.
    pub digest: String,
}

/// `path`, relative to the folder of the design `link`, relative to that
/// link's own base.
fn beside(link: &str, path: &str) -> String {
    if Path::new(path).is_absolute() {
        return path.to_owned();
    }
    match link.rfind(['/', '\\']) {
        Some(end) => format!("{}{path}", &link[..=end]),
        None => path.to_owned(),
    }
}

/// The components of `design` whose bodies come from a file, with that file
/// from the design's folder: those it links and, as far as its links record
/// them, those inside them. Library parts and what is inside them are not
/// listed: they change with their library.
pub(super) fn nested_links(design: &DocState) -> BTreeMap<ComponentUid, NestedLink> {
    let mut found = BTreeMap::new();
    for c in &design.assembly.components {
        let Some(link) = c.link.as_ref().filter(|_| c.library.is_none()) else {
            continue;
        };
        if c.build.is_some() && design.options_part(c.uid).is_some() {
            continue; // as `Document::link_states`
        }
        found.insert(
            c.uid,
            NestedLink {
                path: link.path.clone(),
                digest: link.digest.clone(),
                board: link.board,
            },
        );
        for made in link.tree.iter().flat_map(|tree| &tree.components) {
            if let Some(Some(inner)) = &made.nested {
                let path = beside(&link.path, &inner.path);
                found.insert(
                    made.component,
                    NestedLink {
                        path,
                        ..inner.clone()
                    },
                );
            }
        }
    }
    found
}

impl DocState {
    /// Whether a linked design was read before its link recorded which of
    /// its components are linked from files: a link saved before
    /// mitcad#8096.
    pub(super) fn nested_links_wanted(&self, link: &ExternalLink) -> bool {
        link.board.is_none()
            && link
                .tree
                .as_ref()
                .is_some_and(|tree| tree.components.iter().any(|made| made.nested.is_none()))
    }

    /// The components made for those of `link`'s unchanged design `source`
    /// whose record is missing, each with the file it is linked from there.
    pub(super) fn unrecorded_nested_links(
        &self,
        link: &ExternalLink,
        source: &DocState,
    ) -> Vec<(ComponentUid, Option<NestedLink>)> {
        let files = nested_links(source);
        link.tree
            .iter()
            .flat_map(|tree| &tree.components)
            .filter(|made| made.nested.is_none())
            .map(|made| (made.component, files.get(&made.source).cloned()))
            .collect()
    }
}

impl<K: Kernel> Document<K> {
    /// The components inside linked designs (library parts left out) that
    /// those link from files of their own, in the order of the components,
    /// each with whether its file changed since its bodies here were read.
    /// One whose file is not followed, not there or not readable is left
    /// out. `base` as in [`Document::link_states`].
    pub fn nested_link_states(&self, base: Option<&Path>) -> Vec<NestedLinkState> {
        let base = self.link_base(base);
        let mut states = Vec::new();
        // Each file is read once for each digest it is compared with.
        let mut digests: HashMap<(PathBuf, String), Option<String>> = HashMap::new();
        for c in &self.state.assembly.components {
            let Some(link) = c.link.as_ref().filter(|_| c.library.is_none()) else {
                continue;
            };
            let nested: Vec<(ComponentUid, &NestedLink)> = link
                .tree
                .iter()
                .flat_map(|tree| &tree.components)
                .filter(|made| !made.gone)
                .filter_map(|made| Some((made.component, made.nested.as_ref()?.as_ref()?)))
                .collect();
            if nested.is_empty() {
                continue;
            }
            let Ok(design) = followed_link(&link.path, base.as_deref()) else {
                continue;
            };
            let Some(folder) = design.parent() else {
                continue;
            };
            let Some(root) = link_root(folder) else {
                continue;
            };
            for (component, record) in nested {
                let Ok(file) = followed_within(&record.path, folder, &root) else {
                    continue;
                };
                let now = digests
                    .entry((
                        file.clone(),
                        format!("{} {:?}", record.digest, record.board),
                    ))
                    .or_insert_with(|| {
                        digest_of_file(&file, &record.digest, record.board.as_ref()).ok()
                    });
                let Some(now) = now else {
                    continue;
                };
                states.push(NestedLinkState {
                    component,
                    name: self.state.assembly.name(component),
                    linked_in: c.uid,
                    file,
                    changed: *now != record.digest,
                    digest: record.digest.clone(),
                });
            }
        }
        states
    }

    /// Tells one state of the links from another without reading a file:
    /// what [`Document::link_states`] and [`Document::nested_link_states`]
    /// answer from `base` stays the same while this and the files do.
    pub fn links_revision(&self, base: Option<&Path>) -> String {
        let mut all = format!("{:?}", self.link_base(base));
        for c in &self.state.assembly.components {
            let Some(link) = c.link.as_ref().filter(|_| c.library.is_none()) else {
                continue;
            };
            all.push_str(&format!(
                "\n{} {:?} {:?} {} {:?}",
                c.uid, c.name, link.path, link.digest, link.board
            ));
            // What it took beyond its file (mitcad#8206).
            if let Some(through) = self.state.link_through(c.uid) {
                all.push_str(&format!(" {through:?}"));
            }
            for made in link.tree.iter().flat_map(|tree| &tree.components) {
                if let Some(Some(nested)) = &made.nested {
                    let name = self.state.assembly.name(made.component);
                    all.push_str(&format!(
                        "\n  {} {name:?} {} {nested:?}",
                        made.component, made.gone
                    ));
                }
            }
        }
        digest(&all)
    }
}

#[cfg(test)]
mod tests {
    use super::beside;

    /// A path inside a linked design goes on from that design's folder.
    #[test]
    fn a_nested_path_goes_on_from_the_linked_designs_folder() {
        assert_eq!(beside("sub.mitcad", "part.mitcad"), "part.mitcad");
        assert_eq!(
            beside("subs/sub.mitcad", "../parts/a.mitcad"),
            "subs/../parts/a.mitcad"
        );
        assert_eq!(beside("subs\\sub.mitcad", "a.mitcad"), "subs\\a.mitcad");
    }
}
