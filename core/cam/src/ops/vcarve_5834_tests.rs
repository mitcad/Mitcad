// SPDX-License-Identifier: MIT
//! V-Carve's clearance tools (VC4), Corner Sharpen (VC5) and arcs in the
//! fitted path (mitcad#5834): no, one and several clearance tools, the
//! later one cutting only what the larger one left, an Allowance, Maximum
//! Stepdown and Corner Sharpen, each cut into a stock on the simulation's
//! height map and its walls and floors compared with the carving's own
//! shape (the cone's walls, as deep as the outline is near; the floor flat
//! at the Flat Depth; nothing outside); the arcs cut a ring in a few moves
//! within the tolerance.

use super::tests::{assert_inside, deepest_cut, op_of, rect, sampled_cuts, vbit};
use super::*;
use crate::stock::{Grid, Simulation, simulate};
use crate::{Coolant, Program, ProgramOp, SpindleDirection};

/// The Flat Depth of the tests (mm).
const FLAT: f64 = 1.5;

/// The rectangle carved: 30 × 16 mm from the origin.
const SIZE: [f64; 2] = [30.0, 16.0];

/// A V-Carve of `regions` with the Flat Depth.
fn flat_op(regions: Vec<Region>) -> VCarveOp {
    VCarveOp {
        flat_depth: Some(FLAT),
        ..op_of(regions)
    }
}

/// The clearance tool of `op` with the V-bit `v_bit` and an Allowance.
fn clear_op(op: &VCarveOp, v_bit: &Tool, allowance: f64) -> VCarveClearOp {
    VCarveClearOp {
        areas: op.areas.clone(),
        v_bit: v_bit.clone(),
        start_depth: op.start_depth,
        flat_depth: op.flat_depth,
        allowance,
        stepover: None,
        step_down: op.step_down.unwrap_or(FLAT),
        direction: op.direction,
        heights: op.heights,
        cutting: op.cutting,
        entry: Entry::Plunge,
    }
}

/// `op` after the clearance tools of these radii and Allowances.
fn after(op: &VCarveOp, by: &[(f64, f64)]) -> VCarveOp {
    VCarveOp {
        cleared_by: by
            .iter()
            .map(|&(radius, allowance)| ClearedBy { radius, allowance })
            .collect(),
        ..op.clone()
    }
}

fn program_op(name: &str, tool: &Tool, toolpath: &Toolpath) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: tool.clone(),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: toolpath.clone(),
        notes: String::new(),
    }
}

/// A stock 10 mm thick, its top at Z 0, 2 mm beyond `max` and the origin,
/// nodes 0.05 mm apart, cut by the operations in their order.
fn cut(max: [f64; 2], ops: Vec<ProgramOp>) -> Simulation {
    let grid = Grid::covering([-2.0, -2.0], [max[0] + 2.0, max[1] + 2.0], 0.05);
    let mut program = Program::new("V-Carve", 10.0);
    program.operations = ops;
    simulate(&program, HeightMap::flat(grid, -10.0, 0.0), None, |_, _| {})
}

/// The stock at a place.
fn z_at(sim: &Simulation, x: f64, y: f64) -> f64 {
    sim.stock.height_at(x, y).expect("a node of the stock")
}

/// The carved rectangle in the simulated stock: the walls along the
/// middle of its long sides the 90-degree cone's (as deep as the outline
/// is near), the floor flat at the Flat Depth, nothing deeper, nothing
/// cut outside it, no rapid through the stock.
fn assert_carved(sim: &Simulation, label: &str) {
    assert!(sim.rapid_cuts.is_empty(), "{label}: {:?}", sim.rapid_cuts);
    for k in 1..=28 {
        let d = 0.05 * f64::from(k);
        for x in [10.0, 15.0, 20.0] {
            for (y, side) in [(d, "near"), (SIZE[1] - d, "far")] {
                let z = z_at(sim, x, y);
                assert!(
                    (z + d).abs() < 0.03,
                    "{label}: the {side} wall at ({x}, {y}) is at {z}, not {}",
                    -d
                );
            }
        }
    }
    for i in 0..=44 {
        for j in 0..=20 {
            let (x, y) = (4.0 + 0.5 * f64::from(i), 3.0 + 0.5 * f64::from(j));
            let z = z_at(sim, x, y);
            assert!(
                (z + FLAT).abs() < 0.01,
                "{label}: the floor at ({x}, {y}) is at {z}"
            );
        }
    }
    assert!(
        sim.stock.lowest() >= -FLAT - 0.01,
        "{label}: cut to {}",
        sim.stock.lowest()
    );
    for (x, y) in [(-1.0, 8.0), (31.0, 8.0), (15.0, -1.0), (15.0, 17.0)] {
        assert_eq!(z_at(sim, x, y), 0.0, "{label}: cut outside at ({x}, {y})");
    }
}

/// The floor flat on the bisectors of the rectangle's corners, from
/// beside the wall's ring to beyond where a 6 mm end mill's round corner
/// reaches (the sliver between the rings and its arc).
fn assert_corner_floors(sim: &Simulation, label: &str) {
    for k in 0..10 {
        let t = 2.5 + 0.1 * f64::from(k);
        for (x, y) in [
            (t, t),
            (SIZE[0] - t, t),
            (t, SIZE[1] - t),
            (SIZE[0] - t, SIZE[1] - t),
        ] {
            let z = z_at(sim, x, y);
            assert!(
                (z + FLAT).abs() < 0.01,
                "{label}: the corner's floor at ({x}, {y}) is at {z}"
            );
        }
    }
}

#[test]
fn walls_and_floors_are_the_same_with_no_one_and_several_clearance_tools() {
    let region = rect(0.0, 0.0, SIZE[0], SIZE[1]);
    // A flat tip 0.8 mm wide and the rings 0.5 mm apart: no ridges, also
    // on the corners' bisectors (rings as far apart as the tip is wide
    // leave one there, their sharp corners 1.13 mm apart), so that the
    // floors compare flat.
    let v = vbit(90.0, 0.8, 12.0);
    let op = VCarveOp {
        flat_stepover: Some(0.5),
        ..flat_op(vec![region])
    };
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let mill3 = Tool::flat_end_mill(2, 3.0);
    // None: the V-bit's rings clear the floor (VC2).
    let alone = vcarve(&op, &v).unwrap();
    let sim = cut(SIZE, vec![program_op("V-Carve", &v, &alone.toolpath)]);
    assert_carved(&sim, "no clearance tool");
    assert_corner_floors(&sim, "no clearance tool");
    // One: the 6 mm end mill pockets the floor, its walls the V-bit's
    // width at the Flat Depth inside the outline; the V-bit finishes.
    let first = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill6, None).unwrap();
    assert!((deepest_cut(&first) + FLAT).abs() < 1e-6);
    let w = 0.4 + FLAT;
    for p in sampled_cuts(&first, 0.05) {
        if p[2] < -1e-9 {
            let room = region_distance(&op.areas[0].region, [p[0], p[1]]);
            assert!(room >= w + 3.0 - 1e-6, "the end mill at {p:?}, {room} in");
        }
    }
    let one = vcarve(&after(&op, &[(3.0, 0.0)]), &v).unwrap();
    assert!(
        one.toolpath.cut_length() < alone.toolpath.cut_length() / 2.0,
        "{} after the end mill, {} alone",
        one.toolpath.cut_length(),
        alone.toolpath.cut_length()
    );
    let sim = cut(
        SIZE,
        vec![
            program_op("Clearance", &mill6, &first),
            program_op("V-Carve", &v, &one.toolpath),
        ],
    );
    assert_carved(&sim, "one clearance tool");
    assert_corner_floors(&sim, "one clearance tool");
    // Several: the 3 mm end mill after it cuts only what it left (the
    // corners), on the stock as the first cut it.
    let left = cut(SIZE, vec![program_op("Clearance", &mill6, &first)]).stock;
    let second = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill3, Some(&left)).unwrap();
    assert!(
        second.cut_length() > 0.0 && second.cut_length() < first.cut_length() / 2.0,
        "{} after {}",
        second.cut_length(),
        first.cut_length()
    );
    let several = vcarve(&after(&op, &[(3.0, 0.0), (1.5, 0.0)]), &v).unwrap();
    assert!(several.toolpath.cut_length() < alone.toolpath.cut_length() / 2.0);
    let sim = cut(
        SIZE,
        vec![
            program_op("Clearance", &mill6, &first),
            program_op("Clearance 2", &mill3, &second),
            program_op("V-Carve", &v, &several.toolpath),
        ],
    );
    assert_carved(&sim, "two clearance tools");
    assert_corner_floors(&sim, "two clearance tools");
    // No ridges noted with clearance tools: the end mills cut the floor.
    assert!(
        !several.notes.iter().any(|n| n.contains("ridges")),
        "{:?}",
        several.notes
    );
}

#[test]
fn a_later_tool_clears_only_what_the_larger_one_left() {
    // The rectangle with a channel 6 mm wide: its floor 2.2 mm wide, too
    // narrow for the 6 mm end mill, wide enough for the 2 mm one.
    let region = Region::new(
        Contour::polygon(&[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 5.0],
            [45.0, 5.0],
            [45.0, 11.0],
            [30.0, 11.0],
            [30.0, 16.0],
            [0.0, 16.0],
        ]),
        Vec::new(),
    );
    let v = vbit(90.0, 0.8, 12.0);
    let op = flat_op(vec![region]);
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let mill2 = Tool::flat_end_mill(2, 2.0);
    let first = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill6, None).unwrap();
    let cuts = |path: &Toolpath| -> Vec<[f64; 3]> {
        sampled_cuts(path, 0.05)
            .into_iter()
            .filter(|p| p[2] < -1e-9)
            .collect()
    };
    assert!(
        !cuts(&first).iter().any(|p| p[0] > 33.0),
        "into the channel"
    );
    let size = [45.0, 16.0];
    let left = cut(size, vec![program_op("Clearance", &mill6, &first)]).stock;
    let second = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill2, Some(&left)).unwrap();
    let second_cuts = cuts(&second);
    // It clears the channel's floor ...
    assert!(
        second_cuts
            .iter()
            .any(|p| p[0] > 34.0 && p[0] < 41.0 && (p[2] + FLAT).abs() < 1e-6),
        "the channel not cleared"
    );
    // ... and not again what the larger one cleared.
    assert!(
        !second_cuts
            .iter()
            .any(|p| p[0] > 8.0 && p[0] < 22.0 && p[1] > 5.0 && p[1] < 11.0),
        "the cleared middle cut again"
    );
    let carve = vcarve(&after(&op, &[(3.0, 0.0), (1.0, 0.0)]), &v).unwrap();
    let sim = cut(
        size,
        vec![
            program_op("Clearance", &mill6, &first),
            program_op("Clearance 2", &mill2, &second),
            program_op("V-Carve", &v, &carve.toolpath),
        ],
    );
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    for x in [34.0, 36.0, 38.0, 40.0, 42.0] {
        // The channel's floor flat, its walls the cone's.
        for y in [7.5, 8.0, 8.5] {
            let z = z_at(&sim, x, y);
            assert!((z + FLAT).abs() < 0.01, "the channel at ({x}, {y}): {z}");
        }
        for k in 1..=28 {
            let d = 0.05 * f64::from(k);
            let z = z_at(&sim, x, 5.0 + d);
            assert!(
                (z + d).abs() < 0.03,
                "the channel's wall at ({x}, {d}): {z}"
            );
        }
    }
    for (x, y) in [(10.0, 8.0), (20.0, 4.0), (25.0, 12.0)] {
        let z = z_at(&sim, x, y);
        assert!((z + FLAT).abs() < 0.01, "the floor at ({x}, {y}): {z}");
    }
    assert!(sim.stock.lowest() >= -FLAT - 0.01);
}

#[test]
fn an_allowance_is_left_by_the_end_mill_and_cut_by_the_v_bit() {
    let region = rect(0.0, 0.0, SIZE[0], SIZE[1]);
    let v = vbit(90.0, 0.8, 12.0);
    let op = flat_op(vec![region.clone()]);
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let first = vcarve_clearance(&clear_op(&op, &v, 0.5), &mill6, None).unwrap();
    let w = 0.4 + FLAT;
    for p in sampled_cuts(&first, 0.05) {
        if p[2] < -1e-9 {
            let room = region_distance(&region, [p[0], p[1]]);
            assert!(room >= w + 0.5 + 3.0 - 1e-6, "the end mill at {p:?}");
        }
    }
    // The end mill alone leaves the band of the Allowance standing.
    let alone = cut(SIZE, vec![program_op("Clearance", &mill6, &first)]);
    assert_eq!(z_at(&alone, 15.0, w + 0.25), 0.0);
    assert!((z_at(&alone, 15.0, 8.0) + FLAT).abs() < 1e-6);
    // The V-bit cuts it: rings from the wall's to the Allowance.
    let carve = vcarve(&after(&op, &[(3.0, 0.5)]), &v).unwrap();
    let cuts = sampled_cuts(&carve.toolpath, 0.05);
    assert!(cuts.iter().any(|p| (p[1] - (w + 0.5)).abs() < 1e-6
        && p[0] > 10.0
        && p[0] < 20.0
        && (p[2] + FLAT).abs() < 1e-6));
    assert_carved(
        &cut(
            SIZE,
            vec![
                program_op("Clearance", &mill6, &first),
                program_op("V-Carve", &v, &carve.toolpath),
            ],
        ),
        "an Allowance of 0.5 mm",
    );
}

#[test]
fn maximum_stepdown_runs_the_end_mill_and_the_v_bit_in_passes() {
    let v = vbit(90.0, 0.8, 12.0);
    let op = VCarveOp {
        step_down: Some(0.5),
        ..flat_op(vec![rect(0.0, 0.0, SIZE[0], SIZE[1])])
    };
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let first = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill6, None).unwrap();
    let carve = vcarve(&after(&op, &[(3.0, 0.0)]), &v).unwrap();
    let first_cuts = sampled_cuts(&first, 0.05);
    let carve_cuts = sampled_cuts(&carve.toolpath, 0.05);
    for level in [-0.5, -1.0, -1.5] {
        assert!(
            first_cuts
                .iter()
                .any(|p| (p[2] - level).abs() < 1e-6 && p[0] > 8.0 && p[0] < 22.0),
            "the end mill has no level at {level}"
        );
        // The V-bit's wall ring at each level, as wide as its cone there.
        let y = 0.4 - level;
        assert!(
            carve_cuts.iter().any(|p| (p[2] - level).abs() < 1e-6
                && (p[1] - y).abs() < 1e-6
                && p[0] > 10.0
                && p[0] < 20.0),
            "the V-bit has no ring at {level}"
        );
    }
    assert_carved(
        &cut(
            SIZE,
            vec![
                program_op("Clearance", &mill6, &first),
                program_op("V-Carve", &v, &carve.toolpath),
            ],
        ),
        "Maximum Stepdown 0.5 mm",
    );
}

#[test]
fn corner_sharpen_rises_from_the_floor_into_the_outlines_corners() {
    let region = rect(0.0, 0.0, SIZE[0], SIZE[1]);
    // A pointed bit; corners of 90 degrees are not followed by the centre
    // line at a Sharp Corner Angle of 80 degrees.
    let v = vbit(90.0, 0.0, 12.0);
    let op = VCarveOp {
        sharp_corner_angle: 80.0,
        ..flat_op(vec![region])
    };
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let first = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill6, None).unwrap();
    let plain_op = after(&op, &[(3.0, 0.0)]);
    let sharp_op = VCarveOp {
        corner_sharpen: true,
        ..plain_op.clone()
    };
    let plain = vcarve(&plain_op, &v).unwrap();
    let sharp = vcarve(&sharp_op, &v).unwrap();
    assert_inside(&sharp_op, &v, &sharp.toolpath);
    let nearest = |path: &Toolpath, to: [f64; 2]| {
        sampled_cuts(path, 0.02)
            .into_iter()
            .filter(|p| p[2] < -1e-9)
            .map(|p| ((p[0] - to[0]).hypot(p[1] - to[1]), p))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("cuts")
    };
    for corner in [[0.0, 0.0], [30.0, 0.0], [30.0, 16.0], [0.0, 16.0]] {
        let (d, _) = nearest(&plain.toolpath, corner);
        assert!(d > 1.0, "without Corner Sharpen {d} from {corner:?}");
        let (d, p) = nearest(&sharp.toolpath, corner);
        assert!(d < 0.1 && p[2] > -0.1, "{p:?} nearest {corner:?}");
    }
    // Along the bisector: at the floor's corner at the Flat Depth, half
    // way up as deep as the outline is near.
    let cuts = sampled_cuts(&sharp.toolpath, 0.02);
    assert!(cuts.iter().any(|p| (p[0] - 1.5).abs() < 0.02
        && (p[1] - 1.5).abs() < 0.02
        && (p[2] + FLAT).abs() < 1e-3));
    assert!(cuts.iter().any(|p| (p[0] - p[1]).abs() < 1e-3
        && (p[0] - 0.75).abs() < 0.05
        && (p[2] + p[0]).abs() < 0.02));
    // In the stock: the corner cut as deep as the walls on the bisector
    // with it; left high without it.
    let stock = |carve: &Toolpath| {
        cut(
            SIZE,
            vec![
                program_op("Clearance", &mill6, &first),
                program_op("V-Carve", &v, carve),
            ],
        )
    };
    let with = stock(&sharp.toolpath);
    let without = stock(&plain.toolpath);
    assert!(with.rapid_cuts.is_empty(), "{:?}", with.rapid_cuts);
    let (zw, zo) = (z_at(&with, 0.5, 0.5), z_at(&without, 0.5, 0.5));
    assert!(zw < -0.45, "with Corner Sharpen {zw}");
    assert!(zo > -0.2, "without Corner Sharpen {zo}");
    // Without clearance tools the V-bit's rings make the corners sharp:
    // Corner Sharpen adds nothing.
    let no_tools = VCarveOp {
        corner_sharpen: true,
        ..op.clone()
    };
    assert_eq!(
        vcarve(&no_tools, &v).unwrap().toolpath,
        vcarve(&op, &v).unwrap().toolpath
    );
}

#[test]
fn a_clearance_tool_too_large_for_every_floor_is_refused_in_words() {
    let v = vbit(90.0, 0.8, 12.0);
    // A floor 2.2 mm wide.
    let op = flat_op(vec![rect(0.0, 0.0, 30.0, 6.0)]);
    let e =
        vcarve_clearance(&clear_op(&op, &v, 0.0), &Tool::flat_end_mill(1, 6.0), None).unwrap_err();
    assert_eq!(e.message, NO_ROOM);
    // An Allowance below zero.
    let e =
        vcarve_clearance(&clear_op(&op, &v, -0.1), &Tool::flat_end_mill(1, 2.0), None).unwrap_err();
    assert_eq!(e.message, ALLOWANCE);
}

/// A regular polygon of 96 corners `radius` from `center`.
fn polygon96(center: [f64; 2], radius: f64) -> Contour {
    let pts: Vec<[f64; 2]> = (0..96)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / 96.0;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect();
    Contour::polygon(&pts)
}

#[test]
fn arcs_cut_a_ring_in_a_few_moves_within_the_tolerance() {
    // Two polygons of 96 sides: the centre line is a polygon on a circle
    // 4 mm round, which lines follow corner by corner.
    let region = Region::new(polygon96([0.0, 0.0], 5.0), vec![polygon96([0.0, 0.0], 3.0)]);
    let op = op_of(vec![region]);
    let tool = vbit(90.0, 0.0, 6.0);
    let carved = vcarve(&op, &tool).unwrap();
    let s = carved.stats;
    assert!(s.arcs > 0, "{s:?}");
    assert!(s.moves < s.line_moves, "{s:?}");
    assert!(s.line_moves <= s.raw_moves, "{s:?}");
    assert!(s.max_xy_error <= op.tolerance + 1e-9, "{s:?}");
    assert!(
        carved
            .toolpath
            .moves
            .iter()
            .any(|m| matches!(m, Move::Arc { .. })),
        "no arc"
    );
    let r_mid = 4.0 * (std::f64::consts::PI / 96.0).cos();
    for p in sampled_cuts(&carved.toolpath, 0.05) {
        if p[2] < -1e-9 {
            let r = p[0].hypot(p[1]);
            assert!((r - r_mid).abs() < 0.03, "{p:?} is {r} from the middle");
        }
    }
    assert_inside(&op, &tool, &carved.toolpath);
}

#[test]
fn arcs_keep_the_cone_inside_where_the_width_changes() {
    // An off-centre counter: the stroke 2.2 to 3.8 mm wide, the centre
    // line going up and down along it.
    let region = Region::new(polygon96([0.0, 0.0], 6.0), vec![polygon96([0.8, 0.0], 3.0)]);
    for (angle, tip) in [(90.0, 0.0), (60.0, 0.0), (90.0, 0.2)] {
        let op = op_of(vec![region.clone()]);
        let tool = vbit(angle, tip, 12.0);
        let carved = vcarve(&op, &tool).unwrap();
        let s = carved.stats;
        assert!(s.moves <= s.line_moves, "{s:?}");
        assert!(s.max_xy_error <= op.tolerance + 1e-9, "{s:?}");
        assert_inside(&op, &tool, &carved.toolpath);
    }
}

/// The convex corners the halfway rings are added for (mitcad#5844): a
/// square's, a triangle's sharper ones, none on a circle or round a hole.
#[test]
fn corner_reach_is_the_sharpest_convex_corner_s_half_angle_sine() {
    let square = Contour::rectangle([0.0, 0.0], [10.0, 10.0]);
    assert!((corner_reach(std::slice::from_ref(&square)) - 0.5_f64.sqrt()).abs() < 1e-9);
    let triangle = Contour::polygon(&[[0.0, 0.0], [10.0, 0.0], [5.0, 75.0_f64.sqrt()]]);
    assert!((corner_reach(&[square.clone(), triangle]) - 0.5).abs() < 1e-9);
    // A hole's corners point out of the floor (clockwise: the floor on the
    // left), and a circle has none.
    assert_eq!(corner_reach(&[square.reversed()]), 1.0);
    assert_eq!(corner_reach(&[Contour::circle([0.0, 0.0], 3.0)]), 1.0);
}
