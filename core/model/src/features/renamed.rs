// SPDX-License-Identifier: MIT
//! Faces, edges and vertices found again after a sketch change renamed
//! them (mitcad#272).
//!
//! A side face is named by its sketch segment: the curve and the curves it
//! ends on (`F3:side(c1[c4,c2])`). When a sketch edit gives the segment
//! another neighbour, the face gets a new name although it is the same
//! face, and every reference to it would fail. Profile regions
//! (`sketch/regions.rs` `best_match`) and face appearances
//! (`document/bodies.rs`) already find such a face again; this module is
//! the one rule for features, used wherever a feature resolves a face,
//! edge or vertex name on a body (`docs/architecture.md`, "Topological
//! naming"):
//!
//! 1. A name that finds what it names is used as it is (a face name
//!    without `#k` finds every piece).
//! 2. A face name that finds no face finds the faces of the same feature
//!    and role whose key has most in common with it ([`likeness`]): a side
//!    face the same own curve and most of its end curves, a region most of
//!    its curves. A reference takes the best match only when it is the
//!    only one; a tie is an error that lists the candidates.
//! 3. An edge name that finds no edge finds its two faces each by rule 2
//!    and takes the edges between them: one with `#k`, all without. Of
//!    tied faces only those that meet the other face count. Where several
//!    edges remain, geometry settles the tie for a reference that reads
//!    only a circular edge's centre and axis (a joint origin): arcs of one
//!    and the same circle give it one frame, and the first is taken
//!    ([`find_edge_on_one_circle`], mitcad#4490), without the warning of
//!    rule 5, as the reference still means that circle (mitcad#4547). A
//!    feature's edge whose name found it on an earlier evaluation keeps
//!    where its middle was then ([`EvalContext::edge_on`], mitcad#4547):
//!    a tie is settled by the candidate whose middle is nearest to it
//!    ([`find_edge_near`]). Any other tie, and one where the nearest are
//!    equally near, is an error that lists the candidates.
//! 4. A vertex finds its faces each by rule 2.
//! 5. The stored name stays as it is; the feature warns that it found the
//!    face, edge or vertex under another name.
//!
//! A modelled thread's pieces are numbered along the thread and counted
//! from each end (mitcad#490, mitcad#1231); a change of the piece count
//! renumbers the first. An edge name between a piece and another face that
//! finds no edge finds the edge between a piece of the same thread and
//! that face ([`thread_edge`]); names in keys take another piece of the
//! same thread as like it ([`nested_likeness`]).
//!
//! A boolean's pieces of a split face are numbered in geometric order
//! (`#k`, `piece_order`); an upstream change that moves them may number
//! them otherwise. An edge name between a piece and another face, both on
//! the body but meeting nowhere, finds the edge between another piece of
//! the same split and that face where exactly one such edge exists
//! ([`piece_edge`], mitcad#3768, mitcad#3771).
//!
//! Where the split that made pieces of a face is made no more, so that its
//! pieces are one face again (the face named without the last piece
//! number), the edges a feature lists between two or more of those pieces
//! and one other face are found as that face's one edge with the other
//! face ([`joined_piece_edges`], mitcad#5129). A single piece's edge stays
//! lost (mitcad#1794): the whole face's edge may run on along pieces the
//! reference did not mean.
//!
//! An edge name that finds nothing by these rules still fails; its error
//! lists a few existing edges that share one of its faces as suggestions
//! (mitcad#1187, [`with_edge_suggestions`]), never taken in its place.

use std::str::FromStr;
use std::sync::Arc;

use super::face_refs::missing_face;
use super::{EvalContext, FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, KernelError};
use crate::topo::{CurveId, EdgeName, FaceName, RoleKey, SegmentKey, TopoName, VertexName};

/// How much a face's name has in common with a reference that names no
/// face, best last: the curves the keys share and, as a tie-break, the
/// curves at the same end of a segment. None unless the feature and the
/// role are the same and the keys share a curve (a side face: its own
/// curve). Keys that hold names (a fillet's edge, a shell's face) compare
/// those names by the same rule.
pub(crate) fn likeness(reference: &FaceName, name: &FaceName) -> Option<(usize, usize)> {
    if reference.feature != name.feature || reference.role != name.role {
        return None;
    }
    key_likeness(&reference.key, &name.key)
}

fn key_likeness(reference: &Option<RoleKey>, name: &Option<RoleKey>) -> Option<(usize, usize)> {
    match (reference, name) {
        (None, None) => Some((1, 0)),
        (Some(RoleKey::Segment(a)), Some(RoleKey::Segment(b))) => {
            if a.curve != b.curve {
                return None;
            }
            let a_curves: Vec<CurveId> = a.curves().collect();
            let b_curves: Vec<CurveId> = b.curves().collect();
            Some((shared(&a_curves, &b_curves), ends_in_place(a, b)))
        }
        (Some(RoleKey::Region(a)), Some(RoleKey::Region(b))) => {
            let a: Vec<CurveId> = a.segments().flat_map(|s| s.curves()).collect();
            let b: Vec<CurveId> = b.segments().flat_map(|s| s.curves()).collect();
            let shared = shared(&a, &b);
            (shared > 0).then_some((shared, 0))
        }
        (Some(RoleKey::Face(a)), Some(RoleKey::Face(b))) => nested_likeness(a, b),
        (Some(RoleKey::Edge(a)), Some(RoleKey::Edge(b))) => edge_likeness(a, b),
        (Some(RoleKey::Vertex(a)), Some(RoleKey::Vertex(b))) => vertex_likeness(a, b),
        (Some(RoleKey::Index(a)), Some(RoleKey::Index(b))) if a == b => Some((1, 0)),
        _ => None,
    }
}

/// The curves of `a` that `b` has too, counted as `a` lists them.
fn shared(a: &[CurveId], b: &[CurveId]) -> usize {
    a.iter().filter(|c| b.contains(c)).count()
}

/// The curves two segments of one curve have at the same end.
fn ends_in_place(a: &SegmentKey, b: &SegmentKey) -> usize {
    match (&a.ends, &b.ends) {
        (Some(a), Some(b)) => shared(&a.0, &b.0) + shared(&a.1, &b.1),
        _ => 0,
    }
}

/// A name inside a key: the same piece of a face like it, or another piece
/// of the same modelled thread (mitcad#1231: a change of the thread's
/// piece count renumbers its pieces), least alike.
fn nested_likeness(a: &FaceName, b: &FaceName) -> Option<(usize, usize)> {
    if a.split != b.split {
        return same_thread(a, b).then_some((0, 0));
    }
    likeness(a, b)
}

fn add(a: (usize, usize), b: (usize, usize)) -> (usize, usize) {
    (a.0 + b.0, a.1 + b.1)
}

/// Edges in keys: the same edge numbers, best; or `#0` and none, where a
/// face of the edge is a piece of a modelled thread (one edge, numbered
/// `#0` where its piece met the other face twice before; mitcad#1231).
fn edge_likeness(a: &EdgeName, b: &EdgeName) -> Option<(usize, usize)> {
    let same_index = a.index == b.index;
    if !same_index {
        let zero_or_none = matches!((a.index, b.index), (Some(0), None) | (None, Some(0)));
        if !zero_or_none || !a.faces().iter().any(thread_piece) {
            return None;
        }
    }
    let [a0, a1] = a.faces();
    let [b0, b1] = b.faces();
    let pair = |x: &FaceName, y: &FaceName, z: &FaceName, w: &FaceName| {
        Some(add(nested_likeness(x, y)?, nested_likeness(z, w)?))
    };
    // Renaming may change the faces' order in the name.
    let best = pair(a0, b0, a1, b1).max(pair(a0, b1, a1, b0))?;
    Some(add(best, (0, usize::from(same_index))))
}

/// The roles of a modelled thread's pieces (mitcad#490, mitcad#1231): the
/// numbers along the axis from the pieces' count on (`thread`), and from
/// each end of the face's cylinder (`low_thread`, `high_thread`, the name
/// from the nearer end, which the piece's edges are named after).
const THREAD_ROLES: [&str; 3] = ["thread", "low_thread", "high_thread"];

/// True for a numbered piece of a modelled thread,
/// `F3:thread(F2:side(c1))#57` or `F3:high_thread(F2:side(c1))#0`.
fn thread_piece(face: &FaceName) -> bool {
    THREAD_ROLES.contains(&face.role.as_str())
        && matches!(face.key, Some(RoleKey::Face(_)))
        && face.split.len() == 1
}

/// True when both names are pieces of the same modelled thread.
fn same_thread(a: &FaceName, b: &FaceName) -> bool {
    thread_piece(a) && thread_piece(b) && a.feature == b.feature && a.key == b.key
}

/// An end of a modelled thread along its face's cylinder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Low,
    High,
}

/// The end a piece's name counts from and its place from there
/// (`F3:low_thread(…)#2`: the low end, 2); None for a number along the
/// whole thread.
fn counted_from(face: &FaceName) -> Option<(End, u32)> {
    let end = match face.role.as_str() {
        "low_thread" => End::Low,
        "high_thread" => End::High,
        _ => return None,
    };
    face.split.first().map(|place| (end, *place))
}

/// A piece of a modelled thread on the shape: the name its edges are
/// named after (its first name of the thread), the end it is counted from
/// with its place there, and its number along the whole thread (the
/// largest, from the pieces' count on; mitcad#490).
struct ThreadPiece {
    name: FaceName,
    from: Option<(End, u32)>,
    number: Option<u32>,
}

fn vertex_likeness(a: &VertexName, b: &VertexName) -> Option<(usize, usize)> {
    if a.index != b.index || a.faces().len() != b.faces().len() {
        return None;
    }
    let mut total = (0, 0);
    for face in a.faces() {
        let best = b
            .faces()
            .iter()
            .filter_map(|other| nested_likeness(face, other))
            .max()?;
        total = add(total, best);
    }
    Some(total)
}

/// The faces `reference` finds among the faces (each face's names), as
/// face appearances take them: those it names (all pieces without `#k`),
/// else those of the same feature and role most like it, every one of
/// them (each face's index and the name of it that it finds).
pub(crate) fn faces_found<'a>(
    faces: &'a [Vec<FaceName>],
    reference: &FaceName,
) -> Vec<(usize, &'a FaceName)> {
    let exact: Vec<(usize, &FaceName)> = faces
        .iter()
        .enumerate()
        .filter_map(|(i, names)| names.iter().find(|n| n.matches(reference)).map(|n| (i, n)))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let scored: Vec<((usize, usize), usize, &FaceName)> = faces
        .iter()
        .enumerate()
        .filter_map(|(i, names)| {
            names
                .iter()
                .filter_map(|n| likeness(reference, n).map(|score| (score, i, n)))
                .max_by_key(|(score, _, _)| *score)
        })
        .collect();
    let Some(best) = scored.iter().map(|(score, _, _)| *score).max() else {
        return Vec::new();
    };
    scored
        .into_iter()
        .filter(|(score, _, _)| *score == best)
        .map(|(_, i, n)| (i, n))
        .collect()
}

/// The names a reference that names no face may stand for (rule 2): the
/// names, in text order, of the faces most like it, cut to the reference's
/// piece numbers (so that the pieces of one renamed face count once).
fn renamed_candidates(faces: &[Vec<FaceName>], reference: &FaceName) -> Vec<FaceName> {
    let mut best: Option<(usize, usize)> = None;
    let mut found: Vec<FaceName> = Vec::new();
    for name in faces.iter().flatten() {
        if !name.split.starts_with(&reference.split) {
            continue;
        }
        let Some(score) = likeness(reference, name) else {
            continue;
        };
        let mut base = name.clone();
        base.split.truncate(reference.split.len());
        match best {
            Some(b) if score < b => {}
            Some(b) if score == b => {
                if !found.contains(&base) {
                    found.push(base);
                }
            }
            _ => {
                best = Some(score);
                found = vec![base];
            }
        }
    }
    found.sort();
    found
}

/// A piece of a face (`…#k`) whose face is whole again: the one face of the
/// body that has the piece's name without its numbers, when no face is a
/// numbered piece of that name any more (mitcad#3554: a vise's jaw made
/// thicker joined the two pieces of its start face, and As-built1, placed
/// on one of them, found no face; the face it lay on is part of the whole
/// one). None otherwise, or for a name that is no piece.
fn whole_again(faces: &[Vec<FaceName>], reference: &FaceName) -> Option<FaceName> {
    if reference.split.is_empty() {
        return None;
    }
    let mut whole = reference.clone();
    whole.split.clear();
    let mut found = 0usize;
    for name in faces.iter().flatten() {
        let mut base = name.clone();
        base.split.clear();
        if base != whole {
            continue;
        }
        if !name.split.is_empty() {
            return None;
        }
        found += 1;
    }
    (found == 1).then_some(whole)
}

/// The face a piece of a split face (`…#k`) is part of again where that
/// split is made no more (mitcad#5129): the name without its last piece
/// number, when exactly one face of the body has it and no face is a piece
/// of it. None otherwise, or for a name that is no piece.
fn joined_again(faces: &[Vec<FaceName>], piece: &FaceName) -> Option<FaceName> {
    let (_, outer) = piece.split.split_last()?;
    let mut joined = piece.clone();
    joined.split = outer.to_vec();
    let mut found = 0usize;
    for name in faces.iter().flatten() {
        if !name.matches(&joined) {
            continue;
        }
        if name.split.len() > joined.split.len() {
            // Still in pieces.
            return None;
        }
        found += 1;
    }
    (found == 1).then_some(joined)
}

/// The edge names of one feature's list that are found as the edge of a
/// face whose pieces are one face again (mitcad#5129): a name between a
/// piece of a split face that is no longer on the body and another face
/// that is, where [`joined_again`] finds the face the piece is part of
/// again and that face meets the other face in one edge (with the name's
/// `#k`), is found as that edge, when the list names at least two pieces
/// of that face meeting the same face. Port patch 5107 made an edge whole
/// where OCCT left a vertex on it at a rounding's end, and the end face it
/// bounded, in two pieces before, is one face again: a rounding that
/// listed both pieces' edges with a side rounds that edge, which is both
/// of them. A single piece is not taken (mitcad#1794: the whole face's edge
/// may run on along pieces the reference did not mean), nor a piece of a
/// modelled thread (its own rule, [`thread_edge`]).
fn joined_piece_edges<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edges: &[EdgeName],
) -> Vec<(EdgeName, EdgeName)> {
    let on_shape = |face: &FaceName| kernel.count_faces(shape, face).is_ok_and(|n| n > 0);
    let mut listed: Option<Vec<Vec<FaceName>>> = None;
    // Each name found so, with the piece it names.
    let mut joined: Vec<(EdgeName, EdgeName, FaceName)> = Vec::new();
    for edge in edges {
        if kernel.count_edges(shape, edge) > 0 {
            continue;
        }
        let [a, b] = edge.faces();
        for (piece, other) in [(a, b), (b, a)] {
            if piece.split.is_empty()
                || thread_piece(piece)
                || !matches!(kernel.count_faces(shape, piece), Ok(0))
                || !on_shape(other)
            {
                continue;
            }
            let listed = listed.get_or_insert_with(|| face_names(kernel, shape));
            let Some(face) = joined_again(listed, piece) else {
                continue;
            };
            let mut found = EdgeName::new(face, other.clone());
            found.index = edge.index;
            if kernel.count_edges(shape, &found) == 1 {
                joined.push((edge.clone(), found, piece.clone()));
                break;
            }
        }
    }
    joined
        .iter()
        .filter(|(_, found, piece)| {
            joined
                .iter()
                .any(|(_, other, sibling)| other == found && sibling != piece)
        })
        .map(|(edge, found, _)| (edge.clone(), found.clone()))
        .collect()
}

/// The names of the shape's faces, each face's together; none when the
/// kernel cannot list them.
fn face_names<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<Vec<FaceName>> {
    kernel
        .faces(shape)
        .unwrap_or_default()
        .into_iter()
        .map(|face| {
            face.names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect()
        })
        .collect()
}

/// Why a name finds nothing a feature can use.
#[derive(Debug, Clone, PartialEq)]
pub enum Lost {
    /// Nothing by the name and nothing like it: the caller explains it, as
    /// before (`missing_face`, `missing_edge`).
    Gone,
    /// Several equally like it after a sketch change: the message lists
    /// them.
    Ambiguous(String),
    /// The kernel failed to look.
    Failed(String),
}

impl Lost {
    /// The message, with `gone` for a name that is gone.
    #[doc(hidden)]
    pub fn message(self, gone: impl FnOnce() -> String) -> String {
        match self {
            Self::Gone => gone(),
            Self::Ambiguous(message) | Self::Failed(message) => message,
        }
    }
}

/// A reference a sketch change made ambiguous (mitcad#1612): the person
/// reads how many it could be, the reference and the candidates painted;
/// agents and Auto Fix read the names.
fn ambiguous(name: &dyn std::fmt::Display, candidates: &[String]) -> Lost {
    let named = format!(
        "{name} is ambiguous after a sketch change: {}",
        candidates.join(", ")
    );
    let places = crate::notice::FeatureError::from_text(&named).places;
    Lost::Ambiguous(
        crate::notice::FeatureError::new(format!(
            "a reference is ambiguous after a sketch change: it could be any of {} candidates",
            candidates.len()
        ))
        .with_places(places)
        .with_detail(named)
        .text(),
    )
}

/// The faces a face name of a feature reference can stand for on the
/// shape: itself when it finds a face (or the kernel cannot tell), else
/// the faces most like it.
struct Candidates {
    exact: bool,
    faces: Vec<FaceName>,
}

/// Looks the shape's faces up once, on the first name that needs them.
struct Faces<'a, K: Kernel> {
    kernel: &'a K,
    shape: &'a K::Shape,
    listed: Option<Vec<Vec<FaceName>>>,
}

impl<'a, K: Kernel> Faces<'a, K> {
    fn new(kernel: &'a K, shape: &'a K::Shape) -> Self {
        Self {
            kernel,
            shape,
            listed: None,
        }
    }

    fn candidates(&mut self, face: &FaceName) -> Result<Candidates, Lost> {
        match self.kernel.count_faces(self.shape, face) {
            Ok(0) => {}
            Ok(_) | Err(KernelError::Unsupported(_)) => {
                return Ok(Candidates {
                    exact: true,
                    faces: vec![face.clone()],
                });
            }
            Err(error) => return Err(Lost::Failed(error.to_string())),
        }
        let (kernel, shape) = (self.kernel, self.shape);
        let listed = self.listed.get_or_insert_with(|| face_names(kernel, shape));
        Ok(Candidates {
            exact: false,
            faces: renamed_candidates(listed, face),
        })
    }

    fn has_edge(&self, a: &FaceName, b: &FaceName, index: Option<u32>) -> Option<EdgeName> {
        let mut edge = EdgeName::new(a.clone(), b.clone());
        edge.index = index;
        (self.kernel.count_edges(self.shape, &edge) > 0).then_some(edge)
    }

    /// The other pieces on the shape of the split `piece` is one of
    /// (mitcad#3768): the names with the same feature, role, key and
    /// outer piece numbers and another last one, each once, in text order.
    fn split_siblings(&mut self, piece: &FaceName) -> Vec<FaceName> {
        let (kernel, shape) = (self.kernel, self.shape);
        let listed = self.listed.get_or_insert_with(|| face_names(kernel, shape));
        let Some((last, outer)) = piece.split.split_last() else {
            return Vec::new();
        };
        let mut siblings: Vec<FaceName> = listed
            .iter()
            .flatten()
            .filter(|n| {
                n.feature == piece.feature
                    && n.role == piece.role
                    && n.key == piece.key
                    && n.split
                        .split_last()
                        .is_some_and(|(l, o)| o == outer && l != last)
            })
            .cloned()
            .collect();
        siblings.sort();
        siblings.dedup();
        siblings
    }

    /// The pieces on the shape of the modelled thread `piece` is a piece
    /// of (mitcad#1231), each face once.
    fn thread_pieces(&mut self, piece: &FaceName) -> Vec<ThreadPiece> {
        let (kernel, shape) = (self.kernel, self.shape);
        let listed = self.listed.get_or_insert_with(|| face_names(kernel, shape));
        listed
            .iter()
            .filter_map(|names| {
                let own: Vec<&FaceName> = names.iter().filter(|n| same_thread(n, piece)).collect();
                let name = (*own.first()?).clone();
                Some(ThreadPiece {
                    from: own.iter().find_map(|n| counted_from(n)),
                    number: own
                        .iter()
                        .filter(|n| n.role == "thread")
                        .filter_map(|n| n.split.first().copied())
                        .max(),
                    name,
                })
            })
            .collect()
    }
}

/// The end of its thread a piece's name means: the end it is counted
/// from, or for a number along the whole thread (`thread(…)#22`, saved
/// before the pieces were counted from the ends) the end whose end piece's
/// number now lies nearer to it (the pieces' count changes less than the
/// thread's turns); None for a tie, a number of the order before
/// mitcad#490 or a thread without both end pieces.
fn meant_end(piece: &FaceName, pieces: &[ThreadPiece]) -> Option<End> {
    if let Some((end, _)) = counted_from(piece) {
        return Some(end);
    }
    let number = i64::from(*piece.split.first()?);
    // A number below half the pieces' count is one of the order before
    // mitcad#490 (by the pieces' centres in X), which tells no end.
    if 2 * number < pieces.len() as i64 {
        return None;
    }
    let at = |end: End| {
        pieces
            .iter()
            .find(|p| p.from == Some((end, 0)))
            .and_then(|p| p.number)
            .map(|n| (number - i64::from(n)).abs())
    };
    let (low, high) = (at(End::Low)?, at(End::High)?);
    match low.cmp(&high) {
        std::cmp::Ordering::Less => Some(End::Low),
        std::cmp::Ordering::Greater => Some(End::High),
        std::cmp::Ordering::Equal => None,
    }
}

/// An edge name between a piece of a modelled thread and another face
/// that finds no edge (mitcad#1231: a change of the thread's piece count
/// renumbered its pieces) found again: the edge between a piece of the
/// same thread and the other face (as rules 1 and 2 find it), with the same
/// `#k`. Where both ends of the thread meet that face, the end the name
/// means ([`meant_end`]); of several pieces at that end, the one nearest
/// the end. None when that leaves no edge or several.
fn thread_edge<K: Kernel>(
    faces: &mut Faces<'_, K>,
    edge: &EdgeName,
    found: [&Candidates; 2],
) -> Option<EdgeName> {
    for (i, piece) in edge.faces().iter().enumerate() {
        let others = &found[1 - i].faces;
        if !thread_piece(piece) || others.is_empty() || others.iter().any(|o| same_thread(o, piece))
        {
            continue;
        }
        let pieces = faces.thread_pieces(piece);
        let mut meeting: Vec<(Option<(End, u32)>, EdgeName)> = Vec::new();
        for p in &pieces {
            for other in others {
                if let Some(between) = faces.has_edge(&p.name, other, edge.index) {
                    meeting.push((p.from, between));
                }
            }
        }
        if meeting.len() > 1 {
            // Pieces counted from their ends only: those at the end meant.
            if meeting.iter().any(|(from, _)| from.is_none()) {
                return None;
            }
            let mut ends: Vec<End> = meeting.iter().filter_map(|(f, _)| f.map(|f| f.0)).collect();
            ends.sort();
            ends.dedup();
            let end = match (ends.as_slice(), meant_end(piece, &pieces)) {
                ([one], None) => *one,
                ([one], Some(meant)) if *one == meant => meant,
                ([_, _, ..], Some(meant)) => meant,
                _ => return None,
            };
            meeting.retain(|(from, _)| from.is_some_and(|f| f.0 == end));
            let nearest = meeting.iter().filter_map(|(f, _)| f.map(|f| f.1)).min()?;
            meeting.retain(|(from, _)| from.is_some_and(|f| f.1 == nearest));
        } else if let [(Some((end, _)), _)] = meeting.as_slice()
            && counted_from(piece).is_some_and(|(meant, _)| meant != *end)
        {
            // A name counted from one end does not find the other.
            return None;
        }
        return match meeting.as_slice() {
            [(_, one)] => Some(one.clone()),
            _ => None,
        };
    }
    None
}

/// An edge name between a piece of a split face (`…#k`) and another face
/// that finds no edge, both faces on the shape (mitcad#3768: a larger
/// shaft moved the pieces a cut left of a hole's wall, and their numbers,
/// given in geometric order, changed; mitcad#3771: a vise's base made
/// wider moved its end face's main piece past the island left inside a
/// letter of the text cut into it, `#0` became `#1`, and the chamfer and
/// the rounding along the end face's bottom edge lost it): the edge
/// between another piece of the same split (the name with another last
/// number) and the face the name keeps, with the same `#k`, as rules 1
/// and 2 find them. Only where that gives exactly one edge, either face
/// taken as the piece; None otherwise. A piece no longer on the shape
/// keeps its edges lost (mitcad#1794); a modelled thread's pieces have
/// [`thread_edge`].
fn piece_edge<K: Kernel>(
    faces: &mut Faces<'_, K>,
    edge: &EdgeName,
    found: [&Candidates; 2],
) -> Option<EdgeName> {
    let mut meeting: Vec<EdgeName> = Vec::new();
    for (i, piece) in edge.faces().iter().enumerate() {
        if piece.split.is_empty() || thread_piece(piece) || !found[i].exact {
            continue;
        }
        for sibling in faces.split_siblings(piece) {
            for other in &found[1 - i].faces {
                if let Some(between) = faces.has_edge(&sibling, other, edge.index)
                    && !meeting.contains(&between)
                {
                    meeting.push(between);
                }
            }
        }
    }
    match meeting.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

fn texts<T: ToString>(names: &[T]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// Rule 2 for a face: None when the name finds its face (or the kernel
/// cannot tell), else the one face most like it.
pub fn find_face<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Result<Option<FaceName>, Lost> {
    let mut faces = Faces::new(kernel, shape);
    let found = faces.candidates(face)?;
    if found.exact {
        return Ok(None);
    }
    match found.faces.as_slice() {
        // A piece of a modelled thread renumbered: the thread's one piece
        // (mitcad#1231); with several, nothing tells which one it was.
        [] if thread_piece(face) => match faces.thread_pieces(face).as_slice() {
            [one] => Ok(Some(one.name.clone())),
            _ => Err(Lost::Gone),
        },
        [] => Err(Lost::Gone),
        [one] => Ok(Some(one.clone())),
        several => Err(ambiguous(face, &texts(several))),
    }
}

/// Rule 3 for an edge: None when the name finds its edges, else the edge
/// name between the faces its faces find.
pub(crate) fn find_edge<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Result<Option<EdgeName>, Lost> {
    find_edge_near(kernel, shape, edge, None)
}

/// [`find_edge`] for a reference whose name found its edge on an earlier
/// evaluation with the edge's middle at `near` (mitcad#4547,
/// [`edge_middle`]; None without such a place: an older design, a name
/// never found): where the name finds several edges equally like it, the
/// one whose middle is nearest to `near` is taken, as the edge the
/// reference meant is the one that stayed in place (a fillet on one of the
/// two arcs a shortened face's end now cuts a circle into, mitcad#4490). A
/// tie stays ambiguous where the nearest are equally near ([`SAME_PLACE`])
/// or a candidate's middle is unknown.
pub(crate) fn find_edge_near<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
    near: Option<[f64; 3]>,
) -> Result<Option<EdgeName>, Lost> {
    let found = find_edge_by(kernel, shape, edge, |tied| {
        near.and_then(|at| nearest(kernel, shape, tied, at))
    })?;
    Ok(found.map(|(found, _)| found))
}

/// [`find_edge`] for a reference that reads only the circle of a circular
/// edge, its centre and axis (a joint origin's frame, `joints::origin_frame`;
/// mitcad#4490): where the name finds several edges equally like it, all of
/// them arcs of one and the same circle (the circle a sketch change cut
/// into pieces at other points), geometry settles the tie, as each gives
/// that reference the same centre and axis; the first is taken, and the
/// flag says that a tie was so settled (the reference then means the
/// circle as before, and needs no warning, mitcad#4547). A tie of edges on
/// different curves, or of straight edges (whose middles differ), stays
/// ambiguous.
pub(crate) fn find_edge_on_one_circle<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Result<Option<(EdgeName, bool)>, Lost> {
    find_edge_by(kernel, shape, edge, |tied| {
        on_one_circle(kernel, shape, tied).then(|| tied[0].clone())
    })
}

/// How much nearer (mm) to a remembered place the middle of one of tied
/// edges must be than every other's to be taken (mitcad#4547): closer
/// than that, they are equally near and the tie stays a question.
const SAME_PLACE: f64 = 1e-6;

/// Of the tied edges `tied`, the one whose middle is nearest to `at`, when
/// it is nearer than every other by more than [`SAME_PLACE`] and every
/// middle is known; else None.
fn nearest<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    tied: &[EdgeName],
    at: [f64; 3],
) -> Option<EdgeName> {
    use mitcad_vec3::{norm, sub};
    let mut distances = Vec::with_capacity(tied.len());
    for edge in tied {
        distances.push((norm(sub(edge_middle(kernel, shape, edge)?, at)), edge));
    }
    distances.sort_by(|a, b| a.0.total_cmp(&b.0));
    match distances.as_slice() {
        [(first, edge), (second, _), ..] if second - first > SAME_PLACE => Some((*edge).clone()),
        _ => None,
    }
}

/// The middle of the one edge `edge` names on the shape (mitcad#4547):
/// half way along a line or an arc, from the edge's curve; for another
/// curve the kernel's point half way along the edge. None where the name
/// finds no edge or several, or the kernel cannot tell.
pub(crate) fn edge_middle<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Option<[f64; 3]> {
    use crate::datum::{CurveGeometry, PathParameter};
    use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};
    if kernel.count_edges(shape, edge) != 1 {
        return None;
    }
    let middle = match kernel.edge_geometry(shape, edge).ok()? {
        CurveGeometry::Line { start, end } => Some(scale(add(start, end), 0.5)),
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => {
            // Counter-clockwise about the normal from start to end, the
            // whole circle where they meet.
            let normal = unit(normal)?;
            let u = sub(start, center);
            if norm(u) <= 0.0 || radius <= 0.0 {
                return None;
            }
            let v = cross(normal, u);
            let to = sub(end, center);
            let mut sweep = dot(to, v).atan2(dot(to, u));
            if sweep <= 1e-12 {
                sweep += std::f64::consts::TAU;
            }
            let half = sweep / 2.0;
            Some(add(center, add(scale(u, half.cos()), scale(v, half.sin()))))
        }
        CurveGeometry::Other { .. } => kernel
            .path_point(
                shape,
                std::slice::from_ref(edge),
                PathParameter::Fraction(0.5),
            )
            .ok()
            .map(|p| p.point),
    }?;
    middle.iter().all(|c| c.is_finite()).then_some(middle)
}

/// Whether a sketch change may rename a face of `edge` (mitcad#4547): one
/// of its faces, or a name in a face's key, is named by sketch curves (a
/// side face by its segment, an end face by its region). Only such edges'
/// places are kept for [`find_edge_near`].
pub(crate) fn may_be_renamed(edge: &EdgeName) -> bool {
    fn face_named_by_sketch(face: &FaceName) -> bool {
        match &face.key {
            Some(RoleKey::Segment(_) | RoleKey::Region(_)) => true,
            Some(RoleKey::Edge(edge)) => edge.faces().iter().any(face_named_by_sketch),
            Some(RoleKey::Vertex(vertex)) => vertex.faces().iter().any(face_named_by_sketch),
            Some(RoleKey::Face(inner)) => face_named_by_sketch(inner),
            Some(RoleKey::Index(_)) | None => false,
        }
    }
    edge.faces().iter().any(face_named_by_sketch)
}

/// How far apart (mm) two circles' centres and radii may be, and how far
/// their unit normals may lean (the sine of the angle), to be one circle.
const SAME_CIRCLE: f64 = 1e-6;

/// Whether every edge of `edges` (at least one) is an arc of one and the
/// same circle: the same centre, radius and axis (either way along it).
fn on_one_circle<K: Kernel>(kernel: &K, shape: &K::Shape, edges: &[EdgeName]) -> bool {
    use crate::datum::CurveGeometry;
    use mitcad_vec3::{cross, norm, sub, unit};
    let mut first: Option<([f64; 3], [f64; 3], f64)> = None;
    for edge in edges {
        let Ok(CurveGeometry::Circle {
            center,
            normal,
            radius,
            ..
        }) = kernel.edge_geometry(shape, edge)
        else {
            return false;
        };
        let Some(normal) = unit(normal) else {
            return false;
        };
        match first {
            None => first = Some((center, normal, radius)),
            Some((c, n, r)) => {
                if norm(sub(center, c)) > SAME_CIRCLE
                    || (radius - r).abs() > SAME_CIRCLE
                    || norm(cross(normal, n)) > SAME_CIRCLE
                {
                    return false;
                }
            }
        }
    }
    first.is_some()
}

/// Rule 3 with `tie_break`, which may settle a tie of several edges (in
/// name order) by geometry; a tie it leaves is ambiguous. The edge found
/// comes with whether `tie_break` chose it.
fn find_edge_by<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
    tie_break: impl FnOnce(&[EdgeName]) -> Option<EdgeName>,
) -> Result<Option<(EdgeName, bool)>, Lost> {
    if kernel.count_edges(shape, edge) > 0 {
        return Ok(None);
    }
    let mut faces = Faces::new(kernel, shape);
    let [a, b] = edge.faces();
    let a = faces.candidates(a)?;
    let b = faces.candidates(b)?;
    let mut found: Vec<EdgeName> = Vec::new();
    if !(a.exact && b.exact) {
        for x in &a.faces {
            for y in &b.faces {
                if let Some(between) = faces.has_edge(x, y, edge.index)
                    && !found.contains(&between)
                {
                    found.push(between);
                }
            }
        }
    }
    found.sort();
    match found.as_slice() {
        // An edge of a modelled thread's piece the thread renumbered
        // (mitcad#1231), or of a split face's piece an upstream change
        // renumbered (mitcad#3768, mitcad#3771).
        [] => thread_edge(&mut faces, edge, [&a, &b])
            .or_else(|| piece_edge(&mut faces, edge, [&a, &b]))
            .map(|found| Some((found, false)))
            .ok_or(Lost::Gone),
        [one] => Ok(Some((one.clone(), false))),
        several => tie_break(several)
            .map(|chosen| Some((chosen, true)))
            .ok_or_else(|| ambiguous(edge, &texts(several))),
    }
}

/// At most this many suggestions follow an edge name that finds no edge
/// (mitcad#1187).
const EDGE_SUGGESTIONS: usize = 5;

/// An existing edge that an edge name finding none may have meant: how
/// plausible it is (0 best), its name, and the face it has in place of
/// one of the name's faces with that face of the name (none for an edge
/// between the same faces).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Suggestion {
    rank: u8,
    edge: String,
    instead: Option<(String, String)>,
}

/// True when the key of `face` names `target` (a chamfer or fillet made
/// on an edge of it, a shell's offset of it), at any depth.
fn mentions(face: &FaceName, target: &FaceName) -> bool {
    let nested = |f: &FaceName| f.matches(target) || mentions(f, target);
    match &face.key {
        Some(RoleKey::Edge(edge)) => edge.faces().iter().any(nested),
        Some(RoleKey::Vertex(vertex)) => vertex.faces().iter().any(nested),
        Some(RoleKey::Face(inner)) => nested(inner.as_ref()),
        _ => false,
    }
}

/// The face a face of an edge name stands for on the shape (rules 1 and
/// 2): itself when it finds a face, else the one face most like it; None
/// when it finds none or several.
fn resolved<K: Kernel>(faces: &mut Faces<'_, K>, face: &FaceName) -> Option<FaceName> {
    let found = faces.candidates(face).ok()?;
    if found.exact {
        return Some(face.clone());
    }
    match found.faces.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// `candidate` as a suggestion for `edge`, whose faces were found as
/// `found` (None where not found): None unless it has one of them. Best
/// are edges between both faces found (another `#k`), then, for a missing
/// piece of a modelled thread, those between another piece of that thread
/// and the same other face (mitcad#1231), then those whose other face was
/// made on the name's other face, then those whose other face is like it
/// (rule 2), then the rest.
fn suggestion(
    edge: &EdgeName,
    found: &[Option<FaceName>; 2],
    candidate: &EdgeName,
) -> Option<Suggestion> {
    let [p, q] = candidate.faces();
    for (i, face) in found.iter().enumerate() {
        let Some(face) = face else {
            continue;
        };
        let other = if p.matches(face) {
            q
        } else if q.matches(face) {
            p
        } else {
            continue;
        };
        let missing = &edge.faces()[1 - i];
        let other_found = found[1 - i].as_ref();
        let rank = if other_found.is_some_and(|f| other.matches(f)) {
            0
        } else if same_thread(missing, other) && !same_thread(face, missing) {
            // Another piece of the missing piece's thread on the same face
            // (mitcad#1231): its piece count changed.
            1
        } else if mentions(other, missing) || other_found.is_some_and(|f| mentions(other, f)) {
            2
        } else if likeness(missing, other).is_some() {
            3
        } else {
            4
        };
        return Some(Suggestion {
            rank,
            edge: candidate.to_string(),
            instead: (rank > 0).then(|| (other.to_string(), missing.to_string())),
        });
    }
    None
}

/// The existing edges of the shape that share a face with an edge name
/// that finds no edge, best first, at most [`EDGE_SUGGESTIONS`], and how
/// many more there are. Nothing when the name finds its edges, neither of
/// its faces is found (rules 1 and 2) or the kernel cannot list edges.
/// Bounded on large bodies: one listing of the edges, of which only the
/// names that hold a found face's text are read, and only the best kept.
fn edge_suggestions<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> (Vec<Suggestion>, usize) {
    let none = (Vec::new(), 0);
    if kernel.count_edges(shape, edge) > 0 {
        return none;
    }
    let mut faces = Faces::new(kernel, shape);
    let [a, b] = edge.faces();
    let found = [resolved(&mut faces, a), resolved(&mut faces, b)];
    let texts: Vec<String> = found.iter().flatten().map(ToString::to_string).collect();
    if texts.is_empty() {
        return none;
    }
    let Ok(listed) = kernel.edges(shape) else {
        return none;
    };
    let mut best: Vec<Suggestion> = Vec::with_capacity(EDGE_SUGGESTIONS + 1);
    let mut total = 0;
    for info in listed {
        let Some(name) = info.name else {
            continue;
        };
        if !texts.iter().any(|t| name.contains(t.as_str())) {
            continue;
        }
        let Ok(candidate) = EdgeName::from_str(&name) else {
            continue;
        };
        let Some(item) = suggestion(edge, &found, &candidate) else {
            continue;
        };
        total += 1;
        if best.len() < EDGE_SUGGESTIONS || best.last().is_some_and(|last| item < *last) {
            let at = best.partition_point(|s| *s <= item);
            best.insert(at, item);
            best.truncate(EDGE_SUGGESTIONS);
        }
    }
    let more = total - best.len();
    (best, more)
}

/// `message` about an edge name that finds no edge of the body, followed
/// by the existing edges of the body that share one of its faces
/// (mitcad#1187), each with its face in place of the name's other face:
/// suggestions only, never taken in the name's place. The message alone
/// when there are none.
pub fn with_edge_suggestions<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    body: BodyUid,
    edge: &EdgeName,
    message: String,
) -> String {
    let (best, more) = edge_suggestions(kernel, shape, edge);
    if best.is_empty() {
        return message;
    }
    let items: Vec<String> = best
        .iter()
        .map(|s| match &s.instead {
            Some((other, missing)) => format!("{} ({other} instead of {missing})", s.edge),
            None => s.edge.clone(),
        })
        .collect();
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    // For agents only (mitcad#1612): the person reads the message.
    let error = crate::notice::FeatureError::from_text(&message);
    let detail = format!(
        "{}; existing edges of body {body} that share a face with it \
         (suggestions only, not applied): {}{more}",
        error.agent_text(),
        items.join(", ")
    );
    crate::notice::FeatureError { detail, ..error }.text()
}

/// Rule 4 for a vertex: None when every face of its name finds its face,
/// else the vertex of the faces found. Of tied faces only the one that
/// meets another face of the vertex counts.
pub(crate) fn find_vertex<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    vertex: &VertexName,
) -> Result<Option<VertexName>, Lost> {
    let mut faces = Faces::new(kernel, shape);
    let mut found = Vec::with_capacity(vertex.faces().len());
    for face in vertex.faces() {
        found.push(faces.candidates(face)?);
    }
    if found.iter().all(|c| c.exact) {
        return Ok(None);
    }
    let settled: Vec<FaceName> = found
        .iter()
        .filter(|c| c.faces.len() == 1)
        .map(|c| c.faces[0].clone())
        .collect();
    let mut chosen = Vec::with_capacity(found.len());
    for (face, candidates) in vertex.faces().iter().zip(&found) {
        match candidates.faces.as_slice() {
            [] => return Err(Lost::Gone),
            [one] => chosen.push(one.clone()),
            several => {
                let near: Vec<&FaceName> = several
                    .iter()
                    .filter(|x| settled.iter().any(|s| faces.has_edge(x, s, None).is_some()))
                    .collect();
                match near.as_slice() {
                    [one] => chosen.push((*one).clone()),
                    _ => return Err(ambiguous(face, &texts(several))),
                }
            }
        }
    }
    let mut renamed = VertexName::new(chosen).ok_or(Lost::Gone)?;
    renamed.index = vertex.index;
    Ok(Some(renamed))
}

/// Rules 2 to 4 for any name: None when it finds what it names, else the
/// name it is found as, with what it is (`face`, `edge`, `vertex`) and
/// the feature that made the renamed face.
pub(crate) fn find_name<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    name: &TopoName,
) -> Result<Option<(TopoName, &'static str, FeatureUid)>, Lost> {
    Ok(match name {
        TopoName::Face(face) => find_face(kernel, shape, face)?
            .map(|found| (TopoName::Face(found), "face", face.feature)),
        TopoName::Edge(edge) => find_edge(kernel, shape, edge)?.map(|found| {
            let maker =
                renamed_maker(edge.faces(), found.faces()).unwrap_or(edge.faces()[0].feature);
            (TopoName::Edge(found), "edge", maker)
        }),
        TopoName::Vertex(vertex) => find_vertex(kernel, shape, vertex)?.map(|found| {
            let maker =
                renamed_maker(vertex.faces(), found.faces()).unwrap_or(vertex.faces()[0].feature);
            (TopoName::Vertex(found), "vertex", maker)
        }),
    })
}

/// The feature that made the first face of `stored` that `found` renamed
/// (the face whose sketch changed).
fn renamed_maker<'a>(
    stored: impl IntoIterator<Item = &'a FaceName>,
    found: &[FaceName],
) -> Option<FeatureUid> {
    stored
        .into_iter()
        .find(|face| !found.contains(face))
        .map(|face| face.feature)
}

/// The sketch whose change renamed faces of `maker`: the sketch of its
/// profiles, else a sketch it refers to; else `maker` itself (by name).
fn changed_sketch(features: &[Arc<FeatureEntry>], maker: FeatureUid) -> String {
    let name = |uid: FeatureUid| {
        features
            .iter()
            .find(|f| f.uid == uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    };
    let Some(entry) = features.iter().find(|f| f.uid == maker) else {
        return name(maker);
    };
    let info = entry.def.info();
    let sketch = info.profiles().first().map(|p| p.sketch).or_else(|| {
        info.references().features.into_iter().find(|uid| {
            features
                .iter()
                .any(|f| f.uid == *uid && matches!(f.def, FeatureDef::Sketch(_)))
        })
    });
    name(sketch.unwrap_or(maker))
}

/// The warning of a feature that found `stored` as `found` (rule 5), e.g.
/// `edge E{…} found as E{…} after a change in Sketch10`; the timeline
/// shows it after the feature's name.
pub(crate) fn warning(
    features: &[Arc<FeatureEntry>],
    what: &str,
    stored: &dyn std::fmt::Display,
    found: &dyn std::fmt::Display,
    maker: FeatureUid,
) -> String {
    let sketch = changed_sketch(features, maker);
    format!("{what} {stored} found as {found} after a change in {sketch}")
}

/// Names of features as features resolve them: what a feature reads is
/// recorded, and a name found by the fallback leaves a warning.
impl<K: Kernel> EvalContext<'_, K> {
    /// Warns that `stored` was found as `found` (rule 5).
    pub(crate) fn found_renamed(
        &mut self,
        what: &str,
        stored: &dyn std::fmt::Display,
        found: &dyn std::fmt::Display,
        maker: FeatureUid,
    ) {
        let message = warning(self.env.features, what, stored, found, maker);
        self.warn(message);
    }

    /// The name the kernel gets for a face of the body (rules 1, 2 and 5);
    /// a face that is gone is explained as before.
    pub fn face_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        face: &FaceName,
    ) -> Result<FaceName, String> {
        match find_face(self.kernel, shape, face) {
            Ok(None) => Ok(face.clone()),
            Ok(Some(found)) => {
                self.found_renamed("face", face, &found, face.feature);
                Ok(found)
            }
            Err(lost) => Err(lost.message(|| missing_face(&*self, body, face))),
        }
    }

    /// [`EvalContext::face_on`] with the caller's message for a face that
    /// is gone.
    pub(crate) fn face_or(
        &mut self,
        shape: &K::Shape,
        face: &FaceName,
        gone: impl FnOnce() -> String,
    ) -> Result<FaceName, String> {
        match find_face(self.kernel, shape, face) {
            Ok(None) => Ok(face.clone()),
            Ok(Some(found)) => {
                self.found_renamed("face", face, &found, face.feature);
                Ok(found)
            }
            Err(lost) => Err(lost.message(gone)),
        }
    }

    /// [`EvalContext::face_on`] for each face.
    pub fn faces_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        faces: &[FaceName],
    ) -> Result<Vec<FaceName>, String> {
        faces
            .iter()
            .map(|face| self.face_on(body, shape, face))
            .collect()
    }

    /// The name the kernel gets for an edge of the body (rules 1, 3 and 5);
    /// an edge that is gone is explained as before, with the edges it may
    /// have meant as suggestions (mitcad#1187). A name that finds its one
    /// edge, which a sketch change may rename, keeps where the edge's
    /// middle is (`EvalContext::edge_places`, mitcad#4547); a later
    /// evaluation whose name ties between edges takes the one nearest to
    /// that place (`find_edge_near`).
    pub fn edge_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edge: &EdgeName,
    ) -> Result<EdgeName, String> {
        let near = self
            .env
            .edge_places
            .get(&self.uid)
            .and_then(|places| places.get(edge))
            .copied();
        let found = match find_edge_near(self.kernel, shape, edge, near) {
            Ok(None) => {
                if may_be_renamed(edge)
                    && let Some(at) = edge_middle(self.kernel, shape, edge)
                {
                    self.edge_places.push((edge.clone(), at));
                }
                edge.clone()
            }
            Ok(Some(found)) => {
                let maker =
                    renamed_maker(edge.faces(), found.faces()).unwrap_or(edge.faces()[0].feature);
                self.found_renamed("edge", edge, &found, maker);
                found
            }
            Err(lost) => return Err(lost.message(|| self.missing_edge_on(body, shape, edge))),
        };
        // Found, by its name or again by it: a later recompute that finds
        // it gone tells why (mitcad#3673, `EvalContext::missing_edge`; the
        // cache keeps each once).
        self.found_edges.push(edge.clone());
        Ok(found)
    }

    /// [`EvalContext::missing_edge`] followed by the existing edges of the
    /// shape that share a face with the name, as suggestions only
    /// ([`with_edge_suggestions`], mitcad#1187).
    pub(crate) fn missing_edge_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edge: &EdgeName,
    ) -> String {
        let message = self.missing_edge(body, shape, edge);
        with_edge_suggestions(self.kernel, shape, body, edge, message)
    }

    /// [`EvalContext::edge_on`] for each edge; the edges the list names
    /// between pieces of a face that is one face again are found as that
    /// face's edge ([`joined_piece_edges`], mitcad#5129), without a
    /// warning: the list still means the same edge, all of it. Such a name
    /// gives the same edge as its sibling's.
    pub fn edges_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edges: &[EdgeName],
    ) -> Result<Vec<EdgeName>, String> {
        let joined = joined_piece_edges(self.kernel, shape, edges);
        edges
            .iter()
            .map(|edge| match joined.iter().find(|(name, _)| name == edge) {
                Some((_, found)) => {
                    self.found_edges.push(edge.clone());
                    Ok(found.clone())
                }
                None => self.edge_on(body, shape, edge),
            })
            .collect()
    }

    /// The name the kernel gets for a vertex of the body (rules 1, 4 and
    /// 5); a vertex whose faces are gone is left to the kernel, as before.
    pub fn vertex_on(
        &mut self,
        shape: &K::Shape,
        vertex: &VertexName,
    ) -> Result<VertexName, String> {
        match find_vertex(self.kernel, shape, vertex) {
            Ok(None) | Err(Lost::Gone) => Ok(vertex.clone()),
            Ok(Some(found)) => {
                let maker = renamed_maker(vertex.faces(), found.faces())
                    .unwrap_or(vertex.faces()[0].feature);
                self.found_renamed("vertex", vertex, &found, maker);
                Ok(found)
            }
            Err(lost) => Err(lost.message(String::new)),
        }
    }
}

/// The same rules where a reference resolves through
/// [`super::geom_ref::Resolver`] (planes, axes and points on faces, edges
/// and vertices): a name that is gone goes to the kernel as it is, whose
/// error says so.
pub(crate) fn face_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    shape: &<R::Kernel as Kernel>::Shape,
    face: &FaceName,
) -> Result<FaceName, String> {
    match find_face(r.kernel(), shape, face) {
        Ok(None) => Ok(face.clone()),
        Err(Lost::Gone) => {
            // A piece of a face that is whole again: the whole face, as a
            // sketch on such a piece lies on it (`sketch::whole_face`,
            // mitcad#3554). Not for edges and their faces, whose lost pieces
            // stay lost with their candidates (mitcad#1794).
            let listed = face_names(r.kernel(), shape);
            match whole_again(&listed, face) {
                Some(whole) => {
                    r.renamed("face", &face.to_string(), &whole.to_string(), face.feature);
                    Ok(whole)
                }
                None => Ok(face.clone()),
            }
        }
        Ok(Some(found)) => {
            r.renamed("face", &face.to_string(), &found.to_string(), face.feature);
            Ok(found)
        }
        Err(lost) => Err(lost.message(String::new)),
    }
}

pub(crate) fn edge_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    shape: &<R::Kernel as Kernel>::Shape,
    edge: &EdgeName,
) -> Result<EdgeName, String> {
    let found = find_edge(r.kernel(), shape, edge);
    edge_found(r, edge, found)
}

/// [`edge_for`] for a reference that reads only a circular edge's centre
/// and axis ([`find_edge_on_one_circle`], mitcad#4490): a tie of arcs of
/// one circle takes the first without a warning (mitcad#4547): every arc
/// gives the reference the circle it meant, so nothing changed for it and
/// there is nothing to fix (Auto Fix would only write one arc of the tie,
/// chosen by name order). A renamed edge found alone warns as everywhere
/// (rule 5).
pub(crate) fn edge_of_circle_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    shape: &<R::Kernel as Kernel>::Shape,
    edge: &EdgeName,
) -> Result<EdgeName, String> {
    match find_edge_on_one_circle(r.kernel(), shape, edge) {
        Ok(Some((found, true))) => Ok(found),
        found => edge_found(r, edge, found.map(|f| f.map(|(found, _)| found))),
    }
}

/// What a resolver takes for `edge` found as `found` by rule 3: a name that
/// is gone goes to the kernel as it is; a renamed one warns.
fn edge_found<R: super::geom_ref::Resolver>(
    r: &mut R,
    edge: &EdgeName,
    found: Result<Option<EdgeName>, Lost>,
) -> Result<EdgeName, String> {
    match found {
        Ok(None) | Err(Lost::Gone) => Ok(edge.clone()),
        Ok(Some(found)) => {
            let maker =
                renamed_maker(edge.faces(), found.faces()).unwrap_or(edge.faces()[0].feature);
            r.renamed("edge", &edge.to_string(), &found.to_string(), maker);
            Ok(found)
        }
        Err(lost) => Err(lost.message(String::new)),
    }
}

pub(crate) fn vertex_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    shape: &<R::Kernel as Kernel>::Shape,
    vertex: &VertexName,
) -> Result<VertexName, String> {
    match find_vertex(r.kernel(), shape, vertex) {
        Ok(None) | Err(Lost::Gone) => Ok(vertex.clone()),
        Ok(Some(found)) => {
            let maker =
                renamed_maker(vertex.faces(), found.faces()).unwrap_or(vertex.faces()[0].feature);
            r.renamed("vertex", &vertex.to_string(), &found.to_string(), maker);
            Ok(found)
        }
        Err(lost) => Err(lost.message(String::new)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MockKernel, MockShape};

    fn face(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    #[test]
    fn a_side_face_needs_its_own_curve_and_prefers_ends_in_place() {
        let reference = face("F3:side(c71[c104,c72])");
        assert_eq!(likeness(&reference, &face("F3:side(c72[c71,c73])")), None);
        assert_eq!(likeness(&reference, &face("F4:side(c71[c104,c72])")), None);
        assert_eq!(likeness(&reference, &face("F3:end(r{c71})")), None);
        // c71 and c104 shared; c104 at the start in both.
        assert_eq!(
            likeness(&reference, &face("F3:side(c71[c104,c103])")),
            Some((2, 1))
        );
        // The same curves, c104 at the other end.
        assert_eq!(
            likeness(&reference, &face("F3:side(c71[c103,c104])")),
            Some((2, 0))
        );
    }

    #[test]
    fn names_in_keys_follow_the_same_rule() {
        let reference = face("F5:fillet(E{F3:side(c1[c4,c2])|F3:side(c2[c1,c3])})");
        let renamed = face("F5:fillet(E{F3:side(c1[c4,c9])|F3:side(c2[c9,c3])})");
        assert!(likeness(&reference, &renamed).is_some());
        let other = face("F5:fillet(E{F3:side(c3[c2,c4])|F3:side(c4[c3,c1])})");
        assert_eq!(likeness(&reference, &other), None);
        let shell = face("F6:offset(F3:side(c1[c4,c2]))");
        assert!(likeness(&shell, &face("F6:offset(F3:side(c1[c4,c9]))")).is_some());
        assert_eq!(
            likeness(&shell, &face("F6:offset(F3:side(c1[c4,c9])#1)")),
            None
        );
    }

    /// A piece of a face whose face is whole again finds the whole face
    /// (mitcad#3554); while the face is still in pieces, or another face
    /// shares the name, it does not.
    #[test]
    fn a_piece_of_a_face_whole_again_finds_the_whole_face() {
        let faces = |names: &[&str]| -> Vec<Vec<FaceName>> {
            names.iter().map(|n| vec![face(n)]).collect()
        };
        let piece = face("F3:start(r{c1[c4,c2],c2[c1,c3]})#0");
        let whole = face("F3:start(r{c1[c4,c2],c2[c1,c3]})");
        let body = faces(&["F3:start(r{c1[c4,c2],c2[c1,c3]})", "F3:end(r{c1})"]);
        assert_eq!(renamed_candidates(&body, &piece), Vec::<FaceName>::new());
        assert_eq!(whole_again(&body, &piece), Some(whole.clone()));
        // Still in pieces: the piece numbers say which, none is taken.
        let pieces = faces(&[
            "F3:start(r{c1[c4,c2],c2[c1,c3]})#1",
            "F3:start(r{c1[c4,c2],c2[c1,c3]})#2",
        ]);
        assert_eq!(whole_again(&pieces, &piece), None);
        // A name without a piece number is no piece.
        assert_eq!(whole_again(&body, &whole), None);
    }

    #[test]
    fn candidates_are_unique_faces_most_like_the_reference() {
        let faces = |names: &[&str]| -> Vec<Vec<FaceName>> {
            names.iter().map(|n| vec![face(n)]).collect()
        };
        let reference = face("F3:side(c1[c4,c2])");
        // The pieces of one renamed face count once.
        let pieces = faces(&[
            "F3:side(c1[c4,c9])#0",
            "F3:side(c1[c4,c9])#1",
            "F3:end(r{c1})",
        ]);
        assert_eq!(
            renamed_candidates(&pieces, &reference),
            vec![face("F3:side(c1[c4,c9])")]
        );
        // Two pieces of the line, each as like it: both listed.
        let split = faces(&["F3:side(c1[c5,c7])", "F3:side(c1[c7,c6])"]);
        assert_eq!(renamed_candidates(&split, &reference).len(), 2);
        // A piece number of the reference must be kept.
        let piece = face("F3:side(c1[c4,c2])#1");
        assert!(renamed_candidates(&pieces, &piece).len() == 1);
        assert!(renamed_candidates(&faces(&["F3:side(c1[c4,c9])#0"]), &piece).is_empty());
    }

    /// A mock body of the faces and the edges between them.
    fn body(faces: &[&str], edges: &[(&str, &str)]) -> MockShape {
        MockShape {
            history: String::new(),
            faces: faces.iter().copied().map(face).collect(),
            edges: edges.iter().map(|(a, b)| (face(a), face(b))).collect(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }

    /// The message `lost` about `edge` on the body, with its suggestions:
    /// the agents' text (mitcad#1612: the person reads "lost").
    fn suggested(shape: &MockShape, edge: &str) -> String {
        let edge: EdgeName = edge.parse().unwrap();
        let body = BodyUid::new(FeatureUid(2), 0);
        let kernel = MockKernel::default();
        let text = with_edge_suggestions(&kernel, shape, body, &edge, "lost".to_owned());
        let error = crate::notice::FeatureError::from_text(&text);
        assert_eq!(error.message, "lost");
        error.agent_text().to_owned()
    }

    /// The text before the suggestions.
    const HEAD: &str = "lost; existing edges of body F2.b0 that share a face with it \
                        (suggestions only, not applied): ";

    /// The edge between two faces, by its text.
    fn between(a: &str, b: &str) -> String {
        EdgeName::new(face(a), face(b)).to_string()
    }

    /// The suggestion of the edge between `kept` and `other`, which has
    /// `other` in place of `missing`.
    fn instead(kept: &str, other: &str, missing: &str) -> String {
        let o = face(other).to_string();
        let m = face(missing).to_string();
        format!("{} ({o} instead of {m})", between(kept, other))
    }

    /// One face of the name found: its one edge is suggested, with the face
    /// it meets in place of the name's other face.
    #[test]
    fn one_face_found_suggests_its_edge() {
        let shape = body(
            &["F2:a", "F2:c", "F2:d"],
            &[("F2:a", "F2:c"), ("F2:c", "F2:d")],
        );
        // F2:b is not on the body and nothing is like it.
        assert_eq!(
            suggested(&shape, "E{F2:a|F2:b}"),
            format!("{HEAD}{}", instead("F2:a", "F2:c", "F2:b"))
        );
    }

    #[test]
    fn several_suggestions_come_best_first_and_are_bounded() {
        let side = "F2:side(c1[c4,c2])";
        // The name's other face is gone; two faces tie for it (rule 2).
        let missing = "F2:side(c2[c1,c3])";
        let like = "F2:side(c2[c1,c7])";
        let tie = "F2:side(c2[c7,c3])";
        let chamfer = format!("F3:chamfer({})", between(side, missing));
        let rest = ["F6:a", "F6:b", "F6:c", "F6:d", "F6:e"];
        let mut faces = vec![side, like, tie, chamfer.as_str()];
        faces.extend(rest);
        let mut edges = vec![(side, like), (like, tie), (chamfer.as_str(), side)];
        edges.extend(rest.iter().map(|r| (side, *r)));
        let shape = body(&faces, &edges);
        // The face made on the missing edge first, then the face like the
        // missing one, then the rest by name: five of seven.
        let expected = [
            instead(side, &chamfer, missing),
            instead(side, like, missing),
            instead(side, "F6:a", missing),
            instead(side, "F6:b", missing),
            instead(side, "F6:c", missing),
        ];
        assert_eq!(
            suggested(&shape, &between(side, missing)),
            format!("{HEAD}{} and 2 more", expected.join(", "))
        );
    }

    #[test]
    fn another_edge_between_the_same_faces_comes_first() {
        let shape = body(
            &["F2:a", "F2:c", "F2:d"],
            &[("F2:a", "F2:d"), ("F2:a", "F2:c")],
        );
        // One edge lies between F2:a and F2:c: #1 finds none.
        assert_eq!(
            suggested(&shape, "E{F2:a|F2:c}#1"),
            format!(
                "{HEAD}{}, {}",
                between("F2:a", "F2:c"),
                instead("F2:a", "F2:d", "F2:c")
            )
        );
    }

    #[test]
    fn no_face_found_or_no_edge_there_suggests_nothing() {
        let shape = body(&["F2:a", "F2:c"], &[("F2:a", "F2:c")]);
        assert_eq!(suggested(&shape, "E{F2:x|F2:y}"), "lost");
        let lone = body(&["F2:a", "F2:c"], &[]);
        assert_eq!(suggested(&lone, "E{F2:a|F2:b}"), "lost");
    }

    /// The owner's case (mitcad#1231): piece #22 of a thread, which met the
    /// plain face where the thread ends, lies in the middle after the piece
    /// count changed, and #20 meets the face now. The edge between #20 and
    /// the face comes first, before the edges that keep #22 (whose pieces'
    /// keys name the face, as a face made on it).
    #[test]
    fn a_thread_piece_on_the_same_face_comes_before_the_edges_that_keep_the_piece() {
        let bore = "F3:side(c51[c57,c61])";
        let piece = |n: u32| format!("F26:thread({bore})#{n}");
        let (p20, p21, p22, p23) = (piece(20), piece(21), piece(22), piece(23));
        let shape = body(
            &[bore, &p20, &p21, &p22, &p23, "F3:end(r{c51})"],
            &[
                (bore, &p20),
                (&p20, &p21),
                (&p21, &p22),
                (&p22, &p23),
                (bore, "F3:end(r{c51})"),
            ],
        );
        let missing = format!("{}#0", between(&p22, bore));
        let text = suggested(&shape, &missing);
        assert!(
            text.starts_with(&format!("{HEAD}{}, ", instead(bore, &p20, &p22))),
            "{text}"
        );
        // Then the edges that keep #22, then the rest.
        assert!(
            text.ends_with(&instead(bore, "F3:end(r{c51})", &p22)),
            "{text}"
        );
    }

    #[test]
    fn pieces_of_one_thread_in_keys_are_alike() {
        let saved = face("F5:chamfer(E{F2:side(c1)|F3:thread(F2:side(c1))#22}#0)");
        // Another number of the thread, or its name from an end; the same
        // edge number best.
        let same_index = likeness(
            &saved,
            &face("F5:chamfer(E{F2:side(c1)|F3:high_thread(F2:side(c1))#0}#0)"),
        );
        let one_edge = likeness(
            &saved,
            &face("F5:chamfer(E{F2:side(c1)|F3:high_thread(F2:side(c1))#0})"),
        );
        assert!(one_edge.is_some() && same_index > one_edge);
        // Another thread's piece, or another edge number, is not.
        let other_thread = face("F5:chamfer(E{F2:side(c1)|F4:thread(F2:side(c1))#3}#0)");
        assert_eq!(likeness(&saved, &other_thread), None);
        let other_edge = face("F5:chamfer(E{F2:side(c1)|F3:thread(F2:side(c1))#3}#1)");
        assert_eq!(likeness(&saved, &other_edge), None);
    }

    #[test]
    fn an_edge_that_exists_gets_no_suggestions() {
        let shape = body(&["F2:a", "F2:c"], &[("F2:a", "F2:c")]);
        assert_eq!(suggested(&shape, "E{F2:a|F2:c}"), "lost");
    }

    /// The edge `name` finds on `shape` by the rules (rule 1: None).
    fn found_edge(shape: &MockShape, name: &str) -> Result<Option<String>, ()> {
        let edge: EdgeName = name.parse().unwrap();
        find_edge(&MockKernel::default(), shape, &edge)
            .map(|found| found.map(|e| e.to_string()))
            .map_err(|_| ())
    }

    /// The reported case (mitcad#3771): a base's end face, with a text cut
    /// into it, is in pieces, the main one and the island inside a
    /// letter. Made wider, the main piece's centre moved past the island's
    /// and the two swapped numbers: the bottom edge, saved on `#0`, is now
    /// the one edge between `#1` and the bottom face, and is found there.
    #[test]
    fn an_edge_of_a_renumbered_piece_is_found_on_the_piece_that_meets_the_face() {
        let end = "F2:side(c7[c6,c8])";
        let (main, island) = (format!("{end}#1"), format!("{end}#0"));
        let bottom = "F2:start(r{c6[c9,c7],c7[c6,c8],c8[c7,c9],c9[c8,c6]})";
        let letter = "F49:side(t56.g13.c1)";
        let shape = body(
            &[&main, &island, bottom, letter],
            &[(&main, bottom), (&main, letter), (&island, letter)],
        );
        assert_eq!(
            found_edge(&shape, &between(&island, bottom)),
            Ok(Some(between(&main, bottom)))
        );
        // The edges the pieces have do not move.
        assert_eq!(found_edge(&shape, &between(&island, letter)), Ok(None));
    }

    /// The edges `names` of one feature's list found as the edge of a face
    /// whose pieces are one face again ([`joined_piece_edges`]), by text.
    fn joined_edges(shape: &MockShape, names: &[&str]) -> Vec<(String, String)> {
        let edges: Vec<EdgeName> = names.iter().map(|n| n.parse().unwrap()).collect();
        joined_piece_edges(&MockKernel::default(), shape, &edges)
            .into_iter()
            .map(|(edge, found)| (edge.to_string(), found.to_string()))
            .collect()
    }

    /// The reported case of mitcad#5129: a rounding listed the edges of an
    /// end face's piece `#0`, split in two (`#0#0`, `#0#1`) where OCCT left
    /// a vertex on an edge at another rounding's end, with a side. Port
    /// patch 5107 makes that edge whole, the piece is one face `#0` again,
    /// and both names find its one edge with the side. One piece's name
    /// alone finds nothing (mitcad#1794), nor do the names while the piece
    /// is still split or where the face meets the side twice.
    #[test]
    fn edges_of_pieces_of_a_face_that_is_one_face_again_find_its_edge() {
        let end = "F2:end(r{c21[c24,c22],c22[c21,c23],c23[c22,c24],c24[c23,c21]})";
        let side = "F2:side(c21[c24,c22])";
        let piece = |split: &str| format!("{end}{split}");
        let (p0, p1) = (piece("#0"), piece("#1"));
        let (p00, p01) = (piece("#0#0"), piece("#0#1"));
        let names = [between(&p00, side), between(&p01, side)];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let joined = body(&[&p0, &p1, side], &[(&p0, side), (&p1, side)]);
        let whole = between(&p0, side);
        assert_eq!(
            joined_edges(&joined, &names),
            vec![
                (names[0].to_owned(), whole.clone()),
                (names[1].to_owned(), whole.clone())
            ]
        );
        assert_eq!(
            joined_again(&[vec![face(&p0)], vec![face(&p1)]], &face(&p01)),
            Some(face(&p0))
        );
        // One piece's edge alone: the face's edge may run on along pieces
        // the reference did not mean.
        assert!(joined_edges(&joined, &names[1..]).is_empty());
        // Still split (the pieces renumbered): the piece rules decide.
        let p02 = piece("#0#2");
        let split = body(&[&p00, &p02, side], &[(&p00, side), (&p02, side)]);
        assert!(joined_edges(&split, &names).is_empty());
        assert_eq!(joined_again(&[vec![face(&p00)]], &face(&p01)), None);
        // The face meets the side twice: which edge is not told.
        let twice = body(&[&p0, side], &[(&p0, side), (&p0, side)]);
        assert!(joined_edges(&twice, &names).is_empty());
        // A name that finds its edge is left as it is.
        let kept = body(&[&p00, &p01, side], &[(&p00, side), (&p01, side)]);
        assert!(joined_edges(&kept, &names).is_empty());
    }

    /// Where several pieces of the face meet the other face, the piece
    /// number does not say which edge was meant: nothing is taken. A piece
    /// no longer on the body keeps its edges lost (mitcad#1794), and a
    /// thread's pieces are left to the thread's rule.
    #[test]
    fn a_renumbered_piece_finds_no_edge_where_it_could_be_several() {
        let face_of = |n: u32| format!("F2:side(c7[c6,c8])#{n}");
        let (p0, p1, p2) = (face_of(0), face_of(1), face_of(2));
        let bottom = "F2:start(r{c1})";
        let both = body(&[&p0, &p1, &p2, bottom], &[(&p1, bottom), (&p2, bottom)]);
        assert_eq!(found_edge(&both, &between(&p0, bottom)), Err(()));
        let gone = body(&[&p1, bottom], &[(&p1, bottom)]);
        assert_eq!(found_edge(&gone, &between(&p0, bottom)), Err(()));
        let bore = "F3:side(c51[c57,c61])";
        let thread = |n: u32| format!("F26:thread({bore})#{n}");
        let (t20, t22) = (thread(20), thread(22));
        let end = "F3:end(r{c51})";
        let threaded = body(&[&t20, &t22, end], &[(&t20, end)]);
        // The thread's rule: a number along the thread that tells no end
        // takes nothing; the piece rule does not take it either.
        let piece_rule = {
            let edge: EdgeName = between(&t22, end).parse().unwrap();
            let kernel = MockKernel::default();
            let mut faces = Faces::new(&kernel, &threaded);
            let [a, b] = edge.faces();
            let a = faces.candidates(a).ok().unwrap();
            let b = faces.candidates(b).ok().unwrap();
            piece_edge(&mut faces, &edge, [&a, &b])
        };
        assert_eq!(piece_rule, None);
    }

    /// mitcad#3768: a cut split a hole's wall into pieces, a wall face meets
    /// one of them; a larger shaft moved the pieces and their numbers, and
    /// the wall now meets piece #1#2 where the name says #1#1. The edge is
    /// found between the wall and the one piece of the same split that meets
    /// it; where two pieces meet it, or none, it is not.
    #[test]
    fn an_edge_on_a_renumbered_piece_of_a_split_face_is_found_again() {
        let wall = |k: u32| format!("F11:side(c34[c33,c35])#{k}");
        let hole = |k: u32| format!("F7:side(c32[c31,c23])#1#{k}");
        let names = [
            wall(0),
            wall(1),
            hole(0),
            hole(1),
            hole(2),
            "F7:end".to_owned(),
        ];
        let faces: Vec<&str> = names.iter().map(String::as_str).collect();
        let kernel = MockKernel::default();
        let saved: EdgeName = between(&wall(1), &hole(1)).parse().unwrap();
        let shape = body(
            &faces,
            &[
                (&wall(0), &hole(0)),
                (&wall(1), &hole(2)),
                (&hole(1), "F7:end"),
            ],
        );
        let found = find_edge(&kernel, &shape, &saved).ok().flatten();
        assert_eq!(
            found.map(|e| e.to_string()),
            Some(between(&wall(1), &hole(2)))
        );
        // The edge that still exists is left as it is.
        let kept: EdgeName = between(&wall(0), &hole(0)).parse().unwrap();
        assert!(matches!(find_edge(&kernel, &shape, &kept), Ok(None)));
        // Two pieces meet the wall: nothing tells which one it was.
        let two = body(
            &faces,
            &[
                (&wall(0), &hole(0)),
                (&wall(1), &hole(0)),
                (&wall(1), &hole(2)),
            ],
        );
        assert!(find_edge(&kernel, &two, &saved).is_err());
        // No piece meets it: gone.
        let none = body(&faces, &[(&wall(0), &hole(0))]);
        assert!(find_edge(&kernel, &none, &saved).is_err());
    }
}
