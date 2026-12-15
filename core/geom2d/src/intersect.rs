// SPDX-License-Identifier: MIT
//! Intersections of solved sketch curves: closed forms for lines, circles
//! and arcs, and for every other pair candidates from sampled polylines
//! refined by damped Gauss-Newton on `A(t) - B(s)`, which also finds
//! touching (tangent) curves. Points where a curve ends on another curve
//! (shared points, T-junctions) are found from the end points.

use std::f64::consts::TAU;

use super::geometry::{Curve2, P2, angle_after, cross, dist, dot, lerp, norm, sub};

/// A point common to two curves, with its parameter on each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub ta: f64,
    pub tb: f64,
    pub point: P2,
}

/// The intersections of two curves, within `tol` (millimetres), including
/// where an end of one lies on the other.
pub fn intersections(a: &Curve2, b: &Curve2, tol: f64) -> Vec<Hit> {
    intersections_with_contact(a, b, tol, tol)
}

/// [`intersections`], with an end of one curve taken to lie on the other
/// within `contact` (millimetres) instead of `tol`: the profile regions
/// let a curve's end meet another curve within the imported designs'
/// resolution while their other tolerances stay finer (mitcad#2557,
/// mitcad#2567).
pub fn intersections_with_contact(a: &Curve2, b: &Curve2, tol: f64, contact: f64) -> Vec<Hit> {
    let mut hits = match (a, b) {
        (Curve2::Line { .. }, Curve2::Line { .. }) => line_line(a, b, tol),
        (Curve2::Line { .. }, Curve2::Circle { .. } | Curve2::Arc { .. }) => line_round(a, b, tol),
        (Curve2::Circle { .. } | Curve2::Arc { .. }, Curve2::Line { .. }) => {
            line_round(b, a, tol).into_iter().map(swap).collect()
        }
        (
            Curve2::Circle { .. } | Curve2::Arc { .. },
            Curve2::Circle { .. } | Curve2::Arc { .. },
        ) => round_round(a, b, tol),
        _ => numeric(a, b, tol),
    };
    hits.extend(end_contacts(a, b, contact));
    hits.extend(end_contacts(b, a, contact).into_iter().map(swap));
    collapse_overlaps(a, b, dedupe(hits, tol), tol)
}

fn swap(h: Hit) -> Hit {
    Hit {
        ta: h.tb,
        tb: h.ta,
        point: h.point,
    }
}

/// Ends of `a` that lie on `b`.
fn end_contacts(a: &Curve2, b: &Curve2, tol: f64) -> Vec<Hit> {
    let Some((start, end)) = a.ends() else {
        return Vec::new();
    };
    let (lo, hi) = a.domain();
    let mut hits = Vec::new();
    for (ta, p) in [(lo, start), (hi, end)] {
        let (tb, d) = b.closest(p);
        if d <= tol {
            hits.push(Hit { ta, tb, point: p });
        }
    }
    hits
}

/// Hits closer than a few tolerances are one; an end point wins over a
/// computed point.
fn dedupe(hits: Vec<Hit>, tol: f64) -> Vec<Hit> {
    let mut kept: Vec<Hit> = Vec::new();
    for hit in hits {
        if !kept.iter().any(|k| dist(k.point, hit.point) <= 10.0 * tol) {
            kept.push(hit);
        }
    }
    kept
}

/// The parameter of `angle` on a round curve, if it lies on it (within
/// `eps` radians of an arc's range).
fn round_param(curve: &Curve2, angle: f64, eps: f64) -> Option<f64> {
    match curve {
        Curve2::Circle { .. } => Some(angle.rem_euclid(TAU)),
        Curve2::Arc { start, end, .. } => {
            let t = angle_after(start - eps, angle);
            (t <= end + eps).then(|| t.clamp(*start, *end))
        }
        _ => None,
    }
}

fn round_of(curve: &Curve2) -> (P2, f64) {
    match curve {
        Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
            (*center, *radius)
        }
        _ => unreachable!("a circle or an arc"),
    }
}

fn line_of(curve: &Curve2) -> (P2, P2) {
    match curve {
        Curve2::Line { a, b } => (*a, *b),
        _ => unreachable!("a line"),
    }
}

fn line_param(a: P2, b: P2, t: f64, tol: f64) -> Option<f64> {
    let eps = tol / dist(a, b).max(1e-300);
    (-eps..=1.0 + eps).contains(&t).then(|| t.clamp(0.0, 1.0))
}

fn line_line(a: &Curve2, b: &Curve2, tol: f64) -> Vec<Hit> {
    let (p, p2) = line_of(a);
    let (q, q2) = line_of(b);
    let r = sub(p2, p);
    let s = sub(q2, q);
    let denom = cross(r, s);
    // Parallel lines meet only at ends (found from the end points).
    if denom.abs() <= 1e-14 * norm(r) * norm(s) {
        return Vec::new();
    }
    let qp = sub(q, p);
    let t = cross(qp, s) / denom;
    let u = cross(qp, r) / denom;
    match (line_param(p, p2, t, tol), line_param(q, q2, u, tol)) {
        (Some(t), Some(u)) => vec![Hit {
            ta: t,
            tb: u,
            point: lerp(p, p2, t),
        }],
        _ => Vec::new(),
    }
}

fn line_round(line: &Curve2, round: &Curve2, tol: f64) -> Vec<Hit> {
    let (a, b) = line_of(line);
    let (c, r) = round_of(round);
    let d = sub(b, a);
    let len = norm(d);
    if len == 0.0 {
        return Vec::new();
    }
    let u = [d[0] / len, d[1] / len];
    // Foot of the perpendicular from the centre, and its distance.
    let along = dot(sub(c, a), u);
    let foot = [a[0] + u[0] * along, a[1] + u[1] * along];
    let h = dist(c, foot);
    let mut points = Vec::new();
    if (h - r).abs() <= tol {
        points.push(foot);
    } else if h < r {
        let half = (r * r - h * h).sqrt();
        points.push([foot[0] - u[0] * half, foot[1] - u[1] * half]);
        points.push([foot[0] + u[0] * half, foot[1] + u[1] * half]);
    }
    let eps = tol / r.max(tol);
    points
        .into_iter()
        .filter_map(|p| {
            let t = line_param(a, b, dot(sub(p, a), u) / len, tol)?;
            let v = sub(p, c);
            let s = round_param(round, v[1].atan2(v[0]), eps)?;
            Some(Hit {
                ta: t,
                tb: s,
                point: p,
            })
        })
        .collect()
}

fn round_round(a: &Curve2, b: &Curve2, tol: f64) -> Vec<Hit> {
    let (c1, r1) = round_of(a);
    let (c2, r2) = round_of(b);
    let d = dist(c1, c2);
    if d <= tol {
        // Concentric: equal circles overlap (ends handle arcs), others miss.
        return Vec::new();
    }
    let mut points = Vec::new();
    let u = [(c2[0] - c1[0]) / d, (c2[1] - c1[1]) / d];
    if (d - (r1 + r2)).abs() <= tol || (d - (r1 - r2).abs()).abs() <= tol {
        // Touching: the point on the line of centres.
        let along = if (d - (r1 + r2)).abs() <= tol || r1 >= r2 {
            r1
        } else {
            -r1
        };
        points.push([c1[0] + u[0] * along, c1[1] + u[1] * along]);
    } else if d < r1 + r2 && d > (r1 - r2).abs() {
        let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
        let half = (r1 * r1 - along * along).max(0.0).sqrt();
        let m = [c1[0] + u[0] * along, c1[1] + u[1] * along];
        points.push([m[0] - u[1] * half, m[1] + u[0] * half]);
        points.push([m[0] + u[1] * half, m[1] - u[0] * half]);
    }
    points
        .into_iter()
        .filter_map(|p| {
            let va = sub(p, c1);
            let vb = sub(p, c2);
            let ta = round_param(a, va[1].atan2(va[0]), tol / r1.max(tol))?;
            let tb = round_param(b, vb[1].atan2(vb[0]), tol / r2.max(tol))?;
            Some(Hit { ta, tb, point: p })
        })
        .collect()
}

/// Closest points of the segments `a0 a1` and `b0 b1`: parameters along
/// each (0 to 1) and the distance.
fn segment_closest(a0: P2, a1: P2, b0: P2, b1: P2) -> (f64, f64, f64) {
    let d1 = sub(a1, a0);
    let d2 = sub(b1, b0);
    let r = sub(a0, b0);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    let (mut s, mut t);
    if a <= 1e-300 && e <= 1e-300 {
        return (0.0, 0.0, dist(a0, b0));
    }
    if a <= 1e-300 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = dot(d1, r);
        if e <= 1e-300 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = dot(d1, d2);
            let denom = a * e - b * b;
            s = if denom > 1e-300 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
        }
    }
    (s, t, dist(lerp(a0, a1, s), lerp(b0, b1, t)))
}

/// A sampled curve: parameters, points and how far each piece may stray
/// from its chord.
struct Polyline {
    params: Vec<f64>,
    points: Vec<P2>,
    bulge: Vec<f64>,
}

fn polyline(curve: &Curve2) -> Polyline {
    let (lo, hi) = curve.domain();
    let params = curve.sample_params(lo, hi);
    let points: Vec<P2> = params.iter().map(|t| curve.point(*t)).collect();
    let bulge = params
        .windows(2)
        .zip(points.windows(2))
        .map(|(t, p)| {
            let mid = curve.point((t[0] + t[1]) / 2.0);
            2.0 * dist(mid, lerp(p[0], p[1], 0.5))
        })
        .collect();
    Polyline {
        params,
        points,
        bulge,
    }
}

/// Refines a candidate `(t, s)` toward `A(t) = B(s)` by damped
/// Gauss-Newton, keeping the parameters in range. Returns the parameters
/// and the remaining distance.
fn refine(a: &Curve2, b: &Curve2, t: f64, s: f64) -> (f64, f64, f64) {
    let (alo, ahi) = a.domain();
    let (blo, bhi) = b.domain();
    let keep = |c: &Curve2, x: f64, lo: f64, hi: f64| {
        if c.is_periodic() {
            x.rem_euclid(TAU)
        } else {
            x.clamp(lo, hi)
        }
    };
    let (mut t, mut s) = (t, s);
    let residual = |t: f64, s: f64| sub(a.point(t), b.point(s));
    let mut f = residual(t, s);
    let mut mu = 1e-3;
    for _ in 0..100 {
        let fa = a.eval(t)[1];
        let fb = b.eval(s)[1];
        // J = [A'(t), -B'(s)]; solve (J^T J + mu diag) step = -J^T f.
        let j11 = dot(fa, fa);
        let j22 = dot(fb, fb);
        let j12 = -dot(fa, fb);
        let g1 = dot(fa, f);
        let g2 = -dot(fb, f);
        let (m11, m22) = (j11 * (1.0 + mu), j22 * (1.0 + mu));
        let det = m11 * m22 - j12 * j12;
        if det.abs() < 1e-300 {
            break;
        }
        let dt = -(m22 * g1 - j12 * g2) / det;
        let ds = -(m11 * g2 - j12 * g1) / det;
        let (nt, ns) = (keep(a, t + dt, alo, ahi), keep(b, s + ds, blo, bhi));
        let nf = residual(nt, ns);
        if norm(nf) < norm(f) {
            let small = (nt - t).abs() <= 1e-15 * (1.0 + t.abs())
                && (ns - s).abs() <= 1e-15 * (1.0 + s.abs());
            t = nt;
            s = ns;
            f = nf;
            mu = (mu * 0.3).max(1e-12);
            if small || norm(f) == 0.0 {
                break;
            }
        } else {
            mu *= 10.0;
            if mu > 1e12 {
                break;
            }
        }
    }
    (t, s, norm(f))
}

fn numeric(a: &Curve2, b: &Curve2, tol: f64) -> Vec<Hit> {
    let pa = polyline(a);
    let pb = polyline(b);
    let mut hits = Vec::new();
    for i in 0..pa.points.len() - 1 {
        let (a0, a1) = (pa.points[i], pa.points[i + 1]);
        for j in 0..pb.points.len() - 1 {
            let (b0, b1) = (pb.points[j], pb.points[j + 1]);
            let reach = pa.bulge[i] + pb.bulge[j] + 10.0 * tol;
            if a0[0].min(a1[0]) > b0[0].max(b1[0]) + reach
                || b0[0].min(b1[0]) > a0[0].max(a1[0]) + reach
                || a0[1].min(a1[1]) > b0[1].max(b1[1]) + reach
                || b0[1].min(b1[1]) > a0[1].max(a1[1]) + reach
            {
                continue;
            }
            let (u, v, d) = segment_closest(a0, a1, b0, b1);
            if d > reach {
                continue;
            }
            let t0 = pa.params[i] + (pa.params[i + 1] - pa.params[i]) * u;
            let s0 = pb.params[j] + (pb.params[j + 1] - pb.params[j]) * v;
            let (t, s, d) = refine(a, b, t0, s0);
            // Where the curves run nearly parallel the refinement stops
            // anywhere along the stretch within the tolerance (mitcad#3744):
            // that stretch is one contact, or two crossings close together.
            if let Some(found) = near_contact(a, b, (t, s, d), tol) {
                hits.extend(found);
            } else if d <= tol {
                hits.push(Hit {
                    ta: t,
                    tb: s,
                    point: a.point(t),
                });
            }
        }
    }
    hits
}

/// The sine of the angle below which two curves meeting are looked at as
/// touching or crossing shallowly ([`near_contact`]): about 11 degrees.
/// Two crossings that lie on one pair of sampled pieces (5 degrees of a
/// circle's or an ellipse's parameter each) meet at less than that, also
/// at the sharp end of a slender ellipse.
const PARALLEL: f64 = 0.2;

/// Two curves near `(t, s)` (`d` apart there) that run nearly parallel
/// (mitcad#3744). At a contact (a circle tangent to an ellipse) the
/// distance between them grows only with the square of the way along, so
/// the refinement of [`refine`] stops anywhere along a stretch within the
/// tolerance: the hits there are points apart by more than the vertices'
/// merge distance, and at each the curves' directions differ by far more
/// than the profile arrangement takes as touching, which then sorts the
/// pieces leaving the vertex on one side the wrong way round and loses the
/// regions on either side of the contact. Two crossings close together
/// (a circle that pokes a little out of the ellipse) can both lie on one
/// pair of sampled pieces, and the refinement finds only one of them.
///
/// The point where the curves' tangents are parallel (and their distance
/// square to them) is found by Newton's method. Within the tolerance of
/// each other there, they touch: one hit at that point, the curves'
/// directions there the same. Farther apart, they cross on either side of
/// it (or miss each other): the crossings on both sides are refined, each
/// kept when it is one. None when the curves are not nearly parallel,
/// when they run along each other (the same curvature, or not apart on
/// both sides of the point), or the point is not found: the hit, if any,
/// stays as refined.
fn near_contact(a: &Curve2, b: &Curve2, (t, s, d): (f64, f64, f64), tol: f64) -> Option<Vec<Hit>> {
    let [_, da, _] = a.eval(t);
    let [_, db, _] = b.eval(s);
    let (la, lb) = (norm(da), norm(db));
    if la == 0.0 || lb == 0.0 || cross(da, db).abs() > PARALLEL * la * lb {
        return None;
    }
    let (tc, sc) = parallel_point(a, b, t, s)?;
    let [pa, da, dda] = a.eval(tc);
    let [pb, db, ddb] = b.eval(sc);
    let (la, lb) = (norm(da), norm(db));
    if la == 0.0 || lb == 0.0 {
        return None;
    }
    // The same way along both (`sign` -1 where `b` runs back), and how
    // much more `a` turns than `b` that way.
    let sign = if dot(da, db) >= 0.0 { 1.0 } else { -1.0 };
    let bend = cross(da, dda) / (la * la * la) - sign * cross(db, ddb) / (lb * lb * lb);
    let gap = dist(pa, pb);
    // How far apart the curves are `u` along from the point (both ways),
    // each point of `a` from `b` near where `b` should be.
    let apart = |u: f64| {
        let ta = tc + u / la;
        let sb = sc + sign * u / lb;
        in_domain(a, ta).map(|ta| b.closest_near(a.point(ta), sb).1)
    };
    let size = curve_size(a).max(curve_size(b));
    if bend.is_nan() || bend.abs() * size * 1e3 <= 1.0 {
        // As much curvature as the other: the curves run along each other.
        return None;
    }
    if gap <= tol {
        // A contact: apart on both sides (the distance of the quadratic
        // is four tolerances where looked), and the refined point on the
        // stretch within the tolerance of it.
        let w = (8.0 * tol / bend.abs()).sqrt();
        if [w, -w]
            .iter()
            .any(|&u| apart(u).is_some_and(|x| x <= 2.0 * tol))
        {
            return None;
        }
        let half = |c: &Curve2, x0: f64, x1: f64| {
            let step = x1 - x0;
            let step = if c.is_periodic() {
                (step + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI
            } else {
                step
            };
            x0 + step / 2.0
        };
        let (tm, sm) = (half(a, t, tc), half(b, s, sc));
        if b.closest_near(a.point(tm), sm).1 > d.max(gap) + tol {
            return None;
        }
        return Some(vec![Hit {
            ta: tc,
            tb: sc,
            point: lerp(pa, pb, 0.5),
        }]);
    }
    // Apart there by more than the tolerance: the crossings, if any, lie
    // where the quadratic closes that gap, one on each side.
    let u = (2.0 * gap / bend.abs()).sqrt();
    let mut hits = Vec::new();
    for u in [u, -u] {
        let (t1, s1, d1) = refine(a, b, tc + u / la, sc + sign * u / lb);
        if d1 <= tol {
            hits.push(Hit {
                ta: t1,
                tb: s1,
                point: a.point(t1),
            });
        }
    }
    if d <= tol {
        hits.push(Hit {
            ta: t,
            tb: s,
            point: a.point(t),
        });
    }
    Some(hits)
}

/// A curve's size: the diagonal of its bounds.
fn curve_size(c: &Curve2) -> f64 {
    let (lo, hi) = c.bounds();
    dist(lo, hi)
}

/// `t` on the curve: wrapped on a periodic one; on another kept within its
/// domain (a rounding's way past an end taken back to it), None beyond.
fn in_domain(c: &Curve2, t: f64) -> Option<f64> {
    if c.is_periodic() {
        return Some(t.rem_euclid(TAU));
    }
    let (lo, hi) = c.domain();
    let eps = 1e-9 * (hi - lo).abs().max(1.0);
    (t >= lo - eps && t <= hi + eps).then(|| t.clamp(lo, hi))
}

/// The parameters near `(t, s)` where the tangents of `a` and `b` are
/// parallel and the line between their points square to them: Newton's
/// method on `A'(t) x B'(s) = 0`, `(A(t) - B(s)) . B'(s) = 0`, whose
/// Jacobian is regular where the curves bend differently (unlike that of
/// `A(t) - B(s)` at a contact). None when it leaves a curve or does not
/// settle.
fn parallel_point(a: &Curve2, b: &Curve2, t: f64, s: f64) -> Option<(f64, f64)> {
    let (mut t, mut s) = (t, s);
    for _ in 0..60 {
        let [pa, da, dda] = a.eval(t);
        let [pb, db, ddb] = b.eval(s);
        let r = sub(pa, pb);
        let g1 = cross(da, db);
        let g2 = dot(r, db);
        let j11 = cross(dda, db);
        let j12 = cross(da, ddb);
        let j21 = dot(da, db);
        let j22 = dot(r, ddb) - dot(db, db);
        let det = j11 * j22 - j12 * j21;
        if !det.is_finite() || det == 0.0 {
            return None;
        }
        let dt = -(j22 * g1 - j12 * g2) / det;
        let ds = -(j11 * g2 - j21 * g1) / det;
        if !dt.is_finite() || !ds.is_finite() {
            return None;
        }
        let (nt, ns) = (in_domain(a, t + dt)?, in_domain(b, s + ds)?);
        let settled = dt.abs() <= 1e-13 * (1.0 + t.abs()) && ds.abs() <= 1e-13 * (1.0 + s.abs());
        t = nt;
        s = ns;
        if settled {
            return Some((t, s));
        }
    }
    None
}

/// Curves that lie on each other over a stretch (a curve drawn twice, two
/// projections of one edge) are hit once per sampled piece along it. The
/// hits of such a run are cut down to its first and last: the stretch is
/// then bounded by two vertices, and the pieces of the two curves between
/// them are the same edge (the arrangement keeps one of them).
///
/// Curves that only touch (a spline leaving a line tangentially at their
/// shared end) stay within the tolerance of each other for a short way
/// too, and are hit along it, but they do not lie on each other there: a
/// run whose separation is the one their difference in curvature makes
/// ([`tangent_contact`]) is the one point where they touch (mitcad#3888).
fn collapse_overlaps(a: &Curve2, b: &Curve2, mut hits: Vec<Hit>, tol: f64) -> Vec<Hit> {
    // Two hits are a run only where the curves run the same way (two
    // crossings are not followed along, which costs a search of `b`).
    let tangent = |h: &Hit| match (curvature(a, h.ta), curvature(b, h.tb)) {
        (Some((_, ua)), Some((_, ub))) => cross(ua, ub).abs() <= 1e-3,
        _ => false,
    };
    if hits.len() < 2 || (hits.len() == 2 && !hits.iter().any(tangent)) {
        return hits;
    }
    hits.sort_by(|x, y| x.ta.total_cmp(&y.ta));
    // Whether `a` between two hits runs along `b`. Along a stretch the
    // point of `b` is near the same share of the way between the hits'
    // parameters on it: a local search from there answers most of these
    // (a run of two overlapping splines has a hit per sampled piece, and
    // searching the whole of `b` for each took seconds, mitcad#878); the
    // whole curve is searched only when it finds nothing within reach.
    let reach = 10.0 * tol;
    let along = |p: &Hit, q: &Hit| {
        [0.25, 0.5, 0.75].iter().all(|f| {
            let t = p.ta + (q.ta - p.ta) * f;
            let point = a.point(t);
            b.closest_near(point, p.tb + (q.tb - p.tb) * f).1 <= reach
                || b.closest(point).1 <= reach
        })
    };
    let mut kept = Vec::with_capacity(hits.len());
    let mut run: Vec<Hit> = Vec::new();
    for hit in hits {
        if run.last().is_some_and(|last| !along(last, &hit)) {
            flush(a, b, &mut run, &mut kept, tol);
        }
        run.push(hit);
    }
    flush(a, b, &mut run, &mut kept, tol);
    kept
}

/// A run of three or more hits keeps its ends, a tangent contact the
/// point where the curves touch.
fn flush(a: &Curve2, b: &Curve2, run: &mut Vec<Hit>, kept: &mut Vec<Hit>, tol: f64) {
    if let Some(contact) = (run.len() >= 2)
        .then(|| tangent_contact(a, b, run, tol))
        .flatten()
    {
        kept.extend(contact);
    } else if run.len() >= 3 {
        kept.push(run[0]);
        kept.push(run[run.len() - 1]);
    } else {
        kept.extend(run.iter().copied());
    }
    run.clear();
}

/// The least difference in curvature, times the curves' size, of curves
/// that touch rather than lie on each other: their directions part by a
/// thousandth of a radian over their size (the same curve drawn twice
/// differs only by rounding).
const CURVATURE_GAP: f64 = 1e-3;

/// The signed curvature of `curve` at `t` and its unit tangent, or None
/// where its derivative vanishes.
fn curvature(curve: &Curve2, t: f64) -> Option<(f64, P2)> {
    let [_, d1, d2] = curve.eval(t);
    let speed = norm(d1);
    if speed <= 1e-300 {
        return None;
    }
    Some((
        cross(d1, d2) / (speed * speed * speed),
        [d1[0] / speed, d1[1] / speed],
    ))
}

/// The hits a run along which `a` and `b` stay within the tolerance keeps
/// when the curves only touch there: the point where they touch (and any
/// end of either curve in the run), or None when they lie on each other.
///
/// Curves that touch tangentially part as their curvatures differ: at a
/// distance `s` from the touch they are `|k_a - k_b| s^2 / 2` apart. The
/// touch is the run's hit at an end of either curve (where a spline
/// leaves a line it starts on), else the run's closest one. The run is a
/// touch when the curvatures there differ ([`CURVATURE_GAP`]) and the
/// curves' separation at the run's far hits and half way to them is
/// what that difference makes (within a factor of four): curves that lie
/// on each other have the same curvature and no separation to speak of,
/// so their runs keep both ends as before.
fn tangent_contact(a: &Curve2, b: &Curve2, run: &[Hit], tol: f64) -> Option<Vec<Hit>> {
    let is_end = |curve: &Curve2, t: f64| {
        if curve.is_closed() {
            return false;
        }
        let (lo, hi) = curve.domain();
        let eps = 1e-12 * (hi - lo).abs().max(1.0);
        (t - lo).abs() <= eps || (t - hi).abs() <= eps
    };
    let at_end = |h: &Hit| is_end(a, h.ta) || is_end(b, h.tb);
    let reach = 10.0 * tol;
    let separation = |t: f64, hint: f64| {
        let point = a.point(t);
        let near = b.closest_near(point, hint).1;
        if near <= reach {
            near
        } else {
            near.min(b.closest(point).1)
        }
    };
    let gap = |h: &Hit| dist(h.point, b.point(h.tb));
    let ends: Vec<usize> = (0..run.len()).filter(|&i| at_end(&run[i])).collect();
    let candidates: Vec<usize> = if ends.is_empty() {
        (0..run.len()).collect()
    } else {
        ends.clone()
    };
    let touch = candidates
        .into_iter()
        .min_by(|&i, &j| gap(&run[i]).total_cmp(&gap(&run[j])))?;
    let hit = run[touch];
    let (ka, ua) = curvature(a, hit.ta)?;
    let (kb, ub) = curvature(b, hit.tb)?;
    // Curvature of `b` taken along the direction `a` runs.
    let kb = if dot(ua, ub) < 0.0 { -kb } else { kb };
    let diff = (ka - kb).abs();
    let size = |c: &Curve2| {
        let (lo, hi) = c.bounds();
        dist(lo, hi)
    };
    let scale = size(a).max(size(b));
    if !diff.is_finite() || diff * scale < CURVATURE_GAP {
        return None;
    }
    // Separations below this are rounding, whatever the curvature says.
    let floor = 1e-3 * tol;
    for far in [run[0], run[run.len() - 1]] {
        if dist(far.point, hit.point) <= reach {
            continue;
        }
        for f in [0.5, 1.0] {
            let t = hit.ta + (far.ta - hit.ta) * f;
            let s = dist(a.point(t), hit.point);
            let expected = 0.5 * diff * s * s;
            let found = separation(t, hit.tb + (far.tb - hit.tb) * f);
            if found > 4.0 * expected + floor || found < 0.25 * expected - floor {
                return None;
            }
        }
    }
    let mut kept = vec![hit];
    for i in ends {
        if dist(run[i].point, hit.point) > reach {
            kept.push(run[i]);
        }
    }
    kept.sort_by(|x, y| x.ta.total_cmp(&y.ta));
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Nurbs, clamped_uniform_knots};

    const TOL: f64 = 1e-9;

    fn line(a: P2, b: P2) -> Curve2 {
        Curve2::Line { a, b }
    }

    fn circle(center: P2, radius: f64) -> Curve2 {
        Curve2::Circle {
            center,
            radius,
            start: 0.0,
        }
    }

    #[test]
    fn lines_and_circles() {
        let h = intersections(
            &line([0.0, 0.0], [10.0, 0.0]),
            &line([5.0, -5.0], [5.0, 5.0]),
            TOL,
        );
        assert_eq!(h.len(), 1);
        assert!((h[0].ta - 0.5).abs() < 1e-12 && (h[0].tb - 0.5).abs() < 1e-12);
        // A line through a circle, and one touching it.
        let c = circle([0.0, 0.0], 5.0);
        let h = intersections(&line([-10.0, 3.0], [10.0, 3.0]), &c, TOL);
        assert_eq!(h.len(), 2);
        for hit in &h {
            assert!((hit.point[0].abs() - 4.0).abs() < 1e-12);
        }
        let h = intersections(&line([-10.0, 5.0], [10.0, 5.0]), &c, TOL);
        assert_eq!(h.len(), 1);
        assert!(dist(h[0].point, [0.0, 5.0]) < 1e-12);
        // Touching circles, outside and inside.
        let h = intersections(&c, &circle([8.0, 0.0], 3.0), TOL);
        assert_eq!(h.len(), 1);
        assert!(dist(h[0].point, [5.0, 0.0]) < 1e-12);
        let h = intersections(&c, &circle([2.0, 0.0], 3.0), TOL);
        assert_eq!(h.len(), 1);
        assert!(dist(h[0].point, [5.0, 0.0]) < 1e-12);
        // A T-junction and lines that share an end.
        let h = intersections(
            &line([5.0, 0.0], [5.0, 4.0]),
            &line([0.0, 0.0], [10.0, 0.0]),
            TOL,
        );
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].ta, h[0].tb), (0.0, 0.5));
        let h = intersections(
            &line([0.0, 0.0], [10.0, 0.0]),
            &line([10.0, 0.0], [20.0, 0.0]),
            TOL,
        );
        assert_eq!(h.len(), 1);
        // An arc that misses the line.
        let arc = Curve2::Arc {
            center: [0.0, 0.0],
            radius: 5.0,
            start: 0.0,
            end: 1.0,
        };
        assert!(intersections(&line([-10.0, -3.0], [10.0, -3.0]), &arc, TOL).is_empty());
    }

    #[test]
    fn ellipses_and_splines_numerically() {
        let ellipse = Curve2::Ellipse {
            center: [0.0, 0.0],
            major: 6.0,
            minor: 3.0,
            rotation: 0.0,
        };
        let h = intersections(&line([-10.0, 0.0], [10.0, 0.0]), &ellipse, TOL);
        assert_eq!(h.len(), 2, "{h:?}");
        // Tangent to the ellipse at its top.
        let h = intersections(&line([-10.0, 3.0], [10.0, 3.0]), &ellipse, TOL);
        assert_eq!(h.len(), 1, "{h:?}");
        assert!(dist(h[0].point, [0.0, 3.0]) < 1e-6);
        // A wavy spline crossing a line several times.
        let spline = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: (0..8)
                .map(|i| [i as f64 * 2.0, if i % 2 == 0 { -3.0 } else { 3.0 }])
                .collect(),
            weights: Vec::new(),
            knots: clamped_uniform_knots(8, 3),
        });
        let h = intersections(&spline, &line([-1.0, 0.0], [15.0, 0.0]), TOL);
        // The control polygon crosses 7 times; the curve at most as often.
        assert!((5..=7).contains(&h.len()), "{h:?}");
        for hit in h {
            assert!(hit.point[1].abs() < 1e-9);
            assert!(dist(spline.point(hit.ta), hit.point) < 1e-9);
        }
    }

    /// An ellipse tilted by 0.3 (radii 20 and 10) and a circle of radius 4
    /// inside it, its centre on the inward normal at the ellipse's
    /// parameter 2.2 (off its axes), `4 + off` from the ellipse there:
    /// touching it for `off` 0, apart by `off` above, poking out by `-off`
    /// below. With the ellipse's point there.
    fn ellipse_and_circle(off: f64) -> (Curve2, Curve2, P2) {
        let ellipse = Curve2::Ellipse {
            center: [5.0, -3.0],
            major: 20.0,
            minor: 10.0,
            rotation: 0.3,
        };
        let [p, d, _] = ellipse.eval(2.2);
        let n = [-d[1] / norm(d), d[0] / norm(d)];
        let r = 4.0 + off;
        (ellipse, circle([p[0] + r * n[0], p[1] + r * n[1]], 4.0), p)
    }

    #[test]
    fn a_circle_touching_an_ellipse_off_its_axes_meets_it_once_at_the_contact() {
        // The profile arrangement's tolerance. The refinement of the hits
        // had stopped anywhere along the stretch within it, where the
        // curves' directions differ (mitcad#3744); a crossing or a gap
        // below the tolerance is a contact too.
        let tol = 1e-6;
        for off in [0.0, 1e-8, -1e-8, 5e-7, -5e-7] {
            let (ellipse, round, p) = ellipse_and_circle(off);
            for (a, b) in [(&ellipse, &round), (&round, &ellipse)] {
                let h = intersections(a, b, tol);
                assert_eq!(h.len(), 1, "{off}: {h:?}");
                assert!(dist(h[0].point, p) < 1e-6, "{off}: {h:?}");
                let (da, db) = (a.eval(h[0].ta)[1], b.eval(h[0].tb)[1]);
                assert!(
                    cross(da, db).abs() <= 1e-10 * norm(da) * norm(db),
                    "{off}: the directions differ at {h:?}"
                );
            }
        }
    }

    #[test]
    fn a_circle_poking_out_of_an_ellipse_crosses_it_twice_and_one_apart_misses_it() {
        let tol = 1e-6;
        // Out by 0.05: two crossings 1.4 mm apart, on one pair of sampled
        // pieces of the ellipse.
        let (ellipse, round, p) = ellipse_and_circle(-0.05);
        for (a, b) in [(&ellipse, &round), (&round, &ellipse)] {
            let h = intersections(a, b, tol);
            assert_eq!(h.len(), 2, "{h:?}");
            for hit in &h {
                assert!(dist(a.point(hit.ta), hit.point) < 1e-9, "{hit:?}");
                assert!(dist(b.point(hit.tb), hit.point) < 1e-9, "{hit:?}");
                assert!(dist(hit.point, p) < 1.0, "{hit:?}");
            }
            assert!(dist(h[0].point, h[1].point) > 1.0, "{h:?}");
        }
        // In by 0.05: apart.
        let (ellipse, round, _) = ellipse_and_circle(0.05);
        assert!(intersections(&ellipse, &round, tol).is_empty());
        assert!(intersections(&round, &ellipse, tol).is_empty());
    }

    #[test]
    fn curves_that_lie_on_each_other_meet_at_the_ends_of_the_stretch() {
        // A spline and the same one drawn the other way round (and
        // parametrized otherwise): every sampled piece along them would hit.
        let control: Vec<P2> = (0..8)
            .map(|i| [i as f64 * 2.0, if i % 2 == 0 { -3.0 } else { 3.0 }])
            .collect();
        let forward = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: control.clone(),
            weights: Vec::new(),
            knots: clamped_uniform_knots(8, 3),
        });
        let mut reversed = control;
        reversed.reverse();
        let backward = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: reversed,
            weights: Vec::new(),
            knots: clamped_uniform_knots(8, 3),
        });
        let h = intersections(&forward, &backward, TOL);
        assert_eq!(h.len(), 2, "{h:?}");
        let ends = [forward.point(0.0), forward.ends().unwrap().1];
        for hit in &h {
            assert!(ends.iter().any(|e| dist(*e, hit.point) < 1e-9), "{hit:?}");
        }
    }

    #[test]
    fn long_splines_drawn_twice_meet_at_their_ends_without_searching_them_whole() {
        // An imported sketch held the projection of a thread's edge three
        // times, splines of 190 control points: their hits along each
        // other were checked by searching the other spline whole, three
        // times per hit, and the sketch took 6.8 s (mitcad#878). The run is
        // now followed locally; only the ends' contacts search whole.
        let control: Vec<P2> = (0..190)
            .map(|i| {
                let t = i as f64 * 0.2;
                [t, 3.0 * t.sin()]
            })
            .collect();
        let spline = |control: Vec<P2>| {
            Curve2::Nurbs(Nurbs {
                degree: 3,
                knots: clamped_uniform_knots(control.len(), 3),
                control,
                weights: Vec::new(),
            })
        };
        let a = spline(control.clone());
        let b = spline(control);
        crate::geometry::WHOLE_SEARCHES.with(|n| n.set(0));
        let h = intersections(&a, &b, TOL);
        let searches = crate::geometry::WHOLE_SEARCHES.with(|n| n.get());
        assert_eq!(h.len(), 2, "{h:?}");
        let (start, end) = a.ends().unwrap();
        for hit in &h {
            assert!(
                dist(start, hit.point) < 1e-9 || dist(end, hit.point) < 1e-9,
                "{hit:?}"
            );
        }
        // Four ends' contacts (each end of each on the other).
        assert!(searches <= 4, "{searches} whole searches");
    }
}
