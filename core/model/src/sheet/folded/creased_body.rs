// SPDX-License-Identifier: MIT
//! The solid of a sheet folded along a curved line (mitcad#6787), face by
//! face with the edges the faces share ([`ExactBodySpec`]).
//!
//! - **Sides.** Each side of the crease is cut along the rulings where the
//!   line's pieces meet into cells: planes over straight pieces, cones over
//!   arcs. Its two surfaces lie half the thickness from the middle and end
//!   on the crease, the inner one short of the drawn line by the joint's
//!   reach, the outer one as far past it. Over each cell the surfaces are
//!   the blank's material between the crease and the rulings.
//! - **Walls.** Along every edge of the blank the wall stands square to the
//!   sheet: a plane, a cylinder or a cone where the edge is straight or
//!   round there, else ruled between the two surfaces' edges.
//! - **The joint.** Where an edge crosses the crease, its two walls end on
//!   the joint, the wall over the crease (a plane, or a cylinder over an
//!   arc). They end there in one line when the edge crosses the line square
//!   to it or evenly on both sides. At a slant the two ends part: one side's
//!   material then reaches further along the joint than the other's, and the
//!   strip between is a face of the joint, on one side above the middle of
//!   the sheet and on the other below it.
//!
//! Names keep to what is drawn: a cell's surfaces and walls are the panel's
//! (`F1:sheet_front(0)`), numbered by the sketch curve its cell folds along
//! and its side.

use super::creased::Refusal;
use super::creased_blank::{Along, Blank, Crossing, RimKind, SAME, area};
use super::*;
use crate::exact_body::{
    ExactBodySpec, ExactCurve, ExactCurve2, ExactEdge, ExactFace, ExactSurface, ExactUse,
};
use crate::topo::{FaceName, RoleKey};
use mitcad_vec3::{Vec3, add_scaled, cross, distance, dot, scale, sub, vec2};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};

type P2 = [f64; 2];

/// Corners this near are one (mm); two ends of an edge's walls on the joint
/// that part by no more are one line.
const MERGE: f64 = 1.5e-6;
/// How far a fitted edge may lie from its exact place (mm).
const FIT: f64 = 2e-8;
/// How far the kernel may find an edge off its vertices and faces (mm).
const TOLERANCE_OF_BODY: f64 = 4e-6;
/// Ends of stretches of the blank's boundary this near are one node (mm).
const NODE: f64 = 5e-6;

/// Where an edge of the solid runs, by its share `w` from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Path {
    /// An edge of the blank on the surface at `h`.
    Rim { rim: usize, tau: [f64; 2], h: f64 },
    /// Along a ruling, on the surface at `h`.
    Ruling { s: f64, d: [f64; 2], h: f64 },
    /// The crease of the surfaces at `h`.
    Crease { s: [f64; 2], h: f64 },
    /// Square through the sheet.
    Normal { s: f64, d: f64, h: [f64; 2] },
    /// An end of a wall on the joint: `sides` the walls' (both where they
    /// end in one line).
    Joint {
        crossing: usize,
        sides: [bool; 2],
        h: [f64; 2],
    },
}

/// A place on a side of the sheet and how it moves with `w`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    s: f64,
    d: f64,
    h: f64,
    ds: f64,
    dd: f64,
    dh: f64,
    tau: f64,
    dtau: f64,
}

/// An edge of a face, with its way round it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    edge: usize,
    reversed: bool,
}

/// A stretch of a surface's boundary in the chart, the material on its
/// left.
struct Part {
    run: Run,
    points: Vec<P2>,
}

/// An edge of the blank on one surface of a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rail {
    left: bool,
    inner: bool,
    cell: usize,
    rim: usize,
    tau: [f64; 2],
    run: Run,
}

/// The ends of the walls of one crossing on the joint.
struct JointEnds {
    /// Heights the ends are cut at, rising.
    knots: Vec<f64>,
    /// Whether the two walls end in one line.
    one: bool,
    /// Knots where the two lines meet.
    meets: Vec<bool>,
}

/// Which side of the crease: 0 the left, 1 the right.
fn index(left: bool) -> usize {
    usize::from(!left)
}

fn sign(left: bool) -> f64 {
    if left { 1.0 } else { -1.0 }
}

/// Cubic pieces through `f` from `first` to `last`, cut at `breaks`, that
/// stay within [`FIT`] of it by `off`.
#[allow(clippy::type_complexity)]
fn fitted<const N: usize>(
    f: &dyn Fn(f64) -> ([f64; N], [f64; N]),
    range: [f64; 2],
    breaks: &[f64],
    off: &dyn Fn(f64, [f64; N]) -> f64,
) -> Result<(Vec<f64>, Vec<[f64; N]>, Vec<[f64; N]>), Refusal> {
    let mut stations = vec![range[0]];
    let mut knots = vec![range[0]];
    knots.extend(breaks.iter().copied().filter(|b| {
        let margin = 1e-9 * (range[1] - range[0]);
        *b > range[0] + margin && *b < range[1] - margin
    }));
    knots.push(range[1]);
    for w in knots.windows(2) {
        for i in 1..=4 {
            stations.push(w[0] + (w[1] - w[0]) * f64::from(i) / 4.0);
        }
    }
    for _ in 0..14 {
        let values: Vec<_> = stations.iter().map(|t| f(*t)).collect();
        let points: Vec<[f64; N]> = values.iter().map(|v| v.0).collect();
        let tangents: Vec<[f64; N]> = values.iter().map(|v| v.1).collect();
        let mut next = vec![stations[0]];
        let mut fits = true;
        for w in stations.windows(2) {
            let close = [0.25, 0.5, 0.75].iter().all(|q| {
                let t = w[0] + (w[1] - w[0]) * q;
                let at = crate::exact_body::cubic_at(&stations, &points, &tangents, t).0;
                off(t, at) <= FIT
            });
            if !close {
                fits = false;
                next.push((w[0] + w[1]) / 2.0);
            }
            next.push(w[1]);
        }
        if fits {
            return Ok((stations, points, tangents));
        }
        if next.len() > 20_000 {
            break;
        }
        stations = next;
    }
    Err(Refusal::plain(
        "An edge of the sheet is too uneven to be folded exactly: simplify it.",
    ))
}

/// The solid of `blank`, its faces the panel's.
pub(super) fn body(blank: &Blank<'_>, panel: PanelId) -> Result<ExactBodySpec, Refusal> {
    let mut maker = Maker {
        blank,
        e: blank.e,
        f: &blank.folded,
        panel,
        half: blank.e.thickness / 2.0,
        spec: ExactBodySpec {
            tolerance: TOLERANCE_OF_BODY,
            ..ExactBodySpec::default()
        },
        paths: Vec::new(),
        cells: Vec::new(),
        known: BTreeMap::new(),
        rails: Vec::new(),
        ends: Vec::new(),
        joint_edges: Vec::new(),
        names: Vec::new(),
    };
    maker.joints()?;
    maker.surfaces()?;
    maker.walls()?;
    maker.joint_faces()?;
    maker.number_names();
    let spec = maker.spec;
    // What the kernel would refuse is found here, where it can be told.
    let off = spec.deviation();
    if !spec.closed() || off.is_nan() || off > spec.tolerance {
        return Err(Refusal::plain(
            "The sheet cannot be folded along this line: two of its edges, holes or the ends of \
             the line's arcs lie too near each other at the line. Move them a little apart.",
        )
        .detailed(format!(
            "the folded sheet's faces do not close (closed {}, an edge {off} mm off)",
            spec.closed()
        )));
    }
    Ok(spec)
}

struct Maker<'a> {
    blank: &'a Blank<'a>,
    e: &'a CreasedEmbedding,
    f: &'a FoldedCrease,
    panel: PanelId,
    /// Half the thickness.
    half: f64,
    spec: ExactBodySpec,
    /// Each edge's way and the cell and side it lies on.
    paths: Vec<Path>,
    cells: Vec<(usize, bool)>,
    /// The edges between two vertices that several faces look for: by the
    /// vertices and whether the edge is a crease's.
    known: BTreeMap<(usize, usize, bool), usize>,
    rails: Vec<Rail>,
    ends: Vec<JointEnds>,
    /// For each crossing, side and stretch between its knots the edge.
    joint_edges: Vec<[Vec<usize>; 2]>,
    names: Vec<FaceName>,
}

impl Maker<'_> {
    /// The height of the inner or the outer surface above the middle.
    fn height(&self, inner: bool) -> f64 {
        if inner { self.half } else { -self.half }
    }

    /// The chart distance at which a side's surface at `h` meets the crease.
    fn level(&self, left: bool, h: f64) -> f64 {
        sign(left) * h * self.f.half.tan()
    }

    fn vertex(&mut self, p: Vec3) -> usize {
        if let Some(found) = self
            .spec
            .vertices
            .iter()
            .position(|v| distance(*v, p) <= MERGE)
        {
            return found;
        }
        self.spec.vertices.push(p);
        self.spec.vertices.len() - 1
    }

    /// Where `path` of the cell `cell` on a side is at the share `w`.
    fn place(&self, path: Path, cell: usize, left: bool, w: f64) -> Place {
        let mut at = Place {
            s: 0.0,
            d: 0.0,
            h: 0.0,
            ds: 0.0,
            dd: 0.0,
            dh: 0.0,
            tau: 0.0,
            dtau: 0.0,
        };
        let run = |v: [f64; 2]| (v[0] + (v[1] - v[0]) * w, v[1] - v[0]);
        match path {
            Path::Rim { rim, tau, h } => {
                (at.tau, at.dtau) = run(tau);
                let foot = self.blank.foot(rim, at.tau);
                (at.s, at.d, at.h) = (foot.s, foot.d, h);
                let (ds, dd) = self.blank.ways(rim, at.tau, at.s, at.d, cell);
                (at.ds, at.dd) = (ds * at.dtau, dd * at.dtau);
            }
            Path::Ruling { s, d, h } => {
                (at.d, at.dd) = run(d);
                (at.s, at.h) = (s, h);
            }
            Path::Crease { s, h } => {
                (at.s, at.ds) = run(s);
                (at.d, at.h) = (self.level(left, h), h);
            }
            Path::Normal { s, d, h } => {
                (at.h, at.dh) = run(h);
                (at.s, at.d) = (s, d);
            }
            Path::Joint { crossing, sides, h } => {
                (at.h, at.dh) = run(h);
                let along = self.joint_at(crossing, left, at.h);
                at.d = self.level(left, at.h);
                at.dd = self.level(left, at.dh);
                (at.tau, at.dtau) = (along.tau, along.dtau * at.dd);
                (at.s, at.ds) = (along.s, along.ds * at.dd);
                if sides[0] && sides[1] {
                    // One line for both walls: the middle of the two.
                    let other = self.joint_at(crossing, !left, at.h);
                    at.s = (at.s + other.s) / 2.0;
                    at.ds = (at.ds - other.ds * at.dd) / 2.0;
                }
            }
        }
        at
    }

    /// Where a crossing's wall on a side ends on the joint at `h`.
    fn joint_at(&self, crossing: usize, left: bool, h: f64) -> Along {
        self.blank
            .along(&self.blank.crossings[crossing], self.level(left, h))
    }

    fn point(&self, path: Path, cell: usize, left: bool, w: f64) -> Vec3 {
        let p = self.place(path, cell, left, w);
        self.space(path, cell, left, p).0
    }

    /// A place in space and how it moves with `w`.
    fn space(&self, path: Path, cell: usize, left: bool, p: Place) -> (Vec3, Vec3) {
        let f = self.f;
        if matches!(path, Path::Joint { .. } | Path::Crease { .. }) {
            // On the wall over the crease, the same from both sides.
            let cos = f.half.cos();
            return (
                f.crease(cell, p.s, p.h / cos),
                add_scaled(scale(f.along(cell, p.s), p.ds), f.up, p.dh / cos),
            );
        }
        let side = sign(left);
        (
            f.point(cell, side, p.s, p.d, p.h),
            f.velocity(cell, side, p.s, p.d, p.h, p.ds, p.dd, p.dh),
        )
    }

    /// The edge along `path`, once: from the vertex at `w` 0 to the one at 1.
    fn edge(&mut self, path: Path, cell: usize, left: bool) -> Result<Run, Refusal> {
        let ends = [0.0, 1.0].map(|w| self.point(path, cell, left, w));
        let vertices = ends.map(|p| self.vertex(p));
        let shared = !matches!(path, Path::Rim { .. } | Path::Joint { .. });
        let crease = matches!(path, Path::Crease { .. });
        if shared {
            for (a, b, reversed) in [
                (vertices[0], vertices[1], false),
                (vertices[1], vertices[0], true),
            ] {
                if let Some(edge) = self.known.get(&(a, b, crease)) {
                    return Ok(Run {
                        edge: *edge,
                        reversed,
                    });
                }
            }
        }
        let (curve, first, last) = self.curve(path, cell, left)?;
        self.spec.edges.push(ExactEdge {
            curve,
            first,
            last,
            vertices,
        });
        self.paths.push(path);
        self.cells.push((cell, left));
        let edge = self.spec.edges.len() - 1;
        if shared {
            self.known.insert((vertices[0], vertices[1], crease), edge);
        }
        Ok(Run {
            edge,
            reversed: false,
        })
    }

    /// Whether an edge of the blank is a straight line or a circle's arc on
    /// its cell: straight on a plane and along a ruling, round about a
    /// circle's centre on a plane and about the arc's own on a cone.
    fn shape(&self, rim: usize, tau: [f64; 2], cell: usize) -> RimKind {
        let r = &self.blank.rims[rim];
        let piece = &self.e.pieces[cell];
        match (r.kind, piece.centre()) {
            (RimKind::Line, None) => RimKind::Line,
            (RimKind::Circle { centre }, None) => RimKind::Circle { centre },
            (RimKind::Line, Some(_)) => {
                let s = tau.map(|t| self.blank.foot(rim, t).s);
                if (s[0] - s[1]).abs() <= 1e-9 {
                    RimKind::Line
                } else {
                    RimKind::Other
                }
            }
            (RimKind::Circle { centre }, Some(own)) if vec2::distance(centre, own) <= 1e-9 => {
                RimKind::Circle { centre }
            }
            _ => RimKind::Other,
        }
    }

    /// The space curve of `path` and its parameters at both ends.
    fn curve(
        &self,
        path: Path,
        cell: usize,
        left: bool,
    ) -> Result<(ExactCurve, f64, f64), Refusal> {
        let place = |w: f64| self.space(path, cell, left, self.place(path, cell, left, w));
        let (from, along) = place(0.0);
        let line = || {
            let to = place(1.0).0;
            let length = distance(from, to);
            (
                ExactCurve::Line {
                    origin: from,
                    direction: scale(sub(to, from), 1.0 / length),
                },
                0.0,
                length,
            )
        };
        let arc = |centre: Vec3, turn: f64| {
            let out = sub(from, centre);
            let radius = mitcad_vec3::norm(out);
            let x_axis = scale(out, 1.0 / radius);
            let ahead = scale(along, 1.0 / mitcad_vec3::norm(along));
            (
                ExactCurve::Circle {
                    centre,
                    normal: cross(x_axis, ahead),
                    x_axis,
                    radius,
                },
                0.0,
                turn.abs(),
            )
        };
        let curvature = self.f.pieces[cell].curvature;
        Ok(match path {
            Path::Ruling { .. } | Path::Normal { .. } => line(),
            Path::Crease { s, h } => {
                if curvature == 0.0 {
                    line()
                } else {
                    arc(
                        self.axis_at(cell, h / self.f.half.cos()),
                        curvature * (s[1] - s[0]),
                    )
                }
            }
            Path::Rim { rim, tau, h } => match self.shape(rim, tau, cell) {
                RimKind::Line => line(),
                RimKind::Circle { centre } => {
                    let r = &self.blank.rims[rim];
                    if curvature == 0.0 {
                        arc(
                            self.flat_point(cell, left, centre, h),
                            r.turn() * (tau[1] - tau[0]),
                        )
                    } else {
                        let height = dot(sub(from, self.f.origin), self.f.up);
                        let a = self.blank.foot(rim, tau[0]).s;
                        let b = self.blank.foot(rim, tau[1]).s;
                        arc(self.axis_at(cell, height), curvature * (b - a))
                    }
                }
                RimKind::Other => {
                    let breaks: Vec<f64> = self.breaks(rim, tau);
                    let (params, points, tangents) =
                        fitted(&place, [0.0, 1.0], &breaks, &|w, p| distance(place(w).0, p))?;
                    (
                        ExactCurve::Cubic {
                            params,
                            points,
                            tangents,
                        },
                        0.0,
                        1.0,
                    )
                }
            },
            Path::Joint { .. } => {
                let s = [0.0, 0.25, 0.5, 0.75, 1.0].map(|w| self.place(path, cell, left, w).s);
                if s.iter().all(|v| (v - s[0]).abs() <= 1e-9) {
                    line()
                } else {
                    let (params, points, tangents) =
                        fitted(&place, [0.0, 1.0], &[], &|w, p| distance(place(w).0, p))?;
                    (
                        ExactCurve::Cubic {
                            params,
                            points,
                            tangents,
                        },
                        0.0,
                        1.0,
                    )
                }
            }
        })
    }

    /// Where between 0 and 1 a stretch of a rim is less smooth.
    fn breaks(&self, rim: usize, tau: [f64; 2]) -> Vec<f64> {
        self.blank.rims[rim]
            .knots
            .iter()
            .map(|k| (k - tau[0]) / (tau[1] - tau[0]))
            .collect()
    }

    /// The point of a straight piece's side at the chart point `p`, wherever
    /// it lies.
    fn flat_point(&self, cell: usize, left: bool, p: P2, h: f64) -> Vec3 {
        let piece = &self.e.pieces[cell];
        let (sin, cos) = piece.heading.sin_cos();
        let v = vec2::sub(p, piece.start);
        self.f.point(
            cell,
            sign(left),
            piece.from + v[0] * cos + v[1] * sin,
            v[1] * cos - v[0] * sin,
            h,
        )
    }

    /// The point of an arc's axis `height` above the crease's plane.
    fn axis_at(&self, cell: usize, height: f64) -> Vec3 {
        let centre = self.f.pieces[cell].centre().unwrap_or([f64::NAN; 2]);
        let p = add_scaled(self.f.origin, self.f.x, centre[0]);
        let p = add_scaled(p, self.f.y, centre[1]);
        add_scaled(p, self.f.up, height)
    }

    /// From an arc's axis to the sheet at `s`.
    fn radial(&self, cell: usize, s: f64) -> Vec3 {
        let bends = self.f.pieces[cell].curvature.signum();
        scale(self.f.left(cell, s), -bends)
    }

    /// The angle about the crease plane's normal from `from` to `s`.
    fn turned(&self, cell: usize, from: f64, s: f64) -> f64 {
        self.f.handed() * self.f.pieces[cell].curvature * (s - from)
    }

    /// The ends of the walls on the joint, crossing by crossing.
    fn joints(&mut self) -> Result<(), Refusal> {
        const LOOKS: u32 = 64;
        let tan = self.f.half.tan();
        for c in 0..self.blank.crossings.len() {
            let crossing = &self.blank.crossings[c];
            // How far the two ends lie apart along the crease.
            let apart = |h: f64| self.joint_at(c, true, h).s - self.joint_at(c, false, h).s;
            let looks: Vec<f64> = (0..=LOOKS)
                .map(|i| self.half * f64::from(i) / f64::from(LOOKS))
                .collect();
            let gaps: Vec<f64> = looks.iter().map(|h| apart(*h)).collect();
            let one = gaps.iter().all(|g| g.abs() <= MERGE);
            // Both lines pass through the middle of the sheet over the
            // line; they are each other's mirror image in it.
            let mut meets = vec![0.0];
            if !one {
                for i in 1..looks.len() - 1 {
                    if (gaps[i] > 0.0) != (gaps[i + 1] > 0.0) {
                        let (mut a, mut b) = (looks[i], looks[i + 1]);
                        for _ in 0..60 {
                            let m = (a + b) / 2.0;
                            if (apart(m) > 0.0) == (gaps[i] > 0.0) {
                                a = m;
                            } else {
                                b = m;
                            }
                        }
                        meets.push((a + b) / 2.0);
                    }
                }
                if gaps[gaps.len() - 1].abs() <= MERGE {
                    meets.retain(|m| *m < looks[looks.len() - 2]);
                    meets.push(self.half);
                }
            }
            let mirrored: Vec<f64> = meets.iter().map(|m| -m).collect();
            meets.extend(mirrored);
            let mut knots = meets.clone();
            knots.extend([-self.half, self.half]);
            // An edge's corner over the joint cuts both ends.
            for part in &crossing.parts[1..] {
                knots.extend([part.d[0] / tan, -part.d[0] / tan]);
            }
            knots.sort_by(f64::total_cmp);
            knots.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
            let meets = knots
                .iter()
                .map(|k| meets.iter().any(|m| (m - k).abs() <= 1e-9))
                .collect();
            let cell = crossing.cell;
            let mut edges = [Vec::new(), Vec::new()];
            for h in knots.windows(2) {
                let h = [h[0], h[1]];
                for left in [true, false] {
                    if one && !left {
                        let same = edges[0][edges[1].len()];
                        edges[1].push(same);
                        continue;
                    }
                    let path = Path::Joint {
                        crossing: c,
                        sides: if one { [true; 2] } else { [left, !left] },
                        h,
                    };
                    let edge = self.edge(path, cell, left)?.edge;
                    edges[index(left)].push(edge);
                }
            }
            self.ends.push(JointEnds { knots, one, meets });
            self.joint_edges.push(edges);
        }
        Ok(())
    }

    /// The two surfaces of every cell of both sides.
    fn surfaces(&mut self) -> Result<(), Refusal> {
        for inner in [true, false] {
            let h = self.height(inner);
            // The stretches of this surface's crease on each side; both
            // sides' are cut where either's end.
            let mut stretches: [Vec<Vec<[f64; 2]>>; 2] = [Vec::new(), Vec::new()];
            for left in [true, false] {
                for cell in 0..self.e.pieces.len() {
                    let found = self.on_crease(cell, left, inner);
                    stretches[index(left)].push(found);
                }
            }
            let mut marks: Vec<f64> = stretches
                .iter()
                .flatten()
                .flatten()
                .flatten()
                .copied()
                .collect();
            marks.sort_by(f64::total_cmp);
            marks.dedup_by(|a, b| (*a - *b).abs() <= MERGE);
            for left in [true, false] {
                for (cell, along) in stretches[index(left)].iter().enumerate() {
                    let mut parts = self.rail_parts(cell, left, inner)?;
                    for on in along {
                        let cut: Vec<f64> = marks
                            .iter()
                            .copied()
                            .filter(|m| *m >= on[0] - MERGE && *m <= on[1] + MERGE)
                            .collect();
                        for s in cut.windows(2) {
                            // The left side runs with the crease, the right
                            // against it.
                            let path = Path::Crease { s: [s[0], s[1]], h };
                            parts.push(self.part(path, cell, left, !left)?);
                        }
                    }
                    self.ruling_parts(cell, left, inner, &mut parts)?;
                    self.cell_faces(cell, left, inner, parts)?;
                }
            }
        }
        Ok(())
    }

    /// `path` as a stretch of a surface's boundary.
    fn part(
        &mut self,
        path: Path,
        cell: usize,
        left: bool,
        backwards: bool,
    ) -> Result<Part, Refusal> {
        let run = self.edge(path, cell, left)?;
        let mut points = self.chart_points(path, cell, left);
        if backwards {
            points.reverse();
        }
        Ok(Part {
            run: Run {
                edge: run.edge,
                reversed: run.reversed != backwards,
            },
            points,
        })
    }

    fn chart_points(&self, path: Path, cell: usize, left: bool) -> Vec<P2> {
        const STEPS: u32 = 32;
        (0..=STEPS)
            .map(|i| {
                let w = f64::from(i) / f64::from(STEPS);
                if let Path::Rim { rim, tau, .. } = path {
                    return self.blank.rims[rim].point(tau[0] + (tau[1] - tau[0]) * w);
                }
                let p = self.place(path, cell, left, w);
                let piece = &self.e.pieces[cell];
                let (sin, cos) = piece.heading_at(p.s).sin_cos();
                let [x, y] = piece.point(p.s);
                [x - p.d * sin, y + p.d * cos]
            })
            .collect()
    }

    /// The stretches of the blank's edges on a side's surface within a
    /// cell: cut where the surface ends on the crease and at the rulings
    /// between cells.
    fn rail_stretches(&self, left: bool, inner: bool) -> Vec<(usize, usize, [f64; 2])> {
        let level = self.level(left, self.height(inner));
        let mut out = Vec::new();
        for rim in 0..self.blank.rims.len() {
            let mut cuts = self.blank.roots(rim, &|f| f.d - level);
            for piece in &self.e.pieces[1..] {
                cuts.extend(self.blank.roots(rim, &|f| f.s - piece.from));
            }
            for tau in self.blank.stretches(rim, cuts) {
                let beside = self.blank.beside(rim, (tau[0] + tau[1]) / 2.0);
                if sign(left) * (beside.d - level) > 0.0 {
                    out.push((self.e.piece_at(beside.s), rim, tau));
                }
            }
        }
        out
    }

    fn rail_parts(&mut self, cell: usize, left: bool, inner: bool) -> Result<Vec<Part>, Refusal> {
        let h = self.height(inner);
        let mut parts = Vec::new();
        for (on, rim, tau) in self.rail_stretches(left, inner) {
            if on != cell {
                continue;
            }
            let part = self.part(Path::Rim { rim, tau, h }, cell, left, false)?;
            self.rails.push(Rail {
                left,
                inner,
                cell,
                rim,
                tau,
                run: part.run,
            });
            parts.push(part);
        }
        Ok(parts)
    }

    /// The ends of the stretches of the blank's edges on a side's surface.
    fn rail_ends(&self, left: bool, inner: bool) -> Vec<CreaseFoot> {
        self.rail_stretches(left, inner)
            .iter()
            .flat_map(|(_, rim, tau)| tau.map(|t| self.blank.foot(*rim, t)))
            .collect()
    }

    /// Where along the crease a side's surface reaches it within a cell.
    fn on_crease(&self, cell: usize, left: bool, inner: bool) -> Vec<[f64; 2]> {
        let level = self.level(left, self.height(inner));
        let window = self.e.window(cell);
        let mut at: Vec<f64> = self
            .rail_ends(left, inner)
            .iter()
            .filter(|f| (f.d - level).abs() <= SAME)
            .map(|f| f.s)
            .filter(|s| *s >= window[0] - SAME && *s <= window[1] + SAME)
            .collect();
        if cell > 0 {
            at.push(window[0]);
        }
        if cell + 1 < self.e.pieces.len() {
            at.push(window[1]);
        }
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() <= SAME);
        at.windows(2)
            .map(|w| [w[0], w[1]])
            .filter(|w| self.blank.material((w[0] + w[1]) / 2.0, level, true))
            .collect()
    }

    /// The stretches of the rulings at a cell's two ends.
    fn ruling_parts(
        &mut self,
        cell: usize,
        left: bool,
        inner: bool,
        parts: &mut Vec<Part>,
    ) -> Result<(), Refusal> {
        let h = self.height(inner);
        let level = self.level(left, h);
        let side = sign(left);
        let ends = self.rail_ends(left, inner);
        for (last, there) in [(false, cell > 0), (true, cell + 1 < self.e.pieces.len())] {
            if !there {
                continue;
            }
            let s = if last {
                self.e.pieces[cell].to
            } else {
                self.e.pieces[cell].from
            };
            // From the crease out.
            let mut at: Vec<f64> = ends
                .iter()
                .filter(|f| (f.s - s).abs() <= SAME)
                .map(|f| side * (f.d - level))
                .filter(|d| *d >= -SAME)
                .collect();
            at.push(0.0);
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() <= SAME);
            for w in at.windows(2) {
                let d = [level + side * w[0], level + side * w[1]];
                if !self.blank.material(s, (d[0] + d[1]) / 2.0, false) {
                    continue;
                }
                // The cell lies on the crease's side it comes from: at its
                // last ruling its boundary runs to the crease's left (`d`
                // growing), at its first against it.
                let backwards = last != left;
                parts.push(self.part(Path::Ruling { s, d, h }, cell, left, backwards)?);
            }
        }
        Ok(())
    }

    /// The faces the boundary stretches of a cell's surface enclose.
    fn cell_faces(
        &mut self,
        cell: usize,
        left: bool,
        inner: bool,
        parts: Vec<Part>,
    ) -> Result<(), Refusal> {
        let loops = joined(parts)?;
        let mut outer = Vec::new();
        let mut holes = Vec::new();
        for (runs, points) in loops {
            if area(&points) > 0.0 {
                outer.push((runs, points, Vec::new()));
            } else {
                holes.push((runs, points));
            }
        }
        for (runs, points) in holes {
            let at = outer
                .iter_mut()
                .find(|o| crate::sketch::geometry::polygon_contains(&o.1, points[0]))
                .ok_or_else(|| unsettled("a hole of the folded sheet lies on no face"))?;
            at.2.push(runs);
        }
        let front = inner == (self.f.inside > 0.0);
        let role = if front { "sheet_front" } else { "sheet_back" };
        let name = FaceName::new(
            self.panel.feature,
            role,
            Some(RoleKey::Index(self.panel.slot)),
        )
        .piece(self.number(cell, left));
        for (runs, _, inner_loops) in outer {
            let first = self.place(self.paths[runs[0].edge], cell, left, 0.5);
            let surface = self.surface(cell, left, self.height(inner), first.s);
            let out = scale(
                self.f.normal(cell, sign(left), first.s),
                if inner { 1.0 } else { -1.0 },
            );
            let loops: Vec<Vec<Run>> = std::iter::once(runs).chain(inner_loops).collect();
            self.face(name.clone(), surface, &loops, cell, left, None, out)?;
        }
        Ok(())
    }

    /// The number of a cell's faces: by the sketch curve it folds along and
    /// its side, so that it stays when the line gets another piece.
    fn number(&self, cell: usize, left: bool) -> u32 {
        self.e.pieces[cell]
            .curve
            .0
            .wrapping_mul(2)
            .wrapping_add(u32::from(!left))
    }

    /// The plane or cone of a cell's side at `h`, with the parameters of its
    /// places; `s` a place on it.
    fn surface(&self, cell: usize, left: bool, h: f64, s: f64) -> Sheeted {
        let f = self.f;
        let side = sign(left);
        let curvature = f.pieces[cell].curvature;
        if curvature == 0.0 {
            return Sheeted {
                surface: ExactSurface::Plane {
                    origin: f.point(cell, side, s, 0.0, h),
                    x_axis: f.along(cell, s),
                    y_axis: f.across(cell, side, s),
                },
                kind: Uv::Flat { s },
            };
        }
        // Outward from the arc's axis the side runs up or down it: the cone
        // grows along its axis.
        let bends = curvature.signum();
        let axis = -side * bends;
        let (sin, cos) = f.half.sin_cos();
        // The middle of the cell's rulings half a turn from the surface's
        // seam.
        let window = self.e.window(cell);
        let middle = if window[0].is_finite() && window[1].is_finite() {
            (window[0] + window[1]) / 2.0
        } else {
            s
        };
        Sheeted {
            surface: ExactSurface::Cone {
                origin: self.axis_at(cell, h * cos),
                axis: scale(f.up, axis),
                x_axis: scale(self.radial(cell, middle), -1.0),
                radius: 1.0 / curvature.abs() + bends * side * h * sin,
                half_angle: FRAC_PI_2 - f.half,
            },
            kind: Uv::Round {
                from: middle,
                start: PI,
                turn: axis,
                along: -bends,
            },
        }
    }

    /// The walls along the blank's edges.
    fn walls(&mut self) -> Result<(), Refusal> {
        let rails = self.rails.clone();
        for outer in rails.iter().filter(|r| !r.inner) {
            let within: Vec<([f64; 2], Run)> = rails
                .iter()
                .filter(|r| {
                    r.inner && (r.left, r.cell, r.rim) == (outer.left, outer.cell, outer.rim)
                })
                .filter_map(|r| {
                    [-1.0, 0.0, 1.0]
                        .iter()
                        .map(|k| r.tau.map(|t| t + k))
                        .find(|t| t[0] >= outer.tau[0] - 1e-7 && t[1] <= outer.tau[1] + 1e-7)
                        .map(|t| (t, r.run))
                })
                .collect();
            if within.len() > 1 {
                return Err(unsettled("an edge of the sheet comes back to the line"));
            }
            self.wall(outer, within.first().copied())?;
        }
        Ok(())
    }

    /// The wall over one stretch of an edge: along it on the outer surface,
    /// up at its end, back along the inner one and down.
    fn wall(&mut self, outer: &Rail, inner: Option<([f64; 2], Run)>) -> Result<(), Refusal> {
        let (cell, left, rim) = (outer.cell, outer.left, outer.rim);
        let tan = self.f.half.tan();
        // How high the wall reaches at an end of the stretch.
        let height = |tau: f64| {
            (sign(left) * self.blank.foot(rim, tau).d / tan).clamp(-self.half, self.half)
        };
        let [start, end] = outer.tau.map(height);
        let mut runs = vec![outer.run];
        let mut taus = vec![None];
        let least = SAME / tan;
        let mut up = |maker: &mut Self, tau: f64, to: f64, down: bool| -> Result<(), Refusal> {
            if to <= -maker.half + least {
                return Ok(());
            }
            let foot = maker.blank.foot(rim, tau);
            let path = Path::Normal {
                s: foot.s,
                d: foot.d,
                h: [-maker.half, to],
            };
            let run = maker.edge(path, cell, left)?;
            runs.push(Run {
                edge: run.edge,
                reversed: run.reversed != down,
            });
            taus.push(Some(tau));
            Ok(())
        };
        // (The closure holds the lists; the joint's edges are added after.)
        let full = self.half - least;
        up(
            self,
            outer.tau[1],
            if end > full { self.half } else { end },
            false,
        )?;
        let mut joint: Vec<(usize, bool)> = Vec::new();
        if inner.is_some() {
            if end <= full {
                joint = self.joint_runs(rim, outer.tau[1], left, [end, self.half])?;
            }
        } else if (end - start).abs() > least {
            let (low, high) = (end.min(start), end.max(start));
            let near = if end < start {
                outer.tau[1]
            } else {
                outer.tau[0]
            };
            joint = self.joint_runs(rim, near, left, [low, high])?;
            if end > start {
                joint.reverse();
                for run in &mut joint {
                    run.1 = !run.1;
                }
            }
        }
        for (edge, reversed) in joint {
            runs.push(Run { edge, reversed });
            taus.push(None);
        }
        if let Some((_, run)) = inner {
            runs.push(Run {
                edge: run.edge,
                reversed: !run.reversed,
            });
            taus.push(None);
            if start <= full {
                let mut down = self.joint_runs(rim, outer.tau[0], left, [start, self.half])?;
                down.reverse();
                for (edge, reversed) in down {
                    runs.push(Run {
                        edge,
                        reversed: !reversed,
                    });
                    taus.push(None);
                }
            }
        }
        let to = if start > full { self.half } else { start };
        if to > -self.half + least {
            let foot = self.blank.foot(rim, outer.tau[0]);
            let path = Path::Normal {
                s: foot.s,
                d: foot.d,
                h: [-self.half, to],
            };
            let run = self.edge(path, cell, left)?;
            runs.push(Run {
                edge: run.edge,
                reversed: !run.reversed,
            });
            taus.push(Some(outer.tau[0]));
        }
        let middle = (outer.tau[0] + outer.tau[1]) / 2.0;
        let surface = self.wall_surface(outer)?;
        // Outside is on the right of the edge.
        let foot = self.blank.foot(rim, middle);
        let slope = self.blank.rims[rim].slope(middle);
        let (sin, cos) = self.e.pieces[cell].heading_at(foot.s).sin_cos();
        let right = [slope[1], -slope[0]];
        let out = add_scaled(
            scale(self.f.along(cell, foot.s), right[0] * cos + right[1] * sin),
            self.f.across(cell, sign(left), foot.s),
            right[1] * cos - right[0] * sin,
        );
        let name: FaceName =
            super::super::pick::wall_name(self.panel, &self.blank.rims[rim].piece.curve)
                .parse()
                .map_err(|_| unsettled("an edge of the sheet has no name"))?;
        let name = name.piece(self.number(cell, left));
        let on = Wall {
            tau: outer.tau,
            at: taus,
        };
        self.face(name, surface, &[runs], cell, left, Some(&on), out)
    }

    /// The edges of a wall's end on the joint between two heights, rising:
    /// each and whether it runs down.
    fn joint_runs(
        &self,
        rim: usize,
        tau: f64,
        left: bool,
        heights: [f64; 2],
    ) -> Result<Vec<(usize, bool)>, Refusal> {
        let inside = |c: &Crossing| {
            c.parts.iter().any(|p| {
                p.rim == rim
                    && [-1.0, 0.0, 1.0]
                        .iter()
                        .any(|k| tau + k >= p.tau[0] - 1e-7 && tau + k <= p.tau[1] + 1e-7)
            })
        };
        let crossing = self
            .blank
            .crossings
            .iter()
            .position(inside)
            .ok_or_else(|| unsettled("a wall ends on the joint away from its crossings"))?;
        let knots = &self.ends[crossing].knots;
        let slack = 1e-6;
        Ok(knots
            .windows(2)
            .enumerate()
            .filter(|(_, h)| h[0] >= heights[0] - slack && h[1] <= heights[1] + slack)
            .map(|(i, _)| (self.joint_edges[crossing][index(left)][i], false))
            .collect())
    }

    /// The surface of the wall over a stretch of an edge.
    fn wall_surface(&self, rail: &Rail) -> Result<Sheeted, Refusal> {
        let (cell, left, rim, tau) = (rail.cell, rail.left, rail.rim, rail.tau);
        let f = self.f;
        let side = sign(left);
        let path = |h: f64| Path::Rim { rim, tau, h };
        let first = self.place(path(0.0), cell, left, 0.0);
        let (from, along) = self.space(path(0.0), cell, left, first);
        let normal = f.normal(cell, side, first.s);
        let curvature = f.pieces[cell].curvature;
        Ok(match self.shape(rim, tau, cell) {
            RimKind::Line => {
                let length = mitcad_vec3::norm(along);
                Sheeted {
                    surface: ExactSurface::Plane {
                        origin: from,
                        x_axis: scale(along, 1.0 / length),
                        y_axis: normal,
                    },
                    kind: Uv::Along {
                        from: tau[0],
                        scale: length / (tau[1] - tau[0]),
                        up: 1.0,
                    },
                }
            }
            RimKind::Circle { centre } if curvature == 0.0 => {
                let origin = self.flat_point(cell, left, centre, 0.0);
                let out = sub(from, origin);
                let radius = mitcad_vec3::norm(out);
                let x_axis = scale(out, 1.0 / radius);
                // Which way round the axis the edge runs.
                let way = dot(cross(x_axis, along), normal).signum();
                Sheeted {
                    surface: ExactSurface::Cylinder {
                        origin,
                        axis: normal,
                        x_axis,
                        radius,
                    },
                    kind: Uv::Along {
                        from: tau[0],
                        scale: way * self.blank.rims[rim].turn().abs(),
                        up: 1.0,
                    },
                }
            }
            RimKind::Circle { .. } => {
                let bends = curvature.signum();
                let grows = bends * side;
                let origin = self.axis_at(cell, dot(sub(from, f.origin), f.up));
                let out = sub(from, origin);
                let radius = mitcad_vec3::norm(out);
                let turned = {
                    let ends = tau.map(|t| self.blank.foot(rim, t).s);
                    grows * self.turned(cell, ends[0], ends[1])
                };
                Sheeted {
                    surface: ExactSurface::Cone {
                        origin,
                        axis: scale(f.up, grows),
                        x_axis: scale(out, 1.0 / radius),
                        radius,
                        half_angle: f.half,
                    },
                    kind: Uv::Along {
                        from: tau[0],
                        scale: turned / (tau[1] - tau[0]),
                        up: grows,
                    },
                }
            }
            RimKind::Other => {
                // Both rails at the same places along the edge.
                let rails = |w: f64| {
                    let mut value = [0.0; 6];
                    let mut slope = [0.0; 6];
                    for (k, h) in [-self.half, self.half].into_iter().enumerate() {
                        let at = self.place(path(h), cell, left, w);
                        let (p, v) = self.space(path(h), cell, left, at);
                        value[3 * k..3 * k + 3].copy_from_slice(&p);
                        slope[3 * k..3 * k + 3].copy_from_slice(&v);
                    }
                    (value, slope)
                };
                let halves = |v: &[f64; 6]| ([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
                let (params, points, tangents) =
                    fitted(&rails, [0.0, 1.0], &self.breaks(rim, tau), &|w, p| {
                        let ((a, b), (c, d)) = (halves(&rails(w).0), halves(&p));
                        distance(a, c).max(distance(b, d))
                    })?;
                Sheeted {
                    surface: ExactSurface::Ruled {
                        params,
                        points: [
                            points.iter().map(|p| halves(p).0).collect(),
                            points.iter().map(|p| halves(p).1).collect(),
                        ],
                        tangents: [
                            tangents.iter().map(|p| halves(p).0).collect(),
                            tangents.iter().map(|p| halves(p).1).collect(),
                        ],
                        first: -self.half,
                        last: self.half,
                    },
                    kind: Uv::Along {
                        from: tau[0],
                        scale: 1.0 / (tau[1] - tau[0]),
                        up: 1.0,
                    },
                }
            }
        })
    }

    /// The strips of the joint between the two walls' ends where an edge
    /// crosses the line at a slant.
    fn joint_faces(&mut self) -> Result<(), Refusal> {
        let mut count = 0;
        for c in 0..self.blank.crossings.len() {
            if self.ends[c].one {
                continue;
            }
            let cell = self.blank.crossings[c].cell;
            let knots = self.ends[c].knots.clone();
            // The knots the strips lie between: where the lines meet, and
            // the two surfaces.
            let last = knots.len() - 1;
            let stops: Vec<usize> = (0..=last)
                .filter(|k| self.ends[c].meets[*k] || *k == 0 || *k == last)
                .collect();
            for stop in stops.windows(2) {
                let (from, to) = (stop[0], stop[1]);
                let mut runs: Vec<Run> = (from..to)
                    .map(|k| Run {
                        edge: self.joint_edges[c][0][k],
                        reversed: false,
                    })
                    .collect();
                for (k, back) in [(to, false), (from, true)] {
                    if !self.ends[c].meets[k] {
                        let ends = [true, false].map(|left| self.joint_at(c, left, knots[k]).s);
                        let s = [ends[0].min(ends[1]), ends[0].max(ends[1])];
                        let run = self.edge(Path::Crease { s, h: knots[k] }, cell, true)?;
                        // At the top from the left wall's end to the right's,
                        // at the bottom back.
                        let falling = ends[1] < ends[0];
                        runs.push(Run {
                            edge: run.edge,
                            reversed: run.reversed != (falling != back),
                        });
                    }
                    if !back {
                        runs.extend((from..to).rev().map(|k| Run {
                            edge: self.joint_edges[c][1][k],
                            reversed: true,
                        }));
                    }
                }
                // The side whose material stands there: outside is on the
                // other.
                let h = (knots[from] + knots[to]) / 2.0;
                let s = (self.joint_at(c, true, h).s + self.joint_at(c, false, h).s) / 2.0;
                let there = [true, false]
                    .map(|left| self.blank.contains(self.e.chart(s, self.level(left, h))));
                if there[0] == there[1] {
                    return Err(unsettled("the joint's strip has material on both sides"));
                }
                let out = scale(self.f.left(cell, s), if there[0] { -1.0 } else { 1.0 });
                let surface = self.joint_surface(cell, s);
                let name = FaceName::new(self.e.fold, "sheet_crease", Some(RoleKey::Index(count)));
                count += 1;
                self.face(name, surface, &[runs], cell, true, None, out)?;
            }
        }
        Ok(())
    }

    /// The wall over the crease.
    fn joint_surface(&self, cell: usize, s: f64) -> Sheeted {
        let f = self.f;
        let up = 1.0 / f.half.cos();
        if f.pieces[cell].curvature == 0.0 {
            return Sheeted {
                surface: ExactSurface::Plane {
                    origin: f.crease(cell, s, 0.0),
                    x_axis: f.along(cell, s),
                    y_axis: f.up,
                },
                kind: Uv::Upright {
                    s,
                    up,
                    round: false,
                },
            };
        }
        Sheeted {
            surface: ExactSurface::Cylinder {
                origin: self.axis_at(cell, 0.0),
                axis: f.up,
                x_axis: self.radial(cell, s),
                radius: 1.0 / f.pieces[cell].curvature.abs(),
            },
            kind: Uv::Upright { s, up, round: true },
        }
    }

    /// The parameters of a place on a surface and how they move with `w`.
    /// `tau`: a wall's own place along its edge, for an edge that has none.
    fn uv(&self, kind: Uv, cell: usize, p: &Place, wall: Option<(&Wall, Option<f64>)>) -> (P2, P2) {
        match kind {
            Uv::Flat { s } => ([p.s - s, p.d], [p.ds, p.dd]),
            Uv::Round {
                from,
                start,
                turn,
                along,
            } => (
                [start + turn * self.turned(cell, from, p.s), along * p.d],
                [turn * self.turned(cell, 0.0, p.ds), along * p.dd],
            ),
            Uv::Upright { s, up, round } => {
                let u = if round {
                    (self.turned(cell, s, p.s), self.turned(cell, 0.0, p.ds))
                } else {
                    (p.s - s, p.ds)
                };
                ([u.0, up * p.h], [u.1, up * p.dh])
            }
            Uv::Along { from, scale, up } => {
                let (tau, dtau) = match wall {
                    Some((_, Some(at))) => (at, 0.0),
                    // A round hole's places a turn on or back.
                    Some((w, None)) => {
                        let middle = (w.tau[0] + w.tau[1]) / 2.0;
                        let reach = (w.tau[1] - w.tau[0]) / 2.0 + 1e-6;
                        let shift = [0.0, 1.0, -1.0]
                            .into_iter()
                            .find(|k| (p.tau + k - middle).abs() <= reach)
                            .unwrap_or(0.0);
                        (p.tau + shift, p.dtau)
                    }
                    None => (p.tau, p.dtau),
                };
                ([scale * (tau - from), up * p.h], [scale * dtau, up * p.dh])
            }
        }
    }

    /// A face with `loops`, each run either way: turned so that the face
    /// lies on their left, `out` pointing out of the solid.
    #[allow(clippy::too_many_arguments)]
    fn face(
        &mut self,
        name: FaceName,
        sheeted: Sheeted,
        loops: &[Vec<Run>],
        cell: usize,
        left: bool,
        wall: Option<&Wall>,
        out: Vec3,
    ) -> Result<(), Refusal> {
        const STEPS: u32 = 16;
        let Sheeted { surface, kind } = sheeted;
        let flat = matches!(surface, ExactSurface::Plane { .. });
        let mut made = Vec::new();
        let mut sample = [0.0; 2];
        for (l, runs) in loops.iter().enumerate() {
            let mut uses = Vec::new();
            let mut outline: Vec<P2> = Vec::new();
            for (k, run) in runs.iter().enumerate() {
                let path = self.paths[run.edge];
                let (own_cell, own_left) = self.cells[run.edge];
                // A shared line on the joint is read from this wall's side.
                let side = if matches!(path, Path::Joint { .. } | Path::Crease { .. }) {
                    left
                } else {
                    own_left
                };
                debug_assert!(own_cell == cell || !matches!(path, Path::Rim { .. }));
                let at = wall.map(|w| (w, w.at[k]));
                let uv = |w: f64| {
                    let mut p = self.place(path, cell, side, w);
                    if matches!(path, Path::Joint { sides, .. } if wall.is_none() && sides != [true; 2])
                    {
                        // On the joint itself: the line's own place.
                        p = self.place(path, cell, own_left, w);
                    }
                    self.uv(kind, cell, &p, at)
                };
                let mut points: Vec<P2> = (0..STEPS)
                    .map(|i| {
                        let w = f64::from(i) / f64::from(STEPS);
                        uv(if run.reversed { 1.0 - w } else { w }).0
                    })
                    .collect();
                if l == 0 && k == 0 {
                    sample = uv(0.5).0;
                }
                outline.append(&mut points);
                let edge = &self.spec.edges[run.edge];
                let curve = if flat {
                    None
                } else {
                    let (first, last) = (edge.first, edge.last);
                    Some(self.on_surface(&uv, &surface, path, [first, last])?)
                };
                uses.push(ExactUse {
                    edge: run.edge,
                    reversed: run.reversed,
                    curve,
                });
            }
            // The first loop is the outside: counter-clockwise; the holes
            // the other way.
            if (area(&outline) > 0.0) != (l == 0) {
                uses.reverse();
                for used in &mut uses {
                    used.reversed = !used.reversed;
                }
            }
            made.push(uses);
        }
        let reversed = dot(surface.normal(sample), out) < 0.0;
        self.names.push(name.clone());
        self.spec.faces.push(ExactFace {
            name,
            surface,
            loops: made,
            reversed,
        });
        Ok(())
    }

    /// An edge on a curved surface, at the edge's parameters.
    fn on_surface(
        &self,
        uv: &dyn Fn(f64) -> (P2, P2),
        surface: &ExactSurface,
        path: Path,
        range: [f64; 2],
    ) -> Result<ExactCurve2, Refusal> {
        let (start, end) = (uv(0.0).0, uv(1.0).0);
        // Straight in the parameters: compared in space.
        let straight = [0.125, 0.25, 0.5, 0.75, 0.875].iter().all(|w| {
            let at = uv(*w).0;
            let on = vec2::lerp(start, end, *w);
            distance(surface.point(at), surface.point(on)) <= 1e-9
        });
        if straight {
            return Ok(ExactCurve2::Line { start, end });
        }
        let breaks = match path {
            Path::Rim { rim, tau, .. } => self.breaks(rim, tau),
            _ => Vec::new(),
        };
        let (params, points, tangents) = fitted(uv, [0.0, 1.0], &breaks, &|w, p| {
            distance(surface.point(uv(w).0), surface.point(p))
        })?;
        // At the edge's own parameter.
        let length = range[1] - range[0];
        Ok(ExactCurve2::Cubic {
            params: params.iter().map(|w| range[0] + length * w).collect(),
            points,
            tangents: tangents
                .iter()
                .map(|t| vec2::scale(*t, 1.0 / length))
                .collect(),
        })
    }

    /// Faces of one name (a cell a hole cuts apart) get a piece number more.
    fn number_names(&mut self) {
        let mut seen: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for name in &self.names {
            seen.entry(name.to_string()).or_default().0 += 1;
        }
        for face in &mut self.spec.faces {
            if let Some((count, next)) = seen.get_mut(&face.name.to_string())
                && *count > 1
            {
                face.name = face.name.clone().piece(*next);
                *next += 1;
            }
        }
    }
}

/// A wall's stretch of its edge, and for each of its boundary's runs its
/// place along the edge where the run stands square on it.
struct Wall {
    tau: [f64; 2],
    at: Vec<Option<f64>>,
}

/// A surface and how a place's `(s, d, h)` or `tau` gives its parameters.
struct Sheeted {
    surface: ExactSurface,
    kind: Uv,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Uv {
    /// A cell's plane: along the crease from `s`, and out from it.
    Flat { s: f64 },
    /// A cell's cone: the angle from `from`, there `start`, `turn` the way
    /// round its axis; along its generators.
    Round {
        from: f64,
        start: f64,
        turn: f64,
        along: f64,
    },
    /// The joint: along or round the crease from `s`, and up.
    Upright { s: f64, up: f64, round: bool },
    /// A wall: along its edge from `from`, and up.
    Along { from: f64, scale: f64, up: f64 },
}

/// A refusal of a layout the construction does not settle: said in words,
/// `why` for agents.
fn unsettled(why: &str) -> Refusal {
    Refusal::plain(
        "The sheet cannot be folded along this line: two of its edges, holes or the ends of the \
         line's arcs lie too near each other at the line. Move them a little apart.",
    )
    .detailed(why.to_owned())
}

/// The closed loops of boundary stretches, each going on where the one
/// before ends; where several do, along the one that turns furthest to the
/// left, so that material touching at a point stays apart.
#[allow(clippy::type_complexity)]
fn joined(parts: Vec<Part>) -> Result<Vec<(Vec<Run>, Vec<P2>)>, Refusal> {
    let mut left: Vec<Option<Part>> = parts.into_iter().map(Some).collect();
    let mut out = Vec::new();
    while let Some(first) = left.iter_mut().find_map(Option::take) {
        let start = first.points[0];
        let mut runs = vec![first.run];
        let mut points = first.points;
        while vec2::distance(points[points.len() - 1], start) > NODE {
            let end = points[points.len() - 1];
            let back = vec2::sub(points[points.len() - 2], end);
            let next = left
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.as_ref().map(|p| (i, p)))
                .filter(|(_, p)| vec2::distance(p.points[0], end) <= NODE)
                .map(|(i, p)| {
                    let ahead = vec2::sub(p.points[1], p.points[0]);
                    let turn = vec2::cross(ahead, back)
                        .atan2(vec2::dot(ahead, back))
                        .rem_euclid(std::f64::consts::TAU);
                    (i, turn)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
                .ok_or_else(|| unsettled("the boundary of a side does not close"))?;
            let part = left[next].take().expect("found there");
            runs.push(part.run);
            points.extend(part.points.into_iter().skip(1));
        }
        points.pop();
        out.push((runs, points));
    }
    Ok(out)
}
