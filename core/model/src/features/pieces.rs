// SPDX-License-Identifier: MIT
//! Body ids of the pieces a feature splits a body into (mitcad#408).
//!
//! A cut or intersection (an extrusion's and the other profile features',
//! a combine's, a primitive's, a pattern's or mirror's copies), a split
//! body or an assembly-scoped cut that leaves a body in several pieces
//! gives the body's id to one piece and new ids of the feature
//! (`<feature>.b0`, …) to the others. The first time the pieces come in
//! geometric order: the first keeps the body. The feature then remembers
//! each piece's volume and centre of mass ([`PieceGroup`], saved with the
//! feature in the design file), and later evaluations give the ids by
//! matching the pieces with the remembered ones, so that an upstream edit
//! that changes the order or the number of the pieces does not hand a later
//! feature's body to another piece:
//!
//! - A piece matches a remembered one when its volume is within a factor of
//!   two of it and its centre moved less than a quarter of the size of the
//!   pieces (the diagonal of their bounding box). The closest pairs are
//!   taken first; ties go to the remembered piece listed first, then to the
//!   piece first in geometric order.
//! - The body split keeps its id for the piece that matches it. Without a
//!   match it takes the piece left that comes closest to it (volume and
//!   centre), and the features that name the body warn that it is another
//!   piece now; when every piece matches another remembered piece, the body
//!   is gone.
//! - A remembered piece without a match is gone: its id goes to no other
//!   piece (it stays remembered, so a piece like it that comes back gets it
//!   again). Remove Body passes such a body by with a warning; other
//!   features that name it fail saying so. Pieces without a match get new
//!   ids.
//!
//! A combine's join of bodies that stay apart (mitcad#2986) names its
//! pieces so too, except that the piece holding the target always keeps
//! the target's id (`piece_ids_first_own`).
//!
//! A split by a single plane (`piece_ids_by_sides`, Split Body's, mitcad#3846)
//! also knows which side of the plane each piece lies on. When there is at
//! most one piece on each side, and the pieces remembered as made by the
//! last evaluation (not gone) are one on each of those same sides (their
//! centres judged against the plane as it is now), each piece continues
//! the remembered piece on its side whatever its volume and centre did: a
//! box made 2.5 times longer keeps its upper and lower pieces. The one
//! exception is a piece that matches, as above, a remembered piece now
//! gone on its side whose id the split gave before the continued one's (a
//! piece an evaluation of an earlier version lost and gave a new id): it
//! takes that older id back, and the newer one is gone. More pieces on a
//! side, sides that differ from the remembered ones (a piece truly
//! removed, a kept side changed) or a remembered centre on the plane keep
//! the matching above.
//!
//! A split surface body's pieces (Split Body's, mitcad#8127) are remembered
//! and matched by their areas and centres of area in place of volumes.
//!
//! A body left whole that never was in pieces is not remembered, and
//! pieces the kernel cannot measure come in geometric order. What a
//! feature remembers is an input of its evaluation, as a parameter is
//! ([`Read::Pieces`]): a result fits both the memory it was made with and
//! the memory it leaves, so taking that memory into the document does not
//! make the next recompute evaluate the feature again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_vec3::distance;

use super::{EvalContext, is_false};
use crate::exchange::BodyKind;
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BoundingBox, Kernel};
use crate::recompute::Read;

/// A piece a feature left of a body, as it remembers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceMark {
    pub body: BodyUid,
    /// Its volume (mm³); 0 of a sheet.
    pub volume: f64,
    /// The area (mm²) of a sheet, which has no volume (mitcad#8127).
    #[serde(default, skip_serializing_if = "is_solid")]
    pub area: f64,
    /// Its centre of mass (mm), in its component's coordinates.
    pub centre: [f64; 3],
    /// The last evaluation made no such piece.
    #[serde(default, skip_serializing_if = "is_false")]
    pub gone: bool,
}

/// The pieces a feature left of one body. The body's own piece comes
/// first, then the others in the order of their ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceGroup {
    /// The body the feature split.
    pub body: BodyUid,
    /// Which split of the body it is, when the feature splits the body (or
    /// its pieces) more than once (a pattern's copies): 0 for the first.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass: u32,
    /// The diagonal of the pieces' bounding box (mm).
    pub size: f64,
    pub pieces: Vec<PieceMark>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// Whether a piece with this area as a sheet is a solid: it has none.
fn is_solid(area: &f64) -> bool {
    *area == 0.0
}

/// What every feature remembers, by feature.
pub type SplitPieces = BTreeMap<FeatureUid, Arc<Vec<PieceGroup>>>;

/// Bodies that are other pieces of a split than before, with the warning of
/// the features that name them.
pub(crate) type ChangedPieces = Vec<(BodyUid, String)>;

/// A piece's volume may change by this factor and still match.
const VOLUME_FACTOR: f64 = 2.0;
/// A piece's centre may move by this part of the pieces' size and still
/// match.
const SHIFT: f64 = 0.25;

/// The pieces of an evaluating feature: what it remembers and what it
/// makes.
#[derive(Debug, Clone, Default)]
#[doc(hidden)]
pub struct PieceState {
    remembered: Option<Arc<Vec<PieceGroup>>>,
    /// Indices of the feature's own bodies remembered: new bodies skip them.
    pub(crate) reserved: BTreeSet<u32>,
    made: Vec<PieceGroup>,
    passes: BTreeMap<BodyUid, u32>,
    /// The memory took part in the evaluation.
    pub(crate) used: bool,
    changed: ChangedPieces,
    /// The body each new piece's id was made from (mitcad#3103): the
    /// body it is a piece of, for its material and appearance; also the
    /// copies a pattern or mirror of features made of a feature's new body
    /// (mitcad#3158, `pattern::record_copies_source`).
    pub(crate) made_from: BTreeMap<BodyUid, BodyUid>,
}

impl PieceState {
    pub(crate) fn new(feature: FeatureUid, remembered: Option<Arc<Vec<PieceGroup>>>) -> Self {
        let reserved = remembered
            .iter()
            .flat_map(|groups| groups.iter())
            .flat_map(|g| &g.pieces)
            .filter(|p| p.body.feature == feature)
            .map(|p| p.body.index)
            .collect();
        Self {
            remembered,
            reserved,
            ..Self::default()
        }
    }

    /// Counts `count` more passes over `body` (each cut of it is one, which
    /// numbers the splits it remembers): a pattern's run of features cut
    /// in one operation passes over the body as often as the features one
    /// by one (mitcad#855).
    pub(crate) fn skip_passes(&mut self, body: BodyUid, count: u32) {
        *self.passes.entry(body).or_insert(0) += count;
    }
}

/// The fingerprint of what a feature remembers (none and nothing alike).
pub(crate) fn fingerprint(groups: Option<&Arc<Vec<PieceGroup>>>) -> u128 {
    let mut fingerprint = Fingerprint::new("split pieces");
    for group in groups.into_iter().flat_map(|g| g.iter()) {
        fingerprint
            .u64(group.body.feature.0)
            .u32(group.body.index)
            .u32(group.pass)
            .f64(group.size)
            .u64(group.pieces.len() as u64);
        for piece in &group.pieces {
            fingerprint
                .u64(piece.body.feature.0)
                .u32(piece.body.index)
                .f64(piece.volume)
                .f64(piece.centre[0])
                .f64(piece.centre[1])
                .f64(piece.centre[2])
                .bool(piece.gone);
            if !is_solid(&piece.area) {
                fingerprint.f64(piece.area);
            }
        }
    }
    fingerprint.finish()
}

/// A piece measured: volume or area, centre of mass and bounding box.
struct Measured {
    volume: f64,
    /// Of a sheet, whose volume is 0.
    area: f64,
    centre: [f64; 3],
    bounds: BoundingBox,
}

/// (A sheet by its area, its volume 0, mitcad#8127.)
fn measure<K: Kernel>(kernel: &K, shape: &K::Shape) -> Option<Measured> {
    let mass = kernel.mass_properties(shape).ok()?;
    let bounds = kernel.bounding_box(shape).ok()??;
    let (volume, area) = if matches!(kernel.body_kind(shape), Ok(BodyKind::Sheet)) {
        (0.0, mass.area.abs())
    } else {
        (mass.volume.abs(), 0.0)
    };
    let amount = volume + area;
    (amount.is_finite() && amount > 0.0 && mass.center.iter().all(|c| c.is_finite())).then_some(
        Measured {
            volume,
            area,
            centre: mass.center,
            bounds,
        },
    )
}

/// How far a piece (volume, centre) is from a remembered one: the change
/// of volume and the shift of the centre, each 1 at the most a match
/// allows (`scale`: the pieces' size); infinite for what cannot be
/// compared.
fn closeness(mark: &PieceMark, volume: f64, centre: &[f64; 3], scale: f64) -> (f64, f64) {
    if !(mark.volume > 0.0 && volume > 0.0 && scale > 0.0) {
        return (f64::INFINITY, f64::INFINITY);
    }
    let growth = (volume / mark.volume).ln().abs() / VOLUME_FACTOR.ln();
    let shift = distance(mark.centre, *centre) / (SHIFT * scale);
    (growth, shift)
}

/// How far a piece is from a remembered one, 0 for the same; None when it
/// does not match.
fn cost(mark: &PieceMark, volume: f64, centre: &[f64; 3], scale: f64) -> Option<f64> {
    let (growth, shift) = closeness(mark, volume, centre, scale);
    (growth <= 1.0 && shift <= 1.0).then_some(growth + shift)
}

/// Of the pieces not taken, the one closest to `mark`; the first of them
/// when none can be compared.
fn closest(
    mark: &PieceMark,
    pieces: &[(f64, [f64; 3])],
    free: &[usize],
    scale: f64,
) -> Option<usize> {
    let far = |p: usize| {
        let (growth, shift) = closeness(mark, pieces[p].0, &pieces[p].1, scale);
        growth + shift
    };
    free.iter()
        .copied()
        .min_by(|a, b| far(*a).total_cmp(&far(*b)).then(a.cmp(b)))
}

/// The remembered piece each piece takes (an index into `marks`), the
/// closest pairs first.
fn matches(marks: &[PieceMark], pieces: &[(f64, [f64; 3])], scale: f64) -> Vec<Option<usize>> {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (m, mark) in marks.iter().enumerate() {
        for (p, (volume, centre)) in pieces.iter().enumerate() {
            if let Some(cost) = cost(mark, *volume, centre, scale) {
                pairs.push((cost, m, p));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut taken = vec![None; pieces.len()];
    let mut used = vec![false; marks.len()];
    for (_, m, p) in pairs {
        if !used[m] && taken[p].is_none() {
            used[m] = true;
            taken[p] = Some(m);
        }
    }
    taken
}

/// A plane: a point on it and its normal (front is where it points).
pub(crate) type SidePlane = ([f64; 3], [f64; 3]);

/// The side of `plane` `point` lies on: true in front (along the normal),
/// None when it lies on the plane (within a billionth of `scale`).
fn side_of(point: &[f64; 3], plane: &SidePlane, scale: f64) -> Option<bool> {
    let (origin, normal) = plane;
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if length.is_nan() || length <= 0.0 {
        return None;
    }
    let along: f64 = (0..3)
        .map(|i| (point[i] - origin[i]) * normal[i])
        .sum::<f64>()
        / length;
    if !along.is_finite() || along.abs() <= 1e-9 * scale.max(1.0) {
        return None;
    }
    Some(along > 0.0)
}

/// The pieces of a split by a single plane given by their sides
/// (mitcad#3846, see the module comment): `taken` (the matches by volume
/// and centre) changed so that each piece continues the remembered piece
/// made on its side, or keeps a match with an older remembered piece gone
/// on its side; unchanged unless every piece and every remembered piece
/// made is on a side of its own and the sides are the same. `body` is the
/// body split, the oldest id.
fn by_sides(
    marks: &[PieceMark],
    mark_sides: &[Option<bool>],
    piece_sides: &[Option<bool>],
    body: BodyUid,
    taken: &mut [Option<usize>],
) {
    let Some(sides) = piece_sides.iter().copied().collect::<Option<Vec<bool>>>() else {
        return;
    };
    let made: Vec<usize> = (0..marks.len()).filter(|m| !marks[*m].gone).collect();
    if sides.is_empty() || sides.len() > 2 || made.len() != sides.len() {
        return;
    }
    let Some(made_sides) = made
        .iter()
        .map(|m| mark_sides[*m])
        .collect::<Option<Vec<bool>>>()
    else {
        return;
    };
    let distinct = |s: &[bool]| s.len() < 2 || s[0] != s[1];
    if !distinct(&sides) || !distinct(&made_sides) || !sides.iter().all(|s| made_sides.contains(s))
    {
        return;
    }
    // The order the split gave the ids in: the body first, then its own.
    let age = |m: usize| (marks[m].body != body, marks[m].body.index);
    for (p, side) in sides.iter().enumerate() {
        let Some(&live) = made.iter().find(|m| mark_sides[**m] == Some(*side)) else {
            return;
        };
        let older_gone = taken[p]
            .is_some_and(|g| marks[g].gone && mark_sides[g] == Some(*side) && age(g) < age(live));
        if !older_gone {
            taken[p] = Some(live);
        }
    }
}

/// A volume or a distance for messages: whole numbers from 100 up.
fn amount(value: f64) -> String {
    crate::expr::format_number(value, if value.abs() >= 100.0 { 0 } else { 3 })
}

impl<K: Kernel> EvalContext<'_, K> {
    /// Ids for the pieces this feature left of `body`, in geometric order
    /// (see the module comment): the body's own piece first, then the
    /// others. `body` is not among them when no piece is left for it; the
    /// caller removes it then.
    pub(crate) fn piece_ids(
        &mut self,
        body: BodyUid,
        pieces: Vec<K::Shape>,
    ) -> Vec<(BodyUid, K::Shape)> {
        self.named_pieces(body, pieces, false, None)
    }

    /// [`Self::piece_ids`] for the pieces of a split by the single plane
    /// `plane` (mitcad#3846): a piece alone on its side continues the
    /// remembered piece on that side (see the module comment).
    pub(crate) fn piece_ids_by_sides(
        &mut self,
        body: BodyUid,
        pieces: Vec<K::Shape>,
        plane: SidePlane,
    ) -> Vec<(BodyUid, K::Shape)> {
        self.named_pieces(body, pieces, false, Some(&plane))
    }

    /// [`Self::piece_ids`] for pieces whose first is the body's own,
    /// whatever was remembered (a join's piece holding its target,
    /// mitcad#2986): it keeps the body's id, the others are matched with
    /// the remembered pieces as a split's are. A remembered piece the first
    /// one matched is gone (it was joined to the body).
    pub(crate) fn piece_ids_first_own(
        &mut self,
        body: BodyUid,
        pieces: Vec<K::Shape>,
    ) -> Vec<(BodyUid, K::Shape)> {
        self.named_pieces(body, pieces, true, None)
    }

    fn named_pieces(
        &mut self,
        body: BodyUid,
        pieces: Vec<K::Shape>,
        first_own: bool,
        plane: Option<&SidePlane>,
    ) -> Vec<(BodyUid, K::Shape)> {
        let named = self.named_pieces_of(body, pieces, first_own, plane);
        // Pieces with ids of their own are made from the body (mitcad#3103).
        for (id, _) in &named {
            if *id != body {
                self.pieces.made_from.insert(*id, body);
            }
        }
        named
    }

    fn named_pieces_of(
        &mut self,
        body: BodyUid,
        pieces: Vec<K::Shape>,
        first_own: bool,
        plane: Option<&SidePlane>,
    ) -> Vec<(BodyUid, K::Shape)> {
        let pass = {
            let next = self.pieces.passes.entry(body).or_insert(0);
            *next += 1;
            *next - 1
        };
        let remembered = self.pieces.remembered.as_ref().and_then(|groups| {
            groups
                .iter()
                .find(|g| g.body == body && g.pass == pass)
                .cloned()
        });
        if remembered.is_none() && pieces.len() < 2 {
            return self.in_order(body, pieces);
        }
        let measured: Option<Vec<Measured>> =
            pieces.iter().map(|p| measure(self.kernel, p)).collect();
        let Some(measured) = measured else {
            // Pieces the kernel cannot measure come in geometric order; what
            // was remembered stays.
            if let Some(group) = remembered {
                self.pieces.used = true;
                self.pieces.made.push(group);
            }
            return self.in_order(body, pieces);
        };
        self.pieces.used = true;
        let size = measured
            .iter()
            .map(|m| m.bounds)
            .reduce(|a, b| a.union(&b))
            .map_or(0.0, |b| distance(b.min, b.max));
        // A sheet's pieces are compared by their areas, a solid's by their
        // volumes, never one with the other (mitcad#8127).
        let sheets = measured.iter().all(|m| m.area > 0.0);
        let amount_of = |volume: f64, area: f64| if sheets { area } else { volume };
        let remembered_marks: &[PieceMark] = remembered.as_ref().map_or(&[], |g| &g.pieces);
        let compared: Vec<PieceMark> = remembered_marks
            .iter()
            .map(|m| PieceMark {
                volume: amount_of(m.volume, m.area),
                ..m.clone()
            })
            .collect();
        let marks = &compared[..];
        let scale = remembered.as_ref().map_or(size, |g| g.size.max(size));
        let found: Vec<(f64, [f64; 3])> = measured
            .iter()
            .map(|m| (amount_of(m.volume, m.area), m.centre))
            .collect();
        let mut taken = matches(marks, &found, scale);
        // A split by a single plane: each piece alone on its side continues
        // the remembered piece on that side (mitcad#3846).
        if let Some(plane) = plane {
            let mark_sides: Vec<Option<bool>> = marks
                .iter()
                .map(|m| side_of(&m.centre, plane, scale))
                .collect();
            let piece_sides: Vec<Option<bool>> = found
                .iter()
                .map(|(_, centre)| side_of(centre, plane, scale))
                .collect();
            by_sides(marks, &mark_sides, &piece_sides, body, &mut taken);
        }
        let mut ids: Vec<Option<BodyUid>> =
            taken.iter().map(|m| m.map(|i| marks[i].body)).collect();
        // The first piece is the body's own: the piece that matched the
        // body takes what the first one matched (another remembered piece,
        // or none).
        if first_own && !ids.is_empty() {
            match ids.iter().position(|id| *id == Some(body)) {
                Some(p) => ids.swap(0, p),
                None => ids[0] = Some(body),
            }
        }
        // The body without a match takes the piece left closest to it (the
        // first when it was not remembered).
        let free: Vec<usize> = (0..ids.len()).filter(|p| ids[*p].is_none()).collect();
        let own = marks.iter().find(|m| m.body == body);
        let fallback = match own {
            Some(mark) => closest(mark, &found, &free, scale),
            None => free.first().copied(),
        };
        if !ids.contains(&Some(body))
            && let Some(taken) = fallback
        {
            ids[taken] = Some(body);
            if let Some(mark) = own {
                let name = self.feature_name(self.uid);
                let piece = &measured[taken];
                let before = amount(mark.volume);
                let after = amount(amount_of(piece.volume, piece.area));
                let moved = amount(distance(mark.centre, piece.centre));
                self.pieces.changed.push((
                    body,
                    if sheets {
                        format!(
                            "body {body} is now another piece of what {name} split it into \
                             (area {before} → {after} mm², center moved {moved} mm)"
                        )
                    } else {
                        format!(
                            "body {body} is now another piece of what {name} split it into \
                             (volume {before} → {after} mm³, center moved {moved} mm)"
                        )
                    },
                ));
            }
        }
        let ids: Vec<BodyUid> = ids
            .into_iter()
            .map(|id| id.unwrap_or_else(|| self.new_body()))
            .collect();
        // What to remember: the pieces made, then those remembered that are
        // gone.
        let mut kept: Vec<PieceMark> = ids
            .iter()
            .zip(&measured)
            .map(|(id, m)| PieceMark {
                body: *id,
                volume: m.volume,
                area: m.area,
                centre: m.centre,
                gone: false,
            })
            .collect();
        kept.extend(
            remembered_marks
                .iter()
                .filter(|m| !ids.contains(&m.body))
                .map(|m| PieceMark {
                    gone: true,
                    ..m.clone()
                }),
        );
        kept.sort_by_key(|m| (m.body != body, m.body));
        self.pieces.made.push(PieceGroup {
            body,
            pass,
            size,
            pieces: kept,
        });
        let mut named: Vec<(BodyUid, K::Shape)> = ids.into_iter().zip(pieces).collect();
        if let Some(own) = named.iter().position(|(id, _)| *id == body) {
            let first = named.remove(own);
            named.insert(0, first);
        }
        named
    }

    /// The pieces in geometric order: the first keeps the body.
    fn in_order(&mut self, body: BodyUid, pieces: Vec<K::Shape>) -> Vec<(BodyUid, K::Shape)> {
        let mut named = Vec::with_capacity(pieces.len());
        for (i, piece) in pieces.into_iter().enumerate() {
            let id = if i == 0 { body } else { self.new_body() };
            named.push((id, piece));
        }
        named
    }

    /// What the feature remembers after its evaluation and the bodies that
    /// are other pieces now, with their warnings; records the memory as
    /// read. None when the evaluation did not use the memory.
    pub(crate) fn finish_pieces(&mut self) -> (Option<Arc<Vec<PieceGroup>>>, ChangedPieces) {
        if !self.pieces.used {
            return (None, Vec::new());
        }
        let mut groups = std::mem::take(&mut self.pieces.made);
        // Bodies not split this time stay remembered.
        if let Some(before) = &self.pieces.remembered {
            for group in before.iter() {
                if !groups
                    .iter()
                    .any(|g| g.body == group.body && g.pass == group.pass)
                {
                    groups.push(group.clone());
                }
            }
        }
        groups.sort_by_key(|g| (g.body, g.pass));
        let groups = Arc::new(groups);
        let before = fingerprint(self.pieces.remembered.as_ref());
        let after = fingerprint(Some(&groups));
        let mut fits = vec![before];
        if after != before {
            fits.push(after);
        }
        self.reads.push(Read::Pieces(self.uid, fits));
        (Some(groups), std::mem::take(&mut self.pieces.changed))
    }

    /// Why `body` is not there, when it is a piece the feature that made
    /// it no longer makes; the read covers that feature's result.
    pub(crate) fn gone_piece(&mut self, body: BodyUid) -> Option<String> {
        let feature = *self.env.gone_pieces.get(&body)?;
        let version = self
            .env
            .history
            .iter()
            .find(|r| r.uid == feature)
            .and_then(|r| r.output.as_ref())
            .map(|o| o.version);
        let read = Read::Output(feature, version);
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
        Some(format!(
            "body {body} is a piece {} no longer makes (its pieces changed)",
            self.feature_name(feature)
        ))
    }

    /// Warns when `body` is another piece of a split than before.
    pub(crate) fn warn_changed_piece(&mut self, body: BodyUid) {
        if let Some(message) = self.env.changed_pieces.get(&body) {
            let message = message.clone();
            self.warn(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(index: u32, volume: f64, centre: [f64; 3]) -> PieceMark {
        PieceMark {
            body: BodyUid::new(FeatureUid(7), index),
            volume,
            area: 0.0,
            centre,
            gone: false,
        }
    }

    #[test]
    fn pieces_match_the_closest_remembered_ones() {
        let marks = [
            mark(0, 1000.0, [0.0, 0.0, 0.0]),
            mark(1, 10.0, [100.0, 0.0, 0.0]),
            mark(2, 10.0, [-100.0, 0.0, 0.0]),
        ];
        // The same pieces in another order, a little changed.
        let pieces = [
            (11.0, [-98.0, 0.0, 0.0]),
            (900.0, [5.0, 0.0, 0.0]),
            (9.0, [101.0, 0.0, 0.0]),
        ];
        assert_eq!(
            matches(&marks, &pieces, 400.0),
            vec![Some(2), Some(0), Some(1)]
        );
    }

    #[test]
    fn a_piece_much_larger_smaller_or_farther_matches_nothing() {
        let marks = [mark(0, 1000.0, [0.0, 0.0, 0.0])];
        // Volume beyond a factor of two; centre beyond a quarter of 400 mm.
        let pieces = [
            (2100.0, [0.0, 0.0, 0.0]),
            (450.0, [0.0, 0.0, 0.0]),
            (1000.0, [0.0, 101.0, 0.0]),
        ];
        assert_eq!(matches(&marks, &pieces, 400.0), vec![None, None, None]);
        assert_eq!(
            matches(&marks, &[(1900.0, [0.0, 99.0, 0.0])], 400.0),
            vec![Some(0)]
        );
    }

    /// The body split (F2.b0) and pieces of the split F3, as the reported
    /// box split by the xy plane (mitcad#3846) remembers them.
    fn split_mark(own: bool, index: u32, volume: f64, z: f64, gone: bool) -> PieceMark {
        PieceMark {
            body: if own {
                BodyUid::new(FeatureUid(2), 0)
            } else {
                BodyUid::new(FeatureUid(3), index)
            },
            volume,
            area: 0.0,
            centre: [0.0, 0.0, z],
            gone,
        }
    }

    const XY: SidePlane = ([0.0; 3], [0.0, 0.0, 1.0]);

    /// The ids `by_sides` gives pieces of `volume` at z of `zs` (after the
    /// matching by measures), as indices into `marks`.
    fn sided(marks: &[PieceMark], pieces: &[(f64, f64)]) -> Vec<Option<usize>> {
        let found: Vec<(f64, [f64; 3])> =
            pieces.iter().map(|(v, z)| (*v, [0.0, 0.0, *z])).collect();
        let scale = 70.7;
        let mut taken = matches(marks, &found, scale);
        let mark_sides: Vec<Option<bool>> = marks
            .iter()
            .map(|m| side_of(&m.centre, &XY, scale))
            .collect();
        let piece_sides: Vec<Option<bool>> =
            found.iter().map(|(_, c)| side_of(c, &XY, scale)).collect();
        by_sides(
            marks,
            &mark_sides,
            &piece_sides,
            BodyUid::new(FeatureUid(2), 0),
            &mut taken,
        );
        taken
    }

    #[test]
    fn pieces_alone_on_their_sides_continue_the_pieces_there() {
        // Made at 20 mm long (12000 mm³ each), now 50 mm (30000 mm³): by
        // measures nothing matches; by sides the lower piece is the body,
        // the upper F3.b0 (mitcad#3846, GitHub #1340).
        let marks = [
            split_mark(true, 0, 12000.0, -7.5, false),
            split_mark(false, 0, 12000.0, 7.5, false),
        ];
        let pieces = [(30000.0, -7.5), (30000.0, 7.5)];
        assert_eq!(
            matches(&marks, &[(30000.0, [0.0, 0.0, -7.5])], 70.7),
            [None]
        );
        assert_eq!(sided(&marks, &pieces), [Some(0), Some(1)]);
        // Back again: the same.
        let marks = [
            split_mark(true, 0, 30000.0, -7.5, false),
            split_mark(false, 0, 30000.0, 7.5, false),
        ];
        assert_eq!(
            sided(&marks, &[(12000.0, 7.5), (12000.0, -7.5)]),
            [Some(1), Some(0)]
        );
    }

    #[test]
    fn a_piece_lost_before_comes_back_and_stays() {
        // The reporter's saved design: at 50 mm the upper piece had lost
        // F3.b0 (12000 mm³, gone) and got F3.b1 (30000 mm³).
        let saved = [
            split_mark(true, 0, 30000.0, -7.5, false),
            split_mark(false, 0, 12000.0, 7.5, true),
            split_mark(false, 1, 30000.0, 7.5, false),
        ];
        // At 50 mm as saved, the upper piece stays F3.b1: it matches it.
        assert_eq!(
            sided(&saved, &[(30000.0, -7.5), (30000.0, 7.5)]),
            [Some(0), Some(2)]
        );
        // At 20 mm it matches F3.b0, older than F3.b1: F3.b0 comes back.
        assert_eq!(
            sided(&saved, &[(12000.0, -7.5), (12000.0, 7.5)]),
            [Some(0), Some(1)]
        );
        // Remembered so, at 50 mm again it continues F3.b0, although it
        // matches F3.b1 (gone, newer) by its measures.
        let back = [
            split_mark(true, 0, 12000.0, -7.5, false),
            split_mark(false, 0, 12000.0, 7.5, false),
            split_mark(false, 1, 30000.0, 7.5, true),
        ];
        assert_eq!(
            sided(&back, &[(30000.0, -7.5), (30000.0, 7.5)]),
            [Some(0), Some(1)]
        );
    }

    #[test]
    fn sides_held_by_several_pieces_or_changed_keep_the_measures() {
        let marks = [
            split_mark(true, 0, 12000.0, -7.5, false),
            split_mark(false, 0, 12000.0, 7.5, false),
        ];
        // Two pieces above the plane: which is which is not clear.
        assert_eq!(
            sided(&marks, &[(30000.0, -7.5), (5000.0, 7.5), (5000.0, 9.0)]),
            [None, None, None]
        );
        // One piece left, above (the lower one truly removed): it matches
        // by its measures only.
        assert_eq!(sided(&marks, &[(30000.0, 7.5)]), [None]);
        assert_eq!(sided(&marks, &[(13000.0, 7.5)]), [Some(1)]);
        // Two remembered pieces above the plane (it moved past one): no
        // sides.
        let moved = [
            split_mark(true, 0, 12000.0, 7.5, false),
            split_mark(false, 0, 12000.0, 22.5, false),
        ];
        assert_eq!(
            sided(&moved, &[(30000.0, -7.5), (30000.0, 7.5)]),
            [None, None]
        );
        // A remembered piece whose centre lies on the plane: no sides.
        let on = [
            split_mark(true, 0, 12000.0, 0.0, false),
            split_mark(false, 0, 12000.0, 7.5, false),
        ];
        assert_eq!(sided(&on, &[(30000.0, -7.5), (30000.0, 7.5)]), [None, None]);
    }

    #[test]
    fn the_fingerprint_tells_memories_apart() {
        let one = Arc::new(vec![PieceGroup {
            body: BodyUid::new(FeatureUid(2), 0),
            pass: 0,
            size: 10.0,
            pieces: vec![mark(0, 1.0, [0.0; 3])],
        }]);
        let mut gone = (*one).clone();
        gone[0].pieces[0].gone = true;
        assert_eq!(fingerprint(None), fingerprint(Some(&Arc::new(Vec::new()))));
        assert_ne!(fingerprint(None), fingerprint(Some(&one)));
        assert_ne!(fingerprint(Some(&one)), fingerprint(Some(&Arc::new(gone))));
    }
}
