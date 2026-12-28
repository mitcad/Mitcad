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
//!
//! **Along a path** (mitcad#5243, `path` not empty) the section is carried
//! along a planar path of lines and arcs instead: `centre` is the path's
//! start (the section's origin), `axis` the path plane's normal, and the
//! profile's coordinates are `[a, b]`, `a` along `radial_start` (the
//! normal × the path's direction, the path's left) and `b` along `axis`;
//! `angular_direction` is the path's direction at its start. Chart x runs
//! along the path, run after run ([`RolledRun`]): a straight run at its
//! length, an arc at the angle turned times its own neutral radius.
//!
//! **Arcs opened** (mitcad#5722): an Unfold may lay chosen arcs of the roll
//! straight ([`RolledEmbedding::opened`], slots as [`RolledEmbedding::arcs`]
//! numbers them): a section arc becomes a line of its developed width, a
//! path arc (about an axis: the turn) a straight run of its developed
//! length, and what follows each moves rigidly with it; the roll's start
//! stays where it is. The chart is unchanged; its map is that of the roll
//! as it lies ([`RolledEmbedding::laid`]).

use std::borrow::Cow;

use mitcad_vec3::{add, cross, dot, scale, sub};
use serde::{Deserialize, Serialize};

use crate::transform::Transform;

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
    /// The runs of a roll along a path (mitcad#5243), in order along the
    /// chart; empty for a roll about one axis. Along a path `angle_extent`
    /// is the sum of the arcs' turns and `neutral_radius` is 0: each arc
    /// has its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<RolledRun>,
    /// The arcs an Unfold laid straight (mitcad#5722), by their slots in
    /// [`RolledEmbedding::arcs`], in rising order; the pieces and runs
    /// above are the roll's as it was rolled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opened: Vec<u32>,
}

/// An arc of a Contour Roll that an Unfold may open (mitcad#5722): the
/// Flat Pattern's bends of the roll in the order of their slots (the
/// section's arcs, then the path's), and about an axis the turn last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolledArc {
    /// The section's piece of this index.
    Section(usize),
    /// The path's run of this index.
    Path(usize),
    /// The turn of a roll about an axis.
    Turn,
}

/// A run of a Contour Roll's path (mitcad#5243): a straight run, or an arc
/// the section turns along about the path plane's normal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RolledRun {
    /// Where the run lies along the chart: chart x from `from` to `to`.
    pub from: f64,
    pub to: f64,
    /// An arc's turn (radians): positive to the path's left (about the
    /// normal), negative to its right; 0 for a straight run.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
    /// An arc's radius at the section's origin (the path's own).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    /// An arc's neutral radius: chart x along the arc is the angle turned
    /// times it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub neutral_radius: f64,
    /// The least and the greatest distance of the section (with its
    /// thickness) from an arc's axis: the roll's inside and outside radius.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inside: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub outside: f64,
    /// The name of the path's sketch curve the run follows (mitcad#5722:
    /// the body built again for an Unfold or Refold of its arcs names its
    /// path as the roll did).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub curve: String,
}

/// Where a run of a path starts: the section's origin, its `a` direction
/// (the path's left) and the path's direction.
#[derive(Debug, Clone, Copy)]
pub struct RunFrame {
    pub origin: [f64; 3],
    pub lateral: [f64; 3],
    pub along: [f64; 3],
}

/// A rigid motion of the section's plane: turned by the angle whose cosine
/// and sine are `cos` and `sin`, then moved by `shift` (mitcad#5722).
#[derive(Debug, Clone, Copy)]
struct Rigid2 {
    cos: f64,
    sin: f64,
    shift: [f64; 2],
}

impl Rigid2 {
    const IDENTITY: Rigid2 = Rigid2 {
        cos: 1.0,
        sin: 0.0,
        shift: [0.0, 0.0],
    };

    fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        [
            self.cos * p[0] - self.sin * p[1] + self.shift[0],
            self.sin * p[0] + self.cos * p[1] + self.shift[1],
        ]
    }

    /// Turned by `angle` about `from`, which then lies at `to`.
    fn turned(angle: f64, from: [f64; 2], to: [f64; 2]) -> Rigid2 {
        let (sin, cos) = angle.sin_cos();
        let turned = Rigid2 {
            cos,
            sin,
            shift: [0.0, 0.0],
        }
        .apply(from);
        Rigid2 {
            cos,
            sin,
            shift: [to[0] - turned[0], to[1] - turned[1]],
        }
    }

    /// `self` after `first`.
    fn after(&self, first: &Rigid2) -> Rigid2 {
        let shift = self.apply(first.shift);
        Rigid2 {
            cos: self.cos * first.cos - self.sin * first.sin,
            sin: self.sin * first.cos + self.cos * first.sin,
            shift,
        }
    }

    fn piece(&self, p: &RolledPiece) -> RolledPiece {
        RolledPiece {
            start: self.apply(p.start),
            end: self.apply(p.end),
            centre: p.centre.map(|c| self.apply(c)),
            ..p.clone()
        }
    }
}

impl RolledRun {
    /// The section's origin and directions `u` along the run (chart x from
    /// its start), and the model point of the section point `q` there.
    fn at(&self, start: &RunFrame, normal: [f64; 3], u: f64, q: [f64; 2]) -> (RunFrame, [f64; 3]) {
        if self.turn == 0.0 || self.neutral_radius <= 0.0 {
            let origin = add(start.origin, scale(start.along, u));
            let point = add(add(origin, scale(start.lateral, q[0])), scale(normal, q[1]));
            let frame = RunFrame { origin, ..*start };
            return (frame, point);
        }
        let s = self.turn.signum();
        let phi = s * u / self.neutral_radius;
        let (sin, cos) = phi.sin_cos();
        let lateral = sub(scale(start.lateral, cos), scale(start.along, sin));
        let along = add(scale(start.along, cos), scale(start.lateral, sin));
        let centre = add(start.origin, scale(start.lateral, s * self.radius));
        let origin = add(centre, scale(lateral, -s * self.radius));
        let point = add(
            add(centre, scale(lateral, q[0] - s * self.radius)),
            scale(normal, q[1]),
        );
        (
            RunFrame {
                origin,
                lateral,
                along,
            },
            point,
        )
    }

    /// The chart x along the run and the section point `[a, b]` of a model
    /// point, if it lies within the run.
    fn located(&self, start: &RunFrame, normal: [f64; 3], p: [f64; 3]) -> Option<(f64, [f64; 2])> {
        const NEAR: f64 = 1e-9;
        let length = self.to - self.from;
        if self.turn == 0.0 || self.neutral_radius <= 0.0 {
            let d = sub(p, start.origin);
            let u = dot(d, start.along);
            if u < -NEAR || u > length + NEAR {
                return None;
            }
            return Some((
                self.from + u.clamp(0.0, length),
                [dot(d, start.lateral), dot(d, normal)],
            ));
        }
        let s = self.turn.signum();
        let centre = add(start.origin, scale(start.lateral, s * self.radius));
        let w = sub(p, centre);
        let b = dot(w, normal);
        let flat = sub(w, scale(normal, b));
        let r = dot(flat, flat).sqrt();
        if r <= 1e-12 {
            return None;
        }
        // From the centre towards the section's origin at the run's start.
        let first = scale(start.lateral, -s);
        let mut turned = s * dot(cross(first, flat), normal).atan2(dot(first, flat));
        let extent = self.turn.abs();
        if turned < -NEAR && extent > std::f64::consts::PI {
            turned += std::f64::consts::TAU;
        }
        if turned < -NEAR || turned > extent + NEAR {
            return None;
        }
        let x = self.from + turned.clamp(0.0, extent) * self.neutral_radius;
        Some((x.min(self.to), [s * (self.radius - r), b]))
    }
}

/// The share of an arc's turn below which it is straight
/// ([`RolledEmbedding::partly`]): its radius is a million times its own.
const LAID: f64 = 1e-6;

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
    pub fn nearest(&self, q: [f64; 2]) -> f64 {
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
    /// The roll moved by `t`, a rigid motion or a mirror; its chart stays.
    pub fn transformed(&self, t: &Transform) -> RolledEmbedding {
        RolledEmbedding {
            centre: t.apply_point(self.centre),
            axis: t.apply_vector(self.axis),
            radial_start: t.apply_vector(self.radial_start),
            angular_direction: t.apply_vector(self.angular_direction),
            ..self.clone()
        }
    }

    /// Where the region of the blank that holds the chart point `p` starts:
    /// the region is a piece of the section along a run of the path (about
    /// an axis, along the whole turn), and beyond the blank the first or
    /// last one. None for a roll with no section.
    pub fn region_start(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let run = self
            .path
            .iter()
            .find(|run| p[0] <= run.to)
            .or_else(|| self.path.last());
        let (piece, _) = self.piece_at(p[1])?;
        Some([run.map_or(0.0, |run| run.from), piece.from])
    }

    /// The chart's width across the roll, along the developed profile.
    pub fn width(&self) -> f64 {
        self.pieces.last().map_or(0.0, |p| p.to)
    }

    /// The chart's length along the roll (along a path, mitcad#5243: the
    /// path's runs together).
    pub fn length(&self) -> f64 {
        match self.path.last() {
            Some(run) => run.to,
            None => self.angle_extent * self.neutral_radius,
        }
    }

    /// The arcs an Unfold may open (mitcad#5722), their slots their places
    /// here: the section's arcs in order, then the path's (about an axis:
    /// the turn). Of the roll as rolled: the pieces and runs as stored.
    pub fn arcs(&self) -> Vec<RolledArc> {
        let mut arcs: Vec<RolledArc> = self
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.centre.is_some())
            .map(|(i, _)| RolledArc::Section(i))
            .collect();
        if self.path.is_empty() {
            arcs.push(RolledArc::Turn);
        } else {
            arcs.extend(
                self.path
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.turn != 0.0)
                    .map(|(i, _)| RolledArc::Path(i)),
            );
        }
        arcs
    }

    /// The roll as it lies with its [`opened`](Self::opened) arcs laid
    /// straight (mitcad#5722); itself when none is. A section arc becomes
    /// the line its start's tangent runs along, of the arc's developed
    /// width, the pieces after it turned back by the arc's turn about its
    /// end and moved to the line's end; a path arc becomes a straight run
    /// of its developed length, the runs after it carried on from it. About
    /// an axis, the turn opened makes the roll a straight run along the
    /// direction it turned towards, from the plane it started in. The
    /// result has no arcs opened: its pieces and runs are as they lie.
    pub fn laid(&self) -> Cow<'_, RolledEmbedding> {
        if self.opened.is_empty() {
            return Cow::Borrowed(self);
        }
        let arcs = self.arcs();
        let open = |arc: RolledArc| {
            arcs.iter()
                .position(|a| *a == arc)
                .is_some_and(|slot| self.opened.contains(&(slot as u32)))
        };
        let mut rigid = Rigid2::IDENTITY;
        let mut pieces = Vec::with_capacity(self.pieces.len());
        for (i, piece) in self.pieces.iter().enumerate() {
            let moved = rigid.piece(piece);
            if moved.centre.is_none() || !open(RolledArc::Section(i)) {
                pieces.push(moved);
                continue;
            }
            let (start, d) = moved.at(0.0);
            let width = piece.to - piece.from;
            let end = [start[0] + width * d[0], start[1] + width * d[1]];
            rigid = Rigid2::turned(-piece.sweep, moved.end, end).after(&rigid);
            pieces.push(RolledPiece {
                start,
                end,
                centre: None,
                sweep: 0.0,
                from: piece.from,
                to: piece.to,
            });
        }
        let straight = |run: &RolledRun| RolledRun {
            from: run.from,
            to: run.to,
            turn: 0.0,
            radius: 0.0,
            neutral_radius: 0.0,
            inside: 0.0,
            outside: 0.0,
            curve: run.curve.clone(),
        };
        let path: Vec<RolledRun> = self
            .path
            .iter()
            .enumerate()
            .map(|(i, run)| {
                if run.turn != 0.0 && open(RolledArc::Path(i)) {
                    straight(run)
                } else {
                    run.clone()
                }
            })
            .collect();
        let mut laid = RolledEmbedding {
            pieces,
            angle_extent: path.iter().map(|r| r.turn.abs()).sum(),
            path,
            opened: Vec::new(),
            ..self.clone()
        };
        if self.path.is_empty() {
            if open(RolledArc::Turn) {
                laid.path = vec![RolledRun {
                    from: 0.0,
                    to: self.length(),
                    turn: 0.0,
                    radius: 0.0,
                    neutral_radius: 0.0,
                    inside: 0.0,
                    outside: 0.0,
                    curve: String::new(),
                }];
                laid.angle_extent = 0.0;
                laid.neutral_radius = 0.0;
            } else {
                laid.angle_extent = self.angle_extent;
            }
        }
        Cow::Owned(laid)
    }

    /// The roll with each of its arcs turned only part of its way
    /// (mitcad#6759, the stages between the blank and the roll): `share`
    /// gives each slot of [`arcs`](Self::arcs) from 0 (straight) to 1 (as
    /// rolled); an arc an Unfold opened stays straight. The chart is
    /// unchanged and every arc keeps its developed length: an arc turned by
    /// the share `s` of its angle lies on a neutral radius `1/s` times its
    /// own, so nothing jumps at either end. The start of the section and of
    /// the roll stay where they are.
    pub fn partly(&self, share: &[f64]) -> RolledEmbedding {
        let arcs = self.arcs();
        let of = |arc: RolledArc| {
            let slot = arcs.iter().position(|a| *a == arc)?;
            if self.opened.contains(&(slot as u32)) {
                return Some(0.0);
            }
            Some(share.get(slot).copied().unwrap_or(1.0))
        };
        let laid = RolledEmbedding {
            opened: arcs
                .iter()
                .enumerate()
                .filter(|(_, arc)| of(**arc).is_some_and(|s| s <= LAID))
                .map(|(slot, _)| slot as u32)
                .collect(),
            ..self.clone()
        }
        .laid()
        .into_owned();
        let part = |arc: RolledArc| of(arc).filter(|s| *s > LAID && *s < 1.0);
        let mut rigid = Rigid2::IDENTITY;
        let mut pieces = Vec::with_capacity(laid.pieces.len());
        for (i, piece) in laid.pieces.iter().enumerate() {
            let moved = rigid.piece(piece);
            let (Some(rho), Some(s)) = (moved.radius(), part(RolledArc::Section(i))) else {
                pieces.push(moved);
                continue;
            };
            let neutral = (piece.to - piece.from) / piece.sweep.abs();
            let radius = neutral / s + (rho - neutral);
            let (start, d) = moved.at(0.0);
            let side = piece.sweep.signum();
            let mut turned = RolledPiece {
                start,
                centre: Some([
                    start[0] - side * d[1] * radius,
                    start[1] + side * d[0] * radius,
                ]),
                sweep: piece.sweep * s,
                ..moved.clone()
            };
            turned.end = turned.at(1.0).0;
            rigid = Rigid2::turned(turned.sweep - piece.sweep, moved.end, turned.end).after(&rigid);
            pieces.push(turned);
        }
        let mut out = RolledEmbedding { pieces, ..laid };
        for (i, run) in out.path.iter_mut().enumerate() {
            if run.turn == 0.0 {
                continue;
            }
            let Some(s) = part(RolledArc::Path(i)) else {
                continue;
            };
            let shift = run.neutral_radius / s - run.neutral_radius;
            run.turn *= s;
            run.radius += shift;
            run.neutral_radius += shift;
            run.inside += shift;
            run.outside += shift;
        }
        if out.path.is_empty()
            && let Some(s) = part(RolledArc::Turn)
        {
            // Rolled about an axis farther away.
            let shift = out.neutral_radius / s - out.neutral_radius;
            out.centre = sub(out.centre, scale(out.radial_start, shift));
            out.neutral_radius += shift;
            out.angle_extent *= s;
            for piece in &mut out.pieces {
                piece.start[0] += shift;
                piece.end[0] += shift;
                if let Some(c) = &mut piece.centre {
                    c[0] += shift;
                }
            }
        } else if !out.path.is_empty() {
            out.angle_extent = out.path.iter().map(|r| r.turn.abs()).sum();
        }
        out
    }

    /// Where each run of the path starts (mitcad#5243).
    pub fn run_frames(&self) -> Vec<RunFrame> {
        let mut frame = RunFrame {
            origin: self.centre,
            lateral: self.radial_start,
            along: self.angular_direction,
        };
        let mut frames = Vec::with_capacity(self.path.len());
        for run in &self.path {
            frames.push(frame);
            frame = run.at(&frame, self.axis, run.to - run.from, [0.0, 0.0]).0;
        }
        frames
    }

    /// Along a path (mitcad#5243): the run at chart x, the section's frame
    /// there and the model point of the section point `q` (beyond the
    /// path's ends, on its first or last run).
    fn along_path(&self, x: f64, q: [f64; 2]) -> Option<(RunFrame, [f64; 3])> {
        let frames = self.run_frames();
        let i = self
            .path
            .iter()
            .position(|run| x <= run.to)
            .unwrap_or(self.path.len().checked_sub(1)?);
        let run = &self.path[i];
        Some(run.at(&frames[i], self.axis, x - run.from, q))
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

    /// The profile's unit normal towards the back at chart y, in the
    /// profile's coordinates (of the roll as it lies, mitcad#5722).
    pub fn back_normal(&self, y: f64) -> Option<[f64; 2]> {
        if !self.opened.is_empty() {
            return self.laid().back_normal(y);
        }
        let (piece, f) = self.piece_at(y)?;
        Some(self.inward(piece.at(f).1))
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

    /// The model point of chart point `p` at `depth` behind the front (of
    /// the roll as it lies, mitcad#5722).
    pub fn point(&self, p: [f64; 2], depth: f64) -> [f64; 3] {
        if !self.opened.is_empty() {
            return self.laid().point(p, depth);
        }
        let Some((piece, f)) = self.piece_at(p[1]) else {
            return [f64::NAN; 3];
        };
        let (q, t) = piece.at(f);
        let n = self.inward(t);
        let q = [q[0] + depth * n[0], q[1] + depth * n[1]];
        if !self.path.is_empty() {
            return self
                .along_path(p[0], q)
                .map_or([f64::NAN; 3], |(_, point)| point);
        }
        let phi = p[0] / self.neutral_radius;
        self.placed(q, phi)
    }

    /// At chart point `p`: the front's point, the unit directions of the
    /// chart's x and y there, and the unit normal towards the back (of the
    /// roll as it lies, mitcad#5722).
    pub fn tangent(&self, p: [f64; 2]) -> Option<[[f64; 3]; 4]> {
        if !self.opened.is_empty() {
            return self.laid().tangent(p);
        }
        let (piece, f) = self.piece_at(p[1])?;
        let (q, t) = piece.at(f);
        let n = self.inward(t);
        if !self.path.is_empty() {
            let (frame, point) = self.along_path(p[0], q)?;
            let across = |v: [f64; 2]| add(scale(frame.lateral, v[0]), scale(self.axis, v[1]));
            return Some([point, frame.along, across(t), across(n)]);
        }
        let phi = p[0] / self.neutral_radius;
        let radial = self.radial(phi);
        let along = |v: [f64; 2]| add(scale(radial, v[0]), scale(self.axis, v[1]));
        Some([self.placed(q, phi), self.angular(phi), along(t), along(n)])
    }

    /// The chart point and the depth behind the front of a model point; none
    /// at the axis or outside the roll's angle (along a path, mitcad#5243:
    /// outside its runs; of the roll as it lies, mitcad#5722).
    pub fn coordinates(&self, point: [f64; 3]) -> Option<([f64; 2], f64)> {
        if !self.opened.is_empty() {
            return self.laid().coordinates(point);
        }
        if !self.path.is_empty() {
            // The run whose section the point lies nearest to the profile in.
            let frames = self.run_frames();
            let mut best: Option<(f64, [f64; 2], f64)> = None;
            for (run, frame) in self.path.iter().zip(&frames) {
                let Some((x, q)) = run.located(frame, self.axis, point) else {
                    continue;
                };
                let Some((distance, y, depth)) = self.on_profile(q) else {
                    continue;
                };
                if best.is_none_or(|(b, _, _)| distance < b) {
                    best = Some((distance, [x, y], depth));
                }
            }
            return best.map(|(_, chart, depth)| (chart, depth));
        }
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
        let (_, y, depth) = self.on_profile([r, h])?;
        Some(([phi.max(0.0) * self.neutral_radius, y], depth))
    }

    /// The profile's point nearest the section point `q`: its distance, its
    /// chart y and the depth of `q` behind the front.
    fn on_profile(&self, q: [f64; 2]) -> Option<(f64, f64, f64)> {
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
        best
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
            path: Vec::new(),
            opened: Vec::new(),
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

    /// Along a path (mitcad#5243): 100 along x, a quarter turn to the left
    /// of radius 200 about the z axis at (100, 200), then 50 along y. The
    /// section is one line from a = -10 to a = 10 at b = 0, the material
    /// behind it towards +b; the arc's neutral radius 205.
    #[test]
    fn chart_points_follow_the_path_and_come_back() {
        use std::f64::consts::FRAC_PI_2;
        let arc = FRAC_PI_2 * 205.0;
        let straight = |from: f64, to: f64| RolledRun {
            from,
            to,
            turn: 0.0,
            radius: 0.0,
            neutral_radius: 0.0,
            inside: 0.0,
            outside: 0.0,
            curve: String::new(),
        };
        let e = RolledEmbedding {
            centre: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radial_start: [0.0, 1.0, 0.0],
            angular_direction: [1.0, 0.0, 0.0],
            angle_extent: FRAC_PI_2,
            neutral_radius: 0.0,
            pieces: vec![RolledPiece {
                start: [-10.0, 0.0],
                end: [10.0, 0.0],
                centre: None,
                sweep: 0.0,
                from: 0.0,
                to: 20.0,
            }],
            material_left: true,
            k_factor: 0.5,
            path: vec![
                straight(0.0, 100.0),
                RolledRun {
                    from: 100.0,
                    to: 100.0 + arc,
                    turn: FRAC_PI_2,
                    radius: 200.0,
                    neutral_radius: 205.0,
                    inside: 190.0,
                    outside: 210.0,
                    curve: String::new(),
                },
                straight(100.0 + arc, 150.0 + arc),
            ],
            opened: Vec::new(),
        };
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);
        assert!((e.length() - (150.0 + arc)).abs() < 1e-9);
        // On the straight start: the section's a along +y.
        assert!(near(e.point([50.0, 15.0], 1.0), [50.0, 5.0, 1.0]));
        // Halfway round the arc, the section's origin at 200 from (100, 200)
        // towards (-1, -1)/√2 turned.
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let middle = e.point([100.0 + arc / 2.0, 10.0], 0.0);
        assert!(near(middle, [100.0 + 200.0 * s, 200.0 - 200.0 * s, 0.0]));
        // At the end of the arc the path runs along +y from (300, 200); the
        // section's a (the left) along -x.
        let end = e.point([100.0 + arc + 20.0, 0.0], 0.0);
        assert!(near(end, [310.0, 220.0, 0.0]), "{end:?}");
        // The tangent frame there: x along +y, y along -x, the back +z.
        let [o, x, y, f] = e.tangent([100.0 + arc + 20.0, 0.0]).unwrap();
        assert!(near(o, end) && near(x, [0.0, 1.0, 0.0]));
        assert!(near(y, [-1.0, 0.0, 0.0]) && near(f, [0.0, 0.0, 1.0]));
        // Every point comes back to its chart point and depth.
        for chart in [[50.0, 15.0], [100.0 + arc / 3.0, 4.0], [130.0 + arc, 18.0]] {
            let p = e.point(chart, 1.5);
            let (back, depth) = e.coordinates(p).unwrap();
            assert!((back[0] - chart[0]).abs() < 1e-9 && (back[1] - chart[1]).abs() < 1e-9);
            assert!((depth - 1.5).abs() < 1e-9);
        }
        // The path's arc opened (mitcad#5722, slot 0: the section has no
        // arc): the roll runs straight along +x, the section as it was.
        let opened = RolledEmbedding {
            opened: vec![0],
            ..e.clone()
        };
        assert_eq!(opened.arcs(), vec![RolledArc::Path(1)]);
        let laid = opened.laid();
        assert!(laid.opened.is_empty() && laid.path.iter().all(|r| r.turn == 0.0));
        let x = 120.0 + arc;
        assert!(near(opened.point([x, 0.0], 0.0), [x, -10.0, 0.0]));
        let (back, depth) = opened.coordinates([x, 3.0, 1.0]).unwrap();
        assert!((back[0] - x).abs() < 1e-9 && (back[1] - 13.0).abs() < 1e-9);
        assert!((depth - 1.0).abs() < 1e-9);
        // Unopened, the roll lies as it was rolled.
        assert!(matches!(e.laid(), Cow::Borrowed(_)));
    }

    /// Arcs turned part of their way (mitcad#6759): as rolled at 1, laid
    /// straight at 0, and between them every arc as long as it develops,
    /// with no jump beside either end.
    #[test]
    fn arcs_turn_part_of_their_way() {
        use std::f64::consts::FRAC_PI_2;
        let arc = FRAC_PI_2 * 12.0;
        let piece = |start, end, centre, sweep, from, to| RolledPiece {
            start,
            end,
            centre,
            sweep,
            from,
            to,
        };
        let e = RolledEmbedding {
            centre: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radial_start: [1.0, 0.0, 0.0],
            angular_direction: [0.0, 1.0, 0.0],
            angle_extent: FRAC_PI_2,
            neutral_radius: 51.0,
            pieces: vec![
                piece([50.0, 0.0], [50.0, 40.0], None, 0.0, 0.0, 40.0),
                piece(
                    [50.0, 40.0],
                    [60.0, 50.0],
                    Some([60.0, 40.0]),
                    -FRAC_PI_2,
                    40.0,
                    40.0 + arc,
                ),
                piece(
                    [60.0, 50.0],
                    [80.0, 50.0],
                    None,
                    0.0,
                    40.0 + arc,
                    60.0 + arc,
                ),
            ],
            material_left: false,
            k_factor: 0.5,
            path: Vec::new(),
            opened: Vec::new(),
        };
        let apart = |a: &RolledEmbedding, b: &RolledEmbedding| {
            let mut most = 0.0_f64;
            for x in [0.0, 30.0, 51.0 * FRAC_PI_2] {
                for y in [0.0, 25.0, 41.0, 50.0, 60.0 + arc] {
                    for depth in [0.0, 1.0] {
                        let (p, q) = (a.point([x, y], depth), b.point([x, y], depth));
                        most = most.max(mitcad_vec3::distance(p, q));
                    }
                }
            }
            most
        };
        assert!(apart(&e.partly(&[1.0, 1.0]), &e) < 1e-9);
        let laid = RolledEmbedding {
            opened: vec![0, 1],
            ..e.clone()
        };
        assert!(apart(&e.partly(&[0.0, 0.0]), &laid) < 1e-9);
        assert!(apart(&e.partly(&[1.0 - 1e-9, 1.0 - 1e-9]), &e) < 1e-6);
        assert!(apart(&e.partly(&[2e-6, 2e-6]), &laid) < 1e-2);
        // Half way: the section's end turned 45 degrees, its arc 12 π/2
        // long at the neutral radius 24 (the front 2 inside it).
        let half = e.partly(&[0.5, 1.0]);
        let bent = &half.pieces[1];
        assert!((bent.sweep + FRAC_PI_2 / 2.0).abs() < 1e-12);
        assert!((bent.radius().unwrap() - 22.0).abs() < 1e-9);
        let [_, _, across, _] = half.tangent([0.0, 50.0 + arc]).unwrap();
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert!((across[0] - s).abs() < 1e-9 && (across[2] - s).abs() < 1e-9);
        // An arc an Unfold opened stays straight.
        let opened = RolledEmbedding {
            opened: vec![0],
            ..e.clone()
        };
        assert!(apart(&opened.partly(&[1.0, 1.0]), &opened) < 1e-9);
    }

    /// The line and quarter arc of [`chart_points_go_round_and_come_back`]
    /// with its arcs opened (mitcad#5722): the section's arc (slot 0) laid
    /// along the line it starts along, 12 π/2 long; the turn (slot 1) laid
    /// straight along the direction it turned towards.
    #[test]
    fn opened_arcs_lie_straight() {
        use std::f64::consts::FRAC_PI_2;
        let arc = FRAC_PI_2 * 12.0;
        let e = RolledEmbedding {
            centre: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radial_start: [1.0, 0.0, 0.0],
            angular_direction: [0.0, 1.0, 0.0],
            angle_extent: FRAC_PI_2,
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
                    sweep: -FRAC_PI_2,
                    from: 40.0,
                    to: 40.0 + arc,
                },
            ],
            material_left: false,
            k_factor: 0.5,
            path: Vec::new(),
            opened: Vec::new(),
        };
        assert_eq!(e.arcs(), vec![RolledArc::Section(1), RolledArc::Turn]);
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);
        // The section's arc straight: on up the axis from (50, 40).
        let section = RolledEmbedding {
            opened: vec![0],
            ..e.clone()
        };
        let laid = section.laid();
        assert!(laid.pieces[1].centre.is_none());
        assert!((laid.pieces[1].end[0] - 50.0).abs() < 1e-9);
        assert!((laid.pieces[1].end[1] - (40.0 + arc)).abs() < 1e-9);
        assert!(near(
            section.point([0.0, 40.0 + arc / 2.0], 0.0),
            [50.0, 0.0, 40.0 + arc / 2.0]
        ));
        // Still turned a quarter turn about the axis.
        let p = section.point([51.0 * FRAC_PI_2, 40.0 + arc], 0.0);
        assert!(near(p, [0.0, 50.0, 40.0 + arc]), "{p:?}");
        let (chart, depth) = section.coordinates(p).unwrap();
        assert!((chart[0] - 51.0 * FRAC_PI_2).abs() < 1e-9);
        assert!((chart[1] - (40.0 + arc)).abs() < 1e-9 && depth.abs() < 1e-9);
        // The turn straight: along +y from the plane it started in, 51 π/2
        // long.
        let turn = RolledEmbedding {
            opened: vec![1],
            ..e.clone()
        };
        let laid = turn.laid();
        assert_eq!(laid.path.len(), 1);
        assert!((laid.length() - 51.0 * FRAC_PI_2).abs() < 1e-9);
        let q = turn.point([51.0 * FRAC_PI_2 / 2.0, 20.0], 1.0);
        assert!(near(q, [51.0, 51.0 * FRAC_PI_2 / 2.0, 20.0]), "{q:?}");
        let (chart, depth) = turn.coordinates(q).unwrap();
        assert!((chart[0] - 51.0 * FRAC_PI_2 / 2.0).abs() < 1e-9);
        assert!((chart[1] - 20.0).abs() < 1e-9 && (depth - 1.0).abs() < 1e-9);
        // Both: the arc's piece a line, the roll straight.
        let both = RolledEmbedding {
            opened: vec![0, 1],
            ..e
        };
        let r = both.point([10.0, 40.0 + arc], 0.0);
        assert!(near(r, [50.0, 10.0, 40.0 + arc]), "{r:?}");
    }
}
