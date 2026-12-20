// SPDX-License-Identifier: MIT
//! The guides that hold a point no object snap holds (mitcad#4738): ortho,
//! polar tracking from the base point, the tracking paths of the acquired
//! points, and the snap grid, all in the user coordinate system.

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_geom2d::geometry::{P2, add, cross, dist, dot, norm, scale, sub};

use super::{Guide, GuideLine, SnapAsk, Snapped};

/// A tracking path: a ray from a point (polar, ortho) or a whole line
/// through it (an acquired point's).
#[derive(Clone, Copy, Debug)]
struct Path {
    origin: P2,
    /// Unit direction.
    dir: P2,
    ray: bool,
    guide: Guide,
}

impl Path {
    /// The point of the path nearest `p`, with its parameter.
    fn foot(&self, p: P2) -> (P2, f64) {
        let t = dot(sub(p, self.origin), self.dir);
        let t = if self.ray { t.max(0.0) } else { t };
        (add(self.origin, scale(self.dir, t)), t)
    }

    /// Where two paths cross, on both.
    fn crossing(&self, other: &Path) -> Option<P2> {
        let denom = cross(self.dir, other.dir);
        if denom.abs() < 1e-9 {
            return None;
        }
        let w = sub(other.origin, self.origin);
        let t = cross(w, other.dir) / denom;
        let u = cross(w, self.dir) / denom;
        let tol = -1e-9 * (1.0 + norm(w));
        if (self.ray && t < tol) || (other.ray && u < tol) {
            return None;
        }
        Some(add(self.origin, scale(self.dir, t)))
    }
}

/// The unit direction at `angle` radians from the world's x axis.
fn direction(angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [c, s]
}

/// The angles of polar tracking: every multiple of the increment within a
/// turn, from the user coordinate system's x axis.
fn polar_angles(increment: f64, ucs_angle: f64) -> Vec<f64> {
    if !(increment.is_finite() && increment > 1e-6) {
        return Vec::new();
    }
    let count = ((TAU / increment) - 1e-9).ceil().clamp(1.0, 360.0) as usize;
    (0..count)
        .map(|k| ucs_angle + increment * k as f64)
        .collect()
}

/// A guide's answer: the point on paths, with the lines from their
/// origins.
fn on_paths(point: P2, paths: &[&Path]) -> Snapped {
    let mut s = Snapped::free(point);
    s.guide = Some(if paths.iter().any(|p| p.guide == Guide::Tracking) {
        Guide::Tracking
    } else {
        paths[0].guide
    });
    s.lines = paths
        .iter()
        .map(|p| GuideLine {
            from: p.origin,
            to: point,
        })
        .collect();
    if let [only] = paths {
        let d = sub(point, only.origin);
        s.distance = Some(norm(d));
        s.angle = Some(if norm(d) > 0.0 {
            d[1].atan2(d[0])
        } else {
            only.dir[1].atan2(only.dir[0])
        });
    }
    s
}

/// The grid's point nearest `p`.
fn grid_point(p: P2, ask: &SnapAsk<'_>) -> Option<P2> {
    let [gx, gy] = ask.settings.grid;
    if !(gx.is_finite() && gx > 0.0 && gy.is_finite() && gy > 0.0) {
        return None;
    }
    let ucs = ask.ucs;
    let (s, c) = ucs.angle.sin_cos();
    let d = sub(p, ucs.origin);
    let local = [d[0] * c + d[1] * s, -d[0] * s + d[1] * c];
    let snapped = [(local[0] / gx).round() * gx, (local[1] / gy).round() * gy];
    Some(ucs.point_to_world(snapped))
}

/// The guide that holds the pointer, if any.
pub(super) fn guide(ask: &SnapAsk<'_>, aperture: f64) -> Option<Snapped> {
    let cursor = ask.cursor;
    if !cursor.iter().all(|v| v.is_finite()) {
        return None;
    }
    let settings = ask.settings;
    let ucs = ask.ucs;
    let mut forced: Option<Path> = None;
    let mut paths: Vec<Path> = Vec::new();

    if let Some(base) = ask.base {
        if settings.ortho {
            // The axis through the base point nearer the pointer's
            // direction.
            let x = direction(ucs.angle);
            let y = direction(ucs.angle + FRAC_PI_2);
            let d = sub(cursor, base);
            let along = if dot(d, x).abs() >= dot(d, y).abs() {
                x
            } else {
                y
            };
            let dir = if dot(d, along) < 0.0 {
                scale(along, -1.0)
            } else {
                along
            };
            forced = Some(Path {
                origin: base,
                dir,
                ray: true,
                guide: Guide::Ortho,
            });
        } else if settings.polar {
            for angle in polar_angles(settings.polar_angle, ucs.angle) {
                paths.push(Path {
                    origin: base,
                    dir: direction(angle),
                    ray: true,
                    guide: Guide::Polar,
                });
            }
        }
    }
    // The acquired points' horizontal and vertical paths; a temporary
    // tracking point typed (`TT`) tracks also with tracking off.
    for a in ask.acquired.iter().filter(|a| a.tracks()) {
        if !settings.tracking && a.snap.is_some() {
            continue;
        }
        for angle in [ucs.angle, ucs.angle + FRAC_PI_2] {
            paths.push(Path {
                origin: a.at,
                dir: direction(angle),
                ray: false,
                guide: Guide::Tracking,
            });
        }
    }

    // The paths near the pointer (a polar ray only past the base point).
    let near: Vec<Path> = paths
        .into_iter()
        .filter(|p| {
            let (foot, t) = p.foot(cursor);
            dist(foot, cursor) <= aperture && (!p.ray || t > aperture)
        })
        .collect();

    // Where two paths cross near the pointer (one of them the ortho
    // axis, when ortho is on).
    let mut best: Option<(f64, P2, [Path; 2])> = None;
    let mut consider = |a: &Path, b: &Path| {
        if let Some(p) = a.crossing(b) {
            let d = dist(p, cursor);
            if d <= aperture && best.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
                best = Some((d, p, [*a, *b]));
            }
        }
    };
    match &forced {
        Some(axis) => {
            for p in &near {
                consider(axis, p);
            }
        }
        None => {
            for (i, a) in near.iter().enumerate() {
                for b in near.iter().skip(i + 1) {
                    consider(a, b);
                }
            }
        }
    }
    if let Some((_, p, [a, b])) = best {
        return Some(on_paths(p, &[&a, &b]));
    }

    if let Some(axis) = forced {
        let (foot, _) = axis.foot(cursor);
        return Some(on_paths(foot, &[&axis]));
    }
    // The nearest path, its point nearest the pointer.
    let nearest = near
        .iter()
        .min_by(|a, b| dist(a.foot(cursor).0, cursor).total_cmp(&dist(b.foot(cursor).0, cursor)));
    if let Some(path) = nearest {
        let (foot, _) = path.foot(cursor);
        return Some(on_paths(foot, &[path]));
    }

    if settings.grid_snap
        && let Some(p) = grid_point(cursor, ask)
    {
        let mut s = Snapped::free(p);
        s.guide = Some(Guide::Grid);
        return Some(s);
    }
    None
}
