// SPDX-License-Identifier: MIT
//! Inlay (mitcad#8015): both halves cut in the stock simulation, the piece
//! turned over into the pocket: no overlap, the gaps where the shape is
//! wide enough, narrow strokes as ridges; what no two halves fit for
//! refused in words; straight walls rounded and apart by the clearance.

use super::super::vcarve::{VCarveClearOp, VCarveOp, VCarved, vcarve, vcarve_clearance};
use super::*;
use crate::stock::{Grid, Simulation, simulate};
use crate::{Coolant, Program, ProgramOp, SpindleDirection};

const SIZES: InlaySizes = InlaySizes {
    pocket_depth: 2.0,
    bottom_gap: 0.4,
    surface_gap: 1.0,
    border_width: 4.0,
};

const HEIGHTS: Heights = Heights {
    clearance: 10.0,
    retract: 2.0,
    feed: None,
};

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 18000.0,
        feed: 1000.0,
        plunge_feed: 300.0,
        ramp_feed: None,
    }
}

fn vbit(angle: f64, tip_diameter: f64, diameter: f64, flute_length: f64) -> Tool {
    Tool {
        shape: ToolShape::VBit {
            angle,
            tip_diameter,
        },
        diameter,
        flute_length,
        length: 30.0,
        ..Tool::flat_end_mill(3, diameter)
    }
}

fn source(regions: Vec<Region>) -> Vec<VCarveArea> {
    regions
        .into_iter()
        .map(|region| VCarveArea {
            region,
            top: 0.0,
            letter: None,
        })
        .collect()
}

/// A half's V-Carve in passes of `step`.
fn carve(shape: &InlayShape, step: f64) -> VCarveOp {
    VCarveOp {
        areas: shape.areas.clone(),
        direction: Direction::Climb,
        heights: HEIGHTS,
        cutting: cutting(),
        start_depth: shape.start_depth,
        flat_depth: Some(shape.flat_depth),
        step_down: Some(step),
        sharp_corner_angle: DEFAULT_SHARP_CORNER_ANGLE,
        tolerance: 0.01,
        flat_stepover: None,
        preserve_order: false,
        cleared_by: Vec::new(),
        corner_sharpen: false,
        inlay: Some(shape.fit.clone()),
    }
}

fn half_cut(
    areas: &[VCarveArea],
    half: InlayHalf,
    sizes: &InlaySizes,
    tool: &Tool,
) -> Result<VCarved, CamError> {
    let shape = inlay_shape(areas, half, sizes, InlayWalls::Sloping)?;
    vcarve(&carve(&shape, 1.0), tool)
}

/// A star of five sharp tips and inner corners.
fn star(at: [f64; 2], outer: f64, inner: f64) -> Region {
    let pts: Vec<[f64; 2]> = (0..10)
        .map(|k| {
            let a = std::f64::consts::PI / 2.0 + std::f64::consts::TAU * f64::from(k) / 10.0;
            let r = if k % 2 == 0 { outer } else { inner };
            [at[0] + r * a.cos(), at[1] + r * a.sin()]
        })
        .collect();
    Region::new(Contour::polygon(&pts), Vec::new())
}

/// The letter F: a stem 5 mm wide, an arm 3.6 mm and one 1.4 mm wide.
fn letter_f(x: f64) -> Region {
    let pts = [
        [0.0, 0.0],
        [5.0, 0.0],
        [5.0, 5.0],
        [8.0, 5.0],
        [8.0, 6.4],
        [5.0, 6.4],
        [5.0, 9.4],
        [10.0, 9.4],
        [10.0, 13.0],
        [0.0, 13.0],
    ]
    .map(|p| [x + p[0], p[1]]);
    Region::new(Contour::polygon(&pts), Vec::new())
}

/// The toolpaths, each with its tool, cut into a stock 12 mm thick with its
/// top at Z 0, `from` to `to`.
fn cut(from: [f64; 2], to: [f64; 2], ops: &[(&Tool, &Toolpath)]) -> Simulation {
    let mut program = Program::new("Inlay", 10.0);
    program.operations = ops
        .iter()
        .map(|(tool, toolpath)| ProgramOp {
            copy: None,
            name: "Inlay".into(),
            tool: (*tool).clone(),
            spindle_rpm: 18000.0,
            spindle: SpindleDirection::Cw,
            coolant: Coolant::Off,
            toolpath: (*toolpath).clone(),
            notes: String::new(),
        })
        .collect();
    let grid = Grid::covering(from, to, 0.1);
    let sim = simulate(&program, HeightMap::flat(grid, -12.0, 0.0), None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    sim
}

/// How far apart the halves are at a place of the pocket, the piece turned
/// over about the upright through `axis / 2` with its face `start` deep.
fn gap(pocket: &Simulation, piece: &Simulation, axis: f64, start: f64, at: [f64; 2]) -> f64 {
    let floor = pocket.stock.height_at(at[0], at[1]).expect("the base");
    let face = piece
        .stock
        .height_at(axis - at[0], at[1])
        .expect("the piece");
    -start - face - floor
}

#[test]
fn the_piece_turned_over_fits_the_pocket() {
    // Strokes over and under twice what the wall takes at the Pocket Depth
    // and at Start Depth, a counter, sharp corners both ways, and a letter
    // that is another one mirrored.
    let ring = Region::new(
        Contour::circle([6.0, 6.5], 6.0),
        vec![Contour::circle([6.0, 6.5], 3.5)],
    );
    let areas = source(vec![ring, star([20.0, 6.5], 7.0, 3.2), letter_f(28.0)]);
    let start = SIZES.pocket_depth - SIZES.bottom_gap;
    for tool in [vbit(90.0, 0.0, 12.0, 12.0), vbit(60.0, 0.3, 12.0, 12.0)] {
        let pocket = half_cut(&areas, InlayHalf::Pocket, &SIZES, &tool).unwrap();
        let piece = half_cut(&areas, InlayHalf::Piece, &SIZES, &tool).unwrap();
        let regions: Vec<Region> = areas.iter().map(|a| a.region.clone()).collect();
        let (lo, hi) = bounds(&regions).unwrap();
        let axis = lo[0] + hi[0];
        let (from, to) = ([lo[0] - 3.0, lo[1] - 3.0], [hi[0] + 3.0, hi[1] + 3.0]);
        let pocket = cut(from, to, &[(&tool, &pocket.toolpath)]);
        let piece = cut(from, to, &[(&tool, &piece.toolpath)]);
        // The grid's step up a wall, and the tolerance of both paths.
        let error = 0.1 / (tool_angle(&tool) / 2.0).to_radians().tan() + 0.03;
        let (nx, ny) = (
            ((hi[0] - lo[0] + 5.0) / 0.1) as usize,
            ((hi[1] - lo[1] + 5.0) / 0.1) as usize,
        );
        for i in 0..nx {
            for j in 0..ny {
                let at = [lo[0] - 2.5 + 0.1 * i as f64, lo[1] - 2.5 + 0.1 * j as f64];
                let apart = gap(&pocket, &piece, axis, start, at);
                assert!(apart > -error, "{apart} apart at {at:?}, {:?}", tool.shape);
            }
        }
        let near = |at: [f64; 2], want: f64, what: &str| {
            let apart = gap(&pocket, &piece, axis, start, at);
            assert!((apart - want).abs() < error, "{what}: {apart}, not {want}");
        };
        // The Bottom Gap in the wide stem (a ridge of the V-bit's takes at
        // most half of it), the Surface Gap beside the letter.
        let bottom = gap(&pocket, &piece, axis, start, [30.5, 5.0]);
        assert!(
            (SIZES.bottom_gap / 2.0 - error..SIZES.bottom_gap + error).contains(&bottom),
            "the Bottom Gap is {bottom}"
        );
        let surface = gap(&pocket, &piece, axis, start, [37.0, 1.5]);
        assert!(
            (SIZES.surface_gap / 2.0 - error..SIZES.surface_gap + error).contains(&surface),
            "the Surface Gap is {surface}"
        );
        // The walls touch: half way down the stem's, the ring's inside and
        // the thin arm's.
        near([28.4, 4.0], 0.0, "the stem's wall");
        near([6.0, 6.5 + 3.8], 0.0, "the counter's wall");
        near([34.6, 5.3], 0.0, "the thin arm's wall");
        // The thin arm stands on the piece as a ridge, the counter is open.
        let tan = (tool_angle(&tool) / 2.0).to_radians().tan();
        let ridge = piece.stock.height_at(axis - 34.6, 5.7).unwrap();
        let tip = (tool.diameter / 2.0 - tool_reach(&tool)) / tan;
        assert!(
            (ridge + start - (0.7 / tan - tip)).abs() < error,
            "the ridge is at {ridge}"
        );
        assert!(piece.stock.height_at(axis - 6.0, 6.5).unwrap() < -start - 0.4);
    }
}

fn tool_angle(tool: &Tool) -> f64 {
    match tool.shape {
        ToolShape::VBit { angle, .. } => angle,
        _ => panic!("a V-bit"),
    }
}

/// How wide the cone of a V-bit is, its flat tip left out (a side).
fn tool_reach(tool: &Tool) -> f64 {
    match tool.shape {
        ToolShape::VBit { tip_diameter, .. } => (tool.diameter - tip_diameter) / 2.0,
        _ => panic!("a V-bit"),
    }
}

#[test]
fn a_v_bit_too_short_for_a_half_is_refused_with_its_clearance() {
    let sizes = InlaySizes {
        pocket_depth: 4.0,
        bottom_gap: 0.5,
        surface_gap: 2.0,
        border_width: 8.0,
    };
    let areas = source(vec![Region::new(
        Contour::rectangle([0.0, 0.0], [14.0, 12.0]),
        Vec::new(),
    )]);
    let refusal = |half, tool: &Tool| {
        let shape = inlay_shape(&areas, half, &sizes, InlayWalls::Sloping).unwrap();
        let clear = VCarveClearOp {
            areas: shape.areas.clone(),
            v_bit: tool.clone(),
            start_depth: shape.start_depth,
            flat_depth: Some(shape.flat_depth),
            allowance: 0.0,
            stepover: None,
            step_down: 1.0,
            direction: Direction::Climb,
            heights: HEIGHTS,
            cutting: cutting(),
            entry: Entry::Plunge,
            inlay: Some(shape.fit.clone()),
        };
        let carved = vcarve(&carve(&shape, 1.0), tool).err().map(|e| e.message);
        let mill = Tool::flat_end_mill(1, 2.0);
        let cleared = vcarve_clearance(&clear, &mill, None).err();
        assert_eq!(carved, cleared.map(|e| e.message), "{half:?}");
        carved
    };
    // Exactly high and long enough: 4 mm for the pocket, 5.5 for the piece.
    assert_eq!(refusal(InlayHalf::Pocket, &vbit(90.0, 0.0, 8.0, 4.0)), None);
    assert_eq!(refusal(InlayHalf::Piece, &vbit(90.0, 0.0, 11.0, 5.5)), None);
    for (half, tool, words) in [
        (
            InlayHalf::Pocket,
            vbit(90.0, 0.0, 7.0, 12.0),
            "cone is 3.5 mm high and has to reach 4 mm",
        ),
        (
            InlayHalf::Piece,
            vbit(90.0, 0.0, 10.0, 12.0),
            "cone is 5 mm high and has to reach 5.5 mm",
        ),
        (
            InlayHalf::Pocket,
            vbit(90.0, 0.0, 12.0, 3.0),
            "flutes are 3 mm long and have to reach 4 mm",
        ),
        (
            InlayHalf::Piece,
            vbit(90.0, 0.0, 12.0, 5.0),
            "flutes are 5 mm long and have to reach 5.5 mm",
        ),
    ] {
        let why = refusal(half, &tool).expect("refused");
        assert!(why.contains(words), "{why}");
    }
}

#[test]
fn outlines_and_gaps_that_give_no_two_halves_are_refused() {
    let square =
        |x: f64, size: f64| Region::new(Contour::rectangle([x, 0.0], [x + size, size]), Vec::new());
    let tool = vbit(90.0, 0.4, 12.0, 12.0);
    let why = |regions: Vec<Region>, half, sizes: InlaySizes| {
        half_cut(&source(regions), half, &sizes, &tool)
            .err()
            .map(|e| e.message)
            .unwrap_or_default()
    };
    // Overlapping, one over the other, and side by side: neither half.
    for other in [square(3.0, 5.0), square(1.0, 2.0), square(5.0, 5.0)] {
        for half in [InlayHalf::Pocket, InlayHalf::Piece] {
            assert_eq!(
                why(vec![square(0.0, 5.0), other.clone()], half, SIZES),
                CROSSING
            );
        }
    }
    // 0.2 mm between them: the 0.4 mm tip does not cut the piece there.
    let close = vec![square(0.0, 5.0), square(5.2, 5.0)];
    assert_eq!(why(close.clone(), InlayHalf::Pocket, SIZES), "");
    assert!(why(close, InlayHalf::Piece, SIZES).contains("flat tip"));
    let gone = InlaySizes {
        bottom_gap: 2.0,
        ..SIZES
    };
    assert!(why(vec![square(0.0, 5.0)], InlayHalf::Pocket, gone).contains("Bottom Gap"));
    // Ridges between a pointed bit's rings need a gap.
    let tight = InlaySizes {
        bottom_gap: 0.0,
        ..SIZES
    };
    let wide = source(vec![square(0.0, 12.0)]);
    let pointed = vbit(90.0, 0.0, 12.0, 12.0);
    let e = half_cut(&wide, InlayHalf::Pocket, &tight, &pointed).unwrap_err();
    assert!(e.message.contains("ridges"), "{}", e.message);
    assert!(half_cut(&wide, InlayHalf::Pocket, &tight, &tool).is_ok());
}

#[test]
fn straight_walls_share_their_corners_and_keep_the_side_clearance() {
    // An L: five corners to round inside, one outside, and a hole.
    let l = Region::new(
        Contour::polygon(&[
            [0.0, 0.0],
            [24.0, 0.0],
            [24.0, 12.0],
            [12.0, 12.0],
            [12.0, 20.0],
            [0.0, 20.0],
        ]),
        vec![Contour::rectangle([3.5, 3.5], [8.5, 8.5])],
    );
    let areas = source(vec![l]);
    let mill = Tool::flat_end_mill(1, 3.0);
    let walls = InlayWalls::Straight {
        radius: mill.radius(),
        clearance: 0.3,
    };
    let start = SIZES.pocket_depth - SIZES.bottom_gap;
    let path = |half| {
        let shape = inlay_shape(&areas, half, &SIZES, walls).unwrap();
        assert!(shape.notes.is_empty(), "{:?}", shape.notes);
        let op = InlayStraightOp {
            areas: shape.areas,
            depth: SIZES.depth(half),
            stepover: None,
            step_down: 1.0,
            direction: Direction::Climb,
            heights: HEIGHTS,
            cutting: cutting(),
            entry: Entry::Plunge,
        };
        inlay_straight(&op, &mill, None).unwrap()
    };
    let (from, to) = ([-3.0, -3.0], [27.0, 23.0]);
    let pocket = cut(from, to, &[(&mill, &path(InlayHalf::Pocket))]);
    let piece = cut(from, to, &[(&mill, &path(InlayHalf::Piece))]);
    let in_pocket = |x: f64, y: f64| pocket.stock.height_at(x, y).unwrap() < -1.9;
    let on_piece = |x: f64, y: f64| piece.stock.height_at(24.0 - x, y).unwrap() > -0.1;
    // Where a wall is met going from `at` by `step`.
    let met = |inside: &dyn Fn(f64, f64) -> bool, at: [f64; 2], step: [f64; 2]| {
        (0..2000)
            .map(|k| f64::from(k) * 0.01)
            .find(|t| !inside(at[0] + step[0] * t, at[1] + step[1] * t))
            .expect("a wall")
    };
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let reach = 1.5 * (2.0_f64.sqrt() - 1.0);
    for (at, step, wall, corner) in [
        // The left wall from the middle of the upper leg.
        ([6.0, 15.0], [-1.0, 0.0], 6.0, false),
        // The lower right corner, rounded inside.
        ([20.0, 4.0], [d, -d], 32.0_f64.sqrt(), true),
    ] {
        let want = if corner { wall - reach } else { wall };
        let (a, b) = (met(&in_pocket, at, step), met(&on_piece, at, step));
        assert!(
            (a - want).abs() < 0.12,
            "the pocket's wall at {a}, not {want}"
        );
        assert!((a - b - 0.3).abs() < 0.15, "{} between the walls", a - b);
    }
    // The L's inner corner is rounded outside: filled on both alike.
    let a = met(&in_pocket, [10.0, 10.0], [d, d]);
    let b = met(&on_piece, [10.0, 10.0], [d, d]);
    assert!((a - 8.0_f64.sqrt() - reach).abs() < 0.15, "{a}");
    assert!((a - b - 0.3).abs() < 0.15, "{a} and {b}");
    for i in 0..280 {
        for j in 0..240 {
            let at = [-2.0 + 0.1 * f64::from(i), -2.0 + 0.1 * f64::from(j)];
            let apart = gap(&pocket, &piece, 24.0, start, at);
            assert!(apart > 0.3, "{apart} apart at {at:?}");
        }
    }
}
