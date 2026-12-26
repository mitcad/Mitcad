// SPDX-License-Identifier: MIT
//! The edges of fillets and chamfers that the decoder had no state of the
//! file's history to look for in, found on the replay by their names
//! (mitcad#4003).
//!
//! A design kept without ASM history (saved with its timeline marker early)
//! names the edge of a fillet or chamfer after the marker by its two faces,
//! each by the tag the operation that made the face chose and that
//! operation's number. No state of the file holds those faces, so the
//! decoder cannot say which they are; the input also stores the edge's
//! curve, by which the import finds most such edges (mitcad#3987). That
//! curve is the one the item had when it was last computed: where the
//! design was edited before the marker afterwards (a sketch's dimension
//! changed), it no longer lies on the replay's body, while the faces the
//! names give still meet there.
//!
//! The names are then read against the replay itself. Every such input
//! whose stored curve does find one edge (an earlier item's, found when it
//! was replayed, or another item's whose curve lies on the replay's body as
//! it is now) pairs its two names with that edge's two faces. Together
//! these pairs tell which replay face a name is: the face every pair of the
//! name agrees on, or the other face of a pair whose first name is known.
//! An edge is found where each of its names is a known face, or one is and
//! the other is a face of the operation's feature that no other name is,
//! and exactly one edge of the replay lies between such faces. Anything
//! else (a name of two faces, two edges) leaves the input not found, as
//! before.

use std::collections::BTreeMap;

use mitcad_dump::{Detail, EntityName, Fingerprint, Reference, TimelineItem};
use mitcad_model::{BodyUid, EdgeName, FaceName, FeatureUid};

/// One face's name in the file: the tag the operation that made it chose,
/// and the numbers of the operations that made and changed it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FileFace {
    pub(crate) tag: String,
    pub(crate) ops: Vec<i64>,
}

impl FileFace {
    pub(crate) fn of(name: &EntityName) -> Option<Self> {
        (!name.ops.is_empty()).then(|| FileFace {
            tag: name.tag.clone(),
            ops: name.ops.clone(),
        })
    }

    /// The operation that made the face.
    fn op(&self) -> i64 {
        self.ops[0]
    }
}

/// An edge input's two faces along it, each by its one name. None where an
/// entity has no name or several (a face split or merged), or both are the
/// same name.
pub(crate) fn faces_of(fp: &Fingerprint) -> Option<[FileFace; 2]> {
    let entities = fp.f3d.as_ref()?.entities.as_ref()?;
    let one = |names: &Vec<EntityName>| match names.as_slice() {
        [name] => FileFace::of(name),
        _ => None,
    };
    let (a, b) = (one(entities.first()?)?, one(entities.get(1)?)?);
    (a != b).then_some([a, b])
}

/// Whether the decoder had no state to look for the input in (its
/// `_f3d.found`, `mitcad_f3d_design::inputs::found_in_no_state`).
pub(crate) fn in_no_state(fp: &Fingerprint) -> bool {
    fp.f3d
        .as_ref()
        .and_then(|f| f.found.as_deref())
        .is_some_and(mitcad_f3d_design::inputs::found_in_no_state)
}

/// An edge input found on the replay: its two names and the two faces of
/// the replay's edge (in either order).
#[derive(Clone, Debug)]
pub(crate) struct Pair {
    pub(crate) names: [FileFace; 2],
    pub(crate) faces: [FaceName; 2],
}

impl Pair {
    /// The pair of a found input: None where the input has no two names or
    /// the edge lies between a face and itself.
    pub(crate) fn of(fp: &Fingerprint, edge: &EdgeName) -> Option<Self> {
        let faces = edge.faces().clone();
        (faces[0] != faces[1]).then_some(Pair {
            names: faces_of(fp)?,
            faces,
        })
    }
}

/// The pairs learned from the inputs found so far ([`Pair`]), kept for the
/// later items of the import.
#[derive(Debug, Default)]
pub(crate) struct Learned(Vec<Pair>);

impl Learned {
    /// Keeps a found input's pair (once per pair of names).
    pub(crate) fn add(&mut self, pair: Pair) {
        if !self.0.iter().any(|p| p.names == pair.names) {
            self.0.push(pair);
        }
    }

    pub(crate) fn pairs(&self) -> &[Pair] {
        &self.0
    }
}

/// The fillet and chamfer edge inputs of the design's timeline that the
/// decoder found in no state.
pub(crate) fn unstated_inputs(items: &[TimelineItem]) -> impl Iterator<Item = &Fingerprint> {
    items
        .iter()
        .filter_map(|item| match &item.detail {
            Some(Detail::Fillet(d)) => d.edge_sets.as_ref(),
            Some(Detail::Chamfer(d)) => d.edge_sets.as_ref(),
            _ => None,
        })
        .flatten()
        .flat_map(|set| set.edges.iter().flatten())
        .filter_map(|r| match r {
            Reference::Edge(fp) if in_no_state(fp) => Some(&**fp),
            _ => None,
        })
}

/// Which replay face each name of the pairs is: the face all pairs of the
/// name agree on, or the other face of a pair whose other name is known,
/// until nothing changes. A name no pair settles is left out. None where
/// the pairs contradict each other (a name with no face left, two names of
/// one face).
pub(crate) fn solve(pairs: &[Pair]) -> Option<BTreeMap<FileFace, FaceName>> {
    // The faces each name may be.
    let mut may: BTreeMap<FileFace, Vec<FaceName>> = BTreeMap::new();
    for pair in pairs {
        for name in &pair.names {
            match may.get_mut(name) {
                Some(faces) => faces.retain(|f| pair.faces.contains(f)),
                None => {
                    may.insert(name.clone(), pair.faces.to_vec());
                }
            }
        }
    }
    let mut known: BTreeMap<FileFace, FaceName> = BTreeMap::new();
    loop {
        let mut changed = false;
        // A pair with one name known: the other is the other face.
        for pair in pairs {
            for (i, name) in pair.names.iter().enumerate() {
                let Some(face) = known.get(name) else {
                    continue;
                };
                let k = pair.faces.iter().position(|f| f == face)?;
                let other = &pair.faces[1 - k];
                let faces = may.get_mut(&pair.names[1 - i])?;
                let before = faces.len();
                faces.retain(|f| f == other);
                changed |= faces.len() != before;
            }
        }
        // A face known for one name is no other name's.
        for (name, faces) in &mut may {
            if known.contains_key(name) {
                continue;
            }
            let before = faces.len();
            faces.retain(|f| !known.values().any(|k| k == f));
            changed |= faces.len() != before;
        }
        for (name, faces) in &may {
            match faces.as_slice() {
                [] => return None,
                [face] if !known.contains_key(name) => {
                    if known.values().any(|k| k == face) {
                        return None;
                    }
                    known.insert(name.clone(), face.clone());
                    changed = true;
                }
                [face] if known.get(name) != Some(face) => return None,
                _ => {}
            }
        }
        if !changed {
            return Some(known);
        }
    }
}

/// The feature that made the faces of an operation: the feature of the
/// known faces its names give (all the same), else `by_item`'s (the item
/// whose result the operation is).
pub(crate) fn feature_of_op(
    known: &BTreeMap<FileFace, FaceName>,
    op: i64,
    by_item: impl Fn(i64) -> Option<FeatureUid>,
) -> Option<FeatureUid> {
    let mut features = known
        .iter()
        .filter(|(name, _)| name.op() == op)
        .map(|(_, face)| face.feature);
    match features.next() {
        Some(first) => features.all(|f| f == first).then_some(first),
        None => by_item(op),
    }
}

/// The one replay edge between the faces the two names give: a known name
/// is its face, an unknown one any face of its operation's feature
/// (`feature`) that no known name is. Where the operation's feature is not
/// known either (the file keeps no result number for a rolled-back item),
/// the unknown name is a face that carries the input's stored curve
/// (`carrying`: the curve lies on its surface), that no known name is, and
/// whose feature is no other operation's that known names give. At least
/// one name must be known. The indices of the edge in `edges`: one edge,
/// or the pieces of one closed edge where the replay splits it (several
/// edges between the same two faces of one body that `one_loop` says join
/// into one closed loop, and the caller's input is a closed edge); None
/// where no edge lies between such faces, or edges that are not one.
pub(crate) fn edge_between(
    edges: &[(BodyUid, &EdgeName)],
    names: &[FileFace; 2],
    known: &BTreeMap<FileFace, FaceName>,
    feature: impl Fn(i64) -> Option<FeatureUid>,
    carrying: &dyn Fn(&FaceName) -> bool,
    one_loop: &dyn Fn(&[usize]) -> bool,
) -> Option<Vec<usize>> {
    enum Side<'a> {
        Face(&'a FaceName),
        Of(FeatureUid),
        Carrying(i64),
    }
    let side = |name: &FileFace| match known.get(name) {
        Some(face) => Side::Face(face),
        None => match feature(name.op()) {
            Some(f) => Side::Of(f),
            None => Side::Carrying(name.op()),
        },
    };
    let sides = [side(&names[0]), side(&names[1])];
    if !sides.iter().any(|s| matches!(s, Side::Face(_))) {
        return None;
    }
    let unknown = |face: &FaceName| !known.values().any(|k| k == face);
    let is = |side: &Side<'_>, face: &FaceName| match side {
        Side::Face(f) => *f == face,
        Side::Of(feature) => face.feature == *feature && unknown(face),
        Side::Carrying(op) => {
            carrying(face)
                && unknown(face)
                && !known
                    .iter()
                    .any(|(name, k)| name.op() != *op && k.feature == face.feature)
        }
    };
    let found: Vec<usize> = edges
        .iter()
        .enumerate()
        .filter(|(_, (_, edge))| {
            let [a, b] = edge.faces();
            a != b
                && ((is(&sides[0], a) && is(&sides[1], b))
                    || (is(&sides[0], b) && is(&sides[1], a)))
        })
        .map(|(k, _)| k)
        .collect();
    match found.as_slice() {
        [] => None,
        [_] => Some(found),
        // Pieces of one closed edge: the same two faces, one body, one loop.
        [first, rest @ ..] => {
            let (body, faces) = (edges[*first].0, edges[*first].1.faces());
            (rest
                .iter()
                .all(|&k| edges[k].0 == body && edges[k].1.faces() == faces)
                && one_loop(&found))
            .then_some(found)
        }
    }
}

/// Whether edges given by their ends (mm) join into one closed loop: each
/// end meets exactly one end of another edge (within `tolerance`), and all
/// are linked. Fewer than two edges are no loop of pieces.
pub(crate) fn one_loop(ends: &[[mitcad_dump::Vec3; 2]], tolerance: f64) -> bool {
    let n = ends.len();
    if n < 2 {
        return false;
    }
    let near = |p: mitcad_dump::Vec3, q: mitcad_dump::Vec3| {
        (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt() <= tolerance
    };
    // The edge each end meets.
    let mut next: Vec<[usize; 2]> = Vec::with_capacity(n);
    for (i, e) in ends.iter().enumerate() {
        let mut meets = [0; 2];
        for (s, p) in e.iter().enumerate() {
            let at: Vec<usize> = (0..n)
                .filter(|&j| j != i && ends[j].iter().any(|q| near(*p, *q)))
                .collect();
            let [j] = at[..] else {
                return false;
            };
            meets[s] = j;
        }
        next.push(meets);
    }
    // Linked: walking from the first edge reaches every edge.
    let mut seen = vec![false; n];
    let mut stack = vec![0];
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            stack.extend(next[i]);
        }
    }
    seen.into_iter().all(|s| s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_of_a_closed_edge_join_into_one_loop() {
        let (p, q) = ([1.0, 0.0, 5.0], [-1.0, 0.0, 5.0]);
        // Two halves of a circle.
        assert!(one_loop(&[[p, q], [q, p]], 1e-3));
        assert!(one_loop(&[[p, q], [p, q]], 1e-3));
        // An open chain, a single edge, two separate loops.
        let r = [0.0, 1.0, 5.0];
        assert!(!one_loop(&[[p, q], [q, r]], 1e-3));
        assert!(!one_loop(&[[p, p]], 1e-3));
        let (s, t) = ([5.0, 0.0, 0.0], [6.0, 0.0, 0.0]);
        assert!(!one_loop(&[[p, q], [q, p], [s, t], [t, s]], 1e-3));
    }

    fn name(tag: &str) -> FileFace {
        FileFace {
            tag: tag.to_owned(),
            ops: vec![301],
        }
    }

    fn face(feature: &str, role: &str) -> FaceName {
        FaceName::new(feature.parse().unwrap(), role, None)
    }

    fn pair(a: &str, b: &str, fa: &FaceName, fb: &FaceName) -> Pair {
        Pair {
            names: [name(a), name(b)],
            faces: [fa.clone(), fb.clone()],
        }
    }

    #[test]
    fn names_are_settled_by_the_faces_their_pairs_share() {
        // A revolution's sides along its profile, the file's tags 3, 4, 5,
        // 6 for the replay's faces a, b, c, d; the edges between 3 and 4,
        // 4 and 5, 5 and 6 found by their curves.
        let [a, b, c, d] = ["a", "b", "c", "d"].map(|r| face("F2", r));
        let pairs = [
            pair("4", "5", &b, &c),
            pair("5", "6", &c, &d),
            pair("3", "4", &a, &b),
        ];
        let known = solve(&pairs).unwrap();
        assert_eq!(known.get(&name("3")), Some(&a));
        assert_eq!(known.get(&name("4")), Some(&b));
        assert_eq!(known.get(&name("5")), Some(&c));
        assert_eq!(known.get(&name("6")), Some(&d));
        // One pair alone settles nothing.
        assert!(solve(&pairs[..1]).unwrap().is_empty());
        // Pairs that contradict each other settle nothing either.
        let wrong = [pair("4", "5", &b, &c), pair("4", "6", &a, &d)];
        assert_eq!(solve(&wrong), None);
    }

    #[test]
    fn an_edge_is_found_between_a_known_face_and_the_one_unknown_face_of_its_feature() {
        let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(|r| face("F2", r));
        let hole = face("F8", "side");
        let pairs = [
            pair("4", "5", &b, &c),
            pair("5", "6", &c, &d),
            pair("3", "4", &a, &b),
        ];
        let known = solve(&pairs).unwrap();
        let names = [
            EdgeName::new(a.clone(), b.clone()),
            EdgeName::new(b.clone(), c.clone()),
            EdgeName::new(c.clone(), d.clone()),
            EdgeName::new(d.clone(), e.clone()),
            EdgeName::new(e.clone(), hole.clone()),
            EdgeName::new(a.clone(), hole.clone()),
        ];
        let body: BodyUid = "F2.b0".parse().unwrap();
        let edges: Vec<(BodyUid, &EdgeName)> = names.iter().map(|n| (body, n)).collect();
        let f2: FeatureUid = "F2".parse().unwrap();
        let f8: FeatureUid = "F8".parse().unwrap();
        let by_item = |op: i64| match op {
            307 => Some(f8),
            _ => None,
        };
        let feature = |op: i64| feature_of_op(&known, op, by_item);
        assert_eq!(feature(301), Some(f2));
        assert_eq!(feature(307), Some(f8));
        let none = |_: &FaceName| false;
        let no_loop = |_: &[usize]| false;
        let find = |names: [FileFace; 2],
                    carrying: &dyn Fn(&FaceName) -> bool,
                    one_loop: &dyn Fn(&[usize]) -> bool| {
            edge_between(&edges, &names, &known, feature, carrying, one_loop)
        };
        // 6 and 7: d's edge to the one face of F2 no name is (e).
        assert_eq!(find([name("6"), name("7")], &none, &no_loop), Some(vec![3]));
        // Both known: the edge between them.
        assert_eq!(find([name("5"), name("4")], &none, &no_loop), Some(vec![1]));
        // 3 and the hole's side: a's edge to F8's face.
        let side = FileFace {
            tag: "3".to_owned(),
            ops: vec![307],
        };
        assert_eq!(
            find([name("3"), side.clone()], &none, &no_loop),
            Some(vec![5])
        );
        // Two unknown names: not found.
        assert_eq!(find([name("7"), side], &none, &no_loop), None);
        // An operation whose feature is not known: not found, unless a face
        // carries the input's stored curve.
        let other = FileFace {
            tag: "3".to_owned(),
            ops: vec![999],
        };
        assert_eq!(find([name("6"), other.clone()], &none, &no_loop), None);
        let on_hole = |f: &FaceName| *f == hole;
        assert_eq!(
            find([name("3"), other.clone()], &on_hole, &no_loop),
            Some(vec![5])
        );
        // A face of another operation's feature does not carry its name.
        let on_e = |f: &FaceName| *f == e;
        assert_eq!(find([name("6"), other], &on_e, &no_loop), None);
        // Two edges between the faces: the pieces of one closed edge where
        // they join into one loop, else not found.
        let twice = [
            EdgeName::new(d.clone(), e.clone()),
            EdgeName::new(d.clone(), e.clone()).with_index(1),
        ];
        let edges: Vec<(BodyUid, &EdgeName)> = twice.iter().map(|n| (body, n)).collect();
        let names = [name("6"), name("7")];
        assert_eq!(
            edge_between(&edges, &names, &known, feature, &none, &no_loop),
            None
        );
        let one_loop = |pieces: &[usize]| pieces == [0, 1];
        assert_eq!(
            edge_between(&edges, &names, &known, feature, &none, &one_loop),
            Some(vec![0, 1])
        );
        // Not when they are on two bodies.
        let other_body: BodyUid = "F2.b1".parse().unwrap();
        let edges = [(body, &twice[0]), (other_body, &twice[1])];
        assert_eq!(
            edge_between(&edges, &names, &known, feature, &none, &one_loop),
            None
        );
    }
}
