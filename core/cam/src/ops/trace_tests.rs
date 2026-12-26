// SPDX-License-Identifier: MIT
//! Trace: on the line and beside it, its depths, a V-bit's Line Width, the
//! strokes of single-line fonts cut once, and its ways between lines.

use super::*;
use crate::ops::{ContourOp, Direction, Side, contour};
use crate::toolpath::Move;

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 12000.0,
        feed: 500.0,
        plunge_feed: 150.0,
        ramp_feed: None,
    }
}

fn op(lines: Vec<Contour>, bottom: f64, step_down: f64) -> TraceOp {
    TraceOp {
        lines: lines
            .into_iter()
            .map(|line| TraceLine {
                line,
                top: 0.0,
                bottom,
                text: 0,
            })
            .collect(),
        sideways: Sideways::Off,
        step_down,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        cutting: cutting(),
        entry: Entry::Plunge,
        extension: 0.0,
        one_way: false,
        repeat: 0,
        preserve_order: false,
        order_by_depth: false,
        hop: None,
    }
}

fn line(points: &[[f64; 2]]) -> Contour {
    Contour::open(points.iter().map(|p| Vertex::line(p[0], p[1])).collect())
}

fn loop_of(points: &[[f64; 2]]) -> Contour {
    Contour::closed(points.iter().map(|p| Vertex::line(p[0], p[1])).collect())
}

fn v_bit(angle: f64, tip_diameter: f64) -> Tool {
    Tool {
        shape: ToolShape::VBit {
            angle,
            tip_diameter,
        },
        flute_length: 5.0,
        length: 20.0,
        ..Tool::flat_end_mill(4, 6.0)
    }
}

/// The ends of the cuts across (level feed moves), in order.
fn level_cuts(p: &Toolpath) -> Vec<[f64; 3]> {
    let mut at = [0.0; 3];
    let mut out = Vec::new();
    for m in &p.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. }) && (to[2] - at[2]).abs() < 1e-9 {
            out.push(to);
        }
        at = to;
    }
    out
}

/// No rapid runs across, or down, below `z`.
fn assert_rapids_above(p: &Toolpath, z: f64) {
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        let to = m.to();
        if matches!(m, Move::Rapid { .. }) {
            let up =
                at.is_some_and(|a| dist2([a[0], a[1]], [to[0], to[1]]) < 1e-9 && to[2] >= a[2]);
            assert!(up || to[2] >= z - 1e-9, "a rapid to {to:?}");
            if let Some(a) = at
                && !up
            {
                assert!(a[2] >= z - 1e-9, "a rapid from {a:?}");
            }
        }
        at = Some(to);
    }
}

#[test]
fn an_open_line_is_cut_back_and_forth_and_a_circle_round_and_round() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let o = op(
        vec![
            line(&[[0.0, 0.0], [20.0, 0.0]]),
            Contour::circle([40.0, 0.0], 5.0),
        ],
        -1.0,
        0.5,
    );
    let p = trace(&o, &tool).unwrap();
    let cuts = level_cuts(&p);
    assert_eq!(cuts[..2], [[20.0, 0.0, -0.5], [0.0, 0.0, -1.0]]);
    // The circle keeps its arcs, on its line, at both depths.
    let arcs: Vec<_> = p
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Arc { to, center, .. } => Some((*to, *center)),
            _ => None,
        })
        .collect();
    assert!(!arcs.is_empty());
    for (to, center) in &arcs {
        assert!((dist2([to[0], to[1]], *center) - 5.0).abs() < 1e-6);
        assert!(dist2(*center, [40.0, 0.0]) < 1e-6);
    }
    assert!(arcs.iter().any(|(t, _)| t[2] == -0.5) && arcs.iter().any(|(t, _)| t[2] == -1.0));
    assert_rapids_above(&p, 2.0);
}

#[test]
fn beside_a_line_it_cuts_as_a_contour_beside_an_open_outline_does() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let l = line(&[[0.0, 0.0], [20.0, 0.0], [20.0, 15.0]]);
    for (sideways, side, direction) in [
        (Sideways::Left, Side::Inside, Direction::Climb),
        (Sideways::Right, Side::Outside, Direction::Conventional),
    ] {
        let mut o = op(vec![l.clone()], -1.0, 0.5);
        o.sideways = sideways;
        o.extension = 2.0;
        let beside: ContourOp = serde_json::from_value(serde_json::json!({
            "contours": [l], "side": side, "direction": direction,
            "depths": {"top": 0.0, "bottom": -1.0, "step_down": 0.5},
            "heights": {"clearance": 10.0, "retract": 2.0},
            "cutting": cutting(), "extension": 2.0,
        }))
        .unwrap();
        assert_eq!(
            trace(&o, &tool).unwrap(),
            contour(&beside, &tool).unwrap(),
            "{sideways:?}"
        );
    }
}

#[test]
fn beside_a_closed_line_left_and_right_go_by_the_way_it_is_drawn() {
    let tool = Tool::flat_end_mill(1, 2.0);
    let square = Contour::rectangle([0.0, 0.0], [20.0, 20.0]).oriented(true);
    for (drawn, sideways, inside) in [
        (square.clone(), Sideways::Left, true),
        (square.clone(), Sideways::Right, false),
        (square.reversed(), Sideways::Left, false),
        (square.reversed(), Sideways::Right, true),
    ] {
        let mut o = op(vec![drawn], -1.0, 1.0);
        o.sideways = sideways;
        let (min, max) = trace(&o, &tool).unwrap().bounds().unwrap();
        let across = max[0].max(20.0 - min[0]);
        assert!(
            (across - if inside { 19.0 } else { 21.0 }).abs() < 1e-6,
            "{across}"
        );
    }
    // A V-bit is as wide as it is deep: only on the line.
    let mut o = op(vec![square], -1.0, 1.0);
    o.sideways = Sideways::Left;
    assert!(trace(&o, &v_bit(90.0, 0.0)).is_err());
}

#[test]
fn each_line_goes_from_its_own_top_to_its_own_bottom() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let mut o = op(
        vec![
            line(&[[0.0, 0.0], [10.0, 0.0]]),
            line(&[[0.0, 5.0], [10.0, 5.0]]),
        ],
        -0.2,
        1.0,
    );
    o.lines[1].bottom = -2.5;
    let depths = |p: &Toolpath, y: f64| -> Vec<f64> {
        level_cuts(p)
            .iter()
            .filter(|c| c[1] == y)
            .map(|c| (c[2] * 1e3).round() / 1e3)
            .collect()
    };
    let p = trace(&o, &tool).unwrap();
    assert_eq!(depths(&p, 0.0), [-0.2]);
    assert_eq!(depths(&p, 5.0), [-0.833, -1.667, -2.5]);
    // By depth, with the repeats at each line's own bottom.
    o.order_by_depth = true;
    o.repeat = 1;
    let p = trace(&o, &tool).unwrap();
    let all: Vec<f64> = level_cuts(&p)
        .iter()
        .map(|c| (c[2] * 1e3).round() / 1e3)
        .collect();
    assert_eq!(all, [-0.2, -0.2, -0.833, -1.667, -2.5, -2.5]);
    assert_rapids_above(&p, 2.0);
}

#[test]
fn one_way_comes_back_through_the_air() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let mut o = op(vec![line(&[[0.0, 0.0], [20.0, 0.0]])], -1.0, 0.5);
    o.one_way = true;
    let p = trace(&o, &tool).unwrap();
    assert_eq!(level_cuts(&p), [[20.0, 0.0, -0.5], [20.0, 0.0, -1.0]]);
    assert_rapids_above(&p, 2.0);
    // The way back at the clearance: with its Top on a pocket's floor a
    // boss may stand higher than the retract.
    let mut at = p.moves[0].to();
    for m in &p.moves[1..] {
        let to = m.to();
        if matches!(m, Move::Rapid { .. }) && dist2([at[0], at[1]], [to[0], to[1]]) > 1.0 {
            assert_eq!(to[2], 10.0, "{:?}", p.moves);
        }
        at = to;
    }
}

#[test]
fn a_ramp_goes_down_along_the_line() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let mut o = op(vec![line(&[[0.0, 0.0], [20.0, 0.0]])], -1.0, 1.0);
    o.entry = Entry::Ramp { angle: 5.0 };
    let p = trace(&o, &tool).unwrap();
    for m in &p.moves {
        let to = m.to();
        assert!(to[1].abs() < 1e-9 && (-1e-9..=20.0 + 1e-9).contains(&to[0]));
    }
    assert!(p.moves.len() > 6);
    o.entry = Entry::Helix {
        radius: 1.0,
        angle: 3.0,
    };
    assert!(trace(&o, &tool).is_err());
}

#[test]
fn a_line_width_gives_the_depth_of_the_cone() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    near(line_depth(&v_bit(90.0, 0.0), 0.3).unwrap(), 0.15);
    near(line_depth(&v_bit(90.0, 0.1), 0.5).unwrap(), 0.2);
    near(
        line_depth(&v_bit(60.0, 0.0), 0.5).unwrap(),
        0.25 / 30f64.to_radians().tan(),
    );
    let refused = |t: &Tool, w: f64| line_depth(t, w).unwrap_err().message;
    assert!(refused(&v_bit(90.0, 0.4), 0.3).contains("flat tip is 0.4 mm wide"));
    assert!(refused(&v_bit(90.0, 0.0), 7.0).contains("6 mm across"));
    assert!(refused(&Tool::flat_end_mill(1, 3.0), 0.3).contains("V-bit"));
}

#[test]
fn a_stroke_drawn_out_and_back_is_cut_once() {
    // An L out and back.
    let l = loop_of(&[[0.0, 10.0], [0.0, 0.0], [6.0, 0.0], [0.0, 0.0]]);
    let found = single_strokes(&l, 0.01).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((found[0].length() - 16.0).abs() < 1e-9 && !found[0].closed);
    // Started in the middle of it.
    let l = loop_of(&[[0.0, 0.0], [6.0, 0.0], [0.0, 0.0], [0.0, 10.0]]);
    assert_eq!(single_strokes(&l, 0.01).unwrap().len(), 1);
    // A half circle and back keeps its arc.
    let arc = Contour::closed(vec![
        Vertex::new(0.0, 0.0, 1.0),
        Vertex::new(4.0, 0.0, -1.0),
    ]);
    let found = single_strokes(&arc, 0.01).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].length() - std::f64::consts::PI * 2.0).abs() < 1e-9);
    assert!(found[0].vertices[0].bulge.abs() > 0.99);
}

#[test]
fn a_letter_with_branches_is_as_few_strokes_as_it_can_be_drawn_in() {
    // A T: down the stem, back up, out along both arms.
    let t = loop_of(&[
        [0.0, 0.0],
        [0.0, 10.0],
        [-4.0, 10.0],
        [0.0, 10.0],
        [4.0, 10.0],
        [0.0, 10.0],
    ]);
    let found = single_strokes(&t, 0.01).unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    let total: f64 = found.iter().map(Contour::length).sum();
    assert!((total - 18.0).abs() < 1e-9, "{total}");
    // The bar goes straight on over the stem.
    assert!(found.iter().any(|c| (c.length() - 8.0).abs() < 1e-9));
}

#[test]
fn an_o_drawn_round_and_back_is_a_closed_stroke() {
    let o = Contour::closed(vec![
        Vertex::new(-3.0, 0.0, 1.0),
        Vertex::new(3.0, 0.0, 1.0),
        Vertex::new(-3.0, 0.0, -1.0),
        Vertex::new(3.0, 0.0, -1.0),
    ]);
    let found = single_strokes(&o, 0.01).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].closed);
    assert!((found[0].length() - 6.0 * std::f64::consts::PI).abs() < 1e-9);
    // A P: its bowl comes back to the stem, which goes straight on.
    let p = loop_of(&[
        [0.0, 0.0],
        [0.0, 5.0],
        [0.0, 10.0],
        [4.0, 10.0],
        [4.0, 5.0],
        [0.0, 5.0],
        [4.0, 5.0],
        [4.0, 10.0],
        [0.0, 10.0],
        [0.0, 5.0],
    ]);
    let found = single_strokes(&p, 0.01).unwrap();
    let total: f64 = found.iter().map(Contour::length).sum();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((total - 23.0).abs() < 1e-9, "{total}");
}

#[test]
fn halves_divided_differently_and_thin_loops_are_one_stroke() {
    let l = loop_of(&[[0.0, 0.0], [10.0, 0.0], [7.0, 0.0], [2.0, 0.0]]);
    let found = single_strokes(&l, 0.02).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].length() - 10.0).abs() < 1e-6);
    let thin = loop_of(&[[0.0, 0.0], [10.0, 0.0], [10.0, 0.01], [0.0, 0.01]]);
    let found = single_strokes(&thin, 0.02).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].length() - 10.0).abs() < 0.05);
}

#[test]
fn a_speck_is_a_dot_once() {
    // An i's dot: a short stroke, and a tick across its end.
    let dot = loop_of(&[[1.4, 6.78], [1.4, 7.85]]);
    let tick = loop_of(&[[1.41, 7.85], [1.39, 7.85]]);
    let mut all = single_strokes(&dot, 0.02).unwrap();
    all.extend(single_strokes(&tick, 0.02).unwrap());
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|c| !c.closed));
    assert_eq!(specks_on_strokes(&all, 0.02), [false, true]);
    // The tick alone is a dot, and one of two on each other stays.
    let tick = all[1].clone();
    assert_eq!(specks_on_strokes(&all[1..], 0.02), [false]);
    assert_eq!(
        specks_on_strokes(&[tick.clone(), tick], 0.02),
        [false, true]
    );
}

#[test]
fn an_outline_with_an_inside_stays_an_outline() {
    for c in [
        Contour::rectangle([0.0, 0.0], [10.0, 0.5]),
        Contour::circle([0.0, 0.0], 1.0),
        loop_of(&[[0.0, 0.0], [10.0, 0.0], [5.0, 3.0]]),
    ] {
        assert_eq!(single_strokes(&c, 0.02), None);
    }
    assert_eq!(single_strokes(&line(&[[0.0, 0.0], [1.0, 0.0]]), 0.02), None);
}

#[test]
fn lines_are_cut_nearest_first_or_in_their_order() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let lines = vec![
        line(&[[50.0, 0.0], [60.0, 0.0]]),
        line(&[[0.0, 0.0], [10.0, 0.0]]),
        line(&[[30.0, 0.0], [12.0, 0.0]]),
    ];
    let mut o = op(lines, -0.5, 1.0);
    let ends = |o: &TraceOp| -> Vec<f64> {
        level_cuts(&trace(o, &tool).unwrap())
            .iter()
            .map(|c| c[0])
            .collect()
    };
    assert_eq!(ends(&o), [10.0, 30.0, 60.0]);
    o.preserve_order = true;
    assert_eq!(ends(&o), [60.0, 10.0, 12.0]);
}

#[test]
fn a_short_way_is_taken_lower_down_but_over_all_the_stock() {
    let tool = Tool::flat_end_mill(1, 3.0);
    let mut o = op(
        vec![
            line(&[[0.0, 0.0], [10.0, 0.0]]),
            line(&[[14.0, 0.0], [20.0, 0.0]]),
            line(&[[80.0, 0.0], [90.0, 0.0]]),
        ],
        -0.5,
        1.0,
    );
    o.hop = Some(Hop {
        height: 3.0,
        within: 20.0,
    });
    for l in &mut o.lines {
        l.text = 1;
    }
    let mut apart = o.clone();
    apart.lines[1].text = 2;
    let p = trace(&o, &tool).unwrap();
    let mut at = [0.0; 3];
    let mut across = Vec::new();
    for m in &p.moves {
        let to = m.to();
        if matches!(m, Move::Rapid { .. }) && dist2([at[0], at[1]], [to[0], to[1]]) > 1.0 {
            across.push(to[2]);
        }
        at = to;
    }
    assert_eq!(across, [3.0, 10.0]);
    assert_rapids_above(&p, 2.0);
    // A clamp between the two words sends it up to the clearance there.
    let clamp = [[12.0, -5.0, 8.0], [13.0, -5.0, 8.0], [12.5, 5.0, 8.0]];
    let check = |around: Vec<[[f64; 3]; 3]>| {
        HopCheck::new(around, &crate::spindle::SpindleModel::default(), &tool)
    };
    let p = trace_with(&o, &tool, Some(&check(vec![clamp]))).unwrap();
    assert!(p.moves.iter().all(|m| m.to()[2] != 3.0));
    let aside = clamp.map(|c| [c[0], c[1] + 60.0, c[2]]);
    let p = trace_with(&o, &tool, Some(&check(vec![aside]))).unwrap();
    assert!(p.moves.iter().any(|m| m.to()[2] == 3.0));
    // Between two texts something may stand up: at the clearance.
    let p = trace(&apart, &tool).unwrap();
    assert!(p.moves.iter().all(|m| m.to()[2] != 3.0));
}

#[test]
fn it_takes_every_mill_but_no_drill() {
    let o = op(vec![line(&[[0.0, 0.0], [10.0, 0.0]])], -0.5, 1.0);
    let mut tool = Tool::flat_end_mill(1, 3.0);
    for shape in [
        ToolShape::BallEndMill,
        ToolShape::BullNose { corner_radius: 0.5 },
    ] {
        tool.shape = shape;
        assert!(trace(&o, &tool).is_ok());
    }
    assert!(trace(&o, &v_bit(60.0, 0.1)).is_ok());
    tool.shape = ToolShape::Drill { point_angle: 118.0 };
    assert!(
        trace(&o, &tool)
            .unwrap_err()
            .message
            .contains("does not cut along")
    );
    let mut deep = op(vec![line(&[[0.0, 0.0], [10.0, 0.0]])], -30.0, 1.0);
    assert!(trace(&deep, &Tool::flat_end_mill(1, 3.0)).is_err());
    deep.lines.clear();
    assert!(trace(&deep, &Tool::flat_end_mill(1, 3.0)).is_err());
}

/// A piece shorter than the tolerance is no ring of its own: the stroke
/// runs on through it.
#[test]
fn a_stroke_runs_on_through_a_very_short_piece() {
    let there = [[0.0, 0.0], [4.0, 0.0], [4.006, 0.0], [8.0, 1.0]];
    let back = [[4.006, 0.0], [4.0, 0.0]];
    let points: Vec<[f64; 2]> = there.into_iter().chain(back).collect();
    let found = single_strokes(&loop_of(&points), 0.01).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        !found[0].closed && found[0].vertices.len() == 4,
        "{found:?}"
    );
    assert!((found[0].length() - 4.006 - 3.994f64.hypot(1.0)).abs() < 1e-9);
    // One alone, there and back, is a dot.
    let found = single_strokes(
        &loop_of(&[[0.0, 0.0], [0.05, 0.0], [0.058, 0.0], [0.05, 0.0]]),
        0.01,
    );
    for line in found.unwrap() {
        line.validate().unwrap();
        assert!(!line.closed, "{line:?}");
    }
}
