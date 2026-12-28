// SPDX-License-Identifier: MIT
//! Faces a split line cut into pieces, whole again (mitcad#6526).
//!
//! A piece's name is the split line's own five numbers (62, its feature id,
//! a stamp, 0, the piece's number) and then the name of the face it cut
//! *(NIST's CTC 2, CTC 4 and FTC 8)*. A blend made before the split line ran
//! along one face, not along its pieces: FTC 8's front wall, whose fillets at
//! its top and foot met three pieces, and whose upright corners' fillets took
//! the pieces beside theirs for faces their edges ended on.

use std::collections::BTreeMap;

use super::{edge_faces, in_history_order, made_later, neighbours};
use mitcad_asm::brep::Body;

/// The first number of a split line's name for a piece.
const PIECE: i64 = 62;
/// How many numbers it puts before the name of the face it cut.
const OWN: usize = 5;

/// The split line that cut a face and the name the face had: where every one
/// of the piece's names tells the same.
fn cut_face(names: &[Vec<i64>]) -> Option<(i64, &[i64])> {
    let of = |n: &Vec<i64>| -> Option<i64> {
        (n.first() == Some(&PIECE) && n.len() >= 2 * OWN).then(|| n[1])
    };
    let first = names.first()?;
    let (split, face) = (of(first)?, &first[OWN..]);
    names[1..]
        .iter()
        .all(|n| of(n) == Some(split) && n[OWN..] == *face)
        .then_some((split, face))
}

/// The body with the pieces of each face a split line cut joined again, and
/// its faces' names: the first piece has the edges of them all but those
/// between them, and the name the face had; the others are left without edges
/// and names, so that the faces keep their numbers. A face is joined where its
/// pieces lie on one surface and no face round them was made after the split
/// line (that one met the pieces); `order` as for
/// [`super::blend_edges_ordered`]. None where there is nothing to join.
#[allow(clippy::type_complexity)]
pub(super) fn whole_faces(
    body: &Body,
    ids: &[Vec<Vec<i64>>],
    order: &[u32],
) -> Option<(Body, Vec<Vec<Vec<i64>>>)> {
    let mut cut: BTreeMap<(i64, &[i64]), Vec<usize>> = BTreeMap::new();
    for (f, names) in ids.iter().enumerate().take(body.faces.len()) {
        if let Some(face) = cut_face(names) {
            cut.entry(face).or_default().push(f);
        }
    }
    cut.retain(|_, pieces| pieces.len() > 1);
    if cut.is_empty() {
        return None;
    }
    let faces_of = edge_faces(body);
    let ranked = in_history_order(ids, order);
    let mut joined: Option<(Body, Vec<Vec<Vec<i64>>>)> = None;
    for ((_, name), pieces) in cut {
        let first = pieces[0];
        let surface = body.surfaces.get(body.faces[first].surface);
        let one = pieces.iter().all(|&f| {
            body.surfaces.get(body.faces[f].surface) == surface
                && body.faces[f].reversed == body.faces[first].reversed
                && neighbours(body, &faces_of, f)
                    .into_iter()
                    .all(|(_, g)| pieces.contains(&g) || !made_later(&ranked, g, f))
        });
        if !one {
            continue;
        }
        let (whole, names) = joined.get_or_insert_with(|| (body.clone(), ids.to_vec()));
        // An edge between two pieces is none of the face's.
        let inside = |edge: usize| {
            faces_of
                .get(edge)
                .is_some_and(|on| on.len() > 1 && on.iter().all(|f| pieces.contains(f)))
        };
        let mut loops = Vec::new();
        for &f in &pieces {
            names[f].clear();
            for mut l in std::mem::take(&mut whole.faces[f].loops) {
                l.retain(|c| !inside(c.edge));
                if !l.is_empty() {
                    loops.push(l);
                }
            }
        }
        whole.faces[first].loops = loops;
        names[first] = vec![name.to_vec()];
    }
    joined
}
