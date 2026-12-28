// SPDX-License-Identifier: MIT
//! Living Hinge's planning on its own (mitcad#7214): the lattice counted by
//! hand, centred and anchored; each mode of the edges at a straight edge of
//! the plate, a slanted one and a loop kept clear; the plate in one piece;
//! the names through a wider area; the refusals. The planner's own cases
//! are beside it (`third_party/solidcraft/living_hinge/tests.rs`).

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};

use super::*;
use crate::features::cell_grid::plan::{KeepOuts, plan_with};

fn polygon(first: u32, points: &[[f64; 2]]) -> ProfileLoop {
    let n = points.len() as u32;
    let id = |i: u32| EntityUid(first + (i % n));
    ProfileLoop {
        segments: (0..n)
            .map(|i| ProfileSegment {
                key: SegmentKey::between(id(i), id(i + n - 1), id(i + 1)),
                geometry: SegmentGeometry::Line {
                    start: points[i as usize],
                    end: points[((i + 1) % n) as usize],
                },
            })
            .collect(),
    }
}

fn rectangle(first: u32, min: [f64; 2], max: [f64; 2]) -> ProfileLoop {
    polygon(first, &[min, [max[0], min[1]], max, [min[0], max[1]]])
}

fn outline(loops: &[ProfileLoop]) -> Vec<SegmentGeometry> {
    // In no order, as a body's section comes.
    let mut curves: Vec<SegmentGeometry> = loops
        .iter()
        .flat_map(|l| &l.segments)
        .map(|s| s.geometry.clone())
        .collect();
    curves.reverse();
    curves.swap(0, 2);
    curves
}

fn spec(edge_slits: EdgeSlits) -> HingeSpec {
    HingeSpec {
        slit_length: 20.0,
        gap: 3.0,
        pitch: 1.5,
        slit_width: 0.2,
        angle: 0.0,
        anchor: None,
        edge_slits,
        margin: 0.0,
    }
}

/// The middles of the slits along the rows, by row.
fn row(plan: &HingePlan, row: i64) -> Vec<(f64, f64)> {
    plan.slits
        .iter()
        .filter(|s| s.index[0] == row)
        .map(|s| (s.start[0], s.end[0]))
        .collect()
}

fn close(got: &[(f64, f64)], want: &[(f64, f64)]) {
    assert_eq!(got.len(), want.len(), "{got:?} against {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g.0 - w.0).abs() < 1e-9 && (g.1 - w.1).abs() < 1e-9,
            "{got:?} against {want:?}"
        );
    }
}

/// A 100 x 60 area inside a larger plate: rows 1.5 apart over 60 mm,
/// `floor((60 - 0.2) / 1.5) + 1 = 40`, so 20 on either side of the middle;
/// along them the slits lie 23 apart, a quarter of that from the middle.
/// Every end is closed, so a slit keeps 0.1 from it.
#[test]
fn the_lattice_of_a_100_by_60_area() {
    let area = [rectangle(1, [-50.0, -30.0], [50.0, 30.0])];
    let plate = outline(&[rectangle(10, [-80.0, -60.0], [80.0, 60.0])]);
    let plan = plan(&area, &plate, &spec(EdgeSlits::RunOut)).unwrap();
    assert_eq!(plan.rows, 40);
    let heights: BTreeSet<i64> = plan
        .slits
        .iter()
        .map(|s| (s.start[1] * 1000.0).round() as i64)
        .collect();
    let want: BTreeSet<i64> = (0..40).map(|k| (k * 1500) - 29_250).collect();
    assert_eq!(heights, want);
    // Row 0 is the lower of the middle two, half a row below the middle:
    // its slits' middles at 23 (j - 1/4). The centre lines are 19.8 long.
    // The outermost slit's middle at 63.25 or beyond meets nothing.
    close(
        &row(&plan, 0),
        &[
            (-49.9, -41.85),
            (-38.65, -18.85),
            (-15.65, 4.15),
            (7.35, 27.15),
            (30.35, 49.9),
        ],
    );
    // The next row lies half a period, 11.5, on.
    close(
        &row(&plan, 1),
        &[
            (-49.9, -30.35),
            (-27.15, -7.35),
            (-4.15, 15.65),
            (18.85, 38.65),
            (41.85, 49.9),
        ],
    );
    assert_eq!(plan.slits.len(), 200);
    assert_eq!((plan.whole, plan.shortened, plan.run_out), (120, 80, 0));
}

/// Anchored, a slit of row 0 has its middle on the anchor.
#[test]
fn an_anchor_holds_a_slits_middle() {
    let area = [rectangle(1, [-50.0, -30.0], [50.0, 30.0])];
    let plate = outline(&[rectangle(10, [-80.0, -60.0], [80.0, 60.0])]);
    let anchored = HingeSpec {
        anchor: Some([4.0, 0.7]),
        ..spec(EdgeSlits::RunOut)
    };
    let plan = plan(&area, &plate, &anchored).unwrap();
    let middle = plan.slits.iter().find(|s| s.index == [0, 0]).unwrap();
    assert!((middle.start[0] - (4.0 - 9.9)).abs() < 1e-9);
    assert!((middle.end[0] - (4.0 + 9.9)).abs() < 1e-9);
    assert!((middle.start[1] - 0.7).abs() < 1e-9);
    // Rows at 0.7 + 1.5 k strictly inside -30 .. 30.
    let rows: BTreeSet<i64> = plan.slits.iter().map(|s| s.index[0]).collect();
    assert_eq!((rows.first(), rows.last()), (Some(&-20), Some(&19)));
}

/// The band of a 100 x 60 plate from x 30 to 70 with the slits across it:
/// 27 rows, both ends of each the plate's edge.
fn band(edge_slits: EdgeSlits) -> HingePlan {
    let area = [rectangle(1, [30.0, 0.0], [70.0, 60.0])];
    let plate = outline(&[rectangle(10, [0.0, 0.0], [100.0, 60.0])]);
    let across = HingeSpec {
        angle: FRAC_PI_2,
        ..spec(edge_slits)
    };
    plan(&area, &plate, &across).unwrap()
}

#[test]
fn the_modes_at_a_straight_edge_of_the_plate() {
    let run_out = band(EdgeSlits::RunOut);
    assert_eq!(run_out.rows, 27);
    assert_eq!(
        (run_out.whole, run_out.shortened, run_out.run_out),
        (41, 26, 28)
    );
    assert_eq!(run_out.stopped, 0);
    // 1366 mm of centre line inside, 67 whole round ends and 28 half ones.
    let area = 1366.0 * 0.2 + PI * 0.01 * (67.0 + 14.0);
    assert!((run_out.open_area - area).abs() < 1e-9);
    // The middle row keeps min(3 / 2, 1.5 - 0.2) = 1.3 of the plate at its
    // ends; the rows beside it run out.
    let ends = |row: i64| {
        let of: Vec<[f64; 2]> = run_out
            .slits
            .iter()
            .filter(|s| s.index[0] == row)
            .flat_map(|s| [s.start, s.end])
            .collect();
        let low = of.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let high = of.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        [low, high]
    };
    assert!((ends(0)[0] - 1.4).abs() < 1e-9 && (ends(0)[1] - 58.6).abs() < 1e-9);
    for row in [-1, 1] {
        assert!((ends(row)[0] + 1.4).abs() < 1e-9 && (ends(row)[1] - 61.4).abs() < 1e-9);
    }

    // The two that leave a border say how many slits stop before the edge.
    let shortened = band(EdgeSlits::Shorten);
    assert_eq!((shortened.whole, shortened.shortened), (41, 54));
    assert_eq!((shortened.run_out, shortened.stopped), (0, 28));
    let whole = band(EdgeSlits::Whole);
    assert_eq!((whole.whole, whole.shortened, whole.run_out), (41, 0, 0));
    assert_eq!(whole.stopped, 28);
}

/// Rows that fit the area exactly are all cut, whichever way the area is
/// turned and drawn: 40 mm for slits 1 wide with rows 3 apart are 14 rows,
/// the outermost touching the area's sides.
#[test]
fn rows_that_just_fit_are_all_there() {
    for degrees in [0.0_f64, 30.0, 90.0, 180.0, 270.0] {
        let angle = degrees.to_radians();
        let (s, c) = angle.sin_cos();
        // Along the slits 60, across them 100, the area 30 to 70 of it.
        let turned = |points: [[f64; 2]; 4]| points.map(|[u, v]| [u * c - v * s, u * s + v * c]);
        let plate = polygon(
            10,
            &turned([[0.0, 0.0], [60.0, 0.0], [60.0, 100.0], [0.0, 100.0]]),
        );
        let mut corners = turned([[0.0, 30.0], [60.0, 30.0], [60.0, 70.0], [0.0, 70.0]]);
        for _ in 0..2 {
            let values = HingeSpec {
                pitch: 3.0,
                slit_width: 1.0,
                angle,
                ..spec(EdgeSlits::RunOut)
            };
            let plan = plan(
                &[polygon(1, &corners)],
                &outline(std::slice::from_ref(&plate)),
                &values,
            )
            .unwrap();
            let rows: BTreeSet<i64> = plan.slits.iter().map(|s| s.index[0]).collect();
            assert_eq!(rows, (-6..=7).collect::<BTreeSet<i64>>(), "{degrees}");
            assert_eq!(
                (plan.rows, plan.whole, plan.shortened, plan.run_out),
                (14, 28, 0, 14),
                "{degrees}"
            );
            corners.reverse();
        }
    }
}

/// At an edge the rows meet at less than 60 degrees nothing runs out; at a
/// steeper one it does.
#[test]
fn no_slit_runs_out_at_a_flat_slant() {
    let ran_out = |top: f64| {
        // The right end of the plate leans over by `top` from the bottom.
        let loops = [polygon(
            10,
            &[[0.0, 0.0], [80.0, 0.0], [80.0 + top, 40.0], [0.0, 40.0]],
        )];
        let area = [polygon(
            1,
            &[[20.0, 0.0], [80.0, 0.0], [80.0 + top, 40.0], [20.0, 40.0]],
        )];
        plan(&area, &outline(&loops), &spec(EdgeSlits::RunOut))
            .unwrap()
            .run_out
    };
    assert!(ran_out(0.0) > 0);
    // 40 over 15: 69 degrees to the rows.
    assert!(ran_out(15.0) > 0);
    // 40 over 40: 45 degrees.
    assert_eq!(ran_out(40.0), 0);
}

/// A loop inside the area is kept clear in every mode, and the margin is
/// kept from it.
#[test]
fn a_loop_inside_the_area_is_kept_clear() {
    let area = [
        rectangle(1, [-50.0, -30.0], [50.0, 30.0]),
        rectangle(5, [-8.0, -8.0], [8.0, 8.0]),
    ];
    let plate = outline(&[rectangle(10, [-80.0, -60.0], [80.0, 60.0])]);
    for edge_slits in [EdgeSlits::RunOut, EdgeSlits::Shorten, EdgeSlits::Whole] {
        for margin in [0.0, 1.0] {
            let values = HingeSpec {
                margin,
                ..spec(edge_slits)
            };
            let plan = plan(&area, &plate, &values).unwrap();
            assert_eq!(plan.run_out, 0);
            for slit in &plan.slits {
                let v = slit.start[1];
                let keep = 0.1 + margin - 1e-9;
                if v.abs() < 8.0 {
                    assert!(
                        slit.end[0] <= -8.0 - keep || slit.start[0] >= 8.0 + keep,
                        "{edge_slits:?} {margin}: {slit:?}"
                    );
                }
            }
        }
    }
    // The same loop is what Cell Grid keeps clear: one reading of a field.
    let grid = plan_with(
        &area,
        &KeepOuts::default(),
        &crate::features::cell_grid::plan::GridSpec {
            shape: crate::features::cell_grid::plan::CellShape::Square,
            sides: 4,
            rows: crate::features::cell_grid::plan::CellRows::Square,
            size: 4.0,
            web: 2.0,
            angle: 0.0,
            anchor: [0.0, 0.0],
            clip: crate::features::cell_grid::plan::CellClip::Whole,
            keepout_clip: crate::features::cell_grid::plan::CellClip::Whole,
            margin: 0.0,
        },
    )
    .unwrap();
    assert!(grid.cells.iter().all(|c| c.index != [0, 0]));
}

/// How many pieces a 100 x 60 plate is in after the slits, on a grid fine
/// enough for the strips between them.
fn pieces_left(plan: &HingePlan) -> usize {
    const STEP: f64 = 0.5;
    let (nx, ny) = (200usize, 120usize);
    let cut = |x: f64, y: f64| {
        plan.slits.iter().any(|s| {
            let (d, p) = (
                [s.end[0] - s.start[0], s.end[1] - s.start[1]],
                [x - s.start[0], y - s.start[1]],
            );
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                ((p[0] * d[0] + p[1] * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p[0] - t * d[0]).hypot(p[1] - t * d[1]) < s.width / 2.0
        })
    };
    let mut free: Vec<bool> = (0..nx * ny)
        .map(|k| {
            !cut(
                ((k % nx) as f64 + 0.5) * STEP,
                ((k / nx) as f64 + 0.5) * STEP,
            )
        })
        .collect();
    let mut found = 0;
    let mut open = Vec::new();
    for k in 0..nx * ny {
        if !free[k] {
            continue;
        }
        found += 1;
        free[k] = false;
        open.push(k);
        while let Some(at) = open.pop() {
            let (i, j) = (at % nx, at / nx);
            let mut step = |to: usize| {
                if free[to] {
                    free[to] = false;
                    open.push(to);
                }
            };
            if i > 0 {
                step(at - 1);
            }
            if i + 1 < nx {
                step(at + 1);
            }
            if j > 0 {
                step(at - nx);
            }
            if j + 1 < ny {
                step(at + nx);
            }
        }
    }
    found
}

/// Neither an area across the whole plate nor one inside it, nor one over
/// the plate's end, cuts a piece off, in any mode.
#[test]
fn no_piece_comes_loose() {
    let plate = outline(&[rectangle(10, [0.0, 0.0], [100.0, 60.0])]);
    let areas = [
        ([30.0, 0.0], [70.0, 60.0]),
        ([30.0, 10.0], [70.0, 50.0]),
        ([60.0, 0.0], [100.0, 60.0]),
        ([0.0, 0.0], [100.0, 60.0]),
    ];
    for (min, max) in areas {
        for edge_slits in [EdgeSlits::RunOut, EdgeSlits::Shorten, EdgeSlits::Whole] {
            // Slits 0.8 wide and rows 4 apart, for the grid.
            let values = HingeSpec {
                pitch: 4.0,
                slit_width: 0.8,
                angle: FRAC_PI_2,
                ..spec(edge_slits)
            };
            let plan = plan(&[rectangle(1, min, max)], &plate, &values).unwrap();
            assert_eq!(pieces_left(&plan), 1, "{min:?} {max:?} {edge_slits:?}");
        }
    }
}

/// A wider and higher area adds slits outside; those of the middle keep
/// their places and names. Two areas side by side are one.
#[test]
fn the_names_stay_when_the_area_grows_and_neighbours_are_one_area() {
    let plate = outline(&[rectangle(10, [-90.0, -60.0], [90.0, 60.0])]);
    let of = |loops: &[ProfileLoop]| plan(loops, &plate, &spec(EdgeSlits::RunOut)).unwrap();
    let small = of(&[rectangle(1, [-50.0, -30.0], [50.0, 30.0])]);
    // 6 mm more: 4 more rows, two on either side.
    let large = of(&[rectangle(1, [-73.0, -33.0], [73.0, 33.0])]);
    assert_eq!((small.rows, large.rows), (40, 44));
    let mut kept = 0;
    for slit in &small.slits {
        let Some(same) = large.slits.iter().find(|s| s.index == slit.index) else {
            panic!("{:?} is gone", slit.index);
        };
        assert!((same.start[1] - slit.start[1]).abs() < 1e-9);
        if (same.start[0] - slit.start[0]).abs() < 1e-9 {
            kept += 1;
        }
    }
    assert!(kept >= small.whole, "{kept}");

    let halves = of(&[
        polygon(
            1,
            &[[-50.0, -30.0], [0.0, -30.0], [0.0, 30.0], [-50.0, 30.0]],
        ),
        polygon(5, &[[0.0, -30.0], [50.0, -30.0], [50.0, 30.0], [0.0, 30.0]]),
    ]);
    assert_eq!(halves.slits.len(), small.slits.len());
    for (a, b) in halves.slits.iter().zip(&small.slits) {
        assert!((a.start[0] - b.start[0]).abs() < 1e-9 && (a.end[0] - b.end[0]).abs() < 1e-9);
    }
}

/// The region of a slit is its stadium, and its sides' numbers its own.
#[test]
fn a_slit_is_a_stadium() {
    let plan = band(EdgeSlits::RunOut);
    let mut seen = BTreeSet::new();
    for slit in &plan.slits {
        let curve = |index: [i64; 2], side: u32| {
            EntityUid(side + 128 * (2048 * (index[0] + 1024) as u32 + (index[1] + 1024) as u32))
        };
        let region = slit.region(curve);
        let sides = &region.loops[0].segments;
        assert_eq!(sides.len(), 4);
        for side in sides {
            assert!(seen.insert(side.key.to_string()), "{} twice", side.key);
        }
        let SegmentGeometry::Line { start, end } = &sides[0].geometry else {
            panic!("a line first")
        };
        let length = (end[0] - start[0]).hypot(end[1] - start[1]);
        let line = (slit.end[0] - slit.start[0]).hypot(slit.end[1] - slit.start[1]);
        assert!((length - line).abs() < 1e-9);
        let SegmentGeometry::Arc { center, radius, .. } = &sides[1].geometry else {
            panic!("a round end next")
        };
        assert_eq!((*center, *radius), (slit.end, 0.1));
    }
}

#[test]
fn the_refusals_are_in_words() {
    let area = [rectangle(1, [30.0, 0.0], [70.0, 60.0])];
    let plate = outline(&[rectangle(10, [0.0, 0.0], [100.0, 60.0])]);
    let base = spec(EdgeSlits::RunOut);
    let refused = |values: HingeSpec| plan(&area, &plate, &values).unwrap_err();
    let cases = [
        (
            HingeSpec {
                slit_length: 0.0,
                ..base
            },
            "the slit length must be greater than zero",
        ),
        (
            HingeSpec { gap: -1.0, ..base },
            "the slit gap must be greater than zero",
        ),
        (
            HingeSpec {
                slit_width: 0.0,
                ..base
            },
            "the slit width must be greater than zero",
        ),
        (
            HingeSpec { pitch: 0.2, ..base },
            "the row pitch must be larger than the slit width of 0.2 mm",
        ),
        (
            HingeSpec {
                slit_length: 0.2,
                ..base
            },
            "a slit must be longer than its width of 0.2 mm",
        ),
        (
            HingeSpec {
                margin: -0.1,
                ..base
            },
            "the margin must not be negative",
        ),
    ];
    for (values, words) in cases {
        assert_eq!(refused(values), words);
    }
    let whole = HingeSpec {
        slit_length: 70.0,
        edge_slits: EdgeSlits::Whole,
        ..base
    };
    assert!(refused(whole).starts_with("no slit fits in the area"));
    // 1.5 mm slits: more than a feature cuts, counted before anything is.
    let many = refused(HingeSpec {
        slit_length: 1.5,
        gap: 0.5,
        pitch: 0.5,
        ..base
    });
    assert!(
        many.starts_with("the hinge has ") && many.contains(" slits, more than the 1000 "),
        "{many}"
    );
    // The same words when the lattice alone is too large to look at.
    let huge = refused(HingeSpec {
        slit_length: 0.03,
        gap: 0.01,
        pitch: 0.02,
        slit_width: 0.01,
        ..base
    });
    assert!(
        huge.contains("more than the 1000 one Living Hinge cuts"),
        "{huge}"
    );
}
