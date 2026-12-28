// SPDX-License-Identifier: MIT
//! Loss coefficients of tees and wyes by formula, for the flow patterns a
//! component's data leaves out: Crane, Flow of Fluids Through Valves,
//! Fittings, and Pipe (TP 410, 2009), chapter 2, "Tees and Wyes". They are
//! referred to the velocity of the common end, as the data are, and hold
//! where the run keeps its bore.

/// The angles the formulas are given for, and their factor F.
const ANGLES: [(f64, f64); 4] = [(30.0, 1.74), (45.0, 1.41), (60.0, 1.0), (90.0, 0.0)];

fn factor(angle: f64) -> f64 {
    let last = ANGLES.len() - 1;
    if angle <= ANGLES[0].0 {
        return ANGLES[0].1;
    }
    for pair in ANGLES.windows(2) {
        let ((a, fa), (b, fb)) = (pair[0], pair[1]);
        if angle <= b {
            return fa + (angle - a) / (b - a) * (fb - fa);
        }
    }
    ANGLES[last].1
}

/// The formulas' other factors change between 60° and 90°.
const STEEP: f64 = 75.0;

/// The coefficient of the leg `branch` or the run, when the flow divides
/// or combines, over `share`, the **branch's** share of the common flow;
/// `area` is the branch's area through the run's.
pub(crate) fn coefficient(dividing: bool, branch: bool, angle: f64, area: f64, share: f64) -> f64 {
    let speed = share / area;
    match (dividing, branch) {
        (true, true) => {
            let slim = area.sqrt() <= 2.0 / 3.0;
            let (h, j) = if angle < 60.0 || slim {
                (1.0, 2.0)
            } else {
                (0.3, 0.0)
            };
            let g = if angle < STEEP {
                match (area <= 0.35, share) {
                    (true, q) if q <= 0.4 => 1.1 - 0.7 * q,
                    (true, _) => 0.85,
                    (false, q) if q <= 0.6 => 1.0 - 0.6 * q,
                    (false, _) => 0.6,
                }
            } else if area <= 2.0 / 3.0 {
                1.0
            } else {
                1.0 + 0.3 * share * share
            };
            g * (1.0 + h * speed * speed - j * speed * angle.to_radians().cos())
        }
        (true, false) => {
            let m = if area <= 0.4 {
                0.4
            } else if share <= 0.5 {
                2.0 * (2.0 * share - 1.0)
            } else {
                0.3 * (2.0 * share - 1.0)
            };
            m * share * share
        }
        (false, true) => {
            let c = if area <= 0.35 {
                1.0
            } else if share <= 0.4 {
                0.9 * (1.0 - share)
            } else {
                0.55
            };
            let rest = 1.0 - share;
            c * (1.0 + speed * speed - 2.0 * rest * rest - factor(angle) / area * share * share)
        }
        (false, false) => {
            if angle < STEEP {
                let rest = 1.0 - share;
                1.0 - rest * rest - factor(angle) / area * share * share
            } else {
                1.55 * share - share * share
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Crane's example 7-36: a 45° wye of equal bores, 1515 l/min through
    /// the run and 950 l/min through the branch.
    #[test]
    fn the_published_example_of_a_dividing_wye() {
        let share = 950.0 / (950.0 + 1515.0);
        let branch = coefficient(true, true, 45.0, 1.0, share);
        assert!((branch - 0.4640).abs() < 1e-3, "{branch}");
        let run = coefficient(true, false, 45.0, 1.0, share);
        assert!((run + 0.0681).abs() < 1e-3, "{run}");
    }

    #[test]
    fn a_square_tee_that_combines() {
        // Nothing from the branch: the run goes straight through.
        assert_eq!(coefficient(false, false, 90.0, 1.0, 0.0), 0.0);
        // The branch is drawn in while its share is small.
        assert!(coefficient(false, true, 90.0, 1.0, 0.1) < 0.0);
        // Everything from the branch: 0.55 (1 + 1).
        let all = coefficient(false, true, 90.0, 1.0, 1.0);
        assert!((all - 1.1).abs() < 1e-12, "{all}");
    }
}
