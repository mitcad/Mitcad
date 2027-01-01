// SPDX-License-Identifier: MIT
//! A component's BOM Structure and the Bill of Materials' structured and
//! parts-only views (mitcad#1985).
//!
//! **BOM Structure** (`Bill of Materials / BOM Structure`) says how a
//! component enters a Bill of Materials. It is worked out as a library's
//! values are, Purchased for a library part that is not cut to length,
//! Reference for a connector ordered mounted in its profile and Normal
//! otherwise, and never stored; a stored value of the same set and
//! key, the user's choice, overrides it.
//!
//! - **Normal**: listed, numbered and counted.
//! - **Purchased**: one line item: its children are listed in neither
//!   view.
//! - **Phantom**: never listed itself; its children move up to its level,
//!   their quantities multiplied by its own.
//! - **Reference**: listed without an item number, and left out of the
//!   quantities, the mass and the volume; its children are not listed.
//! - **Inseparable**: one item in the parts-only view (its children are
//!   not listed there); the structured view lists its children below it.
//!
//! The **structured view** lists the design's components as its assembly
//! nests them, each under its parent with how many times the parent holds
//! it and an item number that says where (`2.1`); the **parts-only view**
//! lists the parts the design is made of, each once with how many the
//! whole design needs, numbered 1, 2, …. Both give each row's mass and
//! volume of one (an assembly's with what it holds) and the totals.
//!
//! **Group identical parts** (mitcad#2215) combines rows of equal parts by
//! the same key as the list of every component ([`super::PartSignature`]:
//! measured geometry and material): in the parts-only view across the
//! whole design, in the structured view equal siblings under one parent
//! (an assembly row by what it holds, which is then listed once below
//! it). Equal library parts are combined so without it too
//! (mitcad#7319, `bom_parts.rs`); a changed one never joins the standard
//! part, whatever is measured (mitcad#8163). Rows of different BOM Structures
//! are never combined, so a Reference stays apart from what is counted; the
//! quantities add up and the items are numbered again in the grouped
//! order.
//!
//! A placement a Remove Component step ended is in no view and no quantity
//! (mitcad#8216). Where a step took a part out of one placement of an
//! assembly only, that placement is a row of its own, with what it holds.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::{BomNeed, Document, MaterialSource, PartSignature, PartsListRow};
use crate::assembly::Assembly;
use crate::build::{BuildItem, BuildRecord, BuildRole};
use crate::ended_placements::EndedBelow;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::properties::{BOM_SET, BOM_STRUCTURE_KEY, PropertyOwner, PropertyValue};

/// How a component enters a Bill of Materials.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BomStructure {
    #[default]
    Normal,
    Purchased,
    Phantom,
    Reference,
    Inseparable,
}

impl BomStructure {
    /// Every structure, in the order the property's choices list them.
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Purchased,
        Self::Phantom,
        Self::Reference,
        Self::Inseparable,
    ];

    /// As the property and the lists write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Purchased => "Purchased",
            Self::Phantom => "Phantom",
            Self::Reference => "Reference",
            Self::Inseparable => "Inseparable",
        }
    }

    /// A structure by its text, without regard to case.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.as_str().eq_ignore_ascii_case(text.trim()))
    }

    /// Its children are listed in neither view below it.
    pub(super) fn closed(self) -> bool {
        matches!(self, Self::Purchased | Self::Reference)
    }
}

/// Which of a Bill of Materials' views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomView {
    /// As the assembly nests the components, indented.
    Structured,
    /// The parts the design is made of, each once.
    Parts,
}

/// A row of a structured or parts-only view ([`Document::bom_view`]).
#[derive(Debug, Clone, PartialEq)]
pub struct BomViewRow {
    pub component: ComponentUid,
    /// A body of the root's own, a row of its own (its component the root).
    pub body: Option<BodyUid>,
    /// 1 right below the design; deeper in the structured view.
    pub level: usize,
    /// `2`, `2.1`; none for a Reference.
    pub item: Option<String>,
    /// How many: in its parent (structured), in the whole design (parts
    /// only); 0 for a Reference.
    pub quantity: usize,
    /// How many times it is placed there, a Reference's too.
    pub placed: usize,
    pub structure: BomStructure,
    /// The mass of one, kg (none while a body has no material), and its
    /// volume, mm³: its own bodies and those of what it holds, without
    /// References.
    pub mass: Option<f64>,
    pub volume: f64,
    /// The rows Group identical parts combined into this one (mitcad#2215),
    /// itself first: each its component and, for a body of the root's own,
    /// that body. Only itself when nothing was combined.
    pub members: Vec<(ComponentUid, Option<BodyUid>)>,
    /// The parts the row stands for, each with how many of it the whole
    /// design needs (mitcad#6166), whatever the view's `quantity` counts;
    /// none of a Reference. What a combined assembly holds is counted in
    /// the rows below the one it joined.
    pub needs: Vec<BomNeed>,
    /// What Remove Component steps took out of these placements of the
    /// component (mitcad#8216).
    pub ended: EndedBelow,
}

/// A view's rows with the whole design's mass (kg; none while a counted
/// body has no material) and volume (mm³), References left out.
#[derive(Debug, Clone, PartialEq)]
pub struct BomViewList {
    pub rows: Vec<BomViewRow>,
    pub mass: Option<f64>,
    pub volume: f64,
}

/// A row kept while equal parts are combined: the row, its key (and
/// whether it is an assembly's, with what it holds) and its parent's index.
type KeyedRow = (BomViewRow, Option<(PartSignature, bool)>, Option<usize>);

/// A component as one part, needed `quantity` times; nothing for none.
fn needs_of(component: ComponentUid, quantity: usize) -> Vec<BomNeed> {
    if quantity == 0 {
        return Vec::new();
    }
    vec![BomNeed {
        component,
        body: None,
        quantity,
    }]
}

/// The deepest assembly a view walks into.
const MAX_DEPTH: usize = 64;

impl<K: Kernel> Document<K> {
    /// What a component's BOM Structure is worked out as (mitcad#1985):
    /// Purchased for a library part that is not cut to length, Phantom for
    /// a Drawing Only design's container (mitcad#5815: no part of its own),
    /// Reference for a connector that comes mounted in its profile and is
    /// ordered with it (mitcad#7472), Normal otherwise.
    pub fn bom_structure_default(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> BomStructure {
        if self.is_drawing_container(component) {
            return BomStructure::Phantom;
        }
        if self.comes_mounted(component) {
            return BomStructure::Reference;
        }
        let (library, _, cut) = self.library_and_profile(component, row);
        if library && !cut {
            BomStructure::Purchased
        } else {
            BomStructure::Normal
        }
    }

    /// Whether the component is a connector, or a screw of one, that its
    /// supplier delivers mounted in the profile (mitcad#7472).
    fn comes_mounted(&self, component: ComponentUid) -> bool {
        let components = &self.assembly().components;
        let record = |c: ComponentUid| self.assembly().component(c)?.build.as_ref();
        let Some(own) = record(component) else {
            return false;
        };
        let mounted = |r: &BuildRecord| r.connection.as_ref().is_some_and(|c| c.mounted);
        mounted(own)
            || own.role == BuildRole::Fastener
                && components
                    .iter()
                    .filter_map(|c| c.build.as_ref())
                    .any(|r| mounted(r) && r.adds.contains(&BuildItem::Component(component)))
    }

    /// A component's BOM Structure: the user's stored choice, else what it
    /// is worked out as.
    pub fn bom_structure(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> BomStructure {
        self.state
            .properties
            .get(
                PropertyOwner::Component(component),
                BOM_SET,
                BOM_STRUCTURE_KEY,
            )
            .and_then(|p| match &p.value {
                PropertyValue::Text(text) => BomStructure::parse(text),
                _ => None,
            })
            .unwrap_or_else(|| self.bom_structure_default(component, row))
    }

    /// Every component's BOM Structure (the root's is Normal).
    pub fn bom_structures(&self) -> BTreeMap<ComponentUid, BomStructure> {
        let mut map: BTreeMap<ComponentUid, BomStructure> = self
            .assembly()
            .components
            .iter()
            .map(|c| (c.uid, self.bom_structure(c.uid, None)))
            .collect();
        map.insert(ComponentUid::ROOT, BomStructure::Normal);
        map
    }

    /// A Bill of Materials' structured or parts-only view (mitcad#1985;
    /// the module's documentation says how each structure acts).
    pub fn bom_view(&self, view: BomView) -> BomViewList {
        self.bom_view_grouped(view, false)
    }

    /// [`Self::bom_view`], with equal parts' rows combined when
    /// `group_identical` (mitcad#2215; the module's documentation says
    /// how).
    pub fn bom_view_grouped(&self, view: BomView, group_identical: bool) -> BomViewList {
        self.bom_view_below(ComponentUid::ROOT, view, group_identical, true)
    }

    /// The parts-only view's rows of what `top` holds (mitcad#7285, the
    /// parts of its assembly instructions): the whole design's for the
    /// root. Without the masses and volumes, which are not worked out.
    pub fn bom_parts_below(&self, top: ComponentUid) -> Vec<BomViewRow> {
        self.bom_view_below(top, BomView::Parts, false, false).rows
    }

    /// [`Self::bom_view_grouped`] of what `top` holds; its own bodies are
    /// rows of their own, as the root's are. Without `measured` no mass or
    /// volume is worked out.
    fn bom_view_below(
        &self,
        top: ComponentUid,
        view: BomView,
        group_identical: bool,
        measured: bool,
    ) -> BomViewList {
        let walk = Walk {
            assembly: self.live_assembly(),
            structures: self.bom_structures(),
            masses: std::cell::RefCell::new(BTreeMap::new()),
            doc: self,
        };
        let ended = EndedBelow::of(&walk.assembly, top);
        let mut rows = Vec::new();
        match view {
            BomView::Structured => walk.structured((top, &ended), 1, "", 1, 0, &mut rows),
            BomView::Parts => {
                let mut found: Vec<FoundPart> = Vec::new();
                walk.parts((top, &ended), 1, 0, &mut found);
                let mut number = 0;
                for (component, ended, placed, structure) in found {
                    let reference = structure == BomStructure::Reference;
                    let (mass, volume) = if measured {
                        walk.mass(component, &ended, 0)
                    } else {
                        (None, 0.0)
                    };
                    if !reference {
                        number += 1;
                    }
                    rows.push(BomViewRow {
                        component,
                        body: None,
                        level: 1,
                        item: (!reference).then(|| number.to_string()),
                        quantity: if reference { 0 } else { placed },
                        placed,
                        structure,
                        mass,
                        volume,
                        members: vec![(component, None)],
                        needs: needs_of(component, if reference { 0 } else { placed }),
                        ended,
                    });
                }
            }
        }
        // The root's own bodies: rows of their own after its components.
        let mut number = rows
            .iter()
            .filter(|r| r.level == 1 && r.item.is_some())
            .count();
        for body in self.own_bodies_sorted(top) {
            number += 1;
            let (mass, volume) = if measured {
                walk.body_mass(body)
            } else {
                (None, 0.0)
            };
            rows.push(BomViewRow {
                component: top,
                body: Some(body),
                level: 1,
                item: Some(number.to_string()),
                quantity: 1,
                placed: 1,
                structure: BomStructure::Normal,
                mass,
                volume,
                members: vec![(top, Some(body))],
                needs: vec![BomNeed {
                    component: top,
                    body: Some(body),
                    quantity: 1,
                }],
                ended: EndedBelow::default(),
            });
        }
        // Equal library parts count together, however they were inserted
        // (mitcad#7319), with modeled threads or without (mitcad#6716).
        let same = self.counted_components();
        if group_identical || !same.is_empty() {
            rows = self.grouped_view_rows(view, rows, group_identical, &same);
        }
        let (mass, volume) = if measured {
            walk.mass(top, &ended, 0)
        } else {
            (None, 0.0)
        };
        BomViewList { rows, mass, volume }
    }

    /// A view's rows with equal parts combined (mitcad#2215): a row joins
    /// an earlier one under the same parent (every row of the parts-only
    /// view is right below the design) of the same BOM Structure whose
    /// part matches it; the subtree below a row that joined another is
    /// that one's, not listed again. The items are numbered again. Not
    /// `identical`: only the components that count as another (`same`,
    /// [`Document::counted_as`]) join it.
    fn grouped_view_rows(
        &self,
        view: BomView,
        rows: Vec<BomViewRow>,
        identical: bool,
        same: &BTreeMap<ComponentUid, ComponentUid>,
    ) -> Vec<BomViewRow> {
        let counted = |row: &BomViewRow| same.get(&row.component).copied().unwrap_or(row.component);
        let mut out: Vec<KeyedRow> = Vec::new();
        // The kept rows' indices in `out` by level: the open parents.
        let mut open: Vec<usize> = Vec::new();
        // While a joined row's subtree is skipped: its level and the row it
        // joined.
        let mut skipping: Option<(usize, usize)> = None;
        for row in rows {
            if let Some((level, joined)) = skipping {
                if row.level > level {
                    // Its parts are needed all the same (mitcad#6166).
                    let at = self.equal_row_below(view, &row, &out, joined, same);
                    out[at].0.needs.extend(row.needs);
                    continue;
                }
                skipping = None;
            }
            open.truncate(row.level.saturating_sub(1));
            let parent = if row.level > 1 {
                open.last().copied()
            } else {
                None
            };
            let signature = if identical {
                let mut measured = row.clone();
                measured.component = counted(&row);
                self.view_row_signature(view, &measured)
            } else {
                None
            };
            // An assembly's row joins assemblies' only, a part's parts'.
            let found = out.iter().position(|(other, other_key, other_parent)| {
                let equal = || match (&signature, other_key) {
                    (Some((key, whole)), Some((k, w))) => {
                        w == whole
                            && k.matches(key)
                            && self.modified_alike(other.component, row.component)
                    }
                    _ => false,
                };
                let one = row.body.is_none()
                    && other.body.is_none()
                    && other.component != row.component
                    && counted(other) == counted(&row);
                // Two placements that hold different things are not equal
                // (mitcad#8216).
                *other_parent == parent
                    && other.structure == row.structure
                    && other.ended == row.ended
                    && (one || equal())
            });
            if let Some(at) = found {
                let group = &mut out[at].0;
                group.quantity += row.quantity;
                group.placed += row.placed;
                group.members.extend(row.members);
                group.needs.extend(row.needs);
                skipping = Some((row.level, at));
                continue;
            }
            open.push(out.len());
            out.push((row, signature, parent));
        }
        // Numbered again, as the views number them: 1, 2, … right below the
        // design, `2.1` below item 2; none for a Reference.
        let mut counters: Vec<usize> = Vec::new();
        let mut items: Vec<Option<String>> = Vec::new();
        let mut rows: Vec<BomViewRow> = out.into_iter().map(|(row, _, _)| row).collect();
        for row in &mut rows {
            let depth = row.level.saturating_sub(1);
            counters.truncate(depth + 1);
            counters.resize(depth + 1, 0);
            items.truncate(depth);
            if row.structure == BomStructure::Reference {
                row.item = None;
            } else {
                counters[depth] += 1;
                let number = counters[depth];
                row.item = Some(match items.last() {
                    Some(Some(parent)) => format!("{parent}.{number}"),
                    _ => number.to_string(),
                });
            }
            items.resize(depth, None);
            items.push(row.item.clone());
        }
        rows
    }

    /// Where the parts of `row` are counted (mitcad#6166), a row below an
    /// assembly that joined the kept row `joined`: the kept row below that
    /// one of the same component or one it counts as (`same`), else of an
    /// equal part; `joined` itself when there is none.
    fn equal_row_below(
        &self,
        view: BomView,
        row: &BomViewRow,
        kept: &[KeyedRow],
        joined: usize,
        same: &BTreeMap<ComponentUid, ComponentUid>,
    ) -> usize {
        let counted = |component| same.get(&component).copied().unwrap_or(component);
        let level = kept[joined].0.level;
        let below: Vec<(usize, &KeyedRow)> = kept
            .iter()
            .enumerate()
            .skip(joined + 1)
            .take_while(|(_, (other, _, _))| other.level > level)
            .filter(|(_, (other, _, _))| {
                other.level == row.level && other.structure == row.structure
            })
            .collect();
        let one = below.iter().find(|(_, (other, _, _))| {
            counted(other.component) == counted(row.component) && other.body == row.body
        });
        if let Some((at, _)) = one {
            return *at;
        }
        let Some((key, whole)) = self.view_row_signature(view, row) else {
            return joined;
        };
        below
            .iter()
            .find(|(_, (_, other_key, _))| {
                other_key
                    .as_ref()
                    .is_some_and(|(k, w)| *w == whole && k.matches(&key))
            })
            .map_or(joined, |(at, _)| *at)
    }

    /// The key Group identical parts compares a view's row by (mitcad#2215):
    /// a body's or a part's own bodies; an assembly row with what it holds
    /// in the structured view, and a Purchased, Inseparable or Reference
    /// one in the parts-only view (then `true`). None when not measured.
    fn view_row_signature(&self, view: BomView, row: &BomViewRow) -> Option<(PartSignature, bool)> {
        if let Some(body) = row.body {
            return self.part_signature(&[body]).map(|key| (key, false));
        }
        let holds = self.assembly().children(row.component).next().is_some();
        let whole = holds
            && (view == BomView::Structured
                || matches!(
                    row.structure,
                    BomStructure::Purchased | BomStructure::Inseparable | BomStructure::Reference
                ));
        let key = if whole {
            self.component_part_signature(row.component, row.component, &[])
        } else {
            self.part_signature(&self.own_bodies_sorted(row.component))
        };
        key.map(|key| (key, whole))
    }

    /// A component's bodies at the marker, in the order of their ids,
    /// without those that are only references (mitcad#7196).
    fn own_bodies_sorted(&self, component: ComponentUid) -> Vec<BodyUid> {
        let mut bodies: Vec<BodyUid> = self
            .physical_component_bodies(component)
            .into_iter()
            .filter(|body| self.body_shape(*body).is_some())
            .collect();
        bodies.sort();
        bodies
    }
}

/// A view's walk through the assembly: the structures, and each
/// component's mass and volume once (for each set of things taken out of
/// its placements, mitcad#8216).
struct Walk<'d, K: Kernel> {
    doc: &'d Document<K>,
    /// Without the placements ended at the marker.
    assembly: Cow<'d, Assembly>,
    structures: BTreeMap<ComponentUid, BomStructure>,
    #[allow(clippy::type_complexity)]
    masses: std::cell::RefCell<BTreeMap<(ComponentUid, EndedBelow), (Option<f64>, f64)>>,
}

/// A component below another with what is taken out of it there and how
/// many times it is placed so.
type HeldComponent = (ComponentUid, EndedBelow, usize);

/// A part of the parts-only view: [`HeldComponent`] in the whole design,
/// and its BOM Structure.
type FoundPart = (ComponentUid, EndedBelow, usize, BomStructure);

impl<K: Kernel> Walk<'_, K> {
    fn structure(&self, component: ComponentUid) -> BomStructure {
        self.structures.get(&component).copied().unwrap_or_default()
    }

    /// The components right below `parent` with how many times it holds
    /// each, in the order they were placed; a Phantom's children in its
    /// place, as many times more as it is placed. `ended` is what is taken
    /// out below `parent`; a component whose placements differ in that is
    /// given once for each.
    fn children(
        &self,
        (parent, ended): (ComponentUid, &EndedBelow),
        depth: usize,
    ) -> Vec<HeldComponent> {
        fn add(to: &mut Vec<HeldComponent>, component: ComponentUid, ended: EndedBelow, n: usize) {
            match to
                .iter_mut()
                .find(|(c, e, _)| *c == component && *e == ended)
            {
                Some((_, _, count)) => *count += n,
                None => to.push((component, ended, n)),
            }
        }
        let mut out: Vec<HeldComponent> = Vec::new();
        if depth > MAX_DEPTH {
            return out;
        }
        let mut own: Vec<HeldComponent> = Vec::new();
        for occurrence in self.assembly.children(parent) {
            let component = occurrence.component;
            if let Some(below) = ended.through(&self.assembly, occurrence.uid, component) {
                add(&mut own, component, below, 1);
            }
        }
        for (component, below, count) in own {
            if self.structure(component) == BomStructure::Phantom {
                for (child, ended, n) in self.children((component, &below), depth + 1) {
                    add(&mut out, child, ended, n * count);
                }
            } else {
                add(&mut out, component, below, count);
            }
        }
        out
    }

    /// The structured view's rows below `parent` (with what is taken out
    /// below it), numbered after `prefix`; the whole design holds it
    /// `times`.
    fn structured(
        &self,
        parent: (ComponentUid, &EndedBelow),
        level: usize,
        prefix: &str,
        times: usize,
        depth: usize,
        rows: &mut Vec<BomViewRow>,
    ) {
        let mut number = 0;
        for (component, ended, placed) in self.children(parent, depth) {
            let structure = self.structure(component);
            let reference = structure == BomStructure::Reference;
            let item = if reference {
                None
            } else {
                number += 1;
                Some(format!("{prefix}{number}"))
            };
            let (mass, volume) = self.mass(component, &ended, 0);
            rows.push(BomViewRow {
                component,
                body: None,
                level,
                item: item.clone(),
                quantity: if reference { 0 } else { placed },
                placed,
                structure,
                mass,
                volume,
                members: vec![(component, None)],
                needs: needs_of(component, if reference { 0 } else { placed * times }),
                ended: ended.clone(),
            });
            if let Some(item) = item
                && !structure.closed()
                && depth < MAX_DEPTH
            {
                let prefix = format!("{item}.");
                self.structured(
                    (component, &ended),
                    level + 1,
                    &prefix,
                    placed * times,
                    depth + 1,
                    rows,
                );
            }
        }
    }

    /// The parts-only view's components below `parent` (with what is taken
    /// out below it, placed `times`), each with how many the design needs,
    /// in the order first found.
    fn parts(
        &self,
        parent: (ComponentUid, &EndedBelow),
        times: usize,
        depth: usize,
        found: &mut Vec<FoundPart>,
    ) {
        fn add(
            found: &mut Vec<FoundPart>,
            (component, ended): (ComponentUid, &EndedBelow),
            count: usize,
            structure: BomStructure,
        ) {
            match found
                .iter_mut()
                .find(|(c, e, _, _)| *c == component && e == ended)
            {
                Some((_, _, n, _)) => *n += count,
                None => found.push((component, ended.clone(), count, structure)),
            }
        }
        for (component, ended, placed) in self.children(parent, depth) {
            let structure = self.structure(component);
            let count = placed * times;
            match structure {
                BomStructure::Reference | BomStructure::Purchased | BomStructure::Inseparable => {
                    add(found, (component, &ended), count, structure);
                    continue;
                }
                _ => {}
            }
            let has_children = self.doc.assembly().children(component).next().is_some();
            let has_bodies = !self.doc.own_bodies_sorted(component).is_empty();
            // A part: bodies of its own, or nothing below it.
            if structure != BomStructure::Phantom && (has_bodies || !has_children) {
                add(found, (component, &ended), count, structure);
            }
            if depth < MAX_DEPTH {
                self.parts((component, &ended), count, depth + 1, found);
            }
        }
    }

    /// The mass (kg; none while a body has no material) and volume (mm³) of
    /// one body.
    fn body_mass(&self, body: BodyUid) -> (Option<f64>, f64) {
        let Some(shape) = self.doc.body_shape(body) else {
            return (Some(0.0), 0.0);
        };
        let Ok(properties) = self.doc.kernel().mass_properties(shape) else {
            return (Some(0.0), 0.0);
        };
        let (material, source) = self.doc.body_material(body, None);
        let volume = properties.volume.abs();
        // A body's own mass override counts instead (mitcad#5822), also
        // without a material.
        if let Some(manual) = self
            .doc
            .mass_in_effect(&crate::document::MassTarget::Body(body))
        {
            return (Some(manual.mass), volume);
        }
        // No mass while a body has no material (mitcad#1817).
        let mass = (source != MaterialSource::Default).then_some(volume * material.density * 1e-6);
        (mass, volume)
    }

    /// The mass and volume of one of a component: its own bodies and those
    /// of what it holds, References and what is `ended` below it left out.
    fn mass(
        &self,
        component: ComponentUid,
        ended: &EndedBelow,
        depth: usize,
    ) -> (Option<f64>, f64) {
        let key = (component, ended.clone());
        if let Some(known) = self.masses.borrow().get(&key) {
            return *known;
        }
        let mut mass = Some(0.0);
        let mut volume = 0.0;
        // The overrides of a linked design's components that came in as
        // bodies of this one count once for theirs (mitcad#8185).
        let mut parts: BTreeSet<Vec<BodyUid>> = BTreeSet::new();
        for body in self.doc.own_bodies_sorted(component) {
            let (own, v) = self.body_mass(body);
            let m = match self.doc.linked_part_mass(body) {
                Some((part, bodies)) => Some(if parts.insert(bodies) { part } else { 0.0 }),
                None => own,
            };
            mass = mass.zip(m).map(|(a, b)| a + b);
            volume += v;
        }
        if depth < MAX_DEPTH {
            for occurrence in self.assembly.children(component) {
                let child = occurrence.component;
                if self.structure(child) == BomStructure::Reference {
                    continue;
                }
                let Some(below) = ended.through(&self.assembly, occurrence.uid, child) else {
                    continue;
                };
                let (m, v) = self.mass(child, &below, depth + 1);
                mass = mass.zip(m).map(|(a, b)| a + b);
                volume += v;
            }
        }
        // A component's definition with a mass override weighs that, for
        // all it holds (mitcad#5822); its volume stays the geometry's.
        if !component.is_root()
            && let Some(manual) = self
                .doc
                .mass_in_effect(&crate::document::MassTarget::Component(component))
        {
            mass = Some(manual.mass);
        }
        self.masses.borrow_mut().insert(key, (mass, volume));
        (mass, volume)
    }
}
