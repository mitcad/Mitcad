// SPDX-License-Identifier: MIT
//! The chart of a sheet folded along a curved line (mitcad#6787): the drawn
//! blank, with its bend line (the crease) of arcs and straight parts that run
//! smoothly into each other, folded by one angle all along.
//!
//! **The flat sheet.** A chart point has the coordinates `(s, d)`: `s` the
//! length along the crease to the foot of the line square to it through the
//! point (its ruling), `d` the distance along that line, to the left of the
//! crease's direction. Beyond its ends the crease goes on as its end pieces
//! do. `k` is its curvature, to the left.
//!
//! **The folded sheet.** Folding keeps lengths and angles in both sides, so
//! with rulings square to the crease and the same angle `2a` all along, the
//! crease stays in a plane and its curvature becomes `k / cos a`: an arc of
//! radius `R` one of `R cos a` that turns `1 / cos a` times as far. With `N`
//! the folded crease's normal in that plane and `B` the plane's, both sides
//! leave the crease along `d cos a N + |d| sin a B`: planes along its
//! straight parts, cones of half angle `90 degrees - a` along its arcs.
//!
//! **Thickness.** The middle of the sheet is what folds along the drawn
//! line. A surface `h` from it (towards the fold's inside) lies `h` along
//! the sides' normals, and the two sides' surfaces meet right above the
//! crease, `h / cos a` from it: at the chart distance `h tan a` from the
//! crease on each side. There the solid ends on the wall that stands on the
//! crease square to its plane, the joint.
//!
//! **What stays.** The point of the crease at `anchor` (the middle of the
//! drawn line) and the fixed side's plane there.

use super::MaterialParity;
use crate::ids::{EntityUid, FeatureUid};
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, scale, sub};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// A piece of the crease in the chart: from `start`, where it runs at the
/// angle `heading` from the chart's x axis, over the lengths `from` to `to`
/// along the crease, bending to the left by `curvature` (1/mm; 0: straight).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CreasePiece {
    pub start: [f64; 2],
    pub heading: f64,
    #[serde(default, skip_serializing_if = "straight")]
    pub curvature: f64,
    pub from: f64,
    pub to: f64,
    /// The sketch curve it is.
    #[serde(with = "crate::internal::ids::curve_serde")]
    pub curve: EntityUid,
}

fn straight(curvature: &f64) -> bool {
    *curvature == 0.0
}

/// A point of the chart by its ruling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CreaseFoot {
    /// The crease's piece the ruling leaves from.
    pub piece: usize,
    /// Along the crease; beyond its ends on its end pieces continued.
    pub s: f64,
    /// Along the ruling, to the left of the crease.
    pub d: f64,
}

/// The chart of a sheet folded along a curved line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreasedEmbedding {
    /// The Fold that made it.
    pub fold: FeatureUid,
    /// The sketch its line is drawn in.
    pub sketch: FeatureUid,
    pub pieces: Vec<CreasePiece>,
    /// The front of the flat sheet, where the fold leaves the place that
    /// stays: the sheet laid flat again.
    pub front_frame: SketchFrame,
    pub front_to_back_sign: MaterialParity,
    /// How far the sheet is folded (radians, under a half turn), above 0
    /// with the back on the fold's inside, as a bend's angle.
    pub angle: f64,
    /// Where along the crease the sheet stays in place.
    pub anchor: f64,
    /// The side whose plane stays there is on the crease's left.
    pub fixed_left: bool,
    pub thickness: f64,
}

/// The end of a curve of `curvature` run `length` on from `start` at
/// `heading`.
fn run_on(start: [f64; 2], heading: f64, curvature: f64, length: f64) -> [f64; 2] {
    let half = curvature * length / 2.0;
    // The chord: its length length * sin(half) / half, turned by half.
    let chord = if half.abs() < 1e-6 {
        length * (1.0 - half * half / 6.0)
    } else {
        length * half.sin() / half
    };
    let (sin, cos) = (heading + half).sin_cos();
    [start[0] + chord * cos, start[1] + chord * sin]
}

impl CreasePiece {
    /// The direction of the crease at `s`, as an angle.
    pub fn heading_at(&self, s: f64) -> f64 {
        self.heading + self.curvature * (s - self.from)
    }

    pub fn point(&self, s: f64) -> [f64; 2] {
        run_on(self.start, self.heading, self.curvature, s - self.from)
    }

    /// The centre of an arc.
    pub fn centre(&self) -> Option<[f64; 2]> {
        (self.curvature != 0.0).then(|| {
            let (sin, cos) = self.heading.sin_cos();
            [
                self.start[0] - sin / self.curvature,
                self.start[1] + cos / self.curvature,
            ]
        })
    }
}

/// The folded sheet's place in space: the plane of the folded crease and
/// the crease in it, worked out once for many points
/// ([`CreasedEmbedding::folded`]).
#[derive(Debug, Clone, PartialEq)]
pub struct FoldedCrease {
    /// The folded crease's pieces in its plane: x along the crease at the
    /// anchor, y its normal there, the anchor the origin.
    pub pieces: Vec<CreasePiece>,
    /// The anchor on the middle of the sheet.
    pub origin: Vec3,
    /// The crease plane's x and y axes and its normal, towards the fold's
    /// inside.
    pub x: Vec3,
    pub y: Vec3,
    pub up: Vec3,
    /// Half the fold angle.
    pub half: f64,
    /// 1 where the front is on the fold's inside, -1 where the back is.
    pub inside: f64,
    pub thickness: f64,
}

impl CreasedEmbedding {
    pub fn length(&self) -> f64 {
        self.pieces.last().map_or(0.0, |p| p.to)
    }

    /// Where a piece's rulings start and end along the crease: an end piece
    /// goes on past the crease's end, an arc over half of the turn it leaves
    /// free.
    pub fn window(&self, piece: usize) -> [f64; 2] {
        let p = &self.pieces[piece];
        let past = if p.curvature == 0.0 {
            f64::INFINITY
        } else {
            ((TAU / p.curvature.abs() - (p.to - p.from)) / 2.0).max(0.0)
        };
        [
            if piece == 0 { p.from - past } else { p.from },
            if piece + 1 == self.pieces.len() {
                p.to + past
            } else {
                p.to
            },
        ]
    }

    /// The piece whose rulings leave the crease at `s`.
    pub fn piece_at(&self, s: f64) -> usize {
        self.pieces
            .iter()
            .position(|p| s <= p.to)
            .unwrap_or(self.pieces.len().saturating_sub(1))
    }

    /// Every ruling of the crease through the chart point `p`: none where the
    /// point lies past the centre of the only arc that reaches it.
    pub fn feet(&self, p: [f64; 2]) -> Vec<CreaseFoot> {
        (0..self.pieces.len())
            .filter_map(|i| foot(&self.pieces[i], self.window(i), p).map(|(s, d)| (i, s, d)))
            .map(|(piece, s, d)| CreaseFoot { piece, s, d })
            .collect()
    }

    /// The shortest of [`CreasedEmbedding::feet`].
    pub fn foot(&self, p: [f64; 2]) -> Option<CreaseFoot> {
        self.feet(p)
            .into_iter()
            .min_by(|a, b| a.d.abs().total_cmp(&b.d.abs()))
    }

    /// The chart point at `(s, d)`.
    pub fn chart(&self, s: f64, d: f64) -> [f64; 2] {
        let piece = &self.pieces[self.piece_at(s)];
        let (sin, cos) = piece.heading_at(s).sin_cos();
        let [x, y] = piece.point(s);
        [x - d * sin, y + d * cos]
    }

    /// The front-to-back direction of the flat sheet.
    fn back(&self) -> Vec3 {
        scale(self.front_frame.normal(), self.front_to_back_sign.sign())
    }

    /// Where the folded sheet lies.
    pub fn folded(&self) -> FoldedCrease {
        let half = self.angle.abs() / 2.0;
        let (sn, cs) = half.sin_cos();
        // The fold rises towards the back for an angle above 0.
        let rise = scale(self.back(), self.angle.signum());
        let anchor = &self.pieces[self.piece_at(self.anchor)];
        let (sin, cos) = anchor.heading_at(self.anchor).sin_cos();
        let frame = &self.front_frame;
        let direction = |v: [f64; 2]| add(scale(frame.x_axis, v[0]), scale(frame.y_axis, v[1]));
        let along = direction([cos, sin]);
        let left = direction([-sin, cos]);
        // The fixed side's plane stays: its ruling and its normal are the
        // flat sheet's.
        let side = if self.fixed_left { 1.0 } else { -1.0 };
        let y = add_scaled(scale(left, cs), rise, -side * sn);
        let up = add_scaled(scale(rise, cs), left, side * sn);
        let origin = add_scaled(
            frame.point(anchor.point(self.anchor)),
            self.back(),
            self.thickness / 2.0,
        );
        // The folded pieces, run both ways from the anchor.
        let at = self.piece_at(self.anchor);
        let mut pieces: Vec<CreasePiece> = self
            .pieces
            .iter()
            .map(|p| CreasePiece {
                curvature: p.curvature / cs,
                ..*p
            })
            .collect();
        let before = self.anchor - pieces[at].from;
        pieces[at].heading = -pieces[at].curvature * before;
        pieces[at].start = run_on([0.0, 0.0], 0.0, pieces[at].curvature, -before);
        for i in at + 1..pieces.len() {
            let last = pieces[i - 1];
            pieces[i].start = last.point(last.to);
            pieces[i].heading = last.heading_at(last.to);
        }
        for i in (0..at).rev() {
            let next = pieces[i + 1];
            let length = pieces[i].to - pieces[i].from;
            pieces[i].heading = next.heading - pieces[i].curvature * length;
            pieces[i].start = run_on(next.start, next.heading, pieces[i].curvature, -length);
        }
        FoldedCrease {
            pieces,
            origin,
            x: along,
            y,
            up,
            half,
            inside: -self.angle.signum(),
            thickness: self.thickness,
        }
    }

    /// The model point of chart point `p` at `depth` from the front towards
    /// the back; NaN where no ruling reaches the point.
    pub fn point(&self, p: [f64; 2], depth: f64) -> Vec3 {
        let folded = self.folded();
        self.foot(p).map_or([f64::NAN; 3], |f| {
            folded.point(f.piece, side_of(f.d), f.s, f.d, folded.height(depth))
        })
    }

    /// The front's model point at chart point `p`, the chart's x and y
    /// directions there and the direction from the front to the back.
    pub fn tangent(&self, p: [f64; 2]) -> Option<[Vec3; 4]> {
        let folded = self.folded();
        let f = self.foot(p)?;
        let side = side_of(f.d);
        let (sin, cos) = self.pieces[f.piece].heading_at(f.s).sin_cos();
        let along = folded.along(f.piece, f.s);
        let across = folded.across(f.piece, side, f.s);
        let point = folded.point(f.piece, side, f.s, f.d, folded.height(0.0));
        Some([
            point,
            add(scale(along, cos), scale(across, -sin)),
            add(scale(along, sin), scale(across, cos)),
            scale(folded.normal(f.piece, side, f.s), -folded.inside),
        ])
    }

    /// The chart point and the depth from the front of a model point: on
    /// the ruling whose material it lies in or nearest to.
    pub fn coordinates(&self, x: Vec3) -> Option<([f64; 2], f64)> {
        let folded = self.folded();
        let t = self.thickness;
        self.unfolded(&folded, x)
            .into_iter()
            .map(|(foot, h)| (foot, h, (h.abs() - t / 2.0).max(0.0)))
            .min_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then(a.0.d.abs().total_cmp(&b.0.d.abs()))
            })
            .map(|(foot, h, _)| (self.chart(foot.s, foot.d), folded.depth(h)))
    }

    /// Every place of the folded sheet (continued past its outline and its
    /// thickness) that `x` lies at: the ruling and the height above the
    /// middle of the sheet, towards the fold's inside.
    pub fn unfolded(&self, folded: &FoldedCrease, x: Vec3) -> Vec<(CreaseFoot, f64)> {
        let (sn, cs) = folded.half.sin_cos();
        let v = sub(x, folded.origin);
        let (at, z) = ([dot(v, folded.x), dot(v, folded.y)], dot(v, folded.up));
        (0..self.pieces.len())
            .filter_map(|piece| {
                // The window along the folded crease is the flat one, but no
                // more than a whole turn of the folded arc.
                let p = &folded.pieces[piece];
                let mut window = self.window(piece);
                if p.curvature != 0.0 {
                    let middle = (window[0] + window[1]) / 2.0;
                    let most = PI / p.curvature.abs();
                    window = [window[0].max(middle - most), window[1].min(middle + most)];
                }
                let (s, w) = foot(p, window, at)?;
                let side = side_of(w);
                Some((
                    CreaseFoot {
                        piece,
                        s,
                        d: w * cs + side * z * sn,
                    },
                    z * cs - side * w * sn,
                ))
            })
            .collect()
    }

    pub(super) fn transformed(&self, t: &Transform) -> Self {
        Self {
            front_frame: t.apply_frame(&self.front_frame),
            ..self.clone()
        }
    }
}

/// The side of the crease `d` lies on: 1 the left.
pub fn side_of(d: f64) -> f64 {
    if d < 0.0 { -1.0 } else { 1.0 }
}

/// The foot on `piece` (its rulings within `window`) of the line square to
/// it through `p`: how far along the crease and how far to its left.
fn foot(piece: &CreasePiece, window: [f64; 2], p: [f64; 2]) -> Option<(f64, f64)> {
    // Rounding at the ruling two pieces share.
    const SLACK: f64 = 1e-9;
    let (s, d) = if let Some(centre) = piece.centre() {
        let v = [p[0] - centre[0], p[1] - centre[1]];
        let rho = v[0].hypot(v[1]);
        if rho <= 1e-12 {
            return None;
        }
        let side = piece.curvature.signum();
        // From the centre to the point is against the left normal on an arc
        // bending left.
        let heading = v[1].atan2(v[0]) + side * PI / 2.0;
        let middle = if window[0].is_finite() && window[1].is_finite() {
            (window[0] + window[1]) / 2.0
        } else {
            (piece.from + piece.to) / 2.0
        };
        let turn = TAU / piece.curvature.abs();
        let s = piece.from + (heading - piece.heading) / piece.curvature;
        let s = s - ((s - middle) / turn).round() * turn;
        (s, side * (1.0 / piece.curvature.abs() - rho))
    } else {
        let (sin, cos) = piece.heading.sin_cos();
        let v = [p[0] - piece.start[0], p[1] - piece.start[1]];
        (
            piece.from + v[0] * cos + v[1] * sin,
            v[1] * cos - v[0] * sin,
        )
    };
    (s >= window[0] - SLACK && s <= window[1] + SLACK).then_some((s, d))
}

impl FoldedCrease {
    /// The height above the middle of the sheet, towards the fold's inside,
    /// of `depth` from the front.
    pub fn height(&self, depth: f64) -> f64 {
        self.inside * (self.thickness / 2.0 - depth)
    }

    /// The depth from the front of the height `h`.
    pub fn depth(&self, h: f64) -> f64 {
        self.thickness / 2.0 - self.inside * h
    }

    /// How far from the crease in the chart the two sides meet on the
    /// sheet's surfaces: `t / 2 tan a`.
    pub fn joint(&self) -> f64 {
        self.thickness / 2.0 * self.half.tan()
    }

    fn plane(&self, v: [f64; 2]) -> Vec3 {
        add(scale(self.x, v[0]), scale(self.y, v[1]))
    }

    /// The direction of the folded crease at `s`.
    pub fn along(&self, piece: usize, s: f64) -> Vec3 {
        let (sin, cos) = self.pieces[piece].heading_at(s).sin_cos();
        self.plane([cos, sin])
    }

    /// The folded crease's normal in its plane at `s`, to its left.
    pub fn left(&self, piece: usize, s: f64) -> Vec3 {
        let (sin, cos) = self.pieces[piece].heading_at(s).sin_cos();
        self.plane([-sin, cos])
    }

    /// The direction the side runs in as `d` grows.
    pub fn across(&self, piece: usize, side: f64, s: f64) -> Vec3 {
        let (sn, cs) = self.half.sin_cos();
        add_scaled(scale(self.left(piece, s), cs), self.up, side * sn)
    }

    /// The side's normal, towards the fold's inside.
    pub fn normal(&self, piece: usize, side: f64, s: f64) -> Vec3 {
        let (sn, cs) = self.half.sin_cos();
        add_scaled(scale(self.up, cs), self.left(piece, s), -side * sn)
    }

    /// The crease's plane point at `s`, `height` above it.
    pub fn crease(&self, piece: usize, s: f64, height: f64) -> Vec3 {
        let p = add(self.origin, self.plane(self.pieces[piece].point(s)));
        add_scaled(p, self.up, height)
    }

    /// The point of the side `side` (1 the left, -1 the right) at `(s, d)`,
    /// `h` above the middle of the sheet. `d` may lie past the crease, on
    /// the side's surface continued.
    pub fn point(&self, piece: usize, side: f64, s: f64, d: f64, h: f64) -> Vec3 {
        let p = self.crease(piece, s, 0.0);
        let p = add_scaled(p, self.across(piece, side, s), d);
        add_scaled(p, self.normal(piece, side, s), h)
    }

    /// How [`FoldedCrease::point`] moves as `s`, `d` and `h` change by `ds`,
    /// `dd` and `dh`.
    #[allow(clippy::too_many_arguments)]
    pub fn velocity(
        &self,
        piece: usize,
        side: f64,
        s: f64,
        d: f64,
        h: f64,
        ds: f64,
        dd: f64,
        dh: f64,
    ) -> Vec3 {
        let (sn, cs) = self.half.sin_cos();
        // The distance from the crease in its plane: the point turns with it
        // about an arc's centre.
        let w = d * cs - side * h * sn;
        let turn = 1.0 - self.pieces[piece].curvature * w;
        let v = scale(self.along(piece, s), ds * turn);
        let v = add_scaled(v, self.across(piece, side, s), dd);
        add_scaled(v, self.normal(piece, side, s), dh)
    }

    /// Whether the plane's axes and its normal are right-handed (1 or -1).
    pub fn handed(&self) -> f64 {
        dot(cross(self.x, self.y), self.up).signum()
    }
}

#[cfg(test)]
#[path = "sheet_creased_tests.rs"]
mod tests;
