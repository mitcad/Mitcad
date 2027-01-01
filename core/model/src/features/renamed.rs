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
//! 4. A vertex finds its faces each by rule 2. A piece of a face whose
//!    pieces are one face again is that face here ([`joined_again`]), where
//!    exactly one vertex of the body lies on it and the vertex's other
//!    faces (mitcad#8151): a point does not run on along the other pieces
//!    as an edge does. A vertex named with `#k` among several stays lost.
//! 5. The stored name stays as it is; the feature warns that it found the
//!    face, edge or vertex under another name, and why ([`Cause`],
//!    [`Again::cause`]). Not where MitCad's own naming changed and nobody
//!    changed the design (the former names of turned ends, below;
//!    mitcad#7258).
//!
//! What a warning or a tie says of the reason is what the finder knows
//! (mitcad#7261). A name found by rule 2 had another sketch key: the
//! warning names the sketch. That a split face is whole again or numbers its
//! pieces otherwise comes of some earlier change, a moved cut as well as a
//! sketch edit, and nothing here tells which: the warning says that and
//! names no sketch. A tie speaks of a sketch change only where the faces'
//! sketch keys changed ([`sketch_key_changed`]).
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
//! reference did not mean. Not for a fillet or chamfer that takes its
//! edges' tangent chains ([`EvalContext::chained_edges_on`], mitcad#7604):
//! the whole edge is in the chain of any piece of it, so it is what the
//! feature asks for, and it is found with the warning of rule 5.
//!
//! 6. Before the others, a name that finds nothing as it is stored but names
//!    a coil's faces from when each was one face, which the coil has in
//!    pieces now (mitcad#7056), is read as that (`coil_sides.rs`).
//!
//! A sweep or pipe turned about the axis of its one bend gave the faces at
//! both ends one name with a number each (`F3:start(r1)#1`); such a name
//! that finds no face finds the one it was, under its own name now, before
//! rule 2 looks for one like it (`turned_ends.rs`, mitcad#7053). So does the
//! name of an end for the bend's face at the joint to the rest of the path.
//! Such a name stands for exactly one face and no sketch was changed, so a
//! face, edge or vertex found by former names alone is taken without the
//! warning of rule 5; where another face of the edge or vertex was renamed
//! too, the warning names that face's sketch (mitcad#7258). Where a sketch
//! edit changed the region in such a name, rule 2 compares it with the
//! former names of the ends too and takes the end that had its number
//! ([`renamed_candidates`]), with the warning of rule 5, as the sketch did
//! change (mitcad#7259).
//!
//! A hole an ordinary feature cut into a sheet has the cut's own wall; a
//! later sheet feature that builds the sheet again names it by the sheet's
//! curve. Before rule 2 a face name that finds no face, by either name,
//! finds that wall by the other, as the sheet's state tells them
//! (`cut_walls.rs`, mitcad#7447), where the caller has the sheets. MitCad
//! named it otherwise and nobody changed the hole, so nothing warns; a name
//! that several walls carry stays a question. Only a face the sheet had as
//! one of several pieces of the wall of a cut across a bend, found as that
//! whole wall, warns that the pieces were joined (mitcad#7766).
//!
//! An edge name that finds nothing by these rules still fails; its error
//! lists a few existing edges that share one of its faces as suggestions
//! (mitcad#1187, [`with_edge_suggestions`]), never taken in its place.
//!
//! 7. A join merges the faces of its bodies that lie in one surface, and
//!    their edges and corners with them. A design saved before the merge was
//!    made (by a kernel that could not, or with bodies that did not touch
//!    yet) names what they were. The kernel keeps the names the bodies had
//!    ([`Kernel::edge_before_merge`], [`Kernel::face_before_merge`],
//!    [`Kernel::vertex_before_merge`]; W-768, mitcad#8151), and a name that
//!    finds nothing, before rules 2 to 4, or an edge name without `#k` that
//!    finds several edges, means what it meant then where that was exactly
//!    one. An edge or face that is the same one now is taken with the warning
//!    of rule 5. One that is only a part of a longer edge or a larger face
//!    ([`Lost::Part`]) is taken where the feature lists all its parts
//!    ([`listed_parts`]), without a warning; and with one where the feature
//!    takes the edge's tangent chain, or reads only the plane, surface, line
//!    or circle, which the whole has too. Any other such reference stays lost
//!    (mitcad#1794) with the message to pick it again; but an older design's
//!    extrusion of a face named by the first of its pieces takes the whole
//!    one, where the programs that had the design tell that it had that name
//!    then ([`EvalContext::whole_face_on`], W-847, W-1010).

use std::cmp::Reverse;
use std::str::FromStr;
use std::sync::Arc;

use super::cut_walls::{CutWalls, OwnNames};
use super::face_refs::missing_face;
use super::turned_ends::FormerEnds;
use super::{EvalContext, FeatureDef, FeatureEntry, coil_sides};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BeforeMerge, Kernel, KernelError};
use crate::topo::{
    CurveId, EdgeName, FaceName, RegionKey, RoleKey, SegmentKey, TopoName, VertexName,
};

/// How much a face's name has in common with a reference that names no
/// face, best last: the curves the keys share and, as a tie-break, the
/// curves at the same end of a segment. None unless the feature and the
/// role are the same and the keys share a curve (a side face: its own
/// curve). Keys that hold names (a fillet's edge, a shell's face) compare
/// those names by the same rule. Without the former names of the ends of
/// turned sweeps, which only a listed shape tells ([`likeness_among`]).
pub(crate) fn likeness(reference: &FaceName, name: &FaceName) -> Option<(usize, usize)> {
    likeness_among(&FormerEnds::default(), reference, name).map(|score| score.alike())
}

/// How alike a name and a reference are, best last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    /// The curves the keys share.
    shared: usize,
    /// The curves at the same end of a segment.
    in_place: usize,
    /// How many names in the reference count as alike by what an end of a
    /// turned sweep was called ([`FormerEnds::then`], mitcad#7259). Of names
    /// equally like it those of the faces now come first, as an exact name
    /// finds a face by its name now before one by a former name.
    former: Reverse<usize>,
}

impl Score {
    fn new(shared: usize, in_place: usize) -> Self {
        Self {
            shared,
            in_place,
            former: Reverse(0),
        }
    }

    fn alike(self) -> (usize, usize) {
        (self.shared, self.in_place)
    }

    fn plus(self, other: Self) -> Self {
        Self {
            shared: self.shared + other.shared,
            in_place: self.in_place + other.in_place,
            former: Reverse(self.former.0 + other.former.0),
        }
    }
}

/// [`likeness`] on a shape whose ends had the names `former`: a name in a
/// key is also compared with what its face was called.
fn likeness_among(former: &FormerEnds, reference: &FaceName, name: &FaceName) -> Option<Score> {
    if reference.feature != name.feature || reference.role != name.role {
        return None;
    }
    key_likeness(former, &reference.key, &name.key)
}

/// How like the reference, a name with a piece number, the former names of
/// the face `name` are whose numbers `fits` takes (mitcad#7259): the best,
/// with how many numbers it has beyond the reference's. None for a face
/// that is no end of a turned sweep.
fn former_likeness(
    former: &FormerEnds,
    reference: &FaceName,
    name: &FaceName,
    fits: impl Fn(&[u32]) -> bool,
) -> Option<(Score, usize)> {
    if reference.split.is_empty() {
        return None;
    }
    former
        .then(name)
        .filter(|then| fits(&then.split))
        .filter_map(|then| {
            let score = likeness_among(former, reference, &then)?;
            let by_former = Score {
                former: Reverse(score.former.0 + 1),
                ..score
            };
            Some((by_former, then.split.len() - reference.split.len()))
        })
        .max()
}

fn key_likeness(
    former: &FormerEnds,
    reference: &Option<RoleKey>,
    name: &Option<RoleKey>,
) -> Option<Score> {
    match (reference, name) {
        (None, None) => Some(Score::new(1, 0)),
        (Some(RoleKey::Segment(a)), Some(RoleKey::Segment(b))) => {
            if a.curve != b.curve {
                return None;
            }
            let a_curves: Vec<CurveId> = a.curves().collect();
            let b_curves: Vec<CurveId> = b.curves().collect();
            Some(Score::new(
                shared(&a_curves, &b_curves),
                ends_in_place(a, b),
            ))
        }
        (Some(RoleKey::Region(a)), Some(RoleKey::Region(b))) => {
            let a: Vec<CurveId> = a.segments().flat_map(|s| s.curves()).collect();
            let b: Vec<CurveId> = b.segments().flat_map(|s| s.curves()).collect();
            let shared = shared(&a, &b);
            (shared > 0).then(|| Score::new(shared, 0))
        }
        (Some(RoleKey::Face(a)), Some(RoleKey::Face(b))) => nested_likeness(former, a, b),
        (Some(RoleKey::Edge(a)), Some(RoleKey::Edge(b))) => edge_likeness(former, a, b),
        (Some(RoleKey::Vertex(a)), Some(RoleKey::Vertex(b))) => vertex_likeness(former, a, b),
        (Some(RoleKey::Index(a)), Some(RoleKey::Index(b))) if a == b => Some(Score::new(1, 0)),
        (Some(RoleKey::Panel(a)), Some(RoleKey::Panel(b))) if a == b => Some(Score::new(1, 0)),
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
/// piece count renumbers its pieces), least alike. Also an end of a turned
/// sweep by the number it had (mitcad#7259).
fn nested_likeness(former: &FormerEnds, a: &FaceName, b: &FaceName) -> Option<Score> {
    let now = if a.split == b.split {
        likeness_among(former, a, b)
    } else {
        same_thread(a, b).then(|| Score::new(0, 0))
    };
    let then = former_likeness(former, a, b, |split| split == a.split).map(|(score, _)| score);
    now.max(then)
}

/// Edges in keys: the same edge numbers, best; or `#0` and none, where a
/// face of the edge is a piece of a modelled thread (one edge, numbered
/// `#0` where its piece met the other face twice before; mitcad#1231).
fn edge_likeness(former: &FormerEnds, a: &EdgeName, b: &EdgeName) -> Option<Score> {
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
        Some(nested_likeness(former, x, y)?.plus(nested_likeness(former, z, w)?))
    };
    // Renaming may change the faces' order in the name.
    let best = pair(a0, b0, a1, b1).max(pair(a0, b1, a1, b0))?;
    Some(best.plus(Score::new(0, usize::from(same_index))))
}

/// The roles of a modelled thread's pieces (mitcad#490, mitcad#1231): the
/// numbers along the axis from the pieces' count on (`thread`), and from
/// each end of the face's cylinder (`low_thread`, `high_thread`, the name
/// from the nearer end, which the piece's edges are named after).
const THREAD_ROLES: [&str; 3] = ["thread", "low_thread", "high_thread"];

/// True for a numbered piece of a modelled thread,
/// `F3:thread(F2:side(c1))#57` or `F3:high_thread(F2:side(c1))#0`.
pub(super) fn thread_piece(face: &FaceName) -> bool {
    THREAD_ROLES.contains(&face.role.as_str())
        && matches!(face.key, Some(RoleKey::Face(_)))
        && face.split.len() == 1
}

/// True when both names are pieces of the same modelled thread.
pub(super) fn same_thread(a: &FaceName, b: &FaceName) -> bool {
    thread_piece(a) && thread_piece(b) && a.feature == b.feature && a.key == b.key
}

/// An end of a modelled thread along its face's cylinder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum End {
    Low,
    High,
}

/// The end a piece's name counts from and its place from there
/// (`F3:low_thread(…)#2`: the low end, 2); None for a number along the
/// whole thread.
pub(super) fn counted_from(face: &FaceName) -> Option<(End, u32)> {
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

fn vertex_likeness(former: &FormerEnds, a: &VertexName, b: &VertexName) -> Option<Score> {
    if a.index != b.index || a.faces().len() != b.faces().len() {
        return None;
    }
    let mut total = Score::new(0, 0);
    for face in a.faces() {
        let best = b
            .faces()
            .iter()
            .filter_map(|other| nested_likeness(former, face, other))
            .max()?;
        total = total.plus(best);
    }
    Some(total)
}

/// The faces `reference` finds among the faces (each face's names), as
/// face appearances take them: those it names (all pieces without `#k`),
/// else those of the same feature and role most like it, every one of
/// them (each face's index and the name of it that it finds). Where an end
/// of a turned sweep is among the most alike by its former name, only
/// faces with the reference's number are (mitcad#7259).
///
/// What a body's attributes keep finds its faces with the sheets' records of
/// cuts' walls too ([`super::cut_walls::FaceFinder`], mitcad#7450).
pub(crate) fn faces_found<'a>(
    faces: &'a [Vec<FaceName>],
    reference: &FaceName,
) -> Vec<(usize, &'a FaceName)> {
    match named_faces(faces, reference) {
        Ok(found) => found,
        Err(read) => {
            let (reference, former) = *read;
            most_alike(faces, &former, &reference)
        }
    }
}

/// A reference that names none of the faces ([`named_faces`]): the name it is
/// read as and the ends' former names, for [`most_alike`].
pub(super) type NamesNone = Box<(FaceName, FormerEnds)>;

/// The faces `reference` names, by former names of a coil's sides and of the
/// ends of turned sweeps too.
pub(super) fn named_faces<'a>(
    faces: &'a [Vec<FaceName>],
    reference: &FaceName,
) -> Result<Vec<(usize, &'a FaceName)>, NamesNone> {
    let saved_whole = coil_sides::saved_whole_among(faces, reference);
    let reference = saved_whole.as_ref().unwrap_or(reference);
    let named = |reference: &FaceName| -> Vec<(usize, &'a FaceName)> {
        faces
            .iter()
            .enumerate()
            .filter_map(|(i, names)| names.iter().find(|n| n.matches(reference)).map(|n| (i, n)))
            .collect()
    };
    let exact = named(reference);
    if !exact.is_empty() {
        return Ok(exact);
    }
    // An end of a turned sweep by its former name (mitcad#7053).
    let former = FormerEnds::of(faces);
    let now = former.now(reference);
    if let Some(now) = &now {
        let exact = named(now);
        if !exact.is_empty() {
            return Ok(exact);
        }
    }
    let read = now.unwrap_or_else(|| reference.clone());
    Err(Box::new((read, former)))
}

/// The faces most like a reference that names none ([`faces_found`]).
fn most_alike<'a>(
    faces: &'a [Vec<FaceName>],
    former: &FormerEnds,
    reference: &FaceName,
) -> Vec<(usize, &'a FaceName)> {
    let mut alike: Vec<Alike> = Vec::new();
    for (face, names) in faces.iter().enumerate() {
        for name in names {
            if let Some(score) = likeness_among(former, reference, name) {
                alike.push(Alike {
                    face,
                    name,
                    score,
                    numbered: name.split.starts_with(&reference.split),
                    end: false,
                });
            }
            let fits = |split: &[u32]| split.starts_with(&reference.split);
            if let Some((score, _)) = former_likeness(former, reference, name, fits) {
                alike.push(Alike {
                    face,
                    name,
                    score,
                    numbered: true,
                    end: true,
                });
            }
        }
    }
    let Some(most) = alike.iter().map(|a| a.score.alike()).max() else {
        return Vec::new();
    };
    alike.retain(|a| a.score.alike() == most);
    if alike.iter().any(|a| a.end) {
        alike.retain(|a| a.numbered);
    }
    let best = alike.iter().map(|a| a.score).max();
    let mut found: Vec<(usize, &FaceName)> = Vec::new();
    for a in alike.iter().filter(|a| Some(a.score) == best) {
        match found.last_mut() {
            // Another name of the same face.
            Some(last) if last.0 == a.face => last.1 = a.name,
            _ => found.push((a.face, a.name)),
        }
    }
    found
}

/// A name of a face like a reference ([`faces_found`]).
struct Alike<'a> {
    /// The face's index.
    face: usize,
    name: &'a FaceName,
    score: Score,
    /// Whether it has the reference's piece numbers.
    numbered: bool,
    /// Whether the face is a turned sweep's end, alike by its former name.
    end: bool,
}

/// The names a reference that names no face may stand for (rule 2): the
/// names, in text order, of the faces most like it, cut to the reference's
/// piece numbers (so that the pieces of one renamed face count once). The
/// ends of turned sweeps, whose former names are `former`, are compared by
/// those too: a former name whose region a sketch edit changed
/// (`F3:start(r{old})#0`) finds the end that had its number, under its name
/// now (`F3:end(r{new})`, mitcad#7259).
fn renamed_candidates(
    faces: &[Vec<FaceName>],
    former: &FormerEnds,
    reference: &FaceName,
) -> Vec<FaceName> {
    let mut best: Option<Score> = None;
    let mut found: Vec<FaceName> = Vec::new();
    let fits = |split: &[u32]| split.starts_with(&reference.split);
    for name in faces.iter().flatten() {
        let now = if fits(&name.split) {
            likeness_among(former, reference, name)
                .map(|score| (score, name.split.len() - reference.split.len()))
        } else {
            None
        };
        // With the numbers of later splits, which the name has beyond the
        // reference's.
        let Some((score, later)) = now.max(former_likeness(former, reference, name, fits)) else {
            continue;
        };
        let mut base = name.clone();
        base.split.truncate(name.split.len() - later);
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

/// The face of the shape that a piece of it (`…#k`) was a part of, for the
/// message that the piece is no face any more ([`whole_again`]).
pub(super) fn whole_face_of<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    piece: &FaceName,
) -> Option<FaceName> {
    if piece.split.is_empty() {
        return None;
    }
    whole_again(&face_names(kernel, shape), piece)
}

/// Whether the name is that of the first piece of a face, of the first piece
/// of that and so on (`…#0`, `…#0#0`).
pub(crate) fn is_first_piece(face: &FaceName) -> bool {
    !face.split.is_empty() && face.split.iter().all(|piece| *piece == 0)
}

/// The whole face that an older design named by the first of its pieces
/// ([`EvalContext::whole_face_on`], W-847): the face [`whole_again`] finds,
/// where the kernel knows that a join made that very face of pieces with
/// numbers ([`Kernel::face_before_merge`]). It is asked for the first number
/// alone: each later join numbered pieces of the whole face again.
fn whole_since_join<K: Kernel>(kernel: &K, shape: &K::Shape, piece: &FaceName) -> Option<FaceName> {
    if !is_first_piece(piece) {
        return None;
    }
    let faces = face_names(kernel, shape);
    let whole = whole_again(&faces, piece)?;
    let mut first = piece.clone();
    first.split.truncate(1);
    let then = kernel.face_before_merge(shape, &first).ok().flatten()?;
    let one_face = faces
        .iter()
        .any(|names| names.contains(&whole) && names.contains(&then.name));
    (then.parts > 1 && one_face).then_some(whole)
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

/// An edge name found by [`joined_piece_edges`] or [`listed_parts`].
struct JoinedEdge {
    /// The name as the feature lists it, on a piece of a split face.
    name: EdgeName,
    /// The edge of the face the piece is part of again.
    found: EdgeName,
    /// Whether the list names no other piece of that face meeting the same
    /// face: found by the edge's chain alone (mitcad#7604).
    alone: bool,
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
/// may run on along pieces the reference did not mean), but where the
/// feature takes each edge's tangent chain (`chained`, mitcad#7604), which
/// holds the whole edge whichever piece was picked: an earlier rounding
/// that no longer leaves a spur beside a slot's ceiling makes that ceiling
/// one face, and the edge a later rounding names on its piece `#0` is the
/// ceiling's. Never a piece of a modelled thread (its own rule,
/// [`thread_edge`]).
fn joined_piece_edges<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edges: &[EdgeName],
    chained: bool,
) -> Vec<JoinedEdge> {
    let on_shape = |face: &FaceName| kernel.count_faces(shape, face).is_ok_and(|n| n > 0);
    let mut listed: Option<(Vec<Vec<FaceName>>, FormerEnds)> = None;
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
            let (listed, former) = listed.get_or_insert_with(|| {
                let names = face_names(kernel, shape);
                let former = FormerEnds::of(&names);
                (names, former)
            });
            // The two ends of a turned sweep, which had one name
            // (mitcad#7053), are no pieces of one face.
            if former.now(piece).is_some() {
                continue;
            }
            let Some(face) = joined_again(listed, piece) else {
                continue;
            };
            let mut found = EdgeName::new(face, other.clone());
            found.index = edge.index;
            if kernel.count_edges(shape, &found) != 1 {
                // (Or the edge the whole face had there before a join, rule
                // 7.)
                match kernel.edge_before_merge(shape, &found) {
                    Ok(Some(then)) if then.parts <= 1 || chained => found = then.name,
                    _ => continue,
                }
            }
            joined.push((edge.clone(), found, piece.clone()));
            break;
        }
    }
    joined
        .iter()
        .map(|(name, found, piece)| JoinedEdge {
            name: name.clone(),
            found: found.clone(),
            alone: !joined
                .iter()
                .any(|(_, other, sibling)| other == found && sibling != piece),
        })
        .filter(|edge| chained || !edge.alone)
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
    /// The edge or face it meant is only a part of one since a join merged
    /// faces (rule 7).
    Part(Box<PartOf>),
    /// Several equally like it: the message lists them.
    Ambiguous(String),
    /// The kernel failed to look.
    Failed(String),
}

/// An edge or a face that a join's merge made a part of a longer edge or a
/// larger face ([`Lost::Part`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PartOf {
    /// The name as the reference has it.
    pub stored: TopoName,
    /// The edge or face it is a part of.
    pub whole: TopoName,
    /// Of how many parts the merge made that.
    pub parts: usize,
}

impl PartOf {
    fn lost(stored: TopoName, whole: TopoName, parts: usize) -> Lost {
        Lost::Part(Box::new(Self {
            stored,
            whole,
            parts,
        }))
    }

    /// What a reference is told that needs the part alone.
    fn message(&self) -> String {
        use crate::notice::NoticePlace;
        let (stored, whole) = (self.stored.to_string(), self.whole.to_string());
        let (said, kind, place) = match &self.stored {
            TopoName::Edge(_) => (
                "an edge is only a part of a longer edge since an earlier join merged its faces: \
                 pick it again",
                "edge",
                NoticePlace::edge(stored.as_str()),
            ),
            TopoName::Face(_) | TopoName::Vertex(_) => (
                "a face is only a part of a larger face since an earlier join merged them: pick \
                 it again",
                "face",
                NoticePlace::face(stored.as_str()),
            ),
        };
        let parts = self.parts;
        crate::notice::placed(
            said,
            place,
            format!(
                "the body has no {kind} {stored} of its own any more: an earlier join made it one \
                 of the {parts} parts of {kind} {whole}; pick it again"
            ),
        )
    }
}

impl Lost {
    /// The message, with `gone` for a name that is gone.
    #[doc(hidden)]
    pub fn message(self, gone: impl FnOnce() -> String) -> String {
        match self {
            Self::Gone => gone(),
            Self::Part(part) => part.message(),
            Self::Ambiguous(message) | Self::Failed(message) => message,
        }
    }
}

/// The edge that `edge` meant before a join merged faces of its bodies (rule
/// 7), by its name now; None where the kernel knows none.
fn edge_then<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Result<Option<Again<EdgeName>>, Lost> {
    let Ok(Some(then)) = kernel.edge_before_merge(shape, edge) else {
        return Ok(None);
    };
    if then.parts > 1 {
        let (stored, whole) = (TopoName::Edge(edge.clone()), TopoName::Edge(then.name));
        return Err(PartOf::lost(stored, whole, then.parts));
    }
    Ok(Some(Again {
        name: then.name,
        cause: Some(Cause::Joined),
    }))
}

/// [`edge_then`] for a face.
fn face_then<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Result<Option<Again<FaceName>>, Lost> {
    let Ok(Some(then)) = kernel.face_before_merge(shape, face) else {
        return Ok(None);
    };
    if then.parts > 1 {
        let (stored, whole) = (TopoName::Face(face.clone()), TopoName::Face(then.name));
        return Err(PartOf::lost(stored, whole, then.parts));
    }
    Ok(Some(Again {
        name: then.name,
        cause: Some(Cause::Joined),
    }))
}

/// A name of a feature's list that means a part of an edge or a face since a
/// join's merge ([`listed_parts`]).
struct ListedPart<T> {
    name: T,
    /// The edge or face it is a part of.
    whole: T,
    /// Whether the list names every part of that.
    all: bool,
}

/// Those of the list `names` that find nothing now (`gone`) and meant a part of
/// what is one edge or face since a join's merge, as `then` tells (rule 7).
fn listed_parts<T: Clone + PartialEq>(
    names: &[T],
    gone: impl Fn(&T) -> bool,
    then: impl Fn(&T) -> Option<BeforeMerge<T>>,
) -> Vec<ListedPart<T>> {
    let lost: Vec<&T> = names.iter().filter(|name| gone(name)).collect();
    if lost.is_empty() {
        return Vec::new();
    }
    // (Also names that find something now: the merged edge has the names of
    // both faces, so that the name of one of its parts can find all of it.)
    let meant: Vec<(&T, BeforeMerge<T>)> = names
        .iter()
        .filter_map(|name| Some((name, then(name)?)))
        .collect();
    let listed = |of: &BeforeMerge<T>, part: usize| {
        meant
            .iter()
            .any(|(_, m)| m.name == of.name && m.merge == of.merge && m.part == part)
    };
    meant
        .iter()
        .filter(|(name, of)| of.parts > 1 && lost.contains(name))
        .map(|(name, of)| ListedPart {
            name: (*name).clone(),
            whole: of.name.clone(),
            all: (0..of.parts).all(|part| listed(of, part)),
        })
        .collect()
}

/// Why a name finds nothing by itself any more, as the finder that found it
/// again knows it: what the warning of rule 5 says (mitcad#7261).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A face got another name (rule 2): the feature that made it, whose
    /// sketch the warning names ([`changed_sketch`]).
    Renamed(FeatureUid),
    /// The pieces of the face are one face again ([`whole_again`], and the
    /// wall of a cut across a sheet's bend, `cut_walls.rs`), or a join merged
    /// the faces the name is made of (rule 7).
    Joined,
    /// The pieces of the edge's face are numbered otherwise
    /// ([`piece_edge`]).
    Renumbered,
}

impl From<FeatureUid> for Cause {
    fn from(maker: FeatureUid) -> Self {
        Self::Renamed(maker)
    }
}

/// A sketch's key in a name: a side face's segment, an end face's region.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SketchKey<'a> {
    Segment(&'a SegmentKey),
    Region(&'a RegionKey),
}

/// The sketch keys in the names of `faces`, at any depth, in order.
fn sketch_keys(faces: &[FaceName]) -> Vec<SketchKey<'_>> {
    fn add<'a>(faces: &'a [FaceName], keys: &mut Vec<SketchKey<'a>>) {
        for face in faces {
            match &face.key {
                Some(RoleKey::Segment(key)) => keys.push(SketchKey::Segment(key)),
                Some(RoleKey::Region(key)) => keys.push(SketchKey::Region(key)),
                Some(RoleKey::Edge(edge)) => add(edge.faces(), keys),
                Some(RoleKey::Vertex(vertex)) => add(vertex.faces(), keys),
                Some(RoleKey::Face(inner)) => add(std::slice::from_ref(&**inner), keys),
                Some(RoleKey::Index(_) | RoleKey::Panel(_)) | None => {}
            }
        }
    }
    let mut keys = Vec::new();
    add(faces, &mut keys);
    keys.sort();
    keys
}

/// Whether a sketch change left a name of the faces `stored` tied between
/// `candidates` (each one's faces): none of them has the sketch keys of the
/// stored name. Otherwise something else in the names changed, such as the
/// piece of a modelled thread in a chamfer's key (mitcad#1231).
fn sketch_key_changed<'a>(
    stored: &[FaceName],
    mut candidates: impl Iterator<Item = &'a [FaceName]>,
) -> bool {
    let stored = sketch_keys(stored);
    candidates.all(|faces| sketch_keys(faces) != stored)
}

/// A reference like several (mitcad#1612): the person reads how many it
/// could be, the reference and the candidates painted; agents and Auto Fix
/// read the names. `faces` gives a name's faces, which tell whether a sketch
/// change left the tie ([`sketch_key_changed`], mitcad#7261).
fn ambiguous<T: std::fmt::Display>(
    name: &T,
    candidates: &[T],
    faces: impl Fn(&T) -> &[FaceName],
) -> Lost {
    let count = candidates.len();
    let listed = texts(candidates).join(", ");
    let (said, named) = if sketch_key_changed(faces(name), candidates.iter().map(&faces)) {
        (
            format!(
                "a reference is ambiguous after a sketch change: it could be any of {count} candidates"
            ),
            format!("{name} is ambiguous after a sketch change: {listed}"),
        )
    } else {
        (
            format!(
                "a reference is ambiguous after an earlier change: it could be any of {count} candidates"
            ),
            format!("{name} is ambiguous after an earlier change: {listed}"),
        )
    };
    ambiguous_as(said, named)
}

/// [`ambiguous`] where the sheet was built again and names several walls by
/// the cut's curves that the reference could be (mitcad#7447). The detail
/// names a sketch change: Auto Fix reads it.
fn ambiguous_wall<T: std::fmt::Display>(name: &T, candidates: &[T]) -> Lost {
    let shown = format!(
        "a reference is ambiguous after the sheet was built again: it could be any of {} walls",
        candidates.len()
    );
    let listed = texts(candidates).join(", ");
    ambiguous_as(
        shown,
        format!("{name} is ambiguous after a sketch change: {listed}"),
    )
}

fn ambiguous_as(shown: String, named: String) -> Lost {
    let places = crate::notice::FeatureError::from_text(&named).places;
    Lost::Ambiguous(
        crate::notice::FeatureError::new(shown)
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
    /// Found by the former name of a turned sweep's end (mitcad#7258), or
    /// by the other name of a cut's wall in a sheet (mitcad#7447): MitCad
    /// named the face otherwise, no change of the face did.
    former: bool,
    faces: Vec<FaceName>,
}

/// A name that finds nothing by itself, found again by rules 2 to 4.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Again<T> {
    /// The name it is found under.
    pub name: T,
    /// Why its own name finds nothing, which the warning of rule 5 says;
    /// None where MitCad's own naming changed (former names of turned
    /// ends, mitcad#7258): nothing to warn of.
    pub cause: Option<Cause>,
}

/// Looks the shape's faces up once, on the first name that needs them.
struct Faces<'a, K: Kernel> {
    kernel: &'a K,
    shape: &'a K::Shape,
    walls: CutWalls<'a>,
    listed: Option<Vec<Vec<FaceName>>>,
    former: Option<FormerEnds>,
    /// The cuts' own names of a sheet's walls, by `walls`.
    own: Option<OwnNames>,
}

impl<'a, K: Kernel> Faces<'a, K> {
    fn new(kernel: &'a K, shape: &'a K::Shape, walls: CutWalls<'a>) -> Self {
        Self {
            kernel,
            shape,
            walls,
            listed: None,
            former: None,
            own: None,
        }
    }

    fn candidates(&mut self, face: &FaceName) -> Result<Candidates, Lost> {
        match self.kernel.count_faces(self.shape, face) {
            Ok(0) => {}
            Ok(_) | Err(KernelError::Unsupported(_)) => {
                return Ok(Candidates {
                    exact: true,
                    former: false,
                    faces: vec![face.clone()],
                });
            }
            Err(error) => return Err(Lost::Failed(error.to_string())),
        }
        let (kernel, shape) = (self.kernel, self.shape);
        let listed = self.listed.get_or_insert_with(|| face_names(kernel, shape));
        // An end of a turned sweep by its former name (mitcad#7053).
        let former = self.former.get_or_insert_with(|| FormerEnds::of(listed));
        let now = former.now(face);
        if let Some(now) = &now
            && listed.iter().flatten().any(|name| name.matches(now))
        {
            return Ok(Candidates {
                exact: false,
                former: true,
                faces: vec![now.clone()],
            });
        }
        // A cut's wall by its other name (mitcad#7447).
        let walls = self.walls;
        let own = self.own.get_or_insert_with(|| OwnNames::of(walls));
        if !own.is_empty() {
            let found = own.found(listed, face);
            if !found.is_empty() {
                return Ok(Candidates {
                    exact: false,
                    former: true,
                    faces: found,
                });
            }
        }
        let mut found = renamed_candidates(listed, former, now.as_ref().unwrap_or(face));
        if found.is_empty() && !own.is_empty() {
            // A sketch change renamed the cut's wall too: the walls most
            // like it by the cuts' own names. (Not by the wall's own name:
            // what has that is another piece of it, mitcad#7766.)
            let meant = own.own(face);
            found = renamed_candidates(&own.listed(listed), former, &meant)
                .iter()
                .filter(|like| **like != meant)
                .flat_map(|like| own.found(listed, like))
                .collect();
            found.sort();
            found.dedup();
        }
        Ok(Candidates {
            exact: false,
            former: false,
            faces: found,
        })
    }

    /// The face `piece` is part of again ([`joined_again`]); None for a piece
    /// of a modelled thread or an end of a turned sweep, whose numbers count
    /// no pieces of one face.
    fn joined(&mut self, piece: &FaceName) -> Option<FaceName> {
        let (kernel, shape) = (self.kernel, self.shape);
        let listed = self.listed.get_or_insert_with(|| face_names(kernel, shape));
        let former = self.former.get_or_insert_with(|| FormerEnds::of(listed));
        if thread_piece(piece) || former.now(piece).is_some() {
            return None;
        }
        joined_again(listed, piece)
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
    find_face_in(kernel, shape, CutWalls::NONE, face)
}

/// [`find_face`] with the sheets' records of cuts' walls (mitcad#7447).
pub(crate) fn find_face_in<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    face: &FaceName,
) -> Result<Option<FaceName>, Lost> {
    Ok(face_again(kernel, shape, walls, face)?.map(|found| found.name))
}

/// [`find_face_in`] with what a warning says of it ([`Again::cause`]), for
/// what tells how it found the face.
pub(crate) fn face_again<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    face: &FaceName,
) -> Result<Option<Again<FaceName>>, Lost> {
    if let Some(whole) = coil_sides::saved_whole_face(kernel, shape, face) {
        return Ok(Some(Again {
            name: whole,
            cause: Some(Cause::Renamed(face.feature)),
        }));
    }
    let mut faces = Faces::new(kernel, shape, walls);
    let found = faces.candidates(face)?;
    if found.exact {
        return Ok(None);
    }
    if !found.former
        && let Some(then) = face_then(kernel, shape, face)?
    {
        return Ok(Some(then));
    }
    let name = match found.faces.as_slice() {
        // A piece of a modelled thread renumbered: the thread's one piece
        // (mitcad#1231); with several, nothing tells which one it was.
        [] if thread_piece(face) => match faces.thread_pieces(face).as_slice() {
            [one] => one.name.clone(),
            _ => return Err(Lost::Gone),
        },
        [] => return Err(Lost::Gone),
        [one] => one.clone(),
        several if found.former => return Err(ambiguous_wall(face, several)),
        several => return Err(ambiguous(face, several, std::slice::from_ref)),
    };
    let cause = if !found.former {
        Some(Cause::Renamed(face.feature))
    } else if faces
        .own
        .as_ref()
        .is_some_and(|own| own.joined(face, &name))
    {
        // The whole wall of a cut across a bend, for the piece of it the
        // sheet had in a panel or a bend (mitcad#7766).
        Some(Cause::Joined)
    } else {
        None
    };
    Ok(Some(Again { name, cause }))
}

/// Rule 3 for an edge: None when the name finds its edges, else the edge
/// name between the faces its faces find.
pub(crate) fn find_edge<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    edge: &EdgeName,
) -> Result<Option<EdgeName>, Lost> {
    find_edge_in(kernel, shape, CutWalls::NONE, edge)
}

/// [`find_edge`] with the sheets' records of cuts' walls (mitcad#7447).
pub(crate) fn find_edge_in<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    edge: &EdgeName,
) -> Result<Option<EdgeName>, Lost> {
    Ok(find_edge_near(kernel, shape, walls, edge, None)?.map(|found| found.name))
}

/// [`find_edge`] with what a warning says of it ([`Again::cause`]), for a
/// reference whose name found its edge on an earlier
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
    walls: CutWalls<'_>,
    edge: &EdgeName,
    near: Option<[f64; 3]>,
) -> Result<Option<Again<EdgeName>>, Lost> {
    let found = find_edge_by(kernel, shape, walls, edge, |tied| {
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
    walls: CutWalls<'_>,
    edge: &EdgeName,
) -> Result<Option<(Again<EdgeName>, bool)>, Lost> {
    match find_edge_by(kernel, shape, walls, edge, |tied| {
        on_one_circle(kernel, shape, tied).then(|| tied[0].clone())
    }) {
        // An arc that is a part of a longer one since a join (rule 7).
        Err(Lost::Part(part)) => match &part.whole {
            TopoName::Edge(whole) if on_one_circle(kernel, shape, std::slice::from_ref(whole)) => {
                Ok(Some((
                    Again {
                        name: whole.clone(),
                        cause: None,
                    },
                    true,
                )))
            }
            _ => Err(Lost::Part(part)),
        },
        found => found,
    }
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
            Some(RoleKey::Index(_) | RoleKey::Panel(_)) | None => false,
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
    walls: CutWalls<'_>,
    edge: &EdgeName,
    tie_break: impl FnOnce(&[EdgeName]) -> Option<EdgeName>,
) -> Result<Option<(Again<EdgeName>, bool)>, Lost> {
    if let Some(whole) = coil_sides::saved_whole_edge(kernel, shape, edge) {
        let cause = whole_maker(edge.faces(), whole.faces()).map(Cause::Renamed);
        return Ok(Some((Again { name: whole, cause }, false)));
    }
    let count = kernel.count_edges(shape, edge);
    if count > 1
        && edge.index.is_none()
        && let Ok(Some(one)) = edge_then(kernel, shape, edge)
    {
        // The merged faces share several edges, the name meant one.
        return Ok(Some((one, false)));
    }
    if count > 0 {
        return Ok(None);
    }
    if let Some(one) = edge_then(kernel, shape, edge)? {
        return Ok(Some((one, false)));
    }
    let mut faces = Faces::new(kernel, shape, walls);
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
    let maker = |name: &EdgeName| renamed_maker(edge.faces(), &[&a, &b], name.faces());
    let again = |name: EdgeName| Again {
        cause: maker(&name).map(Cause::Renamed),
        name,
    };
    match found.as_slice() {
        [] => {
            // An edge of a modelled thread's piece the thread renumbered
            // (mitcad#1231).
            if let Some(name) = thread_edge(&mut faces, edge, [&a, &b]) {
                return Ok(Some((again(name), false)));
            }
            // Or of a split face's piece an upstream change renumbered
            // (mitcad#3768, mitcad#3771).
            match piece_edge(&mut faces, edge, [&a, &b]) {
                Some(name) => {
                    let cause = maker(&name).map(|_| Cause::Renumbered);
                    Ok(Some((Again { name, cause }, false)))
                }
                None => Err(Lost::Gone),
            }
        }
        [one] => Ok(Some((again(one.clone()), false))),
        several => tie_break(several)
            .map(|chosen| Some((again(chosen), true)))
            .ok_or_else(|| {
                if [&a, &b].iter().any(|c| c.former && c.faces.len() > 1) {
                    ambiguous_wall(edge, several)
                } else {
                    ambiguous(edge, several, |e| e.faces())
                }
            }),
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
    let mut faces = Faces::new(kernel, shape, CutWalls::NONE);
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
/// meets another face of the vertex counts. A piece of a face that is one
/// face again counts as that face where one vertex alone is on the faces
/// (mitcad#8151).
pub(crate) fn find_vertex<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    vertex: &VertexName,
) -> Result<Option<VertexName>, Lost> {
    Ok(vertex_again(kernel, shape, CutWalls::NONE, vertex)?.map(|found| found.name))
}

/// [`find_vertex`] with what a warning says of it ([`Again::cause`]).
fn vertex_again<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    vertex: &VertexName,
) -> Result<Option<Again<VertexName>>, Lost> {
    if let Some(whole) = coil_sides::saved_whole_vertex(kernel, shape, vertex) {
        let cause = whole_maker(vertex.faces(), whole.faces()).map(Cause::Renamed);
        return Ok(Some(Again { name: whole, cause }));
    }
    let mut faces = Faces::new(kernel, shape, walls);
    let mut found = Vec::with_capacity(vertex.faces().len());
    for face in vertex.faces() {
        found.push(faces.candidates(face)?);
    }
    if found.iter().all(|c| c.exact) {
        // (Every face is there, but two of them can be one face now.)
        if kernel.vertex_point(shape, vertex).is_err() {
            return Ok(before_merge(kernel, shape, &[vertex], &[]));
        }
        return Ok(None);
    }
    let settled: Vec<FaceName> = found
        .iter()
        .filter(|c| c.faces.len() == 1)
        .map(|c| c.faces[0].clone())
        .collect();
    let mut chosen = Vec::with_capacity(found.len());
    // The saved pieces that are one face again, and the name with those as
    // saved and the other faces as found.
    let mut joined: Vec<FaceName> = Vec::new();
    let mut then = Vec::with_capacity(found.len());
    for (face, candidates) in vertex.faces().iter().zip(&found) {
        match candidates.faces.as_slice() {
            [] => {
                let whole = vertex.index.is_none().then(|| faces.joined(face)).flatten();
                let Some(whole) = whole else {
                    return before_merge(kernel, shape, &[vertex], &[])
                        .map(Some)
                        .ok_or(Lost::Gone);
                };
                chosen.push(whole);
                joined.push(face.clone());
                then.push(face.clone());
                continue;
            }
            [one] => chosen.push(one.clone()),
            several => {
                let near: Vec<&FaceName> = several
                    .iter()
                    .filter(|x| settled.iter().any(|s| faces.has_edge(x, s, None).is_some()))
                    .collect();
                match near.as_slice() {
                    [one] => chosen.push((*one).clone()),
                    _ if candidates.former => {
                        return Err(ambiguous_wall(face, several));
                    }
                    _ => return Err(ambiguous(face, several, std::slice::from_ref)),
                }
            }
        }
        then.extend(chosen.last().cloned());
    }
    let mut renamed = VertexName::new(chosen).ok_or(Lost::Gone)?;
    renamed.index = vertex.index;
    if !joined.is_empty() {
        let then = VertexName::new(then).ok_or(Lost::Gone)?;
        // (The kernel finds a point only where the name means one vertex.
        // Else the one it meant before the join merged its faces.)
        return match kernel.vertex_point(shape, &renamed) {
            Ok(_) => Ok(Some(Again {
                name: renamed,
                cause: Some(Cause::Joined),
            })),
            Err(_) => before_merge(kernel, shape, &[vertex, &then], &joined)
                .map(Some)
                .ok_or(Lost::Gone),
        };
    }
    let found: Vec<&Candidates> = found.iter().collect();
    Ok(Some(Again {
        cause: renamed_maker(vertex.faces(), &found, renamed.faces()).map(Cause::Renamed),
        name: renamed,
    }))
}

/// The vertex that the first of `names` to mean one meant before a join
/// merged faces of its bodies (mitcad#8151, W-663,
/// [`Kernel::vertex_before_merge`]), by its name now. A name saved while the
/// kernel could not merge those faces counts pieces that are one face now,
/// and today's name can fit several corners: none of them is chosen here.
/// `joined` are the saved pieces that are one face again ([`Faces::joined`]);
/// the kernel reads one as the whole face only where it was no piece before
/// the merge. The name with all of them whole is not asked for: it would find
/// the corner of another piece.
fn before_merge<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    names: &[&VertexName],
    joined: &[FaceName],
) -> Option<Again<VertexName>> {
    names
        .iter()
        .find_map(|name| {
            kernel
                .vertex_before_merge(shape, name, joined)
                .ok()
                .flatten()
        })
        .map(|name| Again {
            name,
            cause: Some(Cause::Joined),
        })
}

/// Rules 2 to 4 for any name: None when it finds what it names, else the
/// name it is found as, with what it is (`face`, `edge`, `vertex`) and
/// why its own name finds nothing ([`Again::cause`]).
pub(crate) fn find_name<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    walls: CutWalls<'_>,
    name: &TopoName,
) -> Result<Option<(Again<TopoName>, &'static str)>, Lost> {
    fn named<T>(found: Again<T>, name: fn(T) -> TopoName) -> Again<TopoName> {
        Again {
            name: name(found.name),
            cause: found.cause,
        }
    }
    Ok(match name {
        TopoName::Face(face) => face_again(kernel, shape, walls, face)?
            .map(|found| (named(found, TopoName::Face), "face")),
        TopoName::Edge(edge) => find_edge_near(kernel, shape, walls, edge, None)?
            .map(|found| (named(found, TopoName::Edge), "edge")),
        TopoName::Vertex(vertex) => vertex_again(kernel, shape, walls, vertex)?
            .map(|found| (named(found, TopoName::Vertex), "vertex")),
    })
}

/// The feature the warning of rule 5 names for an edge's or a vertex's name
/// read as a coil's whole faces (rule 6): that of the first face read
/// otherwise.
fn whole_maker(stored: &[FaceName], whole: &[FaceName]) -> Option<FeatureUid> {
    stored
        .iter()
        .find(|face| !whole.contains(face))
        .or_else(|| stored.first())
        .map(|face| face.feature)
}

/// The feature that made the first face of `stored`, each found as one of
/// its `candidates`, that a change renamed: that `found` has under another
/// name (the face whose sketch changed; the first face's where none has).
/// Not a face found by a former name, which MitCad renamed; None where
/// only such ones are renamed (mitcad#7258).
fn renamed_maker(
    stored: &[FaceName],
    candidates: &[&Candidates],
    found: &[FaceName],
) -> Option<FeatureUid> {
    let mut former = false;
    for (face, candidates) in stored.iter().zip(candidates) {
        if found.contains(face) {
            continue;
        }
        if candidates.former && candidates.faces.iter().any(|now| found.contains(now)) {
            former = true;
            continue;
        }
        return Some(face.feature);
    }
    if former {
        return None;
    }
    stored.first().map(|face| face.feature)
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
/// shows it after the feature's name. `notice::found_after` reads the
/// reason, for the person's words and for Auto Fix.
pub(crate) fn warning(
    features: &[Arc<FeatureEntry>],
    what: &str,
    stored: &dyn std::fmt::Display,
    found: &dyn std::fmt::Display,
    cause: Cause,
) -> String {
    match cause {
        Cause::Renamed(maker) => {
            let sketch = changed_sketch(features, maker);
            format!("{what} {stored} found as {found} after a change in {sketch}")
        }
        Cause::Joined => {
            format!("{what} {stored} found as {found} after an earlier change joined its pieces")
        }
        Cause::Renumbered => format!(
            "{what} {stored} found as {found} after an earlier change renumbered the pieces of its face"
        ),
    }
}

/// The name `stored` is found under, with the warning of rule 5 where a
/// change of the design renamed it ([`Again::cause`], mitcad#7258).
pub(crate) fn taken<R: super::geom_ref::Resolver, T: std::fmt::Display>(
    r: &mut R,
    what: &str,
    stored: &T,
    found: Again<T>,
) -> T {
    if let Some(cause) = found.cause {
        r.renamed(what, &stored.to_string(), &found.name.to_string(), cause);
    }
    found.name
}

/// Names of features as features resolve them: what a feature reads is
/// recorded, and a name found by the fallback leaves a warning.
impl<K: Kernel> EvalContext<'_, K> {
    /// The walls of cuts the sheets at the feature's point of the timeline
    /// tell (mitcad#7447).
    pub(crate) fn cut_walls(&self) -> CutWalls<'_> {
        CutWalls::of(Some(self.env.sheets))
    }

    /// [`Self::cut_walls`] for the names on `body` (mitcad#7797).
    pub(crate) fn cut_walls_on(&self, body: BodyUid) -> CutWalls<'_> {
        self.cut_walls().on(body)
    }

    /// Warns that `stored` was found as `found`, and why (rule 5).
    pub(crate) fn found_renamed(
        &mut self,
        what: &str,
        stored: &dyn std::fmt::Display,
        found: &dyn std::fmt::Display,
        cause: impl Into<Cause>,
    ) {
        let message = warning(self.env.features, what, stored, found, cause.into());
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
        match face_again(self.kernel, shape, self.cut_walls_on(body), face) {
            Ok(None) => Ok(face.clone()),
            Ok(Some(found)) => Ok(taken(self, "face", face, found)),
            Err(lost) => Err(lost.message(|| missing_face(&*self, body, face))),
        }
    }

    /// [`EvalContext::face_on`] for a face that an older design may have named
    /// by the first of its pieces though it was one face (W-847,
    /// `file/whole_profile_faces.rs`): where the name finds nothing, the whole
    /// face that a join made of such pieces, with the warning of rule 5.
    pub(crate) fn whole_face_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        face: &FaceName,
    ) -> Result<FaceName, String> {
        if matches!(self.kernel.count_faces(shape, face), Ok(0))
            && let Some(name) = whole_since_join(self.kernel, shape, face)
        {
            let cause = Some(Cause::Joined);
            return Ok(taken(self, "face", face, Again { name, cause }));
        }
        self.face_on(body, shape, face)
    }

    /// [`EvalContext::face_on`] with the caller's message for a face that
    /// is gone.
    pub(crate) fn face_or(
        &mut self,
        (body, shape): (BodyUid, &K::Shape),
        face: &FaceName,
        gone: impl FnOnce() -> String,
    ) -> Result<FaceName, String> {
        match face_again(self.kernel, shape, self.cut_walls_on(body), face) {
            Ok(None) => Ok(face.clone()),
            Ok(Some(found)) => Ok(taken(self, "face", face, found)),
            Err(lost) => Err(lost.message(gone)),
        }
    }

    /// [`EvalContext::face_on`] for each face; the names of all parts of a
    /// face a join's merge made ([`listed_parts`]) find that face, each of
    /// them, without a warning.
    pub fn faces_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        faces: &[FaceName],
    ) -> Result<Vec<FaceName>, String> {
        let kernel = self.kernel;
        let parts = listed_parts(
            faces,
            |face| matches!(kernel.count_faces(shape, face), Ok(0)),
            |face| kernel.face_before_merge(shape, face).ok().flatten(),
        );
        faces
            .iter()
            .map(
                |face| match parts.iter().find(|part| part.all && part.name == *face) {
                    Some(part) => Ok(part.whole.clone()),
                    None => self.face_on(body, shape, face),
                },
            )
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
        let found = match find_edge_near(self.kernel, shape, self.cut_walls_on(body), edge, near) {
            Ok(None) => {
                if may_be_renamed(edge)
                    && let Some(at) = edge_middle(self.kernel, shape, edge)
                {
                    self.edge_places.push((edge.clone(), at));
                }
                edge.clone()
            }
            Ok(Some(found)) => taken(self, "edge", edge, found),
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
    /// face's edge ([`joined_piece_edges`], mitcad#5129), and the names of
    /// all parts of an edge a join's merge made ([`listed_parts`]) as that
    /// edge, without a warning: the list still means the same edge, all of
    /// it. Such a name gives the same edge as its sibling's.
    pub fn edges_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edges: &[EdgeName],
    ) -> Result<Vec<EdgeName>, String> {
        self.edges_found(body, shape, edges, false)
    }

    /// [`EvalContext::edges_on`] for a feature that takes the tangent chain
    /// of each edge (a fillet's or chamfer's set with Tangent Chain on): the
    /// edge of a single piece of a face that is one face again is that
    /// face's edge too, as the chain holds all of it (mitcad#7604), with
    /// the warning that an earlier change joined the pieces.
    pub(crate) fn chained_edges_on(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edges: &[EdgeName],
    ) -> Result<Vec<EdgeName>, String> {
        self.edges_found(body, shape, edges, true)
    }

    fn edges_found(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edges: &[EdgeName],
        chained: bool,
    ) -> Result<Vec<EdgeName>, String> {
        let kernel = self.kernel;
        let parts = listed_parts(
            edges,
            |edge| kernel.count_edges(shape, edge) == 0,
            |edge| kernel.edge_before_merge(shape, edge).ok().flatten(),
        );
        let mut joined: Vec<JoinedEdge> = parts
            .into_iter()
            .filter(|part| part.all || chained)
            .map(|part| JoinedEdge {
                name: part.name,
                found: part.whole,
                alone: !part.all,
            })
            .collect();
        joined.extend(joined_piece_edges(kernel, shape, edges, chained));
        edges
            .iter()
            .map(|edge| match joined.iter().find(|j| j.name == *edge) {
                Some(joined) => {
                    if joined.alone {
                        self.found_renamed("edge", edge, &joined.found, Cause::Joined);
                    }
                    self.found_edges.push(edge.clone());
                    Ok(joined.found.clone())
                }
                None => self.edge_on(body, shape, edge),
            })
            .collect()
    }

    /// The name the kernel gets for a vertex of the body (rules 1, 4 and
    /// 5); a vertex whose faces are gone is left to the kernel, as before.
    pub fn vertex_on(
        &mut self,
        (body, shape): (BodyUid, &K::Shape),
        vertex: &VertexName,
    ) -> Result<VertexName, String> {
        match vertex_again(self.kernel, shape, self.cut_walls_on(body), vertex) {
            Ok(None) | Err(Lost::Gone) => Ok(vertex.clone()),
            Ok(Some(found)) => Ok(taken(self, "vertex", vertex, found)),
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
    (body, shape): (BodyUid, &<R::Kernel as Kernel>::Shape),
    face: &FaceName,
) -> Result<FaceName, String> {
    match face_again(r.kernel(), shape, CutWalls::of(r.sheets()).on(body), face) {
        Ok(None) => Ok(face.clone()),
        Err(Lost::Gone) => {
            // A piece of a face that is whole again: the whole face, as a
            // sketch on such a piece lies on it (`sketch::whole_face`,
            // mitcad#3554). Not for edges and their faces, whose lost pieces
            // stay lost with their candidates (mitcad#1794).
            let listed = face_names(r.kernel(), shape);
            match whole_again(&listed, face) {
                Some(whole) => {
                    r.renamed("face", &face.to_string(), &whole.to_string(), Cause::Joined);
                    Ok(whole)
                }
                None => Ok(face.clone()),
            }
        }
        Err(Lost::Part(part)) => match part.whole {
            // (The larger face lies in the same surface.)
            TopoName::Face(name) => Ok(taken(
                r,
                "face",
                face,
                Again {
                    name,
                    cause: Some(Cause::Joined),
                },
            )),
            _ => Err(part.message()),
        },
        Ok(Some(found)) => Ok(taken(r, "face", face, found)),
        Err(lost) => Err(lost.message(String::new)),
    }
}

pub(crate) fn edge_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    (body, shape): (BodyUid, &<R::Kernel as Kernel>::Shape),
    edge: &EdgeName,
) -> Result<EdgeName, String> {
    let found = find_edge_near(
        r.kernel(),
        shape,
        CutWalls::of(r.sheets()).on(body),
        edge,
        None,
    );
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
    (body, shape): (BodyUid, &<R::Kernel as Kernel>::Shape),
    edge: &EdgeName,
) -> Result<EdgeName, String> {
    match find_edge_on_one_circle(r.kernel(), shape, CutWalls::of(r.sheets()).on(body), edge) {
        Ok(Some((found, true))) => Ok(found.name),
        found => edge_found(r, edge, found.map(|f| f.map(|(found, _)| found))),
    }
}

/// [`edge_for`] for a reference that reads only the line or circle an edge lies
/// on, as an axis does: a longer edge that a join made of it and others lies
/// on the same one (rule 7).
pub(crate) fn edge_of_axis_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    (body, shape): (BodyUid, &<R::Kernel as Kernel>::Shape),
    edge: &EdgeName,
) -> Result<EdgeName, String> {
    use crate::datum::CurveGeometry;
    let walls = CutWalls::of(r.sheets()).on(body);
    let found = match find_edge_near(r.kernel(), shape, walls, edge, None) {
        Err(Lost::Part(part)) => match &part.whole {
            TopoName::Edge(whole)
                if matches!(
                    r.kernel().edge_geometry(shape, whole),
                    Ok(CurveGeometry::Line { .. } | CurveGeometry::Circle { .. })
                ) =>
            {
                Ok(Some(Again {
                    name: whole.clone(),
                    cause: Some(Cause::Joined),
                }))
            }
            _ => Err(Lost::Part(part)),
        },
        found => found,
    };
    edge_found(r, edge, found)
}

/// What a resolver takes for `edge` found as `found` by rule 3: a name that
/// is gone goes to the kernel as it is; a renamed one warns.
fn edge_found<R: super::geom_ref::Resolver>(
    r: &mut R,
    edge: &EdgeName,
    found: Result<Option<Again<EdgeName>>, Lost>,
) -> Result<EdgeName, String> {
    match found {
        Ok(None) | Err(Lost::Gone) => Ok(edge.clone()),
        Ok(Some(found)) => Ok(taken(r, "edge", edge, found)),
        Err(lost) => Err(lost.message(String::new)),
    }
}

pub(crate) fn vertex_for<R: super::geom_ref::Resolver>(
    r: &mut R,
    (body, shape): (BodyUid, &<R::Kernel as Kernel>::Shape),
    vertex: &VertexName,
) -> Result<VertexName, String> {
    match vertex_again(r.kernel(), shape, CutWalls::of(r.sheets()).on(body), vertex) {
        Ok(None) | Err(Lost::Gone) => Ok(vertex.clone()),
        Ok(Some(found)) => Ok(taken(r, "vertex", vertex, found)),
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

    fn renamed_candidates(faces: &[Vec<FaceName>], reference: &FaceName) -> Vec<FaceName> {
        super::renamed_candidates(faces, &FormerEnds::of(faces), reference)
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
        joined_edges_of(shape, names, false)
    }

    /// [`joined_edges`] of a list whose edges are taken with their chains
    /// (`chained`) or not.
    fn joined_edges_of(shape: &MockShape, names: &[&str], chained: bool) -> Vec<(String, String)> {
        let edges: Vec<EdgeName> = names.iter().map(|n| n.parse().unwrap()).collect();
        joined_piece_edges(&MockKernel::default(), shape, &edges, chained)
            .into_iter()
            .map(|edge| (edge.name.to_string(), edge.found.to_string()))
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
        // With its tangent chain it is the face's edge (mitcad#7604).
        assert_eq!(
            joined_edges_of(&joined, &names[1..], true),
            vec![(names[1].to_owned(), whole.clone())]
        );
        // Still split (the pieces renumbered): the piece rules decide.
        let p02 = piece("#0#2");
        let split = body(&[&p00, &p02, side], &[(&p00, side), (&p02, side)]);
        assert!(joined_edges(&split, &names).is_empty());
        assert_eq!(joined_again(&[vec![face(&p00)]], &face(&p01)), None);
        // The face meets the side twice: which edge is not told.
        let twice = body(&[&p0, side], &[(&p0, side), (&p0, side)]);
        assert!(joined_edges(&twice, &names).is_empty());
        assert!(joined_edges_of(&twice, &names[1..], true).is_empty());
        // A name that finds its edge is left as it is.
        let kept = body(&[&p00, &p01, side], &[(&p00, side), (&p01, side)]);
        assert!(joined_edges(&kept, &names).is_empty());
    }

    /// mitcad#8151: a kernel repair made the numbered pieces of a tile's foot
    /// one face again, and a move from the corner of piece `#1` found no
    /// vertex. The one corner that the whole face has with the name's other
    /// faces is found, with the warning that the pieces were joined; not
    /// where the kernel finds no single one, where the face is still in
    /// pieces, or for a name that numbers the vertex.
    #[test]
    fn a_vertex_on_a_piece_of_a_face_that_is_one_face_again_finds_its_corner() {
        let foot = "F57:start(r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]})";
        let (left, right) = ("F51:side0#0", "F51:side1#1");
        let corner = |foot: &str| -> VertexName {
            VertexName::new(vec![face(left), face(right), face(foot)]).unwrap()
        };
        let saved = corner(&format!("{foot}#1"));
        let whole = corner(foot);
        let kernel = MockKernel::default();
        let joined = body(&[left, right, foot], &[]);
        assert_eq!(
            vertex_again(&kernel, &joined, CutWalls::NONE, &saved),
            Err(Lost::Gone)
        );
        kernel
            .vertex_points
            .borrow_mut()
            .insert(whole.to_string(), [1.0, 2.0, 3.0]);
        assert_eq!(
            vertex_again(&kernel, &joined, CutWalls::NONE, &saved),
            Ok(Some(Again {
                name: whole,
                cause: Some(Cause::Joined),
            }))
        );
        let mut numbered = saved.clone();
        numbered.index = Some(1);
        assert_eq!(
            vertex_again(&kernel, &joined, CutWalls::NONE, &numbered),
            Err(Lost::Gone)
        );
        let (p0, p2) = (format!("{foot}#0"), format!("{foot}#2"));
        let split = body(&[left, right, &p0, &p2], &[]);
        assert_eq!(
            vertex_again(&kernel, &split, CutWalls::NONE, &saved),
            Err(Lost::Gone)
        );
    }

    /// W-663: the join's faces merge again, and two corners fit the whole
    /// faces of the saved name (no single point): the corner it meant before
    /// the merge is found, by its name now; so it is where every face of the
    /// name is there but two are one face. None where the kernel knows none.
    #[test]
    fn a_vertex_two_corners_fit_is_the_one_it_was_before_the_merge() {
        let foot = "F57:start(r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]})";
        let (left, right) = ("F51:side0#0", "F51:side1#1");
        let corner = |foot: &str| -> VertexName {
            VertexName::new(vec![face(left), face(right), face(foot)]).unwrap()
        };
        let mut now = corner(foot);
        now.index = Some(0);
        let kernel = MockKernel::default();
        let joined = body(&[left, right, foot], &[]);
        // (The piece is asked for as saved, and told to be one face again.)
        let piece = corner(&format!("{foot}#1"));
        let asked = format!("{piece} {foot}#1 whole");
        // (By the number it had among the corners of these faces then.)
        let mut numbered = corner(foot);
        numbered.index = Some(3);
        let by_number = numbered.to_string();
        for (saved, asked, lost) in [
            (piece, asked, Err(Lost::Gone)),
            (corner(foot), corner(foot).to_string(), Ok(None)),
            (numbered, by_number, Ok(None)),
        ] {
            kernel.vertices_before_merge.borrow_mut().clear();
            assert_eq!(vertex_again(&kernel, &joined, CutWalls::NONE, &saved), lost);
            kernel
                .vertices_before_merge
                .borrow_mut()
                .insert(asked, now.to_string());
            assert_eq!(
                vertex_again(&kernel, &joined, CutWalls::NONE, &saved),
                Ok(Some(Again {
                    name: now.clone(),
                    cause: Some(Cause::Joined),
                }))
            );
        }
    }

    /// W-768: two blocks with flush tops are joined. The top of the first was in
    /// pieces and the second's is one; all are one face now, which meets the
    /// back in two edges. An edge saved before finds the edge it is, by its
    /// piece or, saved without a number, of the two that fit now; so does a
    /// face. A name that means several of either then is left as it is.
    #[test]
    fn a_name_is_the_edge_or_face_it_was_before_the_merge() {
        let (top, back) = ("F2:end(r{c1})", "F2:side(c1)");
        let shape = body(&[top, back], &[(top, back), (top, back)]);
        let piece = format!("{top}#1");
        let now = format!("{}#1", between(top, back));
        let mut on = OnBody::new(shape.clone());
        let saved = [between(&piece, back), between(top, back)];
        for name in &saved {
            let edge: EdgeName = name.parse().unwrap();
            on.kernel.edges_before_merge.borrow_mut().clear();
            assert_ne!(
                edge_for(&mut on, (BODY, &shape), &edge),
                Ok(now.parse().unwrap())
            );
            on.kernel
                .edges_before_merge
                .borrow_mut()
                .insert(name.clone(), (now.clone(), 0, 1));
            assert_eq!(
                edge_for(&mut on, (BODY, &shape), &edge),
                Ok(now.parse().unwrap())
            );
        }
        on.kernel
            .faces_before_merge
            .borrow_mut()
            .insert(piece.clone(), (back.to_owned(), 0, 1));
        let found = face_again(&on.kernel, &shape, CutWalls::NONE, &face(&piece));
        assert_eq!(found.unwrap().unwrap().name, face(back));
        assert_eq!(
            on.said,
            saved.map(|name| format!(
                "edge {name} found as {now} after an earlier change joined its pieces"
            ))
        );
    }

    /// W-768: an edge or face that is only a part of a longer or larger one
    /// since a join is not taken for it (mitcad#1794), and the message says
    /// which reference to pick again. A reference to the plane or line alone
    /// takes the whole, and so does a list that names every part.
    #[test]
    fn a_part_of_a_merged_edge_or_face_is_taken_only_where_the_whole_is_meant() {
        let (top, back) = ("F2:end(r{c1})", "F2:side(c1)");
        let shape = body(&[top, back], &[(top, back)]);
        let whole = between(top, back);
        let pieces = [0, 1].map(|k| format!("{top}#{k}"));
        let mut on = OnBody::new(shape.clone());
        for (k, piece) in pieces.iter().enumerate() {
            let edge = between(piece, back);
            let mut edges = on.kernel.edges_before_merge.borrow_mut();
            edges.insert(edge, (whole.clone(), k, 2));
            let mut faces = on.kernel.faces_before_merge.borrow_mut();
            faces.insert(piece.clone(), (top.to_owned(), k, 2));
        }
        let edges: Vec<EdgeName> = pieces
            .iter()
            .map(|piece| between(piece, back).parse().unwrap())
            .collect();
        let error = edge_for(&mut on, (BODY, &shape), &edges[0]).unwrap_err();
        let error = crate::notice::FeatureError::from_text(&error);
        assert!(error.message.ends_with("pick it again"), "{error:?}");
        assert_eq!(
            error.places,
            [crate::notice::NoticePlace::edge(edges[0].to_string())]
        );
        let detail = error.agent_text().to_owned();
        assert!(
            detail.contains(&format!("has no edge {}", edges[0])),
            "{detail}"
        );
        assert!(face_again(&on.kernel, &shape, CutWalls::NONE, &face(&pieces[0])).is_err());
        assert!(on.said.is_empty());
        // The plane and the line are the whole's too, with the warning.
        assert_eq!(
            face_for(&mut on, (BODY, &shape), &face(&pieces[0])),
            Ok(face(top))
        );
        assert_eq!(
            edge_of_axis_for(&mut on, (BODY, &shape), &edges[0]),
            Ok(whole.parse().unwrap())
        );
        assert_eq!(on.said.len(), 2);
        // Every part listed, or not.
        let listed = |names: &[EdgeName]| -> Vec<bool> {
            listed_parts(
                names,
                |edge| on.kernel.count_edges(&shape, edge) == 0,
                |edge| on.kernel.edge_before_merge(&shape, edge).unwrap(),
            )
            .iter()
            .map(|part| part.all)
            .collect()
        };
        assert_eq!(listed(&edges), [true, true]);
        assert_eq!(listed(&edges[..1]), [false]);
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
            let mut faces = Faces::new(&kernel, &threaded, CutWalls::NONE);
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

    /// The body of [`OnBody`].
    const BODY: BodyUid = BodyUid {
        feature: FeatureUid(2),
        index: 0,
    };

    /// Resolves references on one body, as a joint does, and keeps the
    /// warnings.
    struct OnBody {
        kernel: MockKernel,
        shape: MockShape,
        said: Vec<String>,
    }

    impl OnBody {
        fn new(shape: MockShape) -> Self {
            Self {
                kernel: MockKernel::default(),
                shape,
                said: Vec::new(),
            }
        }
    }

    impl crate::features::geom_ref::Resolver for OnBody {
        type Kernel = MockKernel;

        fn kernel(&self) -> &MockKernel {
            &self.kernel
        }

        fn name(&self, uid: FeatureUid) -> String {
            uid.to_string()
        }

        fn datum(&mut self, uid: FeatureUid) -> Result<crate::datum::Datum, String> {
            Err(format!("{uid} has no datum here"))
        }

        fn joint_origin(&self, _uid: FeatureUid) -> bool {
            false
        }

        fn shape(&mut self, _body: BodyUid) -> Result<MockShape, String> {
            Ok(self.shape.clone())
        }

        fn sketch(
            &mut self,
            uid: FeatureUid,
        ) -> Result<Arc<crate::features::SketchOutput>, String> {
            Err(format!("{uid} has no sketch here"))
        }

        fn renamed(&mut self, what: &str, stored: &str, found: &str, cause: Cause) {
            self.said.push(warning(&[], what, &stored, &found, cause));
        }
    }

    /// The result of a feature that failed with `error`, as
    /// `needs_edge_place` reads it.
    fn failed(error: &str) -> crate::recompute::FeatureResult<()> {
        crate::recompute::FeatureResult {
            uid: FeatureUid(9),
            status: crate::recompute::FeatureStatus::failed(error),
            output: None,
            applied_warnings: None,
        }
    }

    /// mitcad#7261: a piece of a face whole again (mitcad#3554) finds the
    /// whole face and says that an earlier change joined the pieces: a cut
    /// taken away as well as a sketch edit, so no sketch is named. A face
    /// whose sketch key changed names its sketch as before (here the
    /// feature, which no timeline names).
    #[test]
    fn a_whole_face_warns_of_the_joined_pieces_and_no_sketch() {
        let whole = "F3:start(r{c1[c4,c2],c2[c1,c3]})";
        let piece = face(&format!("{whole}#0"));
        let mut on = OnBody::new(body(&[whole, "F3:end(r{c1})"], &[]));
        let shape = on.shape.clone();
        assert_eq!(face_for(&mut on, (BODY, &shape), &piece), Ok(face(whole)));
        assert_eq!(
            on.said,
            [format!(
                "face {piece} found as {whole} after an earlier change joined its pieces"
            )]
        );
        let mut on = OnBody::new(body(&["F3:side(c1[c4,c9])"], &[]));
        let shape = on.shape.clone();
        let renamed = face("F3:side(c1[c4,c9])");
        assert_eq!(
            face_for(&mut on, (BODY, &shape), &face("F3:side(c1[c4,c2])")),
            Ok(renamed)
        );
        assert_eq!(
            on.said,
            ["face F3:side(c1[c4,c2]) found as F3:side(c1[c4,c9]) after a change in F3"]
        );
    }

    /// mitcad#7261: an edge on a renumbered piece of a split face
    /// (mitcad#3768, mitcad#3771) says that an earlier change renumbered the
    /// pieces and names no sketch, also where a feature's projection finds
    /// it ([`find_name`]). An edge on a face whose sketch key changed names
    /// its sketch as before.
    #[test]
    fn an_edge_on_a_renumbered_piece_warns_of_the_pieces_and_no_sketch() {
        let end = "F2:side(c7[c6,c8])";
        let (main, island) = (format!("{end}#1"), format!("{end}#0"));
        let (bottom, letter) = ("F2:start(r{c7})", "F49:side(c1)");
        let shape = body(
            &[&main, &island, bottom, letter],
            &[(&main, bottom), (&main, letter), (&island, letter)],
        );
        let saved: EdgeName = between(&island, bottom).parse().unwrap();
        let now: EdgeName = between(&main, bottom).parse().unwrap();
        let mut on = OnBody::new(shape.clone());
        assert_eq!(edge_for(&mut on, (BODY, &shape), &saved), Ok(now.clone()));
        assert_eq!(
            on.said,
            [format!(
                "edge {saved} found as {now} after an earlier change renumbered the pieces of its \
                 face"
            )]
        );
        // As a sketch's projection finds it.
        let as_found = |name: EdgeName, cause: Cause| {
            Ok(Some((
                Again {
                    name: TopoName::Edge(name),
                    cause: Some(cause),
                },
                "edge",
            )))
        };
        assert_eq!(
            find_name(&on.kernel, &shape, CutWalls::NONE, &TopoName::Edge(saved)),
            as_found(now, Cause::Renumbered)
        );
        let renamed: EdgeName = between("F2:side(c7[c6,c2])#1", bottom).parse().unwrap();
        assert_eq!(
            find_name(
                &on.kernel,
                &shape,
                CutWalls::NONE,
                &TopoName::Edge(renamed.clone())
            ),
            as_found(
                between(&main, bottom).parse().unwrap(),
                Cause::Renamed(FeatureUid(2))
            ),
            "{renamed}"
        );
    }

    /// The person's message and the names of the tie that `lost` is.
    fn tie(lost: Lost) -> crate::notice::FeatureError {
        match lost {
            Lost::Ambiguous(text) => crate::notice::FeatureError::from_text(&text),
            other => panic!("no tie: {other:?}"),
        }
    }

    /// mitcad#7261: a tie names a sketch change only where the faces' sketch
    /// keys changed. The chamfer on a modelled thread's piece that is gone is
    /// as like the chamfers on two other pieces, and its sketch's curves are
    /// as they were: the message names no sketch, for the face and for its
    /// edge. Either tie still has the edge's place saved.
    #[test]
    fn a_tie_names_a_sketch_change_only_where_a_sketch_key_changed() {
        use crate::document::needs_edge_place;
        let kernel = MockKernel::default();
        let end = "F2:end(r{c1})";
        let chamfer = |n: u32| format!("F5:chamfer(E{{F2:side(c1)|F3:thread(F2:side(c1))#{n}}}#0)");
        let (gone, one, two) = (chamfer(22), chamfer(20), chamfer(21));
        let shape = body(&[&one, &two, end], &[(&one, end), (&two, end)]);
        let error = tie(find_face(&kernel, &shape, &face(&gone)).unwrap_err());
        assert_eq!(
            error.message,
            "a reference is ambiguous after an earlier change: it could be any of 2 candidates"
        );
        assert_eq!(
            error.agent_text(),
            format!("{gone} is ambiguous after an earlier change: {one}, {two}")
        );
        let edge: EdgeName = between(&gone, end).parse().unwrap();
        let error = tie(find_edge(&kernel, &shape, &edge).unwrap_err());
        assert!(!error.message.contains("sketch"), "{}", error.message);
        assert_eq!(
            error.agent_text(),
            format!(
                "{edge} is ambiguous after an earlier change: {}, {}",
                between(&one, end),
                between(&two, end)
            )
        );
        assert_eq!(
            needs_edge_place(&failed(&error.text()), &edge),
            Some(true),
            "{}",
            error.agent_text()
        );
        // The segment's ends changed: a sketch change, as before.
        let (left, right) = ("F2:side(c1[c5,c7])", "F2:side(c1[c7,c6])");
        let shape = body(&[left, right, end], &[(left, end), (right, end)]);
        let edge: EdgeName = between("F2:side(c1[c4,c2])", end).parse().unwrap();
        let error = tie(find_edge(&kernel, &shape, &edge).unwrap_err());
        assert_eq!(
            error.message,
            "a reference is ambiguous after a sketch change: it could be any of 2 candidates"
        );
        assert!(
            error
                .agent_text()
                .starts_with(&format!("{edge} is ambiguous after a sketch change: ")),
            "{}",
            error.agent_text()
        );
        assert_eq!(needs_edge_place(&failed(&error.text()), &edge), Some(true));
        assert_eq!(
            needs_edge_place(&failed("the body has no such edge"), &edge),
            Some(false)
        );
    }
}
