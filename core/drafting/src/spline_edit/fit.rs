// SPDX-License-Identifier: MIT
//! A spline worked out from its fit data (mitcad#5220): the cubic B-spline
//! through its fit points (or within its fit tolerance of them), with the
//! tangents given at its ends (else ends free of bend), corners at its
//! kinks and, closed, one smooth curve round. Spline's Fit method
//! (`crate::command::draw_spline`, mitcad#4740) draws with the open case
//! of it.
//!
//! - Parameters: the chord lengths between the points, over the whole
//!   spline (round to the first point again when it is closed), from 0 to
//!   1; a tangent's derivative is the spline's chord length long.
//! - Through the points: clamped cubic knots with the inner points'
//!   parameters inside; one row a point, one an end condition.
//! - Within a tolerance: the fewest control points (knots by averaging
//!   the parameters, The NURBS Book 9.69) whose least squares curve,
//!   through the end points and with the end conditions kept exactly,
//!   passes each fit point within the tolerance.
//! - Kinks: the spline is fitted piece by piece between them, each piece
//!   with ends free of bend, and the pieces are joined with knots of full
//!   multiplicity (a corner). Closed, the piece across the first point
//!   is fitted whole and cut there.

use mitcad_geom2d::geometry::{Nurbs, P2};

/// What a spline is fitted from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FitSpec<'a> {
    pub(crate) points: &'a [P2],
    /// Unit directions at the start and end; None free of bend.
    pub(crate) start: Option<P2>,
    pub(crate) end: Option<P2>,
    /// 0 (or less): through the points.
    pub(crate) tolerance: f64,
    /// The fit points with a corner, by index.
    pub(crate) kinks: &'a [usize],
    pub(crate) closed: bool,
}

/// A fitted spline's cubic knots and control points.
pub(crate) type Fitted = (Vec<f64>, Vec<P2>);

/// An end condition of a piece.
#[derive(Clone, Copy, Debug)]
enum End {
    /// No bend there.
    Natural,
    /// The derivative there.
    Derivative(P2),
    /// The first and second derivatives at the start equal to those at
    /// the end (a closed spline's both ends).
    Periodic,
}

/// The B-spline basis functions of `degree` that are not zero at `u` (The
/// NURBS Book, A2.2): the span's index and their values, the first that of
/// control point `span - degree`. `count` control points; `u` outside the
/// domain takes its nearest end's span.
#[allow(clippy::needless_range_loop)]
pub(crate) fn basis(knots: &[f64], degree: usize, count: usize, u: f64) -> (usize, Vec<f64>) {
    let p = degree;
    let span = if u >= knots[count] {
        // The last span that is not empty.
        let mut i = count - 1;
        while i > p && knots[i] >= knots[count] {
            i -= 1;
        }
        i
    } else if u <= knots[p] {
        let mut i = p;
        while i + 1 < count && knots[i + 1] <= knots[p] {
            i += 1;
        }
        i
    } else {
        let (mut lo, mut hi) = (p, count);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if u < knots[mid] {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        lo
    };
    let mut n = vec![0.0; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    n[0] = 1.0;
    for j in 1..=p {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let temp = if den != 0.0 { n[r] / den } else { 0.0 };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    (span, n)
}

/// Solves `a x = b` for `N` right-hand sides by elimination with partial
/// pivoting; None when `a` is singular.
#[allow(clippy::needless_range_loop)]
pub(crate) fn solve<const N: usize>(
    mut a: Vec<Vec<f64>>,
    mut b: Vec<[f64; N]>,
) -> Option<Vec<[f64; N]>> {
    let n = b.len();
    let scale = a
        .iter()
        .flat_map(|row| row.iter())
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    for col in 0..n {
        let mut pivot = col;
        for row in col + 1..n {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() <= 1e-14 * scale {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                let v = f * a[col][k];
                a[row][k] -= v;
            }
            let pivot_row = b[col];
            for (k, value) in b[row].iter_mut().enumerate() {
                *value -= f * pivot_row[k];
            }
        }
    }
    let mut x = vec![[0.0; N]; n];
    for row in (0..n).rev() {
        let mut s = b[row];
        for k in row + 1..n {
            for (c, value) in s.iter_mut().enumerate() {
                *value -= a[row][k] * x[k][c];
            }
        }
        for (c, value) in s.iter().enumerate() {
            x[row][c] = value / a[row][row];
        }
    }
    x.iter()
        .all(|v| v.iter().all(|c| c.is_finite()))
        .then_some(x)
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The point of a cubic B-spline at `u`.
fn point_at(knots: &[f64], control: &[P2], u: f64) -> P2 {
    let (span, n) = basis(knots, 3, control.len(), u);
    let mut out = [0.0, 0.0];
    for (i, v) in n.iter().enumerate() {
        let c = control[span - 3 + i];
        out[0] += v * c[0];
        out[1] += v * c[1];
    }
    out
}

/// One row of a piece's equations: a coefficient for each control point
/// and its right-hand side.
struct Row {
    coeffs: Vec<f64>,
    rhs: P2,
}

impl Row {
    fn new(count: usize, rhs: P2) -> Row {
        Row {
            coeffs: vec![0.0; count],
            rhs,
        }
    }

    /// The row of the point at `u`.
    fn through(knots: &[f64], count: usize, u: f64, at: P2) -> Row {
        let mut row = Row::new(count, at);
        let (span, n) = basis(knots, 3, count, u);
        for (i, v) in n.iter().enumerate() {
            row.coeffs[span - 3 + i] = *v;
        }
        row
    }
}

/// The rows of a piece's end conditions over the knots `u` (clamped,
/// cubic, `count` control points); `length` scales a derivative given.
fn end_rows(u: &[f64], count: usize, start: End, end: End, length: f64) -> Vec<Row> {
    let m = count;
    let (a, b) = (u[0], u[u.len() - 1]);
    // The spans next to the ends.
    let (d0, d1) = (u[4] - a, u[5] - a);
    let (e1, e2) = (b - u[m - 1], b - u[m - 2]);
    let mut rows = Vec::new();
    let natural_start = || {
        let mut row = Row::new(m, [0.0, 0.0]);
        row.coeffs[0] += 1.0 / d0;
        row.coeffs[1] -= 1.0 / d0 + 1.0 / d1;
        row.coeffs[2] += 1.0 / d1;
        row
    };
    let natural_end = || {
        let mut row = Row::new(m, [0.0, 0.0]);
        row.coeffs[m - 1] += 1.0 / e1;
        row.coeffs[m - 2] -= 1.0 / e1 + 1.0 / e2;
        row.coeffs[m - 3] += 1.0 / e2;
        row
    };
    match (start, end) {
        (End::Periodic, _) | (_, End::Periodic) => {
            // C'(a) = C'(b).
            let mut c1 = Row::new(m, [0.0, 0.0]);
            c1.coeffs[0] -= 1.0 / d0;
            c1.coeffs[1] += 1.0 / d0;
            c1.coeffs[m - 2] += 1.0 / e1;
            c1.coeffs[m - 1] -= 1.0 / e1;
            rows.push(c1);
            // C''(a) = C''(b), each divided by 6.
            let mut c2 = Row::new(m, [0.0, 0.0]);
            c2.coeffs[0] += 1.0 / (d0 * d0);
            c2.coeffs[1] -= 1.0 / (d0 * d1) + 1.0 / (d0 * d0);
            c2.coeffs[2] += 1.0 / (d0 * d1);
            c2.coeffs[m - 1] -= 1.0 / (e1 * e1);
            c2.coeffs[m - 2] += 1.0 / (e1 * e1) + 1.0 / (e1 * e2);
            c2.coeffs[m - 3] -= 1.0 / (e1 * e2);
            rows.push(c2);
        }
        _ => {
            rows.push(match start {
                End::Derivative(t) => {
                    // C'(a) = 3 / d0 (P1 - P0).
                    let f = d0 / 3.0 * length;
                    let mut row = Row::new(m, [t[0] * f, t[1] * f]);
                    row.coeffs[0] -= 1.0;
                    row.coeffs[1] += 1.0;
                    row
                }
                _ => natural_start(),
            });
            rows.push(match end {
                End::Derivative(t) => {
                    let f = e1 / 3.0 * length;
                    let mut row = Row::new(m, [t[0] * f, t[1] * f]);
                    row.coeffs[m - 2] -= 1.0;
                    row.coeffs[m - 1] += 1.0;
                    row
                }
                _ => natural_end(),
            });
        }
    }
    rows
}

/// The control points of `count` that meet the `hard` rows exactly and the
/// `soft` ones in the least squares sense (the normal equations bordered
/// by the hard rows); None when they have no one answer.
fn constrained(count: usize, hard: &[Row], soft: &[Row]) -> Option<Vec<P2>> {
    if soft.is_empty() {
        if hard.len() != count {
            return None;
        }
        let a = hard.iter().map(|r| r.coeffs.clone()).collect();
        let b = hard.iter().map(|r| r.rhs).collect();
        return solve(a, b);
    }
    let size = count + hard.len();
    let mut a = vec![vec![0.0; size]; size];
    let mut b = vec![[0.0, 0.0]; size];
    for row in soft {
        for (i, ci) in row.coeffs.iter().enumerate() {
            if *ci == 0.0 {
                continue;
            }
            for (j, cj) in row.coeffs.iter().enumerate() {
                a[i][j] += ci * cj;
            }
            b[i][0] += ci * row.rhs[0];
            b[i][1] += ci * row.rhs[1];
        }
    }
    for (k, row) in hard.iter().enumerate() {
        for (i, c) in row.coeffs.iter().enumerate() {
            a[count + k][i] = *c;
            a[i][count + k] = *c;
        }
        b[count + k] = row.rhs;
    }
    let x = solve(a, b)?;
    Some(x[..count].to_vec())
}

/// The knots through the points: clamped cubic over the points'
/// parameters, the inner ones inside.
fn through_knots(params: &[f64]) -> Vec<f64> {
    let (a, b) = (params[0], params[params.len() - 1]);
    let mut knots = vec![a; 4];
    knots.extend_from_slice(&params[1..params.len() - 1]);
    knots.extend(std::iter::repeat_n(b, 4));
    knots
}

/// Clamped cubic knots for `count` control points by averaging the
/// points' parameters (The NURBS Book, 9.69).
fn averaged_knots(params: &[f64], count: usize) -> Vec<f64> {
    let n = params.len();
    let (a, b) = (params[0], params[n - 1]);
    let d = n as f64 / (count - 3) as f64;
    let mut knots = vec![a; 4];
    for j in 1..=count - 4 {
        let jd = j as f64 * d;
        let i = (jd.floor() as usize).clamp(1, n - 1);
        let alpha = jd - i as f64;
        knots.push((1.0 - alpha) * params[i - 1] + alpha * params[i]);
    }
    knots.extend(std::iter::repeat_n(b, 4));
    knots
}

/// The piece through `points` at `params`.
fn interpolated(
    points: &[P2],
    params: &[f64],
    start: End,
    end: End,
    length: f64,
) -> Option<Fitted> {
    let knots = through_knots(params);
    let count = points.len() + 2;
    let mut hard: Vec<Row> = points
        .iter()
        .zip(params)
        .map(|(p, u)| Row::through(&knots, count, *u, *p))
        .collect();
    hard.extend(end_rows(&knots, count, start, end, length));
    let control = constrained(count, &hard, &[])?;
    Some((knots, control))
}

/// The piece of `count` control points nearest to `points` in the least
/// squares sense, through its end points with its end conditions.
fn approximated(
    points: &[P2],
    params: &[f64],
    start: End,
    end: End,
    length: f64,
    count: usize,
) -> Option<Fitted> {
    let n = points.len();
    let knots = averaged_knots(params, count);
    if knots.windows(2).any(|k| k[0] > k[1]) {
        return None;
    }
    let mut hard = vec![
        Row::through(&knots, count, params[0], points[0]),
        Row::through(&knots, count, params[n - 1], points[n - 1]),
    ];
    hard.extend(end_rows(&knots, count, start, end, length));
    let soft: Vec<Row> = (1..n - 1)
        .map(|k| Row::through(&knots, count, params[k], points[k]))
        .collect();
    let control = constrained(count, &hard, &soft)?;
    Some((knots, control))
}

/// One piece: through its points, or with a tolerance the fewest control
/// points within it.
fn piece(
    points: &[P2],
    params: &[f64],
    start: End,
    end: End,
    tolerance: f64,
    length: f64,
) -> Option<Fitted> {
    let n = points.len();
    let exact = || interpolated(points, params, start, end, length);
    if tolerance.is_nan() || tolerance <= 0.0 || n <= 2 {
        return exact();
    }
    let within = |fitted: &Fitted| {
        points
            .iter()
            .zip(params)
            .all(|(p, u)| dist(point_at(&fitted.0, &fitted.1, *u), *p) <= tolerance)
    };
    // The fewest control points within the tolerance: their count is
    // searched by halves (more points come nearer, through them all at
    // n + 2).
    let (mut lo, mut hi) = (4, n + 2);
    let mut best: Option<Fitted> = None;
    while lo < hi {
        let mid = (lo + hi) / 2;
        match approximated(points, params, start, end, length, mid) {
            Some(fitted) if within(&fitted) => {
                best = Some(fitted);
                hi = mid;
            }
            _ => lo = mid + 1,
        }
    }
    best.or_else(exact)
}

/// Pieces end to end (each a clamped cubic, the next starting where the
/// last ends) as one spline with a corner at each joint.
fn joined(pieces: Vec<Fitted>) -> Fitted {
    let mut pieces = pieces.into_iter();
    let (mut knots, mut control) = pieces.next().unwrap_or_default();
    for (k, c) in pieces {
        knots.pop();
        knots.extend_from_slice(&k[4..]);
        control.extend_from_slice(&c[1..]);
    }
    (knots, control)
}

const NO_FIT: &str = "No spline runs through these fit points: move or delete one.";

/// The spline of a fit: its cubic knots and control points. Refused in
/// words for too few points and for two points one after the other at
/// the same place.
pub(crate) fn fit(spec: &FitSpec<'_>) -> Result<Fitted, String> {
    let n = spec.points.len();
    if n < 2 {
        return Err("A spline through fit points has two of them at least.".to_string());
    }
    if spec.closed && n < 3 {
        return Err("A closed spline has three fit points at least.".to_string());
    }
    let mut chain = spec.points.to_vec();
    if spec.closed {
        chain.push(spec.points[0]);
    }
    let size = chain
        .iter()
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    if !chain.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        return Err(NO_FIT.to_string());
    }
    if chain.windows(2).any(|w| dist(w[0], w[1]) <= 1e-12 * size) {
        return Err(
            "Two fit points one after the other are at the same place: move or delete one."
                .to_string(),
        );
    }
    let mut params = vec![0.0];
    for w in chain.windows(2) {
        let last = *params.last().unwrap_or(&0.0);
        params.push(last + dist(w[0], w[1]));
    }
    let length = *params.last().unwrap_or(&0.0);
    for t in &mut params {
        *t /= length;
    }
    let last = chain.len() - 1;
    params[last] = 1.0;
    let tangent = |t: Option<P2>| t.map_or(End::Natural, End::Derivative);
    let (start, end) = (tangent(spec.start), tangent(spec.end));
    let tol = spec.tolerance;
    let mut kinks: Vec<usize> = spec
        .kinks
        .iter()
        .copied()
        .filter(|k| {
            if spec.closed {
                *k < n
            } else {
                *k > 0 && *k < n - 1
            }
        })
        .collect();
    kinks.sort_unstable();
    kinks.dedup();
    let fitted = if kinks.is_empty() {
        if spec.closed {
            // Smooth round, or the tangent given at the first point.
            let (s, e) = match (spec.start, spec.end) {
                (Some(t), _) | (None, Some(t)) => (End::Derivative(t), End::Derivative(t)),
                (None, None) => (End::Periodic, End::Periodic),
            };
            piece(&chain, &params, s, e, tol, length)
        } else {
            piece(&chain, &params, start, end, tol, length)
        }
    } else if !spec.closed || kinks[0] == 0 {
        // Pieces between the kinks; a closed spline with a corner at its
        // first point is open there.
        let mut bounds = vec![0];
        bounds.extend(kinks.iter().copied().filter(|k| *k > 0));
        bounds.push(last);
        let mut pieces = Vec::new();
        for w in bounds.windows(2) {
            let (i, j) = (w[0], w[1]);
            let s = if i == 0 { start } else { End::Natural };
            let e = if j == last { end } else { End::Natural };
            pieces.push(piece(&chain[i..=j], &params[i..=j], s, e, tol, length));
        }
        pieces.into_iter().collect::<Option<Vec<_>>>().map(joined)
    } else {
        closed_with_kinks(&chain, &params, &kinks, tol, length)
    };
    let (knots, control) = fitted.ok_or_else(|| NO_FIT.to_string())?;
    if !control.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        return Err(NO_FIT.to_string());
    }
    Ok((knots, control))
}

/// A closed spline with corners, none at its first point: the pieces
/// between the corners, the one across the first point fitted whole and
/// cut there. `chain` ends with the first point again (at 1).
fn closed_with_kinks(
    chain: &[P2],
    params: &[f64],
    kinks: &[usize],
    tol: f64,
    length: f64,
) -> Option<Fitted> {
    let last = chain.len() - 1;
    let (first_kink, last_kink) = (kinks[0], kinks[kinks.len() - 1]);
    // Across the first point: from the last kink round to the first.
    let mut points: Vec<P2> = chain[last_kink..=last].to_vec();
    let mut across: Vec<f64> = params[last_kink..=last].to_vec();
    points.extend_from_slice(&chain[1..=first_kink]);
    across.extend(params[1..=first_kink].iter().map(|t| t + 1.0));
    let (knots, control) = piece(&points, &across, End::Natural, End::Natural, tol, length)?;
    let whole = Nurbs {
        degree: 3,
        control,
        weights: Vec::new(),
        knots,
    };
    let before = whole.piece(params[last_kink], 1.0)?;
    let mut after = whole.piece(1.0, 1.0 + params[first_kink])?;
    for k in &mut after.knots {
        *k -= 1.0;
    }
    let mut pieces = vec![(after.knots, after.control)];
    for w in kinks.windows(2) {
        let (i, j) = (w[0], w[1]);
        pieces.push(piece(
            &chain[i..=j],
            &params[i..=j],
            End::Natural,
            End::Natural,
            tol,
            length,
        )?);
    }
    pieces.push((before.knots, before.control));
    // The first and last points exactly the first fit point.
    let (knots, mut control) = joined(pieces);
    if let Some(p) = control.first_mut() {
        *p = chain[0];
    }
    if let Some(p) = control.last_mut() {
        *p = chain[0];
    }
    Some((knots, control))
}
