// SPDX-License-Identifier: MIT
//! V-Carve's clearance tools (VC4), Corner Sharpen (VC5) and arcs in the
//! fitted path (mitcad#5834): no, one and several clearance tools, the
//! later one cutting only what the larger one left, an Allowance and Corner
//! Sharpen, each cut into a stock on the simulation's height map and its
//! walls and floors compared with the carving's own shape (the cone's
//! walls, as deep as the outline is near; the floor flat at the Flat Depth;
//! nothing outside); the arcs cut a ring in a few moves within the
//! tolerance.

use super::super::inlay::{InlaySizes, InlayWalls, inlay_shape};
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
        inlay: op.inlay.clone(),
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

/// The deepest any cut of the program goes into what stands of a solid
/// stock then (its top at Z 0), on a grid of 0.25 mm. An end mill takes all
/// that stands at a place at once. A cone comes down on it along its flank,
/// a little with every step of the way: its cut, from one rapid to the next,
/// counts from what stood before it.
fn deepest_bite(from: [f64; 2], to: [f64; 2], ops: &[(&Tool, &Toolpath)]) -> f64 {
    const STEP: f64 = 0.25;
    let n = [0, 1].map(|k| ((to[k] - from[k]) / STEP).round() as i64 + 1);
    let mut top = vec![0.0_f64; (n[0] * n[1]) as usize];
    let mut worst: f64 = 0.0;
    for (tool, path) in ops {
        let radius = tool.radius();
        let cone = matches!(tool.shape, ToolShape::VBit { .. });
        let over = |r: f64| match tool.shape {
            ToolShape::VBit {
                angle,
                tip_diameter,
            } => (r - tip_diameter / 2.0).max(0.0) / (angle / 2.0).to_radians().tan(),
            _ => 0.0,
        };
        // Each rapid with the cutting moves after it.
        let cuts = path
            .moves
            .chunk_by(|_, next| !matches!(next, Move::Rapid { .. }))
            .map(|moves| Toolpath {
                moves: moves.to_vec(),
                ..Toolpath::default()
            });
        for cut in cuts {
            let before = top.clone();
            for p in sampled_cuts(&cut, 0.1) {
                // Only as far round as it is under the surface.
                let reach = match tool.shape {
                    ToolShape::VBit {
                        angle,
                        tip_diameter,
                    } => tip_diameter / 2.0 + (-p[2]).max(0.0) * (angle / 2.0).to_radians().tan(),
                    _ => radius,
                };
                let near = |k: usize| {
                    let mid = (p[k] - from[k]) / STEP;
                    let r = reach.min(radius) / STEP;
                    (mid - r).ceil().max(0.0) as i64..=((mid + r).floor() as i64).min(n[k] - 1)
                };
                for j in near(1) {
                    for i in near(0) {
                        let (x, y) = (from[0] + STEP * i as f64, from[1] + STEP * j as f64);
                        let r = (x - p[0]).hypot(y - p[1]);
                        if r > radius {
                            continue;
                        }
                        let z = p[2] + over(r);
                        let at = (j * n[0] + i) as usize;
                        if z < top[at] {
                            let stood = if cone { before[at] } else { top[at] };
                            worst = worst.max(stood - z);
                            top[at] = z;
                        }
                    }
                }
            }
        }
    }
    worst
}

#[test]
fn maximum_stepdown_runs_the_end_mill_and_the_v_bit_in_passes() {
    // An inlay's piece (mitcad#8015): 3.5 mm of solid material over its
    // Start Depth, 5.5 mm in all, by the V-bit alone and after one and two
    // clearance tools. An ordinary V-Carve's first pass would go 4.5 mm in.
    let sizes = InlaySizes {
        pocket_depth: 4.0,
        bottom_gap: 0.5,
        surface_gap: 2.0,
        border_width: 9.0,
    };
    let source = op_of(vec![rect(0.0, 0.0, 8.0, 6.0)]).areas;
    let shape = inlay_shape(&source, InlayHalf::Piece, &sizes, InlayWalls::Sloping).unwrap();
    let op = VCarveOp {
        areas: shape.areas,
        start_depth: shape.start_depth,
        flat_depth: Some(shape.flat_depth),
        step_down: Some(1.0),
        inlay: Some(shape.fit),
        ..op_of(Vec::new())
    };
    let v = vbit(90.0, 0.0, 12.0);
    let (mill4, mill3) = (Tool::flat_end_mill(1, 4.0), Tool::flat_end_mill(2, 3.0));
    let (from, to) = ([-10.0, -10.0], [18.0, 16.0]);
    let sim = |ops: Vec<ProgramOp>| {
        let mut program = Program::new("Inlay", 10.0);
        program.operations = ops;
        let grid = Grid::covering(from, to, 0.1);
        simulate(&program, HeightMap::flat(grid, -10.0, 0.0), None, |_, _| {})
    };
    let first = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill4, None).unwrap();
    let left = sim(vec![program_op("Clearance", &mill4, &first)]).stock;
    let second = vcarve_clearance(&clear_op(&op, &v, 0.0), &mill3, Some(&left)).unwrap();
    let carve = |by: &[(f64, f64)]| vcarve(&after(&op, by), &v).unwrap().toolpath;
    let (alone, one, two) = (
        carve(&[]),
        carve(&[(2.0, 0.0)]),
        carve(&[(2.0, 0.0), (1.5, 0.0)]),
    );
    for (label, ops) in [
        ("no clearance tool", vec![(&v, &alone)]),
        ("one clearance tool", vec![(&mill4, &first), (&v, &one)]),
        (
            "two clearance tools",
            vec![(&mill4, &first), (&mill3, &second), (&v, &two)],
        ),
    ] {
        let bite = deepest_bite(from, to, &ops);
        assert!((0.8..1.02).contains(&bite), "{label}: {bite} mm in a pass");
        let cut = sim(ops.iter().map(|(t, p)| program_op(label, t, p)).collect());
        assert!(cut.rapid_cuts.is_empty(), "{label}: {:?}", cut.rapid_cuts);
        assert!((cut.stock.lowest() + 5.5).abs() < 0.01, "{label}");
        // The outline's size at Start Depth, the face 3.5 mm smaller a side
        // (the 6 mm wide piece ends in a ridge 3 mm over it).
        for k in 0..=10 {
            let d = -1.5 + 0.4 * f64::from(k);
            let z = z_at(&cut, 4.0, d);
            assert!((z + 3.5 - d).abs() < 0.12, "{label}: {z} at {d}");
        }
    }
}
