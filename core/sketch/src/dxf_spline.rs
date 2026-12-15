// SPDX-License-Identifier: MIT
//! A drawing's spline by control points as splines the geometry kernel can
//! build (mitcad#4682, GitHub mitcad/Mitcad#1611).
//!
//! The kernel, which builds a sketch's profiles and through which the view
//! draws its curves, takes a B-spline whose inner knots repeat at most
//! `degree` times and whose end knots at most `degree + 1` times. A
//! drawing may hold more: a chain of Bézier pieces written as one spline,
//! each piece with end control points of its own (its inner knots
//! `degree + 1` times), or an end knot repeated once more than a clamped
//! end needs. The sketch's own solve takes such a spline, so Insert DXF
//! kept it as it was; the view then drew none of its curves and no profile
//! could be built from them, so after Finish Sketch the drawing was gone
//! but for its points.
//!
//! The same curve is made in the form the kernel takes:
//! - knots closer than a billionth of the parameter range (at least of 1)
//!   are one, as the view groups them;
//! - an end knot repeated more than `degree + 1` times loses the extra
//!   copies with the control points they leave without influence;
//! - at an inner knot repeated more than `degree` times the curve may
//!   jump: where the control points on its two sides meet (within the
//!   insertion's tolerance) the sides are one spline with the knot there
//!   `degree` times and one control point, the later side's weights scaled
//!   so that its shape stays; where they do not meet, the spline is split
//!   there into two;
//! - a piece whose control points all lie at one place is left out.

use mitcad_dxf::Point2;

/// A spline by control points: `knots` has `control.len() + degree + 1`
/// values; `weights` is empty when every weight is 1.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SplinePiece {
    pub control: Vec<Point2>,
    pub weights: Vec<f64>,
    pub knots: Vec<f64>,
    /// Where each control point was in the spline given (mitcad#4817: a
    /// saved sketch's spline keeps its own point entities).
    pub index: Vec<usize>,
}

impl SplinePiece {
    fn weight(&self, i: usize) -> f64 {
        self.weights.get(i).copied().unwrap_or(1.0)
    }

    /// Whether it has `degree + 1` control points or more and a parameter
    /// range.
    fn has_range(&self, degree: usize) -> bool {
        let n = self.control.len();
        n > degree && self.knots.len() == n + degree + 1 && self.knots[degree] < self.knots[n]
    }

    /// Whether its first knot is there `degree + 1` times, so that it
    /// starts at its first control point.
    pub fn clamped_start(&self, degree: usize) -> bool {
        self.knots.len() > degree && self.knots[..=degree].iter().all(|k| *k == self.knots[0])
    }

    /// Whether its last knot is there `degree + 1` times, so that it ends
    /// at its last control point.
    pub fn clamped_end(&self, degree: usize) -> bool {
        let k = &self.knots;
        k.len() > degree
            && k[k.len() - degree - 1..]
                .iter()
                .all(|v| *v == k[k.len() - 1])
    }
}

/// The spline of `degree` with these control points, weights (empty when
/// all are one) and knots as the pieces the kernel can build, in their
/// order along it; why it cannot be inserted at all otherwise. `tolerance`
/// is the distance (mm) within which two control points meet.
pub(super) fn kernel_pieces(
    degree: usize,
    control: &[Point2],
    weights: &[f64],
    knots: &[f64],
    tolerance: f64,
) -> Result<Vec<SplinePiece>, String> {
    let p = degree;
    let n = control.len();
    if p == 0 || n <= p || knots.len() != n + p + 1 || !(weights.is_empty() || weights.len() == n) {
        return Err("a spline without a valid control polygon".to_owned());
    }
    if !knots.iter().all(|k| k.is_finite())
        || !control.iter().all(|c| c.x.is_finite() && c.y.is_finite())
    {
        return Err("a spline that is not finite".to_owned());
    }
    if weights.iter().any(|w| !(w.is_finite() && *w > 0.0)) {
        return Err("a spline with a weight that is not positive".to_owned());
    }
    if knots.windows(2).any(|w| w[1] < w[0]) {
        return Err("a spline whose knots decrease".to_owned());
    }
    let mut rest = SplinePiece {
        control: control.to_vec(),
        weights: if weights.iter().all(|w| *w == 1.0) {
            Vec::new()
        } else {
            weights.to_vec()
        },
        knots: knots.to_vec(),
        index: (0..n).collect(),
    };
    // Knots that close are one (the view groups knots within 1e-9).
    let snap = 1e-9 * (knots[knots.len() - 1] - knots[0]).max(1.0);
    for i in 1..rest.knots.len() {
        if rest.knots[i] - rest.knots[i - 1] <= snap {
            rest.knots[i] = rest.knots[i - 1];
        }
    }
    trim_ends(&mut rest, p);
    if !rest.has_range(p) {
        return Err("a spline without a parameter range".to_owned());
    }
    // Split where an inner knot is there more than `degree` times.
    let mut pieces: Vec<SplinePiece> = Vec::new();
    while rest.has_range(p) {
        let Some((s, m)) = inner_break(&rest.knots, p) else {
            pieces.push(rest);
            break;
        };
        // The side before ends at control point s - 1 with the knot
        // `degree + 1` times; the side after starts at s + m - 1 - degree
        // with it as many times (the control points between have no
        // influence when the knot is there more than `degree + 1` times).
        let before = SplinePiece {
            control: rest.control[..s].to_vec(),
            weights: slice(&rest.weights, 0, s),
            knots: rest.knots[..=s + p].to_vec(),
            index: rest.index[..s].to_vec(),
        };
        let first = s + m - 1 - p;
        let after = SplinePiece {
            control: rest.control[first..].to_vec(),
            weights: slice(&rest.weights, first, rest.control.len()),
            knots: rest.knots[first..].to_vec(),
            index: rest.index[first..].to_vec(),
        };
        if before.has_range(p) {
            pieces.push(before);
        }
        rest = after;
    }
    // Sides that meet are one spline again.
    let mut joined: Vec<SplinePiece> = Vec::new();
    for piece in pieces {
        match joined.last_mut() {
            Some(last) if meet(last, &piece, p, tolerance) => join(last, piece, p),
            _ => joined.push(piece),
        }
    }
    // Pieces of no length draw nothing.
    joined.retain(|piece| {
        let first = piece.control[0];
        piece
            .control
            .iter()
            .any(|c| (c.x - first.x).hypot(c.y - first.y) > tolerance)
    });
    if joined.is_empty() {
        return Err("a spline without length".to_owned());
    }
    for piece in &mut joined {
        if piece.weights.iter().all(|w| *w == 1.0) {
            piece.weights.clear();
        }
    }
    Ok(joined)
}

/// `weights[from..to]`, or none when there are none.
fn slice(weights: &[f64], from: usize, to: usize) -> Vec<f64> {
    if weights.is_empty() {
        Vec::new()
    } else {
        weights[from..to].to_vec()
    }
}

/// The first and the last knot at most `degree + 1` times: an extra copy
/// goes with the control point at that end, whose basis function is zero
/// over the whole parameter range.
fn trim_ends(piece: &mut SplinePiece, degree: usize) {
    let run = |knots: &[f64], value: f64| knots.iter().take_while(|k| **k == value).count();
    while piece.control.len() > degree + 1 && run(&piece.knots, piece.knots[0]) > degree + 1 {
        piece.knots.remove(0);
        piece.control.remove(0);
        piece.index.remove(0);
        if !piece.weights.is_empty() {
            piece.weights.remove(0);
        }
    }
    while piece.control.len() > degree + 1 {
        let last = piece.knots[piece.knots.len() - 1];
        if piece.knots.iter().rev().take_while(|k| **k == last).count() <= degree + 1 {
            break;
        }
        piece.knots.pop();
        piece.control.pop();
        piece.index.pop();
        piece.weights.pop();
    }
}

/// The first inner knot (neither the first nor the last value) that is
/// there more than `degree` times: where its copies start and how many
/// there are.
fn inner_break(knots: &[f64], degree: usize) -> Option<(usize, usize)> {
    let mut start = 0;
    while start < knots.len() {
        let end = start
            + knots[start..]
                .iter()
                .take_while(|k| **k == knots[start])
                .count();
        if start > 0 && end < knots.len() && end - start > degree {
            return Some((start, end - start));
        }
        start = end;
    }
    None
}

/// Whether `b` starts where `a` ends: both clamped at the same knot there,
/// their control points at that end within `tolerance`.
fn meet(a: &SplinePiece, b: &SplinePiece, degree: usize, tolerance: f64) -> bool {
    let (Some(end), Some(start)) = (a.control.last(), b.control.first()) else {
        return false;
    };
    a.clamped_end(degree)
        && b.clamped_start(degree)
        && a.knots.last() == b.knots.first()
        && (end.x - start.x).hypot(end.y - start.y) <= tolerance
}

/// `b` appended to `a` where they meet: the knot there `degree` times,
/// `a`'s end control point for both, `b`'s weights scaled so that the
/// junction's weight is `a`'s (a side's curve keeps its shape when all
/// its weights are scaled alike).
fn join(a: &mut SplinePiece, b: SplinePiece, degree: usize) {
    let factor = a.weight(a.control.len() - 1) / b.weight(0);
    if !a.weights.is_empty() || !b.weights.is_empty() {
        let mut weights: Vec<f64> = (0..a.control.len()).map(|i| a.weight(i)).collect();
        weights.extend((1..b.control.len()).map(|i| b.weight(i) * factor));
        a.weights = weights;
    }
    a.control.extend_from_slice(&b.control[1..]);
    a.index.extend_from_slice(&b.index[1..]);
    a.knots.pop();
    a.knots.extend_from_slice(&b.knots[degree + 1..]);
}
