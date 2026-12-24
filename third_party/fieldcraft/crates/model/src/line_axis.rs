//! The axis of a line element and a beam section's orientation along it: what the model check
//! and the beam kernels (`fieldcraft_fem::beam`, `fieldcraft_fem::beam3`) refuse alike.
//!
//! The axis is x(ξ) = Σ Nᵢ(ξ) xᵢ on ξ ∈ [−1, 1], the nodes in the model's order: a chord for two
//! nodes; for three (ends, then middle) a parabola whose tangent is x′(ξ) = a + b ξ with
//! a = (x₂ − x₁)/2 and b = x₁ + x₂ − 2x₃.

/// An orientation vector within this sine of the axis's tangent is parallel to it: the section's
/// axes (the orientation made normal to the tangent) are undefined there.
pub const ORIENTATION_PARALLEL: f64 = 1e-6; // unit-factors: the sine of an angle

/// What is wrong with a line element's axis or a section's orientation along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisProblem {
    /// Not two or three nodes, or coordinates that are not finite.
    Nodes,
    /// The tangent vanishes somewhere: no length, or the axis stops and folds back (a middle
    /// node outside the middle half of a straight span).
    Folded,
    /// The orientation vector is zero or not finite.
    Orientation,
    /// The orientation vector is along the tangent somewhere ([`ORIENTATION_PARALLEL`]).
    Parallel,
}

impl std::fmt::Display for AxisProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            AxisProblem::Nodes => "a line element has two or three nodes with finite coordinates",
            AxisProblem::Folded => "the beam's axis folds back on itself or has no length (a middle node off its span)",
            AxisProblem::Orientation => "a beam's orientation vector must be nonzero and finite",
            AxisProblem::Parallel => "the beam section's orientation vector is parallel to the beam somewhere along it",
        })
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Checks a line element's axis and a section orientation along it.
///
/// - **Folded.** |x′| is least at ξ = −a·b/|b|², clamped to [−1, 1]; the axis is refused when that
///   least is at most √ε (|a| + |b|), ε the machine epsilon: below it the arc-length derivatives
///   Nᵢ′/|x′| of the element's strains exceed its other entries by more than 1/√ε, so the
///   stiffness, which goes as their square, is singular to working precision.
/// - **Parallel.** The sine² of the angle between ô and x′, |ô × x′|²/|x′|², is a ratio of
///   quadratics N/D in ξ, least at an end or where N′D − ND′ = 0, a quadratic in ξ (its cubic
///   terms cancel); the orientation is refused when that least sine is at most
///   [`ORIENTATION_PARALLEL`].
pub fn check_line_axis(xyz: &[[f64; 3]], orientation: [f64; 3]) -> Result<(), AxisProblem> {
    let finite = |v: &[f64; 3]| v.iter().all(|c| c.is_finite());
    let (a, b): ([f64; 3], [f64; 3]) = match xyz {
        [x1, x2] if finite(x1) && finite(x2) => (std::array::from_fn(|c| 0.5 * (x2[c] - x1[c])), [0.0; 3]),
        [x1, x2, x3] if finite(x1) && finite(x2) && finite(x3) => {
            (std::array::from_fn(|c| 0.5 * (x2[c] - x1[c])), std::array::from_fn(|c| x1[c] + x2[c] - 2.0 * x3[c]))
        }
        _ => return Err(AxisProblem::Nodes),
    };
    let (aa, bb) = (dot(a, a), dot(b, b));
    let xi = if bb > 0.0 { (-dot(a, b) / bb).clamp(-1.0, 1.0) } else { 0.0 };
    let least = dot(std::array::from_fn(|c| a[c] + b[c] * xi), std::array::from_fn(|c| a[c] + b[c] * xi)).sqrt();
    if !(least > f64::EPSILON.sqrt() * (aa.sqrt() + bb.sqrt())) {
        return Err(AxisProblem::Folded);
    }
    let length = dot(orientation, orientation).sqrt();
    if !(length > 0.0 && length.is_finite()) {
        return Err(AxisProblem::Orientation);
    }
    let o = orientation.map(|c| c / length);
    let (p, q) = (cross(o, a), cross(o, b));
    let [n0, n1, n2] = [dot(p, p), 2.0 * dot(p, q), dot(q, q)];
    let [d0, d1, d2] = [aa, 2.0 * dot(a, b), bb];
    let (c0, c1, c2) = (n1 * d0 - n0 * d1, 2.0 * (n2 * d0 - n0 * d2), n2 * d1 - n1 * d2);
    let mut candidates = vec![-1.0, 1.0];
    let disc = c1 * c1 - 4.0 * c2 * c0;
    if c2 != 0.0 && disc >= 0.0 {
        // The root of larger magnitude, then the other from the product c0/c2 (no cancellation).
        let big = -0.5 * (c1 + c1.signum() * disc.sqrt());
        candidates.extend([big / c2, if big != 0.0 { c0 / big } else { 0.0 }]);
    } else if c1 != 0.0 {
        candidates.push(-c0 / c1);
    }
    let sine2 = |x: f64| (n0 + n1 * x + n2 * x * x) / (d0 + d1 * x + d2 * x * x);
    let least = candidates.into_iter().filter(|x| (-1.0..=1.0).contains(x)).map(sine2).fold(f64::INFINITY, f64::min);
    if least.sqrt() > ORIENTATION_PARALLEL { Ok(()) } else { Err(AxisProblem::Parallel) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_parabolas_and_orientations() {
        assert_eq!(check_line_axis(&[[0.0; 3], [1.0, 0.0, 0.0]], [0.0, 1.0, 0.0]), Ok(()));
        assert_eq!(check_line_axis(&[[0.0; 3], [1.0, 0.0, 0.0]], [2.0, 0.0, 0.0]), Err(AxisProblem::Parallel));
        assert_eq!(check_line_axis(&[[0.0; 3], [0.0; 3]], [0.0, 1.0, 0.0]), Err(AxisProblem::Folded));
        assert_eq!(check_line_axis(&[[0.0; 3], [1.0, 0.0, 0.0]], [0.0; 3]), Err(AxisProblem::Orientation));
        assert_eq!(check_line_axis(&[[0.0; 3]], [0.0, 1.0, 0.0]), Err(AxisProblem::Nodes));
        assert_eq!(check_line_axis(&[[0.0; 3], [1.0, f64::NAN, 0.0]], [0.0, 1.0, 0.0]), Err(AxisProblem::Nodes));
        // A middle node at 0.9 of a straight span: x′ vanishes at ξ = 5/8.
        assert_eq!(check_line_axis(&[[0.0; 3], [10.0, 0.0, 0.0], [9.0, 0.0, 0.0]], [0.0, 1.0, 0.0]), Err(AxisProblem::Folded));
        // A quarter circle in one element is fine: its tangent turns by a right angle.
        let quarter = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2, 0.0]];
        assert_eq!(check_line_axis(&quarter, [0.0, 0.0, 1.0]), Ok(()));
        // x(ξ) = (5ξ, 2(1 − ξ²), 0): the tangent (5, −4ξ) is along (5, −1.6) at ξ = 0.4 only,
        // between the ends and the Gauss points.
        let curve = [[-5.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        assert_eq!(check_line_axis(&curve, [5.0, -1.6, 0.0]), Err(AxisProblem::Parallel));
        assert_eq!(check_line_axis(&curve, [5.0, -1.6, 0.1]), Ok(()));
    }
}
