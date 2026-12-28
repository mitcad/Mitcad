// SPDX-License-Identifier: MIT
//! FieldCraft's two smoothing passes over a mesh's points, found on several
//! cores with the result of one after another (mitcad#7201).
//!
//! FieldCraft moves the points in the order of their numbers, each to a
//! place that depends on the elements round it alone. A point therefore
//! waits only for its neighbours of a lower number: the points whose such
//! neighbours have all had their turn are found at the same time ([`Turns`]).
//! Where they go is worked out on places beside the mesh; the moves are then
//! made in the order of the numbers, where the mesh also checks its skin
//! against itself. A move the skin refuses is met by finding that point, and
//! any that follows from it, again on the mesh as it is. So the mesh is the
//! same to the bit as after `smooth::odt_pass` or the improvement's own
//! pass, on any number of threads.
//!
//! [`Around`] is `third_party/fieldcraft/crates/mesh/src/tet/smooth.rs` of
//! the vendored FieldCraft (MIT OR Apache-2.0, used under MIT, Copyright (c)
//! 2026 FieldCraft contributors), written again on the elements round a
//! point held as plain data, since that file's parts are private and it is
//! not changed; the steps and the arithmetic are its own, and a place no
//! better than the last is left at its first element that shows it.
//! When the vendored copy is updated, the two are compared; the tests below
//! hold them to the same mesh.

use fieldcraft_mesh::Result;
use fieldcraft_mesh::predicates::{Point3, Sign, tet_volume_sign};
use fieldcraft_mesh::size::SizeField;
use fieldcraft_mesh::tet::complex::{
    ADMISSIBLE_MARGIN, NONE, TetComplex, VertexKind, face_toward, turns_over,
};
use fieldcraft_mesh::tet::geometry::{BoundaryGeometry, Tessellation};
use fieldcraft_mesh::tet::measure;
use fieldcraft_mesh::tet::refine::Context;
use fieldcraft_model::{normalized_jacobian, progress, tet4_jacobian};
use mitcad_vec3::{self as v3, Vec3};

use crate::field::Field;

/// The step of a difference, against the length of the point's edges.
const STEP: f64 = 1e-6;

/// The quality a point's elements may not go below when it moves by the
/// first pass (the sine of 17.5°), unless they were below it already.
const FLOOR: f64 = 0.3;

/// The parts of its way a point tries.
const PARTS: [f64; 3] = [1.0, 0.5, 0.25];

/// The points one task finds, and the elements one measures.
const POINTS: usize = 16;
const ELEMENTS: usize = 1024;

/// The points moved between two looks at a cancel.
const MOVES: usize = 1 << 13;

/// The boundary while the mesh is refined and improved: the faces' points
/// on the triangles, the curves' on the exact ones (FieldCraft's
/// `ExactCurves`, whose parts cannot be shared between threads).
pub(crate) struct Boundary<'a> {
    pub faces: &'a Tessellation,
    pub curves: &'a Tessellation,
}

impl BoundaryGeometry for Boundary<'_> {
    fn project_face(&self, face: u32, p: Vec3) -> Option<Vec3> {
        self.faces.project_face(face, p)
    }

    fn project_curve(&self, faces: [u32; 2], p: Vec3) -> Option<Vec3> {
        self.curves.project_curve(faces, p)
    }
}

/// What the passes read beside the mesh: FieldCraft's `Context` in a form
/// threads can share.
pub(crate) struct Ground<'a> {
    pub size: &'a Field,
    pub controls: Option<&'a Field>,
    pub boundary: Boundary<'a>,
    pub curve_faces: &'a [[u32; 2]],
}

impl Ground<'_> {
    pub fn context(&self) -> Context<'_> {
        Context {
            size: self.size,
            controls: self.controls.map(|c| c as &dyn SizeField),
            geometry: &self.boundary,
            curve_faces: self.curve_faces,
        }
    }
}

/// The mesh's elements with their quality, in the order of their slots.
pub(crate) struct Measured {
    pub elements: Vec<(u32, [u32; 4])>,
    pub quality: Vec<f64>,
}

impl Measured {
    pub fn new(cx: &TetComplex) -> Result<Self> {
        let elements: Vec<(u32, [u32; 4])> = cx.live_tets().collect();
        let quality =
            fieldcraft_parallel::map_grained(elements.len(), ELEMENTS, |i| -> Result<f64> {
                Ok(measure::quality(&cx.coords(elements[i].1)?))
            });
        Ok(Self {
            quality: quality.into_iter().collect::<Result<_>>()?,
            elements,
        })
    }

    /// Each element's slot, corners and quality.
    pub fn iter(&self) -> impl Iterator<Item = (u32, [u32; 4], f64)> + '_ {
        let each = self.elements.iter().zip(&self.quality);
        each.map(|(&(tet, corners), &quality)| (tet, corners, quality))
    }

    /// The slots of the elements below `good`.
    pub fn below(&self, good: f64) -> Vec<u32> {
        self.iter()
            .filter(|&(_, _, quality)| quality < good)
            .map(|(tet, _, _)| tet)
            .collect()
    }
}

/// The elements round each point, by slot, for as long as a pass changes
/// none of them.
struct Stars {
    from: Vec<usize>,
    tets: Vec<u32>,
}

impl Stars {
    fn new(cx: &TetComplex) -> Self {
        let mut from = vec![0; cx.point_count() + 1];
        for (_, corners) in cx.live_tets() {
            for v in corners {
                from[v as usize + 1] += 1;
            }
        }
        for v in 1..from.len() {
            from[v] += from[v - 1];
        }
        let mut next = from.clone();
        let mut tets = vec![NONE; from.last().copied().unwrap_or(0)];
        for (tet, corners) in cx.live_tets() {
            for v in corners {
                let at = &mut next[v as usize];
                tets[*at] = tet;
                *at += 1;
            }
        }
        Self { from, tets }
    }

    fn of(&self, v: u32) -> &[u32] {
        let v = v as usize;
        &self.tets[self.from[v]..self.from[v + 1]]
    }
}

/// The points of a pass in groups: those of one group are no neighbours of
/// each other, and every neighbour of a lower number is in an earlier one.
struct Turns {
    points: Vec<u32>,
    /// Where each group ends in `points`.
    ends: Vec<usize>,
}

impl Turns {
    /// The groups of the points `listed`, in ascending order.
    fn new(cx: &TetComplex, stars: &Stars, listed: &[u32]) -> Result<Self> {
        // The group of each listed point that has one, from 1.
        let mut group = vec![0u32; cx.point_count()];
        let mut sizes: Vec<usize> = Vec::new();
        for &v in listed {
            let mut last = 0;
            for &tet in stars.of(v) {
                for u in cx.tet(tet)? {
                    // A point after `v` has none yet.
                    last = last.max(group[u as usize]);
                }
            }
            group[v as usize] = last + 1;
            if sizes.len() == last as usize {
                sizes.push(0);
            }
            sizes[last as usize] += 1;
        }
        let mut ends = sizes;
        let mut next = Vec::with_capacity(ends.len());
        let mut sum = 0;
        for end in &mut ends {
            next.push(sum);
            sum += *end;
            *end = sum;
        }
        let mut points = vec![0; listed.len()];
        for &v in listed {
            let at = &mut next[group[v as usize] as usize - 1];
            points[*at] = v;
            *at += 1;
        }
        Ok(Self { points, ends })
    }

    fn groups(&self) -> impl Iterator<Item = &[u32]> + '_ {
        let mut from = 0;
        self.ends.iter().map(move |&end| {
            let group = &self.points[from..end];
            from = end;
            group
        })
    }
}

/// An element round a point: its corners, their places, which of them the
/// point is and which faces are on the boundary.
struct Element {
    corners: [u32; 4],
    points: [Point3; 4],
    at: usize,
    open: [bool; 4],
}

impl Element {
    fn places(&self) -> [Vec3; 4] {
        self.points.map(|p| p.coords())
    }

    fn with(&self, p: Vec3) -> [Vec3; 4] {
        let mut x = self.places();
        x[self.at] = p;
        x
    }

    /// The corners of the face opposite corner `k`, seen from inside.
    fn face(k: usize) -> [usize; 3] {
        face_toward([0, 1, 2, 3], k).map(|i| i as usize)
    }
}

/// How a point may move: anywhere, in a plane by its normal, along a line.
#[derive(Clone, Copy)]
enum Freedom {
    Free,
    Plane(Vec3),
    Line(Vec3),
}

impl Freedom {
    fn restrict(self, d: Vec3) -> Vec3 {
        match self {
            Freedom::Free => d,
            Freedom::Plane(n) => v3::sub(d, v3::scale(n, v3::dot(d, n))),
            Freedom::Line(t) => v3::scale(t, v3::dot(d, t)),
        }
    }
}

/// A point with the elements round it.
struct Around {
    kind: VertexKind,
    x: Vec3,
    elements: Vec<Element>,
    freedom: Freedom,
}

impl Around {
    /// The point `v` in the elements `star` (by slot), each point at its
    /// place in `places`, or in the mesh without them. None for one that
    /// may not move.
    fn new(
        cx: &TetComplex,
        places: Option<&[Point3]>,
        v: u32,
        star: &[u32],
    ) -> Result<Option<Self>> {
        let kind = cx.kind(v);
        if star.is_empty() || kind == VertexKind::Corner {
            return Ok(None);
        }
        let place = |u: u32| match places {
            Some(places) => Ok(places[u as usize]),
            None => cx.point(u),
        };
        let mut elements = Vec::with_capacity(star.len());
        for &tet in star {
            let corners = cx.tet(tet)?;
            let [a, b, c, d] = corners;
            elements.push(Element {
                corners,
                points: [place(a)?, place(b)?, place(c)?, place(d)?],
                at: corners.iter().position(|&u| u == v).unwrap_or(0),
                open: cx.adj(tet)?.map(|n| n == NONE),
            });
        }
        let freedom = match kind {
            VertexKind::Corner => None,
            VertexKind::Interior => Some(Freedom::Free),
            VertexKind::Face(_) => normal(&elements).map(Freedom::Plane),
            VertexKind::Curve(curve) => {
                let mut ends: Vec<(u32, Vec3)> = Vec::new();
                for element in &elements {
                    for (&u, p) in element.corners.iter().zip(element.places()) {
                        if u != v && !ends.iter().any(|e| e.0 == u) && cx.curve(v, u) == Some(curve)
                        {
                            ends.push((u, p));
                        }
                    }
                }
                ends.sort_unstable_by_key(|e| e.0);
                match ends[..] {
                    [(_, a), (_, b)] => along(v3::sub(b, a)).map(Freedom::Line),
                    _ => None,
                }
            }
        };
        let x = place(v)?.coords();
        Ok(freedom.map(|freedom| Self {
            kind,
            x,
            elements,
            freedom,
        }))
    }

    /// The worst quality of the elements with the point at `p`.
    fn worst(&self, p: Vec3) -> f64 {
        let each = self.elements.iter();
        each.map(|e| measure::quality(&e.with(p)))
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the elements stay valid with the point at `p`, and the
    /// boundary's faces round it keep their side (`move_keeps_star`).
    fn valid(&self, p: &Point3) -> bool {
        self.elements.iter().all(|element| {
            let [a, b, c] = Element::face(element.at).map(|i| &element.points[i]);
            if tet_volume_sign(a, b, c, p) != Sign::Positive {
                return false;
            }
            let moved = element.with(p.coords());
            if normalized_jacobian(&tet4_jacobian(&moved)) <= ADMISSIBLE_MARGIN {
                return false;
            }
            let before = element.places();
            (0..4)
                .filter(|&k| k != element.at && element.open[k])
                .all(|k| {
                    let normal = |x: &[Vec3; 4]| {
                        let [a, b, c] = Element::face(k).map(|i| x[i]);
                        measure::triangle_normal(a, b, c)
                    };
                    !turns_over(normal(&before), normal(&moved))
                })
        })
    }

    /// Where the point goes by the optimal Delaunay triangulation, with the
    /// quality its elements may not go below; none when it stays.
    fn delaunay_target(&self, context: &Context<'_>) -> Option<(Vec3, f64)> {
        let (mut sum, mut weights) = ([0.0; 3], 0.0);
        for element in &self.elements {
            let x = element.places();
            let volume = measure::volume6(&x) / 6.0;
            let middle = measure::centroid(&x);
            let (_, longest) = measure::edge_range(&x);
            let center = measure::circumcenter(&x)
                .filter(|c| v3::distance(*c, middle) <= longest)
                .unwrap_or(middle);
            let h = context.h(middle, longest);
            let weight = volume / (h * h * h);
            if !(weight > 0.0 && weight.is_finite()) {
                continue;
            }
            sum = v3::add(sum, v3::scale(center, weight));
            weights += weight;
        }
        (weights > 0.0).then(|| {
            let target = v3::scale(sum, 1.0 / weights);
            (target, self.worst(self.x).min(FLOOR))
        })
    }

    /// The first place of the whole, half and quarter way to where the
    /// point goes that its elements and `taken` allow.
    fn by_delaunay(
        &self,
        context: &Context<'_>,
        mut taken: impl FnMut(Point3) -> Result<bool>,
    ) -> Result<Option<Point3>> {
        let Some((target, floor)) = self.delaunay_target(context) else {
            return Ok(None);
        };
        let way = self.freedom.restrict(v3::sub(target, self.x));
        for part in PARTS {
            let Some(p) = context.place(self.kind, v3::add(self.x, v3::scale(way, part))) else {
                continue;
            };
            let to = p.coords();
            let good = |e: &Element| measure::quality(&e.with(to)) >= floor;
            if to != self.x && self.elements.iter().all(good) && self.valid(&p) && taken(p)? {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }

    /// The mean length of the point's edges, each as often as it has
    /// elements.
    fn edge(&self) -> f64 {
        let (mut sum, mut count) = (0.0, 0usize);
        for element in &self.elements {
            for (k, p) in element.places().into_iter().enumerate() {
                if k != element.at {
                    sum += v3::distance(p, self.x);
                    count += 1;
                }
            }
        }
        sum / count.max(1) as f64
    }

    /// Where the worst of the point's elements is best, by steps along the
    /// way that betters all the worst at once; none when it stays.
    fn by_worst(&self, context: &Context<'_>) -> Option<Point3> {
        let edge = self.edge();
        if !(edge > 0.0 && edge.is_finite()) {
            return None;
        }
        let delta = STEP * edge;
        let quality = |e: &Element, p: Vec3| measure::quality(&e.with(p));
        let mut x = self.x;
        let mut now: Vec<f64> = self.elements.iter().map(|e| quality(e, x)).collect();
        let mut then = Vec::with_capacity(now.len());
        let mut worst = now.iter().copied().fold(f64::INFINITY, f64::min);
        let mut to = None;
        // The elements near the worst, with the way each betters.
        let mut near: Vec<(f64, Vec3)> = Vec::new();
        for _ in 0..8 {
            near.clear();
            for (element, &q) in self.elements.iter().zip(&now) {
                if q > worst + 0.1 {
                    continue;
                }
                let gradient = [0, 1, 2].map(|k| {
                    let (mut a, mut b) = (x, x);
                    a[k] += delta;
                    b[k] -= delta;
                    (quality(element, a) - quality(element, b)) / (2.0 * delta)
                });
                near.push((q, self.freedom.restrict(gradient)));
            }
            let active: Vec<Vec3> = near
                .iter()
                .filter(|n| n.0 <= worst + 1e-4)
                .map(|n| n.1)
                .collect();
            let way = shortest_in_hull(&active);
            let squared = v3::dot(way, way);
            if squared.is_nan() || squared <= 1e-20 {
                break;
            }
            // To where the next element would become the worst, at most a
            // fifth of an edge.
            let mut step = 0.2 * edge / squared.sqrt();
            for &(q, gradient) in &near {
                let gain = v3::dot(gradient, way);
                if q > worst + 1e-4 && gain < squared {
                    step = step.min((q - worst) / (squared - gain));
                }
            }
            let mut accepted = false;
            for _ in 0..6 {
                let Some(p) = context.place(self.kind, v3::add(x, v3::scale(way, step))) else {
                    break;
                };
                let at = p.coords();
                then.clear();
                then.extend(
                    self.elements
                        .iter()
                        .map(|e| quality(e, at))
                        .take_while(|&q| q > worst),
                );
                if at != x && then.len() == now.len() && self.valid(&p) {
                    x = at;
                    std::mem::swap(&mut now, &mut then);
                    worst = now.iter().copied().fold(f64::INFINITY, f64::min);
                    to = Some(p);
                    accepted = true;
                    break;
                }
                step *= 0.5;
            }
            if !accepted {
                break;
            }
        }
        to
    }
}

/// The unit vector along `d`.
fn along(d: Vec3) -> Option<Vec3> {
    let length = v3::norm(d);
    (length > 0.0).then(|| v3::scale(d, 1.0 / length))
}

/// The unit normal of the boundary's faces at the point of `elements`, each
/// as its area.
fn normal(elements: &[Element]) -> Option<Vec3> {
    let mut sum = [0.0; 3];
    for element in elements {
        let x = element.places();
        for k in (0..4).filter(|&k| element.open[k] && k != element.at) {
            let [a, b, c] = Element::face(k).map(|i| x[i]);
            sum = v3::add(sum, v3::cross(v3::sub(b, a), v3::sub(c, a)));
        }
    }
    along(sum)
}

/// The shortest vector to the hull of `ways` (Frank and Wolfe's steps).
fn shortest_in_hull(ways: &[Vec3]) -> Vec3 {
    let Some(&first) = ways.first() else {
        return [0.0; 3];
    };
    let mut d = first;
    for _ in 0..64 {
        let mut least = first;
        let mut best = f64::INFINITY;
        for &way in ways {
            let along = v3::dot(way, d);
            if along < best {
                best = along;
                least = way;
            }
        }
        let e = v3::sub(d, least);
        let gap = v3::dot(e, d);
        let squared = v3::dot(e, e);
        if !(gap > 1e-30 && squared > 0.0) {
            break;
        }
        d = v3::sub(d, v3::scale(e, (gap / squared).clamp(0.0, 1.0)));
    }
    d
}

/// A smoothing pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    /// Towards the optimal Delaunay triangulation.
    Delaunay,
    /// For the worst element round each point.
    Worst,
}

impl Pass {
    /// Where a point goes, the skin aside.
    fn find(self, around: &Around, context: &Context<'_>) -> Result<Option<Point3>> {
        match self {
            Pass::Delaunay => around.by_delaunay(context, |_| Ok(true)),
            Pass::Worst => Ok(around.by_worst(context)),
        }
    }

    /// Moves the point `v` on the mesh as it is; whether it moved.
    fn apply(self, cx: &mut TetComplex, context: &Context<'_>, v: u32) -> Result<bool> {
        let star = cx.star(v)?;
        let Some(around) = Around::new(cx, None, v, &star)? else {
            return Ok(false);
        };
        match self {
            Pass::Delaunay => {
                let to = around.by_delaunay(context, |p| cx.try_move(v, p))?;
                Ok(to.is_some())
            }
            Pass::Worst => match around.by_worst(context) {
                Some(p) => cx.try_move(v, p),
                None => Ok(false),
            },
        }
    }
}

/// Smooths the point `v` for the worst element round it, as FieldCraft's
/// `smooth_vertex`; whether it moved.
pub(crate) fn smooth_vertex(cx: &mut TetComplex, context: &Context<'_>, v: u32) -> Result<bool> {
    if !cx.is_used(v) || cx.kind(v) == VertexKind::Corner {
        return Ok(false);
    }
    Pass::Worst.apply(cx, context, v)
}

/// One pass towards the optimal Delaunay triangulation, as FieldCraft's
/// `odt_pass`; the points moved.
pub(crate) fn delaunay_pass(cx: &mut TetComplex, ground: &Ground<'_>) -> Result<usize> {
    let wanted = vec![true; cx.point_count()];
    run(cx, ground, Pass::Delaunay, &wanted)
}

/// Smooths every point of an element below `good`, as the first step of a
/// pass of FieldCraft's improvement; `measured` is the mesh as it is. The
/// points moved.
pub(crate) fn worst_pass(
    cx: &mut TetComplex,
    ground: &Ground<'_>,
    measured: &Measured,
    good: f64,
) -> Result<usize> {
    let mut wanted = vec![false; cx.point_count()];
    for (_, corners, quality) in measured.iter() {
        if quality < good {
            for v in corners {
                wanted[v as usize] = true;
            }
        }
    }
    run(cx, ground, Pass::Worst, &wanted)
}

/// A pass over the points `wanted` that may move (see the module).
fn run(cx: &mut TetComplex, ground: &Ground<'_>, pass: Pass, wanted: &[bool]) -> Result<usize> {
    let listed: Vec<u32> = (0..cx.point_count() as u32)
        .filter(|&v| wanted[v as usize] && cx.is_used(v) && cx.kind(v) != VertexKind::Corner)
        .collect();
    let stars = Stars::new(cx);
    let turns = Turns::new(cx, &stars, &listed)?;
    let mut places = (0..cx.point_count() as u32)
        .map(|v| cx.point(v))
        .collect::<Result<Vec<_>>>()?;
    let mut goes = vec![false; places.len()];
    for group in turns.groups() {
        progress::check()?;
        let found = {
            let (cx, places) = (&*cx, places.as_slice());
            fieldcraft_parallel::map_grained(group.len(), POINTS, |i| {
                let v = group[i];
                match Around::new(cx, Some(places), v, stars.of(v))? {
                    Some(around) => pass.find(&around, &ground.context()),
                    None => Ok(None),
                }
            })
        };
        for (&v, to) in group.iter().zip(found) {
            if let Some(to) = to? {
                places[v as usize] = to;
                goes[v as usize] = true;
            }
        }
    }
    let context = ground.context();
    let mut moved = 0;
    // The points that did not go where they were found to.
    let mut astray = vec![false; places.len()];
    let mut any = false;
    for (i, &v) in listed.iter().enumerate() {
        if i.is_multiple_of(MOVES) {
            progress::check()?;
        }
        let at = v as usize;
        let mut follows = false;
        if any {
            for &tet in stars.of(v) {
                follows |= cx.tet(tet)?.iter().any(|&u| astray[u as usize]);
            }
        }
        let done = if follows {
            pass.apply(cx, &context, v)?
        } else if !goes[at] {
            false
        } else {
            // Refused by the skin, the first pass tries a shorter way.
            cx.try_move(v, places[at])?
                || (pass == Pass::Delaunay && pass.apply(cx, &context, v)?)
        };
        moved += usize::from(done);
        if cx.point(v)? != places[at] {
            astray[at] = true;
            any = true;
        }
    }
    Ok(moved)
}

#[cfg(test)]
pub(crate) mod tests;
