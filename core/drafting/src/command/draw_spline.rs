// SPDX-License-Identifier: MIT
//! Spline (mitcad#4740): a `SPLINE` from points until Enter, drawn from
//! the second point on and changed with each point after.
//!
//! - Fit (the method at first): the cubic spline through the points, its
//!   ends free of bend (natural), its knots spaced by the chords between
//!   the points; the points kept as its fit points.
//! - CV: the points are its control points, cubic (or of one degree less
//!   than the points while they are fewer than four), its knots clamped
//!   and even.

use mitcad_geom2d::geometry::{P2, clamped_uniform_knots};

use super::draw::{dist, put_entity, same_point};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, Spline};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The command `spline`.
#[derive(Default)]
pub struct SplineCommand {
    /// CV: control points, else fit points.
    control: bool,
    /// Method asked for.
    choosing: bool,
    points: Vec<P2>,
    entity: Option<Handle>,
}

/// A new run of Spline.
pub fn make_spline() -> Box<dyn Command> {
    Box::<SplineCommand>::default()
}

/// The B-spline basis functions of `degree` that are not zero at `u`: the
/// span's index and their values, the first that of control point
/// `span - degree`.
#[allow(clippy::needless_range_loop)]
fn basis(knots: &[f64], degree: usize, count: usize, u: f64) -> (usize, Vec<f64>) {
    let mut span = degree;
    if u >= knots[count] {
        span = count - 1;
    } else {
        while span + 1 < count && knots[span + 1] <= u {
            span += 1;
        }
    }
    let mut n = vec![0.0; degree + 1];
    let mut left = vec![0.0; degree + 1];
    let mut right = vec![0.0; degree + 1];
    n[0] = 1.0;
    for j in 1..=degree {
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

/// Solves `a x = b` (two right-hand sides) by elimination with partial
/// pivoting; None when `a` is singular.
#[allow(clippy::needless_range_loop)]
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<P2>) -> Option<Vec<P2>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-14 {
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
            b[row] = [b[row][0] - f * b[col][0], b[row][1] - f * b[col][1]];
        }
    }
    let mut x = vec![[0.0, 0.0]; n];
    for row in (0..n).rev() {
        let mut s = b[row];
        for k in row + 1..n {
            s = [s[0] - a[row][k] * x[k][0], s[1] - a[row][k] * x[k][1]];
        }
        x[row] = [s[0] / a[row][row], s[1] / a[row][row]];
    }
    Some(x)
}

/// The cubic spline through `fit` (two points or more, no two the same
/// one after the other): its knots and control points. Natural ends (no
/// bend), the knots at the points' chord-length parameters.
pub(crate) fn fit_spline(fit: &[P2]) -> Option<(Vec<f64>, Vec<P2>)> {
    let m = fit.len();
    if m < 2 {
        return None;
    }
    let mut params = vec![0.0];
    for w in fit.windows(2) {
        let last = *params.last().unwrap_or(&0.0);
        params.push(last + dist(w[0], w[1]));
    }
    let total = *params.last().unwrap_or(&0.0);
    if total <= 0.0 {
        return None;
    }
    for t in &mut params {
        *t /= total;
    }
    // Clamped cubic knots with the inner points' parameters inside.
    let degree = 3;
    let mut knots = vec![0.0; degree + 1];
    knots.extend_from_slice(&params[1..m - 1]);
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    let count = m + 2;
    let mut rows = vec![vec![0.0; count]; count];
    let mut rhs = vec![[0.0, 0.0]; count];
    // No bend at the start: (P2 - P1) / u5 = (P1 - P0) / u4.
    let (u4, u5) = (knots[4], knots[5]);
    rows[0][0] = 1.0 / u4;
    rows[0][1] = -(1.0 / u4 + 1.0 / u5);
    rows[0][2] = 1.0 / u5;
    // Through each point.
    for (k, (t, p)) in params.iter().zip(fit).enumerate() {
        let (span, n) = basis(&knots, degree, count, *t);
        for (i, v) in n.iter().enumerate() {
            rows[k + 1][span - degree + i] = *v;
        }
        rhs[k + 1] = *p;
    }
    // No bend at the end, the start's mirrored.
    let last = knots.len() - 1;
    let (e4, e5) = (1.0 - knots[last - 4], 1.0 - knots[last - 5]);
    rows[count - 1][count - 1] = 1.0 / e4;
    rows[count - 1][count - 2] = -(1.0 / e4 + 1.0 / e5);
    rows[count - 1][count - 3] = 1.0 / e5;
    let control = solve(rows, rhs)?;
    Some((knots, control))
}

impl SplineCommand {
    /// The spline of the points given.
    fn spline(&self) -> Result<Spline, String> {
        if self.control {
            let degree = (self.points.len() - 1).min(3);
            return Ok(Spline {
                degree: degree as u32,
                knots: clamped_uniform_knots(self.points.len(), degree),
                control: self.points.clone(),
                weights: Vec::new(),
                fit: Vec::new(),
                closed: false,
                periodic: false,
                ..Default::default()
            });
        }
        let (knots, control) = fit_spline(&self.points).ok_or_else(|| {
            "No spline runs through these points: give another point.".to_string()
        })?;
        Ok(Spline {
            degree: 3,
            knots,
            control,
            weights: Vec::new(),
            fit: self.points.clone(),
            closed: false,
            periodic: false,
            ..Default::default()
        })
    }
}

impl Command for SplineCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.choosing {
            return Request::new(Ask::Choice, "Spline creation method")
                .option("fit", "Fit")
                .option("cv", "CV")
                .default(Value::Option(
                    if self.control { "cv" } else { "fit" }.to_string(),
                ));
        }
        match (self.points.last(), self.control) {
            (None, false) => Request::new(Ask::Point, "First point").option("method", "Method"),
            (None, true) => {
                Request::new(Ask::Point, "First control point").option("method", "Method")
            }
            (Some(last), false) => Request::new(Ask::Point, "Next point").base(Some(*last)),
            (Some(last), true) => Request::new(Ask::Point, "Next control point").base(Some(*last)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.choosing {
            let Value::Option(id) = value else {
                return Err("Choose Fit or CV.".to_string());
            };
            self.control = id == "cv";
            self.choosing = false;
            return Ok(Step::Next);
        }
        match value {
            Value::Option(id) if id == "method" && self.points.is_empty() => {
                self.choosing = true;
                Ok(Step::Next)
            }
            Value::Point(p) => {
                if self.points.last().is_some_and(|q| same_point(*q, p)) {
                    return Err("Give a point other than the last one.".to_string());
                }
                self.points.push(p);
                if self.points.len() >= 2 {
                    let spline = self.spline()?;
                    put_entity(cx, &mut self.entity, EntityKind::Spline(spline))?;
                }
                Ok(Step::Next)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use mitcad_geom2d::geometry::Nurbs;

    use super::super::draw::testing::{Typist, near, near_p, prompt};
    use super::*;

    fn spline_of(t: &Typist) -> Spline {
        match t.last() {
            EntityKind::Spline(s) => s,
            other => panic!("not a spline: {other:?}"),
        }
    }

    fn nurbs(s: &Spline) -> Nurbs {
        Nurbs {
            degree: s.degree as usize,
            control: s.control.clone(),
            weights: Vec::new(),
            knots: s.knots.clone(),
        }
    }

    #[test]
    fn a_fit_spline_runs_through_its_points() {
        let fit = [
            [0.0, 0.0],
            [10.0, 5.0],
            [20.0, -5.0],
            [30.0, 0.0],
            [35.0, 10.0],
        ];
        let (knots, control) = fit_spline(&fit).unwrap();
        assert_eq!(control.len(), fit.len() + 2);
        assert_eq!(knots.len(), control.len() + 4);
        let curve = Nurbs {
            degree: 3,
            control,
            weights: Vec::new(),
            knots: knots.clone(),
        };
        // At 0, at each inner knot and at 1: the points.
        let mut params = vec![0.0];
        params.extend_from_slice(&knots[4..4 + fit.len() - 2]);
        params.push(1.0);
        for (t, p) in params.iter().zip(fit) {
            let at = curve.point(*t);
            assert!(
                (at[0] - p[0]).abs() < 1e-9 && (at[1] - p[1]).abs() < 1e-9,
                "{t}: {at:?}"
            );
        }
        // Two points: a straight line.
        let (_, control) = fit_spline(&[[0.0, 0.0], [3.0, 0.0]]).unwrap();
        assert!(control.iter().all(|c| c[1] == 0.0), "{control:?}");
        assert!(near_p(control[1], [1.0, 0.0]) && near_p(control[2], [2.0, 0.0]));
    }

    #[test]
    fn spline_by_fit_points_and_control_points() {
        let mut t = Typist::new();
        let r = t.typed("spl");
        assert_eq!(r.command.as_deref(), Some("spline"));
        assert_eq!(prompt(&r), "First point");
        t.typed_all(&["0,0", "10,10"]);
        assert_eq!(t.kinds().len(), 1, "a spline from the second point");
        t.typed("20,0");
        let r = t.enter();
        assert!(r.ended.is_some() && r.before.is_some());
        let s = spline_of(&t);
        assert_eq!(s.fit, [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]]);
        assert_eq!(s.degree, 3);
        let end = nurbs(&s).point(1.0);
        assert!(near(end[0], 20.0) && near(end[1], 0.0), "{end:?}");
        assert_eq!(t.kinds().len(), 1);

        // CV: the points are the control points.
        let r = t.typed_all(&["spline", "m"]);
        assert_eq!(prompt(&r), "Spline creation method");
        let r = t.typed("cv");
        assert_eq!(prompt(&r), "First control point");
        t.typed_all(&["0,0", "10,10", "20,10", "30,0", "40,0"]);
        t.enter();
        let s = spline_of(&t);
        assert_eq!(s.control.len(), 5);
        assert!(s.fit.is_empty());
        assert_eq!(s.knots.len(), 5 + 3 + 1);
        // A point twice in a row is refused.
        t.typed_all(&["spline", "0,0", "5,5"]);
        let r = t.typed("5,5");
        assert!(r.message.is_some());
    }
}
