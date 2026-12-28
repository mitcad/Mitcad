// SPDX-License-Identifier: MIT
//! The two nodes beside a narrow tip's corner made level (mitcad#5949).
//!
//! Where two curves of a face meet at a small angle, one triangle fills the
//! tip, from the corner to the first node on each curve. No element on it is
//! better than the triangle allows, and it allows little when the two nodes
//! lie at different distances from the corner: it is flat at the nearer one.
//! At 1.21 and 1.71 mm from a corner of 0° (a line and the circle it touches)
//! it allows a radius ratio of 0.29, with both at 1.71 mm 0.53.
//!
//! The nearer node may slide along its curve, but the worst elements' own
//! moves ([`super::boundary::lift`]) left it: they move one node at a time,
//! and the mesh round the node had settled round its place, with a node inside
//! the body 0.32 mm from it. A slide of 0.3 mm took the element there from
//! 0.33 to 0.03, and that inner node had no better place while the other one
//! stayed.
//!
//! So here the node goes in small steps, and after each the nodes round it
//! move for the worst of their elements ([`super::boundary::descend`]), out of
//! its way. The elements on the way are held to nothing, only the end: of the
//! places passed the best is kept where the elements round it have a better
//! worst one and are allowed by the same floors as every other move
//! ([`Floors::allows`]), each valid by FieldCraft's certified test. Where the
//! nearer node finds no such place outward, the farther one is tried inward.

use mitcad_fea::mesh::TET10_EDGES;
use mitcad_vec3::{self as v3, Vec3};

use super::boundary::{
    Aim, LIFT_STEPS, bulge, descend, mean_edge, places, put_back, round_corners, side,
    weak_elements,
};
use super::goal::{FLIP_GAIN, Floors, Place};
use super::quiet::{Quiet, together};
use super::{Freedom, Run, SNAPPED, Shape, arcs, corners4, form_of, forms, free_moves, valid};
use crate::hash::{IdMap, IdSet};
use crate::volume::{MeshError, VolumeMesh};

/// A tip is narrow when its angle is below 45° (its cosine): its triangle is
/// flat at the nearer node as soon as that is at less than 0.7 of the farther
/// one's distance.
const NARROW: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Two nodes are level when their distances from the corner differ by less
/// than this share of the longer.
const LEVEL: f64 = 0.02;

/// The steps of the way to the other node's distance.
const STEPS: usize = 8;

/// The steps of steepest descent of each node round it after each of those.
const FOLLOW_STEPS: usize = 2;

/// The rounds of all their moves, and the node's own, from the best place.
const SETTLE_ROUNDS: usize = 3;

/// An element whose measures are no higher than this is flat or turned over.
const FLAT: f64 = 1e-9;

/// A tip's corner and the two nodes beside it, the nearer one first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tip {
    corner: usize,
    near: usize,
    far: usize,
}

/// The tip at node `corner` between nodes `a` and `b` as the mesh is now, when
/// it is narrow and the two are not level.
fn uneven(mesh: &VolumeMesh, corner: usize, a: usize, b: usize) -> Option<Tip> {
    let to = |n: usize| v3::sub(mesh.nodes[n], mesh.nodes[corner]);
    let (u, w) = (to(a), to(b));
    let (to_a, to_b) = (v3::norm(u), v3::norm(w));
    let narrow = v3::dot(u, w) > NARROW * to_a * to_b;
    let (near, far) = if to_a < to_b { (a, b) } else { (b, a) };
    (narrow && (to_a - to_b).abs() > LEVEL * to_a.max(to_b)).then_some(Tip { corner, near, far })
}

/// The narrow tips filled by one side of the elements `weak`, those of the
/// first ones first, whose two nodes are not level and may not both stay.
fn tips(mesh: &VolumeMesh, shape: &Shape, freedom: &[Freedom], weak: &[usize]) -> Vec<Tip> {
    let rank: IdMap<usize, usize> = weak.iter().enumerate().map(|(i, &e)| (e, i)).collect();
    let between_faces = |a: usize, b: usize| {
        shape
            .edge_face
            .get(&(a.min(b), a.max(b)))
            .is_some_and(|(f, g)| f != g)
    };
    let mut out: Vec<(usize, Tip)> = Vec::new();
    for triangle in &mesh.boundary {
        let Some(&rank) = rank.get(&triangle.element) else {
            continue;
        };
        let nodes = side(&mesh.elements[triangle.element], triangle.local);
        for k in 0..3 {
            let [corner, a, b] = [0, 1, 2].map(|j| nodes[(k + j) % 3]);
            if !matches!(freedom[corner], Freedom::Fixed)
                || !between_faces(corner, a)
                || !between_faces(corner, b)
            {
                continue;
            }
            if [a, b].iter().all(|&n| matches!(freedom[n], Freedom::Fixed)) {
                continue;
            }
            if let Some(tip) = uneven(mesh, corner, a, b) {
                out.push((rank, tip));
            }
        }
    }
    out.sort_unstable_by_key(|(rank, tip)| (*rank, tip.corner, tip.near, tip.far));
    out.into_iter().map(|(_, tip)| tip).collect()
}

/// What the slides work with: the mesh's elements stay the same through
/// them, only its nodes move.
struct Slides<'a> {
    shape: &'a Shape<'a>,
    freedom: &'a [Freedom],
    /// The elements round every node of the elements at the tips' nodes.
    round: &'a IdMap<usize, Vec<usize>>,
    floors: &'a Floors,
}

/// The nodes and elements one node's slide changes.
struct Patch {
    /// The nodes that make way: those next to the node that may move, but for
    /// the tip's own.
    beside: Vec<usize>,
    /// The elements round those, the node and the tip's other one.
    elements: Vec<usize>,
}

impl Slides<'_> {
    fn patch(&self, mesh: &VolumeMesh, tip: Tip, node: usize) -> Patch {
        let mut beside: Vec<usize> = self.round[&node]
            .iter()
            .flat_map(|&e| corners4(&mesh.elements[e]))
            .filter(|&n| {
                ![tip.corner, tip.near, tip.far].contains(&n)
                    && !matches!(self.freedom[n], Freedom::Fixed)
            })
            .collect();
        beside.sort_unstable();
        beside.dedup();
        let mut elements: Vec<usize> = beside
            .iter()
            .chain([&tip.near, &tip.far])
            .flat_map(|n| self.round[n].iter().copied())
            .collect();
        elements.sort_unstable();
        elements.dedup();
        Patch { beside, elements }
    }

    /// Moves each of `nodes` in turn for the worst element round it, up to
    /// `steps` steps, held to no floor.
    fn settle(&self, mesh: &mut VolumeMesh, nodes: &[usize], steps: usize) {
        let floors = Floors::none();
        for &n in nodes {
            if matches!(self.freedom[n], Freedom::Fixed) {
                continue;
            }
            let star = places(mesh, &self.round[&n], n);
            let from = (mesh.nodes[n], [0.0; 3]);
            let aim = (Aim::Ratio, &floors);
            if let Some((to, _)) = descend(self.shape, self.freedom[n], &star, from, steps, aim) {
                mesh.nodes[n] = to;
            }
        }
    }

    /// Slides `node`, one of the two beside `tip`'s corner, to the other
    /// one's distance or as far on the way as is best (see the module);
    /// whether it is anywhere better than it was. The mesh is as it was when
    /// not.
    fn slide(&self, mesh: &mut VolumeMesh, tip: Tip, node: usize, patch: &Patch) -> bool {
        let other = if node == tip.near { tip.far } else { tip.near };
        let corner = mesh.nodes[tip.corner];
        let from = mesh.nodes[node];
        let start = v3::distance(corner, from);
        let end = v3::distance(corner, mesh.nodes[other]);
        let length = mean_edge(&places(mesh, &self.round[&node], node), from);

        let mut moving = patch.beside.clone();
        moving.extend([node, other]);
        let was: Vec<Vec3> = moving.iter().map(|&n| mesh.nodes[n]).collect();
        let measured =
            |mesh: &VolumeMesh| Place::of(patch.elements.iter().map(|&e| form_of(mesh, e)));
        let before = measured(mesh);
        // The better places passed, with the worst radius ratio there: the
        // best last.
        let mut found: Vec<(f64, Vec<Vec3>)> = Vec::new();
        let look = |mesh: &VolumeMesh, found: &mut Vec<(f64, Vec<Vec3>)>| {
            let now = measured(mesh);
            let best = found.last().map_or(before.low.ratio, |x| x.0);
            if now.low.ratio > best + FLIP_GAIN && self.floors.allows(&now, &before) {
                let nodes = moving.iter().map(|&n| mesh.nodes[n]).collect();
                found.push((now.low.ratio, nodes));
            }
        };
        for step in 1..=STEPS {
            let Some(way) = v3::unit(v3::sub(mesh.nodes[node], corner)) else {
                break;
            };
            let reach = start + (end - start) * step as f64 / STEPS as f64;
            let to = v3::add_scaled(corner, way, reach);
            let Some(to) = put_back(self.shape, self.freedom[node], from, length, to) else {
                break;
            };
            mesh.nodes[node] = to;
            // Past what the nodes round it made way for.
            if self.round[&node]
                .iter()
                .any(|&e| form_of(mesh, e).least() <= FLAT)
            {
                break;
            }
            self.settle(mesh, &patch.beside, FOLLOW_STEPS);
            look(mesh, &mut found);
        }
        if let Some((_, best)) = found.last() {
            put(mesh, &moving, best);
            for _ in 0..SETTLE_ROUNDS {
                self.settle(mesh, &moving, LIFT_STEPS);
                look(mesh, &mut found);
            }
        }
        while let Some((_, places)) = found.pop() {
            put(mesh, &moving, &was);
            if self.carry(mesh, &moving, &places, &patch.elements) {
                return true;
            }
        }
        put(mesh, &moving, &was);
        false
    }

    /// The corner nodes `moving` to `to`, their edges' mid nodes with them:
    /// one that is where it belongs goes where it belongs now, one that is not
    /// by half its edge's ends' moves. Whether every element of `elements`,
    /// those round the nodes, is valid then and no edge on a free-form face
    /// cuts further across it; otherwise all is as it was.
    fn carry(
        &self,
        mesh: &mut VolumeMesh,
        moving: &[usize],
        to: &[Vec3],
        elements: &[usize],
    ) -> bool {
        let bulges = |mesh: &VolumeMesh| -> Vec<_> {
            moving
                .iter()
                .map(|&n| {
                    let at = (n, mesh.nodes[n]);
                    bulge(mesh, self.shape, &self.round[&n], at, self.freedom[n])
                })
                .collect()
        };
        let depths = bulges(mesh);
        let was: IdMap<usize, Vec3> = moving.iter().map(|&n| (n, mesh.nodes[n])).collect();
        put(mesh, moving, to);
        let mut mids: IdMap<usize, Vec3> = IdMap::default();
        let mut placed = true;
        for &e in elements {
            let element = mesh.elements[e];
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b, mid) = (element[*i], element[*j], element[4 + k]);
                if mids.contains_key(&mid) || !(was.contains_key(&a) || was.contains_key(&b)) {
                    continue;
                }
                let (new_a, new_b) = (mesh.nodes[a], mesh.nodes[b]);
                let old_a = was.get(&a).copied().unwrap_or(new_a);
                let old_b = was.get(&b).copied().unwrap_or(new_b);
                let at = mesh.nodes[mid];
                let belonged = self
                    .shape
                    .mid(a, b, old_a, old_b)
                    .is_some_and(|q| v3::distance(at, q) <= SNAPPED * v3::distance(old_a, old_b));
                let place = if belonged {
                    self.shape.mid(a, b, new_a, new_b)
                } else {
                    let ends = v3::add(v3::sub(new_a, old_a), v3::sub(new_b, old_b));
                    Some(v3::add_scaled(at, ends, 0.5))
                };
                mids.insert(mid, at);
                match place {
                    Some(q) => mesh.nodes[mid] = q,
                    None => placed = false,
                }
            }
        }
        let within = |mesh: &VolumeMesh| {
            let after = bulges(mesh);
            depths.iter().zip(after).all(|(old, new)| old.allows(new))
        };
        if placed && within(mesh) && elements.iter().all(|&e| valid(mesh, e)) {
            return true;
        }
        for (n, at) in was.into_iter().chain(mids) {
            mesh.nodes[n] = at;
        }
        false
    }
}

/// The nodes `nodes` at `places`.
fn put(mesh: &mut VolumeMesh, nodes: &[usize], places: &[Vec3]) {
    for (&n, &p) in nodes.iter().zip(places) {
        mesh.nodes[n] = p;
    }
}

/// Makes the nodes beside the narrow tips' corners level where a weak element
/// ([`weak_elements`]) fills the tip and that makes the elements there better
/// (see the module); returns the slides. A tip that `quiet` says had none with
/// the same round it is left out.
pub(super) fn level(
    mesh: &mut VolumeMesh,
    run: &Run,
    quiet: &mut Quiet,
) -> Result<usize, MeshError> {
    let shapes = forms(mesh);
    let floors = Floors::of(&Place::of(shapes.iter().copied()), run.care);
    let weak = weak_elements(&shapes, Aim::Ratio, &floors);
    if weak.is_empty() {
        return Ok(0);
    }
    let shape = Shape::new(mesh, run.surfaces, run.reference);
    let mut freedom = free_moves(mesh, run.surfaces, &shape);
    arcs::free(mesh, &shape, &mut freedom);
    let tips = tips(mesh, &shape, &freedom, &weak);
    if tips.is_empty() {
        return Ok(0);
    }
    // The elements at the tips' nodes, and those round every corner of them.
    let ends: IdSet<usize> = tips.iter().flat_map(|tip| [tip.near, tip.far]).collect();
    let at_ends: Vec<usize> = (0..mesh.elements.len())
        .filter(|&e| corners4(&mesh.elements[e]).iter().any(|n| ends.contains(n)))
        .collect();
    let round = round_corners(mesh, &at_ends);
    let slides = Slides {
        shape: &shape,
        freedom: &freedom,
        round: &round,
        floors: &floors,
    };
    let mut levelled = 0;
    for Tip { corner, near, far } in tips {
        run.control.check()?;
        // As it is now: a node beside two tips, one at either end of its
        // edge, may have made this one level with its slide for the other.
        let Some(tip) = uneven(mesh, corner, near, far) else {
            continue;
        };
        for node in [tip.near, tip.far] {
            if matches!(freedom[node], Freedom::Fixed) {
                continue;
            }
            let patch = slides.patch(mesh, tip, node);
            let signature = together(mesh, &patch.elements);
            let key = (tip.corner, node);
            if quiet.levelled.in_vain(&key, signature, floors) {
                continue;
            }
            if slides.slide(mesh, tip, node, &patch) {
                levelled += 1;
                break;
            }
            quiet.levelled.remember(key, signature, floors);
        }
    }
    Ok(levelled)
}

#[cfg(test)]
mod tests {
    use super::super::boundary::{LIFT_PASSES, lift};
    use super::super::{Care, measures};
    use super::*;
    use crate::chords::tests::tet10;
    use crate::surface::FaceSurface;
    use crate::volume::MeshControl;

    /// A tip of 14° between two edges of a plane face, its corner node 0: node
    /// 1 at 1.2 mm along one edge, which ends 3 mm out at node 2, and node 3
    /// at 1.7 mm, the other edge's end. Node 4 lies 2 mm under the first edge,
    /// on the plane below it, and node 5 inside, 0.3 mm from node 1. The
    /// first edge's other end is a narrow tip too, of 17°: node 1 lies 1.8 mm
    /// from node 2 and node 3 1.41 mm.
    fn narrow_tip() -> (VolumeMesh, Vec<FaceSurface>) {
        let (sin, cos) = 14f64.to_radians().sin_cos();
        let p = [
            [0.0, 0.0, 0.0],
            [0.0, 1.2, 0.0],
            [0.0, 3.0, 0.0],
            [1.7 * sin, 1.7 * cos, 0.0],
            [0.0, 1.5, -2.0],
            [0.12, 1.35, -0.25],
        ];
        let elements = [
            [0, 3, 1, 5],
            [1, 3, 2, 5],
            [0, 1, 4, 5],
            [1, 2, 4, 5],
            [0, 4, 3, 5],
            [2, 3, 4, 5],
        ];
        let mesh = tet10(&p, &elements, &|c| {
            let has = |n: usize| c.contains(&n);
            match (has(5), has(3), has(4)) {
                (true, ..) => None,
                (false, true, true) => Some(if has(0) { 2 } else { 3 }),
                (false, _, below) => Some(u32::from(below)),
            }
        });
        let plane = |[a, b, c]: [usize; 3]| FaceSurface::Plane {
            point: p[a],
            normal: v3::cross(v3::sub(p[b], p[a]), v3::sub(p[c], p[a])),
        };
        let surfaces = vec![
            plane([0, 3, 2]),
            plane([0, 2, 4]),
            plane([0, 4, 3]),
            plane([2, 3, 4]),
        ];
        (mesh, surfaces)
    }

    fn run<'a>(surfaces: &'a [FaceSurface], control: &'a MeshControl) -> Run<'a> {
        Run {
            surfaces,
            reference: None,
            control,
            care: Care::Usual,
        }
    }

    /// The nearer node beside the tip's corner, with an inner node in its
    /// way: slid alone to 1.7 mm it leaves the worst element at 0.047 (0.062
    /// before), one node at a time the two end at 0.079, together at 0.17,
    /// node 1 at 1.61 mm. The tip at the edge's other end is level with that,
    /// at 1.39 and 1.41 mm, so it asks for no slide of its own.
    #[test]
    fn the_nearer_node_beside_a_narrow_tip_goes_out_with_those_in_its_way() {
        let (mut mesh, surfaces) = narrow_tip();
        assert_eq!(mesh.boundary.len(), 6);
        let before = measures(&mesh).low.ratio;
        assert!((before - 0.0616).abs() < 1e-3, "{before}");
        let mut alone = mesh.clone();
        alone.nodes[1] = [0.0, 1.7, 0.0];
        assert!(measures(&alone).low.ratio < before);

        let control = MeshControl::new();
        let run = run(&surfaces, &control);
        let mut apart = mesh.clone();
        let quiet = &mut Quiet::default();
        assert!(lift(&mut apart, &run, Aim::Ratio, LIFT_PASSES, quiet).is_ok());
        let apart = measures(&apart).low.ratio;
        assert!(apart < 0.1, "{apart}");

        let slides = level(&mut mesh, &run, &mut Quiet::default());
        assert!(matches!(slides, Ok(1)), "{slides:?}");
        let after = measures(&mesh).low.ratio;
        assert!(after > 0.14, "{after}");
        let p = mesh.nodes[1];
        assert!(p[0].abs() < 1e-12 && p[2].abs() < 1e-12, "{p:?}");
        assert!(p[1] > 1.4 && p[1] < 1.75, "{p:?}");
        // The nodes that end a curve stay, and the mid nodes are at their
        // edges' middles.
        let (start, _) = narrow_tip();
        for n in [0, 2, 3, 4] {
            assert_eq!(mesh.nodes[n], start.nodes[n]);
        }
        for element in &mesh.elements {
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let ends = v3::add(mesh.nodes[element[*i]], mesh.nodes[element[*j]]);
                let off = v3::distance(mesh.nodes[element[4 + k]], v3::scale(ends, 0.5));
                assert!(off < 1e-12, "{off}");
            }
        }
        assert!((0..6).all(|e| valid(&mesh, e)));
    }

    /// Nothing to do in a tip whose nodes are level: of the two at the ends of
    /// node 1's edge only the other one is left then.
    #[test]
    fn a_level_tip_is_left_alone() {
        let (mut mesh, surfaces) = narrow_tip();
        mesh.nodes[1] = [0.0, 1.69, 0.0];
        let shape = Shape::new(&mesh, &surfaces, None);
        let freedom = free_moves(&mesh, &surfaces, &shape);
        let all: Vec<usize> = (0..6).collect();
        let tip = |corner, near, far| Tip { corner, near, far };
        let of = |mesh: &VolumeMesh, weak: &[usize]| tips(mesh, &shape, &freedom, weak);
        assert_eq!(uneven(&mesh, 0, 1, 3), None);
        assert_eq!(of(&mesh, &all), vec![tip(2, 1, 3)]);
        mesh.nodes[1] = [0.0, 1.2, 0.0];
        assert_eq!(of(&mesh, &all), vec![tip(0, 1, 3), tip(2, 3, 1)]);
        // Only where a weak element fills it, the weakest one's first: the
        // first element fills the one, the second the other.
        assert_eq!(of(&mesh, &[1, 0]), vec![tip(2, 3, 1), tip(0, 1, 3)]);
        assert_eq!(of(&mesh, &all[..1]), vec![tip(0, 1, 3)]);
        assert!(of(&mesh, &all[2..]).is_empty());
    }
}
