// SPDX-License-Identifier: MIT
//! Pieces cut free (mitcad#7308): a 50 x 60 rectangle cut out of a sheet
//! 10 mm thick with and without tabs, short of the bottom, by the second of
//! two operations and before the program, at the stock's edge, in copies of
//! the stock, and pieces too small to tell of.

use super::*;
use crate::machine::Bounds;
use crate::program::{Coolant, ProgramOp, SpindleDirection};
use crate::stock::{MAX_NODES, finest_step, simulate};
use crate::tool::Tool;
use crate::toolpath::{Move, P3, Toolpath};

/// Once round the outside of the rectangle from `min` to `max` with a 6 mm
/// end mill at `z`; with `tab`, over it at that height for 12 mm in the
/// middle of the two sides along X.
fn round(name: &str, min: [f64; 2], max: [f64; 2], z: f64, tab: Option<f64>) -> ProgramOp {
    let r = 3.0;
    let line = |x: f64, y: f64, z: f64| Move::Line {
        to: [x, y, z],
        feed: 600.0,
    };
    let (x0, y0, x1, y1) = (min[0] - r, min[1] - r, max[0] + r, max[1] + r);
    let middle = (x0 + x1) / 2.0;
    let mut moves = vec![Move::Rapid { to: [x0, y0, 5.0] }, line(x0, y0, z)];
    // A side along X from `from` to `to`, then the one along Y after it.
    for (from, to, y, next) in [(x0, x1, y0, y1), (x1, x0, y1, y0)] {
        if let Some(top) = tab {
            let half = 6.0 * (to - from).signum();
            moves.extend([
                line(middle - half, y, z),
                line(middle - half, y, top),
                line(middle + half, y, top),
                line(middle + half, y, z),
            ]);
        }
        moves.extend([line(to, y, z), line(to, next, z)]);
    }
    moves.push(Move::Rapid { to: [x0, y0, 5.0] });
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: Tool::flat_end_mill(1, 2.0 * r),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves,
            cycles: Vec::new(),
            dwells: Vec::new(),
        },
        notes: String::new(),
    }
}

fn program(operations: Vec<ProgramOp>) -> Program {
    let mut p = Program::new("Test", 15.0);
    p.operations = operations;
    p
}

/// The stock of a program: a sheet from Z -10 to 0.
fn sheet(p: &Program, size: [f64; 2]) -> HeightMap {
    let (min, max): (P3, P3) = ([0.0, 0.0, -10.0], [size[0], size[1], 0.0]);
    HeightMap::of_box(&Bounds { min, max }, finest_step(p), MAX_NODES)
}

/// The pieces `p` cuts free of `initial`, named as Simulate names them.
fn found(p: &Program, initial: &HeightMap) -> Vec<LoosePiece> {
    let mut cut_away = CutAway::new(initial);
    let sim = simulate(p, initial.clone(), None, |at, map| {
        if at.move_index + 1 == p.operations[at.operation].toolpath.moves.len() {
            cut_away.after(at.operation, map);
        }
    });
    let mut pieces = loose_pieces(initial, &sim.stock, MIN_LOOSE_AREA);
    cut_away.name(initial, p, &mut pieces);
    pieces
}

const SHEET: [f64; 2] = [130.0, 181.0];
const LOW: [f64; 2] = [40.0, 60.0];
const HIGH: [f64; 2] = [90.0, 120.0];

#[test]
fn a_rectangle_cut_through_without_tabs_is_one_loose_piece() {
    let p = program(vec![round("Contour 1", LOW, HIGH, -10.0, None)]);
    let initial = sheet(&p, SHEET);
    let pieces = found(&p, &initial);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    let piece = &pieces[0];
    let step = initial.grid.step;
    for (k, (size, at)) in [(50.0, 65.0), (60.0, 90.0)].into_iter().enumerate() {
        assert!((piece.size[k] - size).abs() <= step[k], "{piece:?}");
        assert!((piece.at[k] - at).abs() <= step[k], "{piece:?}");
    }
    assert!((piece.area - 3000.0).abs() < 110.0 * step[0], "{piece:?}");
    assert_eq!(piece.operation, Some(0));
    assert_eq!(
        piece.message,
        "Contour 1 cuts free a piece of 50 × 60 mm at X65 Y90 with nothing holding it. Add \
         tabs, or leave a thin skin."
    );
    assert_eq!(
        loose_piece_message(None, piece.size, piece.at),
        "A piece of 50 × 60 mm at X65 Y90 is cut free with nothing holding it. Add tabs, or \
         leave a thin skin."
    );
}

#[test]
fn tabs_or_a_thin_skin_hold_it() {
    for (z, tab) in [(-10.0, Some(-8.0)), (-9.8, None)] {
        let p = program(vec![round("Contour 1", LOW, HIGH, z, tab)]);
        let initial = sheet(&p, SHEET);
        assert!(found(&p, &initial).is_empty(), "{z} {tab:?}");
    }
    // A skin of 0.02 mm holds nothing.
    let p = program(vec![round("Contour 1", LOW, HIGH, -9.985, None)]);
    let initial = sheet(&p, SHEET);
    assert_eq!(found(&p, &initial).len(), 1);
}

#[test]
fn the_operation_that_cuts_the_tabs_away_is_named() {
    let p = program(vec![
        round("Contour 1", LOW, HIGH, -10.0, Some(-8.0)),
        round("Contour 2", LOW, HIGH, -10.0, None),
        // Cuts at another place after it: names nothing.
        round("Contour 3", [10.0, 10.0], [30.0, 30.0], -5.0, None),
    ]);
    let initial = sheet(&p, SHEET);
    let pieces = found(&p, &initial);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].operation, Some(1));
    assert!(
        pieces[0]
            .message
            .starts_with("Contour 2 cuts free a piece of 50 × 60 mm"),
        "{pieces:?}"
    );
}

#[test]
fn the_pieces_come_in_the_order_they_are_freed() {
    // The first operation frees the piece farther up, the second the lower.
    let p = program(vec![
        round("Contour 1", [40.0, 110.0], [90.0, 150.0], -10.0, None),
        round("Contour 2", [40.0, 20.0], [90.0, 60.0], -10.0, None),
    ]);
    let initial = sheet(&p, SHEET);
    let pieces = found(&p, &initial);
    let order: Vec<_> = pieces
        .iter()
        .map(|p| (p.operation, p.at[1] > 90.0))
        .collect();
    assert_eq!(order, [(Some(0), true), (Some(1), false)]);
}

#[test]
fn a_piece_free_before_the_program_names_no_operation() {
    let first = program(vec![round("Contour 1", LOW, HIGH, -10.0, None)]);
    let p = program(vec![round(
        "Contour 2",
        [10.0, 10.0],
        [30.0, 30.0],
        -5.0,
        None,
    )]);
    let initial = sheet(&p, SHEET);
    let start = simulate(&first, initial.clone(), None, |_, _| {}).stock;
    let end = simulate(&p, start.clone(), None, |_, _| {}).stock;
    let mut cut_away = CutAway::new(&initial);
    cut_away.before(&start);
    cut_away.after(0, &end);
    let mut pieces = loose_pieces(&initial, &end, MIN_LOOSE_AREA);
    cut_away.name(&initial, &p, &mut pieces);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].operation, None);
    assert!(
        pieces[0]
            .message
            .starts_with("A piece of 50 × 60 mm at X65 Y90 is cut free")
    );
}

#[test]
fn a_part_as_wide_as_its_stock_is_not_cut_free() {
    // The tool runs along the stock's own edges: the nodes on them go,
    // the stock stays as it was.
    let p = program(vec![round(
        "Contour 1",
        [0.0, 0.0],
        [60.0, 45.0],
        -10.0,
        None,
    )]);
    let initial = sheet(&p, [60.0, 45.0]);
    assert!(found(&p, &initial).is_empty());
    // With a margin the tool takes off whole, the part is left loose.
    let p = program(vec![round(
        "Contour 1",
        [3.0, 3.0],
        [57.0, 42.0],
        -10.0,
        None,
    )]);
    assert_eq!(found(&p, &initial).len(), 1);
}

#[test]
fn copies_of_the_stock_with_nothing_between_them_are_held() {
    let cutting = program(vec![round("Contour 1", LOW, HIGH, -10.0, Some(-8.0))]);
    let mut initial = sheet(&cutting, [270.0, 181.0]);
    let (g, bottom) = (initial.grid, initial.bottom);
    for (k, z) in initial.z.iter_mut().enumerate() {
        if (130.5..139.5).contains(&g.x(k % g.nx)) {
            *z = bottom;
        }
    }
    assert!(found(&cutting, &initial).is_empty());
    // Without tabs in the first copy: its piece alone.
    let free = program(vec![round("Contour 1", LOW, HIGH, -10.0, None)]);
    assert_eq!(found(&free, &initial).len(), 1);
}

#[test]
fn a_piece_under_25_square_millimetres_is_not_told_of() {
    let small = program(vec![round("Contour 1", LOW, [44.0, 64.0], -10.0, None)]);
    let initial = sheet(&small, SHEET);
    assert!(found(&small, &initial).is_empty());
    let larger = program(vec![round("Contour 1", LOW, [47.0, 67.0], -10.0, None)]);
    assert_eq!(found(&larger, &initial).len(), 1);
}
