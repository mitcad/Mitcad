// SPDX-License-Identifier: MIT
//! Fade In and Fade Out (GitHub #2143): the depth along a line against the
//! formulas, the passes against one pass in the stock simulation, the feeds
//! on the way down, and what does not fit.

use super::*;
use crate::machine::Bounds;
use crate::stock::{Cutter, HeightMap};
use crate::toolpath::{Move, P3};

const TOP: f64 = 0.0;

fn fades(fade_in: f64, fade_out: f64, shape: FadeShape) -> Fades {
    Fades {
        fade_in,
        fade_out,
        shape,
    }
}

/// `lines` 3 mm deep in one pass at 1500 mm/min, down at 500.
fn op(lines: Vec<Contour>, fades: Fades) -> TraceOp {
    TraceOp {
        lines: lines
            .into_iter()
            .map(|line| TraceLine {
                line,
                top: TOP,
                bottom: -3.0,
                text: 0,
            })
            .collect(),
        sideways: Sideways::Off,
        step_down: 3.0,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 12000.0,
            feed: 1500.0,
            plunge_feed: 500.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        extension: 0.0,
        one_way: false,
        repeat: 0,
        preserve_order: false,
        order_by_depth: false,
        hop: None,
        fades,
    }
}

fn open(points: &[[f64; 2]]) -> Contour {
    Contour::open(points.iter().map(|p| Vertex::line(p[0], p[1])).collect())
}

fn ball(diameter: f64) -> Tool {
    Tool {
        shape: ToolShape::BallEndMill,
        flute_length: 12.0,
        length: 30.0,
        ..Tool::flat_end_mill(1, diameter)
    }
}

/// The feed moves at the Top or below it: from, the move, its length seen
/// from above and its feed.
fn feeds(path: &Toolpath) -> Vec<(P3, Move, f64, f64)> {
    let mut at = [0.0, 0.0, f64::INFINITY];
    let mut out = Vec::new();
    for m in &path.moves {
        let to = m.to();
        let across = dist2([at[0], at[1]], [to[0], to[1]]);
        match *m {
            Move::Rapid { .. } => {}
            Move::Line { feed, .. } if at[2] <= TOP + 1e-9 => out.push((at, *m, across, feed)),
            Move::Line { .. } => {}
            Move::Arc {
                center, ccw, feed, ..
            } => {
                let sweep = arc_sweep([at[0], at[1]], [to[0], to[1]], center, ccw).abs();
                let r = dist2([at[0], at[1]], center);
                out.push((at, *m, r * sweep, feed));
            }
        }
        at = to;
    }
    out
}

/// No way down is faster than the plunge feed.
fn assert_held(path: &Toolpath) {
    for (from, m, across, feed) in feeds(path) {
        let down = from[2] - m.to()[2];
        assert!(
            feed * down / across.hypot(down) <= 500.0 + 1e-6,
            "{from:?} {m:?}"
        );
    }
}

/// The reporter's formulas, `s` from an end faded over `l`, 3 mm deep.
fn formula(shape: FadeShape, l: f64, s: f64) -> f64 {
    let d = 3.0_f64;
    if s >= l - 1e-9 {
        return d;
    }
    match shape {
        FadeShape::Linear => d * s / l,
        FadeShape::Smooth => {
            let rho = (l * l + d * d) / (2.0 * d);
            d - rho + (rho * rho - (l - s) * (l - s)).max(0.0).sqrt()
        }
    }
}

#[test]
fn the_depth_along_a_line_an_arc_and_a_spline_is_the_formulas() {
    let wave: Vec<[f64; 2]> = (0..=200)
        .map(|i| f64::from(i) * 0.4)
        .map(|x| [x, 6.0 * (x / 11.0).sin()])
        .collect();
    let lines = [
        open(&[[0.0, 0.0], [80.0, 0.0]]),
        Contour::open(vec![Vertex::new(0.0, 0.0, 0.6), Vertex::line(60.0, 0.0)]),
        open(&wave),
    ];
    let tool = ball(6.0);
    for (k, line) in lines.iter().enumerate() {
        let whole = line.length();
        for (fade_in, fade_out, extension) in [
            (25.0, 25.0, 0.0),
            (10.0, 30.0, 0.0),
            (25.0, 0.0, 0.0),
            (0.0, 12.0, 0.0),
            (25.0, 25.0, 5.0),
            (whole, 0.0, 0.0),
        ] {
            for shape in [FadeShape::Linear, FadeShape::Smooth] {
                let mut o = op(vec![line.clone()], fades(fade_in, fade_out, shape));
                o.extension = extension;
                let path = trace(&o, &tool).unwrap();
                assert_held(&path);
                let length = whole + 2.0 * extension;
                let mut s = 0.0;
                let mut lowest = 0.0_f64;
                for (from, m, across, _) in feeds(&path) {
                    for part in 0..=8 {
                        let f = f64::from(part) / 8.0;
                        let deep = -(from[2] + f * (m.to()[2] - from[2]));
                        let (a, b) = (s + f * across, length - s - f * across);
                        let want = formula(shape, fade_in, a).min(formula(shape, fade_out, b));
                        // (An unfaded start is plunged into.)
                        if across > 0.0 {
                            assert!(
                                deep <= want + 1e-6 && deep >= want - 0.0125,
                                "line {k}, {fade_in} {fade_out} {shape:?} at {a}: {deep} not {want}"
                            );
                        }
                        lowest = lowest.max(deep);
                    }
                    s += across;
                }
                assert!((s - length).abs() < 1e-3, "{s} not {length}");
                assert!((lowest - 3.0).abs() < 1e-9, "{lowest}");
                // An arc stays one.
                let arcs = path.moves.iter().any(|m| matches!(m, Move::Arc { .. }));
                assert_eq!(arcs, k == 1);
            }
        }
    }
}

/// `path` cut out of a block of stock: what it leaves and the most one move
/// takes off. No rapid takes anything.
fn cut(path: &Toolpath, tool: &Tool, step: f64) -> (HeightMap, f64) {
    let bounds = Bounds {
        min: [-8.0, -8.0, -10.0],
        max: [68.0, 28.0, TOP],
    };
    let mut stock = HeightMap::of_box(&bounds, step, 1_000_000);
    let cutter = Cutter::of(tool);
    let mut at = [path.moves[0].to()[0], path.moves[0].to()[1], 10.0];
    let mut most = 0.0_f64;
    for m in &path.moves {
        for r in stock.cut_move(&cutter, at, m) {
            assert!(
                r.depth < 1e-6 || !matches!(m, Move::Rapid { .. }),
                "a rapid cuts: {m:?}"
            );
            most = most.max(r.depth);
        }
        at = m.to();
    }
    (stock, most)
}

fn apart(a: &HeightMap, b: &HeightMap) -> f64 {
    let each = a.z.iter().zip(&b.z);
    each.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

#[test]
fn passes_leave_what_one_pass_leaves_whichever_way_they_go() {
    let tool = ball(6.0);
    // The second is nearer from its end, where the first leaves the tool.
    let drawn = [
        open(&[[0.0, 0.0], [60.0, 0.0]]),
        open(&[[0.0, 18.0], [60.0, 18.0]]),
    ];
    for shape in [FadeShape::Linear, FadeShape::Smooth] {
        for (fade_in, fade_out) in [(10.0, 25.0), (30.0, 0.0), (0.0, 60.0)] {
            let one = op(drawn.to_vec(), fades(fade_in, fade_out, shape));
            let (whole, _) = cut(&trace(&one, &tool).unwrap(), &tool, 0.5);
            for way in [0, 1, 2, 8, 9, 16, 22, 27] {
                let mut o = one.clone();
                o.step_down = 0.8;
                o.one_way = way & 1 != 0;
                o.order_by_depth = way & 2 != 0;
                o.preserve_order = way & 4 != 0;
                o.repeat = if way & 8 != 0 { 1 } else { 0 };
                o.entry = match way & 16 {
                    0 => Entry::Plunge,
                    _ => Entry::Ramp { angle: 4.0 },
                };
                let path = trace(&o, &tool).unwrap();
                assert_held(&path);
                let (left, most) = cut(&path, &tool, 0.5);
                let off = apart(&left, &whole);
                assert!(off < 0.0125, "{shape:?} {fade_in} {fade_out} {way}: {off}");
                assert!(most <= 0.75 + 1e-6, "{way}: {most} in one pass");
                // Straight down into the material only where no end fades.
                let mut at = [0.0; 3];
                for m in &path.moves {
                    let to = m.to();
                    let straight = dist2([at[0], at[1]], [to[0], to[1]]) < 1e-9;
                    if straight && to[2] < at[2] && to[2] < TOP - 1e-9 {
                        let end = if to[0] < 30.0 { fade_in } else { fade_out };
                        let cut_before = o.one_way || o.order_by_depth;
                        assert!(end == 0.0 || cut_before, "{way}: {to:?}");
                    }
                    at = to;
                }
            }
            // Drawn the other way round the fades change places.
            let turned: Vec<Contour> = drawn.iter().map(Contour::reversed).collect();
            let swapped = op(turned.clone(), fades(fade_out, fade_in, shape));
            let (same, _) = cut(&trace(&swapped, &tool).unwrap(), &tool, 0.5);
            assert!(apart(&same, &whole) < 0.0125);
            if fade_in != fade_out {
                let other = op(turned, fades(fade_in, fade_out, shape));
                let (other, _) = cut(&trace(&other, &tool).unwrap(), &tool, 0.5);
                assert!(apart(&other, &whole) > 1.0);
            }
        }
    }
}

#[test]
fn a_flute_is_as_wide_as_the_ball_and_no_steeper_than_told() {
    let tool = ball(12.7);
    let line = open(&[[0.0, 0.0], [60.0, 0.0]]);
    let o = op(vec![line], fades(12.0, 12.0, FadeShape::Smooth));
    let path = trace(&o, &tool).unwrap();
    assert_held(&path);
    let (from, m, across, feed) = feeds(&path)[0];
    let slope = ((from[2] - m.to()[2]) / across).atan().to_degrees();
    assert!((26.0..=28.1).contains(&slope), "{slope}");
    assert!(feed < 1500.0, "{feed}");
    let (stock, _) = cut(&path, &tool, 0.25);
    let g = stock.grid;
    let (i, _) = g.nearest(30.0, 0.0).unwrap();
    let lowered = (0..g.ny).filter(|&j| stock.at(i, j) < -1e-6).count() as f64;
    let width = lowered * g.step[1];
    let want = 2.0 * (2.0 * 6.35 * 3.0 - 9.0_f64).sqrt();
    assert!(
        (width - want).abs() <= 2.0 * g.step[1],
        "{width} not {want}"
    );
}

#[test]
fn fades_too_long_meet_at_full_depth_and_closed_lines_have_none() {
    let tool = ball(6.0);
    let line = open(&[[0.0, 0.0], [30.0, 0.0]]);
    let circle = Contour::circle([50.0, 10.0], 5.0);
    let both = vec![line.clone(), circle.clone()];
    let o = op(both.clone(), fades(20.0, 40.0, FadeShape::Linear));
    let (path, told) = trace_told(&o, &tool, None).unwrap();
    assert_eq!(told.closed, 1);
    assert!((told.shortened[0][0] - 10.0).abs() < 1e-9 && told.shortened.len() == 1);
    assert!((told.shortened[0][1] - 20.0).abs() < 1e-9);
    let deep: Vec<P3> = path
        .moves
        .iter()
        .map(Move::to)
        .filter(|p| p[2] < -2.999)
        .collect();
    let on_line: Vec<&P3> = deep.iter().filter(|p| p[1] == 0.0).collect();
    assert!(
        on_line.len() == 1 && (on_line[0][0] - 10.0).abs() < 1e-9,
        "{on_line:?}"
    );
    assert!(deep.len() > 2, "the circle at its full depth");
    // Without a fade nothing changes, whatever the shape.
    let plain = trace(&op(both.clone(), Fades::default()), &tool).unwrap();
    assert_eq!(
        trace(&op(both, fades(0.0, 0.0, FadeShape::Smooth)), &tool).unwrap(),
        plain
    );
    // As long as deep a Smooth fade is a quarter of a circle; shorter it is
    // refused, asked for so or made so by a short line.
    let smooth = |line: &Contour, l: f64| {
        trace(
            &op(vec![line.clone()], fades(l, l, FadeShape::Smooth)),
            &tool,
        )
    };
    let path = smooth(&line, 3.0).unwrap();
    assert_held(&path);
    assert!(
        feeds(&path)
            .iter()
            .all(|(.., feed)| feed.is_finite() && *feed > 0.0)
    );
    let short = open(&[[0.0, 0.0], [5.0, 0.0]]);
    for refused in [smooth(&line, 2.9), smooth(&short, 10.0)] {
        let e = refused.unwrap_err();
        assert!(
            e.message.contains("set Fade Shape to Linear"),
            "{}",
            e.message
        );
        assert!(e.at.is_some());
    }
    assert!(trace(&op(vec![line], fades(-1.0, 0.0, FadeShape::Linear)), &tool).is_err());
}
