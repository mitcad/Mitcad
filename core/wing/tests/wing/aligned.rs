// SPDX-License-Identifier: MIT
//! Wingtips aligned to a point of the chord: their end is on that point's
//! line, gone on past the last station as seen from above. The lines are
//! computed here from the definition of the last panel.

use mitcad_vec3::{Vec3, distance};
use mitcad_wing::{Piece, Role, Shell, TipAlignment, TipSpec, Wing, WingSpec};

use super::support::{arched, closes, ends, patch, reference, wing};

/// The leading edge, the quarter and the middle of the chord, the trailing
/// edge and one of one's own.
const RATIOS: [f64; 5] = [0.0, 0.25, 0.5, 1.0, 0.3];

const LONG: f64 = 40.0;

fn elliptical(ratio: f64, [offset, height]: [f64; 2]) -> TipSpec {
    TipSpec::Elliptical {
        extension: LONG,
        // Not used.
        termination_ratio: 0.9,
        alignment: Some(ratio),
        offset,
        height,
    }
}

fn pointed(ratio: f64, [offset, height]: [f64; 2]) -> TipSpec {
    TipSpec::Pointed {
        extension: LONG,
        termination_ratio: 0.9,
        alignment: Some(ratio),
        offset,
        height,
    }
}

fn raked(alignment: Option<f64>, degrees: [f64; 2], radii: [f64; 2]) -> TipSpec {
    let [sweep, rotation] = degrees.map(f64::to_radians);
    TipSpec::Raked {
        extension: LONG,
        sweep,
        alignment,
        chord_ratio: 0.6,
        height: 3.0,
        rotation,
        leading_edge_radius: radii[0],
        trailing_edge_radius: radii[1],
    }
}

/// The last station: the quarter chord's place, 150 mm of chord at -2
/// degrees. And how the chord and the incidence change there along z, and the
/// quarter chord.
struct End {
    at: [f64; 2],
    angle: f64,
    chord: f64,
    turn: f64,
    sweep: f64,
}

impl End {
    /// The point at `ratio` of the chord, and how its x goes on along z.
    fn line(&self, ratio: f64) -> (Vec3, f64) {
        let (behind, (sin, cos)) = ((ratio - 0.25) * 150.0, self.angle.sin_cos());
        let slope = self.sweep + (ratio - 0.25) * self.chord * cos - behind * sin * self.turn;
        (
            [self.at[0] + behind * cos, self.at[1] - behind * sin, 1000.0],
            slope,
        )
    }
}

fn without_incidence(mut spec: WingSpec) -> WingSpec {
    spec.root.incidence = 0.0;
    for panel in &mut spec.panels {
        panel.outer.incidence = 0.0;
    }
    spec
}

/// A swept tapered panel, the same twisted, and an elliptical one.
fn wings() -> [(WingSpec, End); 3] {
    let tan = |degrees: f64| f64::to_radians(degrees).tan();
    let at = [
        350.0 * tan(10.0) + 250.0 * tan(25.0),
        400.0 * tan(2.0) + 350.0 * tan(5.0) + 250.0 * tan(12.0),
    ];
    let linear = End {
        at,
        angle: 0.0,
        chord: -50.0 / 250.0,
        turn: 0.0,
        sweep: tan(25.0),
    };
    let twisted = End {
        angle: f64::to_radians(-2.0),
        turn: f64::to_radians(-2.0) / 250.0,
        ..linear
    };
    // The square of the chord is `p + q t²` with t from 0.2 to 0.9.
    let q = (150.0 * 150.0 - 200.0 * 200.0) / (0.9 * 0.9 - 0.2 * 0.2);
    let bend = q * 0.9 / 150.0 * 0.7 / 250.0;
    // The point at 75 % is on the straight line.
    let arc = End {
        at: [at[0] + 0.5 * 50.0, at[1]],
        angle: 0.0,
        chord: bend,
        turn: 0.0,
        sweep: tan(25.0) - 0.5 * bend,
    };
    [
        (without_incidence(reference()), linear),
        (reference(), twisted),
        (without_incidence(arched()), arc),
    ]
}

fn aligned(spec: &WingSpec, tip: TipSpec) -> (TipAlignment, Shell) {
    let wing = wing(spec.clone(), tip);
    let shell = wing.shell(Piece::Whole).unwrap();
    closes(&shell);
    (wing.tip_alignment().unwrap(), shell)
}

#[test]
fn an_end_point_is_on_the_line() {
    let moved = [3.0, 2.0];
    for (i, (spec, end)) in wings().iter().enumerate() {
        for ratio in RATIOS {
            let (from, slope) = end.line(ratio);
            let x = from[0] + LONG * slope;
            for tip in [elliptical(ratio, moved), pointed(ratio, moved)] {
                let (found, shell) = aligned(spec, tip);
                let wanted = [x + moved[0], from[1] + moved[1], 1000.0 + LONG];
                let off = distance(found.end_point, wanted);
                assert!(off < 1e-9, "wing {i}, {tip:?}: {found:?} {wanted:?}");
                // The faces end there.
                let face = patch(&shell, Role::TipUpper);
                let [_, last] = ends(&face.v_knots);
                for u in [0.0, 0.4, 1.0] {
                    let top = face.eval(u, last)[0];
                    assert!(distance(top, wanted) < 1e-6, "wing {i}, {tip:?}: {top:?}");
                }
            }
        }
    }
}

/// From the panel's inner end through its last station to the tip's end.
#[test]
fn the_line_is_the_panel_s_and_goes_on_along_its_tangent() {
    for (i, (spec, end)) in wings().iter().enumerate() {
        for ratio in RATIOS {
            let (from, slope) = end.line(ratio);
            let (found, _) = aligned(spec, pointed(ratio, [3.0, 2.0]));
            assert!((found.ratio - ratio).abs() < 1e-15);
            let wing = Wing::new(spec).unwrap();
            let [before @ .., last] = &found.line[..] else {
                panic!("no line");
            };
            // Straight on the first wing, which is not twisted.
            assert_eq!(before.len() == 2, i == 0, "{}", before.len());
            assert!((before[0][2] - 750.0).abs() < 1e-9);
            for p in before {
                assert!(distance(*p, wing.chord_point(p[2], ratio)) < 1e-9);
            }
            assert!(distance(before[before.len() - 1], from) < 1e-9);
            assert!((last[0] - from[0] - LONG * slope).abs() < 1e-9);
            assert!((last[2] - 1000.0 - LONG).abs() < 1e-9);
        }
    }
}

/// The point of the raked end's chord at the leading edge's and the trailing
/// edge's points, of the faces without round corners.
fn end_chord(shell: &Shell, ratio: f64) -> Vec3 {
    let [upper, lower] = [Role::TipUpper, Role::TipLower].map(|role| patch(shell, role));
    let [_, last] = ends(&upper.v_knots);
    let nose = upper.eval(0.0, last)[0];
    let (a, b) = (upper.eval(1.0, last)[0], lower.eval(1.0, last)[0]);
    [0, 1, 2].map(|k| nose[k] + ratio * (0.5 * (a[k] + b[k]) - nose[k]))
}

/// Also with a turned end, whose chord has another x, and whichever its
/// corners are: they are cut off the same tip.
#[test]
fn a_raked_end_has_its_point_on_the_line() {
    for (i, (spec, end)) in wings().iter().enumerate() {
        for ratio in RATIOS {
            let (from, slope) = end.line(ratio);
            for degrees in [[0.0, 0.0], [20.0, 5.0], [-30.0, -4.0]] {
                let sweep = slope.atan() + f64::to_radians(degrees[0]);
                let x = from[0] + LONG * sweep.tan();
                let (sharp, shell) = aligned(spec, raked(Some(ratio), degrees, [0.0; 2]));
                let found = sharp.end_point;
                assert!(
                    (found[0] - x).abs() < 1e-9,
                    "wing {i}, {ratio}: {found:?} {x}"
                );
                assert!((found[2] - 1000.0 - LONG).abs() < 1e-9);
                let made = end_chord(&shell, ratio);
                assert!(distance(made, found) < 1e-4, "{made:?} {found:?}");
                // The line itself is without the sweep.
                let last = sharp.line[sharp.line.len() - 1];
                assert!((last[0] - from[0] - LONG * slope).abs() < 1e-9);

                let (round, _) = aligned(spec, raked(Some(ratio), degrees, [12.0, 8.0]));
                assert!(distance(round.end_point, found) < 1e-12);
            }
        }
    }
}

/// The quarter chord's own sweep from its line, 25 degrees, is that without
/// an alignment.
#[test]
fn a_raked_tip_aligned_to_the_quarter_chord_is_one_swept_as_much_more() {
    for radii in [[0.0; 2], [12.0, 8.0]] {
        let shells = [
            raked(Some(0.25), [20.0, 5.0], radii),
            raked(None, [45.0, 5.0], radii),
        ]
        .map(|tip| wing(reference(), tip).shell(Piece::Tip).unwrap());
        for role in [Role::TipUpper, Role::TipLower] {
            let [a, b] = [0, 1].map(|i| patch(&shells[i], role));
            assert_eq!(a.poles.len(), b.poles.len());
            for (p, q) in a.poles.iter().zip(&b.poles) {
                assert!(distance(*p, *q) < 1e-9, "{p:?} {q:?}");
            }
        }
    }
}

#[test]
fn a_tip_without_an_alignment_has_none() {
    for tip in [
        TipSpec::Flat,
        TipSpec::Rounded { extension: None },
        raked(None, [45.0, 0.0], [0.0; 2]),
    ] {
        assert_eq!(wing(reference(), tip).tip_alignment(), None);
    }
}
