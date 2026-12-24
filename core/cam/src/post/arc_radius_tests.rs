// SPDX-License-Identifier: MIT
//! Every dialect's arcs as the controller reads them (AF6 post check):
//! the centre from the written, rounded start and the written I and J,
//! its distance to the start and to the written end within what the
//! controllers accept (LinuxCNC and Grbl refuse an arc whose two radii
//! differ by more than 0.005 mm and 0.1 % of the radius), on small arcs
//! (radius 0.5 to 3 mm) between points no number of digits writes exactly.

use super::*;
use crate::program::ProgramOp;
use crate::toolpath::Toolpath;

/// The height the arcs start at.
const LEVEL: f64 = -1.234_567;

/// A chain of `n` small arcs, each from where the last ended, both ways
/// round, sweeps from a few degrees to most of a turn.
fn small_arcs(n: usize) -> Program {
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut at = [12.345_678_9, -7.654_321_1, LEVEL];
    let mut moves = vec![
        Move::Rapid {
            to: [at[0], at[1], 5.0],
        },
        Move::Line {
            to: at,
            feed: 300.0,
        },
    ];
    for _ in 0..n {
        let r = 0.5 + 2.5 * next();
        let from = 2.0 * PI * next();
        let center = [at[0] - r * from.cos(), at[1] - r * from.sin()];
        let ccw = next() < 0.5;
        let sweep = (0.05 + 4.5 * next()) * if ccw { 1.0 } else { -1.0 };
        let to = [
            center[0] + r * (from + sweep).cos(),
            center[1] + r * (from + sweep).sin(),
            at[2] - 0.01 * next(),
        ];
        moves.push(Move::Arc {
            to,
            center,
            ccw,
            feed: 1000.0,
        });
        at = to;
    }
    let mut p = Program::new("Small arcs", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Arcs".into(),
        tool: Tool::flat_end_mill(1, 6.0),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves,
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p
}

/// The value of the word `letter` on a line, if it has one.
fn word(line: &str, letter: char) -> Option<f64> {
    let line = line.split([';', '(']).next().unwrap_or("");
    line.split_whitespace()
        .find(|w| w.starts_with(letter))
        .and_then(|w| w[1..].parse().ok())
}

/// The largest difference between an arc's two radii as the controller
/// reads `gcode` (mm), the number of arcs, and the smallest radius.
fn radius_gaps(gcode: &str, inches: bool) -> (f64, usize, f64) {
    let unit = if inches { 25.4 } else { 1.0 };
    let (mut x, mut y) = (None, None);
    let (mut worst, mut arcs, mut least) = (0.0_f64, 0, f64::INFINITY);
    for line in gcode.lines() {
        let code = line.split([';', '(']).next().unwrap_or("");
        let is_arc = code.split_whitespace().any(|w| w == "G2" || w == "G3");
        let (nx, ny) = (word(line, 'X').or(x), word(line, 'Y').or(y));
        if is_arc {
            let (Some(sx), Some(sy), Some(ex), Some(ey)) = (x, y, nx, ny) else {
                panic!("an arc from an unknown place: {line}");
            };
            let (i, j) = (word(line, 'I').unwrap(), word(line, 'J').unwrap());
            let c = [sx + i, sy + j];
            let r1 = (sx - c[0]).hypot(sy - c[1]) * unit;
            let r2 = (ex - c[0]).hypot(ey - c[1]) * unit;
            worst = worst.max((r1 - r2).abs());
            least = least.min(r1);
            arcs += 1;
        }
        if code
            .split_whitespace()
            .next()
            .is_some_and(|w| w.starts_with("G53"))
        {
            continue;
        }
        (x, y) = (nx, ny);
    }
    (worst, arcs, least)
}

#[test]
fn every_dialect_writes_small_arcs_the_controller_takes() {
    let climbing = small_arcs(2000);
    // For a controller whose arcs stay at one height: it gets a climbing
    // arc as short lines.
    let mut level = climbing.clone();
    for m in &mut level.operations[0].toolpath.moves {
        if let Move::Arc { to, .. } = m {
            to[2] = LEVEL;
        }
    }
    for units in [Units::Millimetres, Units::Inches] {
        let settings = PostSettings {
            units,
            ..PostSettings::default()
        };
        for d in dialects() {
            if !d.supports_arcs() || (units == Units::Inches && !d.takes_inches()) {
                continue;
            }
            let program = if d.helical_arcs() { &climbing } else { &level };
            let g = post(program, d.as_ref(), &settings, None).unwrap();
            let (worst, arcs, least) = radius_gaps(&g, units == Units::Inches);
            assert!(arcs >= 2000, "{} {units:?}: {arcs} arcs", d.id());
            assert!(least > 0.4, "{} {units:?}", d.id());
            // Half of what LinuxCNC and Grbl allow.
            assert!(
                worst <= 0.0025,
                "{} {units:?}: radii differ by {worst:.5} mm",
                d.id()
            );
        }
    }
}

/// A post of the user's own with fewer digits (2 in mm, 3 in inches): its
/// arcs read back within the same limit, the I and J chosen at its digits;
/// an arc no I and J of those digits brings within it is written as lines
/// (most stay arcs).
#[test]
fn a_post_of_the_user_s_own_with_fewer_digits_writes_arcs_the_controller_takes() {
    use crate::my_post::{MyPost, post_milling};
    let program = small_arcs(2000);
    let mut post = MyPost::from_builtin("linuxcnc", "")
        .unwrap()
        .milling
        .expect("a milling post");
    post.numbers.length_mm = 2;
    post.numbers.length_inch = 3;
    for units in [Units::Millimetres, Units::Inches] {
        let settings = PostSettings {
            units,
            ..PostSettings::default()
        };
        let g = post_milling(&program, &post, &settings, None).unwrap();
        let (worst, arcs, _) = radius_gaps(&g, units == Units::Inches);
        // At these digits many small arcs need lines.
        assert!(arcs >= 500, "{units:?}: {arcs} arcs");
        // The post's limit, read back from the written I and J: well within
        // what LinuxCNC and Grbl allow.
        assert!(worst <= 0.0035, "{units:?}: radii differ by {worst:.5} mm");
    }
}
