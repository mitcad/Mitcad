// SPDX-License-Identifier: MIT
//! Two to four elements at a cylinder of radius 10 about Z, the smallest
//! meshes each operation has work on; every number is the case's own.

use std::collections::HashMap;

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use super::super::quiet::Quiet;
use super::super::weakest::weakest;
use super::super::{Care, Run, SPLIT_BELOW, Shape, forms, key3, ratio_of, signed, valid};
use super::{Aim, LIFT_PASSES};
use crate::curved::snap_vertices;
use crate::onto::Onto;
use crate::reference::Reference;
use crate::surface::{FaceSurface, Triangulation};
use crate::volume::{BoundaryTriangle, MeshControl, MeshError, VolumeMesh};

const RADIUS: f64 = 10.0;

fn run<'a>(
    surfaces: &'a [FaceSurface],
    reference: Option<&'a Reference>,
    control: &'a MeshControl,
) -> Run<'a> {
    Run {
        surfaces,
        reference,
        control,
        care: Care::Usual,
    }
}

/// [`super::split`] with nothing tried before.
fn split(mesh: &mut VolumeMesh, surfaces: &[FaceSurface], reference: Option<&Reference>) -> usize {
    let control = MeshControl::new();
    super::split(
        mesh,
        &run(surfaces, reference, &control),
        &mut Quiet::default(),
    )
}

/// The smoothing with nothing tried before.
fn smooth(
    mesh: &mut VolumeMesh,
    surfaces: &[FaceSurface],
    reference: Option<&Reference>,
) -> Result<usize, MeshError> {
    let control = MeshControl::new();
    super::super::smooth(
        mesh,
        &run(surfaces, reference, &control),
        &mut Quiet::default(),
    )
}

/// The point of the cylinder at this angle and height.
fn on(angle: f64, z: f64) -> Vec3 {
    [RADIUS * angle.cos(), RADIUS * angle.sin(), z]
}

fn radius(p: Vec3) -> f64 {
    p[0].hypot(p[1])
}

/// Tet10 elements on `corners`, every edge's mid node where it belongs on
/// `surfaces`; `sides` the boundary triangles by their corners and face.
fn mesh_of(
    corners: &[Vec3],
    elements: &[[usize; 4]],
    sides: &[([usize; 3], u32)],
    surfaces: &[FaceSurface],
    reference: Option<&Reference>,
) -> VolumeMesh {
    let tags: HashMap<[usize; 3], u32> = sides.iter().map(|&(t, f)| (key3(t), f)).collect();
    let mut mesh = VolumeMesh {
        nodes: corners.to_vec(),
        size: 1.0,
        ..VolumeMesh::default()
    };
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    for (e, &c) in elements.iter().enumerate() {
        let c = if signed(&c.map(|n| corners[n])) < 0.0 {
            [c[1], c[0], c[2], c[3]]
        } else {
            c
        };
        let mut element = [0usize; 10];
        element[..4].copy_from_slice(&c);
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (c[*i].min(c[*j]), c[*i].max(c[*j]));
            element[4 + k] = *mids.entry((a, b)).or_insert_with(|| {
                mesh.nodes
                    .push(v3::scale(v3::add(corners[a], corners[b]), 0.5));
                mesh.nodes.len() - 1
            });
        }
        for (local, face) in TET10_FACES.iter().enumerate() {
            if let Some(&face) = tags.get(&key3([0, 1, 2].map(|k| element[face[k]]))) {
                mesh.boundary.push(BoundaryTriangle {
                    element: e,
                    local,
                    face,
                });
            }
        }
        mesh.elements.push(element);
    }
    let shape = Shape::new(&mesh, surfaces, reference);
    let places: Vec<(usize, Vec3)> = mids
        .iter()
        .filter_map(|(&(a, b), &m)| Some((m, shape.mid(a, b, corners[a], corners[b])?)))
        .collect();
    for (m, p) in places {
        mesh.nodes[m] = p;
    }
    mesh
}

/// The plane through three points.
fn plane(a: Vec3, b: Vec3, c: Vec3) -> FaceSurface {
    FaceSurface::Plane {
        point: a,
        normal: v3::cross(v3::sub(b, a), v3::sub(c, a)),
    }
}

fn cylinder() -> FaceSurface {
    FaceSurface::Cylinder {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius: RADIUS,
    }
}

/// The cylinder's part from `low` to z = 6 as facets of 0.025 rad, face 0;
/// with `end` also the end at `low`, face 1, a fan on the same points.
fn facets(low: f64, end: bool) -> Triangulation {
    let (round, along) = (64u32, 12u32);
    let mut t = Triangulation::default();
    for j in 0..=along {
        for i in 0..=round {
            let angle = -0.8 + 1.6 * f64::from(i) / f64::from(round);
            let z = low + (6.0 - low) * f64::from(j) / f64::from(along);
            t.points.push(on(angle, z));
        }
    }
    let at = |i: u32, j: u32| j * (round + 1) + i;
    for j in 0..along {
        for i in 0..round {
            let quad = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            t.triangles.push([quad[0], quad[1], quad[2]]);
            t.triangles.push([quad[0], quad[2], quad[3]]);
            t.faces.extend([0, 0]);
        }
    }
    if end {
        t.points.push([0.0, 0.0, low]);
        let centre = (t.points.len() - 1) as u32;
        for i in 0..round {
            t.triangles.push([at(i + 1, 0), at(i, 0), centre]);
            t.faces.push(1);
        }
    }
    t
}

/// How far a facet of [`facets`] lies inside the cylinder at most.
fn sagitta() -> f64 {
    RADIUS * (1.0 - 0.0125f64.cos())
}

fn worst(mesh: &VolumeMesh) -> f64 {
    (0..mesh.elements.len())
        .map(|e| ratio_of(mesh, e))
        .fold(f64::INFINITY, f64::min)
}

/// The boundary triangles by their corners, with their faces.
fn sides_of(mesh: &VolumeMesh) -> Vec<([usize; 3], u32)> {
    let mut sides: Vec<([usize; 3], u32)> = mesh
        .boundary
        .iter()
        .map(|b| (super::side(&mesh.elements[b.element], b.local), b.face))
        .collect();
    sides.sort_unstable();
    sides
}

/// The mid node of the edge between `a` and `b`.
fn mid(mesh: &VolumeMesh, a: usize, b: usize) -> usize {
    mesh.elements
        .iter()
        .find_map(|e| {
            TET10_EDGES
                .iter()
                .position(|&[i, j]| key2(e[i], e[j]) == key2(a, b))
                .map(|k| e[4 + k])
        })
        .expect("the edge")
}

fn key2(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Two elements round the edge from 0 to 1, 1 rad along the cylinder: far
/// corners 2 and 3 on it 3.5 below and above, 4 inside the body.
fn round_an_edge(
    surface: FaceSurface,
    reference: Option<&Reference>,
) -> (VolumeMesh, Vec<FaceSurface>) {
    let p = [
        on(-0.5, 0.0),
        on(0.5, 0.0),
        on(0.0, -3.5),
        on(0.0, 3.5),
        [5.5, 0.0, 0.0],
    ];
    let surfaces = vec![
        surface,
        plane(p[0], p[2], p[4]),
        plane(p[2], p[1], p[4]),
        plane(p[1], p[3], p[4]),
        plane(p[3], p[0], p[4]),
    ];
    let sides = [
        ([0, 1, 2], 0),
        ([0, 1, 3], 0),
        ([0, 2, 4], 1),
        ([2, 1, 4], 2),
        ([1, 3, 4], 3),
        ([3, 0, 4], 4),
    ];
    let elements = [[0, 1, 2, 4], [0, 1, 3, 4]];
    let mesh = mesh_of(&p, &elements, &sides, &surfaces, reference);
    (mesh, surfaces)
}

/// Checks the split of [`round_an_edge`]'s mesh; the new node's place.
fn check_split(mesh: &VolumeMesh, first_new: usize) -> Vec3 {
    let m = first_new;
    assert_eq!(mesh.elements.len(), 4);
    assert!(worst(mesh) > 0.77, "{}", worst(mesh));
    assert!((0..4).all(|e| valid(mesh, e)));
    let expected = vec![
        ([0, 2, 4], 1),
        ([0, 2, m], 0),
        ([0, 3, 4], 4),
        ([0, 3, m], 0),
        ([1, 2, 4], 2),
        ([1, 2, m], 0),
        ([1, 3, 4], 3),
        ([1, 3, m], 0),
    ];
    assert_eq!(sides_of(mesh), expected);
    mesh.nodes[m]
}

/// Two elements round an edge on a cylinder (radius ratio 0.474 each): the
/// split puts a node on the cylinder in its middle by symmetry, four
/// elements of 0.775 in their place, both boundary triangles split with it
/// and every new edge on the face curved onto it.
#[test]
fn a_boundary_edge_on_a_cylinder_is_split_on_it() {
    let (mut mesh, surfaces) = round_an_edge(cylinder(), None);
    let before = worst(&mesh);
    assert!((before - 0.474).abs() < 1e-3, "{before}");
    let first_new = mesh.nodes.len();
    assert_eq!(split(&mut mesh, &surfaces, None), 1);
    let p = check_split(&mesh, first_new);
    assert!(v3::distance(p, [RADIUS, 0.0, 0.0]) < 1e-3, "{p:?}");
    for corner in 0..4 {
        let q = mesh.nodes[mid(&mesh, first_new, corner)];
        assert!((radius(q) - RADIUS).abs() < 1e-9, "{q:?}");
    }
    assert_eq!(mesh.straightened, 0);
}

/// The same edge on a free-form face: the new node on the body's reference
/// triangulation, the edges' mid nodes at their middles until the mesh is
/// finished; without the triangulation nothing is split.
#[test]
fn a_boundary_edge_on_a_free_form_face_is_split_on_its_reference() {
    let fine = Reference::new(&facets(-6.0, false), |f| f == 0);
    let (mut mesh, surfaces) = round_an_edge(FaceSurface::Other, Some(&fine));
    let mut alone = mesh.clone();
    let first_new = mesh.nodes.len();
    assert_eq!(split(&mut mesh, &surfaces, Some(&fine)), 1);
    let p = check_split(&mesh, first_new);
    let off = RADIUS - radius(p);
    assert!((-1e-9..=sagitta() + 1e-9).contains(&off), "{p:?} {off}");
    let middle = v3::scale(v3::add(p, mesh.nodes[0]), 0.5);
    let q = mesh.nodes[mid(&mesh, first_new, 0)];
    assert!(v3::distance(q, middle) < 1e-12, "{q:?}");

    split(&mut alone, &surfaces, None);
    assert!(
        sides_of(&alone).contains(&([0, 1, 2], 0)),
        "the edge on the free-form face is split without its reference"
    );
}

/// One element, or two with a node 4 between, at the rim of the cylinder's
/// end z = 0: 0 and 1 on the rim 0.9 rad apart, 2 on the cylinder above,
/// 3 on the end (face 1).
fn at_the_rim(
    surface: FaceSurface,
    reference: Option<&Reference>,
    between: Option<f64>,
) -> (VolumeMesh, Vec<FaceSurface>) {
    let mut p = vec![on(-0.45, 0.0), on(0.45, 0.0), on(0.0, 3.0), [6.5, 0.0, 0.0]];
    let surfaces = vec![
        surface,
        plane([0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        plane(p[0], p[2], p[3]),
        plane(p[1], p[3], p[2]),
    ];
    let mut sides = vec![([0, 2, 3], 2), ([1, 2, 3], 3)];
    let elements = if let Some(angle) = between {
        p.push(on(angle, 0.0));
        sides.extend([
            ([0, 4, 2], 0),
            ([4, 1, 2], 0),
            ([0, 4, 3], 1),
            ([4, 1, 3], 1),
        ]);
        vec![[0, 4, 2, 3], [4, 1, 2, 3]]
    } else {
        sides.extend([([0, 1, 2], 0), ([0, 1, 3], 1)]);
        vec![[0, 1, 2, 3]]
    };
    let mesh = mesh_of(&p, &elements, &sides, &surfaces, reference);
    (mesh, surfaces)
}

/// An element with an edge on the rim where a cylinder meets its end
/// (radius ratio 0.384): the split puts a node on the rim, two elements of
/// 0.760, one triangle of each face split with it.
#[test]
fn an_edge_between_a_cylinder_and_its_end_is_split_on_their_curve() {
    let fine = Reference::new(&facets(0.0, true), |f| f == 0);
    for (surface, reference, off) in [
        (cylinder(), None, 1e-6),
        (FaceSurface::Other, Some(&fine), sagitta() + 1e-9),
    ] {
        let (mut mesh, surfaces) = at_the_rim(surface, reference, None);
        let before = worst(&mesh);
        assert!((before - 0.3842).abs() < 1e-3, "{before}");
        let m = mesh.nodes.len();
        assert_eq!(split(&mut mesh, &surfaces, reference), 1);
        assert_eq!(mesh.elements.len(), 2);
        assert!(worst(&mesh) > 0.755, "{}", worst(&mesh));
        assert!((0..2).all(|e| valid(&mesh, e)));
        let p = mesh.nodes[m];
        assert!(p[2].abs() < 1e-9, "{p:?}");
        assert!((radius(p) - RADIUS).abs() <= off, "{p:?}");
        let expected = vec![
            ([0, 2, 3], 2),
            ([0, 2, m], 0),
            ([0, 3, m], 1),
            ([1, 2, 3], 3),
            ([1, 2, m], 0),
            ([1, 3, m], 1),
        ];
        assert_eq!(sides_of(&mesh), expected);
    }
}

/// Four elements round node 5, which lies on the cylinder 0.08 rad from
/// corner 1 where the middle between the four corners 0 to 3 is 0.4 rad
/// from it: radius ratios down to 0.057.
fn round_a_node(
    surface: FaceSurface,
    reference: Option<&Reference>,
) -> (VolumeMesh, Vec<FaceSurface>) {
    let p = [
        on(-0.4, 0.0),
        on(0.4, 0.0),
        on(0.0, -3.0),
        on(0.0, 3.0),
        [6.0, 0.0, 0.0],
        on(0.32, 0.3),
    ];
    let ring = [0, 2, 1, 3];
    let mut surfaces = vec![surface];
    let (mut elements, mut sides) = (Vec::new(), Vec::new());
    for k in 0..4 {
        let (a, b) = (ring[k], ring[(k + 1) % 4]);
        elements.push([5, a, b, 4]);
        sides.push(([5, a, b], 0));
        sides.push(([a, b, 4], 1 + k as u32));
        surfaces.push(plane(p[a], p[b], p[4]));
    }
    let mesh = mesh_of(&p, &elements, &sides, &surfaces, reference);
    (mesh, surfaces)
}

/// The smoothing moves a node inside a free-form face on the reference
/// triangulation, to the middle of its neighbours (worst radius ratio 0.057
/// to 0.767); without the triangulation it stays.
#[test]
fn a_node_on_a_free_form_face_moves_on_its_reference() {
    let fine = Reference::new(&facets(-6.0, false), |f| f == 0);
    let (mut mesh, surfaces) = round_a_node(FaceSurface::Other, Some(&fine));
    let before = worst(&mesh);
    assert!((before - 0.0573).abs() < 1e-3, "{before}");
    let mut alone = mesh.clone();
    assert_eq!(smooth(&mut alone, &surfaces, None), Ok(0));
    assert!(smooth(&mut mesh, &surfaces, Some(&fine)).is_ok_and(|n| n > 0));
    assert!(worst(&mesh) > 0.75, "{}", worst(&mesh));
    let p = mesh.nodes[5];
    let off = RADIUS - radius(p);
    assert!((-1e-9..=sagitta() + 1e-9).contains(&off), "{p:?} {off}");
}

/// So does a node on the edge between a free-form face and a plane one,
/// along that edge (worst radius ratio 0.211 to 0.758).
#[test]
fn a_node_on_a_free_form_faces_edge_moves_along_it() {
    let fine = Reference::new(&facets(0.0, true), |f| f == 0);
    let (mut mesh, surfaces) = at_the_rim(FaceSurface::Other, Some(&fine), Some(0.33));
    let before = worst(&mesh);
    assert!((before - 0.2112).abs() < 1e-3, "{before}");
    assert!(smooth(&mut mesh, &surfaces, Some(&fine)).is_ok_and(|n| n > 0));
    assert!(worst(&mesh) > 0.74, "{}", worst(&mesh));
    let p = mesh.nodes[4];
    assert!(p[2].abs() < 1e-9, "{p:?}");
    let off = RADIUS - radius(p);
    assert!((-1e-9..=sagitta() + 1e-9).contains(&off), "{p:?} {off}");
}

/// The same node by its angles: the smallest is 4.2° (0.078 of a regular
/// tetrahedron's sine). The moves for the angles put every one clear of the
/// reference meshes', and leave clear ones alone.
#[test]
fn a_node_is_lifted_for_its_elements_angles_until_they_are_clear() {
    let (mut mesh, surfaces) = round_a_node(cylinder(), None);
    let clearance = |mesh: &VolumeMesh| {
        forms(mesh)
            .into_iter()
            .map(|f| f.clearance())
            .fold(f64::INFINITY, f64::min)
    };
    let sharp = forms(&mesh)
        .iter()
        .map(|f| f.sharp)
        .fold(f64::INFINITY, f64::min);
    assert!((sharp - 0.078).abs() < 1e-3, "{sharp}");
    let control = MeshControl::new();
    let mut quiet = Quiet::default();
    let mut lift = |mesh: &mut VolumeMesh| {
        let run = run(&surfaces, None, &control);
        super::lift(mesh, &run, Aim::Angles, LIFT_PASSES, &mut quiet)
    };
    assert!(lift(&mut mesh).is_ok_and(|n| n > 0));
    assert!(clearance(&mesh) > 1.0, "{}", clearance(&mesh));
    assert!((radius(mesh.nodes[5]) - RADIUS).abs() < 1e-9);
    assert_eq!(lift(&mut mesh), Ok(0));
}

/// A node left 0.3 off a bore, 0.2 rad and 0.3 mm from the middle of its
/// neighbours, a wall of 1.2 behind it: 0.115. Put onto the bore where it is
/// the worst element falls to 0.026, so the snap leaves it. The worst
/// elements' moves slide it beside the bore to the middle (0.551), and from
/// there it goes onto the bore (0.458).
#[test]
fn a_node_off_its_surface_slides_beside_it_until_it_fits_there() {
    let corners = [
        on(-0.4, 0.0),
        on(0.4, 0.0),
        on(0.0, -3.0),
        on(0.0, 3.0),
        [RADIUS + 1.2, 0.0, 0.0],
        [9.7 * 0.2f64.cos(), 9.7 * 0.2f64.sin(), 0.3],
    ];
    let mut surfaces = vec![cylinder()];
    let (mut elements, mut sides) = (Vec::new(), Vec::new());
    for (face, [a, b]) in (1..).zip([[0, 2], [2, 1], [1, 3], [3, 0]]) {
        elements.push([5, a, b, 4]);
        sides.push(([5, a, b], 0));
        sides.push(([a, b, 4], face));
        surfaces.push(plane(corners[a], corners[b], corners[4]));
    }
    let mut mesh = mesh_of(&corners, &elements, &sides, &surfaces, None);
    // Its edges straight, as the snap leaves them.
    for other in 0..4 {
        let k = mid(&mesh, 5, other);
        mesh.nodes[k] = v3::scale(v3::add(mesh.nodes[5], mesh.nodes[other]), 0.5);
    }
    assert!((worst(&mesh) - 0.1149).abs() < 1e-3, "{}", worst(&mesh));
    let named = weakest(&mesh, &surfaces, 1);
    let off: f64 = named[0].off.iter().sum();
    assert!((off - 0.3).abs() < 1e-9, "{named:?}");
    let onto = Onto::new(&surfaces, None);
    let snap = |mesh: &mut VolumeMesh| snap_vertices(mesh, &onto, SPLIT_BELOW);
    assert_eq!(snap(&mut mesh), Ok(1));
    assert!((radius(mesh.nodes[5]) - 9.7).abs() < 1e-9);

    let control = MeshControl::new();
    let run = run(&surfaces, None, &control);
    let mut quiet = Quiet::default();
    let moves = super::lift(&mut mesh, &run, Aim::Ratio, LIFT_PASSES, &mut quiet);
    assert!(moves.is_ok_and(|n| n > 0));
    assert!((worst(&mesh) - 0.5513).abs() < 5e-3, "{}", worst(&mesh));
    let p = mesh.nodes[5];
    assert!((radius(p) - 9.7).abs() < 0.01, "{p:?}");
    assert!((0..4).all(|e| valid(&mesh, e)));

    assert_eq!(snap(&mut mesh), Ok(0));
    assert!((radius(mesh.nodes[5]) - RADIUS).abs() < 1e-9);
    assert!((worst(&mesh) - 0.4584).abs() < 5e-3, "{}", worst(&mesh));
    assert!((0..4).all(|e| valid(&mesh, e)));
}

/// A node on a cylinder with one edge kept straight for its elements'
/// validity: the smoothing leaves it (both ends of such an edge stay), the
/// worst elements' own moves take it, the straight edge still straight and
/// the others on the cylinder.
#[test]
fn a_node_with_an_edge_kept_straight_is_lifted_with_it() {
    let (mut mesh, surfaces) = round_a_node(cylinder(), None);
    let straight = mid(&mesh, 5, 1);
    let middle = |mesh: &VolumeMesh| v3::scale(v3::add(mesh.nodes[5], mesh.nodes[1]), 0.5);
    mesh.nodes[straight] = middle(&mesh);
    let named = weakest(&mesh, &surfaces, 1);
    assert_eq!(named[0].edges_kept_straight, 1, "{named:?}");
    let mut corners = named[0].corners.clone();
    corners.sort_unstable();
    assert_eq!(corners, ["corner", "corner", "corner", "cylinder"]);

    let control = MeshControl::new();
    assert_eq!(smooth(&mut mesh, &surfaces, None), Ok(0));
    let mut quiet = Quiet::default();
    let mut lift = |mesh: &mut VolumeMesh| {
        let run = run(&surfaces, None, &control);
        super::lift(mesh, &run, Aim::Ratio, LIFT_PASSES, &mut quiet)
    };
    assert!(lift(&mut mesh).is_ok_and(|n| n > 0));
    assert!(worst(&mesh) > 0.69, "{}", worst(&mesh));
    assert!((0..4).all(|e| valid(&mesh, e)));
    assert!((radius(mesh.nodes[5]) - RADIUS).abs() < 1e-9);
    assert!(v3::distance(mesh.nodes[straight], middle(&mesh)) < 1e-9);
    let q = mesh.nodes[mid(&mesh, 5, 0)];
    assert!((radius(q) - RADIUS).abs() < 1e-9, "{q:?}");
}
