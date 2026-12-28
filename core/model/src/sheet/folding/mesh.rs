// SPDX-License-Identifier: MIT
//! The drawing of a folding sheet (mitcad#6759): triangles and lines made
//! once, on the sheet's charts, whose points a stage only moves.
//!
//! Every panel and bend is cut into triangles in its chart, along the lines
//! its map bends at, and gets its front, its back and the walls along its
//! free edges. A seam between a panel and a bend has no wall: the material
//! goes on. The same outlines, drawn in a little from every free edge, are
//! what the collision search moves (`collision.rs`).

use std::collections::HashMap;

use mitcad_vec3::{Vec3 as V3, add, cross, norm, scale, sub};

use super::{CHORD, Cut, Domain, FoldingPlan, Material, Stage, strip_of};
use crate::sheet::*;
use crate::sketch::region_triangles::region_triangles;

type P2 = [f64; 2];

/// Walls that meet at less than this angle (its cosine) are one smooth
/// wall: no line between them.
const SMOOTH: f64 = 0.85;

/// A stretch of a chart's boundary where the material goes on, and how near
/// to it a boundary point is on it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seam {
    pub from: P2,
    pub to: P2,
    pub near: f64,
}

impl Seam {
    /// How far along (0 to 1) and beside it a point lies.
    fn place(&self, p: P2) -> (f64, f64) {
        let d = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        let w = [p[0] - self.from[0], p[1] - self.from[1]];
        let length = d[0].hypot(d[1]).max(1e-300);
        (
            (w[0] * d[0] + w[1] * d[1]) / (length * length),
            (d[0] * w[1] - d[1] * w[0]).abs() / length,
        )
    }

    pub(super) fn holds(&self, p: P2) -> bool {
        let (along, beside) = self.place(p);
        let slack = self.near / apart(self.from, self.to).max(1e-300);
        beside <= self.near && along >= -slack && along <= 1.0 + slack
    }
}

fn apart(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The points a boundary curve is drawn through, its ends exact.
pub(super) fn curve_points(curve: &BoundedCurve2) -> Result<Vec<P2>, String> {
    let support = curve.support()?;
    let (first, last) = (curve.range.first, curve.range.last);
    let at = |t: f64| support.point(first + (last - first) * t);
    let arc = |radius: f64| {
        let step = if radius > CHORD {
            2.0 * (1.0 - CHORD / radius).acos()
        } else {
            1.0
        };
        (((last - first).abs() / step.clamp(1e-2, std::f64::consts::FRAC_PI_8)).ceil() as usize)
            .max(1)
    };
    match &curve.geometry {
        SegmentGeometry::Line { .. } => Ok(vec![at(0.0), at(1.0)]),
        SegmentGeometry::Circle { radius, .. } | SegmentGeometry::Arc { radius, .. } => {
            let n = arc(*radius);
            Ok((0..=n).map(|k| at(k as f64 / n as f64)).collect())
        }
        _ => {
            // Halved where the curve's middle runs off the chord.
            let mut out = vec![at(0.0)];
            let n = 8;
            let mut open: Vec<(f64, f64, u32)> = (0..n)
                .rev()
                .map(|k| {
                    (
                        f64::from(k) / f64::from(n),
                        f64::from(k + 1) / f64::from(n),
                        0,
                    )
                })
                .collect();
            while let Some((a, b, depth)) = open.pop() {
                let (p, q, m) = (at(a), at(b), at((a + b) / 2.0));
                let seam = Seam {
                    from: p,
                    to: q,
                    near: 0.0,
                };
                if depth < 7 && seam.place(m).1 > CHORD {
                    let c = (a + b) / 2.0;
                    open.push((c, b, depth + 1));
                    open.push((a, c, depth + 1));
                } else {
                    out.push(q);
                }
            }
            Ok(out)
        }
    }
}

/// A free edge's stretch in one strip of the chart, the material on its
/// left.
#[derive(Debug, Clone, Copy)]
struct Wall {
    from: P2,
    to: P2,
    strip: usize,
    /// The outward normals at its ends, in the chart.
    normals: [P2; 2],
    /// A line through the thickness is drawn where it starts.
    corner: bool,
}

/// A chart cut into triangles, with its free edges.
#[derive(Debug, Clone, Default)]
pub(super) struct Outline {
    points: Vec<P2>,
    /// Counter-clockwise in the chart, each in one strip.
    triangles: Vec<([u32; 3], usize)>,
    walls: Vec<Wall>,
}

/// A boundary loop with the material on its left: its points, and for the
/// side after each whether the material goes on beyond it.
struct Ring {
    points: Vec<P2>,
    seam: Vec<bool>,
}

fn signed_area(points: &[P2]) -> f64 {
    let o = points.first().copied().unwrap_or_default();
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
        })
        .sum::<f64>()
        / 2.0
}

fn ring(l: &MaterialLoop, seams: &[Seam], outer: bool) -> Result<Ring, String> {
    let mut points: Vec<P2> = Vec::new();
    for edge in &l.edges {
        for p in curve_points(&edge.curve)? {
            if points.last().is_none_or(|q| apart(*q, p) > 1e-7) {
                points.push(p);
            }
        }
    }
    while points.len() > 1 && apart(points[0], points[points.len() - 1]) <= 1e-7 {
        points.pop();
    }
    if (signed_area(&points) > 0.0) != outer {
        points.reverse();
    }
    // A seam may end inside a side.
    let n = points.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        out.push(a);
        let side = Seam {
            from: a,
            to: b,
            near: 1e-6,
        };
        let length = apart(a, b);
        let mut inside: Vec<(f64, P2)> = seams
            .iter()
            .filter(|s| s.near <= side.near)
            .flat_map(|s| [s.from, s.to])
            .filter_map(|p| {
                let (along, beside) = side.place(p);
                (beside <= 1e-6 && along * length > 1e-6 && (1.0 - along) * length > 1e-6)
                    .then_some((along, p))
            })
            .collect();
        inside.sort_by(|x, y| x.0.total_cmp(&y.0));
        inside.dedup_by(|x, y| apart(x.1, y.1) <= 1e-6);
        out.extend(inside.into_iter().map(|(_, p)| p));
    }
    let n = out.len();
    let seam = (0..n)
        .map(|i| {
            let (a, b) = (out[i], out[(i + 1) % n]);
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            seams
                .iter()
                .any(|s| [a, b, middle].iter().all(|p| s.holds(*p)))
        })
        .collect();
    Ok(Ring { points: out, seam })
}

impl Ring {
    /// The outward normal of the side after point `i`.
    fn outward(&self, i: usize) -> P2 {
        let n = self.points.len();
        let (a, b) = (self.points[i % n], self.points[(i + 1) % n]);
        let length = apart(a, b).max(1e-300);
        [(b[1] - a[1]) / length, (a[0] - b[0]) / length]
    }

    /// The points moved `inset` in from the free sides (not from seams).
    fn drawn_in(&self, inset: f64) -> Vec<P2> {
        let n = self.points.len();
        (0..n)
            .map(|i| {
                let before = (i + n - 1) % n;
                let (u, v) = (self.outward(before), self.outward(i));
                let of = |side: usize| if self.seam[side] { 0.0 } else { inset };
                let (d, e) = (of(before), of(i));
                let p = self.points[i];
                let det = u[0] * v[1] - u[1] * v[0];
                let mut by = if det.abs() < 1e-3 {
                    [v[0] * d.max(e), v[1] * d.max(e)]
                } else {
                    // Where the two sides moved in meet.
                    [(d * v[1] - e * u[1]) / det, (e * u[0] - d * v[0]) / det]
                };
                let length = by[0].hypot(by[1]);
                if length > 4.0 * inset && length > 0.0 {
                    by = by.map(|x| x * 4.0 * inset / length);
                }
                [p[0] - by[0], p[1] - by[1]]
            })
            .collect()
    }
}

/// Triangles cut along a family of lines in order: what lies before each
/// line, then what is left.
fn cut_triangles(
    points: &mut Vec<P2>,
    triangles: Vec<([u32; 3], usize)>,
    cuts: &[Cut],
    numbered: bool,
) -> Vec<([u32; 3], usize)> {
    let mut done = Vec::with_capacity(triangles.len());
    let mut rest = triangles;
    for (k, cut) in cuts.iter().enumerate() {
        let mut crossings: HashMap<(u32, u32), u32> = HashMap::new();
        let mut after = Vec::with_capacity(rest.len());
        for (t, strip) in rest {
            let own = if numbered { k } else { strip };
            let side = t.map(|i| cut.side(points[i as usize]));
            if side.iter().all(|s| *s <= 0.0) {
                done.push((t, own));
                continue;
            }
            if side.iter().all(|s| *s >= 0.0) {
                after.push((t, strip));
                continue;
            }
            let (mut low, mut high): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
            for i in 0..3 {
                let j = (i + 1) % 3;
                if side[i] <= 0.0 {
                    low.push(t[i]);
                }
                if side[i] >= 0.0 {
                    high.push(t[i]);
                }
                if side[i] * side[j] < 0.0 {
                    let key = (t[i].min(t[j]), t[i].max(t[j]));
                    let at = *crossings.entry(key).or_insert_with(|| {
                        points.push(cut.between(points[key.0 as usize], points[key.1 as usize]));
                        points.len() as u32 - 1
                    });
                    low.push(at);
                    high.push(at);
                }
            }
            for i in 1..low.len().saturating_sub(1) {
                done.push(([low[0], low[i], low[i + 1]], own));
            }
            for i in 1..high.len().saturating_sub(1) {
                after.push(([high[0], high[i], high[i + 1]], strip));
            }
        }
        rest = after;
    }
    done.extend(
        rest.into_iter()
            .map(|(t, strip)| (t, if numbered { cuts.len() } else { strip })),
    );
    done
}

/// A wall cut along the same lines.
fn cut_wall(wall: Wall, cuts: &[Cut], numbered: bool, out: &mut Vec<Wall>) {
    let mut left = wall;
    for (k, cut) in cuts.iter().enumerate() {
        let own = if numbered { k } else { left.strip };
        let (a, b) = (cut.side(left.from), cut.side(left.to));
        if a <= 0.0 && b <= 0.0 {
            left.strip = own;
            out.push(left);
            return;
        }
        if a >= 0.0 && b >= 0.0 {
            continue;
        }
        let at = cut.between(left.from, left.to);
        let share = apart(left.from, at) / apart(left.from, left.to).max(1e-300);
        let [n, m] = left.normals;
        let middle = [n[0] + share * (m[0] - n[0]), n[1] + share * (m[1] - n[1])];
        let first = Wall {
            to: at,
            normals: [n, middle],
            ..left
        };
        let second = Wall {
            from: at,
            normals: [middle, m],
            corner: false,
            ..left
        };
        let (done, rest) = if a < 0.0 {
            (first, second)
        } else {
            (second, first)
        };
        out.push(Wall { strip: own, ..done });
        left = rest;
    }
    if numbered {
        left.strip = cuts.len();
    }
    out.push(left);
}

impl Outline {
    /// The outline of a domain, drawn `inset` in from its free edges.
    pub(super) fn of(d: &Domain, inset: f64) -> Result<Self, String> {
        let mut out = Self::default();
        for region in &d.regions {
            let mut rings: Vec<Vec<u32>> = Vec::with_capacity(region.loops.len());
            for (i, l) in region.loops.iter().enumerate() {
                let ring = ring(l, &d.seams, i == 0)?;
                let points = if inset > 0.0 {
                    ring.drawn_in(inset)
                } else {
                    ring.points.clone()
                };
                let first = out.points.len() as u32;
                let n = points.len();
                out.points.extend(&points);
                rings.push((first..first + n as u32).collect());
                for (k, seam) in ring.seam.iter().enumerate() {
                    if *seam {
                        continue;
                    }
                    let (before, after) = ((k + n - 1) % n, (k + 1) % n);
                    let own = ring.outward(k);
                    let smooth = |other: usize| {
                        let o = ring.outward(other);
                        (!ring.seam[other] && own[0] * o[0] + own[1] * o[1] > SMOOTH).then(|| {
                            let sum = [own[0] + o[0], own[1] + o[1]];
                            let length = sum[0].hypot(sum[1]);
                            [sum[0] / length, sum[1] / length]
                        })
                    };
                    let (start, end) = (smooth(before), smooth(after));
                    out.walls.push(Wall {
                        from: points[k],
                        to: points[after],
                        strip: 0,
                        normals: [start.unwrap_or(own), end.unwrap_or(own)],
                        corner: start.is_none() && !ring.seam[before],
                    });
                }
            }
            let Some((outer, holes)) = rings.split_first() else {
                continue;
            };
            let triangles = region_triangles(&out.points, outer, holes);
            out.triangles.extend(triangles.into_iter().map(|t| (t, 0)));
        }
        for (k, family) in d.cuts.iter().enumerate() {
            // (A formed face's strips are its one family's.)
            let numbered = k == 0;
            out.triangles = cut_triangles(
                &mut out.points,
                std::mem::take(&mut out.triangles),
                family,
                numbered,
            );
            let mut walls = Vec::with_capacity(out.walls.len());
            for wall in out.walls {
                cut_wall(wall, family, numbered, &mut walls);
            }
            out.walls = walls;
        }
        Ok(out)
    }

    /// Its closed skin between `depth` and the sheet's other side as far
    /// in, as points of the material and triangles facing out.
    pub(super) fn skin(
        &self,
        plan: &FoldingPlan,
        domain: usize,
        depth: f64,
    ) -> (Vec<Material>, Vec<[u32; 3]>) {
        let deep = plan.thickness - depth;
        let mut points: Vec<Material> = Vec::new();
        let mut found: HashMap<(u32, usize, bool), u32> = HashMap::new();
        let mut triangles = Vec::with_capacity(2 * self.triangles.len() + 2 * self.walls.len());
        for (t, strip) in &self.triangles {
            for back in [false, true] {
                let v = t.map(|i| {
                    *found.entry((i, *strip, back)).or_insert_with(|| {
                        points.push(plan.material(
                            domain,
                            *strip,
                            self.points[i as usize],
                            if back { deep } else { depth },
                        ));
                        points.len() as u32 - 1
                    })
                });
                triangles.push(v);
            }
        }
        for w in &self.walls {
            let first = points.len() as u32;
            for (at, q) in [(w.from, depth), (w.to, depth), (w.to, deep), (w.from, deep)] {
                points.push(plan.material(domain, w.strip, at, q));
            }
            triangles.push([first, first + 1, first + 2]);
            triangles.push([first, first + 2, first + 3]);
        }
        (points, triangles)
    }
}

/// A drawn point: its material and the outward direction there, along the
/// chart's x and y and the material.
#[derive(Debug, Clone, Copy)]
pub(super) struct Vertex {
    pub material: Material,
    pub normal: V3,
}

/// The triangles and lines the stages of a folding are drawn with. They are
/// the same at every stage; [`Stage::drawn`] gives where their points are.
#[derive(Debug, Clone, Default)]
pub struct StageMesh {
    pub(super) vertices: Vec<Vertex>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's panel or bend ([`FoldingPlan::domains`]).
    pub owners: Vec<u32>,
    /// The sheet's edges, as pairs of points.
    pub lines: Vec<[u32; 2]>,
    /// Per domain: its first front triangle and how many there are, the
    /// back's in the same order after them.
    sides: Vec<(usize, usize)>,
}

impl StageMesh {
    pub(super) fn of(plan: &FoldingPlan) -> Result<Self, String> {
        let mut mesh = Self::default();
        for (i, d) in plan.domains.iter().enumerate() {
            let outline = Outline::of(d, 0.0)?;
            mesh.add(plan, i, &outline);
        }
        Ok(mesh)
    }

    fn add(&mut self, plan: &FoldingPlan, domain: usize, outline: &Outline) {
        let t = plan.thickness;
        // Whether the chart's x, y and the material direction turn as a
        // right hand's fingers.
        let right = match &plan.domains[domain].flat {
            SheetEmbedding::Plane {
                front_to_back_sign, ..
            } => *front_to_back_sign == MaterialParity::Positive,
            _ => true,
        };
        self.sides
            .push((self.triangles.len(), outline.triangles.len()));
        for back in [false, true] {
            let mut found: HashMap<(u32, usize), u32> = HashMap::new();
            for (triangle, strip) in &outline.triangles {
                let mut v = triangle.map(|i| {
                    *found.entry((i, *strip)).or_insert_with(|| {
                        self.vertices.push(Vertex {
                            material: plan.material(
                                domain,
                                *strip,
                                outline.points[i as usize],
                                if back { t } else { 0.0 },
                            ),
                            normal: [0.0, 0.0, if back { 1.0 } else { -1.0 }],
                        });
                        self.vertices.len() as u32 - 1
                    })
                });
                if back != right {
                    v.swap(1, 2);
                }
                self.triangles.push(v);
                self.owners.push(domain as u32);
            }
        }
        for w in &outline.walls {
            let first = self.vertices.len() as u32;
            for (at, depth, n) in [
                (w.from, 0.0, w.normals[0]),
                (w.to, 0.0, w.normals[1]),
                (w.to, t, w.normals[1]),
                (w.from, t, w.normals[0]),
            ] {
                self.vertices.push(Vertex {
                    material: plan.material(domain, w.strip, at, depth),
                    normal: [n[0], n[1], 0.0],
                });
            }
            for mut v in [[first, first + 1, first + 2], [first, first + 2, first + 3]] {
                if !right {
                    v.swap(1, 2);
                }
                self.triangles.push(v);
                self.owners.push(domain as u32);
            }
            self.lines.push([first, first + 1]);
            self.lines.push([first + 3, first + 2]);
            if w.corner {
                self.lines.push([first, first + 3]);
            }
        }
    }

    /// Takes the drawing of some domains away and puts other points,
    /// triangles and lines in its place (beads and punched forms, which the
    /// charts do not hold).
    pub(super) fn replace(
        &mut self,
        domains: &std::collections::BTreeSet<usize>,
        vertices: Vec<Vertex>,
        triangles: Vec<([u32; 3], usize)>,
        lines: Vec<[u32; 2]>,
    ) {
        let gone = |i: u32, all: &[Vertex]| domains.contains(&all[i as usize].material.domain);
        let kept: Vec<([u32; 3], u32)> = self
            .triangles
            .iter()
            .copied()
            .zip(self.owners.iter().copied())
            .filter(|(_, owner)| !domains.contains(&(*owner as usize)))
            .collect();
        // Which triangles are a domain's sides is asked of rolled and
        // formed faces only; they hold no beads, and their places move.
        let mut sides = vec![(0, 0); self.sides.len()];
        for (domain, side) in self.sides.iter().enumerate() {
            if !domains.contains(&domain) {
                let first = kept
                    .iter()
                    .position(|(_, owner)| *owner as usize == domain)
                    .unwrap_or(0);
                sides[domain] = (first, side.1);
            }
        }
        self.sides = sides;
        let vertices_before = std::mem::take(&mut self.vertices);
        self.lines.retain(|l| !gone(l[0], &vertices_before));
        self.vertices = vertices_before;
        (self.triangles, self.owners) = kept.into_iter().unzip();
        let first = self.vertices.len() as u32;
        self.vertices.extend(vertices);
        for (t, owner) in triangles {
            self.triangles.push(t.map(|i| i + first));
            self.owners.push(owner as u32);
        }
        self.lines
            .extend(lines.into_iter().map(|l| l.map(|i| i + first)));
    }

    /// The volume of a domain as it is drawn: between its front and back
    /// triangles, by Simpson's rule through the thickness.
    pub(super) fn volume_of(&self, stage: &Stage<'_>, domain: usize) -> f64 {
        let (first, n) = self.sides[domain];
        let area = |t: [V3; 3]| norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0;
        let at = |t: [u32; 3]| t.map(|i| stage.point(&self.vertices[i as usize].material));
        (first..first + n)
            .map(|k| {
                let front = at(self.triangles[k]);
                // The back's triangle runs the other way round.
                let [a, b, c] = at(self.triangles[k + n]);
                let back = [a, c, b];
                let middle: [V3; 3] = std::array::from_fn(|i| scale(add(front[i], back[i]), 0.5));
                (area(front) + 4.0 * area(middle) + area(back)) / 6.0
            })
            .sum::<f64>()
            * stage.plan.thickness
    }

    pub fn points(&self) -> usize {
        self.vertices.len()
    }
}

/// Where the points of a [`StageMesh`] are at a stage, and the unit
/// directions out of the sheet there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    pub points: Vec<V3>,
    pub normals: Vec<V3>,
}

impl Stage<'_> {
    pub fn drawn(&self) -> Drawn {
        let vertices = &self.plan.mesh.vertices;
        let mut out = Drawn {
            points: Vec::with_capacity(vertices.len()),
            normals: Vec::with_capacity(vertices.len()),
        };
        for v in vertices {
            out.points.push(self.point(&v.material));
            out.normals.push(self.direction(&v.material, v.normal));
        }
        out
    }
}

/// The seams of a domain: the stretches of its boundary a registered seam
/// joins to another domain, and the curves along which another coplanar
/// panel is fused to it.
pub(super) fn seams(
    state: &SheetState,
    patch: &SheetPatch,
    flat: &std::collections::BTreeMap<SheetDomainRef, &SheetEmbedding>,
    fused: &[(SheetDomainRef, SheetDomainRef, V3)],
) -> Result<Vec<Seam>, String> {
    let mut out = Vec::new();
    for side in state.joins.iter().flat_map(|j| [&j.first, &j.second]) {
        if side.boundary.domain != patch.domain {
            continue;
        }
        let edge = patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
            .find(|e| {
                let (lo, hi) = (
                    e.curve.range.first.min(e.curve.range.last),
                    e.curve.range.first.max(e.curve.range.last),
                );
                e.piece == side.boundary.piece
                    && side.span.first.min(side.span.last) >= lo - 1e-9
                    && side.span.first.max(side.span.last) <= hi + 1e-9
            });
        if let Some(edge) = edge {
            out.push(Seam {
                from: edge.curve.point(side.span.first)?,
                to: edge.curve.point(side.span.last)?,
                near: 1e-6,
            });
        }
    }
    for (a, b, _) in fused {
        let other = match patch.domain {
            d if d == *a => *b,
            d if d == *b => *a,
            _ => continue,
        };
        let (Some(there), Some(from), Some(to)) = (
            state.charts.iter().find(|p| p.domain == other),
            flat.get(&other),
            flat.get(&patch.domain),
        ) else {
            continue;
        };
        let map = crate::sheet::folded::develop::planar_map(from, to)?;
        for edge in there
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
            .filter(|e| !matches!(e.curve.geometry, SegmentGeometry::Line { .. }))
        {
            let points = curve_points(&edge.curve)?;
            out.extend(points.windows(2).map(|pair| Seam {
                from: map.point(pair[0]),
                to: map.point(pair[1]),
                near: 2.0 * CHORD,
            }));
        }
    }
    Ok(out)
}

/// The strip of a domain a chart point lies in (0 where it has none).
pub(super) fn strip_at(d: &Domain, at: P2) -> usize {
    match (&d.map, d.cuts.first()) {
        (super::Map::Strips(_), Some(cuts)) => strip_of(cuts, at),
        _ => 0,
    }
}
