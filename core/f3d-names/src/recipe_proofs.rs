// SPDX-License-Identifier: MIT
//! The fallback proofs of a fillet's or chamfer's edge input whose recipe
//! program does not decode as the standard structured tail (mitcad#4386;
//! the rules as the cadmpeg format description gives them, CC BY 4.0,
//! attributed to the cadmpeg project).
//!
//! They work on the item's history step (the state before the item and
//! the item's state, [`StepTopology`]): the edges before the item that the
//! step **deleted** (its state no longer has them) and those it **changed**
//! (deleted, or kept under a new revision: the entity's record at the two
//! states differs), and each face's loops with their edges in coedge
//! order. An edge's **incidences** are, for each coedge of it, the edge
//! count of its loop and its zero-based ordinal there.
//!
//! - Each prefix reference of the recipe (an entity of its names) names
//!   faces before the item ([`reference_faces`]); its **changed
//!   reference-edge set** is the changed edges of their loops.
//! - The program's topology entries ([`crate::recipe_program`]) with equal
//!   selectors belong together; a selector's **boundary-count set** is the
//!   changed edges with a loop of each of its entries' counts, its
//!   **incidence set** (only where every triplet of it names an edge) the
//!   changed edges with an incidence for each count and ordinal its
//!   triplets name. A triplet's **historical set** is the changed edges at
//!   its ordinal in a loop of its entry's count.
//!
//! The six proofs, each over the nonempty changed reference-edge sets `R`:
//!
//! 1. reference: the intersection of `R`, at least two sets;
//! 2. incidence: every selector's incidence set and `R`;
//! 3. cardinality: every selector's boundary-count set and `R`;
//! 4. common triplet: the historical sets of every entry whose two
//!    triplets name one edge, and `R`;
//! 5. cross-clause triplet: per selector of the first two sides, the first
//!    triplets of both sides as one pair and the second triplets as
//!    another (each pair the intersection of its two historical sets), the
//!    nonempty pairs and `R`;
//! 6. deleted triplet: every historical set together, with the deleted
//!    edges; where `R` share edges, the edge must be one of them.
//!
//! A proof resolves when its intersection holds exactly one edge. Every
//! resolving proof must name the same edge ([`prove`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mitcad_asm::ids::IdSet;
use mitcad_dump::EntityName;

use super::recipe_program::{Entry, Program};
use super::{NamedState, Walker};

/// Why [`prove`] gives no edge: no proof resolves, ...
pub const NO_PROOF: &str = "no proof of the edge recipe's topology names one edge";
/// ... or two name different edges.
pub const PROOFS_DISAGREE: &str = "the proofs of the edge recipe's topology name different edges";

/// The history step as the proofs read it (edges are indices into the
/// edges of the state before the item, faces into its faces).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepTopology {
    /// Each face's loops, each its edges in coedge order from the loop's
    /// first coedge.
    pub loops: Vec<Vec<Vec<usize>>>,
    /// The edges the item's state no longer has.
    pub deleted: BTreeSet<usize>,
    /// The deleted edges and those the step gave a new revision.
    pub changed: BTreeSet<usize>,
}

/// A fallback proof ([`prove`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    Reference,
    Incidence,
    Cardinality,
    CommonTriplet,
    CrossClause,
    DeletedTriplet,
}

impl Proof {
    /// The proof's name as the input's note gives it.
    pub fn name(self) -> &'static str {
        match self {
            Proof::Reference => "reference",
            Proof::Incidence => "incidence",
            Proof::Cardinality => "cardinality",
            Proof::CommonTriplet => "common-triplet",
            Proof::CrossClause => "cross-clause triplet",
            Proof::DeletedTriplet => "deleted-triplet",
        }
    }
}

/// The edge the proofs name and the proofs that name it, in the order of
/// [`Proof`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proven {
    pub edge: usize,
    pub proofs: Vec<Proof>,
}

type Edges = BTreeSet<usize>;

/// The one edge of a set.
fn single(set: &Edges) -> Option<usize> {
    match set.len() {
        1 => set.first().copied(),
        _ => None,
    }
}

/// The intersection of every set and `rest` (`None` without sets).
fn intersection<'s>(sets: impl IntoIterator<Item = &'s Edges>, rest: &'s [Edges]) -> Option<Edges> {
    let mut it = sets.into_iter();
    let first = it.next()?.clone();
    let all = it.chain(rest).fold(first, |acc, s| &acc & s);
    Some(all)
}

/// The edge of an input whose recipe program does not decode as the
/// standard structured tail: `references` are the faces before the item
/// each prefix reference names ([`reference_faces`]), `program` the
/// program read otherwise ([`crate::recipe_program::decode`]; `None` where
/// none reads: only the reference proof applies). `Err` says why there is
/// none ([`NO_PROOF`], [`PROOFS_DISAGREE`]).
pub fn prove(
    step: &StepTopology,
    references: &[BTreeSet<usize>],
    program: Option<&Program>,
) -> Result<Proven, String> {
    // Each edge's incidences: (its loop's edge count, its ordinal there).
    let mut incidences: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for loops in &step.loops {
        for lp in loops {
            for (k, &e) in lp.iter().enumerate() {
                incidences.entry(e).or_default().push((lp.len(), k));
            }
        }
    }
    let incident = |e: usize, count: usize, ordinal: usize| {
        incidences
            .get(&e)
            .is_some_and(|v| v.contains(&(count, ordinal)))
    };
    let has_count = |e: usize, count: usize| {
        incidences
            .get(&e)
            .is_some_and(|v| v.iter().any(|&(c, _)| c == count))
    };
    // A triplet's historical set.
    let at = |count: usize, ordinal: usize| -> Edges {
        step.changed
            .iter()
            .copied()
            .filter(|&e| incident(e, count, ordinal))
            .collect()
    };
    // The nonempty changed reference-edge sets.
    let refs: Vec<Edges> = references
        .iter()
        .map(|faces| {
            faces
                .iter()
                .filter_map(|&f| step.loops.get(f))
                .flatten()
                .flatten()
                .copied()
                .filter(|e| step.changed.contains(e))
                .collect::<Edges>()
        })
        .filter(|s| !s.is_empty())
        .collect();
    let mut hits: Vec<(Proof, usize)> = Vec::new();
    let mut hit = |proof: Proof, set: Option<Edges>| {
        if let Some(e) = set.as_ref().and_then(single) {
            hits.push((proof, e));
        }
    };
    if refs.len() >= 2 {
        hit(Proof::Reference, intersection(&refs, &[]));
    }
    if let Some(program) = program {
        // (side, entry) of every entry, and by selector.
        let entries: Vec<(usize, &Entry)> = program
            .sides
            .iter()
            .enumerate()
            .flat_map(|(k, s)| s.entries.iter().map(move |e| (k, e)))
            .collect();
        let mut selectors: BTreeMap<i32, Vec<(usize, &Entry)>> = BTreeMap::new();
        for &(k, e) in &entries {
            selectors.entry(e.selector).or_default().push((k, e));
        }
        let mut counts_sets = Vec::new();
        let mut incidence_sets = Vec::new();
        for list in selectors.values() {
            let Some(counts) = list
                .iter()
                .map(|(_, e)| e.loop_edges())
                .collect::<Option<Vec<usize>>>()
            else {
                continue;
            };
            counts_sets.push(
                step.changed
                    .iter()
                    .copied()
                    .filter(|&e| counts.iter().all(|&c| has_count(e, c)))
                    .collect::<Edges>(),
            );
            // Every triplet must name an edge for an incidence set.
            let named: Option<Vec<(usize, usize)>> = list
                .iter()
                .flat_map(|(_, e)| {
                    let count = e.loop_edges();
                    e.edges().into_iter().map(move |o| Some((count?, o?)))
                })
                .collect();
            if let Some(named) = named {
                incidence_sets.push(
                    step.changed
                        .iter()
                        .copied()
                        .filter(|&e| named.iter().all(|&(c, o)| incident(e, c, o)))
                        .collect::<Edges>(),
                );
            }
        }
        hit(Proof::Incidence, intersection(&incidence_sets, &refs));
        hit(Proof::Cardinality, intersection(&counts_sets, &refs));
        let common: Vec<Edges> = entries
            .iter()
            .filter_map(|(_, e)| Some(at(e.loop_edges()?, e.common_edge()?)))
            .collect();
        hit(Proof::CommonTriplet, intersection(&common, &refs));
        // Per selector, its entries of the first and the second side: the
        // first triplets one pair, the second ones another.
        let historical =
            |e: &Entry, t: usize| -> Option<Edges> { Some(at(e.loop_edges()?, e.edges()[t]?)) };
        let mut pairs: Vec<Edges> = Vec::new();
        for list in selectors.values() {
            let side = |k: usize| list.iter().find(|(s, _)| *s == k).map(|(_, e)| *e);
            let (Some(a), Some(b)) = (side(0), side(1)) else {
                continue;
            };
            for t in 0..2 {
                if let (Some(x), Some(y)) = (historical(a, t), historical(b, t)) {
                    let pair = &x & &y;
                    if !pair.is_empty() {
                        pairs.push(pair);
                    }
                }
            }
        }
        hit(Proof::CrossClause, intersection(&pairs, &refs));
        // Every triplet's historical edges that the step deleted.
        let named: Edges = entries
            .iter()
            .flat_map(|(_, e)| (0..2).filter_map(move |t| historical(e, t)))
            .flatten()
            .collect();
        if let Some(e) = single(&(&named & &step.deleted)) {
            // Where the reference sets share edges, it must be one.
            if let Some(shared) = intersection(&refs, &[])
                && !shared.is_empty()
                && !shared.contains(&e)
            {
                return Err(PROOFS_DISAGREE.to_owned());
            }
            hits.push((Proof::DeletedTriplet, e));
        }
    }
    let Some(&(_, edge)) = hits.first() else {
        return Err(NO_PROOF.to_owned());
    };
    if hits.iter().any(|&(_, e)| e != edge) {
        return Err(PROOFS_DISAGREE.to_owned());
    }
    Ok(Proven {
        edge,
        proofs: hits.into_iter().map(|(p, _)| p).collect(),
    })
}

/// Each face's loops in a state, each its edges (indices into the
/// state's edges) in coedge order from the loop's first coedge. A loop
/// with a coedge whose edge the state does not list is left empty.
pub fn loops(state: &NamedState) -> Vec<Vec<Vec<usize>>> {
    let w = Walker {
        file: state.file,
        view: state.view.as_ref(),
    };
    let index: HashMap<usize, usize> = state
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.entity, i))
        .collect();
    state
        .faces
        .iter()
        .map(|f| face_loops(&w, f.entity, &index))
        .collect()
}

/// [`loops`] of one face: face (next, loop), loop (next, first coedge),
/// coedge (next, previous, partner, edge).
fn face_loops(w: &Walker, face: usize, index: &HashMap<usize, usize>) -> Vec<Vec<usize>> {
    let Some(mut c) = w.cursor(face) else {
        return Vec::new();
    };
    let _next = w.ptr(&mut c);
    let first_loop = w.ptr(&mut c).flatten();
    w.list(first_loop, "loop")
        .into_iter()
        .map(|lp| {
            let mut out = Vec::new();
            let Some(mut c) = w.cursor(lp) else {
                return out;
            };
            let _next = w.ptr(&mut c);
            let first = w.ptr(&mut c).flatten();
            let mut at = first;
            let mut seen = IdSet::default();
            while let Some(ce) = at {
                if !seen.insert(ce) || w.base_type(ce) != Some("coedge") {
                    break;
                }
                let Some(mut c) = w.cursor(ce) else { break };
                let next = w.ptr(&mut c).flatten();
                let _prev = w.ptr(&mut c);
                let _partner = w.ptr(&mut c);
                let edge = w.ptr(&mut c).flatten().and_then(|e| index.get(&e).copied());
                let Some(edge) = edge else {
                    return Vec::new();
                };
                out.push(edge);
                at = next;
                if at == first {
                    break;
                }
            }
            out
        })
        .collect()
}

/// The step from `before` (the state before the item) to `after` (the
/// item's state), two states of one blob ([`StepTopology`]).
pub fn step_topology(before: &NamedState, after: &NamedState) -> StepTopology {
    let wb = Walker {
        file: before.file,
        view: before.view.as_ref(),
    };
    let wa = Walker {
        file: after.file,
        view: after.view.as_ref(),
    };
    let one_blob = std::ptr::eq(before.file, after.file);
    let kept: HashSet<usize> = after.edges.iter().map(|e| e.entity).collect();
    let mut deleted = BTreeSet::new();
    let mut changed = BTreeSet::new();
    for (i, e) in before.edges.iter().enumerate() {
        if !kept.contains(&e.entity) {
            deleted.insert(i);
            changed.insert(i);
        } else if one_blob && wb.data(e.entity) != wa.data(e.entity) {
            changed.insert(i);
        }
    }
    StepTopology {
        loops: loops(before),
        deleted,
        changed,
    }
}

/// The faces before the item (indices into `before`'s faces) that each
/// prefix reference of a recipe names: those its names name before the
/// item, and the faces of the item's state its names name that are new
/// there, each mapped to the one face before it on its surface (`mapped`:
/// [`crate::transition::mapped_faces`] of the two states' topologies). An entity
/// that names the edge itself (a negative tag) names no face.
pub fn reference_faces(
    before: &NamedState,
    after: &NamedState,
    mapped: &[Option<usize>],
    entities: &[Vec<EntityName>],
) -> Vec<BTreeSet<usize>> {
    let old: HashSet<usize> = before.faces.iter().map(|f| f.entity).collect();
    entities
        .iter()
        .map(|names| {
            if names.iter().any(|n| n.tag.starts_with('-')) {
                return BTreeSet::new();
            }
            let mut faces: BTreeSet<usize> = before.faces_named(names).into_iter().collect();
            for f in after.faces_named(names) {
                if !old.contains(&after.faces[f].entity)
                    && let Some(b) = mapped.get(f).copied().flatten()
                {
                    faces.insert(b);
                }
            }
            faces
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe_program::{Form, Side, Triplet};

    /// Three faces of a block, each one loop of four edges: the top
    /// (edges 0 1 2 3), the front (0 4 5 6) and the right (1 7 8 4). The
    /// step deleted edge 0 (between the top and the front) and changed
    /// edges 1 and 4.
    fn block() -> StepTopology {
        StepTopology {
            loops: vec![
                vec![vec![0, 1, 2, 3]],
                vec![vec![0, 4, 5, 6]],
                vec![vec![1, 7, 8, 4]],
            ],
            deleted: [0].into(),
            changed: [0, 1, 4].into(),
        }
    }

    fn entry(selector: i32, count: i32, a: [i32; 3], b: [i32; 3]) -> Entry {
        Entry {
            selector,
            count,
            triplets: [Triplet(a), Triplet(b)],
        }
    }

    fn program(sides: Vec<Vec<Entry>>) -> Program {
        Program {
            form: Form::Scanned,
            sides: sides
                .into_iter()
                .map(|entries| Side {
                    header: Vec::new(),
                    entries,
                })
                .collect(),
        }
    }

    #[test]
    fn two_references_name_the_edge_their_faces_share() {
        // The top's changed edges 0 1, the front's 0 4: edge 0.
        let refs: Vec<BTreeSet<usize>> = vec![[0].into(), [1].into()];
        let p = prove(&block(), &refs, None).unwrap();
        assert_eq!(p.edge, 0);
        assert_eq!(p.proofs, [Proof::Reference]);
        // One reference alone proves nothing.
        assert_eq!(prove(&block(), &refs[..1], None), Err(NO_PROOF.to_owned()));
    }

    #[test]
    fn the_entries_agree_with_the_references() {
        // One entry: a loop of four, both triplets the edge after vertex 1
        // (ordinal 0): edges 0 (top, front) and 1 (right); with the
        // references only 0.
        let refs: Vec<BTreeSet<usize>> = vec![[0].into(), [1].into()];
        let pr = program(vec![vec![entry(0, 4, [1, 1, 1], [1, 1, 1])]]);
        let p = prove(&block(), &refs, Some(&pr)).unwrap();
        assert_eq!(p.edge, 0);
        assert_eq!(
            p.proofs,
            [
                Proof::Reference,
                Proof::Incidence,
                Proof::Cardinality,
                Proof::CommonTriplet,
                Proof::DeletedTriplet
            ]
        );
    }

    #[test]
    fn the_triplets_of_two_sides_name_an_edge_without_references() {
        // The first side: ordinal 1 of a loop of four (edges 1 and 4); the
        // second: ordinal 3 (edge 4 on the right).
        let pr = program(vec![
            vec![entry(0, 4, [2, 2, 2], [2, 2, 2])],
            vec![entry(0, 4, [4, 4, 4], [4, 4, 4])],
        ]);
        let p = prove(&block(), &[], Some(&pr)).unwrap();
        assert_eq!(p.edge, 4);
        assert_eq!(
            p.proofs,
            [Proof::Incidence, Proof::CommonTriplet, Proof::CrossClause]
        );
    }

    #[test]
    fn proofs_that_name_different_edges_prove_none() {
        // The cross-clause pair names edge 4; another entry's triplets name
        // edges 0 and 1, of which the step deleted 0.
        let pr = program(vec![
            vec![
                entry(0, 4, [2, 2, 2], [2, 2, 2]),
                entry(1, 4, [1, 1, 1], [1, 1, 1]),
            ],
            vec![entry(0, 4, [4, 4, 4], [4, 4, 4])],
        ]);
        assert_eq!(
            prove(&block(), &[], Some(&pr)),
            Err(PROOFS_DISAGREE.to_owned())
        );
        // A deleted edge the references do not hold: the right's changed
        // edges are 1 and 4, the triplets' deleted edge is 0.
        let pr = program(vec![vec![entry(0, 4, [1, 1, 1], [1, 1, 1])]]);
        let refs: Vec<BTreeSet<usize>> = vec![[2].into()];
        assert_eq!(
            prove(&block(), &refs, Some(&pr)),
            Err(PROOFS_DISAGREE.to_owned())
        );
    }

    #[test]
    fn an_underived_triplet_proves_no_incidence() {
        // The first triplet's middle word names no edge: no incidence or
        // common-triplet proof, and the counts alone fit edges 0 1 4. The
        // second names ordinal 0 (edges 0 and 1), of which the step
        // deleted 0.
        let pr = program(vec![vec![entry(0, 4, [1, 7, 1], [1, 1, 1])]]);
        let p = prove(&block(), &[], Some(&pr)).unwrap();
        assert_eq!(p.edge, 0);
        assert_eq!(p.proofs, [Proof::DeletedTriplet]);
        // Without it: nothing.
        let pr = program(vec![vec![entry(0, 4, [1, 7, 1], [2, 9, 2])]]);
        assert_eq!(prove(&block(), &[], Some(&pr)), Err(NO_PROOF.to_owned()));
    }
}
