// SPDX-License-Identifier: MIT
//! The format's own constraint groups read as MitCad's constraints from
//! their stored bytes, and the groups kept as they are left out of a write
//! once the drawing changed what they hold (mitcad#5117).
//!
//! A `.dwg` drawing's constraint objects come as proxy objects that keep
//! their stored bytes (`mitcad-dwg`'s `{MITCAD_DWG` group: the object from
//! its type on, the size of its handle stream). Their layout was read from
//! files of R2010 (`$ACADVER` AC1024) and is in `core/drafting/README.md`
//! ("The format's constraint objects"); a drawing of another version keeps
//! them as they are.
//!
//! [`read`] turns a constraint group of a space into MitCad's constraints
//! when MitCad has a form for everything in it: its network holds only the
//! group and variables, its geometry is lines, arcs, circles and polylines'
//! segments of one space, its constraints are of the kinds below, and its
//! dimensional
//! constraints are dynamic (their dimensions on the format's layer of
//! dynamic constraints). The group's network with everything it owns, its
//! entry in its dictionary, the reactors naming them and the dimensions of
//! its dynamic constraints leave the drawing; MitCad's constraints take
//! their place (their names and expressions the variables'). Any other
//! group stays as it is and is counted.
//!
//! | The format's node | MitCad's constraint |
//! |---|---|
//! | `AcPointCoincidenceConstraint`, `AcPointCurveConstraint` | coincident |
//! | `AcColinearConstraint` | collinear |
//! | `AcConcentricConstraint` | concentric |
//! | `AcEqualLengthConstraint`, `AcEqualRadiusConstraint` | equal |
//! | `AcFixedConstraint` | fix |
//! | `AcParallelConstraint`, `AcPerpendicularConstraint` | parallel, perpendicular |
//! | `AcTangentConstraint` | tangent |
//! | `AcHorizontalConstraint`, `AcVerticalConstraint` | horizontal, vertical |
//! | `AcDistanceConstraint` along x or y | horizontal or vertical distance |
//! | `AcRadiusDiameterConstraint` | radius or diameter, by its dimension |
//!
//! The format's own constraints of a group (a point on its own curve, a
//! line's middle, a curve's center, two segments' ends at a polyline's
//! shared vertex: the implied flag set) are what MitCad's parts are, and
//! are not read.
//!
//! A node on a polyline's segment holds that segment (`segment N`), its
//! start and end points the segment's vertices (`vertex N`). The
//! dependency names the segment by its vertices' ids, which MitCad's
//! polylines do not keep, so the segment is the one whose geometry is the
//! node's line or arc; a polyline with two such segments, or a node on a
//! segment's middle or an arc segment's center (no part of MitCad's
//! polylines), keeps the group as it is.
//!
//! [`stale`] finds the groups kept as they are whose geometry the drawing
//! no longer has as the group stores it (an entity erased; a line, arc,
//! circle or polyline segment moved or resized; a block reference moved
//! or its block changed); the writer leaves out their networks with
//! everything they own and the dimensions of their dynamic constraints, so
//! that a file never carries constraints that no longer hold.

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_dwg::Version;
use mitcad_dwg::bits::BitReader;

use super::constraints::{GROUP, VARIABLE, object_class, plural, space_of};
use crate::constraint::build::{Built, bulge_center, has_part};
use crate::constraint::expression::{self, number_text};
use crate::constraint::{Constraint, Dimensional, Form, Kind, Part, Ref, measure, next_name};
use crate::entity::{DimKind, Entity, EntityKind, Insert, Polyline, Vertex};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::space::{Drafting, SpaceId};
use crate::transform::Placement;

/// The version whose layout of these objects is known (R2010).
pub const READ_VERSION: &str = "AC1024";
/// The layer the format puts its dynamic constraints' dimensions on.
pub const DYNAMIC_LAYER: &str = "*LayerNameForDynamicConstraint";
/// The DXF name of a network's class.
pub const NETWORK: &str = "ACDBASSOCNETWORK";

// The node classes of a constraint group, by their names in its strings.
const POINT: &str = "AcConstrainedImplicitPoint";
const LINE: &str = "AcConstrainedBoundedLine";
const DATUM: &str = "AcConstrainedDatumLine";
const CIRCLE: &str = "AcConstrainedCircle";
const ARC: &str = "AcConstrainedArc";
const RIGID_SET: &str = "AcConstrainedRigidSet";
const COINCIDENCE: &str = "AcPointCoincidenceConstraint";
const POINT_CURVE: &str = "AcPointCurveConstraint";
const MIDDLE: &str = "AcMidPointConstraint";
const CENTER: &str = "AcCenterPointConstraint";
const COLINEAR: &str = "AcColinearConstraint";
const CONCENTRIC: &str = "AcConcentricConstraint";
const EQUAL_LENGTH: &str = "AcEqualLengthConstraint";
const EQUAL_RADIUS: &str = "AcEqualRadiusConstraint";
const FIXED: &str = "AcFixedConstraint";
const PARALLEL: &str = "AcParallelConstraint";
const PERPENDICULAR: &str = "AcPerpendicularConstraint";
const TANGENT: &str = "AcTangentConstraint";
const HORIZONTAL: &str = "AcHorizontalConstraint";
const VERTICAL: &str = "AcVerticalConstraint";
const DISTANCE: &str = "AcDistanceConstraint";
const RADIUS_DIAMETER: &str = "AcRadiusDiameterConstraint";

/// The constraint classes whose node is the common part alone.
const PLAIN: [&str; 12] = [
    COINCIDENCE,
    POINT_CURVE,
    MIDDLE,
    CENTER,
    COLINEAR,
    CONCENTRIC,
    EQUAL_LENGTH,
    EQUAL_RADIUS,
    FIXED,
    PARALLEL,
    PERPENDICULAR,
    TANGENT,
];

/// The format's own constraints that hold a curve's implicit point on it.
const IMPLIED: [&str; 3] = [POINT_CURVE, MIDDLE, CENTER];

// --- The stored bytes ---------------------------------------------------------

/// An object's bytes as `mitcad-dwg` keeps them: from its type on, and the
/// size of its handle stream in bits.
pub(crate) struct Stored {
    bytes: Vec<u8>,
    handle_bits: usize,
}

/// Whether an object keeps its stored bytes.
fn has_stored(o: &RawObject) -> bool {
    o.groups
        .iter()
        .any(|g| g.0 == 102 && g.1.trim() == "{MITCAD_DWG")
}

/// An object's stored bytes: its `{MITCAD_DWG` group's 90 and 310s.
pub(crate) fn stored(o: &RawObject) -> Option<Stored> {
    let mut inside = false;
    let mut handle_bits = None;
    let mut hex = String::new();
    for g in &o.groups {
        let value = g.1.trim();
        if g.0 == 102 {
            if inside {
                break;
            }
            inside = value == "{MITCAD_DWG";
            continue;
        }
        if !inside {
            continue;
        }
        match g.0 {
            90 => handle_bits = value.parse::<usize>().ok(),
            310 => hex.push_str(value),
            _ => {}
        }
    }
    Some(Stored {
        bytes: from_hex(&hex)?,
        handle_bits: handle_bits?,
    })
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// An object's frame: its owner, its data after the common part (up to
/// its strings), its strings, and the handles after its owner, reactors
/// and extension dictionary.
pub(crate) struct Frame<'a> {
    pub(crate) owner: u64,
    pub(crate) data: BitReader<'a>,
    pub(crate) strings: Option<BitReader<'a>>,
    pub(crate) handles: Vec<(u8, u64)>,
}

/// Reads an object's frame (an object of R2010: its type, its handle, its
/// extended data, its reactors' count and the flag of no extension
/// dictionary; the string stream before the handles).
pub(crate) fn frame(s: &Stored) -> Option<Frame<'_>> {
    let v = Version::R2010;
    let end = s.bytes.len() * 8;
    let endbit = end.checked_sub(s.handle_bits)?;
    let mut data = BitReader::at(&s.bytes, v, 0, endbit);
    data.ot().ok()?;
    let own = data.handle(0).ok()?;
    if own.code != 0 {
        return None;
    }
    loop {
        let n = data.bs().ok()? as u16 as usize;
        if n == 0 {
            break;
        }
        data.handle(0).ok()?;
        data.bytes(n).ok()?;
    }
    let reactors = usize::try_from(data.bl().ok()?).ok()?;
    let no_xdictionary = data.bit().ok()?;
    let strings = data.string_stream(endbit).ok()?;
    match &strings {
        Some(st) => data.set_end(st.position()),
        None => data.set_end(endbit.checked_sub(1)?),
    }
    let mut r = BitReader::at(&s.bytes, v, endbit, end);
    let mut handles = Vec::new();
    while r.remaining() >= 8 {
        match r.handle(own.handle) {
            Ok(h) => handles.push((h.code, h.handle)),
            Err(_) => break,
        }
    }
    let common = 1 + reactors + usize::from(!no_xdictionary);
    if handles.len() < common {
        return None;
    }
    let owner = handles[0].1;
    let handles = handles.split_off(common);
    Some(Frame {
        owner,
        data,
        strings,
        handles,
    })
}

/// The first handle after an object's common ones: what a dependency
/// depends on, the variable of a value dependency.
fn first_handle(d: &Drafting, object: u64) -> Option<u64> {
    let o = d.objects.get(Handle(object))?;
    let s = stored(o)?;
    let f = frame(&s)?;
    f.handles.first().map(|h| h.1).filter(|h| *h != 0)
}

/// A variable's name and expression (the first two of its strings), by
/// the value dependency on it.
fn variable(d: &Drafting, value_dependency: u64) -> Option<(String, String)> {
    let h = first_handle(d, value_dependency)?;
    let o = d.objects.get(Handle(h))?;
    if !object_class(o, &d.tables.classes).eq_ignore_ascii_case(VARIABLE) {
        return None;
    }
    let s = stored(o)?;
    let mut strings = frame(&s)?.strings?;
    let name = strings.text16().ok()?;
    let expression = strings.text16().ok()?;
    Some((name, expression))
}

// --- A constraint group's nodes -------------------------------------------------

/// A geometry node.
#[derive(Clone, Debug, PartialEq)]
enum Geometry {
    /// An implicit point of a curve node: 0 its start, 1 its end, 2 its
    /// middle, 3 its center.
    Point { at: u8, curve: i32 },
    /// A line: its dependency on its entity and its ends.
    Line {
        dependency: u64,
        start: [f64; 2],
        end: [f64; 2],
    },
    /// The axis a horizontal or vertical constraint takes.
    Datum,
    Circle {
        dependency: u64,
        center: [f64; 2],
        radius: f64,
    },
    Arc {
        dependency: u64,
        center: [f64; 2],
        radius: f64,
        start: [f64; 2],
        end: [f64; 2],
    },
    /// A set of objects kept rigid: no MitCad form.
    RigidSet,
}

/// A constraint node.
#[derive(Clone, Debug, PartialEq)]
struct Relation {
    class: String,
    /// The format's own, implied by its geometry (not the user's).
    implied: bool,
    /// A dimensional one's dependencies on its variable and its dimension.
    dependencies: Option<(u64, u64)>,
    /// A distance's direction.
    direction: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Geometry(Geometry),
    Relation(Relation),
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    id: i32,
    /// The nodes it is connected with.
    links: Vec<i32>,
    what: What,
}

/// A constraint group as its bytes have it.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    network: u64,
    nodes: Vec<Node>,
}

fn xy(p: [f64; 3]) -> [f64; 2] {
    [p[0], p[1]]
}

/// Reads a constraint group's nodes; None when its bytes do not read to
/// their end with the layout known (a node of a class whose layout is not
/// known among them).
fn decode_group(s: &Stored) -> Option<Group> {
    let f = frame(s)?;
    let mut data = f.data.clone();
    let mut names = Vec::new();
    if let Some(mut st) = f.strings.clone() {
        while st.remaining() >= 18 {
            names.push(st.text16().ok()?);
        }
    }
    // Its version, then eight longs (status, indexes, numbers).
    if data.bs().ok()? != 1 {
        return None;
    }
    for _ in 0..8 {
        data.bl().ok()?;
    }
    // Seven bits whose meaning is not known, a long above every node's id
    // (the next id to give, it seems: 17 bits in all with a long of one
    // byte, 41 with one of four), then the number of nodes (one string
    // each).
    data.bits(7).ok()?;
    data.bl().ok()?;
    let count = i32::try_from(names.len()).ok()?;
    if data.bl().ok()? != count {
        return None;
    }
    // Its handles: its network, two none, its dependencies, then the
    // nodes' own.
    let rest = f.handles.get(3..)?;
    let dependencies = rest.iter().take_while(|h| h.0 == 3).count();
    let mut node_handles = rest[dependencies..].iter().map(|h| h.1);
    let mut nodes = Vec::with_capacity(names.len());
    for class in &names {
        let id = data.bl().ok()?;
        let n = usize::try_from(data.bl().ok()?).ok()?;
        if n > names.len() {
            return None;
        }
        let mut links = Vec::with_capacity(n);
        for _ in 0..n {
            links.push(data.bl().ok()?);
        }
        let what = if class.starts_with("AcConstrained") {
            // The id of the rigid set holding it, 0 for none.
            data.bl().ok()?;
            let dependency = node_handles.next()?;
            What::Geometry(match class.as_str() {
                POINT => {
                    let at = data.rc().ok()?;
                    data.bl().ok()?;
                    let curve = data.bl().ok()?;
                    Geometry::Point { at, curve }
                }
                LINE | DATUM => {
                    // A point on it and its direction.
                    data.bd3().ok()?;
                    data.bd3().ok()?;
                    if class == DATUM {
                        Geometry::Datum
                    } else {
                        data.bit().ok()?;
                        let start = xy(data.bd3().ok()?);
                        let end = xy(data.bd3().ok()?);
                        Geometry::Line {
                            dependency,
                            start,
                            end,
                        }
                    }
                }
                CIRCLE | ARC => {
                    let center = xy(data.bd3().ok()?);
                    // Its normal and reference axis, its radius, the
                    // parameters of its whole turn.
                    data.bd3().ok()?;
                    data.bd3().ok()?;
                    let radius = data.bd().ok()?;
                    data.bd().ok()?;
                    data.bd().ok()?;
                    if class == ARC {
                        let start = xy(data.bd3().ok()?);
                        let end = xy(data.bd3().ok()?);
                        Geometry::Arc {
                            dependency,
                            center,
                            radius,
                            start,
                            end,
                        }
                    } else {
                        Geometry::Circle {
                            dependency,
                            center,
                            radius,
                        }
                    }
                }
                RIGID_SET => {
                    // A flag, its matrix, its members.
                    data.bit().ok()?;
                    for _ in 0..16 {
                        data.bd().ok()?;
                    }
                    let m = usize::try_from(data.bl().ok()?).ok()?;
                    if m > names.len() {
                        return None;
                    }
                    for _ in 0..m {
                        data.bl().ok()?;
                    }
                    Geometry::RigidSet
                }
                _ => return None,
            })
        } else {
            data.bl().ok()?;
            let implied = data.bit().ok()?;
            let mut relation = Relation {
                class: class.clone(),
                implied,
                dependencies: None,
                direction: None,
            };
            match class.as_str() {
                HORIZONTAL | VERTICAL => {
                    // Its datum line's node.
                    data.bl().ok()?;
                }
                DISTANCE | RADIUS_DIAMETER => {
                    let value = node_handles.next()?;
                    let dimension = node_handles.next()?;
                    data.rc().ok()?;
                    relation.dependencies = Some((value, dimension));
                    if class == DISTANCE {
                        relation.direction = Some(data.bd3().ok()?);
                    }
                }
                c if PLAIN.contains(&c) => {}
                _ => return None,
            }
            What::Relation(relation)
        };
        nodes.push(Node { id, links, what });
    }
    if data.remaining() != 0 || node_handles.any(|h| h != 0) {
        return None;
    }
    Some(Group {
        network: f.owner,
        nodes,
    })
}

// --- Reading -----------------------------------------------------------------

/// What [`read`] made of the file's constraint groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeRead {
    /// Groups read as MitCad's constraints.
    pub read: usize,
    /// The constraints they gave.
    pub constraints: usize,
    /// Groups kept as they are: they hold what MitCad's constraints do
    /// not (a block's objects, a rigid set, a polyline segment's middle or
    /// center, a segment not known by its geometry, a kind without a form,
    /// an annotational dimension).
    pub kept: usize,
    /// Groups kept as they are: their bytes do not read with the layout
    /// known.
    pub unread: usize,
    /// Expressions replaced by their values: they use the file's
    /// parameters, or a form MitCad's expressions do not read, or do not
    /// give what the geometry measures.
    pub values: usize,
    /// The file's parameters left out with the groups' networks: variables
    /// no dimensional constraint read names.
    pub parameters: usize,
}

impl NativeRead {
    /// Whether no group was looked at: the file is not of the version
    /// whose layout is known, or keeps no group's bytes.
    pub fn is_empty(&self) -> bool {
        self.read == 0 && self.kept == 0 && self.unread == 0
    }

    /// The import's notes, in words.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.read > 0 {
            out.push(format!(
                "{} of the file read as {}",
                plural(self.read, "constraint group", "constraint groups"),
                plural(self.constraints, "constraint", "constraints")
            ));
        }
        if self.values > 0 {
            out.push(format!(
                "{} of the file's constraints replaced by the value it gives: it uses a \
                 parameter of the file or a form MitCad does not read",
                plural(self.values, "expression", "expressions")
            ));
        }
        if self.parameters > 0 {
            out.push(format!(
                "{} of the file left out: a drawing keeps its constraints' names only",
                plural(self.parameters, "parameter", "parameters")
            ));
        }
        if self.kept > 0 {
            out.push(format!(
                "{} of the file kept as they are and written back unchanged: they hold \
                 objects or kinds MitCad's constraints do not take",
                plural(self.kept, "constraint group", "constraint groups")
            ));
        }
        if self.unread > 0 {
            out.push(format!(
                "{} of the file kept as they are and written back unchanged: they are not \
                 read as constraints, as their layout in the file is not known",
                plural(self.unread, "constraint group", "constraint groups")
            ));
        }
        out
    }
}

/// Why a group stays as it is.
enum Why {
    /// Its bytes do not read with the layout known.
    Layout,
    /// It holds what MitCad's constraints do not take.
    Takes,
}

/// A constraint to make.
struct Pending {
    kind: Kind,
    refs: Vec<Ref>,
    /// A dimensional one's value as the geometry measures it.
    value: f64,
    /// A dimensional one's name and expression in the file.
    named: Option<(String, String)>,
}

/// A group MitCad reads.
struct Converted {
    space: SpaceId,
    network: Handle,
    constraints: Vec<Pending>,
    /// Its dynamic constraints' dimensions.
    dimensions: Vec<Handle>,
}

/// What each object of the stored ones owns (their frames' owners).
fn owned_map(d: &Drafting) -> HashMap<Handle, Vec<Handle>> {
    let mut owned: HashMap<Handle, Vec<Handle>> = HashMap::new();
    for o in d.objects.iter() {
        if !has_stored(o) {
            continue;
        }
        if let Some(f) = stored(o).as_ref().and_then(frame) {
            owned.entry(Handle(f.owner)).or_default().push(o.handle);
        }
    }
    owned
}

/// An object with everything it owns, and so on down.
fn with_owned(top: Handle, owned: &HashMap<Handle, Vec<Handle>>) -> Vec<Handle> {
    let mut out: Vec<Handle> = Vec::new();
    let mut seen: HashSet<Handle> = HashSet::new();
    let mut todo = vec![top];
    while let Some(h) = todo.pop() {
        if !seen.insert(h) {
            continue;
        }
        out.push(h);
        if let Some(below) = owned.get(&h) {
            todo.extend(below.iter().copied());
        }
    }
    out
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()))
}

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn along(d: [f64; 3], axis: [f64; 3]) -> bool {
    d.iter().zip(axis).all(|(a, b)| (a - b).abs() <= 1e-9)
}

/// A group as MitCad's constraints, or why it stays as it is.
fn convert(
    d: &Drafting,
    o: &RawObject,
    owned: &HashMap<Handle, Vec<Handle>>,
) -> Result<Converted, Why> {
    let s = stored(o).ok_or(Why::Layout)?;
    let group = decode_group(&s).ok_or(Why::Layout)?;
    let classes = &d.tables.classes;
    // Its network holds it and variables only.
    let network = Handle(group.network);
    if d.objects
        .get(network)
        .is_none_or(|n| !object_class(n, classes).eq_ignore_ascii_case(NETWORK))
    {
        return Err(Why::Takes);
    }
    let mut groups = 0;
    for h in owned.get(&network).map(Vec::as_slice).unwrap_or(&[]) {
        let Some(x) = d.objects.get(*h) else {
            continue;
        };
        let class = object_class(x, classes);
        if class.eq_ignore_ascii_case(GROUP) {
            groups += 1;
        } else if !class.eq_ignore_ascii_case(VARIABLE) {
            return Err(Why::Takes);
        }
    }
    if groups != 1 {
        return Err(Why::Takes);
    }
    // Its curves' entities, of one space.
    let by_id: HashMap<i32, &Node> = group.nodes.iter().map(|n| (n.id, n)).collect();
    let mut space: Option<SpaceId> = None;
    // Each curve node's entity, and the segment it is of a polyline.
    let mut entity_of: HashMap<i32, (Handle, Option<SegmentAt>)> = HashMap::new();
    for n in &group.nodes {
        let What::Geometry(g) = &n.what else {
            continue;
        };
        let dependency = match g {
            Geometry::Line { dependency, .. }
            | Geometry::Circle { dependency, .. }
            | Geometry::Arc { dependency, .. } => *dependency,
            Geometry::Point { .. } | Geometry::Datum => continue,
            Geometry::RigidSet => return Err(Why::Takes),
        };
        let entity = Handle(first_handle(d, dependency).ok_or(Why::Takes)?);
        let here = space_of(d, entity).ok_or(Why::Takes)?;
        if space.as_ref().is_some_and(|s| *s != here) {
            return Err(Why::Takes);
        }
        let e = d
            .space(&here)
            .and_then(|st| st.get(entity))
            .ok_or(Why::Takes)?;
        let segment = match (g, &e.kind) {
            (Geometry::Line { .. }, EntityKind::Line(_))
            | (Geometry::Circle { .. }, EntityKind::Circle(_))
            | (Geometry::Arc { .. }, EntityKind::Arc(_)) => {
                // The entity is where the node has it, so that its points
                // are the node's (a start is a start).
                if changed(g, &e.kind) {
                    return Err(Why::Takes);
                }
                None
            }
            // A polyline's segment, by its geometry: the dependency names
            // it by its vertices' ids, which MitCad's polylines do not
            // keep. Exactly one segment is the node's line or arc.
            (Geometry::Line { .. } | Geometry::Arc { .. }, EntityKind::Polyline(p)) => {
                match segments_of(g, p, &Placement::IDENTITY).as_slice() {
                    [one] => Some(*one),
                    _ => return Err(Why::Takes),
                }
            }
            _ => return Err(Why::Takes),
        };
        space = Some(here);
        entity_of.insert(n.id, (entity, segment));
    }
    let space = space.ok_or(Why::Takes)?;
    let store = d.space(&space).ok_or(Why::Takes)?;
    // The number of vertices of a polyline.
    let vertex_count = |h: Handle| match store.get(h).map(|e| &e.kind) {
        Some(EntityKind::Polyline(p)) => p.vertices.len(),
        _ => 0,
    };
    let ref_of = |id: i32| -> Option<Ref> {
        match &by_id.get(&id)?.what {
            What::Geometry(Geometry::Point { at, curve }) => {
                let (entity, segment) = *entity_of.get(curve)?;
                let part = match (segment, at) {
                    (None, 0) => Part::Start,
                    (None, 1) => Part::End,
                    (None, 2) => Part::Middle,
                    (None, 3) => Part::Center,
                    // A segment's ends are the polyline's vertices; its
                    // middle and an arc segment's center are no part of
                    // MitCad's polylines.
                    (Some(s), 0 | 1) => {
                        let next = (s.index + 1) % vertex_count(entity).max(1);
                        let first = (*at == 0) != s.reversed;
                        Part::Vertex(u32::try_from(if first { s.index } else { next }).ok()?)
                    }
                    _ => return None,
                };
                Some(Ref::new(entity, part))
            }
            What::Geometry(
                Geometry::Line { .. } | Geometry::Circle { .. } | Geometry::Arc { .. },
            ) => {
                let (entity, segment) = *entity_of.get(&id)?;
                Some(match segment {
                    None => Ref::whole(entity),
                    Some(s) => Ref::new(entity, Part::Segment(u32::try_from(s.index).ok()?)),
                })
            }
            _ => None,
        }
    };
    let mut out = Converted {
        space: space.clone(),
        network,
        constraints: Vec::new(),
        dimensions: Vec::new(),
    };
    for n in &group.nodes {
        let What::Relation(r) = &n.what else {
            continue;
        };
        let class = r.class.as_str();
        if r.implied {
            if IMPLIED.contains(&class) {
                continue;
            }
            // Two segments' ends at a polyline's shared vertex: one vertex
            // of MitCad's polyline.
            let shared = class == COINCIDENCE && {
                let held: Option<Vec<Ref>> = n.links.iter().map(|id| ref_of(*id)).collect();
                held.is_some_and(|held| {
                    held.len() >= 2
                        && matches!(held[0].part, Part::Vertex(_))
                        && held.iter().all(|x| *x == held[0])
                })
            };
            if shared {
                continue;
            }
            return Err(Why::Takes);
        }
        let refs: Vec<Ref> = n
            .links
            .iter()
            .filter(|id| {
                !matches!(
                    by_id.get(*id).map(|x| &x.what),
                    Some(What::Geometry(Geometry::Datum))
                )
            })
            .map(|id| ref_of(*id))
            .collect::<Option<_>>()
            .ok_or(Why::Takes)?;
        let mut kind = match class {
            COINCIDENCE | POINT_CURVE => Kind::Coincident,
            COLINEAR => Kind::Collinear,
            CONCENTRIC => Kind::Concentric,
            EQUAL_LENGTH | EQUAL_RADIUS => Kind::Equal,
            FIXED => Kind::Fix,
            PARALLEL => Kind::Parallel,
            PERPENDICULAR => Kind::Perpendicular,
            TANGENT => Kind::Tangent,
            HORIZONTAL => Kind::Horizontal,
            VERTICAL => Kind::Vertical,
            DISTANCE => match r.direction {
                Some(x) if along(x, [1.0, 0.0, 0.0]) => Kind::HorizontalDistance,
                Some(x) if along(x, [0.0, 1.0, 0.0]) => Kind::VerticalDistance,
                _ => return Err(Why::Takes),
            },
            // Radius or diameter by its dimension, below.
            RADIUS_DIAMETER => Kind::Diameter,
            _ => return Err(Why::Takes),
        };
        let mut named = None;
        if let Some((value_dependency, dimension_dependency)) = r.dependencies {
            let (name, text) = variable(d, value_dependency).ok_or(Why::Takes)?;
            let dimension = Handle(first_handle(d, dimension_dependency).ok_or(Why::Takes)?);
            let e = store.get(dimension).ok_or(Why::Takes)?;
            let EntityKind::Dimension(dim) = &e.kind else {
                return Err(Why::Takes);
            };
            let dynamic = d
                .tables
                .layers
                .get(e.common.layer)
                .is_some_and(|l| l.name.eq_ignore_ascii_case(DYNAMIC_LAYER));
            if !dynamic {
                return Err(Why::Takes);
            }
            if class == RADIUS_DIAMETER {
                kind = match dim.kind {
                    DimKind::Diameter => Kind::Diameter,
                    DimKind::Radius => Kind::Radius,
                    _ => return Err(Why::Takes),
                };
            }
            out.dimensions.push(dimension);
            named = Some((name, text));
        }
        let (least, most) = kind.arity();
        if refs.len() < least
            || refs.len() > most
            || refs.iter().any(|x| {
                store
                    .get(x.entity)
                    .is_none_or(|e| !has_part(&e.kind, x.part))
            })
        {
            return Err(Why::Takes);
        }
        let value = if kind.is_dimensional() {
            let value = measure(d, &space, kind, &refs).map_err(|_| Why::Takes)?;
            let positive = matches!(kind, Kind::Radius | Kind::Diameter);
            if !value.is_finite() || value < 0.0 || (positive && value <= 0.0) {
                return Err(Why::Takes);
            }
            value
        } else {
            0.0
        };
        out.constraints.push(Pending {
            kind,
            refs,
            value,
            named,
        });
    }
    // MitCad's solver takes them all on this geometry.
    let entities: Vec<(Handle, EntityKind)> = entity_of
        .values()
        .map(|(h, _)| *h)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|h| store.get(h).map(|e| (h, e.kind.clone())))
        .collect();
    let trial: Vec<Constraint> = out
        .constraints
        .iter()
        .map(|p| Constraint {
            handle: Handle::NONE,
            paper: None,
            kind: p.kind,
            refs: p.refs.clone(),
            dimensional: p.kind.is_dimensional().then(|| Dimensional {
                name: String::new(),
                expression: String::new(),
                value: p.value,
                form: Form::Dynamic,
                text_at: None,
                style: None,
            }),
        })
        .collect();
    let refs: Vec<&Constraint> = trial.iter().collect();
    Built::new(&entities, &refs).map_err(|_| Why::Takes)?;
    Ok(out)
}

/// Takes a dictionary's entry of an object out (its 350 or 360 and the 3
/// before it).
fn drop_entry(o: &mut RawObject, target: Handle) {
    let mut kept: Vec<RawGroup> = Vec::with_capacity(o.groups.len());
    for x in std::mem::take(&mut o.groups) {
        if matches!(x.0, 350 | 360) && Handle::parse_hex(&x.1) == Some(target) {
            if kept.last().is_some_and(|p| p.0 == 3) {
                kept.pop();
            }
            continue;
        }
        kept.push(x);
    }
    o.groups = kept;
}

/// Puts a read group's constraints in the drawing and takes its network
/// with everything it owns out. The dimensional constraints made, with
/// their expressions in the file.
fn apply(
    d: &mut Drafting,
    c: Converted,
    owned: &HashMap<Handle, Vec<Handle>>,
    names: &mut HashSet<String>,
    out: &mut NativeRead,
) -> Vec<(Handle, String)> {
    let gone = with_owned(c.network, owned);
    let variables = gone
        .iter()
        .filter(|h| {
            d.objects
                .get(**h)
                .is_some_and(|o| object_class(o, &d.tables.classes).eq_ignore_ascii_case(VARIABLE))
        })
        .count();
    let dictionary = d
        .objects
        .get(c.network)
        .and_then(|o| stored(o))
        .as_ref()
        .and_then(frame)
        .map(|f| Handle(f.owner));
    d.objects.remove_many(&gone);
    if let Some(dictionary) = dictionary {
        d.objects.modify(dictionary, |o| drop_entry(o, c.network));
    }
    let gone: HashSet<Handle> = gone.into_iter().collect();
    if let Some(store) = d.space_mut(&c.space) {
        store.remove_many(&c.dimensions);
        let named: Vec<Handle> = store
            .iter()
            .filter(|e| e.common.attached.reactors.iter().any(|r| gone.contains(r)))
            .map(|e| e.handle)
            .collect();
        store.modify_many(&named, |e| {
            e.common.attached.reactors.retain(|r| !gone.contains(r));
        });
    }
    let paper = match &c.space {
        SpaceId::Model => None,
        SpaceId::Paper(key) => Some(key.clone()),
    };
    let mut made = Vec::new();
    for p in c.constraints {
        let handle = d.next_handle();
        let dimensional = match p.named.filter(|_| p.kind.is_dimensional()) {
            Some((file_name, text)) => {
                let name = if mitcad_expr::is_valid_name(&file_name) && !names.contains(&file_name)
                {
                    file_name
                } else {
                    next_name(d, p.kind.name_prefix())
                };
                names.insert(name.clone());
                made.push((handle, text));
                Some(Dimensional {
                    name,
                    expression: number_text(p.value, p.kind.is_angle()),
                    value: p.value,
                    form: Form::Dynamic,
                    text_at: None,
                    style: None,
                })
            }
            None => None,
        };
        let constraint = Constraint {
            handle,
            paper: paper.clone(),
            kind: p.kind,
            refs: p.refs,
            dimensional,
        };
        let entities = constraint.entities();
        if let Some(store) = d.space_mut(&c.space) {
            store.modify_many(&entities, |e| {
                if !e.constrained_by.contains(&handle) {
                    e.constrained_by.push(handle);
                }
            });
        }
        d.constraints.push(constraint);
        out.constraints += 1;
    }
    out.read += 1;
    out.parameters += variables.saturating_sub(made.len());
    made
}

/// The file's expressions of the dimensional constraints made, where
/// MitCad's expressions read them and they give what the geometry
/// measures; the others keep their values. How many kept their values.
fn expressions(d: &mut Drafting, made: &[(Handle, String)]) -> usize {
    let mut replaced = 0;
    let mut set: Vec<(Handle, String)> = Vec::new();
    for (h, text) in made {
        let Some(c) = d.constraints.get(*h) else {
            continue;
        };
        let Some(dim) = &c.dimensional else {
            continue;
        };
        let text = text.trim();
        let fits = !text.is_empty()
            && expression::evaluate(d, text, c.kind.is_angle(), &(), Some(dim.name.as_str()))
                .is_ok_and(|v| near(v, dim.value));
        if fits {
            set.push((*h, text.to_owned()));
        } else {
            replaced += 1;
        }
    }
    for (h, text) in set {
        d.constraints.modify(h, |c| {
            if let Some(dim) = c.dimensional.as_mut() {
                dim.expression = text;
            }
        });
    }
    replaced
}

/// Reads the file's constraint groups of a drawing of `version` (its
/// `$ACADVER`) as MitCad's constraints where MitCad has a form for all
/// they hold (see the module). Nothing for another version.
pub(crate) fn read(d: &mut Drafting, version: Option<&str>) -> NativeRead {
    let mut out = NativeRead::default();
    if version.is_none_or(|v| !v.trim().eq_ignore_ascii_case(READ_VERSION)) {
        return out;
    }
    let groups: Vec<Handle> = d
        .objects
        .iter()
        .filter(|o| has_stored(o) && object_class(o, &d.tables.classes).eq_ignore_ascii_case(GROUP))
        .map(|o| o.handle)
        .collect();
    if groups.is_empty() {
        return out;
    }
    // The constraints' handles come after every handle of the drawing.
    d.reserve_handles();
    let owned = owned_map(d);
    let mut converted = Vec::new();
    for h in groups {
        let Some(o) = d.objects.get(h) else {
            continue;
        };
        match convert(d, o, &owned) {
            Ok(c) => converted.push(c),
            Err(Why::Layout) => out.unread += 1,
            Err(Why::Takes) => out.kept += 1,
        }
    }
    let mut names: HashSet<String> = d
        .constraints
        .iter()
        .filter_map(|c| c.name().map(str::to_owned))
        .collect();
    let mut made = Vec::new();
    for c in converted {
        made.extend(apply(d, c, &owned, &mut names, &mut out));
    }
    out.values = expressions(d, &made);
    out
}

// --- Groups the drawing changed -------------------------------------------------

/// The file's groups kept as they are that no longer hold: their networks,
/// how many groups, and the dimensions of their dynamic constraints, which
/// leave the file with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stale {
    pub networks: Vec<Handle>,
    pub groups: usize,
    pub dimensions: Vec<Handle>,
}

/// The most copies of an array reference compared with a group's nodes.
const MOST_COPIES: u64 = 10_000;

/// An entity of the drawing by handle, in any space or block.
fn find_entity(d: &Drafting, h: Handle) -> Option<&Entity> {
    std::iter::once(&d.model)
        .chain(d.papers.values())
        .chain(d.tables.blocks.iter().map(|b| &b.entities))
        .find_map(|store| store.get(h))
        .map(|e| &**e)
}

fn arc_point(center: [f64; 2], radius: f64, angle: f64) -> [f64; 2] {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn is_straight(v: &Vertex) -> bool {
    v.bulge.abs() <= 1e-12
}

/// A polyline's segments as pairs of vertices, a closed one's closing
/// segment too.
fn segments(p: &Polyline) -> impl Iterator<Item = (&Vertex, &Vertex)> {
    let n = p.vertices.len();
    let count = match n {
        0 | 1 => 0,
        _ if p.closed => n,
        _ => n - 1,
    };
    (0..count).map(move |i| {
        let next = (i + 1) % n;
        (&p.vertices[i], &p.vertices[next])
    })
}

/// Whether an entity, placed by `place` (a block reference's map of its
/// block's coordinates, or none), is the geometry a node stores: a line
/// from its start to its end; a circle of its center and radius; an arc of
/// its center and radius from its start counter-clockwise to its end; a
/// polyline with a segment that is such a line or arc. A dependency names
/// a polyline's segment by its two vertices' ids, which MitCad's polylines
/// do not keep: any segment counts, a closed one's closing one too.
fn has_geometry(g: &Geometry, kind: &EntityKind, place: &Placement) -> bool {
    let conformal = place.conformal();
    let scale = conformal.map_or(1.0, |c| c.scale);
    let mirrored = conformal.is_some_and(|c| c.mirrored);
    match (g, kind) {
        (Geometry::Line { start, end, .. }, EntityKind::Line(l)) => {
            near2(*start, place.apply(l.start)) && near2(*end, place.apply(l.end))
        }
        (Geometry::Circle { center, radius, .. }, EntityKind::Circle(c)) => {
            conformal.is_some()
                && near2(*center, place.apply(c.center))
                && near(*radius, c.radius * scale)
        }
        (
            Geometry::Arc {
                center,
                radius,
                start,
                end,
                ..
            },
            EntityKind::Arc(a),
        ) => {
            let s = place.apply(arc_point(a.center, a.radius, a.start_angle));
            let e = place.apply(arc_point(a.center, a.radius, a.end_angle));
            // A mirroring map turns it clockwise: its ends the other way.
            let (s, e) = if mirrored { (e, s) } else { (s, e) };
            conformal.is_some()
                && near2(*center, place.apply(a.center))
                && near(*radius, a.radius * scale)
                && near2(*start, s)
                && near2(*end, e)
        }
        (Geometry::Line { .. } | Geometry::Arc { .. }, EntityKind::Polyline(p)) => {
            !segments_of(g, p, place).is_empty()
        }
        _ => false,
    }
}

/// A polyline's segment that is a node's line or arc: its index (from
/// vertex `index` to the next, a closed polyline's last one back to vertex
/// 0) and whether the node's start is the segment's end (a clockwise arc
/// segment, or one a mirroring map turned).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SegmentAt {
    index: usize,
    reversed: bool,
}

/// The segments of a polyline, placed by `place`, that are the line or arc
/// a node stores (see [`has_geometry`]).
fn segments_of(g: &Geometry, p: &Polyline, place: &Placement) -> Vec<SegmentAt> {
    let conformal = place.conformal();
    let mirrored = conformal.is_some_and(|c| c.mirrored);
    segments(p)
        .enumerate()
        .filter_map(|(index, (v, w))| match g {
            Geometry::Line { start, end, .. } => (is_straight(v)
                && near2(*start, place.apply(v.at))
                && near2(*end, place.apply(w.at)))
            .then_some(SegmentAt {
                index,
                reversed: false,
            }),
            Geometry::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                if conformal.is_none() || is_straight(v) {
                    return None;
                }
                let (a, b) = (place.apply(v.at), place.apply(w.at));
                let c = place.apply(bulge_center(v.at, w.at, v.bulge));
                // Counter-clockwise from its start: a clockwise segment's
                // ends, or a mirrored one's, the other way.
                let reversed = (v.bulge < 0.0) != mirrored;
                let (a, b) = if reversed { (b, a) } else { (a, b) };
                (near2(*center, c)
                    && near(*radius, (a[0] - c[0]).hypot(a[1] - c[1]))
                    && near2(*start, a)
                    && near2(*end, b))
                .then_some(SegmentAt { index, reversed })
            }
            _ => None,
        })
        .collect()
}

/// Whether a line, arc, circle or polyline is no longer the geometry a
/// node stores: moved, resized or of another kind. An entity of another
/// kind is not compared.
fn changed(g: &Geometry, kind: &EntityKind) -> bool {
    matches!(
        kind,
        EntityKind::Line(_) | EntityKind::Circle(_) | EntityKind::Arc(_) | EntityKind::Polyline(_)
    ) && !has_geometry(g, kind, &Placement::IDENTITY)
}

/// Whether a block reference still has the geometry a node stores: an
/// entity of its block placed by it (by any copy of an array). A reference
/// MitCad cannot compare does: its block missing, holding references of its
/// own or no line, arc, circle or polyline, or an array of very many
/// copies.
fn insert_has(d: &Drafting, g: &Geometry, insert: &Insert) -> bool {
    let Some(block) = d.tables.blocks.get(insert.block) else {
        return true;
    };
    let mut comparable = false;
    for e in block.entities.iter() {
        match e.kind {
            EntityKind::Insert(_) => return true,
            EntityKind::Line(_)
            | EntityKind::Circle(_)
            | EntityKind::Arc(_)
            | EntityKind::Polyline(_) => comparable = true,
            _ => {}
        }
    }
    if !comparable {
        return true;
    }
    let (columns, rows) = (insert.columns.max(1), insert.rows.max(1));
    if u64::from(columns) * u64::from(rows) > MOST_COPIES {
        return true;
    }
    (0..columns).any(|col| {
        (0..rows).any(|row| {
            let place = Placement::of_insert(insert, block.base, col, row);
            block
                .entities
                .iter()
                .any(|e| has_geometry(g, &e.kind, &place))
        })
    })
}

/// The dimensions of a group's dynamic dimensional constraints (on the
/// format's layer of dynamic constraints): not the drawing's own, they go
/// with the group.
fn dynamic_dimensions(d: &Drafting, group: &Group) -> Vec<Handle> {
    group
        .nodes
        .iter()
        .filter_map(|n| {
            let What::Relation(r) = &n.what else {
                return None;
            };
            let (_, dimension_dependency) = r.dependencies?;
            let h = Handle(first_handle(d, dimension_dependency)?);
            let e = find_entity(d, h)?;
            let EntityKind::Dimension(_) = &e.kind else {
                return None;
            };
            let layer = d.tables.layers.get(e.common.layer)?;
            layer.name.eq_ignore_ascii_case(DYNAMIC_LAYER).then_some(h)
        })
        .collect()
}

/// Whether a group no longer holds: an entity it depends on is gone or
/// changed (a line, arc, circle or polyline, or the block a reference
/// places).
fn is_stale(d: &Drafting, group: &Group) -> bool {
    group.nodes.iter().any(|n| {
        let What::Geometry(g) = &n.what else {
            return false;
        };
        let dependency = match g {
            Geometry::Line { dependency, .. }
            | Geometry::Circle { dependency, .. }
            | Geometry::Arc { dependency, .. } => *dependency,
            _ => return false,
        };
        if dependency == 0 {
            return false;
        }
        // A dependency not kept says nothing.
        let Some(target) = first_handle(d, dependency) else {
            return false;
        };
        match find_entity(d, Handle(target)) {
            None => true,
            Some(e) => match &e.kind {
                EntityKind::Insert(insert) => !insert_has(d, g, insert),
                kind => changed(g, kind),
            },
        }
    })
}

/// The file's constraint groups kept as they are that no longer hold (see
/// the module): their networks, for the writer to leave out with what they
/// own, and their dynamic constraints' dimensions, which leave with them.
/// Walks the stored groups only; a group whose bytes do not read is never
/// stale.
pub fn stale(d: &Drafting) -> Stale {
    let mut out = Stale::default();
    let mut networks: BTreeSet<Handle> = BTreeSet::new();
    let mut dimensions: BTreeSet<Handle> = BTreeSet::new();
    for o in d.objects.iter() {
        if !has_stored(o) || !object_class(o, &d.tables.classes).eq_ignore_ascii_case(GROUP) {
            continue;
        }
        let Some(group) = stored(o).as_ref().and_then(decode_group) else {
            continue;
        };
        if is_stale(d, &group) {
            out.groups += 1;
            networks.insert(Handle(group.network));
            dimensions.extend(dynamic_dimensions(d, &group));
        }
    }
    out.networks = networks.into_iter().collect();
    out.dimensions = dimensions.into_iter().collect();
    out
}

/// The export's note on the file's groups left out.
pub fn stale_note(groups: usize) -> Option<String> {
    (groups > 0).then(|| {
        format!(
            "{} of the file left out: an object they hold was erased or changed",
            plural(groups, "constraint group", "constraint groups")
        )
    })
}

/// The export's note on the dynamic dimensions left out with those groups.
pub fn stale_dimensions_note(dimensions: usize) -> Option<String> {
    (dimensions > 0).then(|| {
        format!(
            "{} of the file left out with their constraint groups: they showed the \
             groups' dynamic constraints",
            plural(dimensions, "dimension", "dimensions")
        )
    })
}

// A dynamic block's constraint parameters solved (mitcad#5230).
mod block;
pub(crate) use block::{drives, solve_parameter};

/// The test fixtures' bytes: objects of R2010 as the files have them.
#[cfg(test)]
pub(crate) mod fixture {
    use mitcad_dwg::Version;
    use mitcad_dwg::bits::BitWriter;

    use crate::raw::RawGroup;

    /// An object's stored groups: its bytes from its type on (`data`
    /// written after the common part, its strings, its handles after the
    /// owner) and its handle stream's size.
    pub fn object(
        type_code: u16,
        handle: u64,
        owner: u64,
        data: impl FnOnce(&mut BitWriter),
        strings: &[&str],
        handles: &[(u8, u64)],
    ) -> Vec<RawGroup> {
        let mut w = BitWriter::new(Version::R2010);
        w.ot(type_code);
        w.handle(0, handle);
        // No extended data, no reactors, no extension dictionary.
        w.bs(0);
        w.bl(0);
        w.bit(true);
        data(&mut w);
        if strings.is_empty() {
            w.bit(false);
        } else {
            let start = w.len;
            for s in strings {
                w.text16(s);
            }
            let size = w.len - start;
            w.rs(size as u16);
            w.bit(true);
        }
        let endbit = w.len;
        w.handle(4, owner);
        for (code, h) in handles {
            w.handle(*code, *h);
        }
        let handle_bits = w.data.len() * 8 - endbit;
        let hex: String = w.data.iter().map(|b| format!("{b:02X}")).collect();
        vec![
            RawGroup::new(102, "{MITCAD_DWG"),
            RawGroup::new(70, type_code.to_string()),
            RawGroup::new(90, handle_bits.to_string()),
            RawGroup::new(310, hex),
            RawGroup::new(102, "}"),
        ]
    }
}
