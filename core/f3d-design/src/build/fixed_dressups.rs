// SPDX-License-Identifier: MIT
//! Fillets and chamfers without parameters (mitcad#4375; the forms as the
//! cadmpeg format description gives them, CC BY 4.0, attributed to the
//! cadmpeg project).
//!
//! A fillet or chamfer whose sizes no Design parameter holds keeps them as
//! fixed scalar lanes: parameter holders ([`PARAMETER_HOLDER`]) of the item
//! that no parameter refers to. Each holder's record, after its header, is
//!
//! ```text
//! u8 1 | u32 1 | ref scope (the item) | u32 owner-local ordinal | envelope
//! ```
//!
//! and the envelope is `00 + f64` or `01 + u32 0 + f64`: the lane's value,
//! a length in centimetres or a plain number. The lanes are read in
//! owner-local ordinal order:
//!
//! - **A fillet** with one group of edges (or the edge group and the face
//!   group of one selection set): one lane is a constant radius; two are a
//!   tangency weight and a constant radius; an odd count of at least three
//!   is a tangency weight, the start and end radii and pairs of an
//!   intermediate radius and its position along the edges (strictly
//!   increasing, between 0 and 1): one variable law. An even count of four
//!   or more is one `(tangency weight, radius)` pair per group, in group
//!   order, where the fillet has that many groups. Where each set record
//!   links its own holders and group, each set's lanes are its own law.
//! - **A chamfer**: one positive lane is an equal distance, two are the two
//!   distances (first face, second face). They apply to the one group, or
//!   to the one group of edges among face groups.
//! - **A full round** fillet has no lanes: one group of role 4 (the set
//!   input's `u32` after `ref 2DF7DA30 | u32 0`, [`super::set_selects`])
//!   with one face member, the face the round takes away. The set is a
//!   `FullRoundFilletEdgeSet` whose one edge input is that face; the input
//!   finder ([`crate::inputs`]) turns it into the face's two side edges by
//!   the history step.
//!
//! A form that does not hold (a lane that does not read, ordinals that
//! repeat, a size that is not positive) gives no sets: the item stays as
//! the decoder left it before.

use super::super::classes::*;
use super::super::decode::TimelineEntry;
use super::super::ir::*;
use super::super::stream::{Segment, f64_at, header_end, u32_at};
use super::{Builder, inputs_of, member_input, set_selects, tail_inputs};

/// One fixed scalar lane: its holder, owner-local ordinal and value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lane {
    pub holder: u64,
    pub ordinal: u32,
    pub value: f64,
}

/// The lane of a parameter holder of `scope` ([`Lane`]); `None` when the
/// record is no such lane.
pub(super) fn lane(seg: &Segment, holder: u64, scope: u64) -> Option<Lane> {
    if seg.guid_of(holder) != Some(PARAMETER_HOLDER) {
        return None;
    }
    let d = seg.data_of(holder);
    let p = header_end(d)?;
    if d.get(p) != Some(&1) || u32_at(d, p + 1) != Some(1) {
        return None;
    }
    let r = seg.ref_at(d, p + 5)?;
    if r.id != scope {
        return None;
    }
    let ordinal = u32_at(d, r.end)?;
    let e = r.end + 4;
    let value = match *d.get(e)? {
        0 => f64_at(d, e + 1)?,
        1 if u32_at(d, e + 1) == Some(0) => f64_at(d, e + 5)?,
        _ => return None,
    };
    value.is_finite().then_some(Lane {
        holder,
        ordinal,
        value,
    })
}

/// The lanes of `holders` in owner-local ordinal order; `None` unless
/// every one reads and no ordinal repeats.
pub(super) fn ordered_lanes(seg: &Segment, scope: u64, holders: &[u64]) -> Option<Vec<Lane>> {
    let mut lanes: Vec<Lane> = holders
        .iter()
        .map(|&h| lane(seg, h, scope))
        .collect::<Option<_>>()?;
    lanes.sort_by_key(|l| l.ordinal);
    if lanes.windows(2).any(|w| w[0].ordinal == w[1].ordinal) {
        return None;
    }
    Some(lanes)
}

/// A length lane as a size without a parameter: its value (cm) with the
/// unit the import reads lengths in.
pub(super) fn length_ref(cm: f64) -> Reference {
    let mm = (cm * 10.0 * 1e9).round() / 1e9;
    Reference::Parameter(ParameterRef {
        expression: Some(format!("{mm} mm")),
        value: Some(cm),
        unit: Some("mm".to_owned()),
        ..ParameterRef::default()
    })
}

/// A plain-number lane (a tangency weight, a position along the edges).
pub(super) fn number_ref(v: f64) -> Reference {
    let shown = (v * 1e12).round() / 1e12;
    Reference::Parameter(ParameterRef {
        expression: Some(format!("{shown}")),
        value: Some(v),
        unit: Some(String::new()),
        ..ParameterRef::default()
    })
}

/// A fillet set's size from its lanes' values in ordinal order: one radius;
/// a tangency weight and a radius; or a tangency weight, start and end
/// radii and intermediate `(radius, position)` pairs. `None` for another
/// count or a value out of its range.
pub(super) fn fillet_law(values: &[f64]) -> Option<EdgeSet> {
    let mut s = EdgeSet::default();
    match values {
        [] => return None,
        [r] => {
            if *r <= 0.0 {
                return None;
            }
            s.edge_set_type = Some("ConstantRadiusFilletEdgeSet".to_owned());
            s.radius = Some(length_ref(*r));
        }
        [w, r] => {
            if *w <= 0.0 || *r <= 0.0 {
                return None;
            }
            s.edge_set_type = Some("ConstantRadiusFilletEdgeSet".to_owned());
            s.tangency_weight = Some(number_ref(*w));
            s.radius = Some(length_ref(*r));
        }
        [w, start, end, mids @ ..] if mids.len().is_multiple_of(2) => {
            if *w <= 0.0 || *start < 0.0 || *end < 0.0 {
                return None;
            }
            let pairs: Vec<(f64, f64)> = mids.chunks(2).map(|c| (c[0], c[1])).collect();
            let mut last = 0.0;
            for &(r, t) in &pairs {
                if r < 0.0 || t <= last || t >= 1.0 {
                    return None;
                }
                last = t;
            }
            let positive = *start > 0.0 || *end > 0.0 || pairs.iter().any(|(r, _)| *r > 0.0);
            if !positive {
                return None;
            }
            s.edge_set_type = Some("VariableRadiusFilletEdgeSet".to_owned());
            s.tangency_weight = Some(number_ref(*w));
            s.start_radius = Some(length_ref(*start));
            s.end_radius = Some(length_ref(*end));
            if !pairs.is_empty() {
                s.mid_radii = Some(pairs.iter().map(|(r, _)| length_ref(*r)).collect());
                s.mid_positions = Some(pairs.iter().map(|(_, t)| number_ref(*t)).collect());
            }
        }
        _ => return None,
    }
    Some(s)
}

/// One construction-operand group of a fillet's or chamfer's input list:
/// what its set input selects ([`set_selects`]) and its members (`None`
/// when one of them does not decode).
struct Operands {
    selects: Option<u32>,
    members: Option<Vec<Reference>>,
}

/// The groups of an item's input list, without their holders.
fn operand_groups(seg: &Segment, inputs: &[Option<u64>]) -> Vec<Operands> {
    let mut groups: Vec<Operands> = Vec::new();
    for &i in inputs.iter().flatten() {
        match seg.guid_of(i) {
            Some(BODY_INPUT) => groups.push(Operands {
                selects: set_selects(seg, i),
                members: Some(Vec::new()),
            }),
            Some(FACE_REF) => {
                if let Some(g) = groups.last_mut() {
                    // (A face the next group's edges repeat.)
                    if g.selects == Some(9) {
                        continue;
                    }
                    // (A member that does not decode is kept, marked:
                    // mitcad#4386.)
                    let entity = member_input(seg, i);
                    if let Some(v) = g.members.as_mut() {
                        v.push(entity);
                    }
                }
            }
            _ => {}
        }
    }
    groups.retain(|g| g.selects != Some(9));
    groups
}

/// The sets of a fixed fillet: each with the holders of its lanes (none
/// for a full round).
pub(super) type FixedSets = Vec<(EdgeSet, Vec<u64>)>;

impl Builder<'_> {
    /// The input list of an item (the common tail's).
    fn tail_list(&self, it: &TimelineEntry) -> Option<Vec<Option<u64>>> {
        let tail = it.tail.as_ref()?;
        tail_inputs(self.seg, self.seg.data_of(it.id), tail.start)
    }

    /// The parameter holders of an item and of its set records (`set`:
    /// their class), once each, in order.
    fn scope_holders(&self, fid: u64, set: &str) -> Vec<u64> {
        let seg = self.seg;
        let mut out = inputs_of(seg, fid, PARAMETER_HOLDER);
        for record in inputs_of(seg, fid, set) {
            for h in inputs_of(seg, record, PARAMETER_HOLDER) {
                if !out.contains(&h) {
                    out.push(h);
                }
            }
        }
        out
    }

    /// The sets of a fillet whose sizes no parameter holds (the caller
    /// checks that none does): by its fixed scalar lanes, or a full round.
    pub(super) fn fixed_fillet_sets(&self, it: &TimelineEntry) -> Option<FixedSets> {
        let seg = self.seg;
        let fid = it.id;
        let inputs = self.tail_list(it)?;
        let groups = operand_groups(seg, &inputs);
        let holders = self.scope_holders(fid, FILLET_SET);
        // A full round: one role-4 group of one face, no lanes.
        if holders.is_empty() {
            let [g] = groups.as_slice() else {
                return None;
            };
            if g.selects != Some(4) {
                return None;
            }
            let [face @ Reference::Face(_)] = g.members.as_deref()? else {
                return None;
            };
            let set = EdgeSet {
                edge_set_type: Some("FullRoundFilletEdgeSet".to_owned()),
                edges: Some(vec![face.clone()]),
                ..EdgeSet::default()
            };
            return Some(vec![(set, Vec::new())]);
        }
        let lanes = ordered_lanes(seg, fid, &holders)?;
        // Each set record with its own lanes and its own group.
        let records: Vec<Vec<u64>> = inputs_of(seg, fid, FILLET_SET)
            .into_iter()
            .map(|record| inputs_of(seg, record, PARAMETER_HOLDER))
            .collect();
        if records.len() > 1 && records.iter().all(|own| !own.is_empty()) {
            let mut sets = Vec::new();
            let mut used = 0;
            for own in records {
                let mine = ordered_lanes(seg, fid, &own)?;
                used += mine.len();
                let values: Vec<f64> = mine.iter().map(|l| l.value).collect();
                let mut set = fillet_law(&values)?;
                set.edges = self.linked_set_edges(it, *own.first()?);
                sets.push((set, own));
            }
            return (used == lanes.len()).then_some(sets);
        }
        let selections: Vec<&Operands> = groups
            .iter()
            .filter(|g| matches!(g.selects, Some(8 | 16)))
            .collect();
        let values: Vec<f64> = lanes.iter().map(|l| l.value).collect();
        let all: Vec<u64> = lanes.iter().map(|l| l.holder).collect();
        let members = |g: &Operands| g.members.clone().filter(|m| !m.is_empty());
        // One group, or the edge group and the face group of one set: one
        // law for both.
        let one_set = match selections.as_slice() {
            [g] => Some(members(g)),
            [a, b] if a.selects == Some(8) && b.selects == Some(16) => {
                Some(members(a).zip(members(b)).map(|(mut x, y)| {
                    x.extend(y);
                    x
                }))
            }
            _ => None,
        };
        if !values.len().is_multiple_of(2) || values.len() == 2 {
            let edges = one_set?;
            let mut set = fillet_law(&values)?;
            set.edges = edges;
            return Some(vec![(set, all)]);
        }
        // Even: a `(tangency weight, radius)` pair a group, in group order.
        if selections.len() * 2 != values.len() {
            return None;
        }
        selections
            .iter()
            .zip(lanes.chunks(2))
            .map(|(g, pair)| {
                let mut set = fillet_law(&[pair[0].value, pair[1].value])?;
                set.edges = members(g);
                Some((set, vec![pair[0].holder, pair[1].holder]))
            })
            .collect()
    }

    /// A chamfer whose sizes no parameter holds (the caller checks that
    /// none does): its type, its one set and the holders of its lanes.
    pub(super) fn fixed_chamfer_set(
        &self,
        it: &TimelineEntry,
    ) -> Option<(&'static str, EdgeSet, Vec<u64>)> {
        let seg = self.seg;
        let fid = it.id;
        let holders = self.scope_holders(fid, CHAMFER_SET);
        let lanes = ordered_lanes(seg, fid, &holders)?;
        if lanes.iter().any(|l| l.value <= 0.0) {
            return None;
        }
        let inputs = self.tail_list(it)?;
        let groups = operand_groups(seg, &inputs);
        let group = match groups.as_slice() {
            [g] => g,
            _ => {
                let mut edges = groups.iter().filter(|g| g.selects == Some(8));
                match (edges.next(), edges.next()) {
                    (Some(g), None) => g,
                    _ => return None,
                }
            }
        };
        let edges = group.members.clone().filter(|m| !m.is_empty());
        let all: Vec<u64> = lanes.iter().map(|l| l.holder).collect();
        match lanes.as_slice() {
            [d] => Some((
                "EqualDistanceChamferType",
                EdgeSet {
                    distance: Some(length_ref(d.value)),
                    edges,
                    ..EdgeSet::default()
                },
                all,
            )),
            [a, b] => Some((
                "TwoDistancesChamferType",
                EdgeSet {
                    distance_one: Some(length_ref(a.value)),
                    distance_two: Some(length_ref(b.value)),
                    edges,
                    ..EdgeSet::default()
                },
                all,
            )),
            _ => None,
        }
    }
}
