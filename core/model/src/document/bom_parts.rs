// SPDX-License-Identifier: MIT
//! Which components the bill of materials counts as one part (mitcad#6716,
//! mitcad#7319).
//!
//! Inserting a library part may make a component of its own although the
//! design has an equal one: a part that keeps its components and joints
//! does at every insert, as each has a joint to move, and one inserted in
//! other values, or with its threads modeled, is another component. What is
//! bought is the same part, so every list of parts has them in one row:
//! [`Document::counted_as`] names, for each such component, the one it
//! counts as.
//!
//! Two inserted library parts are equal when they are the same component of
//! one version of a library, started from the same row (or in the same
//! values), with one **designation**: the library names in it what makes
//! another article, so an option or a typed dimension that it does not name
//! (the position of a valve's handle) keeps them equal. A dimension that the
//! row itself sets is the article's: with another value there (a screw's head
//! height) a part is equal only to one changed alike (mitcad#8163,
//! `modified_parts.rs`). Parts stay apart when the user gave one its own part
//! number, supplier, description, BOM Structure or material, or when they are
//! cut to different lengths. Joints play no part.
//!
//! The components inside equal parts count as one another the same way, for
//! the lists that show them. BUILD's parts are rows of their own as before;
//! only their modeled threads are left out of the comparison.
//!
//! A project that numbers its parts gives equal parts one number
//! (mitcad#7323): [`Document::equal_library_parts`] finds them by the same
//! comparison without their part numbers, as one inserted later has none
//! yet.

use std::collections::{BTreeMap, BTreeSet};

use super::component_reuse::{ProductKey, part_value, same_bom_identity, same_value};
use super::properties::PART_NUMBER_KEY;
use super::{Document, PartsListRow, same_modification};
use crate::assembly::LinkTree;
use crate::build::SourceId;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::part_options::{self, PartValue};
use crate::properties::PropertyOwner;

/// The deepest assembly whose own values are compared.
const MAX_DEPTH: usize = 64;

/// The material of each body, and whether anything names it
/// ([`Document::body_materials_in`]).
type BodyMaterials = Vec<(String, bool)>;

/// Whether parts with different part numbers are still compared as equal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Numbers {
    /// A number of its own makes another part, as the lists count them.
    Compared,
    /// The numbers are left out: which parts one number is given to.
    LeftOut,
}

/// The library parts that a design has several equal components of, their
/// part numbers left out of the comparison (mitcad#7323,
/// [`Document::equal_library_parts`]).
#[derive(Debug, Clone, Default)]
pub struct EqualParts {
    /// The components of each part, in the parts list's order.
    parts: Vec<Vec<ComponentUid>>,
    /// Each component's place in `parts`.
    of: BTreeMap<ComponentUid, usize>,
}

/// One of the equal parts and the number it is listed with, empty for none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualPart {
    pub owner: PropertyOwner,
    pub part_number: String,
}

/// What of a library part is compared besides its article.
struct Compared<'a> {
    row: &'a PartsListRow,
    /// The library's row it is in, else the one it started from.
    start: Option<String>,
    /// The length a part cut to length is cut to.
    length: Option<PartValue>,
    /// What the user gave it ([`Document::own_values`]).
    own: Vec<String>,
    materials: Option<BodyMaterials>,
}

/// Whether two parts are the same component of one library version under one
/// designation, with the values of their row or changed alike.
fn same_article(a: &PartsListRow, b: &PartsListRow) -> bool {
    let (Some(x), Some(y)) = (&a.library, &b.library) else {
        return false;
    };
    a.designation == b.designation
        && same_modification(a.modified.as_ref(), b.modified.as_ref())
        && (&x.library, &x.url, &x.rev, &x.component) == (&y.library, &y.url, &y.rev, &y.component)
        && x.part.as_ref().map(|part| &part.id) == y.part.as_ref().map(|part| &part.id)
}

/// Whether two parts are of the same materials, given one per body: body by
/// body, or, when a dimension gives one more bodies, the same ones.
fn same_materials(a: &Option<BodyMaterials>, b: &Option<BodyMaterials>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if a.len() != b.len() => {
            a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
        }
        _ => a == b,
    }
}

fn same_length(a: &Option<PartValue>, b: &Option<PartValue>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_value(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl<K: Kernel> Document<K> {
    /// The components that the parts lists count as another component of the
    /// design, each with that one (the module's documentation says which):
    /// the first equal part whose threads are not modeled, else the first.
    /// `list` is [`Document::parts_list`].
    pub fn counted_as(&self, list: &[PartsListRow]) -> BTreeMap<ComponentUid, ComponentUid> {
        self.counted_with(list, Numbers::Compared)
    }

    /// The design's equal library parts, whatever their part numbers
    /// (mitcad#7323): those that [`Document::counted_as`] counts as one, and
    /// those that only a part number of their own keeps apart.
    pub fn equal_library_parts(&self) -> EqualParts {
        if !self.may_count_as_one() {
            return EqualParts::default();
        }
        let list = self.parts_list();
        let same = self.counted_with(&list, Numbers::LeftOut);
        let mut parts: BTreeMap<ComponentUid, Vec<ComponentUid>> = BTreeMap::new();
        for row in &list {
            let mut first = row.component;
            // At most one step for each entry.
            for _ in 0..same.len() {
                match same.get(&first) {
                    Some(next) => first = *next,
                    None => break,
                }
            }
            parts.entry(first).or_default().push(row.component);
        }
        let parts: Vec<Vec<ComponentUid>> =
            parts.into_values().filter(|part| part.len() > 1).collect();
        let of = parts
            .iter()
            .enumerate()
            .flat_map(|(at, part)| part.iter().map(move |component| (*component, at)))
            .collect();
        EqualParts { parts, of }
    }

    /// Every part equal to the one that `owners` show together in a row,
    /// theirs among them, with their part numbers. A body listed on its own
    /// is equal to the body in the same place of an equal component. None
    /// when there is no other, or when the owners are not equal parts.
    pub fn equal_parts_of(&self, equal: &EqualParts, owners: &[PropertyOwner]) -> Vec<EqualPart> {
        let Some(first) = owners.first() else {
            return Vec::new();
        };
        let all = self.equal_owners(equal, *first);
        if all.len() < 2 || !owners.iter().all(|owner| all.contains(owner)) {
            return Vec::new();
        }
        all.into_iter()
            .map(|owner| {
                let number = match owner {
                    PropertyOwner::Component(component) => self
                        .stored_text(component, PART_NUMBER_KEY)
                        .or_else(|| self.library_part_number(component)),
                    _ => self.owner_stored_text(owner, PART_NUMBER_KEY),
                };
                EqualPart {
                    owner,
                    part_number: number.unwrap_or_default(),
                }
            })
            .collect()
    }

    fn equal_owners(&self, equal: &EqualParts, owner: PropertyOwner) -> Vec<PropertyOwner> {
        let part = |component: ComponentUid| {
            equal
                .of
                .get(&component)
                .map_or(&[][..], |at| equal.parts[*at].as_slice())
        };
        match owner {
            PropertyOwner::Component(component) => part(component)
                .iter()
                .map(|component| PropertyOwner::Component(*component))
                .collect(),
            PropertyOwner::Body(body) => {
                let Some(component) = self.result.owners.get(&body).copied() else {
                    return Vec::new();
                };
                let bodies = self.component_bodies(component);
                let Some(at) = bodies.iter().position(|b| *b == body) else {
                    return Vec::new();
                };
                part(component)
                    .iter()
                    .filter_map(|other| {
                        let others = self.component_bodies(*other);
                        let twin = *others.get(at)?;
                        (others.len() == bodies.len() && self.body_listed_alone(twin))
                            .then_some(PropertyOwner::Body(twin))
                    })
                    .collect()
            }
            PropertyOwner::Occurrence(_) => Vec::new(),
        }
    }

    fn counted_with(
        &self,
        list: &[PartsListRow],
        numbers: Numbers,
    ) -> BTreeMap<ComponentUid, ComponentUid> {
        let modeled = |row: &PartsListRow| self.state.has_modeled_threads(row.component);
        let mut same: BTreeMap<ComponentUid, ComponentUid> = BTreeMap::new();
        let mut articles: BTreeMap<&str, Vec<&PartsListRow>> = BTreeMap::new();
        for row in list.iter().filter(|row| self.is_inserted_part(row)) {
            articles
                .entry(row.designation.as_str())
                .or_default()
                .push(row);
        }
        for rows in articles.into_values().filter(|rows| rows.len() > 1) {
            let mut groups: Vec<Vec<Compared<'_>>> = Vec::new();
            for row in rows {
                let part = self.compared(row, numbers);
                match groups.iter_mut().find(|g| self.is_equal_part(&g[0], &part)) {
                    Some(group) => group.push(part),
                    None => groups.push(vec![part]),
                }
            }
            for group in groups {
                let first = group
                    .iter()
                    .find(|part| !modeled(part.row))
                    .unwrap_or(&group[0])
                    .row
                    .component;
                same.extend(
                    group
                        .iter()
                        .map(|part| part.row.component)
                        .filter(|component| *component != first)
                        .map(|component| (component, first)),
                );
            }
        }
        // The others with Modeled Threads (mitcad#6716: BUILD's parts, and an
        // inserted one beside a copy of the library's design).
        for row in list.iter().filter(|row| modeled(row)) {
            if same.contains_key(&row.component) {
                continue;
            }
            let config = |row: &PartsListRow| row.library.as_ref().and_then(|l| l.config.clone());
            let other = list.iter().find(|other| {
                same_article(other, row)
                    && config(other) == config(row)
                    && !modeled(other)
                    && self.is_kept_alike(other.component, row.component, numbers)
            });
            if let Some(other) = other {
                same.insert(row.component, other.component);
            }
        }
        let direct = same.clone();
        for counted in same.values_mut() {
            while let Some(next) = direct.get(&*counted) {
                *counted = *next;
            }
        }
        // What equal parts hold.
        for (component, counted) in same.clone() {
            let (Some(tree), Some(other)) = (self.link_tree(component), self.link_tree(counted))
            else {
                continue;
            };
            for made in tree.components.iter().filter(|made| !made.gone) {
                let twin = other
                    .components
                    .iter()
                    .find(|twin| twin.source == made.source && !twin.gone);
                if let Some(twin) = twin
                    && !same.contains_key(&made.component)
                    && self.is_kept_alike(made.component, twin.component, numbers)
                {
                    same.insert(made.component, twin.component);
                }
            }
        }
        same
    }

    /// [`Document::counted_as`] of the design, without its parts list when
    /// no two of its components can count as one.
    pub(super) fn counted_components(&self) -> BTreeMap<ComponentUid, ComponentUid> {
        if !self.may_count_as_one() {
            return BTreeMap::new();
        }
        self.counted_as(&self.parts_list())
    }

    /// Whether two of the design's components can count as one at all.
    fn may_count_as_one(&self) -> bool {
        let components = &self.state.assembly.components;
        let library = components
            .iter()
            .filter(|c| c.library.is_some() && c.link.is_some())
            .count();
        let modeled = || {
            components
                .iter()
                .any(|c| self.state.has_modeled_threads(c.uid))
        };
        library >= 2 || modeled()
    }

    /// Whether a row is a library part inserted linked: a copy is the
    /// design's own to change, and BUILD places its parts itself.
    fn is_inserted_part(&self, row: &PartsListRow) -> bool {
        row.library.is_some()
            && self
                .state
                .assembly
                .component(row.component)
                .is_some_and(|c| c.library.is_some() && c.link.is_some() && c.build.is_none())
    }

    fn link_tree(&self, component: ComponentUid) -> Option<&LinkTree> {
        self.state
            .assembly
            .component(component)?
            .link
            .as_ref()?
            .tree
            .as_ref()
    }

    fn compared<'a>(&self, row: &'a PartsListRow, numbers: Numbers) -> Compared<'a> {
        let component = row.component;
        let matched = row.library.as_ref().and_then(|l| l.config.clone());
        let cut = self
            .state
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .and_then(|link| self.state.library_options_source(component, link))
            .and_then(|id| self.state.library_sources.get(id))
            .and_then(|source| part_options::length_parameter(source.build.as_ref()));
        // Its source is configured only for what needs it.
        let options = if matched.is_none() || cut.is_some() {
            self.component_options(component)
        } else {
            None
        };
        let configured = options.as_ref().and_then(|o| o.configured.as_ref());
        let length = cut.zip(configured).and_then(|(name, configured)| {
            let parameters = &configured.state.parameters;
            Some(part_value(parameters.get(parameters.find(&name)?)?))
        });
        let start = matched
            .or_else(|| options.as_ref()?.config.clone())
            .or_else(|| {
                let table = &configured?.state.configurations;
                table.default_row().map(|row| row.name.clone())
            });
        Compared {
            row,
            start,
            length,
            own: self.own_values(component, numbers, 0),
            materials: self.body_materials_in(component, component, &[]),
        }
    }

    fn is_equal_part(&self, a: &Compared<'_>, b: &Compared<'_>) -> bool {
        same_article(a.row, b.row)
            && a.own == b.own
            && same_length(&a.length, &b.length)
            && same_materials(&a.materials, &b.materials)
            && (a.start == b.start || self.has_same_values(a.row.component, b.row.component))
    }

    /// Whether two components with options have the same values, whatever
    /// row each started from.
    fn has_same_values(&self, a: ComponentUid, b: ComponentUid) -> bool {
        let values = |component| -> Option<(SourceId, BTreeMap<String, PartValue>)> {
            let options = self.component_options(component)?;
            let state = &options.configured.as_ref()?.state;
            let key = ProductKey::of(options.source, state, &options.parameters, &options.bound);
            Some((key.source, key.values))
        };
        values(a)
            .zip(values(b))
            .is_some_and(|(a, b)| same_bom_identity(&a, &b))
    }

    /// Whether the user gave two components the same values and materials.
    fn is_kept_alike(&self, a: ComponentUid, b: ComponentUid, numbers: Numbers) -> bool {
        self.own_values(a, numbers, 0) == self.own_values(b, numbers, 0)
            && same_materials(
                &self.body_materials_in(a, a, &[]),
                &self.body_materials_in(b, b, &[]),
            )
    }

    /// What keeps a component a row of its own: its BOM Structure and its
    /// own part number, supplier and description (never its library's), and
    /// those of what it holds where the lists show it.
    fn own_values(&self, component: ComponentUid, numbers: Numbers, depth: usize) -> Vec<String> {
        let structure = self.bom_structure(component, None);
        let mut own = vec![structure.as_str().to_owned()];
        own.extend(
            [PART_NUMBER_KEY, "Supplier", "Description"]
                .into_iter()
                .filter(|key| numbers == Numbers::Compared || *key != PART_NUMBER_KEY)
                .map(|key| self.own_text(component, key).unwrap_or_default()),
        );
        if !structure.closed() && depth < MAX_DEPTH {
            let mut inside: Vec<Vec<String>> = self
                .state
                .assembly
                .children(component)
                .map(|o| self.own_values(o.component, numbers, depth + 1))
                .collect();
            inside.sort();
            own.extend(inside.into_iter().flatten());
        }
        own
    }
}
