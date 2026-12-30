// SPDX-License-Identifier: MIT
//! What later features made of a wall with a thread (mitcad#7249): where the
//! Moves, Aligns, Scales and body transfers after the thread put it, and how
//! much wider and longer the Scales made it, through the joins that took it
//! to another body and the copies made of it. The `threads` query, CAM, the
//! callouts, the mounts and the bolts of a simulation read a thread's size
//! by it. A wall that is on a body in pieces, as a hole through two bodies
//! that were joined, has a way of its own for each ([`BodyHistory::ways`],
//! mitcad#7251).
//!
//! The wall of a hole cut into a sheet has two names, the cut's own and the
//! one a later sheet feature gives it (`features/cut_walls.rs`). Walls are
//! compared here by the cut's own, as the sheets' records tell it, those of a
//! sheet that a join used up too (mitcad#7782). A sheet and its copy have
//! walls of one name; where a join made one sheet of the two, the sheet's
//! records tell which wall was whose ([`BodyHistory::brought_to`],
//! mitcad#7790). On a copy a wall is known by the copy's name too, which the
//! names on that body tell ([`BodyHistory::own_on`], mitcad#7797).
//!
//! **The size a thread has in a body scaled after it.** A scale by at most
//! [`SIZE_KEPT`] either way leaves the thread the size it was given: a body
//! made larger for a material that shrinks or a printer that prints small is
//! still to have the M6 it was designed with. Any other gives it what a
//! scaled copy has, the size of its series at or below its major diameter
//! times the scale ([`crate::features::hole::scaled_thread_size`]): an M6 in
//! a body scaled by 1.5 is an M9. All scales since the thread count
//! together, and only the way across it does; its length goes by the way
//! along it. A wall that a scale left not round has no thread of any size.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use mitcad_vec3::unit;

use crate::copied_faces::copied_objects;
use crate::datum::Vec3;
use crate::document::{CopiedHole, wall_under_thread};
use crate::features::combine::{CombineOperation, face_names};
use crate::features::cut_walls::{CutWalls, OwnNames, record};
use crate::features::hole::HolePlacement;
use crate::features::pattern_steps::CopySteps;
use crate::features::renamed::find_face_in;
use crate::features::thread::ThreadScale;
use crate::features::{FeatureDef, FeatureEntry, PatternObjects, ScaleSpec};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::Parameters;
use crate::recompute::{Change, ChangeHead, FeatureResult, Output};
use crate::sheet::{CutWall, SheetChange, SheetState};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

/// A copy by the feature that made it and its role (`inst2`).
pub(crate) type Copier = (FeatureUid, String);

/// How much smaller or larger, as a share of it, a body may be scaled and
/// its threads keep the size they were given: past what is given for the
/// shrinkage of castings and moulded plastics and for a printer's
/// compensation, and short of the next size of a coarse series.
pub(crate) const SIZE_KEPT: f64 = 0.05;

/// What the size of a thread is multiplied by, to look for in its series, in
/// a body scaled by `across` across it: 1 where that leaves it its size.
pub(crate) fn size_factor(across: f64) -> f64 {
    // (A factor's rounding is none.)
    if (across - 1.0).abs() <= SIZE_KEPT + 1e-9 {
        1.0
    } else {
        across
    }
}

/// How much wider and longer the scales of its body made a wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyStretch {
    /// Its diameter.
    pub across: f64,
    /// Its lengths along its axis.
    pub along: f64,
}

impl BodyStretch {
    /// In a body that was not scaled.
    pub const NONE: Self = Self {
        across: 1.0,
        along: 1.0,
    };

    /// What the size of a thread there is multiplied by, to look for in its
    /// series: 1 for a scale near its own size, which leaves it the size it
    /// was given.
    pub fn size_factor(&self) -> f64 {
        size_factor(self.across)
    }
}

/// A feature that moved bodies or made them of others.
#[derive(Debug)]
struct Step {
    /// Its place on the timeline.
    at: usize,
    /// The bodies it set.
    bodies: Vec<BodyUid>,
    did: Did,
}

#[derive(Debug)]
enum Did {
    /// Moved or, with `scale`, scaled them by this; None where its result
    /// holds no motion.
    Moved { by: Option<Transform>, scale: bool },
    /// Made them of these besides themselves: joined, split or copied them.
    Of(Vec<Source>),
}

/// A body that a feature made others of, and where it put it: a Combine
/// reads a tool of another component through its placement. None where its
/// result does not hold that.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Source {
    body: BodyUid,
    place: Option<Transform>,
    /// It only cut them: nothing of it is in them.
    cut: bool,
}

impl Source {
    /// One that was taken as it lies.
    fn as_it_lies(body: BodyUid) -> Self {
        Self {
            body,
            place: Some(Transform::IDENTITY),
            cut: false,
        }
    }
}

/// The features that moved, scaled, joined, split and copied bodies, in the
/// order of the timeline.
#[derive(Debug, Default)]
pub(crate) struct BodySteps {
    steps: Vec<Step>,
    /// One of them is a Scale.
    scales: bool,
    /// The place of the first that moved or scaled a body.
    first: Option<usize>,
    /// The cuts' own names of the walls of sheets, once they are asked for
    /// ([`BodyHistory::own`]).
    own: OnceLock<OwnNames>,
}

/// What became of a wall between two places on the timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Way {
    /// The body it was on at the first of the two.
    pub body: BodyUid,
    /// What it was moved and scaled by; None where one feature kept no
    /// motion.
    pub moved: Option<Transform>,
    /// A Scale was among it.
    pub scaled: bool,
}

impl Way {
    /// Of a wall on `body` that nothing became of.
    fn on(body: BodyUid) -> Self {
        Self {
            body,
            moved: Some(Transform::IDENTITY),
            scaled: false,
        }
    }

    /// With `by` before what it was moved by.
    fn after(self, by: Option<Transform>) -> Self {
        Self {
            moved: self.moved.zip(by).map(|(moved, by)| moved.after(&by)),
            ..self
        }
    }
}

impl BodySteps {
    /// Of the features of a timeline and their results, one a feature.
    pub fn of<S>(features: &[Arc<FeatureEntry>], results: &[FeatureResult<S>]) -> Self {
        let mut found = Self::default();
        for (at, (entry, result)) in features.iter().zip(results).enumerate() {
            if result.uid != entry.uid || !result.status.is_ok() {
                continue;
            }
            let Some(output) = result.output.as_deref() else {
                continue;
            };
            let mut bodies = Vec::new();
            let mut gone = Vec::new();
            for head in output.changes.heads() {
                match head {
                    ChangeHead::Set(uid, _) => bodies.push(*uid),
                    ChangeHead::Remove(uid) => gone.push(*uid),
                }
            }
            let scale = matches!(entry.def, FeatureDef::Scale(_));
            let moves = match &entry.def {
                FeatureDef::Move(moved) => !moved.copy,
                FeatureDef::Align(_) | FeatureDef::BodyTransfer(_) => true,
                _ => scale,
            };
            let did = if moves {
                found.scales |= scale;
                found.first.get_or_insert(at);
                Did::Moved {
                    by: output.moved,
                    scale,
                }
            } else {
                gone.extend(output.made_from.values());
                let mut of: Vec<Source> = Vec::new();
                match &entry.def {
                    // (Its tools may be kept, and each lies where its link
                    // puts it.)
                    FeatureDef::Combine(combine) => {
                        gone.retain(|gone| !combine.tool_bodies().any(|tool| tool == *gone));
                        let places = &output.extras.derived_places;
                        of.extend(combine.tools.iter().enumerate().map(|(i, tool)| Source {
                            body: tool.body,
                            place: match combine.link_of(tool) {
                                Some(_) => places.get(i).copied(),
                                None => Some(Transform::IDENTITY),
                            },
                            cut: combine.operation == CombineOperation::Cut,
                        }));
                    }
                    FeatureDef::Derive(derive) => gone.extend(&derive.bodies),
                    _ => {}
                }
                of.extend(gone.into_iter().map(Source::as_it_lies));
                if of.is_empty() {
                    continue;
                }
                if of
                    .iter()
                    .any(|from| from.place != Some(Transform::IDENTITY))
                {
                    found.first.get_or_insert(at);
                }
                Did::Of(of)
            };
            found.steps.push(Step { at, bodies, did });
        }
        found
    }

    /// Whether a feature scaled a body.
    pub fn scales(&self) -> bool {
        self.scales
    }

    /// The ways of a wall before `step` that took it `way` after it, at most
    /// `most`: on its own body, and on each that the step brought it from.
    /// `there` tells whether the wall is on a body before the feature at a
    /// place.
    fn back(
        step: &Step,
        way: Way,
        there: &dyn Fn(usize, BodyUid) -> bool,
        most: usize,
    ) -> Vec<Way> {
        if !step.bodies.contains(&way.body) {
            return vec![way];
        }
        match &step.did {
            Did::Moved { by, scale } => vec![Way {
                scaled: way.scaled || *scale,
                ..way.after(*by)
            }],
            Did::Of(bodies) => {
                let came = bodies.iter().map(|from| Way {
                    body: from.body,
                    ..way.after(from.place)
                });
                let mut found: Vec<Way> = std::iter::once(way)
                    .chain(came)
                    .filter(|way| there(step.at, way.body))
                    .take(most)
                    .collect();
                if found.is_empty() {
                    found.push(way);
                }
                found
            }
        }
    }

    /// What became of a wall that is on `body` at the place `before`, since
    /// the place `after`, neither feature included. `there` tells whether
    /// the wall is on a body before the feature at a place: a join may have
    /// brought it from another. Of a wall it brought from several, the way
    /// of one.
    fn since(
        &self,
        (after, before): (usize, usize),
        body: BodyUid,
        there: &dyn Fn(usize, BodyUid) -> bool,
    ) -> Way {
        let mut since = Way::on(body);
        let Some(first) = self.first else {
            return since;
        };
        for step in self.steps.iter().rev().filter(|step| step.at < before) {
            // (Which body it was on matters only to what moved it before.)
            if step.at <= after || step.at < first {
                break;
            }
            since = Self::back(step, since, there, 1)[0];
        }
        since
    }

    /// Every way that a wall came `way` at the place `before`, since the
    /// place `after`, neither feature included: one for each body that had
    /// it or a piece of it then, and more for one whose pieces were moved
    /// apart and joined again. `there` as for [`Self::since`].
    fn ways(
        &self,
        (after, before): (usize, usize),
        way: Way,
        there: &dyn Fn(usize, BodyUid) -> bool,
    ) -> Vec<Way> {
        let mut ways = vec![way];
        for step in self.steps.iter().rev().filter(|step| step.at < before) {
            if step.at <= after {
                break;
            }
            let mut earlier: Vec<Way> = Vec::with_capacity(ways.len());
            for way in ways {
                for way in Self::back(step, way, there, usize::MAX) {
                    if !earlier.contains(&way) {
                        earlier.push(way);
                    }
                }
            }
            ways = earlier;
        }
        ways
    }

    /// The bodies whose material features before the place `before` joined
    /// into `body` or split it from, those of these with them; not one that
    /// only cut it, and not what the features at the places `copiers` tells
    /// copied (mitcad#7418).
    pub fn made_of(
        &self,
        body: BodyUid,
        before: usize,
        copiers: &dyn Fn(usize) -> bool,
    ) -> Vec<BodyUid> {
        let mut of = vec![body];
        for step in self.steps.iter().rev().filter(|step| step.at < before) {
            let Did::Of(sources) = &step.did else {
                continue;
            };
            if copiers(step.at) || !step.bodies.iter().any(|body| of.contains(body)) {
                continue;
            }
            for source in sources.iter().filter(|source| !source.cut) {
                if !of.contains(&source.body) {
                    of.push(source.body);
                }
            }
        }
        of.split_off(1)
    }

    /// The bodies that `told` is true of whose material is in `body`, each the
    /// last one on its way there; not `body` itself.
    fn nearest(&self, body: BodyUid, told: &dyn Fn(BodyUid) -> bool) -> Vec<BodyUid> {
        let mut of = vec![body];
        let mut found = Vec::new();
        for step in self.steps.iter().rev() {
            let Did::Of(sources) = &step.did else {
                continue;
            };
            if !step.bodies.iter().any(|body| of.contains(body)) {
                continue;
            }
            for source in sources.iter().filter(|source| !source.cut) {
                if of.contains(&source.body) || found.contains(&source.body) {
                    continue;
                }
                let bodies = if told(source.body) {
                    &mut found
                } else {
                    &mut of
                };
                bodies.push(source.body);
            }
        }
        found
    }

    /// Whether a feature joined or split bodies: not one that only cut them,
    /// nor those at the places `copiers` tells (mitcad#7425).
    pub fn joins(&self, copiers: &dyn Fn(usize) -> bool) -> bool {
        self.steps.iter().any(|step| match &step.did {
            Did::Of(sources) => sources.iter().any(|source| !source.cut) && !copiers(step.at),
            Did::Moved { .. } => false,
        })
    }

    /// Whether `body` or a body it was made of was scaled more one way than
    /// another, which may keep the faces of its walls as splines.
    pub fn uneven(&self, body: BodyUid) -> bool {
        if !self.scales {
            return false;
        }
        let mut of = vec![body];
        for step in self.steps.iter().rev() {
            if !step.bodies.iter().any(|body| of.contains(body)) {
                continue;
            }
            match &step.did {
                Did::Moved { by, scale: true } if by.as_ref().is_none_or(is_uneven) => return true,
                Did::Moved { .. } => {}
                Did::Of(bodies) => of.extend(bodies.iter().map(|from| from.body)),
            }
        }
        false
    }
}

/// Whether a scale is not the same in every direction.
pub(crate) fn is_uneven(by: &Transform) -> bool {
    CopiedHole::moved_whole(*by).stretch(|| None).is_none()
}

/// The element of a pattern or mirror whose copy is named `role`
/// (`inst<k>`, `copy<cell>`), from its result: its number, its transform,
/// and what the pattern kept of its increments. None where it kept no such
/// element.
#[allow(clippy::type_complexity)]
pub(crate) fn copy_element<'o, S>(
    output: &'o Output<S>,
    role: &str,
) -> Option<(usize, &'o Transform, Option<&'o CopySteps>)> {
    let index = match role.strip_prefix("inst") {
        Some(number) => number.parse::<usize>().ok()?,
        None => {
            // A grid's copy named by its cell (mitcad#2694): its element's
            // number from the cells the pattern kept.
            let parts: Vec<&str> = role.strip_prefix("copy")?.split('.').collect();
            if !(2..=3).contains(&parts.len()) {
                return None;
            }
            let mut steps = [0_i32; 3];
            for (step, part) in steps.iter_mut().zip(&parts) {
                *step = match part.strip_prefix('n') {
                    Some(back) => -back.parse::<i32>().ok()?,
                    None => part.parse::<i32>().ok()?,
                };
            }
            output
                .copy_steps
                .as_ref()?
                .cells
                .iter()
                .position(|cell| *cell == steps)?
        }
    };
    Some((
        index,
        output.elements.get(index)?,
        output.copy_steps.as_ref(),
    ))
}

/// The factor the diameters of a copy are scaled by, from its element's
/// transform and its pattern's increments ([`copy_element`]).
pub(crate) fn copy_scale(element: &Transform, steps: Option<&CopySteps>) -> Option<f64> {
    // A rigid motion's or a reflection's determinant is ±1, a uniform
    // scale's the factor cubed.
    let determinant = element.determinant().abs();
    if !determinant.is_finite() || determinant <= 0.0 {
        return None;
    }
    let Some(normal) = steps.and_then(|steps| steps.plane) else {
        return Some(determinant.cbrt());
    };
    // Lengths along the plane's normal take one factor, those within the
    // plane another: the determinant is the first times the second squared.
    let m = &element.linear;
    let along: [f64; 3] = std::array::from_fn(|c| (0..3).map(|r| m[r][c] * normal[r]).sum());
    Some((determinant / mitcad_vec3::norm(along)).sqrt())
}

/// The name of the copy `copies`, outermost first, of `face`.
pub(crate) fn copy_of(face: &FaceName, copies: &[Copier]) -> FaceName {
    copies.iter().rev().fold(face.clone(), |face, (by, role)| {
        FaceName::new(*by, role, Some(RoleKey::Face(Box::new(face))))
    })
}

/// The walls of a body, by their names without pieces, a cut's wall in a
/// sheet by the cut's own ([`BodyHistory::wall`]).
type Walls = Arc<HashSet<FaceName>>;

/// The walls of cuts that joins brought to a body from other sheets
/// ([`BodyHistory::brought_to`]), by the body each was on and the cut's name
/// of it: the names they have there, without pieces.
pub(crate) type Brought = HashMap<(BodyUid, FaceName), Vec<FaceName>>;

/// The walls that bodies had before the features at places on the timeline
/// ([`BodyHistory::ways`]), each read once: a body of many threaded holes is
/// asked for each of them.
#[derive(Default)]
pub(crate) struct WallsBefore(Mutex<HashMap<(usize, BodyUid), Walls>>);

/// A timeline with its results, for what became of the walls of its bodies.
pub(crate) struct BodyHistory<'a, K: Kernel> {
    pub kernel: &'a K,
    pub features: &'a [Arc<FeatureEntry>],
    /// One a feature, in their order.
    pub results: &'a [FeatureResult<K::Shape>],
    pub steps: &'a BodySteps,
}

impl<K: Kernel> Clone for BodyHistory<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kernel> Copy for BodyHistory<'_, K> {}

impl<'a, K: Kernel> BodyHistory<'a, K> {
    fn position(&self, uid: FeatureUid) -> Option<usize> {
        self.features.iter().position(|entry| entry.uid == uid)
    }

    fn output(&self, uid: FeatureUid) -> Option<&'a Output<K::Shape>> {
        let result = self.results.get(self.position(uid)?)?;
        result.output.as_deref()
    }

    fn def(&self, uid: FeatureUid) -> Option<&'a FeatureDef> {
        Some(&self.features.get(self.position(uid)?)?.def)
    }

    /// The cuts' own names of the walls of all sheets there were.
    pub fn own(&self) -> &'a OwnNames {
        let results = self.results;
        self.steps.own.get_or_init(|| OwnNames::of_results(results))
    }

    /// The records of cuts' walls of all sheets there were, for finding a
    /// wall on `body`, also on one that a sheet was joined into.
    pub fn cut_walls_on(&self, body: BodyUid) -> CutWalls<'a> {
        CutWalls::read(self.own()).on(self.told_by(body))
    }

    /// [`Self::own`] for the names on `body` (mitcad#7797).
    pub fn own_on(&self, body: BodyUid) -> OwnNames {
        self.own().on(self.told_by(body))
    }

    /// The body whose sheet tells what the names on `body` mean: `body`
    /// itself, or for one that is no sheet the only one that it was made of.
    fn told_by(&self, body: BodyUid) -> BodyUid {
        let is_sheet = |body: BodyUid| self.last_sheet(body).is_some();
        if !self.own().any_copies() || is_sheet(body) {
            return body;
        }
        match self.steps.nearest(body, &is_sheet).as_slice() {
            [sheet] => *sheet,
            _ => body,
        }
    }

    /// Whether a sheet tells what the names on `body` mean: its own, or that of
    /// the only one it was made of. Not of a body that is no sheet and has a
    /// sheet and its copy in it, whose walls have the same names there.
    pub fn told_by_sheet(&self, body: BodyUid) -> bool {
        self.last_sheet(self.told_by(body)).is_some()
    }

    /// `face` by the cuts' own names.
    fn by_cut(&self, face: &FaceName) -> FaceName {
        let own = self.own();
        if own.is_empty() {
            face.clone()
        } else {
            own.own(face)
        }
    }

    /// [`wall_under_thread`] of `face`, by the cuts' own names.
    fn wall(&self, face: &FaceName) -> FaceName {
        wall_under_thread(&self.by_cut(face))
    }

    /// A body as it was before the feature at a place.
    fn body_before(&self, at: usize, body: BodyUid) -> Option<&'a K::Shape> {
        let outputs = self.results.iter().take(at).rev();
        outputs
            .filter_map(|result| result.output.as_deref())
            .find_map(|output| {
                // (Its head first: a kept result's shapes are packed.)
                let set = output.changes.heads().iter().rev().find_map(|h| match h {
                    ChangeHead::Set(uid, _) if *uid == body => Some(true),
                    ChangeHead::Remove(uid) if *uid == body => Some(false),
                    _ => None,
                })?;
                let shape = || {
                    output.changes.iter().rev().find_map(|change| match change {
                        Change::Set(uid, shape) if *uid == body => Some(&shape.value),
                        _ => None,
                    })
                };
                Some(set.then(shape).flatten())
            })
            .flatten()
    }

    /// `from` as the last feature that took it to the body `on`, or to one
    /// that `on` was made of, found it, and the feature before that one: its
    /// ways since are those of the join. None where no feature after `by` did.
    pub fn taken_from(
        &self,
        by: FeatureUid,
        from: BodyUid,
        on: BodyUid,
    ) -> Option<(FeatureUid, &'a K::Shape)> {
        let after = self.position(by)?;
        let mut of = vec![on];
        for step in self.steps.steps.iter().rev() {
            if step.at <= after {
                break;
            }
            let Did::Of(sources) = &step.did else {
                continue;
            };
            if !step.bodies.iter().any(|body| of.contains(body)) {
                continue;
            }
            let sources = sources.iter().filter(|source| !source.cut);
            if sources.clone().any(|source| source.body == from) {
                let last = self.features.get(step.at.checked_sub(1)?)?.uid;
                return Some((last, self.body_before(step.at, from)?));
            }
            of.extend(sources.map(|source| source.body));
        }
        None
    }

    /// The sheet a body was last built as; what moved it since changed no
    /// name of it.
    fn last_sheet(&self, body: BodyUid) -> Option<&'a SheetState> {
        let outputs = self.results.iter().rev();
        outputs
            .filter_map(|result| result.output.as_deref())
            .find_map(|output| match output.sheets.get(&body) {
                Some(SheetChange::Set(state)) => Some(state),
                _ => None,
            })
    }

    /// The walls of cuts that joins brought to `body`, whose shape is `shape`,
    /// from other sheets, as the records of the joined sheet tell them, or
    /// those of a sheet that a join used up since. Each by the name it had on
    /// its own ([`CutWall::name`]).
    pub fn brought_to(&self, body: BodyUid, shape: &K::Shape) -> Brought {
        let mut brought = Brought::new();
        let mut names: Option<Vec<FaceName>> = None;
        let mut told: HashSet<BodyUid> = HashSet::new();
        let made_of = self.steps.made_of(body, usize::MAX, &|_| false);
        for on in std::iter::once(body).chain(made_of) {
            let Some(sheet) = self.last_sheet(on) else {
                continue;
            };
            // (A copy of a joined sheet names its own walls as that did: what
            // the body's own sheet tells goes first.)
            let walls = sheet.cut_walls.iter();
            let walls: Vec<&CutWall> = walls
                .filter(|wall| wall.of.is_some_and(|of| !told.contains(&of)))
                .collect();
            if walls.is_empty() {
                continue;
            }
            let names = names.get_or_insert_with(|| self.names_on(shape));
            for name in names.iter() {
                let Some(wall) = record(walls.iter().copied(), name) else {
                    continue;
                };
                let Some(of) = wall.of else {
                    continue;
                };
                let known = brought.entry((of, wall.name().clone())).or_default();
                if !known.contains(name) {
                    known.push(name.clone());
                }
            }
            told.extend(walls.iter().filter_map(|wall| wall.of));
        }
        brought
    }

    /// The names of a shape's faces, without pieces.
    fn names_on(&self, shape: &K::Shape) -> Vec<FaceName> {
        face_names(self.kernel, shape)
            .iter()
            .flatten()
            .filter_map(|name| name.parse::<FaceName>().ok())
            .map(|mut name| {
                name.split.clear();
                name
            })
            .collect()
    }

    /// The names that the wall `face` of `from` has where joins `brought` it;
    /// none where no sheet tells.
    pub fn names_brought<'b>(
        &self,
        brought: &'b Brought,
        from: BodyUid,
        face: &FaceName,
    ) -> &'b [FaceName] {
        if brought.is_empty() {
            return &[];
        }
        let wall = self.wall_of(from, face);
        brought.get(&wall).map(Vec::as_slice).unwrap_or_default()
    }

    /// The wall `face` of `body` as [`CutWall`] tells it: the body it was on
    /// and the name it had there, a copy's wall the copy's.
    fn wall_of(&self, body: BodyUid, face: &FaceName) -> (BodyUid, FaceName) {
        let sheet = self.last_sheet(body);
        if let Some(wall) = sheet.and_then(|sheet| record(sheet.cut_walls.iter(), face)) {
            return (wall.of.unwrap_or(body), wall.name().clone());
        }
        (body, self.own_on(body).meant(face))
    }

    /// The cut's own name of the wall `face` of `body`, where the sheet names
    /// it by its curve, also of one that a join brought from another sheet; a
    /// copy's wall by the copy's (mitcad#7797). `face` itself else.
    pub fn as_cut(&self, body: BodyUid, face: &FaceName) -> FaceName {
        let sheet = self.last_sheet(body);
        sheet
            .and_then(|sheet| record(sheet.cut_walls.iter(), face))
            .map_or_else(|| self.own_on(body).own(face), |wall| wall.name().clone())
    }

    /// Whether `body` had `wall`, a piece of it or what a thread made of it
    /// before the feature at a place; `wall` as [`Self::wall`] gives it.
    fn has_wall(&self, at: usize, body: BodyUid, wall: &FaceName) -> bool {
        let Some(shape) = self.body_before(at, body) else {
            return false;
        };
        let whole = self.kernel.count_faces(shape, wall);
        whole.is_ok_and(|n| n > 0) || self.walls_on(body, shape).contains(wall)
    }

    /// The walls of `shape`, which `body` has or had, each known by what is
    /// left of it or by what a thread made of it ([`wall_under_thread`]). Those
    /// of a sheet's copy by the copy's names as well as the original's
    /// (mitcad#7797): the thread on one may be known by either.
    fn walls_on(&self, body: BodyUid, shape: &K::Shape) -> HashSet<FaceName> {
        let copy = Some(self.own_on(body)).filter(OwnNames::is_of_copy);
        let mut walls = HashSet::new();
        for name in face_names(self.kernel, shape).iter().flatten() {
            let Ok(name) = name.parse::<FaceName>() else {
                continue;
            };
            walls.insert(self.wall(&name));
            if let Some(own) = &copy {
                walls.insert(wall_under_thread(&own.own(&name)));
            }
        }
        walls
    }

    /// The walls that `body` had before the feature at a place.
    fn walls_before(&self, at: usize, body: BodyUid, read: &WallsBefore) -> Walls {
        let known = read.0.lock().ok();
        if let Some(walls) = known.and_then(|known| known.get(&(at, body)).cloned()) {
            return walls;
        }
        let shape = self.body_before(at, body);
        let walls = shape.map(|shape| self.walls_on(body, shape));
        let walls = Arc::new(walls.unwrap_or_default());
        if let Ok(mut known) = read.0.lock() {
            known.insert((at, body), walls.clone());
        }
        walls
    }

    /// The bodies that `copier` copied to `body`, those that `there` tells
    /// had what it copied: the one it made `body` of, or, where it put its
    /// copies on a body that was there, that body or one of those it copies.
    /// None for a body it did not set.
    fn copied_bodies(
        &self,
        copier: FeatureUid,
        body: BodyUid,
        there: impl Fn(BodyUid) -> bool,
    ) -> Vec<BodyUid> {
        let Some(output) = self.output(copier) else {
            return Vec::new();
        };
        let set = |head: &ChangeHead| matches!(head, ChangeHead::Set(uid, _) if *uid == body);
        if !output.changes.heads().iter().any(set) {
            return Vec::new();
        }
        let def = self.def(copier);
        if let Some(FeatureDef::Derive(derive)) = def {
            let from = derive.bodies.get(body.index as usize);
            return from
                .filter(|_| body.feature == copier)
                .into_iter()
                .copied()
                .collect();
        }
        let from = output.made_from.get(&body).copied().unwrap_or(body);
        if there(from) {
            return vec![from];
        }
        match def.and_then(copied_objects) {
            Some(PatternObjects::Bodies { bodies }) => {
                bodies.iter().copied().filter(|from| there(*from)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Every way the copy of `original` that `copies` name, outermost first,
    /// came to be on `body` (`original` itself without any) since the
    /// feature `by`: the body that had it then, and what moved and scaled it
    /// since, the copiers too. One for each piece of it that a join brought
    /// from a body of its own (mitcad#7251). A pattern or mirror of features
    /// repeats them where they were made, so what their body was moved and
    /// scaled by before it is not in its copies' ways (mitcad#7416).
    pub fn ways(
        &self,
        by: FeatureUid,
        body: BodyUid,
        copies: &[Copier],
        original: &FaceName,
        read: &WallsBefore,
    ) -> Vec<Way> {
        // (The names of its copies hold it, so they are by the cut's too.)
        let original = &self.by_cut(original);
        let had = |at: usize, body: BodyUid, wall: &FaceName| {
            self.walls_before(at, body, read).contains(wall)
        };
        // (`repeated`: what the ways lead to was repeated by its features.)
        let back = |between: (usize, usize), repeated: bool, ways: Vec<Way>, face: &FaceName| {
            let wall = wall_under_thread(face);
            let there = |at: usize, body: BodyUid| had(at, body, &wall);
            let mut found: Vec<Way> = Vec::new();
            for way in ways {
                for before in self.steps.ways(between, way, &there) {
                    let before = if repeated {
                        Way {
                            body: before.body,
                            ..way
                        }
                    } else {
                        before
                    };
                    if !found.contains(&before) {
                        found.push(before);
                    }
                }
            }
            found
        };
        let Some(made) = self.position(by) else {
            return Vec::new();
        };
        let mut ways = vec![Way::on(body)];
        let mut until = usize::MAX;
        let mut repeated = false;
        for (i, (copier, role)) in copies.iter().enumerate() {
            let Some(at) = self.position(*copier) else {
                return Vec::new();
            };
            let copied = wall_under_thread(&copy_of(original, &copies[i + 1..]));
            let mut from: Vec<Way> = Vec::new();
            let copy = copy_of(original, &copies[i..]);
            for way in back((at, until), repeated, ways, &copy) {
                let step = self.copy_step(*copier, role, Some(way.body));
                let bodies = self.copied_bodies(*copier, way.body, |body| had(at, body, &copied));
                for body in bodies {
                    let way = Way {
                        body,
                        ..way.after(step)
                    };
                    if !from.contains(&way) {
                        from.push(way);
                    }
                }
            }
            ways = from;
            until = at;
            repeated = self.copies_features(*copier);
        }
        let mut ways = back((made, until), repeated, ways, original);
        if repeated && original.feature != by {
            // The wall was repeated from where its own feature made it, and
            // `by` may have threaded it after a move.
            for way in &mut ways {
                *way = way.after(self.made_before(original, by, way.body));
            }
        }
        ways
    }

    /// What takes a wall on `body` from where the feature `by` found it back
    /// to where its own feature made it. None where that is not a motion.
    fn made_before(&self, wall: &FaceName, by: FeatureUid, body: BodyUid) -> Option<Transform> {
        let Some(made) = self.position(wall.feature) else {
            return Some(Transform::IDENTITY);
        };
        let since = self.since((made, self.position(by)?), body, wall).moved?;
        if since.is_identity() {
            Some(since)
        } else {
            since.inverse_rigid()
        }
    }

    /// The bodies that `body` was joined to after the feature `by`, one after
    /// another, and the pieces the joins left of them, whether they are there
    /// now or not. Not one that it was only cut out of, nor the pieces of a
    /// split, which leaves a body where it was too.
    pub fn bodies_joined_to(&self, by: FeatureUid, body: BodyUid) -> Vec<BodyUid> {
        let Some(after) = self.position(by) else {
            return Vec::new();
        };
        let mut joined = vec![body];
        for step in self.steps.steps.iter().filter(|step| step.at > after) {
            let Did::Of(sources) = &step.did else {
                continue;
            };
            let cuts = |body: BodyUid| {
                matches!(
                    &self.features[step.at].def,
                    FeatureDef::Combine(combine) if combine.operation == CombineOperation::Cut
                        && combine.tool_bodies().any(|tool| tool == body)
                )
            };
            let takes = sources.iter().any(|from| {
                joined.contains(&from.body) && !step.bodies.contains(&from.body) && !cuts(from.body)
            });
            if takes {
                for body in &step.bodies {
                    if !joined.contains(body) {
                        joined.push(*body);
                    }
                }
            }
        }
        joined.split_off(1)
    }

    /// The bodies now with the wall `face` that the feature `by` threaded on
    /// `body`, because a later feature joined that one to them
    /// ([`Self::bodies_joined_to`]). The wall is known by its name when it was
    /// threaded, whatever sketch change gave it another since.
    pub fn wall_joined_to(
        &self,
        by: FeatureUid,
        body: BodyUid,
        face: &FaceName,
        read: &WallsBefore,
    ) -> Vec<BodyUid> {
        let mut joined = self.bodies_joined_to(by, body);
        if joined.is_empty() {
            return joined;
        }
        let found = self.found_by(by, body, face);
        let wall = self.wall(&found);
        // (A copy's wall has the copy's name until it is joined.)
        let brought = |on: BodyUid| {
            self.body_before(usize::MAX, on).is_some_and(|shape| {
                let brought = self.brought_to(on, shape);
                !self.names_brought(&brought, body, &found).is_empty()
            })
        };
        joined.retain(|on| {
            let ways = || self.ways(by, *on, &[], &wall, read);
            (self.walls_before(usize::MAX, *on, read).contains(&wall) || brought(*on))
                && ways().iter().any(|way| way.body == body)
        });
        joined
    }

    /// The name by which the feature `by` found `face` of `body` to thread
    /// it: a sketch change may have given it another. A hole makes its wall
    /// itself.
    pub fn found_by(&self, by: FeatureUid, body: BodyUid, face: &FaceName) -> FaceName {
        let renamed = || {
            matches!(self.def(by)?, FeatureDef::Thread(_)).then_some(())?;
            let shape = self.body_before(self.position(by)?, body)?;
            find_face_in(self.kernel, shape, self.cut_walls_on(body), face).ok()?
        };
        renamed().unwrap_or_else(|| face.clone())
    }

    /// [`BodySteps::since`] of `face`, known by what is left of it.
    fn since(&self, between: (usize, usize), body: BodyUid, face: &FaceName) -> Way {
        let wall = self.wall(face);
        let there = |at: usize, body: BodyUid| self.has_wall(at, body, &wall);
        self.steps.since(between, body, &there)
    }

    /// What `face`, which is on `body` now, was moved and scaled by since
    /// the feature `by` threaded it. None where a feature kept no motion.
    pub fn motion(&self, by: FeatureUid, body: BodyUid, face: &FaceName) -> Option<Transform> {
        self.since((self.position(by)?, usize::MAX), body, face)
            .moved
    }

    /// The direction of the axis of `face` as the feature `by` found it, or
    /// made it, before its thread.
    pub fn made_axis(&self, by: FeatureUid, face: &FaceName) -> Option<Vec3> {
        let at = self.position(by)?;
        let output = self.output(by)?;
        let wall = self.wall(face);
        let kept = output
            .threaded_walls
            .iter()
            .map(|kept| (&kept.wall, &kept.cylinder))
            .chain(
                output
                    .placed_threads
                    .iter()
                    .map(|placed| (&placed.face, &placed.cylinder)),
            )
            .find(|(name, _)| self.wall(name) == wall);
        if let Some((_, cylinder)) = kept {
            return Some(cylinder.axis.direction);
        }
        let set = output.changes.heads().iter().filter_map(|head| match head {
            ChangeHead::Set(body, _) => Some(*body),
            _ => None,
        });
        // A cosmetic thread that takes nothing of its faces sets no body: the
        // bodies it names have them (mitcad#7423).
        let threaded = match self.def(by) {
            Some(FeatureDef::Thread(def)) => def.faces.as_slice(),
            _ => &[],
        };
        let mut bodies = set.chain(threaded.iter().map(|face| face.body));
        bodies.find_map(|body| {
            [at, at + 1].into_iter().find_map(|at| {
                let shape = self.body_before(at, body)?;
                let there = self.kernel.count_faces(shape, face).ok()? > 0;
                let found = if there {
                    face.clone()
                } else {
                    find_face_in(self.kernel, shape, self.cut_walls_on(body), face).ok()??
                };
                let cylinder = self.kernel.face_cylinder(shape, &found).ok()?;
                Some(cylinder.axis.direction)
            })
        })
    }

    /// Whether `copier` copies features: it builds them again, whatever
    /// their body was scaled by before.
    pub fn copies_features(&self, copier: FeatureUid) -> bool {
        matches!(
            self.def(copier).and_then(copied_objects),
            Some(PatternObjects::Features { .. })
        )
    }

    /// Where the copy `role` that `copier` made of a finished body or face
    /// was put: a pattern's or a mirror's element, the motion of a Move that
    /// copies, a Derive's place for the body `on` (its only place where that
    /// body is not known). None where the feature kept no such place.
    pub fn copy_step(
        &self,
        copier: FeatureUid,
        role: &str,
        on: Option<BodyUid>,
    ) -> Option<Transform> {
        let output = self.output(copier)?;
        if let Some((_, element, _)) = copy_element(output, role) {
            return Some(*element);
        }
        match self.def(copier)? {
            FeatureDef::Move(moved) if moved.copy => output.moved,
            FeatureDef::Derive(derived) if derived.links.is_empty() => Some(Transform::IDENTITY),
            FeatureDef::Derive(_) => {
                let places = &output.extras.derived_places;
                match on.filter(|on| on.feature == copier) {
                    Some(on) => places.get(on.index as usize).copied(),
                    None => {
                        let first = places.first()?;
                        places.iter().all(|p| p == first).then_some(*first)
                    }
                }
            }
            _ => None,
        }
    }

    /// The body that `copier` copied `body` from: `body` itself where it put
    /// the copy on the body it copied.
    fn copied_from(&self, copier: FeatureUid, body: BodyUid) -> BodyUid {
        if let Some(FeatureDef::Derive(derive)) = self.def(copier)
            && body.feature == copier
        {
            return derive
                .bodies
                .get(body.index as usize)
                .copied()
                .unwrap_or(body);
        }
        let made_from = self.output(copier).map(|output| &output.made_from);
        made_from
            .and_then(|made| made.get(&body).copied())
            .unwrap_or(body)
    }

    /// What the scales of its bodies made, since the feature `by` threaded
    /// `original`, of the copy of it that `copies` name, outermost first, on
    /// `body` (of itself without any): those of each body on the way, and
    /// not what the copiers scaled their copies by. A pattern or mirror of
    /// features builds its copies again, so what their body was scaled by
    /// before is not in them. None where a scale left it not round, or it is
    /// not known how one lies to it.
    pub fn in_place(
        &self,
        by: FeatureUid,
        body: BodyUid,
        copies: &[Copier],
        original: &FaceName,
    ) -> Option<BodyStretch> {
        if !self.steps.scales() {
            return Some(BodyStretch::NONE);
        }
        let rebuilt = copies.iter().rev();
        let rebuilt = rebuilt
            .take_while(|(copier, _)| self.copies_features(*copier))
            .count();
        let (whole, rebuilt) = copies.split_at(copies.len() - rebuilt);
        let mut scaled = false;
        // With the motions of the bodies, and by the copiers alone.
        let mut all = Some(Transform::IDENTITY);
        let mut copied = Some(Transform::IDENTITY);
        let then = |outer: Option<Transform>, inner: Option<Transform>| {
            outer.zip(inner).map(|(outer, inner)| outer.after(&inner))
        };
        let (mut on, mut until) = (body, usize::MAX);
        for (i, (copier, role)) in whole.iter().enumerate() {
            let at = self.position(*copier)?;
            let since = self.since((at, until), on, &copy_of(original, &copies[i..]));
            let step = self.copy_step(*copier, role, Some(since.body));
            scaled |= since.scaled;
            all = then(then(all, since.moved), step);
            copied = then(copied, step);
            on = self.copied_from(*copier, since.body);
            until = at;
        }
        let made = self.position(rebuilt.first().map_or(by, |(copier, _)| *copier))?;
        let since = self.since((made, until), on, &copy_of(original, rebuilt));
        if !(scaled || since.scaled) {
            return Some(BodyStretch::NONE);
        }
        all = then(all, since.moved);
        let axis = || {
            let made = self.made_axis(by, original)?;
            let turned = rebuilt
                .iter()
                .rev()
                .try_fold(made, |axis, (copier, role)| {
                    let element = self.copy_step(*copier, role, None)?;
                    Some(element.apply_vector(axis))
                })?;
            unit(turned)
        };
        let (across, along) = CopiedHole::moved_whole(all?).stretch(axis)?;
        let (copied_across, copied_along) = CopiedHole::moved_whole(copied?).stretch(axis)?;
        Some(BodyStretch {
            across: across / copied_across,
            along: along / copied_along,
        })
    }

    /// What the thread that `by` gave `original` is scaled by on that copy:
    /// by the copiers, and by the scales of its bodies ([`size_factor`]).
    pub fn thread_scale(
        &self,
        by: FeatureUid,
        body: BodyUid,
        copies: &[Copier],
        original: &FaceName,
    ) -> Option<ThreadScale> {
        let since = self.in_place(by, body, copies, original)?;
        let mut diameters = 1.0;
        let mut whole = Transform::IDENTITY;
        for (copier, role) in copies.iter().rev() {
            let element = self
                .output(*copier)
                .and_then(|output| copy_element(output, role));
            let Some((_, element, steps)) = element else {
                continue;
            };
            let factor = copy_scale(element, steps).unwrap_or(1.0);
            // (A rigid motion's rounding is no scale.)
            if (factor - 1.0).abs() > 1e-9 {
                diameters *= factor;
            }
            if !self.copies_features(*copier) {
                whole = element.after(&whole);
            }
        }
        let along = CopiedHole::moved_whole(whole)
            .stretch(|| self.made_axis(by, original))
            .map_or(1.0, |(_, along)| along);
        Some(ThreadScale {
            diameters: diameters * since.size_factor(),
            along: along * since.along,
        })
    }
}

/// What the Scales after thread feature or tapped hole `by` scale its bodies
/// by, all together, by the definitions alone: for a part's design in one of
/// its rows, which has no results. A hole that names no body is taken to be
/// in every one. None for a scale that is not the same in every direction,
/// as it takes a result to tell how it lies to the thread.
pub(crate) fn defined_scale(
    features: &[Arc<FeatureEntry>],
    params: &Parameters,
    by: FeatureUid,
) -> Option<f64> {
    let Some(at) = features.iter().position(|entry| entry.uid == by) else {
        return Some(1.0);
    };
    let mut on: Vec<BodyUid> = match &features[at].def {
        FeatureDef::Thread(def) => def.faces.iter().map(|face| face.body).collect(),
        FeatureDef::Hole(def) if !def.participants.is_empty() => def.participants.clone(),
        FeatureDef::Hole(def) => match &def.placement {
            HolePlacement::Face { body, .. }
            | HolePlacement::FaceOffsets { body, .. }
            | HolePlacement::CylinderOffset { body, .. } => vec![*body],
            _ => Vec::new(),
        },
        _ => return Some(1.0),
    };
    let mut scaled = 1.0;
    for entry in features[at + 1..].iter().filter(|entry| !entry.suppressed) {
        match &entry.def {
            FeatureDef::Scale(def)
                if on.is_empty() || def.bodies.iter().any(|body| on.contains(body)) =>
            {
                scaled *= match &def.scale {
                    ScaleSpec::Uniform { factor } => params.value(*factor)?,
                    ScaleSpec::NonUniform { x, y, z } => {
                        let x = params.value(*x)?;
                        if params.value(*y)? != x || params.value(*z)? != x {
                            return None;
                        }
                        x
                    }
                };
            }
            FeatureDef::Combine(def) if def.tool_bodies().any(|tool| on.contains(&tool)) => {
                on.extend(def.target);
            }
            _ => {}
        }
    }
    Some(scaled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(k: u32) -> BodyUid {
        BodyUid::new(FeatureUid(u64::from(k)), 0)
    }

    fn moved(at: usize, bodies: &[u32], by: Option<Transform>, scale: bool) -> Step {
        Step {
            at,
            bodies: bodies.iter().map(|k| body(*k)).collect(),
            did: Did::Moved { by, scale },
        }
    }

    fn steps(steps: Vec<Step>) -> BodySteps {
        let moves = |step: &&Step| matches!(step.did, Did::Moved { .. });
        BodySteps {
            scales: steps
                .iter()
                .any(|step| matches!(step.did, Did::Moved { scale: true, .. })),
            first: steps.iter().find(moves).map(|step| step.at),
            steps,
            own: OnceLock::new(),
        }
    }

    /// The motions between two places on the timeline, in their order; none
    /// known past a feature that kept no motion.
    #[test]
    fn a_bodys_motions_are_followed_in_order() {
        let turn = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2)
            .expect("a unit axis");
        let along = Transform::translation([10.0, 0.0, 0.0]);
        let moves = steps(vec![
            moved(3, &[1], Some(along), false),
            moved(4, &[2], Some(along), false),
            moved(5, &[1, 2], Some(turn), false),
            moved(8, &[1], None, false),
        ]);
        let at = |body, after, before| {
            let by = moves.since((after, before), body, &|_, _| true).moved?;
            Some(by.apply_point([1.0, 0.0, 0.0]).map(f64::round))
        };
        assert_eq!(at(body(1), 2, 8), Some([0.0, 11.0, 0.0]));
        assert_eq!(at(body(1), 3, 8), Some([0.0, 1.0, 0.0]));
        assert_eq!(at(body(1), 2, 5), Some([11.0, 0.0, 0.0]));
        assert_eq!(at(body(1), 2, usize::MAX), None);
        assert_eq!(at(body(2), 4, usize::MAX), Some([0.0, 1.0, 0.0]));
    }

    /// A wall that a join brought from another body has that body's scales
    /// before the join and none of the one it came to.
    #[test]
    fn a_wall_has_the_scales_of_the_body_it_was_on() {
        let by = |factor: f64| Some(Transform::scale([0.0; 3], [factor; 3]));
        let joined = Step {
            at: 5,
            bodies: vec![body(1)],
            did: Did::Of(vec![Source::as_it_lies(body(2))]),
        };
        let timeline = steps(vec![
            moved(3, &[2], by(2.0), true),
            moved(4, &[1], by(3.0), true),
            joined,
            moved(6, &[1], by(5.0), true),
        ]);
        let factor = |from: u32| {
            let there = |at: usize, on: BodyUid| at > 5 || on == body(from);
            let since = timeline.since((0, usize::MAX), body(1), &there);
            assert!(since.scaled);
            assert_eq!(since.body, body(from));
            since.moved.expect("a motion").linear[0][0]
        };
        assert_eq!(factor(2), 10.0);
        assert_eq!(factor(1), 15.0);
        assert!(!timeline.uneven(body(1)));
        let uneven = steps(vec![
            moved(
                3,
                &[2],
                Some(Transform::scale([0.0; 3], [1.0, 1.0, 2.0])),
                true,
            ),
            Step {
                at: 5,
                bodies: vec![body(1)],
                did: Did::Of(vec![Source::as_it_lies(body(2))]),
            },
        ]);
        assert!(uneven.uneven(body(1)) && !uneven.uneven(body(3)));
    }

    /// A wall that two joined bodies had has a way from each, with the
    /// motions of that body before the join and the place the join read it
    /// at, a tool read at two places one from each; a wall that one had has
    /// that body's (mitcad#7251).
    #[test]
    fn a_wall_of_joined_bodies_has_a_way_from_each_that_had_it() {
        let along = |x: f64| Some(Transform::translation([x, 0.0, 0.0]));
        let tool = |place: Option<Transform>| Source {
            body: body(2),
            place,
            cut: false,
        };
        let timeline = |tools: Vec<Source>| {
            steps(vec![
                moved(3, &[2], along(1.0), false),
                moved(4, &[1], along(10.0), false),
                Step {
                    at: 5,
                    bodies: vec![body(1)],
                    did: Did::Of(tools),
                },
                moved(6, &[1], along(100.0), false),
            ])
        };
        let ways = |tools: Vec<Source>, had: &[u32]| -> Vec<(BodyUid, Option<f64>)> {
            let had: Vec<BodyUid> = had.iter().map(|k| body(*k)).collect();
            let there = |at: usize, on: BodyUid| {
                if at > 5 {
                    on == body(1)
                } else {
                    had.contains(&on)
                }
            };
            timeline(tools)
                .ways((0, usize::MAX), Way::on(body(1)), &there)
                .iter()
                .map(|way| (way.body, way.moved.map(|by| by.translation[0])))
                .collect()
        };
        let one = || vec![Source::as_it_lies(body(2))];
        assert_eq!(ways(one(), &[1]), [(body(1), Some(110.0))]);
        assert_eq!(ways(one(), &[2]), [(body(2), Some(101.0))]);
        assert_eq!(
            ways(one(), &[1, 2]),
            [(body(1), Some(110.0)), (body(2), Some(101.0))]
        );
        assert_eq!(
            ways(vec![tool(along(1000.0)), tool(along(2000.0))], &[2]),
            [(body(2), Some(1101.0)), (body(2), Some(2101.0))]
        );
        assert_eq!(ways(vec![tool(None)], &[2]), [(body(2), None)]);
    }

    /// A body is made of those joined into it before a place, and of those
    /// these were made of: not of one that only cut it, nor of one joined
    /// into a body it was made of after that (mitcad#7418).
    #[test]
    fn a_body_is_made_of_those_joined_into_it() {
        let of = |at: usize, on: u32, from: u32, cut: bool| Step {
            at,
            bodies: vec![body(on)],
            did: Did::Of(vec![Source {
                cut,
                ..Source::as_it_lies(body(from))
            }]),
        };
        let timeline = steps(vec![
            of(3, 2, 3, false),
            of(4, 1, 4, true),
            of(5, 1, 2, false),
            of(6, 2, 5, false),
            of(7, 1, 6, false),
        ]);
        let made = |before: usize| timeline.made_of(body(1), before, &|at| at == 7);
        assert_eq!(made(usize::MAX), [body(2), body(3)]);
        assert!(made(5).is_empty());
    }
}
