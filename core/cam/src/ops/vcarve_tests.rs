// SPDX-License-Identifier: MIT
//! V-Carve (mitcad#5828): the depth from the width of the outlines, tips
//! risen into, counters and islands kept, round dots plunged, open corners
//! pruned by the Sharp Corner Angle, the Flat Depth's floor cleared by
//! rings, Maximum Stepdown's passes, the fitting's savings within the
//! tolerance, and every cut checked here on its own: the cone never
//! reaches past a wall.

use super::*;
use crate::geom::{Contour, Region};
use crate::toolpath::{Move, move_points};

/// Points at most `step` apart along the toolpath's cutting moves (not
/// its rapids), their ends included.
pub(super) fn sampled_cuts(path: &Toolpath, step: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut from: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let Some(f) = from
            && !matches!(m, Move::Rapid { .. })
        {
            let mut a = f;
            for b in move_points(f, m, 0.001) {
                let len = (b[0] - a[0]).hypot(b[1] - a[1]).max((b[2] - a[2]).abs());
                let n = ((len / step).ceil() as usize).max(1);
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    out.push([
                        a[0] + (b[0] - a[0]) * t,
                        a[1] + (b[1] - a[1]) * t,
                        a[2] + (b[2] - a[2]) * t,
                    ]);
                }
                a = b;
            }
        }
        from = Some(m.to());
    }
    out
}

/// Like [`sampled_cuts`], without the straight plunges (the cutting moves
/// that go only down or up).
fn sampled_along(path: &Toolpath, step: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut from: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let Some(f) = from
            && !matches!(m, Move::Rapid { .. })
        {
            let mut a = f;
            for b in move_points(f, m, 0.001) {
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                if len > 1e-9 {
                    let n = ((len / step).ceil() as usize).max(1);
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        out.push([
                            a[0] + (b[0] - a[0]) * t,
                            a[1] + (b[1] - a[1]) * t,
                            a[2] + (b[2] - a[2]) * t,
                        ]);
                    }
                }
                a = b;
            }
        }
        from = Some(m.to());
    }
    out
}

/// The lowest Z the toolpath cuts at.
pub(super) fn deepest_cut(path: &Toolpath) -> f64 {
    sampled_cuts(path, 1.0)
        .iter()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min)
}

/// A V-bit of `angle` with a tip `tip_diameter` wide, `diameter` across.
pub(super) fn vbit(angle: f64, tip_diameter: f64, diameter: f64) -> Tool {
    Tool {
        number: 3,
        name: "V-bit".into(),
        shape: ToolShape::VBit {
            angle,
            tip_diameter,
        },
        diameter,
        flute_length: 12.0,
        length: 30.0,
        flutes: 2,
        cutting: None,
        shank: None,
    }
}

/// A V-Carve of the regions, their tops at Z 0.
pub(super) fn op_of(regions: Vec<Region>) -> VCarveOp {
    VCarveOp {
        areas: regions
            .into_iter()
            .map(|region| VCarveArea {
                region,
                top: 0.0,
                letter: None,
            })
            .collect(),
        direction: Direction::Climb,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        start_depth: 0.0,
        flat_depth: None,
        step_down: None,
        sharp_corner_angle: DEFAULT_SHARP_CORNER_ANGLE,
        tolerance: DEFAULT_TOLERANCE,
        flat_stepover: None,
        preserve_order: false,
        cleared_by: Vec::new(),
        corner_sharpen: false,
    }
}

pub(super) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    Region::new(Contour::rectangle([x0, y0], [x1, y1]), Vec::new())
}

/// A regular polygon of `n` corners `radius` from the origin.
pub(super) fn regular(n: usize, radius: f64) -> Region {
    let pts: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect();
    Region::new(Contour::polygon(&pts), Vec::new())
}

/// A five-pointed star: its tips `outer` and its inner corners `inner`
/// from the origin.
fn star(outer: f64, inner: f64) -> (Region, Vec<[f64; 2]>) {
    let mut pts = Vec::new();
    let mut tips = Vec::new();
    for k in 0..10 {
        let a = std::f64::consts::PI / 2.0 + std::f64::consts::TAU * k as f64 / 10.0;
        let r = if k % 2 == 0 { outer } else { inner };
        let p = [r * a.cos(), r * a.sin()];
        if k % 2 == 0 {
            tips.push(p);
        }
        pts.push(p);
    }
    (Region::new(Contour::polygon(&pts), Vec::new()), tips)
}

/// Checks every cut point on its own: inside an area, and the cone's
/// radius at the area's top (Z 0) at most the distance to its nearest
/// wall, within the tolerance.
pub(super) fn assert_inside(op: &VCarveOp, tool: &Tool, path: &Toolpath) {
    let ToolShape::VBit {
        angle,
        tip_diameter,
    } = tool.shape
    else {
        panic!("a V-bit");
    };
    let tan = (angle / 2.0).to_radians().tan();
    for p in sampled_cuts(path, 0.02) {
        if p[2] >= -1e-9 {
            continue;
        }
        let width = tip_diameter / 2.0 + (-p[2]) * tan;
        let room = op
            .areas
            .iter()
            .filter(|a| inside_region(&a.region, [p[0], p[1]]))
            .map(|a| region_distance(&a.region, [p[0], p[1]]))
            .fold(-1.0, f64::max);
        assert!(
            width <= room + op.tolerance + 1e-6,
            "the cone at {p:?} is {width:.4} wide, the walls {room:.4} away"
        );
    }
}

#[test]
fn a_2_mm_stroke_reaches_1_mm_with_a_pointed_90_degree_bit() {
    let op = op_of(vec![rect(0.0, 0.0, 20.0, 2.0)]);
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    assert!(
        (deepest_cut(&carved.toolpath) + 1.0).abs() < 1e-6,
        "{}",
        deepest_cut(&carved.toolpath)
    );
    assert_inside(&op, &tool, &carved.toolpath);
    assert!(carved.notes.is_empty(), "{:?}", carved.notes);
}

#[test]
fn a_2_mm_stroke_reaches_0_9_mm_with_a_0_2_mm_tip() {
    let op = op_of(vec![rect(0.0, 0.0, 20.0, 2.0)]);
    let tool = vbit(90.0, 0.2, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    assert!(
        (deepest_cut(&carved.toolpath) + 0.9).abs() < 1e-6,
        "{}",
        deepest_cut(&carved.toolpath)
    );
    assert_inside(&op, &tool, &carved.toolpath);
}

#[test]
fn a_60_degree_bit_goes_deeper_by_its_angle() {
    let op = op_of(vec![rect(0.0, 0.0, 20.0, 2.0)]);
    let tool = vbit(60.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    let expected = 1.0 / 30f64.to_radians().tan();
    assert!((deepest_cut(&carved.toolpath) + expected).abs() < 1e-6);
    assert_inside(&op, &tool, &carved.toolpath);
}

#[test]
fn a_star_rises_into_its_tips() {
    let (region, tips) = star(10.0, 4.0);
    for (angle, tip) in [(90.0, 0.0), (60.0, 0.0), (90.0, 0.2)] {
        let op = op_of(vec![region.clone()]);
        let tool = vbit(angle, tip, 12.0);
        let carved = vcarve(&op, &tool).unwrap();
        let cuts = sampled_cuts(&carved.toolpath, 0.02);
        for t in &tips {
            // The path runs out into each tip, rising to the top there.
            let (near, z) = cuts
                .iter()
                .map(|p| ((p[0] - t[0]).hypot(p[1] - t[1]), p[2]))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            let reach = if tip > 0.0 { 1.0 } else { 0.05 };
            assert!(
                near < reach,
                "{angle}°, tip {tip}: {near} from the tip {t:?}"
            );
            assert!(z > -0.05, "{angle}°, tip {tip}: {z} deep at the tip");
        }
        assert_inside(&op, &tool, &carved.toolpath);
    }
}

#[test]
fn a_ring_is_carved_along_its_middle_and_keeps_its_counter() {
    let region = Region::new(
        Contour::circle([0.0, 0.0], 5.0),
        vec![Contour::circle([0.0, 0.0], 3.0)],
    );
    let op = op_of(vec![region]);
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    let cuts: Vec<[f64; 3]> = sampled_cuts(&carved.toolpath, 0.05)
        .into_iter()
        .filter(|p| p[2] < -1e-9)
        .collect();
    assert!(!cuts.is_empty());
    for p in &cuts {
        let r = p[0].hypot(p[1]);
        assert!((r - 4.0).abs() < 0.02, "{p:?} is {r} from the middle");
    }
    // Along the ring (not on the plunge into it) the tip is 1 mm deep:
    // the fitting raises it by at most the tolerance. The counter's chords
    // (within a quarter of the tolerance) lie inside its circle and widen
    // the ring, and the diagram's 1 µm grid moves its walls: the exact
    // path of the sampled outlines may be that much deeper (mitcad#5917;
    // a bound of 1 nm failed at 9.8 nm deeper).
    let noise = (op.tolerance / 4.0 + 2.0 / SCALE) / (90f64 / 2.0).to_radians().tan();
    let along: Vec<[f64; 3]> = sampled_along(&carved.toolpath, 0.05)
        .into_iter()
        .filter(|p| p[2] < -1e-9)
        .collect();
    assert!(!along.is_empty());
    for p in &along {
        assert!(
            p[2] >= -1.0 - noise && p[2] <= -1.0 + 2.0 * op.tolerance,
            "{p:?}"
        );
    }
    // All the way round.
    for k in 0..36 {
        let a = std::f64::consts::TAU * k as f64 / 36.0;
        assert!(
            along
                .iter()
                .any(|p| (p[0] - 4.0 * a.cos()).hypot(p[1] - 4.0 * a.sin()) < 0.5),
            "nothing cut near {} degrees",
            k * 10
        );
    }
    assert_inside(&op, &tool, &carved.toolpath);
    // The fitting drops most of the sampled centre line, within the
    // tolerance.
    let s = carved.stats;
    assert!(s.moves < s.raw_moves, "{s:?}");
    assert!(s.max_xy_error <= op.tolerance + 1e-9, "{s:?}");
}

#[test]
fn a_round_dot_is_one_plunge_at_its_middle() {
    let op = op_of(vec![Region::new(
        Contour::circle([3.0, 4.0], 0.5),
        Vec::new(),
    )]);
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    let cuts: Vec<[f64; 3]> = sampled_cuts(&carved.toolpath, 0.05)
        .into_iter()
        .filter(|p| p[2] < -1e-9)
        .collect();
    assert!(!cuts.is_empty());
    for p in &cuts {
        assert!((p[0] - 3.0).hypot(p[1] - 4.0) < 0.02, "{p:?}");
    }
    // As deep as the dot is round, less what its chords (a quarter of the
    // tolerance) and the fitting (at most the tolerance) take; never
    // deeper.
    let deepest = deepest_cut(&carved.toolpath);
    assert!(
        deepest >= -0.5 - 1e-6 && deepest <= -0.5 + 1.25 * op.tolerance + 1e-6,
        "{deepest}"
    );
    assert_inside(&op, &tool, &carved.toolpath);
}

#[test]
fn the_sharp_corner_angle_prunes_the_open_corners() {
    // A dodecagon's corners are 150 degrees: followed at 160 and 170,
    // pruned at 120 (one plunge in the middle).
    let region = regular(12, 3.0);
    let corners: Vec<[f64; 2]> = region.outer.vertices.iter().map(|v| v.pos()).collect();
    let tool = vbit(90.0, 0.0, 12.0);
    for (sharp, followed) in [(120.0, false), (160.0, true), (170.0, true)] {
        let mut op = op_of(vec![region.clone()]);
        op.sharp_corner_angle = sharp;
        let carved = vcarve(&op, &tool).unwrap();
        let cuts = sampled_cuts(&carved.toolpath, 0.02);
        let reached = corners
            .iter()
            .all(|c| cuts.iter().any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < 0.05));
        assert_eq!(reached, followed, "Sharp Corner Angle {sharp}");
        let middle = 3.0 * 15f64.to_radians().cos();
        assert!(
            (deepest_cut(&carved.toolpath) + middle).abs() < 0.01,
            "{sharp}"
        );
        assert_inside(&op, &tool, &carved.toolpath);
    }
}

#[test]
fn counters_and_islands_are_never_cut() {
    // A letter-like frame 2 mm wide round a counter.
    let region = Region::new(
        Contour::rectangle([0.0, 0.0], [10.0, 8.0]),
        vec![Contour::rectangle([2.0, 2.0], [8.0, 6.0])],
    );
    let op = op_of(vec![region]);
    for tool in [
        vbit(90.0, 0.0, 6.0),
        vbit(60.0, 0.0, 6.0),
        vbit(90.0, 0.3, 6.0),
    ] {
        let carved = vcarve(&op, &tool).unwrap();
        assert_inside(&op, &tool, &carved.toolpath);
        for p in sampled_cuts(&carved.toolpath, 0.05) {
            if p[2] < -1e-9 {
                assert!(
                    !(p[0] > 2.0 && p[0] < 8.0 && p[1] > 2.0 && p[1] < 6.0),
                    "{p:?}"
                );
            }
        }
    }
}

#[test]
fn a_stroke_narrower_than_the_tip_is_not_cut_and_noted() {
    let op = op_of(vec![rect(0.0, 0.0, 20.0, 0.3)]);
    let tool = vbit(90.0, 0.5, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    assert!(
        carved.notes.iter().any(|n| n == NARROW),
        "{:?}",
        carved.notes
    );
    assert!(
        sampled_cuts(&carved.toolpath, 0.05)
            .iter()
            .all(|p| p[2] >= -1e-9)
    );
}

#[test]
fn a_flat_depth_clears_the_floor_with_rings() {
    let op = VCarveOp {
        flat_depth: Some(1.0),
        ..op_of(vec![rect(0.0, 0.0, 20.0, 10.0)])
    };
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    assert!((deepest_cut(&carved.toolpath) + 1.0).abs() < 1e-6);
    let cuts = sampled_cuts(&carved.toolpath, 0.05);
    // The wall's ring 1 mm inside at the Flat Depth, and the middle cut.
    assert!(cuts.iter().any(|p| (p[0] - 1.0).abs() < 1e-6
        && p[1] > 4.0
        && p[1] < 6.0
        && (p[2] + 1.0).abs() < 1e-6));
    assert!(cuts.iter().any(|p| (p[0] - 10.0).abs() < 0.5
        && (p[1] - 5.0).abs() < 0.5
        && (p[2] + 1.0).abs() < 1e-6));
    assert_inside(&op, &tool, &carved.toolpath);
    // A pointed tip leaves ridges between the rings: noted.
    assert!(
        carved.notes.iter().any(|n| n.contains("ridges")),
        "{:?}",
        carved.notes
    );
    // A flat tip as wide as the rings are apart leaves none.
    let flat = vbit(90.0, 0.8, 6.0);
    let carved = vcarve(&op, &flat).unwrap();
    assert!(
        !carved.notes.iter().any(|n| n.contains("ridges")),
        "{:?}",
        carved.notes
    );
    assert_inside(&op, &flat, &carved.toolpath);
}

#[test]
fn a_bit_too_small_for_the_widest_parts_cuts_them_flat_and_says_so() {
    let op = op_of(vec![rect(0.0, 0.0, 20.0, 10.0)]);
    // Its cone is 1 mm high.
    let tool = vbit(90.0, 0.0, 2.0);
    let carved = vcarve(&op, &tool).unwrap();
    assert!((deepest_cut(&carved.toolpath) + 1.0).abs() < 1e-6);
    assert!(
        carved.notes.iter().any(|n| n.contains("Set a Flat Depth")),
        "{:?}",
        carved.notes
    );
    assert_inside(&op, &tool, &carved.toolpath);
}

#[test]
fn maximum_stepdown_cuts_in_passes_ending_on_the_full_path() {
    let one = op_of(vec![rect(0.0, 0.0, 30.0, 4.0)]);
    let passes = VCarveOp {
        step_down: Some(0.5),
        ..one.clone()
    };
    let tool = vbit(90.0, 0.0, 6.0);
    let single = vcarve(&one, &tool).unwrap();
    let stepped = vcarve(&passes, &tool).unwrap();
    assert!((deepest_cut(&stepped.toolpath) + 2.0).abs() < 1e-6);
    let cuts = sampled_cuts(&stepped.toolpath, 0.05);
    // Each level's pass held at its level along the middle.
    for level in [-0.5, -1.0, -1.5, -2.0] {
        assert!(
            cuts.iter().any(|p| (p[1] - 2.0).abs() < 1e-6
                && p[0] > 5.0
                && p[0] < 25.0
                && (p[2] - level).abs() < 1e-6),
            "no pass at {level}"
        );
    }
    assert!(stepped.toolpath.cut_length() > single.toolpath.cut_length() * 1.5);
    assert_inside(&passes, &tool, &stepped.toolpath);
}

#[test]
fn crossing_outlines_are_refused_in_words() {
    // A bow tie, its two halves of different sizes (one of the same size
    // encloses no area at all and is refused for that first).
    let region = Region::new(
        Contour::polygon(&[[0.0, 0.0], [10.0, 6.0], [10.0, 0.0], [0.0, 4.0]]),
        Vec::new(),
    );
    let e = vcarve(&op_of(vec![region]), &vbit(90.0, 0.0, 6.0)).unwrap_err();
    assert_eq!(e.message, CROSSING);
}

#[test]
fn an_area_with_crossing_outlines_is_left_out_and_the_others_are_carved() {
    // mitcad#5917: a 2 mm stroke, and beside it an area whose counter
    // runs along its outer outline's left side (overlapping lines): the
    // stroke is carved, the other area left out with a note in words.
    let stroke = rect(0.0, 0.0, 20.0, 2.0);
    let overlapping = Region::new(
        Contour::rectangle([30.0, 0.0], [40.0, 10.0]),
        vec![Contour::rectangle([30.0, 2.0], [34.0, 6.0])],
    );
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op_of(vec![stroke.clone(), overlapping.clone()]), &tool).unwrap();
    assert_eq!(carved.notes, vec![AREA_CROSSING.to_owned()]);
    let cuts: Vec<[f64; 3]> = sampled_cuts(&carved.toolpath, 0.5)
        .into_iter()
        .filter(|p| p[2] < -1e-6)
        .collect();
    assert!(!cuts.is_empty());
    // Only the stroke is cut, 1 mm deep at most.
    assert!(cuts.iter().all(|p| p[0] < 20.0 + 1e-6), "{cuts:?}");
    assert!((deepest_cut(&carved.toolpath) + 1.0).abs() < 0.02);
    // The stroke alone gives the same cuts as with the other area left out.
    let alone = vcarve(&op_of(vec![stroke]), &tool).unwrap();
    assert!(alone.notes.is_empty(), "{:?}", alone.notes);
    assert!((alone.toolpath.cut_length() - carved.toolpath.cut_length()).abs() < 1e-6);
    // The overlapping area alone is still refused.
    let e = vcarve(&op_of(vec![overlapping]), &tool).unwrap_err();
    assert_eq!(e.message, CROSSING);
}

#[test]
fn an_end_mill_is_refused() {
    let tool = Tool::flat_end_mill(1, 6.0);
    let e = vcarve(&op_of(vec![rect(0.0, 0.0, 20.0, 2.0)]), &tool).unwrap_err();
    assert_eq!(e.message, NOT_A_V_BIT);
}

/// The two refusals with a limit in them read the same with the limit a
/// value of the sentence (mitcad#6503).
#[test]
fn a_tolerance_out_of_range_and_an_area_too_large_are_refused_with_their_limits() {
    let tool = vbit(90.0, 0.0, 6.0);
    for tolerance in [0.0, 0.000_099, 1.001, f64::NAN, f64::INFINITY] {
        let mut op = op_of(vec![rect(0.0, 0.0, 20.0, 2.0)]);
        op.tolerance = tolerance;
        let e = vcarve(&op, &tool).unwrap_err();
        assert_eq!(
            e.message, "The V-Carve's tolerance must be from 0.0001 to 1 mm.",
            "{tolerance}"
        );
    }
    assert_eq!(tolerance_refusal(MIN_TOLERANCE), None);
    assert_eq!(tolerance_refusal(MAX_TOLERANCE), None);
    let large = 3.0 * GRID_LIMIT / SCALE;
    let e = vcarve(&op_of(vec![rect(0.0, 0.0, large, 2.0)]), &tool).unwrap_err();
    assert_eq!(
        e.message,
        "An area of the V-Carve is too large to carve: at most 2000000 mm across."
    );
}

/// The length the refusal of a large area names is the limit applied
/// (mitcad#6504): a stroke just under it is carved from end to end, one
/// just over it is refused with that length, along X and along Y.
#[test]
fn an_area_is_carved_up_to_the_length_its_refusal_names() {
    let tool = vbit(90.0, 0.0, 6.0);
    let stroke = |axis: usize, length: f64| {
        let far = if axis == 0 {
            [length, 2.0]
        } else {
            [2.0, length]
        };
        op_of(vec![rect(0.0, 0.0, far[0], far[1])])
    };
    let refusal = vcarve(&stroke(0, 1e8), &tool).unwrap_err().message;
    let named: f64 = refusal
        .strip_prefix("An area of the V-Carve is too large to carve: at most ")
        .and_then(|rest| rest.strip_suffix(" mm across."))
        .and_then(|length| length.parse().ok())
        .unwrap_or_else(|| panic!("no length in: {refusal}"));
    for axis in [0, 1] {
        // 3000 mm is the ticket's own area, over the 2000 mm once named.
        for length in [3000.0, named - 1.0] {
            let carved = vcarve(&stroke(axis, length), &tool)
                .unwrap_or_else(|e| panic!("{length} mm along {axis}: {}", e.message));
            let (mut from, mut to, mut deepest) = (f64::INFINITY, f64::NEG_INFINITY, 0.0_f64);
            for m in &carved.toolpath.moves {
                if matches!(m, Move::Rapid { .. }) {
                    continue;
                }
                let p = m.to();
                from = from.min(p[axis]);
                to = to.max(p[axis]);
                deepest = deepest.min(p[2]);
            }
            assert!(
                from < 1.1 && to > length - 1.1,
                "{length} mm along {axis}: cut from {from} to {to}"
            );
            assert!(
                (deepest + 1.0).abs() < 1e-3,
                "{length} mm along {axis}: {deepest}"
            );
            assert!(carved.notes.is_empty(), "{:?}", carved.notes);
        }
        let e = vcarve(&stroke(axis, named + 1.0), &tool).unwrap_err();
        assert_eq!(e.message, refusal, "along {axis}");
    }
}

#[test]
fn the_areas_are_cut_nearest_first_unless_kept_in_order() {
    let areas = vec![
        rect(0.0, 0.0, 10.0, 2.0),
        rect(100.0, 0.0, 110.0, 2.0),
        rect(12.0, 0.0, 22.0, 2.0),
    ];
    let tool = vbit(90.0, 0.0, 6.0);
    let first_far = |op: &VCarveOp| {
        let carved = vcarve(op, &tool).unwrap();
        // The area cut second.
        let cuts: Vec<[f64; 3]> = sampled_cuts(&carved.toolpath, 1.0)
            .into_iter()
            .filter(|p| p[2] < -1e-9)
            .collect();
        let mut seen: Vec<usize> = Vec::new();
        for p in cuts {
            let k = if p[0] < 11.0 {
                0
            } else if p[0] > 50.0 {
                1
            } else {
                2
            };
            if seen.last() != Some(&k) {
                seen.push(k);
            }
        }
        seen
    };
    let op = op_of(areas.clone());
    assert_eq!(first_far(&op), vec![0, 2, 1]);
    let kept = VCarveOp {
        preserve_order: true,
        ..op_of(areas)
    };
    assert_eq!(first_far(&kept), vec![0, 1, 2]);
}

/// Letters of a text named in the notes (mitcad#5836): an "i" whose
/// strokes are narrower than the tip and an "l" of the same text, each
/// noted with its letter and the text's height, in the order given (left
/// to right); a wide "M" beside them is carved and not named; the usable
/// geometry of the narrow letters' wider parts is kept.
#[test]
fn letters_too_narrow_for_the_tip_are_named_with_the_text_height() {
    let letter = |character: char| {
        Some(VCarveLetter {
            character,
            height: 4.0,
        })
    };
    let mut op = op_of(vec![
        rect(0.0, 0.0, 3.0, 4.0),
        rect(4.0, 0.0, 4.3, 4.0),
        rect(5.0, 0.0, 5.3, 4.0),
    ]);
    for (area, character) in op.areas.iter_mut().zip(['M', 'i', 'l']) {
        area.letter = letter(character);
    }
    let tool = vbit(90.0, 0.5, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    let named: Vec<&String> = carved
        .notes
        .iter()
        .filter(|n| n.starts_with("Strokes of the letter"))
        .collect();
    assert_eq!(named.len(), 2, "{:?}", carved.notes);
    assert!(
        named[0].contains("“i”") && named[0].contains("4 mm high"),
        "{named:?}"
    );
    assert!(named[1].contains("“l”"), "{named:?}");
    assert!(
        !carved.notes.iter().any(|n| n == NARROW),
        "{:?}",
        carved.notes
    );
    // The M is carved: its middle goes below the top.
    assert!(deepest_cut(&carved.toolpath) < -0.5);
    // Its letter travels with the area through the model's JSON.
    let json = serde_json::to_value(&op.areas[1]).unwrap();
    assert_eq!(json["letter"]["character"], serde_json::json!("i"));
    let back: VCarveArea = serde_json::from_value(json).unwrap();
    assert_eq!(back, op.areas[1]);
}

/// A flat tip never reaches a corner (mitcad#5836): the way into one is no
/// stroke narrower than the tip, so a wide block is not noted, while a
/// neck narrower than the tip between two wide parts is.
#[test]
fn corners_a_flat_tip_cannot_reach_are_no_narrow_strokes() {
    let tool = vbit(90.0, 1.0, 6.0);
    let carved = vcarve(&op_of(vec![rect(0.0, 0.0, 5.0, 7.0)]), &tool).unwrap();
    assert!(
        carved.notes.iter().all(|n| n != NARROW),
        "{:?}",
        carved.notes
    );
    // The way into a corner alone, and a whole trail under the tip.
    assert!(!narrow_stroke(
        &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.7], [2.0, 0.0, 1.5]],
        1.0,
        0.01
    ));
    assert!(narrow_stroke(
        &[[0.0, 0.0, 0.3], [5.0, 0.0, 0.3]],
        1.0,
        0.01
    ));
    // A neck in the middle.
    assert!(narrow_stroke(
        &[
            [0.0, 0.0, 2.0],
            [2.0, 0.0, 0.4],
            [4.0, 0.0, 0.4],
            [6.0, 0.0, 2.0]
        ],
        1.0,
        0.01
    ));
    // From a corner on along a stroke of one width under the tip (a
    // counter's side) to a wide part: a stroke, not a corner.
    assert!(narrow_stroke(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.7],
            [4.0, 0.0, 0.7],
            [5.0, 0.0, 1.5]
        ],
        1.0,
        0.01
    ));
}
