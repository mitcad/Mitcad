use super::*;
use crate::size::UniformSize;
use crate::tet::geometry::sin_cos;

/// A parametric patch: `f(s, t)` for `s, t` in `[0, 1]`, its tessellation (`n × m` cells, two
/// triangles each, counterclockwise about `normal_sign · (∂f/∂s × ∂f/∂t)`), and its boundary
/// sampled `(nu, nv)` times along s and t, counterclockwise from (0, 0).
struct Patch {
    points: Vec<P>,
    triangles: Vec<[u32; 3]>,
    surface: Option<AnalyticSurface>,
    f: Box<dyn Fn(f64, f64) -> P>,
}

impl Patch {
    fn new(f: impl Fn(f64, f64) -> P + 'static, n: usize, m: usize, surface: Option<AnalyticSurface>) -> Patch {
        let mut points = Vec::new();
        for j in 0..=m {
            for i in 0..=n {
                points.push(f(i as f64 / n as f64, j as f64 / m as f64));
            }
        }
        let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
        let mut triangles = Vec::new();
        for j in 0..m {
            for i in 0..n {
                triangles.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
                triangles.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        Patch { points, triangles, surface, f: Box::new(f) }
    }

    fn face(&self) -> CurvedFace<'_> {
        CurvedFace { points: &self.points, triangles: &self.triangles, surface: self.surface }
    }

    /// The boundary, counterclockwise: `nu` steps along s at t = 0, `nv` up s = 1, back, down.
    fn boundary(&self, nu: usize, nv: usize) -> Vec<P> {
        let f = &self.f;
        let mut out = Vec::new();
        for i in 0..nu {
            out.push(f(i as f64 / nu as f64, 0.0));
        }
        for j in 0..nv {
            out.push(f(1.0, j as f64 / nv as f64));
        }
        for i in 0..nu {
            out.push(f(1.0 - i as f64 / nu as f64, 1.0));
        }
        for j in 0..nv {
            out.push(f(0.0, 1.0 - j as f64 / nv as f64));
        }
        out
    }
}

fn cylinder_patch() -> Patch {
    // A quarter of a cylinder r 10 about z, 20 tall: s round, t up; outward normal.
    let r = 10.0;
    let f = move |s: f64, t: f64| {
        let (sn, cs) = sin_cos(s * std::f64::consts::FRAC_PI_2);
        [r * cs, r * sn, 20.0 * t]
    };
    Patch::new(f, 24, 6, Some(AnalyticSurface::Cylinder { origin: [0.0; 3], axis: [0.0, 0.0, 1.0], radius: r }))
}

fn sphere_patch() -> Patch {
    // Longitude 0..90°, latitude −40°..40° of a sphere r 10.
    let r = 10.0;
    let f = move |s: f64, t: f64| {
        let (so, co) = sin_cos(s * std::f64::consts::FRAC_PI_2);
        let (sa, ca) = sin_cos((t - 0.5) * 80f64.to_radians());
        [r * ca * co, r * ca * so, r * sa]
    };
    Patch::new(f, 24, 24, Some(AnalyticSurface::Sphere { center: [0.0; 3], radius: r }))
}

fn torus_patch() -> Patch {
    // Ring 0..90°, tube −90°..90° (the outer half) of a torus R 20, r 6.
    let (big, small) = (20.0, 6.0);
    let f = move |s: f64, t: f64| {
        let (so, co) = sin_cos(s * std::f64::consts::FRAC_PI_2);
        let (st, ct) = sin_cos((t - 0.5) * std::f64::consts::PI);
        let rho = big + small * ct;
        [rho * co, rho * so, small * st]
    };
    Patch::new(f, 32, 16, Some(AnalyticSurface::Torus { center: [0.0; 3], axis: [0.0, 0.0, 1.0], major: big, minor: small }))
}

fn fillet_patch() -> Patch {
    // A fillet: a quarter cylinder of radius 3 along x, 40 long, concave side out.
    let r = 3.0;
    let f = move |s: f64, t: f64| {
        let (sn, cs) = sin_cos(t * std::f64::consts::FRAC_PI_2);
        [40.0 * s, r - r * sn, r - r * cs]
    };
    Patch::new(f, 40, 8, Some(AnalyticSurface::Cylinder { origin: [0.0, r, r], axis: [1.0, 0.0, 0.0], radius: r }))
}

fn on_surface(mesh: &CurvedQuadMesh, s: &AnalyticSurface, tol: f64) {
    for (k, p) in mesh.nodes.iter().enumerate() {
        let q = s.project(*p).unwrap();
        assert!(dist(*p, q) < tol, "node {k} at {p:?} is {} off the surface", dist(*p, q));
    }
}

fn area(mesh: &CurvedQuadMesh) -> f64 {
    mesh.quads
        .iter()
        .map(|q| {
            let c = q.map(|v| mesh.nodes[v as usize]);
            0.5 * norm(cross(sub(c[2], c[0]), sub(c[3], c[1])))
        })
        .sum()
}

fn check(name: &str, patch: &Patch, exact_area: f64, size: f64, nu: usize, nv: usize) {
    let boundary = patch.boundary(nu, nv);
    let s = patch.surface.unwrap();
    let opts = QuadOptions::default();
    // Free.
    let free = curved_free_quad_mesh(&patch.face(), std::slice::from_ref(&boundary), &UniformSize(size), &opts).unwrap();
    assert_eq!(&free.nodes[..boundary.len()], &boundary[..], "{name}: boundary kept");
    on_surface(&free, &s, 1e-9 * exact_area.sqrt());
    assert!(free.stats.min_scaled_jacobian > 0.2, "{name} free: {:?}", free.stats);
    let a = area(&free);
    assert!((a - exact_area).abs() < 0.03 * exact_area, "{name} free: area {a} vs {exact_area}");
    // Elements about the target size.
    let expect = exact_area / (size * size);
    assert!((0.5 * expect..2.0 * expect).contains(&(free.quads.len() as f64)), "{name} free: {} quads, ~{expect} expected", free.quads.len());
    // Deterministic.
    let again = curved_free_quad_mesh(&patch.face(), std::slice::from_ref(&boundary), &UniformSize(size), &opts).unwrap();
    assert_eq!(free, again, "{name}");
    // Mapped.
    let mapped = curved_mapped_quad_mesh(&patch.face(), &boundary, [0, nu, nu + nv, 2 * nu + nv], &opts).unwrap();
    assert_eq!(mapped.mesh.quads.len(), nu * nv, "{name}");
    assert_eq!(&mapped.mesh.nodes[..boundary.len()], &boundary[..], "{name}: boundary kept");
    on_surface(&mapped.mesh, &s, 1e-9 * exact_area.sqrt());
    assert!(mapped.mesh.stats.min_scaled_jacobian > 0.5, "{name} mapped: {:?}", mapped.mesh.stats);
    let a = area(&mapped.mesh);
    assert!((a - exact_area).abs() < 0.03 * exact_area, "{name} mapped: area {a} vs {exact_area}");
}

#[test]
fn cylinder_face() {
    let p = cylinder_patch();
    let f = p.face();
    let flat = Flat::new(&f).unwrap();
    // A cylinder is developable: the flattening keeps lengths.
    assert!((flat.scale.iter().fold(0.0_f64, |m, &s| m.max(s)) / flat.scale.iter().fold(f64::INFINITY, |m, &s| m.min(s)) - 1.0).abs() < 1e-6);
    check("cylinder", &p, 10.0 * std::f64::consts::FRAC_PI_2 * 20.0, 1.5, 12, 14);
}

#[test]
fn sphere_face() {
    let a = 10.0 * 10.0 * std::f64::consts::FRAC_PI_2 * 2.0 * 40f64.to_radians().sin();
    check("sphere", &sphere_patch(), a, 1.2, 14, 12);
}

#[test]
fn torus_face() {
    // Area of the outer half: ∫∫ (R + r cos t) r dt dφ over t ∈ [−π/2, π/2], φ ∈ [0, π/2].
    let a = std::f64::consts::FRAC_PI_2 * 6.0 * (20.0 * std::f64::consts::PI + 2.0 * 6.0);
    check("torus", &torus_patch(), a, 1.5, 22, 12);
}

#[test]
fn fillet_face() {
    check("fillet", &fillet_patch(), 40.0 * 3.0 * std::f64::consts::FRAC_PI_2, 0.6, 60, 8);
}

#[test]
fn face_normal_sets_the_corner_order() {
    // The same cylinder patch with its triangles reversed (normal inward): quads turn the other
    // way in space, each counterclockwise about its own face's normal.
    let p = cylinder_patch();
    let reversed: Vec<[u32; 3]> = p.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
    let face = CurvedFace { points: &p.points, triangles: &reversed, surface: p.surface };
    let mut boundary = p.boundary(12, 14);
    boundary.reverse();
    let out = curved_free_quad_mesh(&face, std::slice::from_ref(&boundary), &UniformSize(1.5), &QuadOptions::default()).unwrap();
    let outward = curved_free_quad_mesh(&p.face(), &[p.boundary(12, 14)], &UniformSize(1.5), &QuadOptions::default()).unwrap();
    let normal_of = |m: &CurvedQuadMesh| {
        let c = m.quads[0].map(|v| m.nodes[v as usize]);
        let n = cross(sub(c[2], c[0]), sub(c[3], c[1]));
        let mid = scale(add(add(c[0], c[1]), add(c[2], c[3])), 0.25);
        dot(n, [mid[0], mid[1], 0.0])
    };
    assert!(normal_of(&outward) > 0.0);
    assert!(normal_of(&out) < 0.0);
}

#[test]
fn a_whole_tube_is_refused_with_a_reason() {
    // A whole cylinder between two rims (an annulus; no cut): it can't be flattened.
    let r = 10.0;
    let n = 24;
    let mut points = Vec::new();
    for j in 0..=4 {
        for i in 0..n {
            let (sn, cs) = sin_cos(i as f64 / n as f64 * std::f64::consts::TAU - std::f64::consts::PI);
            points.push([r * cs, r * sn, 5.0 * j as f64]);
        }
    }
    let mut triangles = Vec::new();
    for j in 0..4u32 {
        for i in 0..n as u32 {
            let (a, b) = (j * n as u32 + i, j * n as u32 + (i + 1) % n as u32);
            let (c, d) = (a + n as u32, b + n as u32);
            triangles.push([a, b, d]);
            triangles.push([a, d, c]);
        }
    }
    let face = CurvedFace { points: &points, triangles: &triangles, surface: None };
    let rim = |z: f64| (0..n).map(|i| points[i].map(|x| x)).map(|p| [p[0], p[1], z]).collect::<Vec<_>>();
    let e = curved_free_quad_mesh(&face, &[rim(0.0), rim(20.0)], &UniformSize(2.0), &QuadOptions::default()).unwrap_err();
    assert!(matches!(e, Error::Unsupported(_)), "{e}");
    assert!(e.to_string().contains("split"), "{e}");
}

#[test]
fn hostile_input_is_refused() {
    let p = cylinder_patch();
    let b = p.boundary(12, 14);
    let opts = QuadOptions::default();
    let empty: [[u32; 3]; 0] = [];
    let bad_index = [[0u32, 1, 9999]];
    let repeated = [[0u32, 0, 1]];
    for tris in [&empty[..], &bad_index[..], &repeated[..]] {
        let face = CurvedFace { points: &p.points, triangles: tris, surface: None };
        assert!(curved_free_quad_mesh(&face, std::slice::from_ref(&b), &UniformSize(1.5), &opts).is_err());
    }
    let mut nan = p.points.clone();
    nan[3][1] = f64::NAN;
    let face = CurvedFace { points: &nan, triangles: &p.triangles, surface: None };
    assert!(curved_free_quad_mesh(&face, std::slice::from_ref(&b), &UniformSize(1.5), &opts).is_err());
    // Boundary nodes off the face.
    let mut off = b.clone();
    off[5] = [100.0, 100.0, 100.0];
    assert!(curved_free_quad_mesh(&p.face(), &[off], &UniformSize(1.5), &opts).is_err());
    let mut nan_b = b.clone();
    nan_b[2][0] = f64::NAN;
    assert!(curved_free_quad_mesh(&p.face(), &[nan_b], &UniformSize(1.5), &opts).is_err());
    // Odd loop, bad corners.
    assert!(curved_free_quad_mesh(&p.face(), &[b[..b.len() - 1].to_vec()], &UniformSize(1.5), &opts).is_err());
    assert!(curved_mapped_quad_mesh(&p.face(), &b, [0, 12, 26, 37], &opts).is_err());
    // A size that would need too many elements.
    let small = QuadOptions { max_elements: 100, ..QuadOptions::default() };
    assert!(curved_free_quad_mesh(&p.face(), std::slice::from_ref(&b), &UniformSize(0.05), &small).is_err());
}

/// A triangle soup (three points per triangle, as a kernel tessellates) of the cylinder patch
/// (face 0) with a square hole of 2 × 2 cells in the middle, and a flat strip (face 1) along
/// its t = 0 rim.
fn soup_with_hole() -> (Vec<P>, Vec<[u32; 3]>, Vec<u32>) {
    let cyl = cylinder_patch();
    let (n, m) = (24usize, 6usize);
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    let mut faces = Vec::new();
    let mut push = |t: [P; 3], f: u32, positions: &mut Vec<P>| {
        let k = positions.len() as u32;
        positions.extend(t);
        triangles.push([k, k + 1, k + 2]);
        faces.push(f);
    };
    for (c, t) in cyl.triangles.iter().enumerate() {
        let cell = c / 2;
        let (i, j) = (cell % n, cell / n);
        if (11..13).contains(&i) && (2..4).contains(&j) {
            continue;
        }
        push(t.map(|v| cyl.points[v as usize]), 0, &mut positions);
    }
    let _ = m;
    // The strip: below the rim, from z = 0 down to z = −5 (its own outward side is −y... any).
    let f = &cyl.f;
    for i in 0..n {
        let (a, b) = (f(i as f64 / n as f64, 0.0), f((i + 1) as f64 / n as f64, 0.0));
        let (c, d) = ([b[0], b[1], -5.0], [a[0], a[1], -5.0]);
        push([a, d, c], 1, &mut positions);
        push([a, c, b], 1, &mut positions);
    }
    (positions, triangles, faces)
}

#[test]
fn a_face_of_a_body_with_a_hole_meshes_and_reports_its_neighbour() {
    let (positions, triangles, faces) = soup_with_hole();
    let s = cylinder_patch().surface;
    let face = BodyFace { positions: &positions, triangles: &triangles, tri_face: &faces, face: 0, surface: s, tolerance: 1e-6 };
    let m = face_quad_mesh(&face, 1.5, &QuadOptions::default()).unwrap();
    let mesh = m.mesh.clone();
    on_surface(&mesh, &s.unwrap(), 1e-8);
    assert!(mesh.stats.min_scaled_jacobian > 0.2, "{:?}", mesh.stats);
    // Area: the patch less the hole (2 × 2 cells of 1/24 of a quarter turn by 20/6).
    let cell = 10.0 * std::f64::consts::FRAC_PI_2 / 24.0 * 20.0 / 6.0;
    let want = 10.0 * std::f64::consts::FRAC_PI_2 * 20.0 - 4.0 * cell * (1.0 + 1e-3);
    let got = area(&mesh);
    assert!((got - want).abs() < 0.03 * want, "area {got} vs {want}");
    // Edges on the strip's rim (z = 0) say face 1, and they cover the rim: a quarter turn.
    let rim: f64 = m
        .edges
        .iter()
        .filter(|e| e.2 == 1)
        .map(|&(e, k, _)| {
            let q = mesh.quads[e];
            let (a, b) = (mesh.nodes[q[k as usize - 1] as usize], mesh.nodes[q[k as usize % 4] as usize]);
            assert!(a[2].abs() < 1e-9 && b[2].abs() < 1e-9);
            dist(a, b)
        })
        .sum();
    assert!((rim - 10.0 * std::f64::consts::FRAC_PI_2).abs() < 0.05, "rim {rim}");
    // The same face again gives the same mesh.
    assert_eq!(m, face_quad_mesh(&face, 1.5, &QuadOptions::default()).unwrap());
}

#[test]
fn a_hole_given_first_is_still_a_hole() {
    let p = cylinder_patch();
    // The patch with the same square hole, welded.
    let (n, _) = (24usize, 6usize);
    let tris: Vec<[u32; 3]> = p
        .triangles
        .iter()
        .enumerate()
        .filter(|(c, _)| {
            let (i, j) = ((c / 2) % n, (c / 2) / n);
            !((11..13).contains(&i) && (2..4).contains(&j))
        })
        .map(|(_, t)| *t)
        .collect();
    let face = CurvedFace { points: &p.points, triangles: &tris, surface: p.surface };
    let id = |i: usize, j: usize| p.points[j * (n + 1) + i];
    let hole = vec![id(11, 2), id(12, 2), id(13, 2), id(13, 3), id(13, 4), id(12, 4), id(11, 4), id(11, 3)];
    let outer = p.boundary(12, 14);
    let a = curved_free_quad_mesh(&face, &[outer.clone(), hole.clone()], &UniformSize(1.5), &QuadOptions::default()).unwrap();
    let b = curved_free_quad_mesh(&face, &[hole.clone(), outer.clone()], &UniformSize(1.5), &QuadOptions::default()).unwrap();
    assert_eq!(&b.nodes[..hole.len()], &hole[..]);
    assert_eq!(&b.nodes[hole.len()..hole.len() + outer.len()], &outer[..]);
    assert!((area(&a) - area(&b)).abs() < 1e-9 * area(&a), "{} vs {}", area(&a), area(&b));
    assert_eq!(a.quads.len(), b.quads.len());
}

#[test]
fn long_thin_boxes_hit_the_grid_entry_limit_before_allocating() {
    // Strips across the whole width: each box touches a whole row of buckets.
    let n = 400_000;
    let boxes: Vec<([f64; 2], [f64; 2])> = (0..n).map(|i| ([0.0, i as f64 / n as f64], [1.0, (i + 1) as f64 / n as f64])).collect();
    assert!(matches!(Grid::new(&boxes), Err(Error::Limit(_))));
    // A small grid of the same kind is fine.
    assert!(Grid::new(&boxes[..1000]).is_ok());
}

#[test]
fn a_size_too_small_for_the_division_limit_is_refused() {
    let (positions, triangles, faces) = soup_with_hole();
    let face =
        BodyFace { positions: &positions, triangles: &triangles, tri_face: &faces, face: 0, surface: cylinder_patch().surface, tolerance: 1e-6 };
    for size in [1e-20, 1e-300] {
        assert!(matches!(face_quad_mesh(&face, size, &QuadOptions::default()), Err(Error::Limit(_))), "{size}");
    }
}

/// A flat four-sided face between the curve `y = 0.9 sin(πx²)` and the line `y = 1` (a thin
/// sliver, narrowest at `x ≈ 0.7`, where the bottom nodes' arc-length spacing shears the grid), as a triangle soup counterclockwise about +z.
fn sliver_soup() -> (Vec<P>, Vec<[u32; 3]>, Vec<u32>) {
    let n = 60usize;
    let at = |i: usize| i as f64 / n as f64;
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    for i in 0..n {
        let (x0, x1) = (at(i), at(i + 1));
        let [a, b] = [x0, x1].map(|x| [x, 0.9 * sin_cos(std::f64::consts::PI * x * x).0, 0.0]);
        let [c, d] = [[x1, 1.0, 0.0], [x0, 1.0, 0.0]];
        for t in [[a, b, c], [a, c, d]] {
            let k = positions.len() as u32;
            positions.extend(t);
            triangles.push([k, k + 1, k + 2]);
        }
    }
    let faces = vec![0; triangles.len()];
    (positions, triangles, faces)
}

/// A four-sided face whose transfinite grid folds is meshed free and says why; the mesh is valid.
#[test]
fn a_mapped_grid_that_folds_falls_back_to_free_and_reports_it() {
    let (positions, triangles, faces) = sliver_soup();
    let face = BodyFace { positions: &positions, triangles: &triangles, tri_face: &faces, face: 0, surface: None, tolerance: 1e-9 };
    let m = face_quad_mesh(&face, 0.1, &QuadOptions::default()).unwrap();
    let why = m.mapped_fallback.as_deref().expect("the mapped grid folds");
    assert!(why.contains("inverted") || why.contains("fold"), "{why}");
    assert!(!m.mesh.quads.is_empty());
    assert!(m.mesh.stats.min_scaled_jacobian > 0.0, "{:?}", m.mesh.stats);
}

/// A refusal that is not a fold (opposite sides divided unequally) propagates, never a fallback.
#[test]
fn a_mapped_refusal_other_than_a_fold_is_an_error() {
    let p = cylinder_patch();
    let f = p.face();
    let boundary = p.boundary(12, 14);
    let flat = Flat::new(&f).unwrap();
    let r = flat.mapped(&boundary, [0, 11, 26, 38], &QuadOptions::default());
    assert!(matches!(r, Err(Error::Invalid(_))), "{:?}", r.map(|m| m.is_ok()));
}
