// SPDX-License-Identifier: MIT
//! The wood under the kerfs of a Kerf Cuts as the board is by the time it is
//! bent. The Kerf Cuts measured it on the board it cut; a notch or a window
//! cut later takes some of it away, and a kerf then ends there for the
//! hinges beside it ([`carry`]) and is looked for in what is left ([`left`]).
//! Wood added later never counts: no kerf was cut into it.

use super::super::EvalContext;
use super::super::board_state::{
    BoardChange, BoardStep, Carried, StepKind, board_now, carry_frame, check_same_board,
};
use super::super::kerf_cuts::{KerfCutsOutput, stretches, under_the_kerf};
use super::hinges::{BendInput, kerf_lines};
use super::pairs::{self, BoardPairs};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, unit};

/// A board that a Bend Board is to bend.
pub(super) struct Board<'a> {
    pub body: BodyUid,
    /// The body's name.
    pub label: &'a str,
    pub steps: &'a [BoardStep],
    /// What changed it besides its steps.
    pub changes: &'a [BoardChange],
}

/// Of each kerf of the bend, lying at `frame` on `board`, the wood under it
/// that is still there. All it had where none is left, or where the kernel
/// cannot tell.
pub(super) fn left<K: Kernel>(
    kernel: &K,
    board: &K::Shape,
    bend: &BendInput,
    output: &KerfCutsOutput,
    frame: SketchFrame,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let bend = BendInput {
        frame,
        ..bend.clone()
    };
    let (along, half, lines) = kerf_lines(&bend);
    let deep = under_the_kerf(&output.layout, output.thickness);
    let beside = unit(frame.x_axis).unwrap_or(frame.x_axis);
    let mut wood = Vec::with_capacity(bend.wood.len());
    for (had, line) in bend.wood.iter().zip(lines) {
        let at = add_scaled(line, frame.y_axis, deep);
        let now = stretches(kernel, board, at, (along, beside), half)?;
        let still = shared(had, &now);
        wood.push(if still.is_empty() { had.clone() } else { still });
    }
    Ok(wood)
}

/// Where both `a` and `b` have wood.
pub(in super::super) fn shared(a: &[[f64; 2]], b: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut both = Vec::new();
    for [from, to] in a {
        for other in b {
            let stretch = [from.max(other[0]), to.min(other[1])];
            if stretch[1] - stretch[0] > LEAST {
                both.push(stretch);
            }
        }
    }
    both
}

/// A shorter stretch along a kerf is no wood (mm).
const LEAST: f64 = 0.01;

/// The bend's frame carried from where its Kerf Cuts cut it, at `since` in
/// the timeline, to the board as it is now ([`carry_frame`]). Where its kerfs
/// cross an earlier bend as they were cut, but the board was changed since,
/// they count as far as the wood they had left right before the first step
/// that bent or opened the board after them; and where it was changed while
/// it was bent, as it would be were it flattened now. The bend keeps the
/// wood it was carried by.
pub(super) fn carry<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    board: &Board<'_>,
    bend: &mut BendInput,
    output: &KerfCutsOutput,
    since: usize,
) -> Result<Carried, String> {
    let steps = board.steps;
    let refused = match carry_frame(bend, since, steps) {
        Ok(carried) => return Ok(carried),
        Err(refused) => refused,
    };
    let bends = |step: &&BoardStep| !matches!(step.kind, StepKind::Move(_));
    let first = steps.iter().filter(bends).find(|step| step.at > since);
    let changed = |after: usize| board.changes.iter().any(|change| change.at > after);
    let Some(first) = first.filter(|_| changed(since)) else {
        return Err(refused);
    };
    // The kept boards were moved along with the board.
    let frame = moved_since(steps, since).apply_frame(&bend.frame);
    let mut try_on =
        |kernel: &K, pairs: &BoardPairs<K::Shape>| -> Result<Option<Carried>, String> {
            let Some(shape) = right_before(first, steps, pairs) else {
                return Ok(None);
            };
            let shorter = BendInput {
                wood: left(kernel, shape, bend, output, frame)?,
                ..bend.clone()
            };
            let carried = carry_frame(&shorter, since, steps).ok();
            if carried.is_some() {
                *bend = shorter;
            }
            Ok(carried)
        };
    let (kept, _) = pairs::before(ctx, board.body, steps)?;
    if let Some(carried) = try_on(ctx.kernel, &kept)? {
        return Ok(carried);
    }
    // (The board is bent now: a flattened one is not bent further.)
    if !changed(first.at) {
        return Err(refused);
    }
    // One scaled since, say, has no flat side any more, notched or not.
    if let Err(why) = check_same_board(board.label, steps, board.changes) {
        return Err(format!("{refused}: {why}"));
    }
    let shape = ctx.surface_body(board.body)?;
    let warnings = ctx.warnings.len();
    let flattened = pairs::flattened(ctx, board.body, board.label, steps, board.changes, shape);
    // They are of a Flatten Board that is not made.
    ctx.warnings.truncate(warnings);
    match flattened {
        Ok(pairs) => try_on(ctx.kernel, &pairs)?.ok_or(refused),
        Err(why) => Err(format!(
            "{refused}: a notch where they end has to be cut before the board is bent, as it cannot be laid flat now: {why}"
        )),
    }
}

/// The moves of the board after `since`, as one.
fn moved_since(steps: &[BoardStep], since: usize) -> Transform {
    steps
        .iter()
        .filter(|step| step.at > since)
        .fold(Transform::IDENTITY, |moved, step| match &step.kind {
            StepKind::Move(by) => by.after(&moved),
            _ => moved,
        })
}

/// The board as it was right before the step `first`, a bend or a switch, at
/// its place now, with what was carried to it since.
fn right_before<'p, S>(
    first: &BoardStep,
    steps: &[BoardStep],
    pairs: &'p BoardPairs<S>,
) -> Option<&'p S> {
    let of = |uid| pairs.pairs.iter().find(|pair| pair.bend_board == uid);
    match first.kind {
        StepKind::Bend(_) => of(first.uid).map(|pair| &pair.flat),
        StepKind::BendAgain => pairs.pairs.first().map(|pair| &pair.flat),
        StepKind::Flatten => {
            let before: Vec<BoardStep> = steps
                .iter()
                .filter(|step| step.at < first.at)
                .cloned()
                .collect();
            let bent_by = board_now(&before).bends.last()?.uid;
            of(bent_by).map(|pair| &pair.bent)
        }
        StepKind::Move(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_wood_that_was_there_counts() {
        // A window in the first stretch, a notch that takes the second, and
        // wood added past the end.
        let had = [[-300.0, 100.0], [150.0, 200.0]];
        let now = [[-300.0, -50.0], [50.0, 100.0], [199.995, 400.0]];
        assert_eq!(shared(&had, &now), [[-300.0, -50.0], [50.0, 100.0]]);
        assert!(shared(&had, &[]).is_empty());
    }
}
