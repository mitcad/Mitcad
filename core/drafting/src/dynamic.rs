// SPDX-License-Identifier: MIT
//! Dynamic blocks read from a drawing (mitcad#4755): a block's parameters,
//! actions and grips, its visibility states, and the state a reference
//! shows, read only where the sample drawings of `mitcad_testfiles`
//! (`dwg/samples`, files of R2010: `$ACADVER` AC1024) show their layout
//! (`core/drafting/README.md`, "Dynamic blocks"). Nothing of the file's
//! own is rewritten: every object stays as the drawing has it, its own
//! data kept as stored, and a drawing with dynamic blocks goes round as
//! before. Only setting a reference's visibility state (`state.rs`) or
//! another of its values (`values.rs`, mitcad#5191) adds an anonymous
//! block and writes the value into the reference's record.
//!
//! What is read, and from where:
//!
//! - A block is dynamic when its block record's extension dictionary has
//!   an `ACAD_ENHANCEDBLOCK` entry naming an `ACAD_EVALUATION_GRAPH`
//!   object. The graph's nodes are the objects its handle stream owns
//!   (hard owner handles, in its order).
//! - A node's class (`BLOCKLINEARPARAMETER`, `BLOCKSTRETCHACTION`,
//!   `BLOCKXYGRIP`, …) says what it is ([`NodeKind`] by the class name's
//!   ending). Its strings are read; the first is its name (`Door Size`,
//!   `Stretch0`). Its handles that name the block's entities or the
//!   graph's other nodes are listed (what an action acts on).
//! - The parameters and actions whose layouts the samples show are
//!   decoded whole ([`layout`], mitcad#5191): their ids, points, value
//!   sets, connections and selections ([`DynamicBlock::parameters`],
//!   [`DynamicBlock::actions`]). The data of the other classes (grips,
//!   dependencies, kinds no sample holds) is not read and stays as stored
//!   ([`DynamicBlock::kept`] names those classes).
//! - A visibility parameter (`BLOCKVISIBILITYPARAMETER`): its strings are
//!   its name, label, description and its states' names; its data ends
//!   with the count of the entities it governs and of its states, then
//!   each state's count of entities and of nodes, and its handles are
//!   those entities, then each state's entities and nodes. Read in its
//!   whole layout ([`layout`]), else from that end alone.
//! - The block a reference shows is the dynamic block itself, or an
//!   anonymous block (`*U…`) whose extended data `AcDbBlockRepBTag`
//!   (1005) names the dynamic block. The visibility state a reference
//!   shows is in its extension dictionary's `AcDbBlockRepresentation`,
//!   `AppDataCache`, `ACAD_ENHANCEDBLOCKDATA` records: the record whose
//!   text (1) is one of the states' names. Its other values are in the
//!   records named by their parameters' ids ([`values`]).
//!
//! The objects are read from their stored bytes (`mitcad-dwg`'s
//! `{MITCAD_DWG` group) in drawings of R2004 and later, each version's
//! frame as [`versions`] reads it (mitcad#5230); a drawing of R2000 or
//! before, or a DXF file without the stored bytes (whose groups for these
//! objects no sample shows), gives its nodes by class only
//! ([`DynamicBlock::read`] false). Reading looks at the drawing's objects,
//! never at every entity: a query's work, not a view's.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitReader;
use serde::Serialize;

use crate::dxf::constraints::{entries, object_class};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::RawObject;
use crate::space::Drafting;
use crate::tables::BlockDef;

use layout::{Action, Decoded, Parameter, ParameterKind, VisibilityCounts};
use versions::{inline_name, kept, node_frame, strings_of, version_of};

/// The block record's extension dictionary entry naming its graph.
pub const ENHANCED_BLOCK: &str = "ACAD_ENHANCEDBLOCK";
/// The graph's class.
pub const GRAPH: &str = "ACAD_EVALUATION_GRAPH";
/// The visibility parameter's class.
pub const VISIBILITY: &str = "BLOCKVISIBILITYPARAMETER";
/// The block record's extended data with the dynamic block's name.
pub const TRUE_NAME: &str = "AcDbDynamicBlockTrueName";
/// The block record's extended data with the dynamic block's GUID.
pub const GUID: &str = "AcDbDynamicBlockGUID";
/// An anonymous block's extended data naming the dynamic block it shows.
pub const REPRESENTATION_TAG: &str = "AcDbBlockRepBTag";
/// The reference's extension dictionary entry with its representation.
pub const REPRESENTATION: &str = "AcDbBlockRepresentation";
/// The representation's entry with the reference's own values.
pub const APP_DATA_CACHE: &str = "AppDataCache";
/// The cache's entry with a record per node.
pub const ENHANCED_BLOCK_DATA: &str = "ACAD_ENHANCEDBLOCKDATA";

/// What a node of a dynamic block is, by its class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// `BLOCK…PARAMETER`: what a person changes (a length, a flip, the
    /// visibility state, a point).
    Parameter,
    /// `BLOCK…ACTION`: what a change does to the block's entities (stretch,
    /// move, scale, flip, array, rotate, look up).
    Action,
    /// `BLOCK…GRIP` and their location components: where a parameter is
    /// grabbed.
    Grip,
    /// Any other class (a proxy node, a dependency's body).
    Other,
}

impl NodeKind {
    /// A node's kind by its class's DXF name.
    pub fn of(class: &str) -> NodeKind {
        let c = class.trim().to_ascii_uppercase();
        if !c.starts_with("BLOCK") {
            NodeKind::Other
        } else if c.ends_with("PARAMETER") {
            NodeKind::Parameter
        } else if c.ends_with("ACTION") {
            NodeKind::Action
        } else if c.ends_with("GRIP") || c.ends_with("GRIPLOCATIONCOMPONENT") {
            NodeKind::Grip
        } else {
            NodeKind::Other
        }
    }
}

/// A node of a dynamic block's graph.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Node {
    pub handle: Handle,
    /// Its class's DXF name.
    pub class: String,
    pub kind: NodeKind,
    /// Its name (its first string); None when its strings were not read.
    pub name: Option<String>,
    /// Its strings in their order (a parameter's label and description
    /// among them).
    pub strings: Vec<String>,
    /// The block's entities it names, in its order.
    pub entities: Vec<Handle>,
    /// The graph's other nodes it names, in its order.
    pub nodes: Vec<Handle>,
}

/// A visibility state: the entities and nodes it shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VisibilityState {
    pub name: String,
    pub entities: Vec<Handle>,
    pub nodes: Vec<Handle>,
}

/// A block's visibility parameter.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Visibility {
    /// The parameter's node.
    pub node: Handle,
    pub name: String,
    pub label: String,
    pub description: String,
    /// The entities whose visibility it governs.
    pub entities: Vec<Handle>,
    pub states: Vec<VisibilityState>,
}

/// A dynamic block as read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DynamicBlock {
    /// The block (its block record's handle).
    pub block: Handle,
    /// Its name: the block's, or its `AcDbDynamicBlockTrueName`.
    pub name: String,
    /// Its `AcDbDynamicBlockGUID`, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guid: Option<String>,
    /// Its graph object.
    pub graph: Handle,
    /// Whether its nodes' strings and handles were read (their stored
    /// bytes); false: by class only.
    pub read: bool,
    pub nodes: Vec<Node>,
    /// Its visibility parameter, when it has one whose layout read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    /// Its parameters whose layout is decoded, in the graph's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    /// Its actions whose layout is decoded, in the graph's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// The classes whose own data is kept as stored, not decoded, with
    /// their counts.
    pub kept: BTreeMap<String, usize>,
}

impl DynamicBlock {
    /// Its nodes of one kind.
    pub fn of_kind(&self, kind: NodeKind) -> impl Iterator<Item = &Node> + '_ {
        self.nodes.iter().filter(move |n| n.kind == kind)
    }
}

/// What a block reference of a dynamic block shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DynamicReference {
    /// The reference.
    pub reference: Handle,
    /// The dynamic block.
    pub block: Handle,
    pub name: String,
    /// The anonymous block it shows the dynamic block as; None when it
    /// shows the dynamic block itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub representation: Option<Handle>,
    /// The visibility state it shows, when its records say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility_state: Option<String>,
    /// Its value of each decoded parameter with a value (mitcad#5191).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<ReferenceValue>,
}

// --- Dictionaries and owners --------------------------------------------------

/// A dictionary's entry by name (any case).
fn dictionary_entry(d: &Drafting, dictionary: Handle, name: &str) -> Option<Handle> {
    if dictionary.is_none() {
        return None;
    }
    let o = d.objects.get(dictionary)?;
    if !o.kind.trim().eq_ignore_ascii_case("DICTIONARY") {
        return None;
    }
    entries(&o.groups)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, h)| h)
}

/// An object's owner: its 330 outside the 102 groups.
fn owner_of(o: &RawObject) -> Option<Handle> {
    let mut inside = false;
    for g in &o.groups {
        match g.0 {
            102 => inside = g.1.trim().starts_with('{'),
            330 if !inside => return Handle::parse_hex(g.1.trim()),
            _ => {}
        }
    }
    None
}

/// The graph of a block, when it is dynamic.
pub fn graph_of(d: &Drafting, block: &BlockDef) -> Option<Handle> {
    let graph = dictionary_entry(d, block.attached.xdictionary, ENHANCED_BLOCK)?;
    let o = d.objects.get(graph)?;
    object_class(o, &d.tables.classes)
        .eq_ignore_ascii_case(GRAPH)
        .then_some(graph)
}

/// Whether a block is dynamic.
pub fn is_dynamic(d: &Drafting, block: &BlockDef) -> bool {
    graph_of(d, block).is_some()
}

/// The first value of an application's extended data with this code.
fn xdata_value<'a>(block: &'a BlockDef, app: &str, code: i32) -> Option<&'a str> {
    block
        .attached
        .xdata_of(app)?
        .groups
        .iter()
        .find(|g| g.0 == code)
        .map(|g| g.1.trim())
}

// --- Stored bytes -------------------------------------------------------------

/// Each handle once, in order.
fn push_once(list: &mut Vec<Handle>, h: Handle) {
    if !list.contains(&h) {
        list.push(h);
    }
}

/// The graph's nodes: the hard owner handles of its stored bytes, or, for
/// a graph without them, the objects it owns (by their owner groups).
fn graph_nodes(d: &Drafting, graph: &RawObject, v: Version) -> (Vec<Handle>, bool) {
    if let Some(k) = kept(graph)
        && let Some(f) = node_frame(&k, v)
    {
        let nodes = f
            .handles
            .iter()
            .filter(|(code, h)| *code == 3 && *h != 0)
            .map(|(_, h)| Handle(*h))
            .collect();
        return (nodes, true);
    }
    let nodes = d
        .objects
        .iter()
        .filter(|o| owner_of(o) == Some(graph.handle))
        .map(|o| o.handle)
        .collect();
    (nodes, false)
}

/// A node, its strings and handles read from its stored bytes when it has
/// them (before R2007 its name only: its texts are inline in its data).
fn node(
    d: &Drafting,
    handle: Handle,
    entities: &BTreeSet<Handle>,
    nodes: &BTreeSet<Handle>,
    v: Version,
) -> Option<Node> {
    let o = d.objects.get(handle)?;
    let class = object_class(o, &d.tables.classes).to_string();
    let mut out = Node {
        handle,
        kind: NodeKind::of(&class),
        class,
        name: None,
        strings: Vec::new(),
        entities: Vec::new(),
        nodes: Vec::new(),
    };
    if let Some(k) = kept(o)
        && let Some(f) = node_frame(&k, v)
    {
        if f.inline() {
            out.name = inline_name(&f);
        } else {
            out.strings = strings_of(&f);
            out.name = out.strings.first().cloned();
        }
        for (_, h) in &f.handles {
            let h = Handle(*h);
            if entities.contains(&h) {
                push_once(&mut out.entities, h);
            } else if nodes.contains(&h) && h != handle {
                push_once(&mut out.nodes, h);
            }
        }
    }
    Some(out)
}

/// The end of a visibility parameter's data from bit `at`: the count of
/// the entities it governs, the count of states (`states`), then each
/// state's counts of entities and nodes.
fn tail(r: &mut BitReader<'_>, states: usize) -> Option<(usize, Vec<(usize, usize)>)> {
    let total = usize::try_from(r.bl().ok()?).ok()?;
    let count = usize::try_from(r.bl().ok()?).ok()?;
    if count != states || total == 0 {
        return None;
    }
    let mut pairs = Vec::with_capacity(states);
    for _ in 0..states {
        let entities = usize::try_from(r.bl().ok()?).ok()?;
        let nodes = usize::try_from(r.bl().ok()?).ok()?;
        pairs.push((entities, nodes));
    }
    Some((total, pairs))
}

/// A visibility parameter read from its stored bytes: its data's end is
/// found where its counts read to the end of the data (within a byte's
/// padding) and add up to its handles; read only when exactly one place
/// does. From R2007 on (its strings in their stream).
fn visibility(o: &RawObject, v: Version) -> Option<Visibility> {
    let k = kept(o)?;
    let f = node_frame(&k, v)?;
    let strings = strings_of(&f);
    if strings.len() < 3 {
        return None;
    }
    let states = strings.len() - 3;
    let (start, end) = (f.data.position(), f.data.end());
    let bytes = f.data.data();
    let version = f.data.version;
    let mut found = None;
    for at in start..end {
        let mut r = BitReader::at(bytes, version, at, end);
        let Some((total, pairs)) = tail(&mut r, states) else {
            continue;
        };
        if end - r.position() >= 8 {
            continue;
        }
        let sum: usize = pairs.iter().map(|(a, b)| a + b).sum();
        if total + sum != f.handles.len() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some((total, pairs));
    }
    let (total, pairs) = found?;
    let handles: Vec<Handle> = f.handles.iter().map(|(_, h)| Handle(*h)).collect();
    let mut rest = handles[total..].iter().copied();
    let states = strings[3..]
        .iter()
        .zip(&pairs)
        .map(|(name, (entities, nodes))| VisibilityState {
            name: name.clone(),
            entities: rest.by_ref().take(*entities).collect(),
            nodes: rest.by_ref().take(*nodes).collect(),
        })
        .collect();
    Some(Visibility {
        node: o.handle,
        name: strings[0].clone(),
        label: strings[1].clone(),
        description: strings[2].clone(),
        entities: handles[..total].to_vec(),
        states,
    })
}

/// A visibility parameter read in its whole layout: its counts add up to
/// its handles.
fn visibility_of(
    o: &RawObject,
    p: &Parameter,
    counts: &VisibilityCounts,
    v: Version,
) -> Option<Visibility> {
    let k = kept(o)?;
    let f = node_frame(&k, v)?;
    let sum: usize = counts.states.iter().map(|(a, b)| a + b).sum();
    if counts.states.len() != p.states.len() || counts.total + sum != f.handles.len() {
        return None;
    }
    let handles: Vec<Handle> = f.handles.iter().map(|(_, h)| Handle(*h)).collect();
    let mut rest = handles[counts.total..].iter().copied();
    let states = p
        .states
        .iter()
        .zip(&counts.states)
        .map(|(name, (entities, nodes))| VisibilityState {
            name: name.clone(),
            entities: rest.by_ref().take(*entities).collect(),
            nodes: rest.by_ref().take(*nodes).collect(),
        })
        .collect();
    Some(Visibility {
        node: o.handle,
        name: p.name.clone(),
        label: p.label.clone(),
        description: p.description.clone(),
        entities: handles[..counts.total].to_vec(),
        states,
    })
}

// --- Blocks and references ------------------------------------------------------

/// A block read as a dynamic block; None when it is not one.
pub fn dynamic_block(d: &Drafting, block: Handle) -> Option<DynamicBlock> {
    let b = d.tables.blocks.get(block)?;
    let graph = graph_of(d, b)?;
    let g = d.objects.get(graph)?;
    // The frame its file named, written in another version than the one
    // it was read in (mitcad#5230), else the drawing's.
    let v = kept(g)
        .and_then(|k| k.version)
        .unwrap_or_else(|| version_of(d));
    let (handles, read) = graph_nodes(d, g, v);
    let entities: BTreeSet<Handle> = b.entities.iter().map(|e| e.handle).collect();
    let set: BTreeSet<Handle> = handles.iter().copied().collect();
    let mut nodes = Vec::with_capacity(handles.len());
    let mut kept: BTreeMap<String, usize> = BTreeMap::new();
    let mut visible = None;
    let mut parameters = Vec::new();
    let mut actions = Vec::new();
    for h in handles {
        let Some(n) = node(d, h, &entities, &set, v) else {
            continue;
        };
        let o = d.objects.get(h);
        let decoded = if read {
            o.and_then(|o| layout::decode(o, &n.class, v))
        } else {
            None
        };
        let is_visibility = n.class.eq_ignore_ascii_case(VISIBILITY);
        match decoded {
            Some(Decoded::Parameter(p, counts)) => {
                if p.kind == ParameterKind::Visibility && visible.is_none() {
                    visible = match (o, &counts) {
                        (Some(o), Some(c)) => visibility_of(o, &p, c, v),
                        _ => None,
                    };
                }
                parameters.push(p);
            }
            Some(Decoded::Action(a)) => actions.push(a),
            None => {
                if is_visibility && visible.is_none() {
                    visible = o.and_then(|o| visibility(o.as_ref(), v));
                }
                if !(is_visibility && visible.is_some()) {
                    *kept.entry(n.class.clone()).or_default() += 1;
                }
            }
        }
        nodes.push(n);
    }
    let name = xdata_value(b, TRUE_NAME, 1000)
        .filter(|n| !n.is_empty())
        .unwrap_or(b.name.as_str())
        .to_string();
    Some(DynamicBlock {
        block,
        name,
        guid: xdata_value(b, GUID, 1000).map(str::to_string),
        graph,
        read,
        nodes,
        visibility: visible,
        parameters,
        actions,
        kept,
    })
}

/// The drawing's dynamic blocks, in handle order.
pub fn dynamic_blocks(d: &Drafting) -> Vec<DynamicBlock> {
    d.tables
        .blocks
        .iter()
        .filter(|b| is_dynamic(d, b))
        .filter_map(|b| dynamic_block(d, b.handle))
        .collect()
}

/// The dynamic block a block is or shows: itself when dynamic, else the
/// one its `AcDbBlockRepBTag` names.
pub fn definition_of(d: &Drafting, block: Handle) -> Option<Handle> {
    let b = d.tables.blocks.get(block)?;
    if is_dynamic(d, b) {
        return Some(block);
    }
    let tagged = xdata_value(b, REPRESENTATION_TAG, 1005).and_then(Handle::parse_hex)?;
    let def = d.tables.blocks.get(tagged)?;
    is_dynamic(d, def).then_some(tagged)
}

/// The visibility state a reference's records name, of these states.
fn reference_state(d: &Drafting, e: &Entity, states: &[String]) -> Option<String> {
    let representation = dictionary_entry(d, e.common.attached.xdictionary, REPRESENTATION)?;
    let cache = dictionary_entry(d, representation, APP_DATA_CACHE)?;
    let data = dictionary_entry(d, cache, ENHANCED_BLOCK_DATA)?;
    let records = d.objects.get(data)?;
    for (_, h) in entries(&records.groups) {
        let Some(o) = d.objects.get(h) else {
            continue;
        };
        if !o.kind.trim().eq_ignore_ascii_case("XRECORD") {
            continue;
        }
        let named = o
            .groups
            .iter()
            .filter(|g| g.0 == 1)
            .find_map(|g| states.iter().find(|s| s.as_str() == g.1.trim()));
        if let Some(state) = named {
            return Some(state.clone());
        }
    }
    None
}

/// What a block reference of a dynamic block shows; None for another
/// entity.
pub fn reference(d: &Drafting, e: &Entity) -> Option<DynamicReference> {
    let EntityKind::Insert(insert) = &e.kind else {
        return None;
    };
    let block = definition_of(d, insert.block)?;
    let def = dynamic_block(d, block)?;
    let states: Vec<String> = def
        .visibility
        .iter()
        .flat_map(|v| v.states.iter().map(|s| s.name.clone()))
        .collect();
    let visibility_state = reference_state(d, e, &states).or_else(|| state::own_state(e, &states));
    let current = values::current_values(d, e, &def, visibility_state.as_deref());
    let values = values::reference_values(d, &def, &current);
    Some(DynamicReference {
        reference: e.handle,
        block,
        name: def.name,
        representation: (insert.block != block).then_some(insert.block),
        visibility_state,
        values,
    })
}

// A reference's visibility state set (mitcad#4755).
mod state;
pub use state::{STATE_APP, StateSet, set_visibility_state, visibility_states};

// The stored layouts of parameters and actions, and a reference's values
// set (mitcad#5191).
pub mod layout;
mod values;
// Each version's frame of the nodes (mitcad#5230).
mod versions;

/// The version of the frame a drawing's stored bytes are in, as they
/// were read (mitcad#5230): its `$ACADVER`'s, R2010 for a drawing made in
/// MitCad.
pub(crate) fn frame_version(d: &Drafting) -> mitcad_dwg::Version {
    version_of(d)
}
// A reference's own grips (mitcad#5230).
mod grips;
pub use grips::{DynamicGrip, GripShape, dynamic_grips, flipped_value, grip_choices, grip_value};
pub use values::{
    DynamicValue, ReferenceValue, VALUES_APP, ValueChange, flip_states, label_of, lookup_rows,
    parameter_named, set_dynamic_value,
};

#[cfg(test)]
mod constraint_tests;
#[cfg(test)]
mod grips_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod values_tests;
// A polygonal stretch frame and the XY scale types (mitcad#5326).
#[cfg(test)]
mod frame_scale_tests;
