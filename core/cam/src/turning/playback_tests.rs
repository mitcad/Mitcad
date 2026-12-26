// SPDX-License-Identifier: MIT
//! The turning playback: a seek anywhere, forwards or back, gives the
//! stock of a straight run to that place, and the end is the turning
//! simulation's; the move in flight; the programs it does not take yet.

use super::*;
use crate::playback::DEFAULT_BUDGET;
use crate::turning::stock::simulate_turning;
use crate::turning::tests::{shaft, shaft_program};

/// The stock after `done` moves, cut one move at a time from the start.
fn straight(playback: &TurnPlayback, done: usize) -> TurnStock {
    let mut stock = playback.initial().clone();
    for index in 0..done {
        playback.keys.cuts.cut(&mut stock, index);
    }
    stock
}

#[test]
fn a_seek_anywhere_gives_the_straight_runs_stock_and_the_end_the_simulations() {
    let part = shaft();
    let program = shaft_program(&part);
    let mut playback =
        TurnPlayback::build(&part, &program, -60.0, 0.05, DEFAULT_BUDGET, |_, _| true).unwrap();
    let total = playback.moves();
    assert_eq!(
        total,
        program
            .operations
            .iter()
            .map(|o| o.path.moves.len())
            .sum::<usize>()
    );
    assert!(playback.keyframes().0 > 0, "{:?}", playback.keyframes());
    let sim = simulate_turning(&part, &program, -60.0, 0.05, 0.01);
    assert!(
        *playback.end() == sim.stock,
        "the end is the simulation's stock"
    );
    assert_eq!(playback.rapid_cuts.len(), sim.rapid_cuts.len());
    let order = [0, 7, 3, total / 2, 40, total, 1, total - 1, 33, 34, 0, 65];
    for done in order {
        let done = done.min(total);
        let want = straight(&playback, done);
        assert!(*playback.seek(done) == want, "after {done} moves");
    }
}

#[test]
fn the_keyframes_stay_within_their_budget() {
    let part = shaft();
    let program = shaft_program(&part);
    let full =
        TurnPlayback::build(&part, &program, -60.0, 0.05, DEFAULT_BUDGET, |_, _| true).unwrap();
    let one = full.keyframe_bytes() / full.keyframes().0.max(1);
    let mut small =
        TurnPlayback::build(&part, &program, -60.0, 0.05, one * 2, |_, _| true).unwrap();
    assert!(small.keyframe_bytes() <= one * 2);
    let total = small.moves();
    for done in [total, 20, 90, 5] {
        let done = done.min(total);
        let want = straight(&small, done);
        assert!(*small.seek(done) == want, "after {done} moves");
    }
}

#[test]
fn the_move_in_flight_is_cut_to_its_share() {
    let part = shaft();
    let program = shaft_program(&part);
    let mut playback =
        TurnPlayback::build(&part, &program, -60.0, 0.05, DEFAULT_BUDGET, |_, _| true).unwrap();
    // The first cutting move (an operation's second): none of it, half,
    // all of it.
    let index = 1;
    let (none, tip0) = playback.seek_partial(index, 0.0);
    assert!(none == straight(&playback, index));
    let (all, tip1) = playback.seek_partial(index, 1.0);
    assert!(all == straight(&playback, index + 1));
    let (half, tip) = playback.seek_partial(index, 0.5);
    let mid = [(tip0[0] + tip1[0]) / 2.0, 0.0, (tip0[2] + tip1[2]) / 2.0];
    assert!(
        (tip[0] - mid[0]).abs() < 1e-6 && (tip[2] - mid[2]).abs() < 1e-6,
        "{tip:?} {mid:?}"
    );
    assert_eq!(tip[1], 0.0);
    // Between the stock before and after the move.
    let removed = |s: &TurnStock| -> f64 {
        s.outer
            .iter()
            .zip(&s.inner)
            .map(|(o, i)| (o - i).max(0.0))
            .sum()
    };
    assert!(removed(&half) <= removed(&none) && removed(&half) >= removed(&all));
    // After the last move: where it ended.
    let total = playback.moves();
    let (_, end) = playback.seek_partial(total, 0.0);
    let last = program
        .operations
        .last()
        .unwrap()
        .path
        .moves
        .last()
        .unwrap()
        .to();
    assert_eq!(end, [last[0], 0.0, last[1]]);
}

#[test]
fn live_tools_and_the_sub_spindle_wait_for_mill_turn() {
    let part = shaft();
    let mut program = shaft_program(&part);
    assert!(two_axis(&program).is_ok());
    program.operations[2].sub = true;
    assert!(two_axis(&program).unwrap_err().contains("sub-spindle"));
    let live = crate::turning::live_tests::flange_program();
    let first = live.operations.iter().find(|o| o.live.is_some()).unwrap();
    assert_eq!(
        two_axis(&live).unwrap_err(),
        format!(
            "{}: the player takes turning in X and Z for now; live tools come with mill-turn.",
            first.name
        )
    );
}

#[test]
fn a_stopped_build_keeps_nothing() {
    let part = shaft();
    let program = shaft_program(&part);
    assert!(
        TurnPlayback::build(&part, &program, -60.0, 0.05, DEFAULT_BUDGET, |done, _| done
            < 5)
        .is_err()
    );
}

#[test]
fn a_selection_from_the_stock_the_earlier_operations_leave_ends_as_the_whole_program() {
    // The finishes chosen (every other operation from the second, up to
    // the last): the ones left out before the last of them cut quietly
    // first, then the selection played; the end is the whole program's,
    // as Post takes a selection (the left-out operations have cut).
    let part = shaft();
    let program = shaft_program(&part);
    let n = program.operations.len();
    let chosen: Vec<usize> = (1..n).step_by(2).chain(std::iter::once(n - 1)).collect();
    let pick = |keep: &dyn Fn(usize) -> bool| {
        let mut p = program.clone();
        p.operations = program
            .operations
            .iter()
            .enumerate()
            .filter(|(i, _)| keep(*i))
            .map(|(_, o)| o.clone())
            .collect();
        p
    };
    let selection = pick(&|i| chosen.contains(&i));
    let earlier = pick(&|i| !chosen.contains(&i));
    let mut stock = TurnStock::new(&part, -60.0, 0.05);
    cut_program(&earlier, &mut stock, 0.05, |_, _| true).unwrap();
    let played =
        TurnPlayback::build_from(stock, &selection, 0.05, DEFAULT_BUDGET, |_, _| true).unwrap();
    let whole = simulate_turning(&part, &program, -60.0, 0.05, 0.01);
    assert!(*played.end() == whole.stock, "the whole program's end");
    // From the bar: the left-out roughing is not there.
    let raw =
        TurnPlayback::build(&part, &selection, -60.0, 0.05, DEFAULT_BUDGET, |_, _| true).unwrap();
    assert!(*raw.end() != whole.stock);
}
