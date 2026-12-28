// SPDX-License-Identifier: MIT
//! Bend Board: bends a board that earlier Kerf Cuts features cut, around
//! each kerf (a hinge), by an Amount from 0 (flat) to 100 (each Kerf Cuts'
//! target bend). The hinge math is [`hinges`].
//!
//! Each picked Kerf Cuts gives its frame and layout ([`KerfCutsOutput`]),
//! its frame carried through every bend and move of the board between it
//! and this one ([`super::board_state`]). The board is split at each hinge
//! by a rectangle just larger than its section there (never an endless
//! plane, which would also cut the legs an earlier bend turned), each
//! segment is moved by its rigid transform, the wood under each kerf whose
//! pivot lies inside the board is filled by its section (the face the split
//! left) revolved about the pivot, and all is united into one solid under
//! the board's id. Amount 0 takes the same steps, so that the faces have
//! the same names at every Amount. What the bend gives is kept with the
//! result ([`BendBoardOutput`]), and so is the board on both sides of this
//! bend and of those before it ([`pairs`]), for Flatten Board and Bend
//! Again.

pub mod hinges;
pub mod pairs;
mod sections;
mod side;
mod timing;
pub(super) mod wood;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add_scaled, dot};

use self::hinges::{
    BendInput, Fixed, Hinge, Reach, Row, opening_at_face, place_in, reach_of, row_of,
    segment_transforms,
};
use self::pairs::BoardPair;
use self::sections::{Fold, either_side, turn_from, turned, wood_beside};
use self::timing::{Part, Timing};
use super::board_state::{BoardShape, StepKind, board_now};
use super::face_refs::kernel_error;
use super::finger_joint::rectangle;
use super::kerf_cuts::{Hand, KerfCutsOutput};
use super::mapping::map_params;
use super::pattern::PatternObjects;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, KernelError, ToolInput};
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

/// How far a split rectangle reaches past the board's section, each way
/// (mm).
const MARGIN: f64 = 0.5;

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// One Kerf Cuts bent, by `amount` per cent of its target bend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct BendItem<P = ParamId> {
    pub kerf_cuts: FeatureUid,
    /// From 0 (flat) to 100 (the Kerf Cuts' target bend).
    pub amount: P,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct BendBoardDef<P = ParamId> {
    /// Earlier Kerf Cuts of one board, none bent by another Bend Board.
    pub bends: Vec<BendItem<P>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fixed: Fixed,
}

/// The bends' Amounts, slots `bends.<i>.amount`.
fn map_bends<P, Q, E>(
    bends: &[BendItem<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<BendItem<Q>>, E> {
    bends
        .iter()
        .enumerate()
        .map(|(i, bend)| {
            Ok(BendItem {
                kerf_cuts: bend.kerf_cuts,
                amount: f(&format!("bends.{i}.amount"), &bend.amount)?,
            })
        })
        .collect()
}

impl<P> BendBoardDef<P> {
    pub const TYPE: &'static str = "bend_board";
    pub const BASE_NAME: &'static str = "BendBoard";

    map_params! {
        BendBoardDef {
            bends: with(map_bends),
            fixed: copy,
        }
    }
}

/// What one bend gives at its Amount. Angles in radians.
#[derive(Debug, Clone, PartialEq)]
pub struct BendReport {
    pub kerf_cuts: FeatureUid,
    /// Per cent of the target bend.
    pub amount: f64,
    /// The angle the bend turns: `amount` of `target`.
    pub turned: f64,
    /// The Kerf Cuts' target sweep θ.
    pub target: f64,
    pub hinges: usize,
    /// The angle each hinge turns.
    pub per_hinge: f64,
    /// How far each kerf is still open at the face.
    pub opening: f64,
    /// The circle through the pivot lines (spacing / (2 sin(α/2))): None
    /// for a single kerf or a flat board.
    pub radius: Option<f64>,
    /// The bend's Kerf Cuts is on the face opposite to the row's first
    /// bend: its hinges turn the other way.
    pub other_way: bool,
}

/// What the evaluation found: the hinges, each segment's rigid motion
/// (segment 0 before the first hinge) and each bend's report. Later Bend
/// Boards map their Kerf Cuts through it; the `bend_board` query reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct BendBoardOutput {
    pub body: BodyUid,
    pub row: Row,
    /// The row's place on the board as it was before any Bend Board bent it.
    /// None when none of its Kerf Cuts is found there (cut into wood that
    /// was added on the bent board).
    pub flat: Option<Row>,
    pub transforms: Vec<Transform>,
    /// The board's, as the first bend's Kerf Cuts measured it.
    pub thickness: f64,
    /// Where the board lies about `row`'s frame, as the first bend's Kerf
    /// Cuts measured it.
    pub reach: Reach,
    pub bends: Vec<BendReport>,
}

type Value<'a> = &'a mut dyn FnMut(ParamId) -> Result<f64, String>;

impl BendBoardDef {
    /// Each bend's Amount, from 0 to 100.
    fn amounts(&self, value: Value<'_>) -> Result<Vec<f64>, String> {
        self.bends
            .iter()
            .map(|bend| {
                let amount = value(bend.amount)?;
                if (0.0..=100.0).contains(&amount) {
                    Ok(amount)
                } else {
                    Err(format!(
                        "the bend board's amount must be from 0 to 100, got {amount}"
                    ))
                }
            })
            .collect()
    }
}

impl FeatureInfo for BendBoardDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references
            .features
            .extend(self.bends.iter().map(|bend| bend.kerf_cuts));
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.bends.is_empty() {
            return Err("Bend Board needs at least one Kerf Cuts to bend".to_owned());
        }
        // The bends this feature has in the timeline already: one that an
        // earlier Bend Board added at a rolled-back marker makes too fails in
        // `evaluate`. Refused here, the design could neither be edited before
        // it nor opened once it is saved.
        let own = match ctx.all.iter().find(|entry| entry.uid == ctx.uid) {
            Some(entry) => match &entry.def {
                FeatureDef::BendBoard(def) => &def.bends[..],
                _ => &[],
            },
            None => &[],
        };
        let mut board = None;
        for (i, bend) in self.bends.iter().enumerate() {
            let entry = ctx.feature(bend.kerf_cuts)?;
            let FeatureDef::KerfCuts(kerf_cuts) = &entry.def else {
                return Err(format!(
                    "{} ({}) is not a Kerf Cuts feature",
                    entry.name, entry.uid
                ));
            };
            if self.bends[..i]
                .iter()
                .any(|other| other.kerf_cuts == bend.kerf_cuts)
            {
                return Err(format!("{} is listed more than once", entry.name));
            }
            match board {
                None => board = Some((&entry.name, kerf_cuts.body)),
                Some((first, body)) if body != kerf_cuts.body => {
                    return Err(format!(
                        "{} cuts another body than {first}: a Bend Board bends one board",
                        entry.name
                    ));
                }
                Some(_) => {}
            }
            if own.iter().any(|own| own.kerf_cuts == bend.kerf_cuts) {
                continue;
            }
            let bent = ctx.earlier.iter().find(|earlier| {
                matches!(&earlier.def, FeatureDef::BendBoard(other)
                    if other.bends.iter().any(|b| b.kerf_cuts == bend.kerf_cuts))
            });
            if let Some(bent) = bent {
                return Err(already_bent(&entry.name, &bent.name));
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.amounts(&mut |id| Ok(value(id))).map(|_| ())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        // It names no body: the board is the one its Kerf Cuts cut.
        let features = self.bends.iter().map(|bend| bend.kerf_cuts).collect();
        ChangedBodies::repeating(&PatternObjects::Features { features }, false)
    }

    fn stored(&self) -> bool {
        // Not stored: its hinges and the board on both sides are made again.
        false
    }
}

/// Why a Kerf Cuts that an earlier Bend Board bends is not bent again.
fn already_bent(kerf_cuts: &str, bend_board: &str) -> String {
    format!("{kerf_cuts} is already bent by {bend_board}: change its Amount there")
}

/// A bend as the hinge math takes it, from its Kerf Cuts' output, its
/// Amount in per cent; its frame where the Kerf Cuts cut it.
fn bend_input(uid: FeatureUid, name: String, output: &KerfCutsOutput, amount: f64) -> BendInput {
    let layout = &output.layout;
    let s = match output.hand {
        Hand::Right => -1.0,
        Hand::Left => 1.0,
    };
    BendInput {
        kerf_cuts: uid,
        name,
        frame: output.frame,
        positions: layout.positions.clone(),
        slant: s * layout.bend.kerf_angle.tan(),
        board_width: output.board_width,
        board_length: output.board_length,
        thickness: output.thickness,
        sides: output.sides,
        wood: output.wood.clone(),
        pivot_depth: output.pivot_depth,
        width_at_face: layout.shape.width,
        sweep: layout.bend.angle,
        amount: amount / 100.0,
    }
}

fn report(bend: &BendInput, output: &KerfCutsOutput, amount: f64, row: &Row) -> BendReport {
    let hinges = bend.positions.len();
    let turned = bend.amount * bend.sweep;
    let per_hinge = turned / hinges as f64;
    BendReport {
        kerf_cuts: bend.kerf_cuts,
        amount,
        turned,
        target: bend.sweep,
        hinges,
        per_hinge,
        // Closed is closed: past it the kerf's faces would cross.
        opening: opening_at_face(bend.width_at_face, bend.pivot_depth, per_hinge).max(0.0),
        radius: output
            .layout
            .spacing
            .filter(|_| hinges >= 2 && per_hinge > 0.0)
            .map(|spacing| spacing / (2.0 * (per_hinge / 2.0).sin())),
        other_way: dot(bend.frame.y_axis, row.frame.y_axis) < 0.0,
    }
}

/// A picked Kerf Cuts with its output and its bend.
struct Bend {
    input: BendInput,
    output: Arc<KerfCutsOutput>,
}

/// The bend a hinge belongs to.
fn bend_of<'b>(bends: &'b [Bend], hinge: &Hinge) -> &'b Bend {
    bends
        .iter()
        .find(|bend| bend.input.kerf_cuts == hinge.kerf_cuts)
        .expect("every hinge comes from a bend")
}

fn no_longer_divided(bend: &Bend) -> String {
    format!(
        "the board was changed after {}: the kerfs no longer divide it",
        bend.input.name
    )
}

/// The rectangle the board is split with at hinge `k`.
fn split_region(k: usize, min: [f64; 2], max: [f64; 2]) -> ProfileRegion {
    rectangle(8 * k as u32 + 1, min, max)
}

/// The name of a split rectangle's face; the face it cuts on the segments
/// is `split(<this>)`.
fn patch_name(uid: FeatureUid, region: &ProfileRegion) -> FaceName {
    FaceName::new(uid, "patch", Some(RoleKey::Region(region.key.clone())))
}

/// The board split at the hinges into its segments, in order along the
/// row: at each hinge a rectangle in the plane of the row's axis and `y`
/// through its pivot, over the board's reach along the axis (its whole
/// width, so that chamfered or rounded long edges are split too) widened by
/// [`MARGIN`] each way, from [`MARGIN`] outside the face cut into to
/// [`MARGIN`] past the far face. A segment is all the wood between its two
/// hinges, in several solids where a window or a slot parts it into strips.
/// What is left after a hinge is split as one shape, so that the kernel
/// numbers the faces of all its strips together and no two get one name.
/// Which pieces lie before the hinge their own wood beside it tells
/// ([`either_side`], [`wood_beside`]), not the order the kernel gives them
/// in: on a board an earlier bend curled back, the far piece's middle can lie
/// before the hinge.
fn segments<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    row: &Row,
    bends: &[Bend],
    timing: &mut Timing,
) -> Result<Vec<Vec<K::Shape>>, String> {
    // Only what falls into strips is in several pieces, not a board that was
    // in several before. (Nor from a kernel that cannot count.)
    let whole = match ctx.kernel.solid_count(shape) {
        Ok(count) => count == 1,
        Err(KernelError::Unsupported(_)) => false,
        Err(error) => return Err(kernel_error(error)),
    };
    let mut segments = Vec::with_capacity(row.hinges.len() + 1);
    let mut rest = vec![shape.clone()];
    for (k, hinge) in row.hinges.iter().enumerate() {
        let bend = bend_of(bends, hinge);
        // Along the row's y from the pivot: the face cut into and the far
        // face (a Kerf Cuts on the opposite face runs the other way).
        let side = dot(bend.input.frame.y_axis, row.frame.y_axis).signum();
        let depth = bend.input.pivot_depth;
        let cut = -side * depth;
        let far = side * (bend.output.thickness - depth);
        let depths = [cut.min(far), cut.max(far)];
        // The wood under the kerf, from its bottom to the far face.
        let bottom = side * (bend.output.layout.depth - depth);
        let under = [bottom.min(far), bottom.max(far)];
        let frame = SketchFrame {
            origin: hinge.pivot,
            x_axis: row.frame.y_axis,
            y_axis: row.axis,
        };
        let region = split_region(
            k,
            [depths[0] - MARGIN, hinge.reach[0] - MARGIN],
            [depths[1] + MARGIN, hinge.reach[1] + MARGIN],
        );
        let face = patch_name(ctx.uid, &region);
        let patch = ctx
            .kernel
            .patch_regions(ctx.uid, &frame, std::slice::from_ref(&region))
            .map_err(kernel_error)?
            .into_iter()
            .next()
            .ok_or("the board's split at a kerf could not be made")?;
        let tool = ToolInput::Face {
            shape: &patch,
            face: &face,
        };
        let no_longer = || no_longer_divided(bend);
        let left = pairs::one_shape(ctx.kernel, rest)?.ok_or_else(no_longer)?;
        let mut pieces = match ctx.kernel.split_body(ctx.uid, &left, &tool, false) {
            Ok(pieces) if pieces.len() == 2 || whole => pieces,
            Err(error @ KernelError::Unsupported(_)) => return Err(kernel_error(error)),
            _ => return Err(no_longer()),
        };
        timing.done(Part::Splits);
        let strips = pieces.len() > 2;
        let mut sides = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            let mut side = either_side(ctx.kernel, row, k, piece)?;
            // On a board that an earlier bend curled legs can lie on both
            // sides of the plane, far from the hinge. And of several pieces
            // one can be the end of wood that hangs over the kerf from the
            // other leg, which hangs on nothing once it is cut off.
            if side == Some([true, true])
                || side.is_some() && strips && !section_faces(ctx, k, piece)?.is_empty()
            {
                side = wood_beside(ctx, row, k, under, piece)?;
            }
            sides.push(side);
        }
        timing.done(Part::Sides);
        if sides.contains(&None) {
            // A kernel that cannot tell keeps the order it splits in.
            if pieces.len() != 2 {
                return Err(no_longer());
            }
            rest = pieces.split_off(1);
            segments.push(pieces);
            continue;
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for (piece, side) in pieces.into_iter().zip(sides.into_iter().flatten()) {
            match side {
                [true, false] => before.push(piece),
                [false, true] => after.push(piece),
                // A strip the hinge does not come to, on a curled board, goes
                // on with the hinge before it, which it hangs on.
                [false, false] if section_faces(ctx, k, &piece)?.is_empty() => before.push(piece),
                // It goes over the hinge undivided, or has no wood there.
                _ => return Err(no_longer()),
            }
        }
        if before.is_empty() || after.is_empty() {
            return Err(no_longer());
        }
        segments.push(before);
        rest = after;
    }
    segments.push(rest);
    Ok(segments)
}

/// The faces that the split at hinge `k` left on a `piece` of the board, in
/// the order of their numbers.
fn section_faces<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    k: usize,
    piece: &K::Shape,
) -> Result<Vec<FaceName>, String> {
    // (The name does not depend on the rectangle's size.)
    let patch = patch_name(ctx.uid, &split_region(k, [0.0; 2], [1.0; 2]));
    let section = FaceName::new(ctx.uid, "split", Some(RoleKey::Face(Box::new(patch))));
    let count = ctx
        .kernel
        .count_faces(piece, &section)
        .map_err(kernel_error)?;
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut faces: Vec<FaceName> = pairs::face_names(ctx.kernel, piece)?
        .into_iter()
        .filter_map(|names| names.into_iter().find(|name| name.matches(&section)))
        .collect();
    faces.sort_by(|a, b| a.split.cmp(&b.split));
    Ok(faces)
}

/// Each kerf is still where its Kerf Cuts cut it, on the board as it is
/// now: a point in each kerf's void (half its depth under the face, on its
/// centre, over a place in its wood) is not inside the board. A
/// board changed as a whole other than by a rigid move (a scale), or a Kerf
/// Cuts picked again on another board, would be bent at the wrong place.
/// Over a window cut since then that point tells nothing: where its place is
/// not in the wood that is left, a kerf is also not in its place when every
/// point over that wood is inside, at a quarter, half and three quarters of
/// each stretch. A kernel that cannot classify points lets it pass.
fn kerfs_in_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    row: &Row,
    bends: &[Bend],
) -> Result<(), String> {
    // Of each hinge the point first, and how many it has.
    let mut points = Vec::with_capacity(row.hinges.len());
    let mut counts = Vec::with_capacity(row.hinges.len());
    for hinge in &row.hinges {
        let bend = bend_of(bends, hinge);
        // From the pivot back towards the face cut into: the pivot is at
        // the kerf's bottom, or on the far face in blocklayer's mode.
        let back = bend.output.layout.depth / 2.0 - bend.input.pivot_depth;
        let void = add_scaled(hinge.pivot, bend.input.frame.y_axis, back);
        // The bend's kerfs run along its own frame's normal.
        let way = dot(bend.input.frame.normal(), row.axis).signum();
        let before = points.len();
        let had = bend.output.wood.get(hinge.kerf);
        let place = had.and_then(|wood| place_in(wood));
        let at = place.map_or(hinge.middle, |t| t * way);
        points.push(add_scaled(void, row.axis, at));
        let left = bend.input.wood.get(hinge.kerf);
        let there = |t: f64| {
            left.into_iter()
                .flatten()
                .any(|[from, to]| (*from..=*to).contains(&t))
        };
        if place.is_some_and(|t| !there(t)) {
            for [from, to] in left.into_iter().flatten() {
                points.extend([0.25, 0.5, 0.75].map(|part| {
                    let t = from + (to - from) * part;
                    add_scaled(void, row.axis, t * way)
                }));
            }
        }
        counts.push(points.len() - before);
    }
    let inside = match ctx.kernel.points_inside(shape, &points) {
        Ok(inside) => inside,
        Err(KernelError::Unsupported(_)) => return Ok(()),
        Err(error) => return Err(kernel_error(error)),
    };
    let mut inside = &inside[..];
    for (hinge, count) in row.hinges.iter().zip(counts) {
        let (own, rest) = inside.split_at(count);
        inside = rest;
        if own[0] || own.len() > 1 && own[1..].iter().all(|inside| *inside) {
            return Err(format!(
                "{}'s kerfs are not where it cut them: the board was changed after it",
                bend_of(bends, hinge).input.name
            ));
        }
    }
    Ok(())
}

/// The wood under a hinge's kerf, where its pivot lies inside the board
/// and it turns: its section, the faces the split at the hinge left on the
/// `segment` that stays there against the one that moves, revolved about
/// the pivot line by the turn, placed with the staying one's transform. The
/// board's own section, so that chamfered, rounded or rabbeted edges go on
/// round the bend. More than one sector where a hole lies on the hinge or
/// the segment is in strips; none where there is nothing to fill, as from
/// wood across the kerf or in it: on the kerf's side of the pivot the bend
/// closes.
fn fill<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    k: usize,
    hinge: &Hinge,
    row: &Row,
    bend: &Bend,
    turn: f64,
    (segment, transform): (&[K::Shape], &Transform),
) -> Result<Vec<K::Shape>, String> {
    let under = bend.output.thickness - bend.input.pivot_depth;
    if under <= 0.0 || turn == 0.0 || hinge.wood[1] <= hinge.wood[0] {
        return Ok(Vec::new());
    }
    let name = &bend.input.name;
    let fold = Fold::new(row, k, turn, transform, name.clone());
    let mut sections = Vec::with_capacity(segment.len());
    for solid in segment {
        sections.push(section_faces(ctx, k, solid)?);
    }
    match &mut sections.iter_mut().flatten().collect::<Vec<_>>()[..] {
        [] => return Err(no_longer_divided(bend)),
        // The only one needs no number.
        [face] => face.split.clear(),
        _ => {}
    }
    let mut sectors = Vec::new();
    for (solid, faces) in segment.iter().zip(&sections) {
        if faces.is_empty() {
            continue;
        }
        let closing = fold.closing(ctx.kernel, solid)?;
        for face in faces {
            if !closing.iter().flatten().any(|name| name.matches(face)) {
                let section = (solid, face);
                sectors.push(turned(
                    ctx,
                    section,
                    hinge.pivot,
                    row.axis,
                    turn,
                    transform,
                    name,
                )?);
            }
        }
    }
    Ok(sectors)
}

impl<K: Kernel> Evaluate<K> for BendBoardDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut timing = Timing::start();
        let amounts = self.amounts(&mut |id| ctx.param(id))?;
        let first = self
            .bends
            .first()
            .ok_or("Bend Board needs at least one Kerf Cuts to bend")?;
        let body = match &ctx.feature_entry(first.kerf_cuts)?.def {
            FeatureDef::KerfCuts(kerf_cuts) => kerf_cuts.body,
            _ => {
                let name = ctx.feature_name(first.kerf_cuts);
                return Err(format!("{name} is not a Kerf Cuts feature"));
            }
        };
        let steps = ctx.board_steps(body);
        // Another Bend Board of the same Kerf Cuts can have come before this
        // one since `check`, at a marker rolled back.
        for step in &steps {
            if let StepKind::Bend(earlier) = &step.kind
                && let Some(bend) = self.bends.iter().find(|bend| {
                    let mut bent = earlier.bends.iter();
                    bent.any(|other| other.kerf_cuts == bend.kerf_cuts)
                })
            {
                return Err(already_bent(&ctx.feature_name(bend.kerf_cuts), &step.name));
            }
        }
        let now = board_now(&steps);
        let label = ctx
            .body_label(body)
            .unwrap_or_else(|| "the board".to_owned());
        now.check_not_flattened(&label, |uid| ctx.feature_name(uid))?;
        let changes = ctx.board_changes(body, &steps);
        let board = wood::Board {
            body,
            label: &label,
            steps: &steps,
            changes: &changes,
        };
        let mut bends = Vec::with_capacity(self.bends.len());
        // For each earlier Bend Board, the segment of its row that the first
        // bend carried through it lies in, and that bend's name.
        let mut legs: BTreeMap<FeatureUid, (usize, String)> = BTreeMap::new();
        // All bends lie on one leg, so that one motion takes the row to its
        // place on the flat board.
        let mut to_flat: Option<Transform> = None;
        for (item, amount) in self.bends.iter().zip(&amounts) {
            // The board may have changed since `check` (a Kerf Cuts picked
            // again on another body).
            if let FeatureDef::KerfCuts(kerf_cuts) = &ctx.feature_entry(item.kerf_cuts)?.def
                && kerf_cuts.body != body
            {
                return Err(format!(
                    "{} cuts another body than {}: a Bend Board bends one board",
                    ctx.feature_name(item.kerf_cuts),
                    ctx.feature_name(first.kerf_cuts)
                ));
            }
            let output = ctx.kerf_cuts_output(item.kerf_cuts)?;
            let name = ctx.feature_name(item.kerf_cuts);
            let mut input = bend_input(item.kerf_cuts, name, &output, *amount);
            // Its frame where the board is now. Bends of this one on two legs
            // of an earlier bend would not turn about one row.
            let since = timeline_position(ctx, item.kerf_cuts)
                .expect("a Kerf Cuts with a result is in the timeline");
            let carried = wood::carry(ctx, &board, &mut input, &output, since)?;
            for earlier in &now.bends {
                let Some(&segment) = carried.segments.get(&earlier.uid) else {
                    continue;
                };
                let (other, other_name) = legs
                    .entry(earlier.uid)
                    .or_insert_with(|| (segment, input.name.clone()));
                if *other != segment {
                    return Err(format!(
                        "{other_name} and {} lie on either side of a bend {} made: bend them with a Bend Board each",
                        input.name, earlier.name
                    ));
                }
            }
            input.frame = carried.frame;
            if changes.iter().any(|change| change.at > since) {
                let shape = ctx.surface_body(body)?;
                input.wood = wood::left(ctx.kernel, &shape, &input, &output, input.frame)?;
            }
            to_flat = to_flat.or(carried.to_flat);
            bends.push(Bend { input, output });
        }
        let inputs: Vec<BendInput> = bends.iter().map(|bend| bend.input.clone()).collect();
        // With several, which of them turned a leg is not told here.
        let bent_by = match &now.bends[..] {
            [bend] => Some(bend.name.as_str()),
            _ => None,
        };
        let row = row_of(&inputs, bent_by)?;
        let transforms = segment_transforms(&row, self.fixed);
        let shape = ctx.surface_body(body)?;
        kerfs_in_place(ctx, &shape, &row, &bends)?;
        timing.done(Part::Hinges);
        // Each segment moved, and the wood turned under each hinge.
        let mut pieces = Vec::with_capacity(row.hinges.len() + 1);
        let mut wedges = Vec::with_capacity(row.hinges.len());
        let segments = segments(ctx, &shape, &row, &bends, &mut timing)?;
        for (segment, transform) in segments.iter().zip(&transforms) {
            pieces.push(pairs::all_moved(ctx.kernel, segment, transform)?);
        }
        timing.done(Part::Moves);
        for (k, hinge) in row.hinges.iter().enumerate() {
            let bend = bend_of(&bends, hinge);
            // The segment that stays against the other, and how that turns.
            let (turn, still) = turn_from(hinge, k, self.fixed);
            let still = (&segments[still][..], &transforms[still]);
            wedges.push(fill(ctx, k, hinge, &row, bend, turn, still)?);
        }
        timing.done(Part::Wedges);
        let refs: Vec<&K::Shape> = pieces.iter().chain(&wedges).flatten().collect();
        let bent = ctx.unite(&refs).map_err(kernel_error)?;
        let united = refs.len();
        timing.done(Part::Union);
        // A kernel that cannot count solids lets the result pass.
        match ctx.kernel.solid_count(&bent) {
            Ok(1) | Err(KernelError::Unsupported(_)) => {}
            Ok(_) => return Err("the bent board does not come out as one solid".to_owned()),
            Err(error) => return Err(kernel_error(error)),
        }
        let reports = bends
            .iter()
            .zip(&amounts)
            .map(|(bend, amount)| report(&bend.input, &bend.output, *amount, &row))
            .collect();
        let (mut kept, flat_is_shared) = pairs::before(ctx, body, &steps)?;
        timing.done(Part::Rest);
        timing.log(ctx.uid, row.hinges.len(), united);
        kept.shape = BoardShape::Bent;
        kept.pairs.push(BoardPair {
            bend_board: ctx.uid,
            flat: shape,
            bent: bent.clone(),
            row: row.clone(),
            transforms: transforms.clone(),
            pieces,
            wedges,
            fixed: self.fixed,
            flat_is_shared,
        });
        ctx.board_pairs = Some(kept);
        ctx.bend_board = Some(BendBoardOutput {
            body,
            flat: to_flat.map(|by| row.moved(&by)),
            row,
            transforms,
            thickness: inputs[0].thickness,
            reach: reach_of(&inputs[0]),
            bends: reports,
        });
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, bent)],
            ..FeatureOutput::default()
        })
    }
}

/// Where an earlier feature is in the timeline (its result's place).
fn timeline_position<K: Kernel>(ctx: &EvalContext<'_, K>, uid: FeatureUid) -> Option<usize> {
    ctx.env.history.iter().position(|result| result.uid == uid)
}
