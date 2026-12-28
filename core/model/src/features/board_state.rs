// SPDX-License-Identifier: MIT
//! The state of a board through the timeline: which Bend Boards are in
//! effect on it, whether it is bent or flat now, and where a frame taken
//! from it at one place in the timeline (a Kerf Cuts') is at a later one.
//!
//! - The steps of a board ([`board_steps`]) are the features that change
//!   its shape or its place as a whole: a Bend Board, the switches between
//!   flat and bent ([`StepKind::Flatten`], [`StepKind::BendAgain`]), and a
//!   rigid move (Move/Copy, Align). Other features change only its wood and
//!   leave its frames alone. A copy goes on from its original's steps
//!   before the copy, its faces renamed by the move that made it
//!   ([`BoardStep::copy`]).
//! - A Bend Board's row of hinges lies on the board before that bend; its
//!   motions take each segment from there to the bent board. A move by M
//!   takes both boards along, whichever of them the board is just then: the
//!   row goes by M, and a motion T becomes M T M⁻¹.
//! - A flat board keeps its Bend Boards: bending it again brings all of
//!   them back.
//! - What was cut on the flat board has its place there; what was cut on
//!   the bent one is looked for there, for all bends together: on the bent
//!   board, legs lie anywhere in the plane of a later row. (The flat board
//!   is the board before its first bend, carried along by the moves.)
//! - The hinges cut the flat board into cells, its legs. A cell is told by
//!   its segment of each bend, the number of that bend's hinges between it
//!   and the row's start, and its motion to the bent board is those
//!   segments' motions one after the other, in the order of the bends. The
//!   board need not be one strip (a tray's flaps fold in two directions):
//!   a bend cuts only the leg its row lies on, and the others hang on that
//!   leg's pieces by the hinges between them ([`Legs`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mitcad_vec3::{cross, dot, sub};

use super::bend_board::BendBoardOutput;
use super::bend_board::hinges::{
    BendInput, ON_THE_STRETCH, PARALLEL, Reach, Row, kerf_points, segment_of,
};
use super::moves::copy_instance;
use super::pattern::PatternObjects;
use super::{FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, FeatureUid};
use crate::profile::SketchFrame;
use crate::recompute::{ChangeHead, FeatureResult, Output};
use crate::transform::{Instance, Transform};

/// The two shapes of a board that a Bend Board bent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardShape {
    Flat,
    Bent,
}

/// What a step does to the board.
#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    /// A Bend Board, with what it found.
    Bend(Arc<BendBoardOutput>),
    /// All bends in effect opened: the board is flat.
    Flatten,
    /// All bends in effect made again.
    BendAgain,
    /// The board moved by a rigid motion.
    Move(Transform),
}

/// One step of a board.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardStep {
    pub uid: FeatureUid,
    /// The feature's name, for messages.
    pub name: String,
    /// Where the feature is in the timeline.
    pub at: usize,
    pub kind: StepKind,
    /// What the step renames the board's faces by: it is a move that copied
    /// the board.
    pub copy: Option<Instance>,
}

/// A Bend Board in effect, its row and motions carried along by the moves
/// of the board since.
#[derive(Debug, Clone, PartialEq)]
pub struct BendNow {
    pub uid: FeatureUid,
    pub name: String,
    /// On the board as the bends before this one leave it.
    pub row: Row,
    /// The row's place on the flat board
    /// ([`BendBoardOutput::flat`]).
    pub flat: Option<Row>,
    pub transforms: Vec<Transform>,
    pub thickness: f64,
    /// The board's, where it was flat for the first bend.
    pub reach: Reach,
}

/// Where a bend's frame is after the steps ([`carry_frame`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Carried {
    pub frame: SketchFrame,
    /// The segment it lies in of each Bend Board it went through since it
    /// was made, by the Bend Board's uid. None of them when the board is
    /// again as it was then, by the same bends.
    pub segments: BTreeMap<FeatureUid, usize>,
    /// The motion that takes it from there to the flat board. None when it
    /// was made on the bent board and its leg is not found (it lies in wood
    /// added there).
    pub to_flat: Option<Transform>,
}

/// Kerfs on one face of one leg of the board: the frame on that face, and on
/// it, of each kerf, a place over its wood and both ends of that wood.
struct OnLeg {
    frame: SketchFrame,
    kerfs: Vec<[[f64; 3]; 3]>,
}

impl OnLeg {
    fn bend(bend: &BendInput) -> Self {
        Self {
            frame: bend.frame,
            kerfs: kerf_points(bend),
        }
    }

    fn moved(&self, by: &Transform) -> Self {
        Self {
            frame: by.apply_frame(&self.frame),
            kerfs: self
                .kerfs
                .iter()
                .map(|kerf| kerf.map(|point| by.apply_point(point)))
                .collect(),
        }
    }

    fn points(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        self.kerfs.iter().flatten().copied()
    }
}

/// How far `point` lies along the row, and under its face.
fn place(row: &Row, point: [f64; 3]) -> (f64, f64) {
    let from = sub(point, row.frame.origin);
    (dot(from, row.frame.x_axis), dot(from, row.frame.y_axis))
}

/// The segment of each bend that a leg of the flat board lies in.
type Cell = Vec<usize>;

/// The legs that rows of hinges cut the flat board into. A hinge line does
/// not go on past its own leg: a flap can reach beyond the line another one
/// folds at.
struct Legs<'r> {
    rows: Vec<&'r Row>,
    /// Of each row, the legs it does not lie on (as the rows before it cut
    /// them) and the segment each hangs on and moves with. On its own leg
    /// the place along the row tells the segment.
    others: Vec<BTreeMap<Cell, usize>>,
    /// In order along the first row.
    cells: Vec<Cell>,
}

impl<'r> Legs<'r> {
    fn new(rows: Vec<&'r Row>) -> Self {
        let mut legs = Self {
            rows: Vec::with_capacity(rows.len()),
            others: Vec::with_capacity(rows.len()),
            cells: vec![Cell::new()],
        };
        // The hinges so far: the two legs each joins, and a place in the wood
        // on its pivot line.
        let mut joints: Vec<([Cell; 2], [f64; 3])> = Vec::new();
        for row in rows {
            let leg = match row.hinges.first() {
                Some(hinge) => legs.cell_at(row.in_wood(hinge)),
                None => legs.cells[0].clone(),
            };
            // From that leg on over the joints: what hangs on a joint of it
            // goes with the piece that joint is on.
            let mut others: BTreeMap<Cell, usize> = BTreeMap::new();
            let mut reached = vec![leg.clone()];
            while let Some(from) = reached.pop() {
                for (ends, pivot) in &joints {
                    let to = match ends {
                        [a, b] if *a == from => b,
                        [a, b] if *b == from => a,
                        _ => continue,
                    };
                    if *to == leg || others.contains_key(to) {
                        continue;
                    }
                    let segment = match others.get(&from) {
                        Some(segment) => *segment,
                        None => segment_of(row, place(row, *pivot).0),
                    };
                    others.insert(to.clone(), segment);
                    reached.push(to.clone());
                }
            }
            let with = |cell: &Cell, segment: usize| [&cell[..], &[segment]].concat();
            for (ends, pivot) in &mut joints {
                for end in ends {
                    let segment = match others.get(end) {
                        Some(segment) => *segment,
                        None => segment_of(row, place(row, *pivot).0),
                    };
                    *end = with(end, segment);
                }
            }
            joints.extend(
                row.hinges
                    .iter()
                    .enumerate()
                    .map(|(k, hinge)| ([with(&leg, k), with(&leg, k + 1)], row.in_wood(hinge))),
            );
            legs.cells = legs
                .cells
                .iter()
                .flat_map(|cell| match others.get(cell) {
                    Some(segment) => vec![with(cell, *segment)],
                    None => (0..=row.hinges.len()).map(|k| with(cell, k)).collect(),
                })
                .collect();
            legs.rows.push(row);
            legs.others.push(others);
        }
        legs
    }

    /// The leg a point of the flat board lies on.
    fn cell_at(&self, point: [f64; 3]) -> Cell {
        let mut cell = Cell::with_capacity(self.rows.len());
        for (row, others) in self.rows.iter().zip(&self.others) {
            let segment = match others.get(&cell) {
                Some(segment) => *segment,
                None => segment_of(row, place(row, point).0),
            };
            cell.push(segment);
        }
        cell
    }
}

/// A board after its steps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardNow {
    /// None for a board that was never bent.
    pub shape: Option<BoardShape>,
    /// In the order they bend, on a flat board too.
    pub bends: Vec<BendNow>,
    /// The last switch between flat and bent.
    pub last_switch: Option<FeatureUid>,
}

impl BoardNow {
    fn take(&mut self, step: &BoardStep) {
        match &step.kind {
            StepKind::Bend(bend) => {
                self.shape = Some(BoardShape::Bent);
                self.bends.push(BendNow {
                    uid: step.uid,
                    name: step.name.clone(),
                    row: bend.row.clone(),
                    flat: bend.flat.clone(),
                    transforms: bend.transforms.clone(),
                    thickness: bend.thickness,
                    reach: bend.reach,
                });
            }
            StepKind::Flatten => {
                self.shape = Some(BoardShape::Flat);
                self.last_switch = Some(step.uid);
            }
            StepKind::BendAgain => {
                self.shape = Some(BoardShape::Bent);
                self.last_switch = Some(step.uid);
            }
            StepKind::Move(by) => {
                let back = by.inverse_rigid().expect("a board's move is rigid");
                for bend in &mut self.bends {
                    bend.row = bend.row.moved(by);
                    bend.flat = bend.flat.as_ref().map(|row| row.moved(by));
                    bend.reach.along = by.apply_vector(bend.reach.along);
                    for transform in &mut bend.transforms {
                        *transform = by.after(transform).after(&back);
                    }
                }
            }
        }
    }

    /// The legs of the flat board; `name` is what is to be found there, for
    /// the message.
    fn legs(&self, name: &str) -> Result<Legs<'_>, String> {
        self.bends
            .iter()
            .map(|bend| bend.flat.as_ref().ok_or(bend))
            .collect::<Result<_, _>>()
            .map(Legs::new)
            .map_err(|bend| {
                format!(
                    "{name}'s kerfs cannot be followed through {}: the leg it bends is not found on the flat board",
                    bend.name
                )
            })
    }

    /// The motion of a cell of the flat board to the bent one.
    fn motion(&self, cell: &[usize]) -> Transform {
        self.bends
            .iter()
            .zip(cell)
            .fold(Transform::IDENTITY, |motion, (bend, k)| {
                bend.transforms[*k].after(&motion)
            })
    }

    /// The motion that takes kerfs on a leg of the bent board to the flat
    /// one: that of the cell which, undone, brings every point of them into
    /// that cell and between the board's faces, parallel to them, and their
    /// middles between its sides (a helix's legs lie beside each other in
    /// one plane). `name` is their feature's, for the message.
    ///
    /// Where the board comes back to itself more than one cell can be right:
    /// two legs that touch, or the first and the last of a closed ring, each
    /// going on past the other's end. The one whose face the kerfs go into
    /// from is taken, and on which they lie between the board's ends.
    fn leg_to_flat(&self, leg: &OnLeg, name: &str) -> Result<Transform, String> {
        let legs = self.legs(name)?;
        let Some(first) = self.bends.first() else {
            return Ok(Transform::IDENTITY);
        };
        let reach = &first.reach;
        let start = legs.rows[0];
        let SketchFrame { origin, y_axis, .. } = start.frame;
        let across = cross(reach.along, y_axis);
        let on_board = |cell: &[usize], point: [f64; 3]| {
            let (_, depth) = place(start, point);
            (-ON_THE_STRETCH..=first.thickness + ON_THE_STRETCH).contains(&depth)
                && legs.cell_at(point) == cell
        };
        // (The ends of a kerf can lie past the sides, on a leg that was made
        // wider since.)
        let between_sides = |centre: [f64; 3]| {
            let at = dot(sub(centre, origin), across);
            (reach.sides[0] - ON_THE_STRETCH..=reach.sides[1] + ON_THE_STRETCH).contains(&at)
        };
        let mut nearest: Option<(f64, f64, Transform)> = None;
        // The first bend between kerfs of which only some lie on a leg.
        let mut crossed = None;
        for cell in &legs.cells {
            let Some(back) = self.motion(cell).inverse_rigid() else {
                continue;
            };
            let leg = leg.moved(&back);
            // A kerf is a line, which can lie in a leg at right angles to
            // the face it was cut into.
            if dot(leg.frame.y_axis, y_axis).abs() < 1.0 - PARALLEL {
                continue;
            }
            let mut centres = leg.kerfs.iter().map(|[centre, ..]| *centre);
            if !centres.clone().all(between_sides)
                || !leg.points().all(|point| on_board(cell, point))
            {
                if crossed.is_none()
                    && centres.any(|centre| between_sides(centre) && on_board(cell, centre))
                {
                    crossed = self.bends.iter().enumerate().find(|(b, _)| {
                        leg.points()
                            .any(|point| legs.cell_at(point)[*b] != cell[*b])
                    });
                }
                continue;
            }
            let face = if dot(leg.frame.y_axis, y_axis) < 0.0 {
                first.thickness
            } else {
                0.0
            };
            // How far off the board's face, or before its start, the kerfs
            // are; and how far past its length, which only decides between
            // legs alike in that: it can be measured on a piece of the face.
            let (mut off, mut past) = (0.0_f64, 0.0_f64);
            for centre in centres {
                let (_, depth) = place(start, centre);
                let at = dot(sub(centre, origin), reach.along);
                off = off.max((depth - face).abs()).max(-at);
                past = past.max(at - reach.length);
            }
            let nearer = nearest.is_none_or(|(least_off, least_past, _)| {
                off < least_off - ON_THE_STRETCH
                    || (off <= least_off + ON_THE_STRETCH && past < least_past - ON_THE_STRETCH)
            });
            if nearer {
                nearest = Some((off, past, back));
            }
        }
        match (nearest, crossed) {
            (Some((.., back)), _) => Ok(back),
            (None, Some((_, bend))) => {
                Err(format!("{name}'s kerfs cross a bend {} made", bend.name))
            }
            (None, None) => Err(format!(
                "{name}'s kerfs are not found on the board as it was before {} bent it",
                first.name
            )),
        }
    }

    /// The cell that kerfs on the flat board lie in.
    fn cell_of(&self, kerfs: &OnLeg, name: &str) -> Result<Cell, String> {
        let legs = self.legs(name)?;
        let mut cell: Option<Cell> = None;
        for point in kerfs.points() {
            let here = legs.cell_at(point);
            let cell = cell.get_or_insert_with(|| here.clone());
            if let Some(b) = (0..here.len()).find(|b| cell[*b] != here[*b]) {
                return Err(format!(
                    "{name}'s kerfs cross a bend {} already made",
                    self.bends[b].name
                ));
            }
        }
        Ok(cell.unwrap_or_else(|| legs.cells[0].clone()))
    }

    /// Refuses to bend a board that is flattened: its bends would be half
    /// open. `body` is the board's name, `name` gives a feature's.
    pub fn check_not_flattened(
        &self,
        body: &str,
        name: impl Fn(FeatureUid) -> String,
    ) -> Result<(), String> {
        match (self.shape, self.last_switch) {
            (Some(BoardShape::Flat), Some(flatten)) => Err(format!(
                "{body} is flattened by {}: bend it again first",
                name(flatten)
            )),
            _ => Ok(()),
        }
    }
}

/// The board after all its steps.
pub fn board_now(steps: &[BoardStep]) -> BoardNow {
    let mut now = BoardNow::default();
    for step in steps {
        now.take(step);
    }
    now
}

/// The bend's frame, from where it was at the place `since` in the
/// timeline, to where the board is after all steps. The earlier steps count
/// too: a board bent before `since` can be flattened after it.
pub fn carry_frame(bend: &BendInput, since: usize, steps: &[BoardStep]) -> Result<Carried, String> {
    let (earlier, later): (Vec<_>, Vec<_>) = steps.iter().partition(|step| step.at <= since);
    let mut now = BoardNow::default();
    for step in earlier {
        now.take(step);
    }
    let was = now.clone();
    let mut moved = Transform::IDENTITY;
    let mut through = BTreeSet::new();
    for step in later {
        now.take(step);
        match &step.kind {
            StepKind::Bend(_) => {
                through.insert(step.uid);
            }
            StepKind::Flatten | StepKind::BendAgain => {
                through.extend(now.bends.iter().map(|bend| bend.uid));
            }
            StepKind::Move(by) => moved = by.after(&moved),
        }
    }
    let kerfs = OnLeg::bend(bend);
    // In the shape it was made in, by the same bends, the board only moved:
    // the frame need not be found on the flat board.
    if was.shape == now.shape && was.bends.len() == now.bends.len() {
        let kerfs = kerfs.moved(&moved);
        let to_flat = match now.shape {
            Some(BoardShape::Bent) => now.leg_to_flat(&kerfs, &bend.name).ok(),
            _ => Some(Transform::IDENTITY),
        };
        return Ok(Carried {
            frame: kerfs.frame,
            segments: BTreeMap::new(),
            to_flat,
        });
    }
    let kerfs = kerfs.moved(&match was.shape {
        Some(BoardShape::Bent) => moved.after(&was.leg_to_flat(&kerfs, &bend.name)?),
        _ => moved,
    });
    let cell = now.cell_of(&kerfs, &bend.name)?;
    let motion = match now.shape {
        Some(BoardShape::Bent) => now.motion(&cell),
        _ => Transform::IDENTITY,
    };
    let segments = now
        .bends
        .iter()
        .zip(cell)
        .filter(|(bend, _)| through.contains(&bend.uid))
        .map(|(bend, k)| (bend.uid, k))
        .collect();
    Ok(Carried {
        frame: motion.apply_frame(&kerfs.frame),
        segments,
        to_flat: motion.inverse_rigid(),
    })
}

/// The steps of `body` in the results `history`, in timeline order. Only
/// results that are ok count. `read` is told every result that is one, or
/// would be one if it were ok, by its feature's definition: what the steps
/// depend on besides the body itself.
pub(crate) fn board_steps<'a, S>(
    history: &[FeatureResult<S>],
    feature: impl Fn(FeatureUid) -> Option<&'a Arc<FeatureEntry>>,
    body: BodyUid,
    mut read: impl FnMut(&FeatureResult<S>),
) -> Vec<BoardStep> {
    // From the last to the first: a copy leads to its original, as that
    // was before the copy.
    let mut steps = Vec::new();
    let mut before = history.len();
    let mut original = Some(body);
    while let Some(body) = original.take() {
        for (at, result) in history[..before].iter().enumerate().rev() {
            let Some(entry) = feature(result.uid) else {
                continue;
            };
            let concerns = match &entry.def {
                FeatureDef::BendBoard(def) => def.bends.first().is_some_and(|bend| {
                    matches!(feature(bend.kerf_cuts).map(|kerf_cuts| &kerf_cuts.def),
                        Some(FeatureDef::KerfCuts(kerf_cuts)) if kerf_cuts.body == body)
                }),
                FeatureDef::Move(def) if def.copy => body.feature == result.uid,
                FeatureDef::Move(def) => def.bodies.contains(&body),
                FeatureDef::Align(def) => def.bodies.contains(&body),
                // (Rigid by a factor of 1 only.)
                FeatureDef::Scale(def) => def.bodies.contains(&body),
                FeatureDef::FlattenBoard(def) => def.body == body,
                FeatureDef::BendAgain(def) => def.body == body,
                _ => false,
            };
            if !concerns {
                continue;
            }
            read(result);
            let Some(output) = result.output.as_ref().filter(|_| result.status.is_ok()) else {
                continue;
            };
            let motion = output.moved.filter(Transform::is_rigid);
            let kind = match (&entry.def, &output.extras.bend_board, motion) {
                (FeatureDef::FlattenBoard(_), ..) => StepKind::Flatten,
                (FeatureDef::BendAgain(_), ..) => StepKind::BendAgain,
                (_, Some(bend), _) if bend.body == body => StepKind::Bend(bend.clone()),
                (_, _, Some(by)) if sets(output, body) => StepKind::Move(by),
                _ => continue,
            };
            original = output.made_from.get(&body).copied();
            steps.push(BoardStep {
                uid: result.uid,
                name: entry.name.clone(),
                at,
                kind,
                copy: original.map(|_| copy_instance(result.uid)),
            });
            if original.is_some() {
                before = at;
                break;
            }
        }
    }
    steps.reverse();
    steps
}

/// Whether a result gives `body` a shape.
fn sets<S>(output: &Output<S>, body: BodyUid) -> bool {
    let mut heads = output.changes.heads().iter();
    heads.any(|head| matches!(head, ChangeHead::Set(set, _) if *set == body))
}

/// A result that gave a board another shape without being one of its steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoardChange {
    pub uid: FeatureUid,
    /// Where the feature is in the timeline.
    pub at: usize,
    /// It is no longer the same board: not wood was cut or joined, the body
    /// was changed as a whole ([`remakes`]).
    pub whole: bool,
}

/// The results in `history` that changed `body` besides its `steps`
/// ([`board_steps`]), in timeline order; a copy's go on with its
/// original's, as its steps do.
pub(crate) fn board_changes<'a, S>(
    history: &[FeatureResult<S>],
    feature: impl Fn(FeatureUid) -> Option<&'a Arc<FeatureEntry>>,
    mut body: BodyUid,
    steps: &[BoardStep],
) -> Vec<BoardChange> {
    let mut changes = Vec::new();
    for (at, result) in history.iter().enumerate().rev() {
        let Some(output) = result.output.as_ref().filter(|_| result.status.is_ok()) else {
            continue;
        };
        match steps.iter().find(|step| step.at == at) {
            Some(step) if step.copy.is_some() => {
                body = output.made_from.get(&body).copied().unwrap_or(body);
            }
            Some(_) => {}
            None if sets(output, body) => changes.push(BoardChange {
                uid: result.uid,
                at,
                whole: feature(result.uid).is_some_and(|entry| remakes(&entry.def, body)),
            }),
            None => {}
        }
    }
    changes.reverse();
    changes
}

/// Refuses to switch a board that was changed as a whole after a Bend Board
/// bent it: it is no longer that board on its other side. `body` is its
/// name.
pub(crate) fn check_same_board(
    body: &str,
    steps: &[BoardStep],
    changes: &[BoardChange],
) -> Result<(), String> {
    for change in changes.iter().filter(|change| change.whole) {
        let bend = steps
            .iter()
            .rfind(|step| step.at < change.at && matches!(step.kind, StepKind::Bend(_)));
        if let Some(bend) = bend {
            return Err(no_longer(body, &bend.name));
        }
    }
    Ok(())
}

/// What is said of a body that is not the board the Bend Board `bend` bent
/// any more, or only an image of it.
pub(crate) fn no_longer(body: &str, bend: &str) -> String {
    format!("{body} is no longer the board {bend} bent")
}

/// Whether a feature that sets `body` changes it as a whole rather than
/// cutting wood from it or joining wood to it: it scales or moves it (as a
/// rigid motion it is one of the board's steps, and is not asked about),
/// joins it to images of itself, or bends, folds or unfolds it.
fn remakes(def: &FeatureDef, body: BodyUid) -> bool {
    matches!(
        def,
        FeatureDef::Scale(_)
            | FeatureDef::Move(_)
            | FeatureDef::Align(_)
            | FeatureDef::BodyTransfer(_)
            | FeatureDef::WrapBody(_)
            | FeatureDef::SheetUnfold(_)
            | FeatureDef::SheetRefold(_)
            | FeatureDef::SheetFold(_)
            | FeatureDef::SheetBend(_)
            | FeatureDef::SheetBumpBend(_)
            | FeatureDef::SheetJog(_)
    ) || repeats(def, body)
}

/// Whether the feature is a pattern or a mirror of `body` itself.
fn repeats(def: &FeatureDef, body: BodyUid) -> bool {
    let objects = match def {
        FeatureDef::RectangularPattern(def) => &def.objects,
        FeatureDef::CircularPattern(def) => &def.objects,
        FeatureDef::PathPattern(def) => &def.objects,
        FeatureDef::PatternAtPoints(def) => &def.objects,
        FeatureDef::TablePattern(def) => &def.objects,
        FeatureDef::ScalePattern(def) => &def.objects,
        FeatureDef::Mirror(def) => &def.objects,
        _ => return false,
    };
    matches!(objects, PatternObjects::Bodies { bodies } if bodies.contains(&body))
}

/// How a body came from a bent board without being one of its copies by
/// Move/Copy, which go on with the board's steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FromBent {
    /// It is a piece the board was split into.
    Piece,
    /// It is an image of the board a mirror or a pattern made; the last
    /// Bend Board of the board then.
    Image(String),
}

/// Whether `body`, or what it is a copy, a piece or an image of, was made
/// from a board while that was bent.
pub(crate) fn came_from_bent<'a, S>(
    history: &[FeatureResult<S>],
    feature: impl Fn(FeatureUid) -> Option<&'a Arc<FeatureEntry>>,
    mut body: BodyUid,
) -> Option<FromBent> {
    let mut before = history.len();
    loop {
        before = history[..before]
            .iter()
            .position(|result| result.uid == body.feature)?;
        let source = *history[before].output.as_ref()?.made_from.get(&body)?;
        let def = &feature(body.feature)?.def;
        if !matches!(def, FeatureDef::Move(_)) {
            let now = board_now(&board_steps(&history[..before], &feature, source, |_| {}));
            if let (Some(BoardShape::Bent), Some(bend)) = (now.shape, now.bends.last()) {
                return Some(if repeats(def, source) {
                    FromBent::Image(bend.name.clone())
                } else {
                    FromBent::Piece
                });
            }
        }
        body = source;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::bend_board::hinges::tests::{
        bend, bottom, near, near_frame, slanted, top, u_row, v_fold,
    };
    use crate::features::bend_board::hinges::{Fixed, reach_of, row_of, segment_transforms};
    use crate::kernel::Curve3;
    use crate::recompute::Read;
    use crate::test_support::def;
    use crate::testing::{MockKernel, MockShape};
    use crate::{Document, FeatureStatus};
    use mitcad_vec3::add_scaled;
    use serde_json::json;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_6, PI, TAU};

    /// The U of `hinges`' tests as the Bend Board F10, at 1 in the timeline.
    fn u_bend() -> BoardStep {
        let folds = [v_fold(1, top(), 100.0), v_fold(2, top(), 300.0)];
        BoardStep {
            name: "BendBoard1".to_owned(),
            ..bend_board(&[], 10, 1, &folds.map(|fold| (fold, 0)), Fixed::FromEnd)
        }
    }

    fn step(uid: u64, at: usize, kind: StepKind) -> BoardStep {
        let name = match kind {
            StepKind::Bend(_) => "BendBoard1",
            StepKind::Flatten => "FlattenBoard1",
            StepKind::BendAgain => "BendAgain1",
            StepKind::Move(_) => "Move1",
        };
        BoardStep {
            uid: FeatureUid(uid),
            name: name.to_owned(),
            at,
            kind,
            copy: None,
        }
    }

    /// A turn about a slanted axis off the origin, and a shift.
    fn motion() -> Transform {
        Transform::translation([10.0, 200.0, -30.0])
            .after(&Transform::rotation([5.0, 6.0, 7.0], [1.0, 2.0, 3.0], 0.8).unwrap())
    }

    /// The motions of the U's segments.
    fn u_transforms() -> Vec<Transform> {
        segment_transforms(&u_row(), Fixed::FromEnd)
    }

    #[test]
    fn a_move_carries_the_row_and_its_motions() {
        let by = motion();
        let bent = board_now(&[u_bend()]);
        let now = board_now(&[u_bend(), step(11, 2, StepKind::Move(by))]);
        assert_eq!(now.shape, Some(BoardShape::Bent));
        let (bent, moved) = (&bent.bends[0], &now.bends[0]);
        assert_eq!((moved.uid, moved.thickness), (FeatureUid(10), 18.0));
        assert_eq!(moved.name, "BendBoard1");
        // A point of each segment bent then moved is the point moved then
        // bent.
        for (k, x) in [50.0, 200.0, 350.0].into_iter().enumerate() {
            let point = [x, 20.0, 5.0];
            near(
                moved.transforms[k].apply_point(by.apply_point(point)),
                by.apply_point(bent.transforms[k].apply_point(point)),
            );
        }
        // The hinges lie on the moved board, as far along its row.
        near_frame(&moved.row.frame, &by.apply_frame(&top()));
        near(moved.row.axis, by.apply_vector([0.0, 1.0, 0.0]));
        for (hinge, at) in moved.row.hinges.iter().zip([100.0, 300.0]) {
            near(hinge.pivot, by.apply_point([at, 50.0, 2.0]));
            assert_eq!(hinge.at, at);
            near(
                hinge.pivot,
                add_scaled(
                    add_scaled(moved.row.frame.origin, moved.row.frame.x_axis, at),
                    moved.row.frame.y_axis,
                    16.0,
                ),
            );
        }
        // The same on the flattened board.
        let flat = board_now(&[
            u_bend(),
            step(12, 2, StepKind::Flatten),
            step(11, 3, StepKind::Move(by)),
        ]);
        assert_eq!(flat.bends, now.bends);
    }

    #[test]
    fn a_frame_survives_flatten_and_bend_again() {
        let by = motion();
        let steps = [
            u_bend(),
            step(11, 3, StepKind::Flatten),
            step(12, 5, StepKind::Move(by)),
            step(13, 7, StepKind::BendAgain),
        ];
        for (segment, x) in [50.0, 200.0, 350.0].into_iter().enumerate() {
            for flat in [top(), bottom()] {
                let bent = u_transforms()[segment].apply_frame(&flat);
                let expected = by.apply_frame(&bent);
                // Cut before the bend, on the bent board, and on the flat one
                // before its move; then on it after the move.
                let cut = [
                    (0, flat),
                    (2, bent),
                    (4, flat),
                    (6, by.apply_frame(&flat)),
                    (8, expected),
                ];
                for (since, frame) in cut {
                    let (carried, segments) = carry(&v_fold(3, frame, x), since, &steps).unwrap();
                    near_frame(&carried, &expected);
                    // (Cut on the bent board, it is as it was then.)
                    let through = (![2, 8].contains(&since)).then_some((FeatureUid(10), segment));
                    assert_eq!(segments, through.into_iter().collect(), "{since}");
                }
                // Cut on the bent board, flat and moved now.
                let (carried, _) = carry(&v_fold(3, bent, x), 2, &steps[..3]).unwrap();
                near_frame(&carried, &by.apply_frame(&flat));
            }
        }
    }

    /// The bend's frame carried through the steps, and its segments.
    fn carry(
        bend: &BendInput,
        since: usize,
        steps: &[BoardStep],
    ) -> Result<(SketchFrame, BTreeMap<FeatureUid, usize>), String> {
        carry_frame(bend, since, steps).map(|carried| (carried.frame, carried.segments))
    }

    /// A Bend Board of `bends` after the steps `before`, each bend's frame
    /// as it was at its place in the timeline.
    fn bend_board(
        before: &[BoardStep],
        uid: u64,
        at: usize,
        bends: &[(BendInput, usize)],
        fixed: Fixed,
    ) -> BoardStep {
        let mut now = Vec::new();
        let mut to_flat = None;
        for (bend, since) in bends {
            let carried = carry_frame(bend, *since, before).unwrap();
            to_flat = to_flat.or(carried.to_flat);
            now.push(BendInput {
                frame: carried.frame,
                ..bend.clone()
            });
        }
        let row = row_of(&now, None).unwrap();
        let output = BendBoardOutput {
            body: "F1.b0".parse().unwrap(),
            transforms: segment_transforms(&row, fixed),
            flat: to_flat.map(|by| row.moved(&by)),
            row,
            thickness: 18.0,
            reach: reach_of(&now[0]),
            bends: Vec::new(),
        };
        BoardStep {
            name: format!("BendBoard{uid}"),
            ..step(uid, at, StepKind::Bend(Arc::new(output)))
        }
    }

    fn segments(of: &[(u64, usize)]) -> BTreeMap<FeatureUid, usize> {
        of.iter().map(|(uid, k)| (FeatureUid(*uid), *k)).collect()
    }

    /// The U made by two Bend Boards: the second's row lies on the leg the
    /// first turned.
    fn chained_u() -> [BoardStep; 2] {
        let folds = [v_fold(1, top(), 100.0), v_fold(2, top(), 300.0)].map(|fold| [(fold, 0)]);
        let first = bend_board(&[], 11, 1, &folds[0], Fixed::FromEnd);
        let second = bend_board(
            std::slice::from_ref(&first),
            12,
            2,
            &folds[1],
            Fixed::FromEnd,
        );
        [first, second]
    }

    #[test]
    fn a_frame_goes_back_through_a_chain_of_bends() {
        // Kerfs cut on each leg of the bent U, the first one's not in the
        // plane of the second row.
        let by = motion();
        let [first, second] = chained_u();
        let steps = [
            first,
            second,
            step(20, 4, StepKind::Flatten),
            step(21, 5, StepKind::BendAgain),
            step(22, 6, StepKind::Move(by)),
            step(23, 7, StepKind::Flatten),
        ];
        for (leg, at) in [50.0, 200.0, 350.0].into_iter().enumerate() {
            let lies_in = segments(&[(11, leg.min(1)), (12, leg / 2)]);
            // Bent again by the same bends the board only moved: its legs
            // are not asked for.
            let none = BTreeMap::new();
            for face in [top(), bottom()] {
                let bent = u_transforms()[leg].apply_frame(&face);
                let expected = [
                    (3, face, &lies_in),
                    (4, bent, &none),
                    (5, by.apply_frame(&bent), &none),
                    (6, by.apply_frame(&face), &lies_in),
                ];
                for (count, frame, legs) in expected {
                    let (carried, through) =
                        carry(&v_fold(3, bent, at), 3, &steps[..count]).unwrap();
                    near_frame(&carried, &frame);
                    assert_eq!(&through, legs, "{at}");
                }
            }
        }
    }

    /// Bent by one Bend Board of `folds`, kerfs of `flat` cut on the bent
    /// board lie in `segment`, and come back to `flat` on the flattened one.
    fn comes_back(folds: &[BendInput], fixed: Fixed, flat: &BendInput, segment: usize) {
        let folds: Vec<_> = folds.iter().map(|fold| (fold.clone(), 0)).collect();
        let steps = [
            bend_board(&[], 10, 1, &folds, fixed),
            step(11, 3, StepKind::Flatten),
        ];
        let (frame, through) = carry(flat, 0, &steps[..1]).unwrap();
        assert_eq!(through, segments(&[(10, segment)]));
        let StepKind::Bend(bend) = &steps[0].kind else {
            unreachable!()
        };
        near_frame(&frame, &bend.transforms[segment].apply_frame(&flat.frame));
        let bent = BendInput {
            frame,
            ..flat.clone()
        };
        let (back, through) = carry(&bent, 2, &steps).unwrap();
        assert_eq!(through, segments(&[(10, segment)]));
        near_frame(&back, &flat.frame);
    }

    #[test]
    fn a_frame_comes_back_from_every_segment() {
        let folds = [v_fold(1, top(), 100.0), v_fold(2, top(), 300.0)];
        let (right, slant) = slanted(top(), -1.0);
        for fixed in [Fixed::FromEnd, Fixed::OtherEnd] {
            for (segment, at) in [50.0, 200.0, 350.0].into_iter().enumerate() {
                for flat in [
                    v_fold(3, top(), at),
                    v_fold(3, bottom(), at),
                    bend(3, right, &[at * FRAC_PI_6.cos()], slant, FRAC_PI_2),
                ] {
                    comes_back(&folds, fixed, &flat, segment);
                }
            }
        }
    }

    #[test]
    fn two_legs_that_touch_are_told_apart() {
        // Folds 32.005 apart, their kerfs 32 wide: (132.005 + u, 2 + w) goes
        // to (100 - u, 34.005 - w), so that the last leg's top is only 0.005
        // above the first one's, z = 18.
        let folds = [v_fold(1, top(), 100.0), v_fold(2, top(), 132.005)];
        let row = row_of(&folds, None).unwrap();
        near(
            segment_transforms(&row, Fixed::FromEnd)[2].apply_point([200.0, 50.0, 18.0]),
            [32.005, 50.0, 18.005],
        );
        for (segment, at) in [(0, 32.0), (2, 200.0)] {
            comes_back(&folds, Fixed::FromEnd, &v_fold(3, top(), at), segment);
        }
    }

    #[test]
    fn the_ends_of_a_closed_ring_are_told_apart() {
        // Four folds at 60, 160, 300 and 400, pivots (60, 2), (60, 102),
        // (-80, 102) and (-80, 2): the last leg goes on from x = -80 in line
        // with the first, up to its start at x = 0.
        let ring = BendInput {
            board_length: 500.0,
            ..bend(1, top(), &[60.0, 160.0, 300.0, 400.0], 0.0, TAU)
        };
        for fixed in [Fixed::FromEnd, Fixed::OtherEnd] {
            for (segment, at) in [(0, 30.0), (4, 440.0)] {
                comes_back(
                    std::slice::from_ref(&ring),
                    fixed,
                    &v_fold(3, top(), at),
                    segment,
                );
            }
        }
    }

    #[test]
    fn slanted_rows_of_both_hands_cut_the_board_into_cells() {
        // Hinges slanted 30° one way at 100 on the centre line and the other
        // way at 300; square kerfs before, between and after them (each
        // hinge reaches 28.9 along the board to either side).
        let at = |x: f64| x * FRAC_PI_6.cos();
        let (right, r) = slanted(top(), -1.0);
        let (left, l) = slanted(top(), 1.0);
        let first = bend(1, right, &[at(100.0)], r, FRAC_PI_2);
        let second = bend(2, left, &[at(300.0)], l, FRAC_PI_2);
        let first = bend_board(&[], 11, 1, &[(first, 0)], Fixed::FromEnd);
        let second = bend_board(
            std::slice::from_ref(&first),
            12,
            2,
            &[(second, 0)],
            Fixed::FromEnd,
        );
        let steps = [first, second, step(20, 4, StepKind::Flatten)];
        for (x, cell) in [(40.0, [0, 0]), (200.0, [1, 0]), (360.0, [1, 1])] {
            let flat = v_fold(3, top(), x);
            let (frame, through) = carry(&flat, 0, &steps[..2]).unwrap();
            let lies_in = segments(&[(11, cell[0]), (12, cell[1])]);
            assert_eq!(through, lies_in, "{x}");
            let (back, through) = carry(&v_fold(3, frame, x), 3, &steps).unwrap();
            assert_eq!(through, lies_in, "{x}");
            near_frame(&back, &top());
        }
    }

    #[test]
    fn kerfs_across_a_bend_are_refused_by_its_name() {
        let [first, second] = chained_u();
        let steps = [first, second, step(20, 4, StepKind::Flatten)];
        let refusal = |bend: &BendInput, since| carry(bend, since, &steps).unwrap_err();
        // Cut flat, across the hinge at 300; slanted ones, whose ends reach
        // 161.1 and 218.9, do not reach one.
        let across = bend(3, top(), &[290.0, 310.0], 0.0, FRAC_PI_2);
        assert_eq!(
            refusal(&across, 0),
            "KerfCuts3's kerfs cross a bend BendBoard12 already made"
        );
        let (right, slant) = slanted(top(), -1.0);
        let slanted_at = |x: f64| bend(3, right, &[x * FRAC_PI_6.cos()], slant, FRAC_PI_2);
        assert!(carry(&slanted_at(190.0), 0, &steps).is_ok());
        assert_eq!(
            refusal(&slanted_at(90.0), 0),
            "KerfCuts3's kerfs cross a bend BendBoard11 already made"
        );
        // Cut on the bent board: along the first leg to 10 past its hinge at
        // 100, where the board turns up.
        let across = bend(3, top(), &[90.0, 110.0], 0.0, FRAC_PI_2);
        assert_eq!(
            refusal(&across, 3),
            "KerfCuts3's kerfs cross a bend BendBoard11 made"
        );
    }

    #[test]
    fn kerfs_in_wood_added_on_the_bent_board_only_move_with_it() {
        // In a block 10 high on the first leg: the flat board does not have
        // that face.
        let by = motion();
        let block = SketchFrame {
            origin: [0.0, 50.0, 28.0],
            ..top()
        };
        let steps = [
            u_bend(),
            step(11, 3, StepKind::Move(by)),
            step(12, 4, StepKind::Flatten),
        ];
        let (frame, through) = carry(&v_fold(3, block, 50.0), 2, &steps[..2]).unwrap();
        near_frame(&frame, &by.apply_frame(&block));
        assert!(through.is_empty());
        // Bent again it is there again, on the bent board moved since.
        let again = [&steps[..], &[step(13, 5, StepKind::BendAgain)]].concat();
        let (frame, _) = carry(&v_fold(3, block, 50.0), 2, &again).unwrap();
        near_frame(&frame, &by.apply_frame(&block));
        // The flat board does not have it.
        assert_eq!(
            carry(&v_fold(3, block, 50.0), 2, &steps).unwrap_err(),
            "KerfCuts3's kerfs are not found on the board as it was before BendBoard1 bent it"
        );
        // Nor is anything followed through a Bend Board that bends it.
        let u = u_bend();
        let fold = (v_fold(2, block, 50.0), 1);
        let second = bend_board(std::slice::from_ref(&u), 12, 2, &[fold], Fixed::FromEnd);
        let steps = [u, second];
        assert_eq!(
            carry(&v_fold(3, top(), 200.0), 0, &steps).unwrap_err(),
            "KerfCuts3's kerfs cannot be followed through BendBoard12: the leg it bends is not found on the flat board"
        );
    }

    #[test]
    fn a_leg_above_another_goes_by_its_own_bends() {
        // All cut flat: a U, then its first leg bent at 50. The kerfs at 360
        // are at x = 40 on the U, but past the hinge at 50 on the board.
        let u = u_transforms();
        let from_far_end = SketchFrame {
            origin: [400.0, 50.0, 18.0],
            x_axis: [-1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        };
        // The last leg after a row that runs from the From end, and the same
        // hinge of a row that runs from the other end.
        for (first_leg, at, past, fixed) in [
            (top(), 50.0, 1, Fixed::FromEnd),
            (from_far_end, 350.0, 0, Fixed::OtherEnd),
        ] {
            let fold = v_fold(2, first_leg, at);
            let moved =
                segment_transforms(&row_of(std::slice::from_ref(&fold), None).unwrap(), fixed);
            let first = u_bend();
            let second = bend_board(std::slice::from_ref(&first), 12, 2, &[(fold, 0)], fixed);
            let steps = [first, second];
            let expected = moved[past].after(&u[2]).apply_frame(&top());
            let (frame, through) = carry(&v_fold(3, top(), 360.0), 0, &steps).unwrap();
            near_frame(&frame, &expected);
            assert_eq!(through, segments(&[(10, 2), (12, past)]));
            // The pivot (40, 202) of the U goes to (-150, -8).
            near(
                row_of(&[v_fold(3, frame, 360.0)], None).unwrap().hinges[0].pivot,
                [-150.0, 50.0, -8.0],
            );
        }
    }

    #[test]
    fn the_last_switch_tells_the_shape() {
        let steps = [
            step(9, 0, StepKind::Move(motion())),
            u_bend(),
            step(11, 2, StepKind::Flatten),
            step(12, 3, StepKind::Move(motion())),
            step(13, 4, StepKind::BendAgain),
        ];
        let expected = [
            (None, None),
            (None, None),
            (Some(BoardShape::Bent), None),
            (Some(BoardShape::Flat), Some(FeatureUid(11))),
            (Some(BoardShape::Flat), Some(FeatureUid(11))),
            (Some(BoardShape::Bent), Some(FeatureUid(13))),
        ];
        for (count, (shape, last_switch)) in expected.into_iter().enumerate() {
            let now = board_now(&steps[..count]);
            assert_eq!((now.shape, now.last_switch), (shape, last_switch));
            let refusal = now.check_not_flattened("Body1", |uid| format!("Flatten({uid})"));
            assert_eq!(
                refusal,
                match shape {
                    Some(BoardShape::Flat) =>
                        Err("Body1 is flattened by Flatten(F11): bend it again first".to_owned()),
                    _ => Ok(()),
                }
            );
        }
    }

    #[test]
    fn a_flattened_board_has_its_bends_still_listed() {
        let bent = board_now(&[u_bend()]);
        let flat = board_now(&[u_bend(), step(11, 2, StepKind::Flatten)]);
        assert_eq!(flat.shape, Some(BoardShape::Flat));
        assert_eq!(flat.bends.len(), 1);
        assert_eq!(flat.bends, bent.bends);
    }

    /// A document for boards of 1000 x 100 x 20, their top at z = 20.
    fn document() -> Document<MockKernel> {
        let kernel = MockKernel::default();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.split_keys.set(true);
        let corners = [
            [0.0, 0.0, 20.0],
            [1000.0, 0.0, 20.0],
            [1000.0, 100.0, 20.0],
            [0.0, 100.0, 20.0],
        ];
        *kernel.curves.borrow_mut() = (0..4)
            .map(|i| Curve3::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect();
        Document::new(kernel)
    }

    /// Every feature of the document, with its result.
    fn results_of(
        doc: &Document<MockKernel>,
    ) -> (Vec<Arc<FeatureEntry>>, Vec<FeatureResult<MockShape>>) {
        let features: Vec<Arc<FeatureEntry>> = doc.features().cloned().map(Arc::new).collect();
        let results: Vec<_> = features
            .iter()
            .map(|entry| {
                let result = doc.feature_result(entry.uid).unwrap();
                FeatureResult {
                    uid: result.uid,
                    status: result.status.clone(),
                    output: result.output.clone(),
                    applied_warnings: None,
                }
            })
            .collect();
        (features, results)
    }

    /// The steps of `body`, and the results read for them.
    fn steps_of(doc: &Document<MockKernel>, body: &str) -> (Vec<BoardStep>, Vec<FeatureUid>) {
        let (features, results) = results_of(doc);
        let mut read = Vec::new();
        let steps = board_steps(
            &results,
            |uid| features.iter().find(|entry| entry.uid == uid),
            body.parse().unwrap(),
            |result| read.push(result.uid),
        );
        (steps, read)
    }

    /// A box as `document()` has them, and a Kerf Cuts of it.
    fn long_box() -> serde_json::Value {
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
               "corner": [0, 0], "length": 1000, "width": 100, "height": 20,
               "operation": "new_body"})
    }

    fn kerfs_at(distance: f64, angle: &str) -> serde_json::Value {
        json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
               "from_face": "F1:side3", "distance": distance, "radius": 300,
               "angle": angle, "kerf_width": 2, "min_thickness": 3})
    }

    /// What a Kerf Cuts reads goes into the version of the board it gives, and
    /// a toolpath is up to date for one version. On a board that no Bend Board
    /// bent it reads its values, the board and the join tolerance, each once,
    /// whatever moved the board before: as it did before boards could be bent.
    #[test]
    fn a_kerf_cuts_reads_the_moves_of_a_bent_board_only() {
        let mut doc = document();
        let mut add = |value: serde_json::Value| {
            let uid = doc.add_feature(&def(value), None).unwrap().uid;
            assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
            uid
        };
        add(long_box());
        let first = add(kerfs_at(100.0, "90 deg"));
        let moved = add(json!({"type": "move", "bodies": ["F1.b0"],
            "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 0}}));
        let second = add(kerfs_at(700.0, "30 deg"));
        let bend = add(json!({"type": "bend_board", "bends": [{"kerf_cuts": first, "amount": 0}]}));
        // (It fails: the mock kernel measures no thickness of a bent board.)
        let third = kerfs_at(900.0, "10 deg");
        let third = doc.add_feature(&def(third), None).unwrap().uid;
        // The reads that are no values.
        let reads = |uid: FeatureUid| -> Vec<Read> {
            let output = doc.feature_result(uid).unwrap().output.as_ref().unwrap();
            let mut reads = output.reads.iter();
            let values = reads
                .by_ref()
                .take_while(|read| matches!(read, Read::Param(..)))
                .count();
            assert_eq!(values, 5, "{uid}");
            output.reads[values..].to_vec()
        };
        let board: BodyUid = "F1.b0".parse().unwrap();
        for uid in [first, second] {
            assert!(
                matches!(&reads(uid)[..],
                    [Read::Body(body, Some(_)), Read::JoinTolerance(_, None)] if *body == board),
                "{uid}: {:?}",
                reads(uid)
            );
        }
        // On a bent one the Bend Board and the Move, for the board's steps.
        let read = reads(third);
        for step in [moved, bend] {
            assert!(
                read.iter()
                    .any(|read| matches!(read, Read::Output(uid, Some(_)) if *uid == step)),
                "{step}: {read:?}"
            );
        }
    }

    #[test]
    fn the_steps_of_a_board_and_its_copy() {
        let mut doc = document();
        let mut add = |value: serde_json::Value| {
            let uid = doc.add_feature(&def(value), None).unwrap().uid;
            assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
            uid
        };
        let board = json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                           "corner": [0, 0], "length": 1000, "width": 100, "height": 20,
                           "operation": "new_body"});
        let by = |bodies: &[&str], x: f64, copy: bool| {
            json!({"type": "move", "bodies": bodies, "copy": copy,
                   "transform": {"type": "translate_xyz", "x": x, "y": 0, "z": 0}})
        };
        add(board.clone());
        add(board);
        let kerfs = add(
            json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                               "from_face": "F1:side3", "distance": 100, "radius": 300,
                               "angle": "90 deg", "kerf_width": 2, "min_thickness": 3}),
        );
        // Of another body, of both, and one that is suppressed.
        let other = add(by(&["F2.b0"], 1.0, false));
        let both = add(by(&["F2.b0", "F1.b0"], 2.0, false));
        let bend =
            add(json!({"type": "bend_board", "bends": [{"kerf_cuts": kerfs, "amount": 50}]}));
        let copy = add(by(&["F2.b0", "F1.b0"], 3.0, true));
        let after = add(by(&["F1.b0"], 4.0, false));
        let copied = format!("{copy}.b1");
        let own = add(by(&[&copied], 5.0, false));
        let scaled = add(json!({"type": "scale", "bodies": [copied],
            "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}));
        doc.set_suppressed(after, true).unwrap();

        let list = |steps: &[BoardStep]| -> Vec<(FeatureUid, usize, Option<f64>)> {
            steps
                .iter()
                .map(|step| {
                    let x = match &step.kind {
                        StepKind::Move(by) => Some(by.translation[0]),
                        StepKind::Bend(_) => None,
                        other => panic!("{other:?}"),
                    };
                    (step.uid, step.at, x)
                })
                .collect()
        };
        // The board: neither the other body's Move, nor the copy of itself,
        // nor the suppressed Move, which is read all the same.
        let (steps, mut read) = steps_of(&doc, "F1.b0");
        assert_eq!(list(&steps), [(both, 4, Some(2.0)), (bend, 5, None)]);
        assert_eq!(steps[1].name, "BendBoard1");
        read.sort();
        assert_eq!(read, [both, bend, after]);
        assert_eq!(board_now(&steps).shape, Some(BoardShape::Bent));
        // The copy: the board's before the copy, the copy, then its own (a
        // scale is no rigid move).
        let (steps, mut read) = steps_of(&doc, &copied);
        assert_eq!(
            list(&steps),
            [
                (both, 4, Some(2.0)),
                (bend, 5, None),
                (copy, 6, Some(3.0)),
                (own, 8, Some(5.0)),
            ]
        );
        read.sort();
        assert_eq!(read, [both, bend, copy, own, scaled]);
        // The other body, never bent.
        let (steps, _) = steps_of(&doc, "F2.b0");
        assert_eq!(list(&steps), [(other, 3, Some(1.0)), (both, 4, Some(2.0))]);
        assert_eq!(board_now(&steps).shape, None);
    }

    #[test]
    fn a_flatten_board_is_a_step_and_what_changed_the_board_is_not() {
        let mut doc = document();
        let mut add = |value: serde_json::Value| {
            let uid = doc.add_feature(&def(value), None).unwrap().uid;
            assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
            uid
        };
        let cut = |body: &str, size: f64, operation: &str| {
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                   "corner": [0, 0], "length": size, "width": 100, "height": 20,
                   "operation": operation, "participants": [body]})
        };
        let mut board = cut("", 1000.0, "new_body");
        board.as_object_mut().unwrap().remove("participants");
        let board = add(board);
        let kerfs = add(
            json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                               "from_face": "F1:side3", "distance": 100, "radius": 300,
                               "angle": "90 deg", "kerf_width": 2, "min_thickness": 3}),
        );
        let bend =
            add(json!({"type": "bend_board", "bends": [{"kerf_cuts": kerfs, "amount": 50}]}));
        let copy = add(json!({"type": "move", "bodies": ["F1.b0"], "copy": true,
            "transform": {"type": "translate_xyz", "x": 5, "y": 0, "z": 0}}));
        let copied = format!("{copy}.b0");
        let flatten = add(json!({"type": "flatten_board", "body": copied}));
        // Cuts of the board, which the copy does not have, and of the copy;
        // the copy scaled.
        let of_board = add(cut("F1.b0", 10.0, "cut"));
        let of_copy = add(cut(&copied, 10.0, "cut"));
        let scaled = add(json!({"type": "scale", "bodies": [copied],
            "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}));

        let changes = |body: &str| -> Vec<(FeatureUid, bool)> {
            let (steps, _) = steps_of(&doc, body);
            let (features, results) = results_of(&doc);
            let changes = board_changes(
                &results,
                |uid| features.iter().find(|entry| entry.uid == uid),
                body.parse().unwrap(),
                &steps,
            );
            changes
                .iter()
                .map(|change| (change.uid, change.whole))
                .collect()
        };
        assert_eq!(
            changes("F1.b0"),
            [(board, false), (kerfs, false), (of_board, false)]
        );
        assert_eq!(
            changes(&copied),
            [
                (board, false),
                (kerfs, false),
                (of_copy, false),
                (scaled, true),
            ]
        );
        let (steps, read) = steps_of(&doc, &copied);
        let uids: Vec<FeatureUid> = steps.iter().map(|step| step.uid).collect();
        assert_eq!(uids, [bend, copy, flatten]);
        assert_eq!(steps[2].kind, StepKind::Flatten);
        assert!(read.contains(&flatten));
        let now = board_now(&steps);
        assert_eq!(now.shape, Some(BoardShape::Flat));
        assert_eq!(now.last_switch, Some(flatten));
        // The board itself is bent.
        let (steps, _) = steps_of(&doc, "F1.b0");
        assert_eq!(board_now(&steps).shape, Some(BoardShape::Bent));
    }

    #[test]
    fn a_bend_again_is_a_step_of_its_board() {
        let mut doc = document();
        let mut add = |value: serde_json::Value| {
            let uid = doc.add_feature(&def(value), None).unwrap().uid;
            assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
            uid
        };
        add(
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                   "corner": [0, 0], "length": 1000, "width": 100, "height": 20,
                   "operation": "new_body"}),
        );
        let kerfs = add(
            json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                   "from_face": "F1:side3", "distance": 100, "radius": 300,
                   "angle": "90 deg", "kerf_width": 2, "min_thickness": 3}),
        );
        let bend =
            add(json!({"type": "bend_board", "bends": [{"kerf_cuts": kerfs, "amount": 50}]}));
        let flatten = add(json!({"type": "flatten_board", "body": "F1.b0"}));
        let again = add(json!({"type": "bend_again", "body": "F1.b0", "flatten": flatten}));
        let (steps, _) = steps_of(&doc, "F1.b0");
        let uids: Vec<FeatureUid> = steps.iter().map(|step| step.uid).collect();
        assert_eq!(uids, [bend, flatten, again]);
        assert_eq!(steps[2].kind, StepKind::BendAgain);
        let now = board_now(&steps);
        assert_eq!(now.shape, Some(BoardShape::Bent));
        assert_eq!(now.last_switch, Some(again));
        // One that has no result is none, but it is read.
        doc.set_suppressed(again, true).unwrap();
        let (steps, read) = steps_of(&doc, "F1.b0");
        assert_eq!(board_now(&steps).last_switch, Some(flatten));
        assert!(read.contains(&again));
    }

    #[test]
    fn a_ring_closed_by_two_bend_boards_keeps_its_ends_apart() {
        // The ring's first hinge bent last.
        let long = |bend: BendInput| BendInput {
            board_length: 500.0,
            ..bend
        };
        let three = long(bend(1, top(), &[160.0, 300.0, 400.0], 0.0, 1.5 * PI));
        let first = bend_board(&[], 11, 1, &[(three, 0)], Fixed::FromEnd);
        let last = (long(v_fold(2, top(), 60.0)), 0);
        let second = bend_board(std::slice::from_ref(&first), 12, 2, &[last], Fixed::FromEnd);
        let steps = [first, second, step(20, 4, StepKind::Flatten)];
        for (at, cell) in [(30.0, [0, 0]), (440.0, [3, 1])] {
            let (bent, _) = carry(&v_fold(3, top(), at), 0, &steps[..2]).unwrap();
            let (back, through) = carry(&v_fold(3, bent, at), 3, &steps).unwrap();
            assert_eq!(through, segments(&[(11, cell[0]), (12, cell[1])]), "{at}");
            near_frame(&back, &top());
        }
    }

    #[test]
    fn a_helixs_lead_out_is_not_its_lead_in() {
        // Hinges slanted 30° turn the board once round: past them it goes on
        // in the plane of its first leg, beside it.
        let (right, slant) = slanted(top(), -1.0);
        let turn = BendInput {
            board_length: 1000.0,
            ..bend(1, right, &[60.0, 160.0, 300.0, 400.0], slant, TAU)
        };
        for fixed in [Fixed::FromEnd, Fixed::OtherEnd] {
            for (segment, at) in [(0, 40.0), (4, 500.0)] {
                let flat = bend(3, right, &[at], slant, FRAC_PI_2);
                comes_back(std::slice::from_ref(&turn), fixed, &flat, segment);
            }
        }
    }

    #[test]
    fn a_thicker_end_is_followed_from_where_it_was_flat() {
        // From x = 300 on the board is 28 thick: the second Bend Board bends
        // it there, cut flat on the higher top 100 from the far end, whose
        // side of the hinge turns. The kerf at 200 stays on the first leg.
        let high = SketchFrame {
            origin: [500.0, 50.0, 28.0],
            x_axis: [-1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, -1.0],
        };
        let by = motion();
        let first = bend_board(&[], 11, 1, &[(v_fold(1, top(), 100.0), 0)], Fixed::FromEnd);
        let second = bend_board(
            std::slice::from_ref(&first),
            12,
            2,
            &[(v_fold(2, high, 100.0), 0)],
            Fixed::OtherEnd,
        );
        let steps = [
            first,
            second,
            step(13, 3, StepKind::Move(by)),
            step(14, 4, StepKind::Flatten),
        ];
        let leg = u_transforms()[1].apply_frame(&top());
        let lies_in = segments(&[(11, 1), (12, 1)]);
        let (frame, through) = carry(&v_fold(3, top(), 200.0), 0, &steps[..2]).unwrap();
        near_frame(&frame, &leg);
        assert_eq!(through, lies_in);
        let (frame, _) = carry(&v_fold(3, top(), 200.0), 0, &steps[..3]).unwrap();
        near_frame(&frame, &by.apply_frame(&leg));
        // The same kerf cut on the bent board.
        let (frame, through) = carry(&v_fold(3, leg, 200.0), 2, &steps).unwrap();
        near_frame(&frame, &by.apply_frame(&top()));
        assert_eq!(through, lies_in);
    }

    #[test]
    fn a_trays_flaps_fold_in_two_directions() {
        // A square 600 with its corners notched, its flaps folded up in turn
        // around the panel, which stays; each cut on the board as it is then
        // (the panel's top ends at the kerfs before).
        let side = |origin: [f64; 3], x_axis: [f64; 3], at: f64, width: f64| BendInput {
            board_width: width,
            board_length: 600.0,
            sides: [-300.0, 300.0],
            ..v_fold(
                1,
                SketchFrame {
                    origin,
                    x_axis,
                    y_axis: [0.0, 0.0, -1.0],
                },
                at,
            )
        };
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let flaps = [
            side([0.0, 300.0, 18.0], x, 120.0, 600.0),
            side([368.0, 0.0, 18.0], y, 120.0, 464.0),
            side([600.0, 368.0, 18.0], x.map(|c| -c), 80.0, 464.0),
        ];
        let mut steps = Vec::new();
        for (i, flap) in flaps.into_iter().enumerate() {
            let uid = 11 + i as u64;
            steps.push(bend_board(
                &steps,
                uid,
                i + 1,
                &[(flap, i)],
                Fixed::OtherEnd,
            ));
        }
        // The fourth flap, and a fold across the second one, which stands up
        // now: (y, z) = (120 - u, 2 + w) went to (120 + w, 2 + u).
        let fourth = side([320.0, 600.0, 18.0], y.map(|c| -c), 80.0, 368.0);
        let lip_flat = side([320.0, 0.0, 18.0], y, 50.0, 360.0);
        let up = SketchFrame {
            origin: [320.0, 136.0, 122.0],
            x_axis: [0.0, 0.0, -1.0],
            y_axis: [0.0, -1.0, 0.0],
        };
        let lip = BendInput {
            frame: up,
            ..lip_flat.clone()
        };
        for (bent_first, other, segment) in [(&fourth, &lip, 1), (&lip, &fourth, 1)] {
            let mut steps = steps.clone();
            let step_four = bend_board(&steps, 14, 5, &[(bent_first.clone(), 4)], Fixed::OtherEnd);
            steps.push(step_four);
            let (frame, through) = carry(other, 4, &steps).unwrap();
            near_frame(&frame, &other.frame);
            assert_eq!(through, segments(&[(14, segment)]));
            // Flat again, each kerf is on its flap.
            steps.push(step(20, 6, StepKind::Flatten));
            let (frame, _) = carry(&lip, 4, &steps).unwrap();
            near_frame(&frame, &lip_flat.frame);
            let (frame, _) = carry(&fourth, 4, &steps).unwrap();
            near_frame(&frame, &fourth.frame);
        }
    }

    #[test]
    fn a_trays_kerfs_cut_flat_bend_in_any_order() {
        // A square 600 with its corners notched, 140 on the sides x = 0 and
        // y = 0 and 100 on the other two, all four folds cut in the whole
        // top: each kerf has wood from notch to notch, 360 long, along it
        // from the middle of its side.
        let folds = [
            ([0.0, 300.0], [1.0, 0.0], 120.0, [-160.0, 200.0]),
            ([300.0, 0.0], [0.0, 1.0], 120.0, [-200.0, 160.0]),
            ([600.0, 300.0], [-1.0, 0.0], 80.0, [-200.0, 160.0]),
            ([300.0, 600.0], [0.0, -1.0], 80.0, [-160.0, 200.0]),
        ];
        let flaps: Vec<BendInput> = folds
            .iter()
            .zip(1..)
            .map(|((origin, x_axis, at, wood), uid)| BendInput {
                board_width: 600.0,
                board_length: 600.0,
                sides: [-300.0, 300.0],
                wood: vec![vec![*wood]],
                ..v_fold(
                    uid,
                    SketchFrame {
                        origin: [origin[0], origin[1], 18.0],
                        x_axis: [x_axis[0], x_axis[1], 0.0],
                        y_axis: [0.0, 0.0, -1.0],
                    },
                    *at,
                )
            })
            .collect();
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2]] {
            let mut steps = Vec::new();
            for (at, flap) in (5..).zip(order) {
                // The panel stays, and each kerf with it, on its far side.
                let (frame, through) = carry(&flaps[flap], flap, &steps).unwrap();
                near_frame(&frame, &flaps[flap].frame);
                let before = &order[..at - 5];
                assert_eq!(through.len(), before.len());
                assert!(through.values().all(|segment| *segment == 1));
                let uid = 11 + flap as u64;
                let bends = [(flaps[flap].clone(), flap)];
                steps.push(bend_board(&steps, uid, at, &bends, Fixed::OtherEnd));
            }
        }
        // Where the wood is not known the kerfs run on over the notches, and
        // where it goes on past the fold beside them they do cross it.
        for wood in [Vec::new(), vec![vec![[-200.0, 200.0]]]] {
            let first = BendInput {
                wood,
                ..flaps[0].clone()
            };
            let bends = [(flaps[1].clone(), 1)];
            let steps = [bend_board(&[], 12, 5, &bends, Fixed::OtherEnd)];
            assert_eq!(
                carry(&first, 0, &steps).unwrap_err(),
                "KerfCuts1's kerfs cross a bend BendBoard12 already made"
            );
        }
        // Wood that ends right at that fold does not cross it.
        let flush = BendInput {
            wood: vec![vec![[-180.0, 200.0]]],
            ..flaps[0].clone()
        };
        let bends = [(flaps[1].clone(), 1)];
        let steps = [bend_board(&[], 12, 5, &bends, Fixed::OtherEnd)];
        assert!(carry(&flush, 0, &steps).is_ok());
    }

    #[test]
    fn a_length_measured_on_a_piece_of_the_face_does_not_move_a_leg() {
        // As the ring and the touching legs above, the first bend cut on a
        // face that an earlier kerf had split.
        let short = |bend: BendInput, length: f64| BendInput {
            board_length: length,
            ..bend
        };
        let ring = bend(1, top(), &[60.0, 160.0, 300.0, 400.0], 0.0, TAU);
        for (segment, at) in [(0, 30.0), (4, 440.0)] {
            let flat = v_fold(3, top(), at);
            comes_back(
                &[short(ring.clone(), 250.0)],
                Fixed::FromEnd,
                &flat,
                segment,
            );
        }
        let folds = [
            short(v_fold(1, top(), 100.0), 150.0),
            v_fold(2, top(), 132.005),
        ];
        for (segment, at) in [(0, 32.0), (2, 200.0)] {
            comes_back(&folds, Fixed::FromEnd, &v_fold(3, top(), at), segment);
        }
    }

    #[test]
    fn a_flap_past_another_ones_hinge_line_does_not_turn_with_it() {
        // A flap at x = 0, folded at 60 along the whole side, reaches past
        // the line y = 200 that the flap at y = 0 folds at, a notch between
        // them. Across the first flap's end a lip folds at y = 100.
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let side = |uid: u64, origin: [f64; 3], x_axis: [f64; 3], at: f64, width: f64| BendInput {
            board_width: width,
            board_length: 600.0,
            sides: [-300.0, 300.0],
            ..v_fold(
                uid,
                SketchFrame {
                    origin,
                    x_axis,
                    y_axis: [0.0, 0.0, -1.0],
                },
                at,
            )
        };
        let flap = side(1, [0.0, 300.0, 18.0], x, 60.0, 600.0);
        let lip = side(2, [20.0, 0.0, 18.0], y, 100.0, 40.0);
        let other = side(3, [380.0, 0.0, 18.0], y, 200.0, 440.0);
        let first = bend_board(&[], 11, 1, &[(flap, 0)], Fixed::OtherEnd);
        let StepKind::Bend(folded) = &first.kind else {
            unreachable!()
        };
        let up = folded.transforms[0];
        // The other flap bent: the lip's kerf only went with its own flap.
        let two = [
            first.clone(),
            bend_board(
                std::slice::from_ref(&first),
                12,
                2,
                &[(other.clone(), 0)],
                Fixed::OtherEnd,
            ),
        ];
        let (frame, through) = carry(&lip, 0, &two).unwrap();
        near_frame(&frame, &up.apply_frame(&lip.frame));
        assert_eq!(through, segments(&[(11, 0), (12, 1)]));
        // The lip bent before the other flap, or after it: a kerf at 40 on
        // the lip goes with the lip and its flap.
        let kerf = side(4, [20.0, 0.0, 18.0], y, 40.0, 40.0);
        for lip_first in [true, false] {
            let mut steps = vec![first.clone()];
            let order = if lip_first {
                [(12, &lip), (13, &other)]
            } else {
                [(13, &other), (12, &lip)]
            };
            for (i, (uid, bend)) in order.into_iter().enumerate() {
                let next = bend_board(&steps, uid, i + 2, &[(bend.clone(), 0)], Fixed::OtherEnd);
                steps.push(next);
            }
            let folded = steps
                .iter()
                .find(|step| step.uid == FeatureUid(12))
                .unwrap();
            let StepKind::Bend(folded) = &folded.kind else {
                unreachable!()
            };
            let expected = folded.transforms[0].after(&up).apply_frame(&kerf.frame);
            let (frame, through) = carry(&kerf, 0, &steps).unwrap();
            near_frame(&frame, &expected);
            assert_eq!(through, segments(&[(11, 0), (12, 0), (13, 1)]));
            // Cut there, it comes back to the flat board.
            steps.push(step(20, 6, StepKind::Flatten));
            let bent = BendInput {
                frame,
                ..kerf.clone()
            };
            let (back, _) = carry(&bent, 5, &steps).unwrap();
            near_frame(&back, &kerf.frame);
        }
    }

    #[test]
    fn a_kerf_lies_on_no_leg_at_right_angles_to_its_face() {
        // A flap at x = 0 folded up at 60, its row measured from the far
        // end, and one at y = 0 folded up at 115, whose top is then in the
        // plane y = 131. A kerf across the first flap's arm at y = 131 is a
        // line in that plane too.
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let side = |uid: u64, origin: [f64; 3], x_axis: [f64; 3], at: f64, width: f64| BendInput {
            board_width: width,
            board_length: 600.0,
            sides: [-300.0, 300.0],
            ..v_fold(
                uid,
                SketchFrame {
                    origin,
                    x_axis,
                    y_axis: [0.0, 0.0, -1.0],
                },
                at,
            )
        };
        let first = side(1, [600.0, 300.0, 18.0], x.map(|c| -c), 540.0, 600.0);
        let second = side(2, [380.0, 0.0, 18.0], y, 115.0, 440.0);
        let first = bend_board(&[], 11, 1, &[(first, 0)], Fixed::FromEnd);
        let StepKind::Bend(folded) = &first.kind else {
            unreachable!()
        };
        let up = folded.transforms[1];
        let second = bend_board(
            std::slice::from_ref(&first),
            12,
            2,
            &[(second, 0)],
            Fixed::OtherEnd,
        );
        let steps = [first, second, step(20, 4, StepKind::Flatten)];
        let flat = side(3, [20.0, 0.0, 18.0], y, 131.0, 40.0);
        let bent = BendInput {
            frame: up.apply_frame(&flat.frame),
            ..flat.clone()
        };
        let (back, through) = carry(&bent, 3, &steps).unwrap();
        near_frame(&back, &flat.frame);
        assert_eq!(through, segments(&[(11, 1), (12, 1)]));
    }
}
