// SPDX-License-Identifier: MIT
//! The board on both sides of a Bend Board ([`BoardPair`]), kept with the
//! result, so that a change to the board on one side can be carried to the
//! other. A Bend Board keeps the pairs in effect before it, moved along
//! with the board since, and then its own ([`BoardPairs`]).
//!
//! What changed the board since is found by comparing it with what it was
//! ([`differences`]), whatever features did it, and is carried piece by
//! piece: [`flatten`] takes the wood gone or added on the bent board back
//! to the flat one by the motions of the pieces it lies in, [`bend_again`]
//! that on the flat board to the bent one, with what it changes of the
//! wedges at the hinges it crosses ([`super::sections`]). What cannot be
//! carried is refused, never left out without a word.
//!
//! On either side the board is its pieces, and on the bent one its wedges,
//! united. They can overlap: the pieces about a hinge whose pivot is on the
//! far face once bent, or wood added on one side that is in the way on the
//! other. Wood that one of them loses is gone from the board only where none
//! of the others has it.

use std::collections::BTreeSet;

use super::super::EvalContext;
use super::super::board_state::{BoardChange, BoardShape, BoardStep, StepKind, check_same_board};
use super::super::face_refs::kernel_error;
use super::hinges::{Fixed, Row};
use super::sections::{Fold, beside, split_at};
use super::side::{Side, held_by_no_other, overlap};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BooleanOp, BoundingBox, Kernel, KernelError};
use crate::recompute::ChangeHead;
use crate::topo::FaceName;
use crate::transform::{Instance, Transform};

/// A solid smaller than this is what the kernel's booleans leave of faces
/// that lie on each other, not wood (mm³).
pub(super) const NOISE: f64 = 1e-3;
/// How far apart the boxes of two shapes that touch can be (mm).
const APART: f64 = 1e-3;

/// One Bend Board's board, flat and bent, and which part of the bent one
/// is which. The pairs of a Flatten Board and of a Bend Again have the
/// changes made to the board since its bends on both sides.
#[derive(Debug, Clone)]
pub struct BoardPair<S> {
    pub bend_board: FeatureUid,
    /// The whole board before the bend, its faces unsplit.
    pub flat: S,
    /// The whole bent board.
    pub bent: S,
    /// The row of hinges, on `flat`.
    pub row: Row,
    /// Each segment's motion from `flat` to `bent`.
    pub transforms: Vec<Transform>,
    /// Per segment, its wood on the bent board.
    pub pieces: Vec<Vec<S>>,
    /// Per hinge, the wood that fills its wedge on the bent board; empty
    /// where there is none.
    pub wedges: Vec<Vec<S>>,
    pub fixed: Fixed,
    /// `flat` is the very `bent` of the pair before it: one shape, held
    /// once.
    pub(crate) flat_is_shared: bool,
}

impl<S> BoardPair<S> {
    /// The pair with its board moved by the rigid motion `by`: the row goes
    /// by it, and a segment's motion T becomes `by` T `by`⁻¹. The faces are
    /// then renamed by `copies` in their order (the board was copied).
    /// `flat`: the pair's flat board where it is placed already, as the pair
    /// before's `bent`.
    fn placed<K: Kernel<Shape = S>>(
        &self,
        kernel: &K,
        by: &Transform,
        copies: &[Instance],
        flat: Option<S>,
    ) -> Result<Self, KernelError> {
        let back = by.inverse_rigid().expect("a board's move is rigid");
        let shape = |shape: &S| -> Result<S, KernelError> {
            let mut moved = kernel.move_shape(shape, by, copies.first().copied())?;
            for copy in copies.iter().skip(1) {
                moved = kernel.move_shape(&moved, &Transform::IDENTITY, Some(*copy))?;
            }
            Ok(moved)
        };
        let parts = |parts: &[Vec<S>]| -> Result<Vec<Vec<S>>, KernelError> {
            parts
                .iter()
                .map(|part| part.iter().map(shape).collect())
                .collect()
        };
        let flat_is_shared = flat.is_some();
        let flat = match flat {
            Some(flat) => flat,
            None => shape(&self.flat)?,
        };
        Ok(Self {
            bend_board: self.bend_board,
            flat,
            bent: shape(&self.bent)?,
            row: self.row.moved(by),
            transforms: self
                .transforms
                .iter()
                .map(|transform| by.after(transform).after(&back))
                .collect(),
            pieces: parts(&self.pieces)?,
            wedges: parts(&self.wedges)?,
            fixed: self.fixed,
            flat_is_shared,
        })
    }
}

/// The pairs of a board's bends, in bending order.
#[derive(Debug, Clone)]
pub(crate) struct BoardPairs<S> {
    pub pairs: Vec<BoardPair<S>>,
    /// What the feature that keeps them made of the board: the last pair's
    /// `bent`, or the first one's `flat`.
    pub shape: BoardShape,
}

impl<S> BoardPairs<S> {
    /// Every pair moved by `by` and renamed by `copies`
    /// ([`BoardPair::placed`]); a board two pairs share is moved once.
    fn moved<K: Kernel<Shape = S>>(
        &self,
        kernel: &K,
        by: &Transform,
        copies: &[Instance],
    ) -> Result<Self, KernelError>
    where
        S: Clone,
    {
        let mut moved: Vec<BoardPair<S>> = Vec::with_capacity(self.pairs.len());
        for pair in &self.pairs {
            let flat = moved
                .last()
                .filter(|_| pair.flat_is_shared)
                .map(|before| before.bent.clone());
            moved.push(pair.placed(kernel, by, copies, flat)?);
        }
        Ok(Self {
            pairs: moved,
            shape: self.shape,
        })
    }

    /// The shapes the pairs hold, each once, without the one the feature
    /// gives the board, which is counted with the feature's changes.
    pub(crate) fn shapes(&self) -> impl Iterator<Item = &S> {
        let last = self.pairs.len().wrapping_sub(1);
        let (is_flat, is_bent) = match self.shape {
            BoardShape::Flat => (Some(0), None),
            BoardShape::Bent => (None, Some(last)),
        };
        self.pairs.iter().enumerate().flat_map(move |(i, pair)| {
            let flat = (!pair.flat_is_shared && is_flat != Some(i)).then_some(&pair.flat);
            let bent = (is_bent != Some(i)).then_some(&pair.bent);
            flat.into_iter()
                .chain(bent)
                .chain(pair.pieces.iter().chain(&pair.wedges).flatten())
        })
    }
}

/// The pairs in effect before this feature on the board `body`, whose
/// steps `steps` are: those of the last step whose result keeps any, moved
/// by the moves since and renamed by its copies since. With them, whether
/// the board still has the very shape that step gave it.
pub(in super::super) fn before<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: BodyUid,
    steps: &[BoardStep],
) -> Result<(BoardPairs<K::Shape>, bool), String> {
    let mut since: Option<Transform> = None;
    let mut copies = Vec::new();
    for step in steps.iter().rev() {
        let kept = ctx
            .env
            .history
            .get(step.at)
            .and_then(|result| result.output.as_deref())
            .and_then(|output| Some((output, output.board_pairs.as_deref()?)));
        if let Some((output, pairs)) = kept {
            if let Some(by) = since {
                copies.reverse();
                let moved = pairs
                    .moved(ctx.kernel, &by, &copies)
                    .map_err(kernel_error)?;
                return Ok((moved, false));
            }
            let now = ctx.env.bodies.get(&body).map(|shape| shape.version);
            let unchanged = output.changes.heads().iter().any(|head| {
                matches!(head, ChangeHead::Set(set, version)
                    if *set == body && Some(*version) == now)
            });
            return Ok((pairs.clone(), unchanged));
        }
        if let StepKind::Move(by) = &step.kind {
            // Walking back: this move came before those found so far.
            since = Some(since.map_or(*by, |later| later.after(by)));
            copies.extend(step.copy);
        }
    }
    let none = BoardPairs {
        pairs: Vec::new(),
        shape: BoardShape::Bent,
    };
    Ok((none, false))
}

/// The board whose changes are carried, for messages.
pub(in super::super) struct Changed<'a> {
    /// The body's name.
    pub board: &'a str,
    /// What changed it since its first bend, in timeline order.
    pub by: &'a [BoardChange],
    /// Where the last switch between flat and bent before this one is in the
    /// timeline: what changed the board before it is on both sides.
    pub carried: Option<usize>,
}

/// The board `body`, bent now, with its `steps` and `changes`, laid flat from
/// its `shape` now ([`flatten_all`]). `label` is its name.
pub(in super::super) fn flattened<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    label: &str,
    steps: &[BoardStep],
    changes: &[BoardChange],
    shape: K::Shape,
) -> Result<BoardPairs<K::Shape>, String> {
    check_same_board(label, steps, changes)?;
    let last = |is: fn(&StepKind) -> bool| {
        let step = steps.iter().rfind(|step| is(&step.kind));
        step.map(|step| step.at)
    };
    let last_bent = last(|kind| matches!(kind, StepKind::Bend(_) | StepKind::BendAgain));
    let unchanged = changes.iter().all(|change| Some(change.at) < last_bent);
    let (kept, _) = before(ctx, body, steps)?;
    let changed = Changed {
        board: label,
        by: changes,
        carried: last(|kind| matches!(kind, StepKind::BendAgain)),
    };
    flatten_all(ctx, kept, shape, unchanged, &changed)
}

/// A bent board laid flat: the pairs with the board as it is `now` on their
/// bent sides and the wood that came or went since on their flat ones. The
/// first one's `flat` is the flat board. `unchanged`: nothing changed the
/// board since its last bend, so there is nothing to compare there.
fn flatten_all<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    kept: BoardPairs<K::Shape>,
    now: K::Shape,
    mut unchanged: bool,
    changed: &Changed<'_>,
) -> Result<BoardPairs<K::Shape>, String> {
    let mut pairs = kept.pairs;
    let mut now = now;
    // The flat board of a bend is the board now of the bend before it.
    for (i, pair) in pairs.iter_mut().enumerate().rev() {
        if !unchanged && let Some(after) = flatten(ctx, pair, &now, changed)? {
            *pair = after;
        } else {
            unchanged = true;
        }
        unchanged = unchanged && pair.flat_is_shared;
        pair.flat_is_shared = i > 0;
        pair.bent = std::mem::replace(&mut now, pair.flat.clone());
    }
    Ok(BoardPairs {
        pairs,
        shape: BoardShape::Flat,
    })
}

/// A flat board bent again: the pairs with the board as it is `now` on their
/// flat sides and the wood that came or went since on their bent ones. The
/// last one's `bent` is the bent board. `unchanged`: nothing changed the
/// board since it was flattened, so there is nothing to compare.
pub(in super::super) fn bend_all_again<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    kept: BoardPairs<K::Shape>,
    now: K::Shape,
    mut unchanged: bool,
    changed: &Changed<'_>,
) -> Result<BoardPairs<K::Shape>, String> {
    let mut pairs = kept.pairs;
    let mut now = now;
    // The bent board of a bend is the board now of the bend after it.
    for (i, pair) in pairs.iter_mut().enumerate() {
        unchanged = unchanged && (i == 0 || pair.flat_is_shared);
        if !unchanged && let Some(after) = bend_again(ctx, pair, &now, changed)? {
            *pair = after;
        } else {
            unchanged = true;
        }
        pair.flat_is_shared = i > 0;
        pair.flat = std::mem::replace(&mut now, pair.bent.clone());
    }
    Ok(BoardPairs {
        pairs,
        shape: BoardShape::Bent,
    })
}

/// The bent board `now` against the pair's: the pair with the wood that
/// went or came since taken back to its flat board and among its pieces.
/// None when it is the same wood.
fn flatten<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    now: &K::Shape,
    changed: &Changed<'_>,
) -> Result<Option<BoardPair<K::Shape>>, String> {
    let Some(found) = differences(ctx, pair, &pair.bent, now, changed)? else {
        return Ok(None);
    };
    let kernel = ctx.kernel;
    let back = motions_back(pair);
    let overlap = overlap(kernel, &pair.pieces, &[], &pair.flat)?;
    let mut after = pair.clone();

    // The wood gone, out of each piece it was in. That in a wedge has no
    // place on the flat board.
    let mut gone = Vec::new();
    for solid in &found.removed {
        let mut parts = Vec::new();
        for (k, piece) in after.pieces.iter_mut().enumerate() {
            for part in take(kernel, piece, solid)? {
                gone.push((k, moved(kernel, &part, &back[k])?));
                parts.push(part);
            }
        }
        let carried = !parts.is_empty();
        let mut stretched = None;
        for (k, wedge) in after.wedges.iter_mut().enumerate() {
            let taken = take(kernel, wedge, solid)?;
            if !taken.is_empty() {
                stretched = stretched.or(Some(k));
            }
            parts.extend(taken);
        }
        if !all_found(kernel, solid, &parts)? {
            return Err(not_told_apart(ctx, pair, changed));
        }
        if !carried {
            let Some(k) = stretched else {
                return Err(not_told_apart(ctx, pair, changed));
            };
            let message = format!(
                "{} cuts only the wood stretched by the bend of {}: there is nothing of it on the flat board",
                made_by(ctx, pair, &pair.bent, solid, changed)?,
                kerf_cuts(ctx, pair, k),
            );
            ctx.warn(message);
        }
    }
    if overlap {
        let mut laid = Vec::with_capacity(after.pieces.len());
        for (piece, back) in after.pieces.iter().zip(&back) {
            laid.push(all_moved(kernel, piece, back)?);
        }
        gone = held_by_no_other(kernel, gone, &laid)?;
    }
    let mut flat = Side::new(kernel, &pair.flat)?;
    flat.cut(ctx, gone)?;

    // The wood added, each lump with the one piece it was joined to.
    for lump in &found.added {
        let k = owner(ctx, &after, lump, changed)?;
        if flat.join(ctx, moved(kernel, lump, &back[k])?)? {
            let message = format!(
                "the wood {} added overlaps the board once it is flat",
                made_by(ctx, pair, &pair.bent, lump, changed)?
            );
            ctx.warn(message);
        }
        after.pieces[k].push(lump.clone());
    }
    if !flat.balances(kernel)? {
        return Err(not_told_apart(ctx, pair, changed));
    }

    // Where a kerf closed, the bent board holds together without the wood
    // under it.
    if solid_count(kernel, now)?.is_some_and(|bent| flat.solids.len() > bent) {
        return Err(format!(
            "the board is cut through under a kerf of {}: flat, it would fall apart",
            cut_through(ctx, &after, &back)?
        ));
    }
    after.flat =
        one_shape(kernel, flat.solids)?.ok_or_else(|| not_told_apart(ctx, pair, changed))?;
    Ok(Some(after))
}

/// The flat board `now` against the pair's: the pair with the wood that went
/// or came since taken to its bent board and among its pieces and wedges.
/// None when it is the same wood.
fn bend_again<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    now: &K::Shape,
    changed: &Changed<'_>,
) -> Result<Option<BoardPair<K::Shape>>, String> {
    let Some(found) = differences(ctx, pair, &pair.flat, now, changed)? else {
        return Ok(None);
    };
    let kernel = ctx.kernel;
    let back = motions_back(pair);
    let overlap = overlap(kernel, &pair.pieces, &pair.wedges, &pair.bent)?;
    let mut after = pair.clone();

    // The wood gone, out of each piece it was in, there.
    let mut gone: Vec<Vec<K::Shape>> = vec![Vec::new(); pair.pieces.len()];
    for solid in &found.removed {
        let mut parts = Vec::new();
        for (k, piece) in after.pieces.iter_mut().enumerate() {
            let there = moved(kernel, solid, &pair.transforms[k])?;
            for part in take(kernel, piece, &there)? {
                parts.push(moved(kernel, &part, &back[k])?);
                gone[k].push(part);
            }
        }
        if parts.is_empty() || !all_found(kernel, solid, &parts)? {
            return Err(not_told_apart(ctx, pair, changed));
        }
    }
    // And what it was the section of, out of the wedges.
    let mut wedges_lose = Vec::new();
    for k in 0..pair.wedges.len() {
        for section in sections_gone(ctx, &after, &gone, &back, k)? {
            wedges_lose.extend(
                take(kernel, &mut after.wedges[k], &section)?
                    .into_iter()
                    .map(|part| (pair.pieces.len() + k, part)),
            );
        }
    }
    let mut gone: Vec<(usize, K::Shape)> = gone
        .into_iter()
        .enumerate()
        .flat_map(|(k, parts)| parts.into_iter().map(move |part| (k, part)))
        .chain(wedges_lose)
        .collect();
    if overlap {
        let parts = [&after.pieces[..], &after.wedges[..]].concat();
        gone = held_by_no_other(kernel, gone, &parts)?;
    }
    let mut bent = Side::new(kernel, &pair.bent)?;
    bent.cut(ctx, gone)?;

    // The wood added, in the pieces it was joined to, with its sections
    // between them turned.
    for lump in &found.added {
        let mut sides: Vec<Vec<K::Shape>> = vec![Vec::new(); pair.pieces.len()];
        for (k, part) in parted(ctx, &after, lump, changed)? {
            sides[k].push(moved(kernel, &part, &pair.transforms[k])?);
        }
        let mut parts = sides.concat();
        for k in 0..pair.wedges.len() {
            let sections = sections_new(ctx, &after, &sides, &back, k)?;
            parts.extend(sections.iter().cloned());
            after.wedges[k].extend(sections);
        }
        for (piece, side) in after.pieces.iter_mut().zip(sides) {
            piece.extend(side);
        }
        if bent.join_parts(ctx, parts)? {
            let message = format!(
                "the wood {} added overlaps the board once it is bent",
                made_by(ctx, pair, &pair.flat, lump, changed)?
            );
            ctx.warn(message);
        }
    }
    if !bent.balances(kernel)? {
        return Err(not_told_apart(ctx, pair, changed));
    }
    if solid_count(kernel, now)?.is_some_and(|flat| bent.solids.len() > flat) {
        return Err(falls_apart(ctx, bent.solids, changed)?);
    }
    after.bent =
        one_shape(kernel, bent.solids)?.ok_or_else(|| not_told_apart(ctx, pair, changed))?;
    Ok(Some(after))
}

/// What the wedge at hinge `k` loses when the pieces on both sides of it
/// lost `gone` (as it lies on the bent board; `after` has the pieces without
/// it): the turned sections of the wood gone on both sides. A cut that only
/// comes to the hinge's plane from one side leaves the wedge to the other,
/// unless there is no wood on that side.
fn sections_gone<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    after: &BoardPair<K::Shape>,
    gone: &[Vec<K::Shape>],
    back: &[Transform],
    k: usize,
) -> Result<Vec<K::Shape>, String> {
    if after.wedges[k].is_empty() {
        return Ok(Vec::new());
    }
    let Some(fold) = Fold::of(ctx, after, k) else {
        return Ok(Vec::new());
    };
    let mut before = fold.sections(ctx, &gone[k], &back[k])?;
    let mut past = fold.sections(ctx, &gone[k + 1], &back[k + 1])?;
    let mut lost = shared(ctx.kernel, &mut before, &past)?;
    take_own(ctx.kernel, &mut past, &lost)?;
    before.append(&mut past);
    if !before.is_empty() {
        for side in [k, k + 1] {
            for section in fold.sections(ctx, &after.pieces[side], &back[side])? {
                take(ctx.kernel, &mut before, &section)?;
            }
        }
        lost.append(&mut before);
    }
    Ok(lost)
}

/// What the wedge at hinge `k` gains when the pieces on both sides of it get
/// the wood `sides` (as it lies on the bent board; `after` has the pieces
/// without it): the turned sections of the wood on both sides, where one of
/// them is new, but for what of them the wedge has already.
fn sections_new<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    after: &BoardPair<K::Shape>,
    sides: &[Vec<K::Shape>],
    back: &[Transform],
    k: usize,
) -> Result<Vec<K::Shape>, String> {
    let Some(fold) = Fold::of(ctx, after, k) else {
        return Ok(Vec::new());
    };
    let kernel = ctx.kernel;
    let mut before = fold.sections(ctx, &sides[k], &back[k])?;
    let mut past = fold.sections(ctx, &sides[k + 1], &back[k + 1])?;
    let mut new = shared(kernel, &mut before, &past)?;
    take_own(kernel, &mut past, &new)?;
    for (side, one) in [(k + 1, &mut before), (k, &mut past)] {
        if !one.is_empty() {
            let there = fold.sections(ctx, &after.pieces[side], &back[side])?;
            new.extend(shared(kernel, one, &there)?);
        }
    }
    // (A window cut beside the hinge left the wedge to the other side.)
    for wedge in &after.wedges[k] {
        take(kernel, &mut new, wedge)?;
    }
    Ok(new)
}

/// Takes `own`, wood that is all part of `shapes`, out of them. Most often it
/// is all they are, which their volumes tell.
fn take_own<K: Kernel>(
    kernel: &K,
    shapes: &mut Vec<K::Shape>,
    own: &[K::Shape],
) -> Result<(), String> {
    let volumes = volume_of(kernel, shapes)?.zip(volume_of(kernel, own)?);
    if volumes.is_some_and(|(all, own)| own > all - NOISE) {
        shapes.clear();
        return Ok(());
    }
    for part in own {
        take(kernel, shapes, part)?;
    }
    Ok(())
}

/// Takes the wood that `a` has in common with `b` out of it, and gives it.
fn shared<K: Kernel>(
    kernel: &K,
    a: &mut Vec<K::Shape>,
    b: &[K::Shape],
) -> Result<Vec<K::Shape>, String> {
    let mut shared = Vec::new();
    for shape in b {
        shared.extend(take(kernel, a, shape)?);
    }
    Ok(shared)
}

/// Each segment's motion from the bent board to the flat one.
fn motions_back<S>(pair: &BoardPair<S>) -> Vec<Transform> {
    let back = |by: &Transform| by.inverse_rigid().expect("a segment's motion is rigid");
    pair.transforms.iter().map(back).collect()
}

fn moved<K: Kernel>(kernel: &K, shape: &K::Shape, by: &Transform) -> Result<K::Shape, String> {
    kernel.move_shape(shape, by, None).map_err(kernel_error)
}

pub(super) fn all_moved<K: Kernel>(
    kernel: &K,
    shapes: &[K::Shape],
    by: &Transform,
) -> Result<Vec<K::Shape>, String> {
    shapes
        .iter()
        .map(|shape| moved(kernel, shape, by))
        .collect()
}

/// Whether `parts`, what the pieces and the wedges had of `solid`, are all
/// of it. A kernel that does not measure cannot tell.
fn all_found<K: Kernel>(kernel: &K, solid: &K::Shape, parts: &[K::Shape]) -> Result<bool, String> {
    let (Some(found), Some(whole)) = (volume_of(kernel, parts)?, volume(kernel, solid)?) else {
        return Ok(true);
    };
    if found <= whole + tolerance(whole) {
        return Ok(found >= whole - tolerance(whole));
    }
    // Pieces overlap in a bend about the board's far face: their wood
    // counted twice would hide wood that none of them had.
    let mut left = vec![solid.clone()];
    for part in parts {
        let mut rest = Vec::new();
        for shape in &left {
            rest.extend(less(kernel, shape, part)?);
        }
        left = rest;
    }
    Ok(volume_of(kernel, &left)?.is_none_or(|left| left <= tolerance(whole)))
}

/// The wood by which one shape of a board differs from what it was, as
/// solids.
struct Differences<S> {
    removed: Vec<S>,
    added: Vec<S>,
}

/// What became of the board of `pair` between `before`, one of its two
/// sides, and `now`, that side as it is now; None when it is the same wood.
/// Refused when the volumes do not add up: then the kernel lost some of it.
fn differences<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    before: &K::Shape,
    now: &K::Shape,
    changed: &Changed<'_>,
) -> Result<Option<Differences<K::Shape>>, String> {
    let kernel = ctx.kernel;
    let found = Differences {
        removed: less(kernel, before, now)?,
        added: less(kernel, now, before)?,
    };
    if let (Some(was), Some(is), Some(removed), Some(added)) = (
        volume(kernel, before)?,
        volume(kernel, now)?,
        volume_of(kernel, &found.removed)?,
        volume_of(kernel, &found.added)?,
    ) {
        if (was - removed + added - is).abs() > tolerance(was) {
            return Err(not_told_apart(ctx, pair, changed));
        }
        if removed > was - tolerance(was) {
            // A block that was joined to the board and then cut off it can
            // be what keeps the body.
            return Err(format!(
                "{} has none of the wood of the board {} bent",
                changed.board,
                ctx.feature_name(pair.bend_board)
            ));
        }
    }
    let same = found.removed.is_empty() && found.added.is_empty();
    Ok((!same).then_some(found))
}

/// How far the volumes of the parts may be off that of the whole (mm³). The
/// kernel measures cuts with spheres, tori and helices to 5e-11 of the
/// board; the constant is for the slivers that are no wood ([`NOISE`]) and
/// for imported boards whose faces meet only within the file's tolerance
/// (0.08 mm³ measured). On the largest sheet that is still far less than the
/// smallest hole.
pub(super) fn tolerance(volume: f64) -> f64 {
    1e-9 * volume + 0.1
}

fn not_told_apart<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    changed: &Changed<'_>,
) -> String {
    format!(
        "the changes made to {} since {} cannot be told apart",
        changed.board,
        ctx.feature_name(pair.bend_board)
    )
}

/// The volume; None from a kernel that does not measure.
pub(super) fn volume<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<Option<f64>, String> {
    match kernel.mass_properties(shape) {
        Ok(properties) => Ok(Some(properties.volume)),
        Err(KernelError::Unsupported(_)) => Ok(None),
        Err(error) => Err(kernel_error(error)),
    }
}

/// The volume of several shapes, as [`volume`].
pub(super) fn volume_of<K: Kernel>(kernel: &K, shapes: &[K::Shape]) -> Result<Option<f64>, String> {
    let mut total = Some(0.0);
    for shape in shapes {
        let volume = volume(kernel, shape)?;
        total = total.zip(volume).map(|(total, volume)| total + volume);
    }
    Ok(total)
}

/// The number of solids; None from a kernel that does not count them.
fn solid_count<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<Option<usize>, String> {
    match kernel.solid_count(shape) {
        Ok(count) => Ok(Some(count)),
        Err(KernelError::Unsupported(_)) => Ok(None),
        Err(error) => Err(kernel_error(error)),
    }
}

/// The solids of the shapes, without those that are no wood ([`NOISE`]).
pub(super) fn wood<K: Kernel>(
    kernel: &K,
    shapes: impl IntoIterator<Item = K::Shape>,
) -> Result<Vec<K::Shape>, String> {
    let mut solids = Vec::new();
    for shape in shapes {
        for solid in kernel.solids(&shape).map_err(kernel_error)? {
            if volume(kernel, &solid)?.is_none_or(|volume| volume > NOISE) {
                solids.push(solid);
            }
        }
    }
    Ok(solids)
}

/// `whole` without the wood it has in common with `other`.
fn less<K: Kernel>(
    kernel: &K,
    whole: &K::Shape,
    other: &K::Shape,
) -> Result<Vec<K::Shape>, String> {
    let cut = kernel
        .boolean(BooleanOp::Cut, &[whole], other)
        .map_err(kernel_error)?;
    if !cut.touched[0] {
        // They have none in common.
        return wood(kernel, [whole.clone()]);
    }
    wood(kernel, cut.pieces.into_iter().map(|piece| piece.shape))
}

/// The wood `whole` has in common with `other`.
pub(super) fn common<K: Kernel>(
    kernel: &K,
    whole: &K::Shape,
    other: &K::Shape,
) -> Result<Vec<K::Shape>, String> {
    Ok(divided(kernel, whole, other)?.0)
}

/// The wood `whole` has in common with `other`, and what is left of it
/// without that. The kernel can answer that two shapes have none in common
/// although they have, with no error: what it gives counts only when it and
/// what a cut leaves are all of `whole`. If not, it is asked the other way
/// round, and refused when that is no better. A kernel that does not measure
/// is believed.
#[allow(clippy::type_complexity)]
fn divided<K: Kernel>(
    kernel: &K,
    whole: &K::Shape,
    other: &K::Shape,
) -> Result<(Vec<K::Shape>, Vec<K::Shape>), String> {
    if !boxes_meet(kernel, whole, other)? {
        return Ok((Vec::new(), vec![whole.clone()]));
    }
    let Some(all) = volume(kernel, whole)? else {
        let common = intersection(kernel, whole, other)?;
        let left = if common.is_empty() {
            vec![whole.clone()]
        } else {
            less(kernel, whole, other)?
        };
        return Ok((common, left));
    };
    let left = less(kernel, whole, other)?;
    let rest = volume_of(kernel, &left)?.unwrap_or_default();
    let common = either_way(
        |turned| {
            let (a, b) = if turned {
                (other, whole)
            } else {
                (whole, other)
            };
            intersection(kernel, a, b)
        },
        |common| {
            let found = volume_of(kernel, common)?.unwrap_or_default();
            Ok((found + rest - all).abs() <= tolerance(all))
        },
    )?;
    if common.is_empty() {
        return Ok((common, vec![whole.clone()]));
    }
    Ok((common, left))
}

/// What the kernel answers to an intersection asked one way round or, when
/// that does not fit what else is known of the shapes, turned round; refused
/// when neither does.
pub(super) fn either_way<T>(
    ask: impl Fn(bool) -> Result<T, String>,
    fits: impl Fn(&T) -> Result<bool, String>,
) -> Result<T, String> {
    let mut why = None;
    for turned in [false, true] {
        match ask(turned) {
            Ok(answer) if fits(&answer)? => return Ok(answer),
            Ok(_) => {}
            Err(error) => why = why.or(Some(error)),
        }
    }
    Err(why.unwrap_or_else(|| {
        "the wood two parts of the board have in common cannot be told apart".to_owned()
    }))
}

/// The wood `a` and `b` have in common as the kernel answers it, not checked
/// ([`divided`]).
pub(super) fn intersection<K: Kernel>(
    kernel: &K,
    a: &K::Shape,
    b: &K::Shape,
) -> Result<Vec<K::Shape>, String> {
    if !boxes_meet(kernel, a, b)? {
        return Ok(Vec::new());
    }
    let common = kernel
        .boolean(BooleanOp::Intersect, &[a], b)
        .map_err(kernel_error)?;
    wood(kernel, common.pieces.into_iter().map(|piece| piece.shape))
}

/// Takes what `solid` has in common with a part of the board out of the
/// part's shapes, and gives it.
pub(super) fn take<K: Kernel>(
    kernel: &K,
    part: &mut Vec<K::Shape>,
    solid: &K::Shape,
) -> Result<Vec<K::Shape>, String> {
    let mut taken = Vec::new();
    let mut left = Vec::with_capacity(part.len());
    for shape in part.drain(..) {
        let (common, rest) = divided(kernel, &shape, solid)?;
        taken.extend(common);
        left.extend(rest);
    }
    *part = left;
    Ok(taken)
}

/// Whether the shapes' boxes meet: those of shapes that touch do. A kernel
/// without boxes cannot tell them apart.
fn boxes_meet<K: Kernel>(kernel: &K, a: &K::Shape, b: &K::Shape) -> Result<bool, String> {
    let bounds = |shape: &K::Shape| -> Result<Option<BoundingBox>, String> {
        match kernel.enclosing_box(shape) {
            Ok(bounds) => Ok(bounds),
            Err(KernelError::Unsupported(_)) => Ok(None),
            Err(error) => Err(kernel_error(error)),
        }
    };
    Ok(match (bounds(a)?, bounds(b)?) {
        (Some(a), Some(b)) => a.overlaps(&b, APART),
        _ => true,
    })
}

/// Whether the two solids are one when united: they share a face, not only
/// an edge. A kernel that does not count solids goes by their boxes.
fn joined<K: Kernel>(kernel: &K, a: &K::Shape, b: &K::Shape) -> Result<bool, String> {
    if !boxes_meet(kernel, a, b)? {
        return Ok(false);
    }
    let united = kernel.unite(&[a, b]).map_err(kernel_error)?;
    Ok(solid_count(kernel, &united)?.is_none_or(|count| count == 1))
}

/// Several solids as one shape; None of none.
pub(super) fn one_shape<K: Kernel>(
    kernel: &K,
    mut solids: Vec<K::Shape>,
) -> Result<Option<K::Shape>, String> {
    if solids.len() < 2 {
        return Ok(solids.pop());
    }
    kernel.compound(&solids).map(Some).map_err(kernel_error)
}

/// The one piece of the bent board that `lump`, wood that was added to it,
/// is joined to. Wood on both sides of a bend, or on the wood stretched by
/// it, cannot be bent open.
fn owner<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    lump: &K::Shape,
    changed: &Changed<'_>,
) -> Result<usize, String> {
    let pieces = joined_to(ctx.kernel, &pair.pieces, |_| Ok(lump.clone()))?;
    let wedges = joined_to(ctx.kernel, &pair.wedges, |_| Ok(lump.clone()))?;
    let hinge = match (&pieces[..], &wedges[..]) {
        ([piece], []) => return Ok(*piece),
        ([], []) => return Err(not_told_apart(ctx, pair, changed)),
        (_, [wedge, ..]) => *wedge,
        // Between the first of them and the next.
        ([piece, ..], []) => *piece,
    };
    Err(across_the_bend(
        ctx, pair, &pair.bent, lump, hinge, changed,
    )?)
}

/// `lump`, wood that was added to the flat board, in the parts that move
/// with a piece each, by the piece's index, as they lie on the flat board.
/// Joined to one piece it goes whole with it, also past a hinge. Joined to
/// several it is split at the hinges between them; each part must then
/// belong to one piece ([`on_its_side`]).
fn parted<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    lump: &K::Shape,
    changed: &Changed<'_>,
) -> Result<Vec<(usize, K::Shape)>, String> {
    let kernel = ctx.kernel;
    let pieces_of = |part: &K::Shape| {
        joined_to(kernel, &pair.pieces, |k| {
            moved(kernel, part, &pair.transforms[k])
        })
    };
    let refused = |hinge: usize| across_the_bend(ctx, pair, &pair.flat, lump, hinge, changed);
    let (first, last) = match &pieces_of(lump)?[..] {
        [] => return Err(not_told_apart(ctx, pair, changed)),
        [piece] => return Ok(vec![(*piece, lump.clone())]),
        [first, .., last] => (*first, *last),
    };
    let mut parts = vec![lump.clone()];
    for k in first..last {
        parts = split_at(ctx, pair, k, parts)?;
    }
    if let (Some(whole), Some(parts)) = (volume(kernel, lump)?, volume_of(kernel, &parts)?)
        && (whole - parts).abs() > tolerance(whole)
    {
        return Err(not_told_apart(ctx, pair, changed));
    }
    let mut owned = Vec::with_capacity(parts.len());
    for part in parts {
        let pieces = pieces_of(&part)?;
        let piece = match pieces[..] {
            [] => return Err(refused(first)?),
            [piece] => piece,
            [before, ..] => match on_its_side(ctx, pair, &part, &pieces)? {
                Some(piece) => piece,
                None => return Err(refused(before)?),
            },
        };
        owned.push((piece, part));
    }
    // Two parts that hold together part at the hinge between their pieces,
    // each on its own side of it.
    for (i, (a, one)) in owned.iter().enumerate() {
        for (b, other) in &owned[i + 1..] {
            let ((k, before), (next, past)) = if a < b {
                ((*a, one), (*b, other))
            } else {
                ((*b, other), (*a, one))
            };
            if k == next || !joined(kernel, before, past)? {
                continue;
            }
            let fits = next == k + 1
                && beside(kernel, &pair.row, k, before)?.0[1] == 0.0
                && beside(kernel, &pair.row, k, past)?.0[0] == 0.0;
            if !fits {
                return Err(refused(k)?);
            }
        }
    }
    Ok(owned)
}

/// Which of `pieces`, those it is joined to, `part` of the flat board
/// belongs to: the one between whose hinges it lies, when it meets the others
/// only in the plane of the hinge between them. None when the bend would tear
/// it off another one, as off wood that goes with that one past the hinge.
fn on_its_side<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    part: &K::Shape,
    pieces: &[usize],
) -> Result<Option<usize>, String> {
    let kernel = ctx.kernel;
    let (Some(&first), Some(&last)) = (pieces.first(), pieces.last()) else {
        return Ok(None);
    };
    let mut own = None;
    for &k in pieces {
        let starts = k == first || beside(kernel, &pair.row, k - 1, part)?.0[0] == 0.0;
        if starts && (k == last || beside(kernel, &pair.row, k, part)?.0[1] == 0.0) {
            own = Some(k);
            break;
        }
    }
    let Some(own) = own else {
        return Ok(None);
    };
    let back = motions_back(pair);
    for &other in pieces.iter().filter(|other| **other != own) {
        if other.abs_diff(own) != 1 {
            return Ok(None);
        }
        // The other's wood on this side of the hinge, if it has any there.
        let hinge = other.min(own);
        let here = usize::from(own > other);
        for shape in all_moved(kernel, &pair.pieces[other], &back[other])? {
            if beside(kernel, &pair.row, hinge, &shape)?.0[here] == 0.0 {
                continue;
            }
            for over in split_at(ctx, pair, hinge, vec![shape])? {
                if beside(kernel, &pair.row, hinge, &over)?.0[here] > 0.0
                    && joined(kernel, &over, part)?
                {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some(own))
}

/// The indices of `parts` that a lump, where `at` puts it for each of them,
/// is joined to.
fn joined_to<K: Kernel>(
    kernel: &K,
    parts: &[Vec<K::Shape>],
    at: impl Fn(usize) -> Result<K::Shape, String>,
) -> Result<Vec<usize>, String> {
    let mut found = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let lump = at(k)?;
        for shape in part {
            if joined(kernel, shape, &lump)? {
                found.push(k);
                break;
            }
        }
    }
    Ok(found)
}

/// The refusal of `lump`, wood added to the side `before` of the pair across
/// the bend at `hinge`.
fn across_the_bend<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    before: &K::Shape,
    lump: &K::Shape,
    hinge: usize,
    changed: &Changed<'_>,
) -> Result<String, String> {
    Ok(format!(
        "{} joins wood across the bend of {}: join it to one side of the bend",
        made_by(ctx, pair, before, lump, changed)?,
        kerf_cuts(ctx, pair, hinge)
    ))
}

/// The name of the Kerf Cuts that hinge `k` belongs to.
fn kerf_cuts<K: Kernel>(ctx: &EvalContext<'_, K>, pair: &BoardPair<K::Shape>, k: usize) -> String {
    ctx.feature_name(pair.row.hinges[k].kerf_cuts)
}

/// The Kerf Cuts under whose kerf the flat board falls apart: at its hinge
/// no wood of the piece before it, laid flat by `back`, is joined to any of
/// the one after it. Where the board falls apart along another way, all of
/// them.
fn cut_through<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    back: &[Transform],
) -> Result<String, String> {
    let laid = |k: usize| all_moved(ctx.kernel, &pair.pieces[k], &back[k]);
    for k in 0..pair.row.hinges.len() {
        let (before, after) = (laid(k)?, laid(k + 1)?);
        let mut whole = before.is_empty() || after.is_empty();
        for a in &before {
            for b in &after {
                whole = whole || joined(ctx.kernel, a, b)?;
            }
        }
        if !whole {
            return Ok(kerf_cuts(ctx, pair, k));
        }
    }
    let mut names: Vec<String> = Vec::new();
    for k in 0..pair.row.hinges.len() {
        let name = kerf_cuts(ctx, pair, k);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names.join(" or "))
}

/// The refusal of a bent board in several `solids`: the largest is the
/// board, and the wood of another hangs on nothing. It is told by the first
/// feature that made a face of it, the one it was joined with: what cut it
/// loose came later.
fn falls_apart<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    solids: Vec<K::Shape>,
    changed: &Changed<'_>,
) -> Result<String, String> {
    let mut sized = Vec::with_capacity(solids.len());
    for solid in solids {
        sized.push((volume(ctx.kernel, &solid)?.unwrap_or_default(), solid));
    }
    sized.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let at = |uid: FeatureUid| ctx.env.history.iter().position(|result| result.uid == uid);
    let maker = match sized.get(1) {
        Some((_, loose)) => face_names(ctx.kernel, loose)?
            .into_iter()
            .flatten()
            .filter_map(|name| at(name.feature).map(|place| (place, name.feature)))
            .min(),
        None => None,
    };
    let wood = match maker {
        Some((_, uid)) => format!("the wood of {}", ctx.feature_name(uid)),
        None => "a part of it".to_owned(),
    };
    Ok(format!(
        "{} would fall apart once it is bent: {wood} is joined to nothing there",
        changed.board
    ))
}

/// The feature that made `change`, wood that went or came since the bend
/// or the last switch, for messages: the latest of those that changed the
/// board since that the change's faces name, faces the board had `before`
/// aside. Its faces can name none of them (a body that was combined with the
/// board gives them its own names): then the only one there is, else the
/// latest feature they name.
fn made_by<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    before: &K::Shape,
    change: &K::Shape,
    changed: &Changed<'_>,
) -> Result<String, String> {
    let mut named = features(ctx.kernel, change)?;
    for own in features(ctx.kernel, before)? {
        named.remove(&own);
    }
    let at = |uid: FeatureUid| ctx.env.history.iter().position(|result| result.uid == uid);
    let carried = at(pair.bend_board).max(changed.carried);
    let since: Vec<FeatureUid> = changed
        .by
        .iter()
        .filter(|change| Some(change.at) > carried)
        .map(|change| change.uid)
        .collect();
    let maker = since
        .iter()
        .rfind(|uid| named.contains(uid))
        .or(match &since[..] {
            [only] => Some(only),
            _ => None,
        })
        .copied()
        .or_else(|| named.into_iter().max_by_key(|uid| at(*uid)));
    Ok(match maker {
        Some(uid) => ctx.feature_name(uid),
        None => format!("a feature after {}", ctx.feature_name(pair.bend_board)),
    })
}

/// The features that the names of the shape's faces name.
fn features<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<BTreeSet<FeatureUid>, String> {
    let names = face_names(kernel, shape)?;
    Ok(names
        .iter()
        .flatten()
        .flat_map(FaceName::features)
        .collect())
}

/// The names of each of the shape's faces; none from a kernel without
/// faces.
pub(super) fn face_names<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Result<Vec<Vec<FaceName>>, String> {
    let names = match kernel.face_name_lists(shape) {
        Err(KernelError::Unsupported(_)) => match kernel.faces(shape) {
            Ok(faces) => faces.into_iter().map(|face| face.names).collect(),
            Err(KernelError::Unsupported(_)) => Vec::new(),
            Err(error) => return Err(kernel_error(error)),
        },
        names => names.map_err(kernel_error)?,
    };
    let parse = |names: &Vec<String>| names.iter().filter_map(|name| name.parse().ok()).collect();
    Ok(names.iter().map(parse).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::bend_board::hinges::tests::u_row;
    use crate::kernel::Curve3;
    use crate::test_support::def;
    use crate::testing::{MockKernel, MockShape};
    use crate::{Document, FeatureStatus};
    use serde_json::json;

    fn pair(uid: u64, flat: &'static str, bent: &'static str) -> BoardPair<&'static str> {
        BoardPair {
            bend_board: FeatureUid(uid),
            flat,
            bent,
            row: u_row(),
            transforms: Vec::new(),
            pieces: vec![vec!["piece"]],
            wedges: vec![Vec::new(), vec!["wedge"]],
            fixed: Fixed::default(),
            flat_is_shared: false,
        }
    }

    #[test]
    fn each_shape_of_the_pairs_is_held_once() {
        let held = |shape| -> Vec<&str> {
            let pairs = BoardPairs {
                pairs: vec![
                    pair(10, "flat", "once"),
                    BoardPair {
                        flat_is_shared: true,
                        ..pair(11, "once", "twice")
                    },
                ],
                shape,
            };
            pairs.shapes().copied().collect()
        };
        // The board flat, then bent: the shape the feature gives it is not
        // held here.
        assert_eq!(
            held(BoardShape::Flat),
            ["once", "piece", "wedge", "twice", "piece", "wedge"]
        );
        assert_eq!(
            held(BoardShape::Bent),
            ["flat", "once", "piece", "wedge", "piece", "wedge"]
        );
    }

    #[test]
    fn a_shared_board_is_moved_once() {
        let kernel = MockKernel::default();
        let shape = |name: &str| MockShape {
            history: name.to_owned(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        let pair = |flat: &str, bent: &str, flat_is_shared| BoardPair {
            bend_board: FeatureUid(10),
            flat: shape(flat),
            bent: shape(bent),
            row: u_row(),
            transforms: Vec::new(),
            pieces: Vec::new(),
            wedges: Vec::new(),
            fixed: Fixed::default(),
            flat_is_shared,
        };
        let pairs = BoardPairs {
            pairs: vec![pair("flat", "once", false), pair("once", "twice", true)],
            shape: BoardShape::Bent,
        };
        let by = Transform::translation([1.0, 0.0, 0.0]);
        let moved = pairs.moved(&kernel, &by, &[]).unwrap();
        assert_eq!(kernel.calls.borrow()["transform"], 3);
        assert!(moved.pairs[1].flat_is_shared);
        assert_eq!(moved.pairs[1].flat.history, moved.pairs[0].bent.history);
    }

    /// Whether the second of two Bend Boards' flat board is the first's
    /// bent one, with `between` added between the two.
    fn shared_after(between: Option<serde_json::Value>) -> bool {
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
        let mut doc = Document::new(kernel);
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
        let kerfs = [(100, "90 deg"), (700, "30 deg")].map(|(distance, angle)| {
            add(
                json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                       "from_face": "F1:side3", "distance": distance, "radius": 300,
                       "angle": angle, "kerf_width": 2, "min_thickness": 3}),
            )
        });
        let bend =
            |uid| json!({"type": "bend_board", "bends": [{"kerf_cuts": uid, "amount": 100}]});
        add(bend(kerfs[0]));
        if let Some(between) = between {
            add(between);
        }
        let later = add(bend(kerfs[1]));
        let pairs = doc.bend_board_pairs(later);
        assert_eq!(pairs.len(), 2);
        assert!(!pairs[0].flat_is_shared);
        pairs[1].flat_is_shared
    }

    /// A box of 10 x 10 from `x` on, as long as `length`.
    fn block(name: &str, x: f64, length: f64) -> MockShape {
        MockShape {
            history: name.to_owned(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: Some(BoundingBox {
                min: [x, 0.0, 0.0],
                max: [x + length, 10.0, 10.0],
            }),
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }

    #[test]
    fn an_intersection_is_believed_only_with_what_a_cut_leaves() {
        let kernel = MockKernel::default();
        kernel.box_booleans.set(true);
        kernel.measures.set(true);
        let (whole, other) = (block("whole", 0.0, 30.0), block("other", 20.0, 20.0));
        let volumes = |kernel: &MockKernel| {
            divided(kernel, &whole, &other).map(|(common, left)| {
                let volume = |shapes: &[MockShape]| volume_of(kernel, shapes).unwrap().unwrap();
                (volume(&common), volume(&left))
            })
        };
        assert_eq!(volumes(&kernel), Ok((1000.0, 2000.0)));
        // An empty answer that is wrong: asked the other way round.
        let empty = |kernel: &MockKernel, tool: &str| {
            kernel
                .intersect_empty_tools
                .borrow_mut()
                .insert(tool.to_owned());
        };
        empty(&kernel, "other");
        assert_eq!(volumes(&kernel), Ok((1000.0, 2000.0)));
        // Wrong both ways round: refused, not taken for none.
        empty(&kernel, "whole");
        assert_eq!(
            volumes(&kernel),
            Err("the wood two parts of the board have in common cannot be told apart".to_owned())
        );
        // Shapes that only touch have none, and the whole stays as it is.
        let beside = block("beside", 30.0, 5.0);
        let (common, left) = divided(&kernel, &whole, &beside).unwrap();
        assert!(common.is_empty());
        assert_eq!(left, vec![whole.clone()]);
    }

    #[test]
    fn a_kernel_error_is_told_when_no_answer_fits() {
        let kernel = MockKernel::default();
        kernel.box_booleans.set(true);
        kernel.measures.set(true);
        let (whole, other) = (block("whole", 0.0, 30.0), block("other", 20.0, 20.0));
        let tools = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        *kernel.intersect_empty_tools.borrow_mut() = tools(&["other"]);
        *kernel.boolean_fail_tools.borrow_mut() = tools(&["whole"]);
        let error = divided(&kernel, &whole, &other).unwrap_err();
        assert!(error.contains("tool Boolean failed"), "{error}");
    }

    #[test]
    fn the_board_is_shared_only_while_nothing_changes_it() {
        assert!(shared_after(None));
        assert!(!shared_after(Some(
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                   "corner": [10, 10], "length": 20, "width": 20, "height": 20,
                   "operation": "cut"})
        )));
    }
}
