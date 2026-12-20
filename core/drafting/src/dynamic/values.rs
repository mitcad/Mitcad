// SPDX-License-Identifier: MIT
//! A dynamic block reference's values (mitcad#5191): what each decoded
//! parameter ([`super::layout`]) holds for a reference, and a value set.
//!
//! A reference's value of a parameter is read from its record (the
//! `ACAD_ENHANCEDBLOCKDATA` record named by the parameter's id, [`super`]):
//! a distance from the record's two points, an XY parameter's horizontal
//! and vertical distances from them, a flip from its last 70 group; then
//! from MitCad's own extended data ([`VALUES_APP`]) for a reference
//! without such a record; else the block's own (its parameter's points).
//! A lookup parameter's value is the row whose values the other
//! parameters hold, or its text for no row.
//!
//! Setting a value makes the reference show a new anonymous block: the
//! dynamic block's entities that its visibility state shows, with the
//! actions of every parameter whose value is not the block's own applied
//! in the graph's order of the parameters ([`build`]): a move by the
//! parameter's change of its points, a stretch of what the action's
//! frame holds, a flip about the parameter's line, a uniform scale by
//! the ratio of the distances. The points of the nodes an action names
//! (other parameters, other actions' frames and base points) move with
//! it, so that later actions act where the drawing has them; a base
//! point parameter then takes the block back to its base. Setting a
//! lookup row sets the parameters its table names.
//!
//! A stretch frame of more than two corners is a polygon: what lies in
//! it (or on its edges) stretches (mitcad#5230). A scale by an XY
//! parameter takes the ratio of its diagonal (scale type 0), of its
//! horizontal distance (1) or of its vertical one (2), always the same in
//! both directions. A value the block's constraints drive (a horizontal or
//! vertical constraint parameter) is solved with the drafting solver on
//! the block's constraint group (`crate::dxf::native_constraints`,
//! mitcad#5230); a group MitCad does not read, or a value it cannot
//! solve, is refused in words. A value whose actions MitCad does not
//! apply (an action of a class not decoded) gives way to the block's own
//! when the reference is built again ([`Rebuilt::reset`]); setting such a
//! parameter is refused in words.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mitcad_geom2d::geometry::P2;
use serde::{Deserialize, Serialize};

use super::layout::{ActionKind, Connection, LookupColumn, Parameter, ParameterKind, ValueSet};
use super::state::{STATE_APP, free_name, renew, write_record};
use super::{
    APP_DATA_CACHE, DynamicBlock, ENHANCED_BLOCK_DATA, NodeKind, REPRESENTATION,
    REPRESENTATION_TAG, dictionary_entry,
};
use crate::dxf::constraints::entries;
use crate::dxf::native_constraints::{drives, solve_parameter};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject, XData};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::BlockDef;
use crate::transform::Similarity;

/// MitCad's extended data on a reference with its values of the
/// parameters its drawing keeps no record of: per parameter a 1071 with
/// its id, then a 1040 (a distance), two 1040 (an XY parameter's) or a
/// 1000 (a flip's state).
pub const VALUES_APP: &str = "MITCAD_DYNAMIC_VALUES";

/// The states of a flip without names of their own.
const FLIP_STATES: [&str; 2] = ["Not flipped", "Flipped"];

/// A parameter's value: a distance, an XY parameter's horizontal and
/// vertical distances, or a text (a flip's or visibility state, a lookup
/// row).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DynamicValue {
    Number(f64),
    Pair([f64; 2]),
    Text(String),
}

/// A reference's value of a parameter.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReferenceValue {
    /// The parameter's name.
    pub parameter: String,
    /// What a person sees it as; its name when it has no label.
    pub label: String,
    pub kind: ParameterKind,
    pub value: DynamicValue,
    /// Whether it can be set ([`set_dynamic_value`]).
    pub settable: bool,
}

/// What setting a reference's value did.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ValueChange {
    /// The reference.
    pub reference: Handle,
    /// The parameter, by its name.
    pub parameter: String,
    /// The value as set.
    pub value: DynamicValue,
    /// The anonymous block the reference now shows.
    pub representation: Handle,
    /// Whether the drawing's own records took the value (false: MitCad's
    /// extended data).
    pub record: bool,
    /// Whether another value of the reference gave way to the block's own
    /// (one MitCad cannot build).
    pub reset: bool,
}

// --- Points ---------------------------------------------------------------

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn plus(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn length(a: P2) -> f64 {
    a[0].hypot(a[1])
}

/// Whether two values are the same within the drawing's rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Whether a point is in a polygon (its edges too, within the drawing's
/// rounding): a stretch frame of any shape.
pub(super) fn in_polygon(p: P2, polygon: &[P2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let size = polygon
        .iter()
        .fold(0.0_f64, |m, q| m.max(q[0].abs()).max(q[1].abs()))
        .max(1.0);
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if crate::rect::distance_to_segment(p, a, b) <= 1e-9 * size {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether a parameter's value is driven by the block's constraints.
pub(super) fn is_constraint(kind: ParameterKind) -> bool {
    matches!(
        kind,
        ParameterKind::HorizontalConstraint | ParameterKind::VerticalConstraint
    )
}

/// Whether a value is one of a list, within its texts' rounding.
fn listed(v: f64, list: &[f64]) -> bool {
    list.iter()
        .any(|x| (v - x).abs() <= 1e-6 * v.abs().max(x.abs()).max(1.0))
}

// --- Values as stored ---------------------------------------------------------

/// A flip's two states' names.
pub fn flip_states(p: &Parameter) -> [String; 2] {
    let mut out = FLIP_STATES.map(str::to_string);
    for (i, s) in p.states.iter().take(2).enumerate() {
        if !s.trim().is_empty() {
            out[i] = s.clone();
        }
    }
    out
}

/// The block's own value of a parameter; None for one without a value
/// (alignment, base point) and a lookup parameter (its value follows the
/// others').
fn own_value(p: &Parameter) -> Option<DynamicValue> {
    let two = || -> Option<(P2, P2)> { Some((*p.points.first()?, *p.points.get(1)?)) };
    Some(match p.kind {
        ParameterKind::Linear
        | ParameterKind::HorizontalConstraint
        | ParameterKind::VerticalConstraint => {
            let (b, e) = two()?;
            DynamicValue::Number(length(sub(e, b)))
        }
        ParameterKind::Xy => {
            let (b, e) = two()?;
            DynamicValue::Pair([(e[0] - b[0]).abs(), (e[1] - b[1]).abs()])
        }
        ParameterKind::Flip => DynamicValue::Text(flip_states(p)[0].clone()),
        ParameterKind::Visibility => DynamicValue::Text(p.states.first()?.clone()),
        ParameterKind::Alignment | ParameterKind::BasePoint | ParameterKind::Lookup => {
            return None;
        }
    })
}

/// A reference's records by node id.
fn records(d: &Drafting, e: &Entity) -> BTreeMap<u32, Handle> {
    let Some(data) = dictionary_entry(d, e.common.attached.xdictionary, REPRESENTATION)
        .and_then(|r| dictionary_entry(d, r, APP_DATA_CACHE))
        .and_then(|c| dictionary_entry(d, c, ENHANCED_BLOCK_DATA))
    else {
        return BTreeMap::new();
    };
    let Some(o) = d.objects.get(data) else {
        return BTreeMap::new();
    };
    entries(&o.groups)
        .into_iter()
        .filter_map(|(name, h)| Some((name.trim().parse::<u32>().ok()?, h)))
        .collect()
}

/// A record's points (its 10 and 20 groups).
fn record_points(o: &RawObject) -> Vec<P2> {
    let mut out = Vec::new();
    let mut x = None;
    for g in &o.groups {
        match g.0 {
            10 => x = g.1.trim().parse::<f64>().ok(),
            20 => {
                if let (Some(px), Ok(py)) = (x.take(), g.1.trim().parse::<f64>()) {
                    out.push([px, py]);
                }
            }
            _ => {}
        }
    }
    out
}

/// A flip's state in its record: its last 70 group after the two the
/// records start with.
fn record_flip(o: &RawObject) -> Option<usize> {
    let seventies: Vec<&RawGroup> = o.groups.iter().filter(|g| g.0 == 70).collect();
    if seventies.len() < 3 {
        return None;
    }
    let v = seventies.last()?.1.trim().parse::<i64>().ok()?;
    Some(usize::from(v != 0))
}

/// A parameter's value in its record.
fn record_value(p: &Parameter, o: &RawObject) -> Option<DynamicValue> {
    if !o.kind.trim().eq_ignore_ascii_case("XRECORD") {
        return None;
    }
    match p.kind {
        ParameterKind::Linear
        | ParameterKind::HorizontalConstraint
        | ParameterKind::VerticalConstraint => {
            let pts = record_points(o);
            let (b, e) = (pts.first()?, pts.get(1)?);
            Some(DynamicValue::Number(length(sub(*e, *b))))
        }
        ParameterKind::Xy => {
            let pts = record_points(o);
            let (b, e) = (pts.first()?, pts.get(1)?);
            Some(DynamicValue::Pair([
                (e[0] - b[0]).abs(),
                (e[1] - b[1]).abs(),
            ]))
        }
        ParameterKind::Flip => {
            let state = record_flip(o)?;
            Some(DynamicValue::Text(flip_states(p)[state].clone()))
        }
        _ => None,
    }
}

/// MitCad's own values on a reference, by node id.
fn own_values(e: &Entity) -> BTreeMap<u32, DynamicValue> {
    let mut out = BTreeMap::new();
    let Some(x) = e.common.attached.xdata_of(VALUES_APP) else {
        return out;
    };
    let mut id: Option<u32> = None;
    let mut numbers: Vec<f64> = Vec::new();
    let mut text: Option<String> = None;
    let mut flush = |id: Option<u32>, numbers: &mut Vec<f64>, text: &mut Option<String>| {
        let Some(id) = id else {
            return;
        };
        let value = match (text.take(), numbers.as_slice()) {
            (Some(t), _) => Some(DynamicValue::Text(t)),
            (None, [v]) => Some(DynamicValue::Number(*v)),
            (None, [x, y]) => Some(DynamicValue::Pair([*x, *y])),
            _ => None,
        };
        numbers.clear();
        if let Some(v) = value {
            out.insert(id, v);
        }
    };
    for g in &x.groups {
        match g.0 {
            1071 => {
                flush(id, &mut numbers, &mut text);
                id = g.1.trim().parse::<u32>().ok();
            }
            1040 => {
                if let Ok(v) = g.1.trim().parse::<f64>() {
                    numbers.push(v);
                }
            }
            1000 => text = Some(g.1.clone()),
            _ => {}
        }
    }
    flush(id, &mut numbers, &mut text);
    out
}

/// MitCad's extended data with these values.
fn own_xdata(values: &BTreeMap<u32, DynamicValue>) -> XData {
    let mut groups = Vec::new();
    for (id, v) in values {
        groups.push(RawGroup::new(1071, id.to_string()));
        match v {
            DynamicValue::Number(x) => groups.push(RawGroup::new(1040, x.to_string())),
            DynamicValue::Pair([x, y]) => {
                groups.push(RawGroup::new(1040, x.to_string()));
                groups.push(RawGroup::new(1040, y.to_string()));
            }
            DynamicValue::Text(t) => groups.push(RawGroup::new(1000, t.clone())),
        }
    }
    XData {
        app: VALUES_APP.to_string(),
        groups,
    }
}

/// A reference's values: the visibility state it shows (None: its block's
/// first) and its other parameters' values, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Values {
    pub state: Option<String>,
    pub by_id: BTreeMap<u32, DynamicValue>,
}

impl Values {
    /// A parameter's value; a visibility parameter's is the state.
    fn of(&self, p: &Parameter) -> Option<DynamicValue> {
        if p.kind == ParameterKind::Visibility {
            self.state
                .clone()
                .map(DynamicValue::Text)
                .or_else(|| own_value(p))
        } else {
            self.by_id.get(&p.id).cloned()
        }
    }

    /// The value of the parameter of an id.
    fn of_id(&self, def: &DynamicBlock, id: u32) -> Option<DynamicValue> {
        self.of(def.parameters.iter().find(|p| p.id == id)?)
    }
}

/// A reference's values of its block's parameters: its records', else
/// MitCad's, else the block's own, and the visibility state it shows.
/// Lookup parameters are left out ([`lookup_value`]).
pub(super) fn current_values(
    d: &Drafting,
    e: &Entity,
    def: &DynamicBlock,
    state: Option<&str>,
) -> Values {
    let records = records(d, e);
    let own = own_values(e);
    let mut out = Values {
        state: state.map(str::to_string),
        by_id: BTreeMap::new(),
    };
    for p in &def.parameters {
        if p.kind == ParameterKind::Visibility {
            continue;
        }
        let value = own
            .get(&p.id)
            .cloned()
            .or_else(|| {
                records
                    .get(&p.id)
                    .and_then(|h| d.objects.get(*h))
                    .and_then(|o| record_value(p, o))
            })
            .or_else(|| own_value(p));
        if let Some(v) = value {
            out.by_id.insert(p.id, v);
        }
    }
    out
}

// --- Lookup ---------------------------------------------------------------------

/// A lookup parameter's table: its action's columns and rows, and its own
/// column.
type Table<'a> = (&'a [LookupColumn], &'a [Vec<String>], usize);

fn lookup_table<'a>(def: &'a DynamicBlock, p: &Parameter) -> Option<Table<'a>> {
    let id = p.lookup_action?;
    let a = def.actions.iter().find(|a| a.id == id)?;
    let ActionKind::Lookup { columns, rows } = &a.kind else {
        return None;
    };
    let own = columns.iter().position(|c| c.node == p.id && c.property)?;
    Some((columns.as_slice(), rows.as_slice(), own))
}

/// Whether a cell holds a parameter's value through a column's
/// connection.
fn cell_matches(cell: &str, connection: &str, value: &DynamicValue) -> bool {
    let number = cell.trim().parse::<f64>().ok();
    let c = connection.to_ascii_lowercase();
    match value {
        DynamicValue::Number(v) => number.is_some_and(|n| listed(*v, &[n])),
        DynamicValue::Pair([x, y]) => {
            let v = if c.ends_with('y') { *y } else { *x };
            number.is_some_and(|n| listed(v, &[n]))
        }
        DynamicValue::Text(t) => t.trim().eq_ignore_ascii_case(cell.trim()),
    }
}

/// A lookup parameter's value: its cell of the row whose other cells the
/// values hold, else its text for no row.
pub(super) fn lookup_value(def: &DynamicBlock, p: &Parameter, values: &Values) -> Option<String> {
    let (columns, rows, own) = lookup_table(def, p)?;
    let row = rows.iter().find(|row| {
        columns.iter().zip(row.iter()).all(|(c, cell)| {
            c.property
                || values
                    .of_id(def, c.node)
                    .is_none_or(|v| cell_matches(cell, &c.connection, &v))
        })
    });
    Some(match row {
        Some(row) => row.get(own)?.clone(),
        None => columns[own].unmatched.clone(),
    })
}

/// Sets the values a lookup row holds: each input column's parameter.
/// The row's name as the table has it.
fn lookup_row(
    def: &DynamicBlock,
    p: &Parameter,
    name: &str,
    values: &mut Values,
) -> Result<String, String> {
    let (columns, rows, own) = lookup_table(def, p)
        .ok_or_else(|| "The block's lookup table could not be read.".to_string())?;
    if !columns[own].reverse {
        return Err(format!("“{}” is shown only, not set.", label_of(p)));
    }
    let row = rows
        .iter()
        .find(|row| {
            row.get(own)
                .is_some_and(|c| c.trim().eq_ignore_ascii_case(name.trim()))
        })
        .ok_or_else(|| format!("“{}” has no row “{}”.", label_of(p), name.trim()))?;
    for (c, cell) in columns.iter().zip(row.iter()) {
        if c.property {
            continue;
        }
        let Some(target) = def.parameters.iter().find(|x| x.id == c.node) else {
            continue;
        };
        let connection = c.connection.to_ascii_lowercase();
        match target.kind {
            ParameterKind::Linear => {
                values
                    .by_id
                    .insert(target.id, DynamicValue::Number(number_of(cell)?));
            }
            ParameterKind::Xy => {
                let mut pair = match values.by_id.get(&target.id) {
                    Some(DynamicValue::Pair(pair)) => *pair,
                    _ => [0.0, 0.0],
                };
                pair[usize::from(connection.ends_with('y'))] = number_of(cell)?;
                values.by_id.insert(target.id, DynamicValue::Pair(pair));
            }
            ParameterKind::Visibility => {
                let state = target
                    .states
                    .iter()
                    .find(|s| s.eq_ignore_ascii_case(cell.trim()))
                    .cloned()
                    .unwrap_or_else(|| cell.trim().to_string());
                values.state = Some(state);
            }
            _ => {
                values
                    .by_id
                    .insert(target.id, DynamicValue::Text(cell.trim().to_string()));
            }
        }
    }
    Ok(row[own].clone())
}

/// The rows a lookup parameter can be set to, by their names; none when
/// its table does not look up in reverse.
pub fn lookup_rows(def: &DynamicBlock, p: &Parameter) -> Vec<String> {
    match lookup_table(def, p) {
        Some((columns, rows, own)) if columns[own].reverse => rows
            .iter()
            .filter_map(|row| row.get(own).cloned())
            .collect(),
        _ => Vec::new(),
    }
}

fn number_of(cell: &str) -> Result<f64, String> {
    cell.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "A cell of the block's lookup table is no number.".to_string())
}

/// What a person sees a parameter as: its label, else its name.
pub fn label_of(p: &Parameter) -> &str {
    if p.label.trim().is_empty() {
        &p.name
    } else {
        &p.label
    }
}

/// A reference's values of its block's parameters, in the block's order:
/// those with a value, and every lookup parameter.
pub(super) fn reference_values(
    d: &Drafting,
    def: &DynamicBlock,
    values: &Values,
) -> Vec<ReferenceValue> {
    let undecoded = has_undecoded_actions(def);
    def.parameters
        .iter()
        .filter_map(|p| {
            let value = match p.kind {
                ParameterKind::Lookup => DynamicValue::Text(lookup_value(def, p, values)?),
                _ => values.of(p)?,
            };
            let settable = match p.kind {
                ParameterKind::Lookup => {
                    lookup_table(def, p).is_some_and(|(c, _, own)| c[own].reverse)
                }
                ParameterKind::Visibility => true,
                kind if is_constraint(kind) => {
                    !undecoded && supported(def, p) && drives(d, def.block, p.node)
                }
                kind => kind.settable() && !undecoded && supported(def, p),
            };
            Some(ReferenceValue {
                parameter: p.name.clone(),
                label: label_of(p).to_string(),
                kind: p.kind,
                value,
                settable,
            })
        })
        .collect()
}

// --- Building -----------------------------------------------------------------

/// Whether the block has an action MitCad does not decode (whose
/// connections it cannot know).
fn has_undecoded_actions(def: &DynamicBlock) -> bool {
    def.kept.keys().any(|c| NodeKind::of(c) == NodeKind::Action)
}

/// Whether an action acts on a parameter's change.
fn acts_on(kind: &ActionKind, id: u32) -> bool {
    match kind {
        ActionKind::Move { x, y, .. } | ActionKind::Stretch { x, y, .. } => {
            x.node == id || y.node == id
        }
        ActionKind::Flip { parameter } => *parameter == id,
        ActionKind::Scale { parameter, x, .. } => *parameter == id || x.node == id,
        ActionKind::Lookup { .. } => false,
    }
}

/// Whether MitCad applies every action of a parameter.
fn supported(def: &DynamicBlock, p: &Parameter) -> bool {
    def.actions
        .iter()
        .filter(|a| acts_on(&a.kind, p.id))
        .all(|a| match &a.kind {
            ActionKind::Stretch { frame, .. } => frame.len() >= 2,
            ActionKind::Scale { scale_type, .. } => {
                *scale_type <= 2 && matches!(p.kind, ParameterKind::Linear | ParameterKind::Xy)
            }
            ActionKind::Flip { .. } => p.kind == ParameterKind::Flip,
            ActionKind::Move { .. } | ActionKind::Lookup { .. } => true,
        })
}

/// What a reference shows built: its entities and the nodes' points.
pub(super) struct Built {
    pub entities: Vec<Entity>,
    /// Each node's points as built (parameters', stretch frames', scale
    /// bases').
    pub points: BTreeMap<u32, Vec<P2>>,
    /// The parameters whose values gave way to the block's own, by name.
    pub lost: Vec<String>,
}

/// The entities and node points being built.
struct Work {
    entities: Vec<Entity>,
    at: HashMap<Handle, usize>,
    points: BTreeMap<u32, Vec<P2>>,
    mirror_text: bool,
}

impl Work {
    /// Maps the action's selected entities and the nodes' points.
    fn map(&mut self, selection: &[Handle], nodes: &[u32], skip: u32, m: &Similarity) {
        for h in selection {
            if let Some(i) = self.at.get(h) {
                self.entities[*i].transform(m, self.mirror_text);
            }
        }
        for id in nodes {
            if *id == skip {
                continue;
            }
            if let Some(pts) = self.points.get_mut(id) {
                for p in pts.iter_mut() {
                    *p = m.apply(*p);
                }
            }
        }
    }
}

/// The distance a connection gives: the parameter's change of its base or
/// end.
fn delta(c: &Connection, id: u32, base: P2, end: P2) -> f64 {
    if c.node != id {
        return 0.0;
    }
    match c.name.to_ascii_lowercase().as_str() {
        "endxdelta" => end[0],
        "endydelta" => end[1],
        "basexdelta" => base[0],
        "baseydelta" => base[1],
        _ => 0.0,
    }
}

/// A move's or stretch's vector: its connections' distances (one of them
/// only by `xy`), times its multiplier, turned by its angle.
fn vector(x: f64, y: f64, xy: u8, multiplier: f64, angle: f64) -> P2 {
    let (x, y) = match xy {
        1 => (x, 0.0),
        2 => (0.0, y),
        _ => (x, y),
    };
    let (x, y) = (x * multiplier, y * multiplier);
    let (s, c) = angle.sin_cos();
    [x * c - y * s, x * s + y * c]
}

/// The parameter's new points for a value; None when it has none or the
/// value is the one it holds.
fn moved(p: &Parameter, now: &[P2], value: &DynamicValue) -> Option<(P2, P2)> {
    let (b, e) = (*now.first()?, *now.get(1)?);
    match (p.kind, value) {
        (ParameterKind::Linear, DynamicValue::Number(v)) => {
            let d = sub(e, b);
            let l = length(d);
            if same(l, *v) || l <= 0.0 {
                return None;
            }
            let u = [d[0] / l, d[1] / l];
            if p.base_location == 1 {
                let mid = [(b[0] + e[0]) / 2.0, (b[1] + e[1]) / 2.0];
                let half = [u[0] * v / 2.0, u[1] * v / 2.0];
                Some((sub(mid, half), plus(mid, half)))
            } else {
                Some((b, plus(b, [u[0] * v, u[1] * v])))
            }
        }
        (ParameterKind::Xy, DynamicValue::Pair([x, y])) => {
            let sx = if e[0] < b[0] { -1.0 } else { 1.0 };
            let sy = if e[1] < b[1] { -1.0 } else { 1.0 };
            let ne = [b[0] + sx * x, b[1] + sy * y];
            (!same(ne[0], e[0]) || !same(ne[1], e[1])).then_some((b, ne))
        }
        _ => None,
    }
}

/// Applies the actions of a distance's change (`b`, `e` to `nb`, `ne`).
fn apply_distance(
    w: &mut Work,
    def: &DynamicBlock,
    p: &Parameter,
    (b, e): (P2, P2),
    (nb, ne): (P2, P2),
) {
    let (db, de) = (sub(nb, b), sub(ne, e));
    let ratio_of = |old: f64, new: f64| {
        if old.abs() > 0.0 {
            (new / old).abs()
        } else {
            1.0
        }
    };
    let ratio = ratio_of(length(sub(e, b)), length(sub(ne, nb)));
    w.points.insert(p.id, vec![nb, ne]);
    for a in def.actions.iter().filter(|a| acts_on(&a.kind, p.id)) {
        match &a.kind {
            ActionKind::Move {
                x,
                y,
                multiplier,
                angle,
                xy,
            } => {
                let by = vector(
                    delta(x, p.id, db, de),
                    delta(y, p.id, db, de),
                    *xy,
                    *multiplier,
                    *angle,
                );
                w.map(&a.selection, &a.depends, p.id, &Similarity::translation(by));
            }
            ActionKind::Stretch {
                x,
                y,
                stretched,
                nodes,
                multiplier,
                angle,
                xy,
                ..
            } => {
                let by = vector(
                    delta(x, p.id, db, de),
                    delta(y, p.id, db, de),
                    *xy,
                    *multiplier,
                    *angle,
                );
                let Some(frame) = w.points.get(&a.id).filter(|f| f.len() >= 2).cloned() else {
                    continue;
                };
                // Two corners: a rectangle; more: a polygon.
                let r = Rect::new(frame[0], frame[1]);
                let inside = |q: P2| {
                    if frame.len() == 2 {
                        r.contains(q)
                    } else {
                        in_polygon(q, &frame)
                    }
                };
                let m = Similarity::translation(by);
                let partly: HashSet<Handle> = stretched.iter().map(|(h, _)| *h).collect();
                for h in &a.selection {
                    let Some(i) = w.at.get(h).copied() else {
                        continue;
                    };
                    if partly.contains(h) {
                        w.entities[i].kind.stretch_where(&inside, by);
                    } else {
                        w.entities[i].transform(&m, w.mirror_text);
                    }
                }
                for (id, indexes) in nodes {
                    if *id == p.id {
                        continue;
                    }
                    if let Some(pts) = w.points.get_mut(id) {
                        for k in indexes {
                            if let Some(pt) = pts.get_mut(*k as usize) {
                                *pt = plus(*pt, by);
                            }
                        }
                    }
                }
            }
            ActionKind::Scale {
                dependent,
                offset,
                scale_type,
                ..
            } => {
                // An XY parameter's diagonal, or one of its distances.
                let factor = match (p.kind, *scale_type) {
                    (ParameterKind::Xy, 1) => ratio_of(e[0] - b[0], ne[0] - nb[0]),
                    (ParameterKind::Xy, 2) => ratio_of(e[1] - b[1], ne[1] - nb[1]),
                    _ => ratio,
                };
                let center = if *dependent {
                    plus(nb, *offset)
                } else {
                    match w.points.get(&a.id).and_then(|x| x.first()) {
                        Some(c) => *c,
                        None => continue,
                    }
                };
                w.map(
                    &a.selection,
                    &a.depends,
                    p.id,
                    &Similarity::scaling(center, factor),
                );
            }
            ActionKind::Flip { .. } | ActionKind::Lookup { .. } => {}
        }
    }
}

/// Builds what a reference with these values shows (lookup rows already
/// set into the parameters they name).
pub(super) fn build(d: &Drafting, def: &DynamicBlock, values: &Values) -> Result<Built, String> {
    let block = d
        .tables
        .blocks
        .get(def.block)
        .ok_or_else(|| "The entity is no dynamic block's reference.".to_string())?;
    // What the visibility state shows.
    let mut hidden: BTreeSet<Handle> = BTreeSet::new();
    if let Some(v) = &def.visibility {
        let chosen = values
            .state
            .as_deref()
            .and_then(|name| v.states.iter().find(|s| s.name == name))
            .or(v.states.first());
        if let Some(chosen) = chosen {
            let shown: BTreeSet<Handle> = chosen.entities.iter().copied().collect();
            hidden = v
                .entities
                .iter()
                .copied()
                .filter(|h| !shown.contains(h))
                .collect();
        }
    }
    let entities: Vec<Entity> = block
        .entities
        .iter()
        .filter(|x| !hidden.contains(&x.handle))
        .map(|x| (**x).clone())
        .collect();
    let at = entities
        .iter()
        .enumerate()
        .map(|(i, x)| (x.handle, i))
        .collect();
    let mut points: BTreeMap<u32, Vec<P2>> = def
        .parameters
        .iter()
        .map(|p| (p.id, p.points.clone()))
        .collect();
    for a in &def.actions {
        match &a.kind {
            ActionKind::Stretch { frame, .. } => {
                points.insert(a.id, frame.clone());
            }
            ActionKind::Scale { base, .. } => {
                points.insert(a.id, vec![*base]);
            }
            _ => {}
        }
    }
    let mut w = Work {
        entities,
        at,
        points,
        mirror_text: crate::modify::mirror_text(&d.header),
    };
    let undecoded = has_undecoded_actions(def);
    let mut lost = Vec::new();
    for p in &def.parameters {
        let Some(value) = values.by_id.get(&p.id) else {
            continue;
        };
        let own = own_value(p);
        let changed = match (&own, value) {
            (Some(DynamicValue::Number(a)), DynamicValue::Number(b)) => !same(*a, *b),
            (Some(DynamicValue::Pair(a)), DynamicValue::Pair(b)) => {
                !same(a[0], b[0]) || !same(a[1], b[1])
            }
            (Some(a), b) => a != b,
            (None, _) => false,
        };
        if !changed || p.kind == ParameterKind::Visibility {
            continue;
        }
        if (!p.kind.settable() && !is_constraint(p.kind)) || undecoded || !supported(def, p) {
            lost.push(p.name.clone());
            continue;
        }
        match p.kind {
            ParameterKind::Linear | ParameterKind::Xy => {
                let now = w.points.get(&p.id).cloned().unwrap_or_default();
                if let Some(new) = moved(p, &now, value) {
                    apply_distance(&mut w, def, p, (now[0], now[1]), new);
                }
            }
            ParameterKind::Flip => {
                let flipped = match value {
                    DynamicValue::Text(t) => flip_states(p)[1].eq_ignore_ascii_case(t.trim()),
                    DynamicValue::Number(n) => *n != 0.0,
                    DynamicValue::Pair(_) => false,
                };
                if !flipped {
                    continue;
                }
                let line = w.points.get(&p.id).cloned().unwrap_or_default();
                let (Some(a), Some(b)) = (line.first(), line.get(1)) else {
                    continue;
                };
                let Some(m) = Similarity::mirror(*a, *b) else {
                    continue;
                };
                for act in def.actions.iter().filter(|x| acts_on(&x.kind, p.id)) {
                    if matches!(act.kind, ActionKind::Flip { .. }) {
                        w.map(&act.selection, &act.depends, p.id, &m);
                    }
                }
            }
            kind if is_constraint(kind) => {
                let DynamicValue::Number(v) = value else {
                    continue;
                };
                let mut solved = w.entities.clone();
                if solve_parameter(d, def.block, p.node, &mut solved, *v).is_err() {
                    lost.push(p.name.clone());
                    continue;
                }
                w.entities = solved;
                // The parameter's end at the value from its base, along its
                // axis.
                if let Some(pts) = w.points.get_mut(&p.id)
                    && pts.len() >= 2
                {
                    let axis = usize::from(kind == ParameterKind::VerticalConstraint);
                    let sign = if pts[1][axis] < pts[0][axis] {
                        -1.0
                    } else {
                        1.0
                    };
                    pts[1][axis] = pts[0][axis] + sign * v;
                }
            }
            _ => {}
        }
    }
    // The base point parameter takes the block back to its base.
    if let Some(bp) = def
        .parameters
        .iter()
        .find(|p| p.kind == ParameterKind::BasePoint)
        && let (Some(own), Some(now)) = (
            bp.points.first(),
            w.points.get(&bp.id).and_then(|x| x.first()),
        )
    {
        let by = sub(*own, *now);
        if !same(by[0], 0.0) || !same(by[1], 0.0) {
            let m = Similarity::translation(by);
            for e in &mut w.entities {
                e.transform(&m, w.mirror_text);
            }
            for pts in w.points.values_mut() {
                for p in pts.iter_mut() {
                    *p = plus(*p, by);
                }
            }
        }
    }
    Ok(Built {
        entities: w.entities,
        points: w.points,
        lost,
    })
}

// --- Setting --------------------------------------------------------------------

/// What [`rebuild`] did.
pub(super) struct Rebuilt {
    pub representation: Handle,
    /// Whether every changed value went into the drawing's own records.
    pub record: bool,
    /// Whether a value gave way to the block's own.
    pub reset: bool,
}

/// Writes a parameter's built value into its record; false when the
/// reference has none for it.
fn write_value_record(
    d: &mut Drafting,
    record: Option<Handle>,
    p: &Parameter,
    built: &Built,
    value: &DynamicValue,
) -> bool {
    let Some(record) = record else {
        return false;
    };
    match p.kind {
        ParameterKind::Linear | ParameterKind::Xy => {
            let Some(pts) = built.points.get(&p.id).filter(|p| p.len() >= 2) else {
                return false;
            };
            let pts = [pts[0], pts[1]];
            let enough = d
                .objects
                .get(record)
                .is_some_and(|o| record_points(o).len() >= 2);
            enough
                && d.objects.modify(record, |o| {
                    let mut k = 0;
                    let mut y_next = false;
                    for g in o.groups.iter_mut() {
                        if k >= 2 {
                            break;
                        }
                        match g.0 {
                            10 => {
                                g.1 = pts[k][0].to_string();
                                y_next = true;
                            }
                            20 if y_next => {
                                g.1 = pts[k][1].to_string();
                                y_next = false;
                                k += 1;
                            }
                            _ => {}
                        }
                    }
                })
        }
        ParameterKind::Flip => {
            let flipped = matches!(value, DynamicValue::Text(t)
                if flip_states(p)[1].eq_ignore_ascii_case(t.trim()));
            let readable = d
                .objects
                .get(record)
                .is_some_and(|o| record_flip(o).is_some());
            readable
                && d.objects.modify(record, |o| {
                    if let Some(g) = o.groups.iter_mut().rev().find(|g| g.0 == 70) {
                        g.1 = if flipped { "1" } else { "0" }.to_string();
                    }
                })
        }
        _ => false,
    }
}

/// Makes the reference show its block built with `new` (its values
/// `old` before): a new anonymous block, the changed values written into
/// its records or MitCad's extended data.
pub(super) fn rebuild(
    d: &mut Drafting,
    space: &SpaceId,
    e: &Entity,
    def: &DynamicBlock,
    old: &Values,
    new: &Values,
) -> Result<Rebuilt, String> {
    let built = build(d, def, new)?;
    let base = d
        .tables
        .blocks
        .get(def.block)
        .map(|b| b.base)
        .ok_or_else(|| "The entity is no dynamic block's reference.".to_string())?;
    let mut entities = built.entities.clone();
    for x in &mut entities {
        renew(x, d);
    }
    let handle = d.next_handle();
    let mut block = BlockDef::new(handle, &free_name(d), base);
    block.anonymous = true;
    block.attached.xdata.push(XData {
        app: REPRESENTATION_TAG.to_string(),
        groups: vec![
            RawGroup::new(1070, "1"),
            RawGroup::new(1005, def.block.hex()),
        ],
    });
    block.entities = Store::from_items(entities)
        .map_err(|_| "The block's entities could not be copied.".to_string())?;
    d.tables_mut().blocks.insert(block);

    let mut record = true;
    let mut placed = e.clone();
    // The visibility state, where the drawing keeps it (mitcad#4755).
    if let (Some(state), Some(v)) = (new.state.as_ref(), def.visibility.as_ref())
        && old.state.as_ref() != Some(state)
    {
        let states: Vec<String> = v.states.iter().map(|s| s.name.clone()).collect();
        let written = write_record(d, e, &states, state);
        let attached = &mut placed.common.attached;
        attached
            .xdata
            .retain(|x| !x.app.eq_ignore_ascii_case(STATE_APP));
        if !written {
            attached.xdata.push(XData {
                app: STATE_APP.to_string(),
                groups: vec![RawGroup::new(1000, state.clone())],
            });
        }
        record &= written;
    }
    let records = records(d, e);
    let mut own = own_values(e);
    for p in &def.parameters {
        let Some(value) = new.by_id.get(&p.id) else {
            continue;
        };
        if old.by_id.get(&p.id) == Some(value) {
            continue;
        }
        if write_value_record(d, records.get(&p.id).copied(), p, &built, value) {
            own.remove(&p.id);
        } else {
            own.insert(p.id, value.clone());
            record = false;
        }
    }
    let attached = &mut placed.common.attached;
    attached
        .xdata
        .retain(|x| !x.app.eq_ignore_ascii_case(VALUES_APP));
    if !own.is_empty() {
        attached.xdata.push(own_xdata(&own));
    }
    if let EntityKind::Insert(i) = &mut placed.kind {
        i.block = handle;
    }
    d.place(&mut placed);
    let reference = e.handle;
    let store = d
        .space_mut(space)
        .ok_or_else(|| "The entity is not in this space.".to_string())?;
    if !store.modify(reference, |x| *x = placed) {
        return Err("The entity is not in this space.".to_string());
    }
    Ok(Rebuilt {
        representation: handle,
        record,
        reset: !built.lost.is_empty(),
    })
}

/// A reference in a space, its dynamic block and its values.
pub(super) fn prepared(
    d: &Drafting,
    space: &SpaceId,
    reference: Handle,
) -> Result<(Entity, DynamicBlock, Values), String> {
    let e: Entity = d
        .space(space)
        .and_then(|s| s.get(reference))
        .map(|e| (**e).clone())
        .ok_or_else(|| "The entity is not in this space.".to_string())?;
    let not = || "The entity is no dynamic block's reference.".to_string();
    let r = super::reference(d, &e).ok_or_else(not)?;
    let def = super::dynamic_block(d, r.block).ok_or_else(not)?;
    let values = current_values(d, &e, &def, r.visibility_state.as_deref());
    Ok((e, def, values))
}

/// The value a text or number gives a parameter, checked against what
/// it may take.
fn parsed(p: &Parameter, value: &DynamicValue) -> Result<DynamicValue, String> {
    let label = label_of(p);
    let positive = |v: f64| -> Result<f64, String> {
        if v.is_finite() && v > 0.0 {
            Ok(v)
        } else {
            Err(format!("The value of “{label}” must be more than zero."))
        }
    };
    let number = |v: &DynamicValue| -> Result<f64, String> {
        match v {
            DynamicValue::Number(n) => positive(*n),
            DynamicValue::Text(t) => positive(
                t.trim()
                    .parse::<f64>()
                    .map_err(|_| format!("The value of “{label}” must be a number."))?,
            ),
            DynamicValue::Pair(_) => Err(format!("The value of “{label}” must be a number.")),
        }
    };
    let in_list = |v: f64, set: Option<&ValueSet>, own: f64| -> Result<(), String> {
        match set.and_then(|s| s.allowed()) {
            Some(list) if !listed(v, list) && !listed(v, &[own]) => {
                Err(format!("The value is not one of those “{label}” takes."))
            }
            _ => Ok(()),
        }
    };
    let own = own_value(p);
    match p.kind {
        ParameterKind::Linear => {
            let v = number(value)?;
            let own = match own {
                Some(DynamicValue::Number(o)) => o,
                _ => v,
            };
            in_list(v, p.values.as_ref(), own)?;
            Ok(DynamicValue::Number(v))
        }
        ParameterKind::Xy => {
            let DynamicValue::Pair([x, y]) = value else {
                return Err(format!(
                    "The value of “{label}” is a horizontal and a vertical distance."
                ));
            };
            let (x, y) = (positive(*x)?, positive(*y)?);
            let [ox, oy] = match own {
                Some(DynamicValue::Pair(o)) => o,
                _ => [x, y],
            };
            in_list(x, p.values.as_ref(), ox)?;
            in_list(y, p.y_values.as_ref(), oy)?;
            Ok(DynamicValue::Pair([x, y]))
        }
        ParameterKind::Flip => {
            let states = flip_states(p);
            let i = match value {
                DynamicValue::Number(n) if *n == 0.0 || *n == 1.0 => usize::from(*n == 1.0),
                DynamicValue::Text(t) => match t.trim() {
                    "0" => 0,
                    "1" => 1,
                    t => states
                        .iter()
                        .position(|s| s.eq_ignore_ascii_case(t))
                        .ok_or_else(|| format!("“{label}” has no state “{t}”."))?,
                },
                _ => return Err(format!("“{label}” is flipped or not.")),
            };
            Ok(DynamicValue::Text(states[i].clone()))
        }
        ParameterKind::Visibility => {
            let DynamicValue::Text(t) = value else {
                return Err("A visibility state is named.".to_string());
            };
            p.states
                .iter()
                .find(|s| s.eq_ignore_ascii_case(t.trim()))
                .map(|s| DynamicValue::Text(s.clone()))
                .ok_or_else(|| format!("The block has no visibility state “{}”.", t.trim()))
        }
        ParameterKind::Lookup => match value {
            DynamicValue::Text(t) => Ok(DynamicValue::Text(t.trim().to_string())),
            _ => Err(format!("A row of “{label}” is named.")),
        },
        ParameterKind::HorizontalConstraint | ParameterKind::VerticalConstraint => {
            let v = number(value)?;
            let own = match own {
                Some(DynamicValue::Number(o)) => o,
                _ => v,
            };
            in_list(v, p.values.as_ref(), own)?;
            Ok(DynamicValue::Number(v))
        }
        ParameterKind::Alignment | ParameterKind::BasePoint => {
            Err(format!("“{label}” has no value to set."))
        }
    }
}

/// A parameter of a block by its name or label (any case).
pub fn parameter_named<'a>(def: &'a DynamicBlock, name: &str) -> Option<&'a Parameter> {
    let name = name.trim();
    def.parameters
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .or_else(|| {
            def.parameters
                .iter()
                .find(|p| !p.label.is_empty() && p.label.eq_ignore_ascii_case(name))
        })
}

/// The refusal of a parameter name no decoded parameter has (mitcad#5327):
/// a parameter node of the block by that name (its first string) whose
/// layout MitCad does not read is named as held but not set (a constraint
/// parameter as driven by the block's constraints: the aligned, linear,
/// angular, radial and diametric ones, whose layouts no file MitCad may
/// use has shown); any other name as one the block has not.
fn not_named(def: &DynamicBlock, name: &str) -> String {
    let name = name.trim();
    let decoded: HashSet<_> = def.parameters.iter().map(|p| p.node).collect();
    let held = def.of_kind(NodeKind::Parameter).find_map(|n| {
        let own = n.name.as_deref()?.trim();
        (!decoded.contains(&n.handle) && own.eq_ignore_ascii_case(name)).then_some((n, own))
    });
    match held {
        Some((n, own)) if n.class.to_ascii_uppercase().contains("CONSTRAINTPARAMETER") => {
            format!(
                "The block's constraints drive “{own}” in a form MitCad does not read: it is not set."
            )
        }
        Some((_, own)) => {
            format!("MitCad does not read the block's parameter “{own}”: it is not set.")
        }
        None => format!("The block has no parameter “{name}”."),
    }
}

/// Sets a dynamic block reference's value of a parameter (by its name or
/// label, any case) in a space, keeping its other values. Refused in
/// words, with nothing changed, for another entity, a parameter the block
/// has not or MitCad does not set, and a value the parameter does not
/// take.
pub fn set_dynamic_value(
    d: &mut Drafting,
    space: &SpaceId,
    reference: Handle,
    parameter: &str,
    value: &DynamicValue,
) -> Result<ValueChange, String> {
    let (e, def, old) = prepared(d, space, reference)?;
    let p = parameter_named(&def, parameter).ok_or_else(|| not_named(&def, parameter))?;
    if is_constraint(p.kind) && !drives(d, def.block, p.node) {
        return Err(format!(
            "The block's constraints drive “{}”: MitCad does not set it.",
            label_of(p)
        ));
    }
    let value = parsed(p, value)?;
    let mut new = old.clone();
    let shown = match (p.kind, &value) {
        (ParameterKind::Lookup, DynamicValue::Text(row)) => {
            DynamicValue::Text(lookup_row(&def, p, row, &mut new)?)
        }
        (ParameterKind::Visibility, DynamicValue::Text(state)) => {
            new.state = Some(state.clone());
            value.clone()
        }
        _ => {
            new.by_id.insert(p.id, value.clone());
            value.clone()
        }
    };
    // Every value the change sets is one MitCad builds.
    let undecoded = has_undecoded_actions(&def);
    for x in &def.parameters {
        if new.by_id.get(&x.id) == old.by_id.get(&x.id) {
            continue;
        }
        if undecoded {
            return Err(
                "The block has actions MitCad does not read: only its visibility state is set."
                    .to_string(),
            );
        }
        if (!x.kind.settable() && !is_constraint(x.kind)) || !supported(&def, x) {
            return Err(format!(
                "MitCad does not apply every action of “{}”.",
                label_of(x)
            ));
        }
    }
    // A value the block's constraints cannot give is refused, not reset.
    if is_constraint(p.kind) && build(d, &def, &new)?.lost.contains(&p.name) {
        return Err(format!(
            "The block's constraints cannot give “{}” this value.",
            label_of(p)
        ));
    }
    let done = rebuild(d, space, &e, &def, &old, &new)?;
    Ok(ValueChange {
        reference,
        parameter: p.name.clone(),
        value: shown,
        representation: done.representation,
        record: done.record,
        reset: done.reset,
    })
}
