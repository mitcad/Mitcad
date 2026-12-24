// SPDX-License-Identifier: MIT
//! Pocket passes clear of raised lettering (mitcad#5747): a recessed plaque
//! with raised letters, a round opening left of the L, an L, a y given as
//! two overlapping outlines (its arm laid over its stem, as a letter's
//! strokes may come), the same y as one concave outline, and an i with its
//! separate dot. The loops round the stem ran on through the arm; now the
//! strokes are one island before the offsets, every cut below the top keeps
//! the tool's radius and the stock to leave from every stroke, the floor
//! the tool reaches is cleared, and a toolpath that would cut into an
//! island is refused at the place, not cut.

use std::collections::HashMap;

use cavalier_contours::shape_algorithms::ShapeOffsetOptions;

use super::islands::{CUTS_INTO_AN_ISLAND, RAPID_IN_THE_MATERIAL, check_clearance};
use super::tests::assert_no_gouge_within;
use super::*;
use crate::geom::Vertex;
use crate::ops::path;
use crate::toolpath::{Move, move_points};

/// `tan(22.5°)`: the bulge of a quarter circle.
const QUARTER: f64 = 0.414_213_562_373_095_1;

/// How much nearer than the wall the offsets and the links between loops
/// may come (their own error, a ten-thousandth, and some).
const NEAR: f64 = 5e-4;

/// The plaque's recess: 80 x 36 mm, its corners rounded 4 mm.
fn recess() -> Contour {
    Contour::closed(vec![
        Vertex::new(4.0, 0.0, 0.0),
        Vertex::new(76.0, 0.0, QUARTER),
        Vertex::new(80.0, 4.0, 0.0),
        Vertex::new(80.0, 32.0, QUARTER),
        Vertex::new(76.0, 36.0, 0.0),
        Vertex::new(4.0, 36.0, QUARTER),
        Vertex::new(0.0, 32.0, 0.0),
        Vertex::new(0.0, 4.0, QUARTER),
    ])
}

/// The round opening left of the L.
fn opening() -> Contour {
    Contour::circle([6.0, 18.0], 3.0)
}

fn letter_l() -> Contour {
    Contour::polygon(&[
        [12.0, 8.0],
        [24.0, 8.0],
        [24.0, 11.0],
        [15.5, 11.0],
        [15.5, 28.0],
        [12.0, 28.0],
    ])
}

/// The y's stem with its curved tail, `dx` to the right.
fn y_stem(dx: f64) -> Contour {
    Contour::closed(
        [
            (27.0, 4.0, 0.0),
            (31.0, 4.0, 0.25),
            (34.0, 7.0, 0.0),
            (43.0, 28.0, 0.0),
            (39.5, 28.0, 0.0),
            (32.2, 11.0, 0.0),
            (31.0, 8.0, -0.2),
            (27.0, 6.5, 0.0),
        ]
        .iter()
        .map(|&(x, y, b)| Vertex::new(x + dx, y, b))
        .collect(),
    )
}

/// The y's arm, its foot inside the stem.
fn y_arm(dx: f64) -> Contour {
    Contour::polygon(&[
        [34.2 + dx, 14.0],
        [36.0 + dx, 14.0],
        [33.5 + dx, 28.0],
        [30.0 + dx, 28.0],
    ])
}

/// Where the line through `a` and `b` meets the one through `c` and `d`.
fn meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> [f64; 2] {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / (r[0] * s[1] - r[1] * s[0]);
    [a[0] + t * r[0], a[1] + t * r[1]]
}

/// The whole y as one concave outline, `dx` to the right: the stem's left
/// edge up to the fork, the arm, and on down the stem.
fn y_whole(dx: f64) -> Contour {
    let stem_left = ([32.2, 11.0], [39.5, 28.0]);
    let fork = meet(stem_left.0, stem_left.1, [36.0, 14.0], [33.5, 28.0]);
    let foot = meet(stem_left.0, stem_left.1, [34.2, 14.0], [30.0, 28.0]);
    Contour::closed(
        [
            (27.0, 4.0, 0.0),
            (31.0, 4.0, 0.25),
            (34.0, 7.0, 0.0),
            (43.0, 28.0, 0.0),
            (39.5, 28.0, 0.0),
            (fork[0], fork[1], 0.0),
            (33.5, 28.0, 0.0),
            (30.0, 28.0, 0.0),
            (foot[0], foot[1], 0.0),
            (32.2, 11.0, 0.0),
            (31.0, 8.0, -0.2),
            (27.0, 6.5, 0.0),
        ]
        .iter()
        .map(|&(x, y, b)| Vertex::new(x + dx, y, b))
        .collect(),
    )
}

fn i_stem() -> Contour {
    Contour::rectangle([67.0, 4.0], [70.5, 20.0])
}

fn i_dot() -> Contour {
    Contour::circle([68.75, 25.5], 2.0)
}

/// The plaque's islands by name.
fn strokes() -> Vec<(&'static str, Contour)> {
    vec![
        ("the round opening", opening()),
        ("the L", letter_l()),
        ("the stem and tail of the y", y_stem(0.0)),
        ("the arm of the y", y_arm(0.0)),
        ("the whole y", y_whole(20.0)),
        ("the stem of the i", i_stem()),
        ("the dot of the i", i_dot()),
    ]
}

fn plaque() -> Region {
    Region::new(recess(), strokes().into_iter().map(|(_, c)| c).collect())
}

fn op(region: Region) -> PocketOp {
    PocketOp {
        region,
        stepover: None,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -2.0,
            step_down: 1.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        adaptive: None,
        finish: Default::default(),
    }
}

/// The points of the cutting moves (lines every 0.05 mm, arcs on the arc)
/// below `top`.
fn cut_points(p: &Toolpath, top: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        if let (Some(from), Move::Line { .. } | Move::Arc { .. }) = (at, m) {
            let mut prev = from;
            for q in move_points(from, m, 1e-5) {
                let n = ((q[0] - prev[0]).hypot(q[1] - prev[1]) / 0.05)
                    .ceil()
                    .max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let s = [
                        prev[0] + (q[0] - prev[0]) * t,
                        prev[1] + (q[1] - prev[1]) * t,
                        prev[2] + (q[2] - prev[2]) * t,
                    ];
                    if s[2] < top - 1e-9 {
                        out.push(s);
                    }
                }
                prev = q;
            }
        }
        at = Some(m.to());
    }
    out
}

/// No cut below `top` comes into a stroke or nearer it than `wall`: each
/// stroke checked by itself, so a lost arm is named.
fn assert_strokes_kept(strokes: &[(&str, Contour)], wall: f64, p: &Toolpath, top: f64) {
    let points = cut_points(p, top);
    assert!(!points.is_empty());
    for (name, stroke) in strokes {
        let (lo, hi) = stroke.bounds().unwrap();
        for q in &points {
            let xy = [q[0], q[1]];
            if xy[0] < lo[0] - wall
                || xy[1] < lo[1] - wall
                || xy[0] > hi[0] + wall
                || xy[1] > hi[1] + wall
            {
                continue;
            }
            assert!(!stroke.contains(xy), "a cut through {name} at {q:?}");
            let d = stroke.distance_to(xy);
            assert!(d >= wall - NEAR, "a cut {d} mm from {name} at {q:?}");
        }
    }
}

/// Every rapid move that goes sideways is at or above `top` at both ends,
/// and none goes down below it.
fn assert_rapids_above(p: &Toolpath, top: f64) {
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        let to = m.to();
        if let (Some(from), Move::Rapid { .. }) = (at, m) {
            if (to[0] - from[0]).hypot(to[1] - from[1]) > 1e-9 {
                assert!(
                    from[2] >= top - 1e-9 && to[2] >= top - 1e-9,
                    "a rapid from {from:?} to {to:?} below the top"
                );
            }
            assert!(
                to[2] >= top - 1e-9 || to[2] >= from[2],
                "a rapid down into the material to {to:?}"
            );
        }
        at = Some(to);
    }
}

/// Every point of a 0.5 mm grid where the tool fits (inside the region,
/// its radius from every outline) is within its radius of where its
/// center went at the floor `z`.
fn assert_floor_cleared(region: &Region, tool: &Tool, p: &Toolpath, z: f64) {
    let r = tool.radius();
    let cell = r.max(0.1);
    let key = |q: [f64; 2]| ((q[0] / cell).floor() as i64, (q[1] / cell).floor() as i64);
    let mut buckets: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    for q in cut_points(p, z + 1e-6) {
        if (q[2] - z).abs() < 1e-9 {
            buckets
                .entry(key([q[0], q[1]]))
                .or_default()
                .push([q[0], q[1]]);
        }
    }
    assert!(!buckets.is_empty(), "nothing cut at {z}");
    let (lo, hi) = region.outer.bounds().unwrap();
    let mut checked = 0;
    let mut x = lo[0];
    while x <= hi[0] {
        let mut y = lo[1];
        while y <= hi[1] {
            let q = [x, y];
            if path::inside_region(region, q) && path::region_distance(region, q) >= r {
                checked += 1;
                let (i, j) = key(q);
                let near = (i - 1..=i + 1).any(|a| {
                    (j - 1..=j + 1).any(|b| {
                        buckets.get(&(a, b)).is_some_and(|v| {
                            v.iter()
                                .any(|c| (c[0] - q[0]).hypot(c[1] - q[1]) <= r + 1e-3)
                        })
                    })
                });
                assert!(near, "floor left at ({x}, {y}), {z}");
            }
            y += 0.5;
        }
        x += 0.5;
    }
    assert!(checked > 100);
}

/// The reported case: the y's arm laid over its stem. Flat end mills that
/// fit the gaps, stepovers and stock to leave varied: every stroke (both
/// arms, the tail, the dot of the i) is kept at every depth, rapids go
/// over them, and the floor the tool reaches is cleared.
#[test]
fn the_passes_keep_every_stroke_of_a_raised_lettering_and_clear_its_floor() {
    for (diameter, stepover, stock) in [
        (1.0, None, 0.0),
        (2.0, None, 0.0),
        (2.0, Some(0.9), 0.2),
        (1.0, Some(0.45), 0.1),
    ] {
        let tool = Tool::flat_end_mill(1, diameter);
        let mut o = op(plaque());
        o.stepover = stepover;
        o.stock_to_leave = stock;
        let p =
            pocket(&o, &tool).unwrap_or_else(|e| panic!("{diameter} {stepover:?} {stock}: {e:?}"));
        let wall = tool.radius() + stock;
        assert_no_gouge_within(&o.region, wall, &p, 0.0, NEAR);
        assert_strokes_kept(&strokes(), wall, &p, 0.0);
        assert_rapids_above(&p, 0.0);
        for z in [-1.0, -2.0] {
            assert_floor_cleared(&o.region, &tool, &p, z);
        }
    }
}

/// The y's strokes as two outlines are the same island to the offsets as
/// the y drawn as one: the first stage that went wrong, checked by itself.
#[test]
fn a_letters_overlapping_strokes_offset_as_the_whole_letter() {
    let options = ShapeOffsetOptions::default();
    let strokes = Region::new(recess(), vec![y_stem(0.0), y_arm(0.0)]);
    let whole = Region::new(recess(), vec![y_whole(0.0)]);
    let (a, b) = (region_shape(&strokes), region_shape(&whole));
    assert_eq!(a.cw_plines.len(), 1, "the strokes are one island");
    let area = |s: &Shape<f64>| -> f64 {
        s.ccw_plines
            .iter()
            .chain(s.cw_plines.iter())
            .map(|p| p.polyline.area())
            .sum()
    };
    assert!(
        (area(&a) - area(&b)).abs() < 1e-6,
        "{} {}",
        area(&a),
        area(&b)
    );
    for d in [0.5, 1.0, 1.7] {
        let (oa, ob) = (
            a.parallel_offset(d, &options),
            b.parallel_offset(d, &options),
        );
        assert!(
            (area(&oa) - area(&ob)).abs() < 1e-4,
            "{d}: {} {}",
            area(&oa),
            area(&ob)
        );
    }
    // Islands that neither overlap nor nest are given as they were.
    let apart = Region::new(recess(), vec![letter_l(), i_dot()]);
    let shape = region_shape(&apart);
    assert_eq!(shape.cw_plines.len(), 2);
    assert_eq!(
        shape.cw_plines[0].polyline.vertex_count(),
        letter_l().vertices.len()
    );
}

/// A letter of three overlapping strokes (two legs meeting at the top and
/// a bar across them) closes a counter in between: the strokes are kept
/// and the counter's floor is cleared too.
#[test]
fn the_floor_overlapping_strokes_close_in_is_cleared() {
    let left = Contour::polygon(&[[8.0, 4.0], [11.0, 4.0], [21.0, 26.0], [18.0, 26.0]]);
    let right = Contour::polygon(&[[29.0, 4.0], [32.0, 4.0], [22.0, 26.5], [19.0, 26.5]]);
    let bar = Contour::rectangle([10.0, 10.0], [30.0, 13.0]);
    let region = Region::new(
        Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
        vec![left.clone(), right.clone(), bar.clone()],
    );
    let tool = Tool::flat_end_mill(1, 1.0);
    let p = pocket(&op(region.clone()), &tool).unwrap();
    assert_no_gouge_within(&region, 0.5, &p, 0.0, NEAR);
    assert_strokes_kept(
        &[
            ("the left leg", left),
            ("the right leg", right),
            ("the bar", bar),
        ],
        0.5,
        &p,
        0.0,
    );
    assert_rapids_above(&p, 0.0);
    // The counter: a triangle over the bar, its incircle about (20, 16).
    let floor = cut_points(&p, -2.0 + 1e-6);
    assert!(
        floor
            .iter()
            .any(|q| (q[2] + 2.0).abs() < 1e-9 && (q[0] - 20.0).hypot(q[1] - 16.0) < 1.5),
        "the counter is not cleared"
    );
    assert_floor_cleared(&region, &tool, &p, -2.0);
}

/// Order by Depth: the plaque cut level by level with a deeper pocket of
/// it, each level kept off every stroke, its rapids over them.
#[test]
fn order_by_depth_keeps_every_stroke_at_every_level() {
    let tool = Tool::flat_end_mill(1, 2.0);
    let first = op(plaque());
    let mut deeper = op(plaque());
    deeper.depths.bottom = -3.0;
    deeper.stock_to_leave = 0.2;
    let p = pockets_by_depth(&[first, deeper], &tool).unwrap();
    assert_no_gouge_within(&plaque(), 1.0, &p, 0.0, NEAR);
    assert_strokes_kept(&strokes(), 1.0, &p, 0.0);
    assert_rapids_above(&p, 0.0);
}

fn square_with_island() -> Region {
    Region::new(
        Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
        vec![Contour::rectangle([15.0, 10.0], [25.0, 20.0])],
    )
}

/// A straight cut through an island is refused at the place it comes
/// nearer than the tool's radius, in words; over the island's top it is
/// not a cut into it.
#[test]
fn a_cut_through_an_island_is_refused_where_it_comes_too_near() {
    let region = square_with_island();
    let across = |z: f64| Toolpath {
        moves: vec![
            Move::Rapid {
                to: [5.0, 15.0, 5.0],
            },
            Move::Line {
                to: [5.0, 15.0, z],
                feed: 300.0,
            },
            Move::Line {
                to: [35.0, 15.0, z],
                feed: 1000.0,
            },
            Move::Rapid {
                to: [35.0, 15.0, 5.0],
            },
        ],
        ..Default::default()
    };
    let e = check_clearance(&region, 1.0, 0.0, &across(-1.0)).unwrap_err();
    assert_eq!(e.message, CUTS_INTO_AN_ISLAND);
    let at = e.at.expect("the place");
    assert!(at[0] > 13.5 && at[0] <= 15.0 + 1e-9, "{at:?}");
    assert!(
        (at[1] - 15.0).abs() < 1e-9 && (at[2] + 1.0).abs() < 1e-9,
        "{at:?}"
    );
    assert!(check_clearance(&region, 1.0, 0.0, &across(0.0)).is_ok());
}

/// Arcs are checked along the arc: a full circle 1.5 mm round a round
/// island keeps a 1 mm wall, one 0.5 mm round it does not.
#[test]
fn an_arc_is_checked_along_its_whole_sweep() {
    let region = Region::new(
        Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
        vec![Contour::circle([20.0, 15.0], 5.0)],
    );
    let round = |r: f64| Toolpath {
        moves: vec![
            Move::Rapid {
                to: [20.0 + r, 15.0, 5.0],
            },
            Move::Line {
                to: [20.0 + r, 15.0, -1.0],
                feed: 300.0,
            },
            Move::Arc {
                to: [20.0 + r, 15.0, -1.0],
                center: [20.0, 15.0],
                ccw: true,
                feed: 1000.0,
            },
            Move::Rapid {
                to: [20.0 + r, 15.0, 5.0],
            },
        ],
        ..Default::default()
    };
    assert!(check_clearance(&region, 1.0, 0.0, &round(6.5)).is_ok());
    let e = check_clearance(&region, 1.0, 0.0, &round(5.5)).unwrap_err();
    assert_eq!(e.message, CUTS_INTO_AN_ISLAND);
    // A cut that goes down outside the region is refused where it does.
    let outside = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [-3.0, 15.0, 5.0],
            },
            Move::Line {
                to: [-3.0, 15.0, -1.0],
                feed: 300.0,
            },
        ],
        ..Default::default()
    };
    let e = check_clearance(&region, 1.0, 0.0, &outside).unwrap_err();
    assert_eq!(e.message, CUTS_INTO_AN_ISLAND);
    assert_eq!(e.at, Some([-3.0, 15.0, -1.0]));
}

/// A rapid move sideways below the top, or down into the material, is
/// refused; one straight up out of the pocket is not.
#[test]
fn a_low_rapid_is_refused_and_one_up_out_of_the_pocket_is_not() {
    let region = square_with_island();
    let down = Move::Line {
        to: [5.0, 5.0, -1.0],
        feed: 300.0,
    };
    let low = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [5.0, 5.0, 5.0],
            },
            down,
            Move::Rapid {
                to: [10.0, 5.0, -1.0],
            },
        ],
        ..Default::default()
    };
    let e = check_clearance(&region, 1.0, 0.0, &low).unwrap_err();
    assert_eq!(e.message, RAPID_IN_THE_MATERIAL);
    assert_eq!(e.at, Some([5.0, 5.0, -1.0]));
    let into = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [5.0, 5.0, 5.0],
            },
            Move::Rapid {
                to: [5.0, 5.0, -1.0],
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        check_clearance(&region, 1.0, 0.0, &into)
            .unwrap_err()
            .message,
        RAPID_IN_THE_MATERIAL
    );
    let up = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [5.0, 5.0, 5.0],
            },
            down,
            Move::Rapid {
                to: [5.0, 5.0, 2.0],
            },
            Move::Rapid {
                to: [10.0, 5.0, 2.0],
            },
        ],
        ..Default::default()
    };
    assert!(check_clearance(&region, 1.0, 0.0, &up).is_ok());
}

/// An island whose outline crosses itself cannot be made one with
/// anything: whatever the offsets give, no toolpath that cuts into it is
/// issued; a refusal of the pocket's says where.
#[test]
fn no_toolpath_into_an_island_whose_outline_crosses_itself() {
    let twisted = Contour::polygon(&[[15.0, 10.0], [25.0, 22.0], [25.0, 10.0], [15.0, 18.0]]);
    let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![twisted]);
    let tool = Tool::flat_end_mill(1, 2.0);
    match pocket(&op(region.clone()), &tool) {
        Ok(p) => {
            // Within the check's tolerance and the step it measures at.
            assert_no_gouge_within(&region, 1.0, &p, 0.0, 0.07);
            assert_rapids_above(&p, 0.0);
        }
        Err(e) if e.message == CUTS_INTO_AN_ISLAND => assert!(e.at.is_some(), "{e:?}"),
        Err(e) => assert!(!e.message.is_empty()),
    }
}
