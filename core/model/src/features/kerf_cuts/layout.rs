// SPDX-License-Identifier: MIT
//! The kerf layout of a bend: blocklayer.com's kerf spacing calculator
//! (its `Kerf_V18.js`, `Calculate` and `CalcSweepRadius`), with exact
//! closing for tapered bits, a glue gap and End to End by width or height.
//! Pure math: lengths in millimetres, angles in radians.
//!
//! - The bend: its outside radius `R_o` (the inside one plus the board's
//!   thickness `T`), its sweep `θ` and the outside arc `L = R_o·θ`, which is
//!   the bend zone's length on the flat board.
//! - The kerf: its width `w` at the face, from the tool and the depth
//!   `d = T − min thickness`.
//! - How far one kerf lets the board turn ([`closure_per_kerf`]) and so
//!   the count `n` ([`kerf_count`]).
//! - The centers, from the board's From end: In Longer Board the first
//!   kerf at the zone's start and the last at its end (spacing
//!   `L / (n − 1)`); End to End the board in `n + 1` equal wood pieces
//!   (spacing `(L + w) / (n + 1)`, the first center at spacing − w/2).

use std::f64::consts::{PI, TAU};

/// Which radius the given Radius, Width and Height describe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadiusSide {
    #[default]
    Outside,
    Inside,
}

/// Where Distance puts the bend zone in a longer board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasureTo {
    #[default]
    Start,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
    /// The bend along a stretch of the board, Distance from its From end.
    InLongerBoard {
        measure_to: MeasureTo,
        distance: f64,
    },
    /// The whole board is the bend.
    EndToEnd,
}

/// How the bend is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BendSpec {
    RadiusAngle { radius: f64, angle: f64 },
    Radius(f64),
    Angle(f64),
    WidthHeight { width: f64, height: f64 },
    Width(f64),
    Height(f64),
}

/// A tapered bit's taper: its included angle, or the flute length at which
/// it reaches its diameter (as vendors give it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Taper {
    IncludedAngle(f64),
    FluteLength(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KerfTool {
    /// A saw or a straight bit: a kerf of `width`, `flute_length` the
    /// deepest it cuts (none for a saw).
    Straight {
        width: f64,
        flute_length: Option<f64>,
    },
    /// A V-bit or a tapered bit with a flat tip `tip` wide (0: a sharp V).
    TaperedFlat {
        tip: f64,
        diameter: f64,
        taper: Taper,
    },
    /// A tapered ball nose: a ball of `radius` with flanks tangent to it.
    TaperedBall {
        radius: f64,
        diameter: f64,
        taper: Taper,
    },
}

/// How the kerfs close at the target bend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Closing {
    /// Their face edges meet.
    Touching,
    /// They stay the gap apart; none or 0: blocklayer's spacing.
    GlueGap(Option<f64>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutInput {
    pub thickness: f64,
    pub min_thickness: f64,
    /// The board's length from its From end.
    pub board_length: f64,
    pub bend: BendSpec,
    pub radius_side: RadiusSide,
    pub extent: Extent,
    pub tool: KerfTool,
    pub closing: Closing,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Bend {
    pub outside_radius: f64,
    pub angle: f64,
    /// The outside arc: the bend zone's length on the flat board.
    pub arc_length: f64,
}

/// A kerf as the tool cuts it at a depth.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct KerfShape {
    /// Its width at the face.
    pub width: f64,
    /// The tool's included angle (0 for a straight one).
    pub included_angle: f64,
    /// The deepest cut the tool makes (infinite for a saw).
    pub reach: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Layout {
    pub bend: Bend,
    pub depth: f64,
    pub shape: KerfShape,
    pub count: usize,
    /// None for a single kerf.
    pub spacing: Option<f64>,
    pub wood_between: Option<f64>,
    /// From the board's From end.
    pub centers: Vec<f64>,
    /// How far each kerf is still open at the face at the target bend.
    pub gap_at_target: f64,
    pub warnings: Vec<String>,
}

/// The most kerfs a bend takes: more is a typo (a kerf far too narrow),
/// and would hold up the preview.
pub const MAX_KERFS: usize = 1000;

/// How far End to End's board may be from the length a width and height
/// need.
pub const BOARD_LENGTH_TOLERANCE: f64 = 0.1;

fn positive(value: f64, what: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(format!("{what} must be greater than zero"))
    }
}

/// The θ in (0, `upper`] at which `f`, monotonic there, is `target`; None
/// when it never is.
fn solve_angle(f: impl Fn(f64) -> f64, target: f64, upper: f64) -> Option<f64> {
    let (mut lo, mut hi) = (1e-9, upper);
    let below = f(lo) < target;
    if below == (f(hi) < target) {
        return None;
    }
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if (f(mid) < target) == below {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

/// The angle in (0, `upper`] at which `f`, rising then falling there,
/// peaks (golden-section search).
fn peak_angle(f: impl Fn(f64) -> f64, upper: f64) -> f64 {
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    let (mut lo, mut hi) = (1e-9, upper);
    for _ in 0..200 {
        let left = hi - ratio * (hi - lo);
        let right = lo + ratio * (hi - lo);
        if f(left) < f(right) {
            lo = left;
        } else {
            hi = right;
        }
    }
    0.5 * (lo + hi)
}

/// The bend's outside radius, angle and arc. In Longer Board takes a
/// radius and an angle, or a width and a height; End to End, where the
/// board's length is the arc, a radius, an angle, a width, a height, or a
/// width and a height that need the board's length (within
/// [`BOARD_LENGTH_TOLERANCE`]).
pub fn solve_bend(
    spec: &BendSpec,
    side: RadiusSide,
    thickness: f64,
    extent: &Extent,
    board_length: f64,
) -> Result<Bend, String> {
    let inside = match side {
        RadiusSide::Outside => 0.0,
        RadiusSide::Inside => thickness,
    };
    let end_to_end = matches!(extent, Extent::EndToEnd);
    let length = board_length;
    let (outside_radius, angle) = match (*spec, end_to_end) {
        (BendSpec::RadiusAngle { radius, angle }, false) => {
            (positive(radius, "the bend's radius")? + inside, angle)
        }
        (BendSpec::WidthHeight { width, height }, _) => {
            let (w, h) = (
                positive(width, "the bend's width")?,
                positive(height, "the bend's height")?,
            );
            // blocklayer's CalcSweepRadius; 4·atan stays right past 180°.
            (
                (w * w / 4.0 + h * h) / (2.0 * h) + inside,
                4.0 * (2.0 * h / w).atan(),
            )
        }
        (BendSpec::Radius(radius), true) => {
            let outside = positive(radius, "the bend's radius")? + inside;
            (outside, length / outside)
        }
        (BendSpec::Angle(angle), true) => (length / positive(angle, "the bend's angle")?, angle),
        (BendSpec::Width(width), true) => {
            let w = positive(width, "the bend's width")?;
            let upper = if inside > 0.0 {
                TAU.min(length / inside)
            } else {
                TAU
            };
            let angle = solve_angle(|a| 2.0 * (length / a - inside) * (a / 2.0).sin(), w, upper)
                .ok_or("no bend of this width fits the board")?;
            (length / angle, angle)
        }
        (BendSpec::Height(height), true) => {
            let h = positive(height, "the bend's height")?;
            let upper = if inside > 0.0 {
                TAU.min(length / inside)
            } else {
                TAU
            };
            // The rise is not monotonic: it peaks (near 267° on the
            // outside) and falls again to a full ring. Below the peak each
            // height has one bend; a height two bends give takes the
            // smaller angle.
            let rise = |a: f64| (length / a - inside) * (1.0 - (a / 2.0).cos());
            let top = peak_angle(rise, upper);
            let most = rise(top);
            if h > most + 1e-9 {
                return Err(format!("the board can rise at most {most:.1} mm"));
            }
            let angle = solve_angle(rise, h, top).ok_or("no bend of this height fits the board")?;
            (length / angle, angle)
        }
        (BendSpec::RadiusAngle { .. }, true) => {
            return Err(
                "a radius and an angle together are not offered for End to End: the board's length is the arc"
                    .to_owned(),
            );
        }
        (_, false) => {
            return Err(
                "In Longer Board takes a radius and an angle, or a width and a height".to_owned(),
            );
        }
    };
    if !(angle.is_finite() && angle > 0.0) {
        return Err("the bend's angle must be greater than zero".to_owned());
    }
    if outside_radius - thickness < -1e-9 {
        return Err(format!(
            "the bend's inside radius would be {:.1} mm: the outside radius must be at least the board's thickness ({thickness:.1} mm)",
            outside_radius - thickness
        ));
    }
    if angle > TAU + 1e-9 {
        return Err(
            "the bend's angle is more than 360°: the board would overlap itself".to_owned(),
        );
    }
    let arc = outside_radius * angle;
    if end_to_end && matches!(spec, BendSpec::WidthHeight { .. }) {
        if arc - length > BOARD_LENGTH_TOLERANCE {
            return Err(format!(
                "the board is too short for this width and height: it must be at least {arc:.1} mm long"
            ));
        }
        if length - arc > BOARD_LENGTH_TOLERANCE {
            return Err(format!(
                "the board is {:.1} mm longer than this width and height need",
                length - arc
            ));
        }
    }
    Ok(Bend {
        outside_radius,
        angle,
        arc_length: if end_to_end { length } else { arc },
    })
}

fn included_angle(value: f64) -> Result<f64, String> {
    if value.is_finite() && (0.0..PI).contains(&value) {
        Ok(value)
    } else {
        Err("the bit's included angle must be from 0° to less than 180°".to_owned())
    }
}

/// The kerf `tool` cuts `depth` deep: its width at the face, the tool's
/// included angle and how deep it can cut.
pub fn kerf_shape(tool: &KerfTool, depth: f64) -> Result<KerfShape, String> {
    let shape = match *tool {
        KerfTool::Straight {
            width,
            flute_length,
        } => KerfShape {
            width: positive(width, "the kerf's width")?,
            included_angle: 0.0,
            reach: match flute_length {
                Some(length) => positive(length, "the bit's flute length")?,
                None => f64::INFINITY,
            },
        },
        KerfTool::TaperedFlat {
            tip,
            diameter,
            taper,
        } => {
            let diameter = positive(diameter, "the bit's diameter")?;
            if tip.is_nan() || tip < 0.0 {
                return Err("the bit's tip must not be negative".to_owned());
            }
            if tip > diameter {
                return Err("the bit's tip is wider than its diameter".to_owned());
            }
            let flank = (diameter - tip) / 2.0;
            let (angle, reach) = match taper {
                Taper::IncludedAngle(angle) => {
                    let angle = included_angle(angle)?;
                    let reach = if angle > 0.0 {
                        flank / (angle / 2.0).tan()
                    } else {
                        f64::INFINITY
                    };
                    (angle, reach)
                }
                Taper::FluteLength(length) => {
                    let length = positive(length, "the bit's flute length")?;
                    (2.0 * (flank / length).atan(), length)
                }
            };
            KerfShape {
                width: tip + 2.0 * depth * (angle / 2.0).tan(),
                included_angle: angle,
                reach,
            }
        }
        KerfTool::TaperedBall {
            radius,
            diameter,
            taper,
        } => {
            let r = positive(radius, "the ball's radius")?;
            let diameter = positive(diameter, "the bit's diameter")?;
            if diameter < 2.0 * r - 1e-9 {
                return Err("the bit's diameter is smaller than its ball".to_owned());
            }
            // The width of flanks tangent to the ball, `at` deep.
            let width_at = |at: f64, side: f64| 2.0 * (r + (at - r) * side.sin()) / side.cos();
            let (side, reach) = match taper {
                Taper::IncludedAngle(angle) => {
                    let side = included_angle(angle)? / 2.0;
                    let reach = if side > 0.0 {
                        r + (diameter * side.cos() / 2.0 - r) / side.sin()
                    } else {
                        f64::INFINITY
                    };
                    (side, reach)
                }
                Taper::FluteLength(length) => {
                    let length = positive(length, "the bit's flute length")?;
                    if length < r {
                        return Err(
                            "the bit's flute length is shorter than its ball's radius".to_owned()
                        );
                    }
                    let side = if width_at(length, 0.0) >= diameter {
                        0.0
                    } else {
                        solve_angle(|a| width_at(length, a), diameter, PI / 2.0 - 1e-9)
                            .ok_or("the bit's taper cannot reach its diameter")?
                    };
                    (side, length)
                }
            };
            let width = if depth >= r {
                width_at(depth, side)
            } else {
                2.0 * (r * r - (r - depth) * (r - depth)).sqrt()
            };
            KerfShape {
                width,
                included_angle: 2.0 * side,
                reach,
            }
        }
    };
    if depth > shape.reach + 1e-9 {
        return Err("the cut is deeper than the bit's cutting edge".to_owned());
    }
    if shape.width.is_nan() || shape.width <= 0.0 {
        return Err("the kerf has no width: give the bit a tip or a taper".to_owned());
    }
    Ok(shape)
}

/// How far one kerf lets the board turn before it closes (radians).
///
/// - Touching: the kerf's face edges meet, pivoting on the uncut wood at
///   its bottom (exact for a sharp V: its included angle).
/// - Glue Gap with a value: they stop `gap` apart.
/// - Glue Gap empty or 0: blocklayer's spacing, width / thickness (as if
///   it pivoted at the outside face, which leaves the kerfs a little open
///   at the target).
pub fn closure_per_kerf(
    closing: &Closing,
    width: f64,
    depth: f64,
    thickness: f64,
) -> Result<f64, String> {
    match *closing {
        Closing::Touching => Ok(2.0 * (width / (2.0 * depth)).atan()),
        Closing::GlueGap(None) => Ok(width / thickness),
        Closing::GlueGap(Some(gap)) if gap.is_nan() || gap < 0.0 => {
            Err("the glue gap must not be negative".to_owned())
        }
        Closing::GlueGap(Some(0.0)) => Ok(width / thickness),
        Closing::GlueGap(Some(gap)) if gap >= width => {
            Err("the glue gap must be smaller than the kerf's width".to_owned())
        }
        Closing::GlueGap(Some(gap)) => Ok(2.0 * ((width - gap) / (2.0 * depth)).atan()),
    }
}

/// Kerfs for a bend of `angle`: at least one; a quotient within 1e-9 of a
/// whole number does not round up.
pub fn kerf_count(angle: f64, closure: f64) -> usize {
    ((angle / closure - 1e-9).ceil()).max(1.0) as usize
}

/// The whole layout, or why there is none (blocklayer's layout; see the
/// module's comment).
pub fn layout(input: &LayoutInput) -> Result<Layout, String> {
    let thickness = positive(input.thickness, "the board's thickness")?;
    let min = positive(input.min_thickness, "the uncut wood")?;
    let depth = thickness - min;
    if depth.is_nan() || depth <= 0.0 {
        return Err("the uncut wood must be thinner than the board".to_owned());
    }
    let mut warnings = Vec::new();
    if min > thickness / 2.0 {
        warnings.push(
            "the uncut wood is more than half the board's thickness: it may crack before it bends; test on scrap first"
                .to_owned(),
        );
    }
    let bend = solve_bend(
        &input.bend,
        input.radius_side,
        thickness,
        &input.extent,
        input.board_length,
    )?;
    let shape = kerf_shape(&input.tool, depth)?;
    let closure = closure_per_kerf(&input.closing, shape.width, depth, thickness)?;
    let count = kerf_count(bend.angle, closure);
    if count > MAX_KERFS {
        return Err(format!(
            "the bend needs {count} kerfs, more than {MAX_KERFS}: use a wider tool, a larger radius or a smaller angle"
        ));
    }
    let (width, arc) = (shape.width, bend.arc_length);
    let (centers, spacing): (Vec<f64>, Option<f64>) = match input.extent {
        Extent::InLongerBoard {
            measure_to,
            distance,
        } => {
            let start = match measure_to {
                MeasureTo::Start => distance,
                MeasureTo::Middle => distance - arc / 2.0,
            };
            if count == 1 {
                (vec![start + arc / 2.0], None)
            } else {
                let spacing = arc / (count - 1) as f64;
                (
                    (0..count).map(|i| start + i as f64 * spacing).collect(),
                    Some(spacing),
                )
            }
        }
        Extent::EndToEnd => {
            // n + 1 equal wood pieces, the two end pieces included.
            let spacing = (arc + width) / (count + 1) as f64;
            let centers = (0..count)
                .map(|i| spacing - width / 2.0 + i as f64 * spacing)
                .collect();
            (centers, (count > 1).then_some(spacing))
        }
    };
    let wood_between = spacing.map(|spacing| spacing - width);
    if wood_between.is_some_and(|wood| wood < width) {
        return Err(
            "the wood between the kerfs is narrower than a kerf: use a narrower tool, a larger radius or a smaller angle"
                .to_owned(),
        );
    }
    let first = centers.first().copied().unwrap_or(0.0) - width / 2.0;
    let last = centers.last().copied().unwrap_or(0.0) + width / 2.0;
    let overrun = (-first).max(last - input.board_length);
    if overrun > 1e-6 {
        return Err(format!(
            "the bend runs {overrun:.1} mm past the end of the board"
        ));
    }
    let gap_at_target = (width - 2.0 * depth * (bend.angle / (2.0 * count as f64)).tan()).max(0.0);
    Ok(Layout {
        bend,
        depth,
        shape,
        count,
        spacing,
        wood_between,
        centers,
        gap_at_target,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not {expected} (± {tolerance})"
        );
    }

    fn straight(width: f64) -> KerfTool {
        KerfTool::Straight {
            width,
            flute_length: None,
        }
    }

    fn start(distance: f64) -> Extent {
        Extent::InLongerBoard {
            measure_to: MeasureTo::Start,
            distance,
        }
    }

    fn middle(distance: f64) -> Extent {
        Extent::InLongerBoard {
            measure_to: MeasureTo::Middle,
            distance,
        }
    }

    fn input(
        bend: BendSpec,
        tool: KerfTool,
        closing: Closing,
        extent: Extent,
        thickness: f64,
        min_thickness: f64,
        board_length: f64,
    ) -> LayoutInput {
        LayoutInput {
            thickness,
            min_thickness,
            board_length,
            bend,
            radius_side: RadiusSide::Outside,
            extent,
            tool,
            closing,
        }
    }

    fn quarter(radius: f64) -> BendSpec {
        BendSpec::RadiusAngle {
            radius,
            angle: FRAC_PI_2,
        }
    }

    fn error(result: Result<Layout, String>) -> String {
        result.expect_err("a refusal")
    }

    #[test]
    fn blocklayer_longer_board_example() {
        // 300 outside, 90°, kerf 2, T 20, min 3, Glue Gap auto, from 100.
        let l = layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(None),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        ))
        .unwrap();
        assert_eq!(l.count, 16);
        close(l.spacing.unwrap(), 31.416, 1e-3);
        close(l.wood_between.unwrap(), 29.416, 1e-3);
        close(l.centers[0], 100.0, 1e-9);
        close(l.centers[15], 571.239, 1e-3);
        close(l.bend.arc_length, 471.239, 1e-3);
        assert!(l.warnings.is_empty());
    }

    #[test]
    fn blocklayer_end_to_end_example() {
        // The same bend on a board 471.239 long: θ = L / R = 90°, min 2.
        let l = layout(&input(
            BendSpec::Radius(300.0),
            straight(2.0),
            Closing::GlueGap(None),
            Extent::EndToEnd,
            20.0,
            2.0,
            471.2389,
        ))
        .unwrap();
        assert_eq!(l.count, 16);
        close(l.spacing.unwrap(), 27.8376, 1e-3);
        close(l.centers[0], 26.8376, 1e-3);
        close(l.centers[15], 444.4013, 1e-3);
    }

    #[test]
    fn touching_closes_exactly() {
        // d = 17: each kerf closes 2·atan(1/17).
        let l = layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::Touching,
            start(100.0),
            20.0,
            3.0,
            1000.0,
        ))
        .unwrap();
        assert_eq!(l.count, 14);
        close(l.spacing.unwrap(), 36.249, 1e-3);
        close(l.gap_at_target, 0.0906, 1e-3);
    }

    #[test]
    fn glue_gap_value_counts() {
        let l = layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(Some(0.3)),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        ))
        .unwrap();
        assert_eq!(l.count, 16);
    }

    #[test]
    fn glue_gap_zero_is_blocklayer() {
        let auto = closure_per_kerf(&Closing::GlueGap(None), 2.0, 17.0, 20.0).unwrap();
        let zero = closure_per_kerf(&Closing::GlueGap(Some(0.0)), 2.0, 17.0, 20.0).unwrap();
        close(auto, 0.1, 1e-12);
        close(zero, 0.1, 1e-12);
    }

    #[test]
    fn glue_gap_not_smaller_than_kerf_is_refused() {
        let message = error(layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(Some(2.0)),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        )));
        assert!(message.contains("glue gap"), "{message}");
    }

    #[test]
    fn whole_quotients_do_not_round_up() {
        assert_eq!(kerf_count(1.0, 0.25), 4);
        assert_eq!(kerf_count(1.0, 0.3), 4);
        assert_eq!(kerf_count(0.1, 1.0), 1);
    }

    #[test]
    fn tapered_flat_matches_blocklayer_bit_calculator() {
        // 6.35° a side: 12.7° included, tip 0.78, shank 6.2, depth 14.
        let s = kerf_shape(
            &KerfTool::TaperedFlat {
                tip: 0.78,
                diameter: 6.2,
                taper: Taper::IncludedAngle(12.7f64.to_radians()),
            },
            14.0,
        )
        .unwrap();
        close(s.width, 3.896, 1e-3);
        close(s.reach, 24.352, 1e-3);
    }

    #[test]
    fn v_bit_too_deep_is_refused() {
        let tool = KerfTool::TaperedFlat {
            tip: 0.0,
            diameter: 6.0,
            taper: Taper::IncludedAngle(60f64.to_radians()),
        };
        close(kerf_shape(&tool, 5.0).unwrap().reach, 5.196, 1e-3);
        let message = kerf_shape(&tool, 6.0).unwrap_err();
        assert!(
            message.contains("deeper than the bit's cutting edge"),
            "{message}"
        );
    }

    #[test]
    fn taper_ball_from_vendor_numbers() {
        // R0.5-15-D3.175: about 4.2836° a side.
        let s = kerf_shape(
            &KerfTool::TaperedBall {
                radius: 0.5,
                diameter: 3.175,
                taper: Taper::FluteLength(15.0),
            },
            15.0,
        )
        .unwrap();
        close(s.included_angle.to_degrees(), 8.5673, 1e-3);
        close(s.width, 3.175, 1e-6);
        close(s.reach, 15.0, 1e-9);
    }

    #[test]
    fn ball_shallower_than_its_radius() {
        let s = kerf_shape(
            &KerfTool::TaperedBall {
                radius: 1.0,
                diameter: 2.0,
                taper: Taper::IncludedAngle(0.0),
            },
            0.5,
        )
        .unwrap();
        close(s.width, 3f64.sqrt(), 1e-9);
    }

    #[test]
    fn ninety_degree_v_folds_in_one_cut_at_the_middle() {
        // 90° V, tip 0, D 40; T 18, min 2: d 16, w 32.
        let tool = KerfTool::TaperedFlat {
            tip: 0.0,
            diameter: 40.0,
            taper: Taper::IncludedAngle(FRAC_PI_2),
        };
        let l = layout(&input(
            quarter(18.0),
            tool,
            Closing::Touching,
            middle(200.0),
            18.0,
            2.0,
            400.0,
        ))
        .unwrap();
        assert_eq!(l.count, 1);
        assert_eq!(l.spacing, None);
        assert_eq!(l.wood_between, None);
        close(l.centers[0], 200.0, 1e-9);
        close(l.gap_at_target, 0.0, 1e-9);
    }

    #[test]
    fn width_height_matches_blocklayer() {
        let b = solve_bend(
            &BendSpec::WidthHeight {
                width: 424.0,
                height: 88.0,
            },
            RadiusSide::Outside,
            20.0,
            &start(0.0),
            1000.0,
        )
        .unwrap();
        close(b.outside_radius, 299.364, 1e-3);
        close(b.angle.to_degrees(), 90.172, 1e-3);
    }

    #[test]
    fn width_height_past_180_degrees() {
        let b = solve_bend(
            &BendSpec::WidthHeight {
                width: 200.0,
                height: 150.0,
            },
            RadiusSide::Outside,
            20.0,
            &start(0.0),
            1000.0,
        )
        .unwrap();
        close(b.outside_radius, 108.333, 1e-3);
        close(b.angle.to_degrees(), 225.24, 1e-2);
    }

    #[test]
    fn end_to_end_radius_and_angle() {
        let b = solve_bend(
            &BendSpec::Radius(300.0),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            600.0,
        )
        .unwrap();
        close(b.angle.to_degrees(), 114.592, 1e-3);
        close(b.arc_length, 600.0, 1e-9);
        let b = solve_bend(
            &BendSpec::Angle(FRAC_PI_2),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            600.0,
        )
        .unwrap();
        close(b.outside_radius, 381.972, 1e-3);
    }

    #[test]
    fn end_to_end_width_height_board_length() {
        let spec = BendSpec::WidthHeight {
            width: 424.0,
            height: 88.0,
        };
        let short =
            solve_bend(&spec, RadiusSide::Outside, 20.0, &Extent::EndToEnd, 400.0).unwrap_err();
        assert_eq!(
            short,
            "the board is too short for this width and height: it must be at least 471.1 mm long"
        );
        let long =
            solve_bend(&spec, RadiusSide::Outside, 20.0, &Extent::EndToEnd, 600.0).unwrap_err();
        assert_eq!(
            long,
            "the board is 128.9 mm longer than this width and height need"
        );
        assert!(solve_bend(&spec, RadiusSide::Outside, 20.0, &Extent::EndToEnd, 471.2).is_ok());
    }

    #[test]
    fn end_to_end_width_alone_and_height_alone_round_trip() {
        let length = 471.2389;
        let b = solve_bend(
            &BendSpec::Width(424.264),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            length,
        )
        .unwrap();
        close(b.angle.to_degrees(), 90.0, 1e-2);
        let b = solve_bend(
            &BendSpec::Height(87.868),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            length,
        )
        .unwrap();
        close(b.angle.to_degrees(), 90.0, 1e-2);
    }

    #[test]
    fn specs_offered_per_extent() {
        let both = solve_bend(
            &quarter(300.0),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            600.0,
        );
        assert!(both.is_err());
        let alone = solve_bend(
            &BendSpec::Radius(300.0),
            RadiusSide::Outside,
            20.0,
            &start(0.0),
            600.0,
        );
        assert!(alone.is_err());
    }

    #[test]
    fn inside_radius_adds_thickness() {
        let b = solve_bend(
            &quarter(280.0),
            RadiusSide::Inside,
            20.0,
            &start(0.0),
            1000.0,
        )
        .unwrap();
        close(b.outside_radius, 300.0, 1e-9);
    }

    #[test]
    fn over_360_degrees_is_refused() {
        let spec = BendSpec::RadiusAngle {
            radius: 300.0,
            angle: 361f64.to_radians(),
        };
        let message =
            solve_bend(&spec, RadiusSide::Outside, 20.0, &start(0.0), 10000.0).unwrap_err();
        assert!(message.contains("more than 360°"), "{message}");
        let full = BendSpec::RadiusAngle {
            radius: 100.0,
            angle: TAU,
        };
        assert!(solve_bend(&full, RadiusSide::Outside, 20.0, &start(0.0), 10000.0).is_ok());
    }

    #[test]
    fn zone_past_the_board_end_is_refused_with_the_overrun() {
        // The last kerf's far edge at 600 + 471.24 + 1 = 1072.24.
        let message = error(layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(None),
            start(600.0),
            20.0,
            3.0,
            1000.0,
        )));
        assert_eq!(message, "the bend runs 72.2 mm past the end of the board");
    }

    #[test]
    fn wood_narrower_than_kerf_is_refused() {
        // Kerf 6 on a 30 radius: 6 kerfs 9.42 apart, 3.42 of wood between.
        let message = error(layout(&input(
            quarter(30.0),
            straight(6.0),
            Closing::GlueGap(None),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        )));
        assert!(message.contains("narrower than a kerf"), "{message}");
    }

    #[test]
    fn thick_skin_warns() {
        let l = layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(None),
            start(100.0),
            20.0,
            12.0,
            1000.0,
        ))
        .unwrap();
        assert_eq!(
            l.warnings,
            [
                "the uncut wood is more than half the board's thickness: it may crack before it bends; test on scrap first"
            ]
        );
    }

    #[test]
    fn no_depth_is_refused() {
        let message = error(layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::Touching,
            start(100.0),
            20.0,
            20.0,
            1000.0,
        )));
        assert!(message.contains("thinner than the board"), "{message}");
    }

    #[test]
    fn end_to_end_height_past_180_degrees() {
        // L 471.239 outside, 200°: R 135.0, height R·(1 − cos 100°).
        let length = 471.2389;
        let height = (length / 200f64.to_radians()) * (1.0 - 100f64.to_radians().cos());
        let b = solve_bend(
            &BendSpec::Height(height),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            length,
        )
        .unwrap();
        close(b.angle.to_degrees(), 200.0, 1e-2);
    }

    #[test]
    fn end_to_end_height_two_bends_give_takes_the_smaller() {
        // 300° rises as high as a bend under the peak (about 267°) does.
        let length = 471.2389;
        let rise = |a: f64| (length / a) * (1.0 - (a / 2.0).cos());
        let height = rise(300f64.to_radians());
        let b = solve_bend(
            &BendSpec::Height(height),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            length,
        )
        .unwrap();
        assert!(b.angle.to_degrees() < 267.0, "{}", b.angle.to_degrees());
        close(rise(b.angle), height, 1e-6);
    }

    #[test]
    fn end_to_end_height_above_the_most_is_refused() {
        let message = solve_bend(
            &BendSpec::Height(200.0),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            471.2389,
        )
        .unwrap_err();
        assert!(message.contains("can rise at most 170.7 mm"), "{message}");
    }

    #[test]
    fn a_radius_under_the_thickness_is_refused() {
        let message = solve_bend(
            &quarter(10.0),
            RadiusSide::Outside,
            20.0,
            &start(0.0),
            1000.0,
        )
        .unwrap_err();
        assert!(message.contains("inside radius"), "{message}");
        let short = solve_bend(
            &BendSpec::Angle(FRAC_PI_2),
            RadiusSide::Outside,
            20.0,
            &Extent::EndToEnd,
            20.0,
        )
        .unwrap_err();
        assert!(short.contains("inside radius"), "{short}");
        assert!(
            solve_bend(
                &quarter(20.0),
                RadiusSide::Outside,
                20.0,
                &start(0.0),
                1000.0
            )
            .is_ok()
        );
    }

    #[test]
    fn too_many_kerfs_are_refused() {
        // A 0.02 mm kerf: about 1571 kerfs.
        let message = error(layout(&input(
            quarter(300.0),
            straight(0.02),
            Closing::GlueGap(None),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        )));
        assert!(message.contains("more than 1000"), "{message}");
        // A glue gap a hair under the kerf: a closure near zero.
        let message = error(layout(&input(
            quarter(300.0),
            straight(2.0),
            Closing::GlueGap(Some(2.0 - 1e-12)),
            start(100.0),
            20.0,
            3.0,
            1000.0,
        )));
        assert!(message.contains("more than 1000"), "{message}");
    }

    #[test]
    fn a_negative_or_unknown_glue_gap_is_refused() {
        for gap in [-0.1, f64::NAN] {
            let message =
                closure_per_kerf(&Closing::GlueGap(Some(gap)), 2.0, 17.0, 20.0).unwrap_err();
            assert!(
                message.contains("glue gap must not be negative"),
                "{gap}: {message}"
            );
        }
    }
}
