// SPDX-License-Identifier: MIT
//! A Contour Roll's chart (mitcad#3126): an open profile of lines and arcs
//! turned about an axis, and the rolled blank it is made from.
//!
//! The profile lies on the sheet's front in the half-plane the roll starts
//! from, in coordinates `[r, h]`: `r` the distance from the axis along
//! `radial_start`, `h` along `axis` from `centre`. Turned by the angle
//! `phi` about the axis, the point `[r, h]` lies at `centre + h axis +
//! r (cos phi radial_start + sin phi angular_direction)`.
//!
//! The chart is the blank: chart x runs along the roll, `phi` times the
//! neutral radius (the unroll method's), chart y across it, along the
//! profile as it is developed (its lines at their length, its arcs at the
//! K-factor's neutral radius). A chart point `(x, y)` at `depth` behind the
//! front is the profile's point at y, moved `depth` along the profile's
//! normal towards the material, turned by `x / neutral_radius`.

use mitcad_vec3::{add, dot, scale, sub};
use serde::{Deserialize, Serialize};

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A piece of a Contour Roll's profile on the sheet's front, in the
/// half-plane coordinates `[r, h]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RolledPiece {
    pub start: [f64; 2],
    pub end: [f64; 2],
    /// An arc's centre; none for a line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centre: Option<[f64; 2]>,
    /// An arc's turn from its start to its end (radians, positive from the
    /// `r` direction towards the `h` direction).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sweep: f64,
    /// Where the piece lies across the chart: chart y from `from` to `to`.
    pub from: f64,
    pub to: f64,
}

/// A Contour Roll's panel (mitcad#3126). The feature builds the rolled
/// body itself; the sheet construction never takes this chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RolledEmbedding {
    /// A point of the axis, where `h` is 0.
    pub centre: [f64; 3],
    /// The axis' unit direction, the profile's `h` direction.
    pub axis: [f64; 3],
    /// The profile's `r` direction where the roll starts (a unit vector at
    /// right angles to the axis).
    pub radial_start: [f64; 3],
    /// Where the roll turns to from `radial_start` (a unit vector at right
    /// angles to both).
    pub angular_direction: [f64; 3],
    /// The angle the profile is turned through, radians.
    pub angle_extent: f64,
    /// The radius the roll's length is developed at: chart x is the angle
    /// turned times this radius.
    pub neutral_radius: f64,
    /// The profile on the front, its pieces in order across the chart.
    pub pieces: Vec<RolledPiece>,
    /// The material lies on the left of the profile's direction in `[r,
    /// h]` (`h` to the left of `r`); otherwise on its right.
    pub material_left: bool,
    /// The rules' K-factor the profile's arcs are developed at.
    pub k_factor: f64,
}

fn sub2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn len2(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

impl RolledPiece {
    /// An arc's radius; none for a line.
    pub fn radius(&self) -> Option<f64> {
        self.centre.map(|c| len2(sub2(self.start, c)))
    }

    /// The point and the unit direction at the fraction `f` along the piece
    /// (beyond 0 and 1 on the line or the circle it lies on).
    pub fn at(&self, f: f64) -> ([f64; 2], [f64; 2]) {
        match self.centre {
            None => {
                let d = sub2(self.end, self.start);
                let l = len2(d).max(1e-300);
                (
                    [self.start[0] + f * d[0], self.start[1] + f * d[1]],
                    [d[0] / l, d[1] / l],
                )
            }
            Some(c) => {
                let v = sub2(self.start, c);
                let rho = len2(v);
                let a = v[1].atan2(v[0]) + f * self.sweep;
                let (s, co) = a.sin_cos();
                let turn = if self.sweep < 0.0 { -1.0 } else { 1.0 };
                ([c[0] + rho * co, c[1] + rho * s], [-s * turn, co * turn])
            }
        }
    }

    /// The fraction along the piece of its point nearest `q` (0 to 1).
    fn nearest(&self, q: [f64; 2]) -> f64 {
        match self.centre {
            None => {
                let d = sub2(self.end, self.start);
                let l2 = d[0] * d[0] + d[1] * d[1];
                if l2 <= 1e-300 {
                    return 0.0;
                }
                let w = sub2(q, self.start);
                ((w[0] * d[0] + w[1] * d[1]) / l2).clamp(0.0, 1.0)
            }
            Some(c) => {
                if self.sweep == 0.0 {
                    return 0.0;
                }
                let v = sub2(self.start, c);
                let w = sub2(q, c);
                // The angle from the start to q, the way the arc turns.
                let mut a = (v[0] * w[1] - v[1] * w[0]).atan2(v[0] * w[0] + v[1] * w[1]);
                if self.sweep < 0.0 {
                    a = -a;
                }
                let sweep = self.sweep.abs();
                if a < 0.0 {
                    a += std::f64::consts::TAU;
                }
                if a <= sweep {
                    return a / sweep;
                }
                // Past the end: the nearer end.
                if a - sweep < std::f64::consts::TAU - a {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

impl RolledEmbedding {
    /// The chart's width across the roll, along the developed profile.
    pub fn width(&self) -> f64 {
        self.pieces.last().map_or(0.0, |p| p.to)
    }

    /// The chart's length along the roll.
    pub fn length(&self) -> f64 {
        self.angle_extent * self.neutral_radius
    }

    /// The piece at chart y and the fraction along it (beyond the
    /// profile's ends, on its first or last piece).
    fn piece_at(&self, y: f64) -> Option<(&RolledPiece, f64)> {
        let piece = self
            .pieces
            .iter()
            .find(|p| y <= p.to)
            .or_else(|| self.pieces.last())?;
        let span = piece.to - piece.from;
        let f = if span.abs() <= 1e-300 {
            0.0
        } else {
            (y - piece.from) / span
        };
        Some((piece, f))
    }

    /// The unit normal towards the back of a profile direction.
    fn inward(&self, t: [f64; 2]) -> [f64; 2] {
        if self.material_left {
            [-t[1], t[0]]
        } else {
            [t[1], -t[0]]
        }
    }

    /// The radial direction turned by `phi`.
    fn radial(&self, phi: f64) -> [f64; 3] {
        let (s, c) = phi.sin_cos();
        add(
            scale(self.radial_start, c),
            scale(self.angular_direction, s),
        )
    }

    /// The direction the roll turns towards at `phi`.
    fn angular(&self, phi: f64) -> [f64; 3] {
        let (s, c) = phi.sin_cos();
        sub(
            scale(self.angular_direction, c),
            scale(self.radial_start, s),
        )
    }

    /// The model point of the half-plane point `q` turned by `phi`.
    pub fn placed(&self, q: [f64; 2], phi: f64) -> [f64; 3] {
        add(
            add(self.centre, scale(self.axis, q[1])),
            scale(self.radial(phi), q[0]),
        )
    }

    /// The model point of chart point `p` at `depth` behind the front.
    pub fn point(&self, p: [f64; 2], depth: f64) -> [f64; 3] {
        let Some((piece, f)) = self.piece_at(p[1]) else {
            return [f64::NAN; 3];
        };
        let (q, t) = piece.at(f);
        let n = self.inward(t);
        let phi = p[0] / self.neutral_radius;
        self.placed([q[0] + depth * n[0], q[1] + depth * n[1]], phi)
    }

    /// At chart point `p`: the front's point, the unit directions of the
    /// chart's x and y there, and the unit normal towards the back.
    pub fn tangent(&self, p: [f64; 2]) -> Option<[[f64; 3]; 4]> {
        let (piece, f) = self.piece_at(p[1])?;
        let (q, t) = piece.at(f);
        let n = self.inward(t);
        let phi = p[0] / self.neutral_radius;
        let radial = self.radial(phi);
        let along = |v: [f64; 2]| add(scale(radial, v[0]), scale(self.axis, v[1]));
        Some([self.placed(q, phi), self.angular(phi), along(t), along(n)])
    }

    /// The chart point and the depth behind the front of a model point; none
    /// at the axis or outside the roll's angle.
    pub fn coordinates(&self, point: [f64; 3]) -> Option<([f64; 2], f64)> {
        let d = sub(point, self.centre);
        let h = dot(d, self.axis);
        let w = sub(d, scale(self.axis, h));
        let r = dot(w, w).sqrt();
        if r <= 1e-12 {
            return None;
        }
        let mut phi = dot(w, self.angular_direction).atan2(dot(w, self.radial_start));
        if phi < -1e-9 && self.angle_extent > std::f64::consts::PI {
            phi += std::f64::consts::TAU;
        }
        if phi < -1e-9 || phi > self.angle_extent + 1e-9 {
            return None;
        }
        let q = [r, h];
        let mut best: Option<(f64, f64, f64)> = None;
        for piece in &self.pieces {
            let f = piece.nearest(q);
            let (foot, t) = piece.at(f);
            let off = sub2(q, foot);
            let distance = len2(off);
            let n = self.inward(t);
            let depth = off[0] * n[0] + off[1] * n[1];
            let y = piece.from + f * (piece.to - piece.from);
            if best.is_none_or(|(b, _, _)| distance < b) {
                best = Some((distance, y, depth));
            }
        }
        let (_, y, depth) = best?;
        Some(([phi.max(0.0) * self.neutral_radius, y], depth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter roll of a line along the axis, 50 from it, then a quarter
    /// arc of radius 10 turning out: chart points go to the profile turned
    /// and come back.
    #[test]
    fn chart_points_go_round_and_come_back() {
        let arc = std::f64::consts::FRAC_PI_2 * 12.0;
        let e = RolledEmbedding {
            centre: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radial_start: [1.0, 0.0, 0.0],
            angular_direction: [0.0, 1.0, 0.0],
            angle_extent: std::f64::consts::FRAC_PI_2,
            neutral_radius: 51.0,
            pieces: vec![
                RolledPiece {
                    start: [50.0, 0.0],
                    end: [50.0, 40.0],
                    centre: None,
                    sweep: 0.0,
                    from: 0.0,
                    to: 40.0,
                },
                RolledPiece {
                    start: [50.0, 40.0],
                    end: [60.0, 50.0],
                    centre: Some([60.0, 40.0]),
                    sweep: -std::f64::consts::FRAC_PI_2,
                    from: 40.0,
                    to: 40.0 + arc,
                },
            ],
            material_left: false,
            k_factor: 0.5,
        };
        // The line's middle, a quarter turned: on the y axis, 1 outwards
        // at depth 1 (the material lies right of +h: outwards).
        let p = e.point([51.0 * std::f64::consts::FRAC_PI_2, 20.0], 1.0);
        assert!((p[0]).abs() < 1e-9 && (p[1] - 51.0).abs() < 1e-9 && (p[2] - 20.0).abs() < 1e-9);
        let (chart, depth) = e.coordinates(p).unwrap();
        assert!((chart[0] - 51.0 * std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!((chart[1] - 20.0).abs() < 1e-9 && (depth - 1.0).abs() < 1e-9);
        // The arc's middle, not turned.
        let q = e.point([0.0, 40.0 + arc / 2.0], 0.0);
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert!((q[0] - (60.0 - 10.0 * s)).abs() < 1e-9 && (q[2] - (40.0 + 10.0 * s)).abs() < 1e-9);
        let (chart, depth) = e.coordinates(q).unwrap();
        assert!((chart[1] - (40.0 + arc / 2.0)).abs() < 1e-9 && depth.abs() < 1e-9);
        // The tangent frame at the start: x along the roll, y along the
        // line, the back outwards.
        let [o, x, y, f] = e.tangent([0.0, 10.0]).unwrap();
        assert_eq!(o, [50.0, 0.0, 10.0]);
        assert_eq!(x, [0.0, 1.0, 0.0]);
        assert_eq!(y, [0.0, 0.0, 1.0]);
        assert_eq!(f, [1.0, 0.0, 0.0]);
        // Outside the roll's angle.
        assert!(e.coordinates([0.0, -50.0, 10.0]).is_none());
    }
}
