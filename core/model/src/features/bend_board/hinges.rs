// SPDX-License-Identifier: MIT
//! The hinges of a Bend Board: where each kerf of the picked Kerf Cuts
//! turns the board, by how much, and the rigid motion of each segment of
//! the board between them. Pure math: lengths in millimetres, angles in
//! radians.
//!
//! - A bend ([`BendInput`]) is a Kerf Cuts: its frame on the face cut into
//!   (`x` square to the kerfs from the From end, `y` into the board, the
//!   normal `k_b` along the kerfs), its kerfs' positions `p` along `x` and
//!   its slant `s·tan ψ`. The kerf at `p` crosses the board's centre line
//!   at `p·(x + slant·k_b)` from the frame's origin, `c = p / cos ψ` along it.
//! - The row ([`row_of`]): the hinges of every bend, in order along the
//!   first bend's `x`. Each turns about the row's axis (the first bend's
//!   `k_b`) through its pivot, where its kerf crosses the centre line at the
//!   pivot depth, by `α = amount·θ / n`, closing its kerf: the hinges of a
//!   Kerf Cuts on the opposite face turn the other way.
//! - The segments ([`segment_transforms`]): the board between two hinges
//!   (and before the first, after the last). The fixed end's segment stays;
//!   each further one turns with every hinge between it and that end.

use mitcad_vec3::{add, add_scaled, dot, scale, sub, unit};
use serde::{Deserialize, Serialize};

use crate::ids::FeatureUid;
use crate::profile::SketchFrame;
use crate::transform::Transform;

/// Which end of the row stays where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fixed {
    /// The From end of the first bend.
    #[default]
    FromEnd,
    OtherEnd,
}

/// One picked Kerf Cuts, its frame already mapped to where the board is.
#[derive(Debug, Clone, PartialEq)]
pub struct BendInput {
    pub kerf_cuts: FeatureUid,
    /// The Kerf Cuts' name, for messages.
    pub name: String,
    /// On the face cut into: `x` square to the kerfs from the From end,
    /// `y` into the board.
    pub frame: SketchFrame,
    /// Along `frame.x`, square to the kerfs (the layout's `positions`).
    pub positions: Vec<f64>,
    /// `s·tan ψ` (Right s = −1, Left +1; 0 for square kerfs).
    pub slant: f64,
    pub board_width: f64,
    pub board_length: f64,
    /// The board's thickness, as the Kerf Cuts measured it.
    pub thickness: f64,
    /// Square across the board from its centre line (as the kerfs run):
    /// where the board starts and ends, past `board_width` where its long
    /// edges are chamfered, rounded or rabbeted.
    pub sides: [f64; 2],
    /// Of each kerf, the stretches of wood it runs over, along it from the
    /// centre line, as the Kerf Cuts measured them; none where it could not.
    pub wood: Vec<Vec<[f64; 2]>>,
    /// How deep under the face the kerfs pivot.
    pub pivot_depth: f64,
    pub width_at_face: f64,
    /// The Kerf Cuts' target sweep θ.
    pub sweep: f64,
    /// From 0 (flat) to 1 (the whole sweep).
    pub amount: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hinge {
    pub kerf_cuts: FeatureUid,
    /// Which of its Kerf Cuts' kerfs it is.
    pub kerf: usize,
    /// The pivot's distance along the row's `x` from its origin.
    pub at: f64,
    /// On the board's centre plane.
    pub pivot: [f64; 3],
    /// About the row's axis, right-handed.
    pub turn: f64,
    /// Along the row's axis from the pivot: the part of the board's section
    /// there, ±b/(2 cos ψ), where the kerf line is inside the board: from
    /// where its wood begins to where it ends, over windows between.
    pub wood: [f64; 2],
    /// Along the row's axis from the pivot: a place in that wood, not over a
    /// window.
    pub middle: f64,
    /// Along the row's axis from the pivot: where the board starts and
    /// ends (the bend's `sides` along the kerf), which the split at the
    /// hinge spans.
    pub reach: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The first bend's frame.
    pub frame: SketchFrame,
    /// Along the first bend's kerfs: its frame's normal.
    pub axis: [f64; 3],
    /// In order along the row.
    pub hinges: Vec<Hinge>,
}

/// Where a flat board lies about the origin of a frame on its face: the
/// line along the middle of it from its From end, and how far it goes along
/// that line and across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// Along the centre line, away from the From end.
    pub along: [f64; 3],
    pub length: f64,
    /// Across it, along `along` × the direction into the board.
    pub sides: [f64; 2],
}

/// The reach of the board the bend's Kerf Cuts measured.
pub fn reach_of(bend: &BendInput) -> Reach {
    let line = add_scaled(bend.frame.x_axis, along_kerfs(&bend.frame), bend.slant);
    Reach {
        along: unit(line).unwrap_or(bend.frame.x_axis),
        length: bend.board_length,
        sides: bend.sides,
    }
}

impl Row {
    /// A place in the wood on the pivot line of one of the row's hinges.
    pub fn in_wood(&self, hinge: &Hinge) -> [f64; 3] {
        add_scaled(hinge.pivot, self.axis, hinge.middle)
    }

    /// The row of the board moved by a rigid motion.
    pub fn moved(&self, by: &Transform) -> Row {
        Row {
            frame: by.apply_frame(&self.frame),
            axis: by.apply_vector(self.axis),
            hinges: self
                .hinges
                .iter()
                .map(|hinge| Hinge {
                    pivot: by.apply_point(hinge.pivot),
                    ..*hinge
                })
                .collect(),
        }
    }
}

/// How far a kerf's axis (its cosine) may be from the row's, or a face from
/// the board's, and still be parallel.
pub const PARALLEL: f64 = 1e-6;

/// How much farther from the first bend's face than the board is thick a
/// pivot may lie and still be on its straight stretch of the board.
pub const ON_THE_STRETCH: f64 = 0.01;

/// Along a bend's kerfs: its frame's normal (zero for a degenerate frame,
/// which Kerf Cuts never gives).
fn along_kerfs(frame: &SketchFrame) -> [f64; 3] {
    unit(frame.normal()).unwrap_or([0.0; 3])
}

/// cos ψ of a slant ±tan ψ.
fn cos_of(slant: f64) -> f64 {
    1.0 / slant.hypot(1.0)
}

/// Where the kerf at `p` crosses the board's centre line on the face.
fn on_centre_line(bend: &BendInput, along: [f64; 3], p: f64) -> [f64; 3] {
    add(
        bend.frame.origin,
        scale(add_scaled(bend.frame.x_axis, along, bend.slant), p),
    )
}

/// The part of the section `[−half, half]` (t along the kerf from the
/// centre line) where the kerf line is inside the board: its point at t is
/// `c + t·rate` along the centre line, which must lie in
/// `[0, board_length]`. Kerf Cuts keeps `c` on the board, so t = 0 is in it.
fn wood(c: f64, rate: f64, half: f64, board_length: f64) -> [f64; 2] {
    if rate == 0.0 {
        return [-half, half];
    }
    let (start, end) = (-c / rate, (board_length - c) / rate);
    [start.min(end).max(-half), start.max(end).min(half)]
}

/// How near to a window a kerf's crossing of the centre line may lie and
/// still stand for the kerf (mm).
const CLEAR: f64 = 1.0;

/// Where the wood under the bend's kerf `i` begins and ends along it, from
/// its crossing of the centre line, and a place in it: that crossing, or the
/// middle of the longest stretch where a window or a notch is there. None
/// where the Kerf Cuts could not measure it.
fn measured_wood(bend: &BendInput, i: usize) -> Option<([f64; 2], f64)> {
    let stretches = bend.wood.get(i)?;
    let ends = [stretches.first()?[0], stretches.last()?[1]];
    Some((ends, place_in(stretches)?))
}

/// A place in these stretches of wood along a kerf ([`measured_wood`]).
pub fn place_in(stretches: &[[f64; 2]]) -> Option<f64> {
    let on_the_line = |[from, to]: &[f64; 2]| *from <= -CLEAR && *to >= CLEAR;
    if stretches.iter().any(on_the_line) {
        return Some(0.0);
    }
    let length = |[from, to]: &[f64; 2]| to - from;
    let longest = stretches
        .iter()
        .max_by(|a, b| length(a).total_cmp(&length(b)))?;
    Some((longest[0] + longest[1]) / 2.0)
}

/// The hinges of the bends, in one row (see the module's comment). The
/// bends' kerfs must be parallel and on the first bend's straight stretch
/// of the board (its face or the one opposite), no kerf of one may lie
/// between two of another, nor overlap one of another. `bent_by` is the
/// one Bend Board that bent the board before, for the message of a bend off
/// the stretch (None with several: any of them may have turned it).
pub fn row_of(bends: &[BendInput], bent_by: Option<&str>) -> Result<Row, String> {
    let Some(first) = bends.first() else {
        return Err("Bend Board needs at least one Kerf Cuts to bend".to_owned());
    };
    let frame = first.frame;
    let axis = along_kerfs(&frame);
    let mut hinges = Vec::new();
    for bend in bends {
        let along = along_kerfs(&bend.frame);
        let parallel = dot(along, axis);
        let opposite_face = dot(bend.frame.y_axis, frame.y_axis) < 0.0;
        if parallel.abs() < 1.0 - PARALLEL {
            let mut message = format!(
                "{}'s kerfs are not parallel to {}'s: bend them with a Bend Board each",
                bend.name, first.name
            );
            // The same hand on the opposite face leans the other way.
            if opposite_face && bend.slant != 0.0 && (bend.slant - first.slant).abs() <= PARALLEL {
                message.push_str(" (on the opposite face, parallel kerfs need the other hand)");
            }
            return Err(message);
        }
        let cos = cos_of(bend.slant);
        let half = bend.board_width / (2.0 * cos);
        let side = if opposite_face { -1.0 } else { 1.0 };
        let alpha = bend.amount * bend.sweep / bend.positions.len() as f64;
        // Off the first bend's face and the one opposite (on a leg an
        // earlier bend turned, or past it): its hinges would not turn about
        // one row.
        let flat = dot(bend.frame.y_axis, frame.y_axis).abs() >= 1.0 - PARALLEL;
        let mut on_the_stretch = flat;
        for (i, &p) in bend.positions.iter().enumerate() {
            let pivot = add_scaled(
                on_centre_line(bend, along, p),
                bend.frame.y_axis,
                bend.pivot_depth,
            );
            on_the_stretch &= dot(sub(pivot, frame.origin), frame.y_axis).abs()
                <= first.thickness + ON_THE_STRETCH;
            let mut wood = wood(p / cos, bend.slant * cos, half, bend.board_length);
            let mut middle = (wood[0] + wood[1]) / 2.0;
            if let Some((ends, place)) = measured_wood(bend, i) {
                wood = [wood[0].max(ends[0]), wood[1].min(ends[1])];
                middle = place;
            }
            // A kerf goes cos ψ across the board for each step along it. (The
            // board's extent along the kerfs would count its length in too,
            // and the split would meet the next turn of a helix.)
            let reach = bend.sides.map(|side| side / cos);
            // Measured along the row's axis.
            let (wood, reach, middle) = if parallel < 0.0 {
                ([-wood[1], -wood[0]], [-reach[1], -reach[0]], -middle)
            } else {
                (wood, reach, middle)
            };
            hinges.push(Hinge {
                kerf_cuts: bend.kerf_cuts,
                kerf: i,
                at: dot(sub(pivot, frame.origin), frame.x_axis),
                pivot,
                turn: -side * alpha,
                wood,
                middle,
                reach,
            });
        }
        if !on_the_stretch {
            return Err(match bent_by {
                Some(bend_board) => format!(
                    "{} and {} lie on either side of a bend {bend_board} made: bend them with a Bend Board each",
                    first.name, bend.name
                ),
                None => format!(
                    "{} is not on the board's straight stretch that {} is on: bend them with a Bend Board each",
                    bend.name, first.name
                ),
            });
        }
    }
    // Each bend's zone, from its first hinge to its last.
    let zone = |uid: FeatureUid| {
        hinges
            .iter()
            .filter(|h| h.kerf_cuts == uid)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
                (lo.min(h.at), hi.max(h.at))
            })
    };
    let between = |inner: &BendInput, outer: &BendInput| {
        let (lo, hi) = zone(outer.kerf_cuts);
        hinges
            .iter()
            .any(|h| h.kerf_cuts == inner.kerf_cuts && lo < h.at && h.at < hi)
    };
    // Two bends with kerfs that overlap (or lie in one place): the board
    // cannot be split there for both.
    let shared = |a: &BendInput, b: &BendInput| {
        let apart = (a.width_at_face + b.width_at_face) / 2.0;
        a.kerf_cuts != b.kerf_cuts
            && hinges
                .iter()
                .filter(|h| h.kerf_cuts == a.kerf_cuts)
                .any(|h| {
                    hinges
                        .iter()
                        .any(|o| o.kerf_cuts == b.kerf_cuts && (o.at - h.at).abs() <= apart)
                })
    };
    for (i, earlier) in bends.iter().enumerate() {
        for later in &bends[i + 1..] {
            if shared(later, earlier) {
                return Err(format!(
                    "{} has a kerf where {} has one",
                    later.name, earlier.name
                ));
            }
        }
    }
    for (i, earlier) in bends.iter().enumerate() {
        for later in &bends[i + 1..] {
            for (inner, outer) in [(later, earlier), (earlier, later)] {
                if between(inner, outer) {
                    return Err(format!(
                        "{}'s kerfs lie between {}'s",
                        inner.name, outer.name
                    ));
                }
            }
        }
    }
    hinges.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(Row {
        frame,
        axis,
        hinges,
    })
}

/// Each segment's rigid motion, the first one's before the first hinge:
/// `hinges.len() + 1` of them, the fixed end's the identity.
pub fn segment_transforms(row: &Row, fixed: Fixed) -> Vec<Transform> {
    // A zero axis (a degenerate frame, which Kerf Cuts never gives) turns
    // nothing.
    let turn = |hinge: &Hinge, angle: f64| {
        Transform::rotation(hinge.pivot, row.axis, angle).unwrap_or(Transform::IDENTITY)
    };
    let mut transforms = vec![Transform::IDENTITY; row.hinges.len() + 1];
    match fixed {
        Fixed::FromEnd => {
            for (k, hinge) in row.hinges.iter().enumerate() {
                transforms[k + 1] = transforms[k].after(&turn(hinge, hinge.turn));
            }
        }
        Fixed::OtherEnd => {
            for (k, hinge) in row.hinges.iter().enumerate().rev() {
                transforms[k] = transforms[k + 1].after(&turn(hinge, -hinge.turn));
            }
        }
    }
    transforms
}

/// How far a kerf `width_at_face` wide, pivoting `pivot_depth` under the
/// face, is still open at the face when its hinge has turned `alpha`.
pub fn opening_at_face(width_at_face: f64, pivot_depth: f64, alpha: f64) -> f64 {
    width_at_face - 2.0 * pivot_depth * (alpha / 2.0).tan()
}

/// The segment a distance `at` along the row lies in: the number of hinges
/// before it.
pub fn segment_of(row: &Row, at: f64) -> usize {
    row.hinges.iter().filter(|h| h.at < at).count()
}

/// The kerfs of the bend as lines on the face: the way along them, half
/// their section, and where each crosses the centre line.
pub fn kerf_lines(bend: &BendInput) -> ([f64; 3], f64, Vec<[f64; 3]>) {
    let along = along_kerfs(&bend.frame);
    let half = bend.board_width / (2.0 * cos_of(bend.slant));
    let line = |p: &f64| on_centre_line(bend, along, *p);
    (along, half, bend.positions.iter().map(line).collect())
}

/// Of each kerf of the bend a place on it on the face, and both ends of the
/// wood it runs over: a kerf goes on over a notch, but ends for a hinge
/// that lies there. (The ends just inside the wood, which can end where the
/// flap beside it folds.) Where that was not measured, its crossing of the
/// centre line and the ends of its section.
pub fn kerf_points(bend: &BendInput) -> Vec<[[f64; 3]; 3]> {
    let (along, half, lines) = kerf_lines(bend);
    lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let places = match measured_wood(bend, i) {
                Some(([from, to], middle)) => {
                    let inside = ON_THE_STRETCH.min((to - from) / 4.0);
                    [middle, from + inside, to - inside]
                }
                None => [0.0, -half, half],
            };
            places.map(|t| add_scaled(line, along, t))
        })
        .collect()
}

#[cfg(test)]
pub(in crate::features) mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, TAU};

    fn close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not {expected} (± {tolerance})"
        );
    }

    pub fn near(actual: [f64; 3], expected: [f64; 3]) {
        for i in 0..3 {
            close(actual[i], expected[i], 1e-6);
        }
    }

    pub fn near_frame(actual: &SketchFrame, expected: &SketchFrame) {
        near(actual.origin, expected.origin);
        near(actual.x_axis, expected.x_axis);
        near(actual.y_axis, expected.y_axis);
    }

    /// The board of `cli.bend_board`'s V-folds, 400 × 100 × 18: its top face, From at x = 0.
    pub fn top() -> SketchFrame {
        SketchFrame {
            origin: [0.0, 50.0, 18.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        }
    }

    pub fn bottom() -> SketchFrame {
        SketchFrame {
            origin: [0.0, 50.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        }
    }

    /// Kerfs at ψ 30° on the top face (`side` −1: Right, +1: Left), with
    /// their slant `s·tan ψ` (Right s = −1).
    pub fn slanted(frame: SketchFrame, side: f64) -> (SketchFrame, f64) {
        let frame = SketchFrame {
            x_axis: [FRAC_PI_6.cos(), -side * 0.5, 0.0],
            ..frame
        };
        (frame, side * FRAC_PI_6.tan())
    }

    pub fn bend(
        uid: u64,
        frame: SketchFrame,
        positions: &[f64],
        slant: f64,
        sweep: f64,
    ) -> BendInput {
        BendInput {
            kerf_cuts: FeatureUid(uid),
            name: format!("KerfCuts{uid}"),
            frame,
            positions: positions.to_vec(),
            slant,
            board_width: 100.0,
            board_length: 400.0,
            thickness: 18.0,
            sides: [-50.0, 50.0],
            wood: Vec::new(),
            pivot_depth: 16.0,
            width_at_face: 32.0,
            sweep,
            amount: 1.0,
        }
    }

    /// A 90° V-bit 32 wide and 16 deep: one kerf folds the board 90°.
    pub fn v_fold(uid: u64, frame: SketchFrame, at: f64) -> BendInput {
        bend(uid, frame, &[at], 0.0, FRAC_PI_2)
    }

    pub fn u_row() -> Row {
        row_of(&[v_fold(1, top(), 100.0), v_fold(2, top(), 300.0)], None).unwrap()
    }

    #[test]
    fn a_kerf_reaches_as_far_as_its_wood() {
        // Its places along the kerf (y, from the centre line at 50) on the
        // face, and those of its hinge: the ends of its wood just inside it,
        // over a window between them; the crossing of the centre line where
        // there is wood, else the middle of the longest stretch.
        let places = |wood: Vec<[f64; 2]>| {
            let fold = BendInput {
                wood: vec![wood],
                ..v_fold(1, top(), 100.0)
            };
            let row = row_of(std::slice::from_ref(&fold), None).unwrap();
            let hinge = row.hinges[0];
            near(row.in_wood(&hinge), [100.0, 50.0 + hinge.middle, 2.0]);
            let [kerf] = kerf_points(&fold)[..] else {
                panic!("one kerf");
            };
            (kerf.map(|point| point[1] - 50.0), hinge.middle, hinge.wood)
        };
        let is = |wood: Vec<[f64; 2]>, kerf: [f64; 3], ends: [f64; 2]| {
            let (points, middle, reach) = places(wood);
            near(points, kerf);
            close(middle, kerf[0], 1e-9);
            assert_eq!(reach, ends);
        };
        is(vec![[-50.0, 50.0]], [0.0, -49.99, 49.99], [-50.0, 50.0]);
        is(vec![[-30.0, 50.0]], [0.0, -29.99, 49.99], [-30.0, 50.0]);
        let window = vec![[-50.0, -20.0], [20.0, 40.0]];
        is(window, [-35.0, -49.99, 39.99], [-50.0, 40.0]);
        // Not measured: its section's ends.
        is(Vec::new(), [0.0, -50.0, 50.0], [-50.0, 50.0]);
        // On the opposite face the row's axis runs the other way.
        let folds = [
            v_fold(1, top(), 100.0),
            BendInput {
                wood: vec![vec![[-50.0, -20.0], [20.0, 40.0]]],
                ..v_fold(2, bottom(), 300.0)
            },
        ];
        let hinge = row_of(&folds, None).unwrap().hinges[1];
        close(hinge.middle, 35.0, 1e-9);
        assert_eq!(hinge.wood, [-40.0, 50.0]);
    }

    #[test]
    fn one_v_fold_closes_at_full_amount() {
        let row = row_of(&[v_fold(1, top(), 200.0)], None).unwrap();
        near(row.axis, [0.0, 1.0, 0.0]);
        assert_eq!(row.hinges.len(), 1);
        let hinge = &row.hinges[0];
        assert_eq!(hinge.kerf_cuts, FeatureUid(1));
        close(hinge.at, 200.0, 1e-9);
        near(hinge.pivot, [200.0, 50.0, 2.0]);
        close(hinge.turn, -FRAC_PI_2, 1e-12);
        close(hinge.wood[0], -50.0, 1e-9);
        close(hinge.wood[1], 50.0, 1e-9);
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        assert_eq!(transforms.len(), 2);
        assert!(transforms[0].is_identity());
        near(
            transforms[1].apply_point([216.0, 0.0, 18.0]),
            [184.0, 0.0, 18.0],
        );
        near(
            transforms[1].apply_point([400.0, 0.0, 0.0]),
            [202.0, 0.0, 202.0],
        );
    }

    #[test]
    fn a_full_ring_turns_once() {
        let row = row_of(
            &[bend(1, top(), &[50.0, 150.0, 250.0, 350.0], 0.0, TAU)],
            None,
        )
        .unwrap();
        for hinge in &row.hinges {
            close(hinge.turn, -FRAC_PI_2, 1e-12);
        }
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        assert_eq!(transforms.len(), 5);
        near(transforms[4].apply_vector([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn amount_zero_moves_nothing() {
        let flat = |at| BendInput {
            amount: 0.0,
            ..v_fold(1, top(), at)
        };
        let row = row_of(&[flat(100.0), flat(300.0)], None).unwrap();
        for fixed in [Fixed::FromEnd, Fixed::OtherEnd] {
            let transforms = segment_transforms(&row, fixed);
            assert_eq!(transforms.len(), 3);
            assert!(transforms.iter().all(Transform::is_identity));
        }
    }

    #[test]
    fn other_end_holds_the_far_segment() {
        let row = row_of(&[v_fold(1, top(), 200.0)], None).unwrap();
        let transforms = segment_transforms(&row, Fixed::OtherEnd);
        assert!(transforms[1].is_identity());
        near(
            transforms[0].apply_point([184.0, 0.0, 18.0]),
            [216.0, 0.0, 18.0],
        );
    }

    #[test]
    fn a_u_in_one_row() {
        let transforms = segment_transforms(&u_row(), Fixed::FromEnd);
        near(
            transforms[2].apply_point([400.0, 0.0, 18.0]),
            [0.0, 0.0, 186.0],
        );
        near(
            transforms[2].apply_point([400.0, 0.0, 0.0]),
            [0.0, 0.0, 204.0],
        );
    }

    #[test]
    fn an_s_turns_the_other_way() {
        let row = row_of(&[v_fold(1, top(), 100.0), v_fold(2, bottom(), 300.0)], None).unwrap();
        near(row.hinges[1].pivot, [300.0, 50.0, 16.0]);
        close(row.hinges[1].turn, FRAC_PI_2, 1e-12);
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        near(
            transforms[2].apply_point([400.0, 0.0, 0.0]),
            [186.0, 0.0, 186.0],
        );
        near(
            transforms[2].apply_point([400.0, 0.0, 18.0]),
            [186.0, 0.0, 204.0],
        );
    }

    #[test]
    fn the_opening_matches_the_layout() {
        // 2 − 34·tan(π/56) = 0.0906010.
        close(opening_at_face(2.0, 17.0, FRAC_PI_2 / 14.0), 0.0906, 1e-4);
        close(opening_at_face(32.0, 16.0, FRAC_PI_2), 0.0, 1e-9);
    }

    /// ψ 30°, the kerfs at 150 and 180 square to them, sweep 90°.
    fn slanted_row(side: f64) -> Row {
        let (frame, slant) = slanted(top(), side);
        row_of(&[bend(1, frame, &[150.0, 180.0], slant, FRAC_PI_2)], None).unwrap()
    }

    fn winds(side: f64) {
        let row = slanted_row(side);
        near(row.axis, [side * 0.5, FRAC_PI_6.cos(), 0.0]);
        near(row.hinges[0].pivot, [173.2050808, 50.0, 2.0]);
        near(row.hinges[1].pivot, [207.8460969, 50.0, 2.0]);
        close(row.hinges[0].turn, -FRAC_PI_4, 1e-12);
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        let q = [350.0, 50.0, 18.0];
        let origin = row.frame.origin;
        let moved = transforms[2].apply_point(q);
        close(dot(sub(moved, origin), row.axis), side * 175.0, 1e-6);
        close(dot(sub(q, origin), row.axis), side * 175.0, 1e-6);
        near(
            transforms[2].apply_vector([0.0, 0.0, -1.0]),
            [FRAC_PI_6.cos(), -side * 0.5, 0.0],
        );
    }

    #[test]
    fn a_slanted_row_winds_right() {
        winds(-1.0);
    }

    #[test]
    fn a_slanted_row_winds_left() {
        winds(1.0);
    }

    #[test]
    fn a_slanted_hinge_keeps_to_the_wood() {
        // Right, ψ 30°: the kerf crosses the centre line at c = 20, and its
        // end toward the From end runs out through the end at t = 40.
        let (frame, slant) = slanted(top(), -1.0);
        let row = row_of(
            &[bend(1, frame, &[20.0 * FRAC_PI_6.cos()], slant, FRAC_PI_2)],
            None,
        )
        .unwrap();
        let hinge = &row.hinges[0];
        close(hinge.wood[0], -57.735027, 1e-6);
        close(hinge.wood[1], 40.0, 1e-6);
    }

    #[test]
    fn non_parallel_kerfs_are_refused() {
        let along = SketchFrame {
            x_axis: [0.0, 1.0, 0.0],
            ..top()
        };
        let message = row_of(&[v_fold(1, top(), 200.0), v_fold(2, along, 20.0)], None).unwrap_err();
        assert_eq!(
            message,
            "KerfCuts2's kerfs are not parallel to KerfCuts1's: bend them with a Bend Board each"
        );
        assert!(row_of(&[], None).is_err());
    }

    #[test]
    fn overlapping_zones_are_refused() {
        let message = row_of(
            &[
                bend(1, top(), &[100.0, 200.0], 0.0, FRAC_PI_2),
                v_fold(2, top(), 150.0),
            ],
            None,
        )
        .unwrap_err();
        assert_eq!(message, "KerfCuts2's kerfs lie between KerfCuts1's");
    }

    #[test]
    fn a_kerf_shared_by_two_bends_is_refused() {
        // At the end of both zones: not between, but in one place.
        let message = row_of(
            &[
                bend(1, top(), &[100.0, 150.0], 0.0, FRAC_PI_2),
                bend(2, top(), &[150.0, 200.0], 0.0, FRAC_PI_2),
            ],
            None,
        )
        .unwrap_err();
        assert_eq!(message, "KerfCuts2 has a kerf where KerfCuts1 has one");
        // One kerf each.
        let message =
            row_of(&[v_fold(1, top(), 100.0), v_fold(2, top(), 100.0)], None).unwrap_err();
        assert_eq!(message, "KerfCuts2 has a kerf where KerfCuts1 has one");
        // Kerfs 32 wide at the face 20 apart overlap: (32 + 32) / 2 = 32.
        let message =
            row_of(&[v_fold(1, top(), 100.0), v_fold(2, top(), 120.0)], None).unwrap_err();
        assert_eq!(message, "KerfCuts2 has a kerf where KerfCuts1 has one");
        // 40 apart they leave 8 of wood between them.
        assert!(row_of(&[v_fold(1, top(), 100.0), v_fold(2, top(), 140.0)], None).is_ok());
    }

    #[test]
    fn a_bend_off_the_first_ones_stretch_is_refused() {
        // A V-fold at 200 bent 90° turns the board past it up: a Kerf Cuts
        // made on that leg afterwards (at 300 on the flat board) goes into
        // the board along +x, its kerfs still along y (parallel), its pivot
        // at (200, 50, 102).
        let row = row_of(&[v_fold(1, top(), 200.0)], None).unwrap();
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        let up = transforms[1].apply_frame(&top());
        let leg = v_fold(3, up, 300.0);
        near(
            row_of(std::slice::from_ref(&leg), None).unwrap().hinges[0].pivot,
            [200.0, 50.0, 102.0],
        );
        let message =
            row_of(&[v_fold(1, top(), 100.0), leg.clone()], Some("BendBoard1")).unwrap_err();
        assert_eq!(
            message,
            "KerfCuts1 and KerfCuts3 lie on either side of a bend BendBoard1 made: bend them with a Bend Board each"
        );
        // Without one Bend Board to name (a board made bent, or bent by
        // several).
        let message = row_of(&[v_fold(1, top(), 100.0), leg], None).unwrap_err();
        assert_eq!(
            message,
            "KerfCuts3 is not on the board's straight stretch that KerfCuts1 is on: bend them with a Bend Board each"
        );
        // Turned 180° (a U): the leg's face is opposite the first's, but its
        // pivot (50, 50, 202) is 184 above the first's face, farther than
        // the board is thick (18).
        let row = row_of(&[v_fold(1, top(), 100.0), v_fold(2, top(), 300.0)], None).unwrap();
        let transforms = segment_transforms(&row, Fixed::FromEnd);
        let back = v_fold(3, transforms[2].apply_frame(&top()), 350.0);
        let message = row_of(&[v_fold(1, top(), 100.0), back], Some("BendBoard1")).unwrap_err();
        assert!(
            message.starts_with("KerfCuts1 and KerfCuts3 lie on either side"),
            "{message}"
        );
        // The opposite face of the same stretch is on it (a Z).
        assert!(
            row_of(
                &[v_fold(1, top(), 100.0), v_fold(2, bottom(), 300.0)],
                Some("BendBoard1")
            )
            .is_ok()
        );
    }

    #[test]
    fn the_split_spans_the_boards_reach() {
        // Square kerfs: the board's sides as they are.
        let wide = BendInput {
            sides: [-51.0, 52.0],
            ..v_fold(1, top(), 200.0)
        };
        let row = row_of(&[wide], None).unwrap();
        assert_eq!(row.hinges[0].reach, [-51.0, 52.0]);
        // The face's width still gives the wood.
        assert_eq!(row.hinges[0].wood, [-50.0, 50.0]);
        // Slanted (Right, ψ 30°): the sides 1 / cos ψ as far along the kerf,
        // wherever along the board it is.
        let (frame, slant) = slanted(top(), -1.0);
        let row = row_of(
            &[BendInput {
                sides: [-51.0, 52.0],
                ..bend(1, frame, &[100.0, 250.0], slant, FRAC_PI_2)
            }],
            None,
        )
        .unwrap();
        for hinge in &row.hinges {
            close(hinge.reach[0], -58.889727, 1e-6);
            close(hinge.reach[1], 60.044428, 1e-6);
        }
        // A Kerf Cuts on the opposite face: its kerfs' direction (its
        // frame's normal, -y) runs against the row's axis, and its reach is
        // measured along the row's axis.
        let row = row_of(
            &[
                v_fold(1, top(), 100.0),
                BendInput {
                    sides: [-51.0, 52.0],
                    ..v_fold(2, bottom(), 300.0)
                },
            ],
            None,
        )
        .unwrap();
        assert_eq!(row.hinges[1].reach, [-52.0, 51.0]);
    }

    #[test]
    fn other_end_holds_the_far_leg_of_a_u() {
        // Segment 2 (x past 300) stays; the middle turns +90° about (300, 2)
        // and the first leg with it and +90° about (100, 2): (x, z) about a
        // pivot to (z, −x). The board's corner (0, 0) goes to (98, 102),
        // then to (400, 204); (0, 18) to (116, 102), then (400, 186).
        let transforms = segment_transforms(&u_row(), Fixed::OtherEnd);
        assert!(transforms[2].is_identity());
        near(
            transforms[1].apply_point([100.0, 0.0, 2.0]),
            [300.0, 0.0, 202.0],
        );
        near(
            transforms[0].apply_point([0.0, 0.0, 0.0]),
            [400.0, 0.0, 204.0],
        );
        near(
            transforms[0].apply_point([0.0, 0.0, 18.0]),
            [400.0, 0.0, 186.0],
        );
    }

    #[test]
    fn slanted_kerfs_on_opposite_faces_need_opposite_hands() {
        // Seen from below, a Right kerf leans the other way.
        let (top_right, slant) = slanted(top(), -1.0);
        let row = bend(1, top_right, &[150.0, 180.0], slant, FRAC_PI_2);
        let tan = FRAC_PI_6.tan();
        let right = SketchFrame {
            x_axis: [FRAC_PI_6.cos(), -0.5, 0.0],
            ..bottom()
        };
        let message = row_of(
            &[row.clone(), bend(2, right, &[300.0], -tan, FRAC_PI_2)],
            None,
        )
        .unwrap_err();
        assert_eq!(
            message,
            "KerfCuts2's kerfs are not parallel to KerfCuts1's: bend them with a Bend Board each (on the opposite face, parallel kerfs need the other hand)"
        );
        let left = SketchFrame {
            x_axis: [FRAC_PI_6.cos(), 0.5, 0.0],
            ..bottom()
        };
        let row = row_of(&[row, bend(2, left, &[300.0], tan, FRAC_PI_2)], None).unwrap();
        assert_eq!(row.hinges.len(), 3);
        close(row.hinges[2].at, 300.0, 1e-6);
        close(row.hinges[2].turn, FRAC_PI_2, 1e-12);
    }

    #[test]
    fn segments_count_the_hinges_before() {
        let row = u_row();
        assert_eq!(segment_of(&row, 50.0), 0);
        assert_eq!(segment_of(&row, 200.0), 1);
        assert_eq!(segment_of(&row, 350.0), 2);
    }
}
