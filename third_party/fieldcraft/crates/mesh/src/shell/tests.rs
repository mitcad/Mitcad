use super::*;

/// A soup of faces: positions, triangles, faces.
#[derive(Default)]
struct Soup {
    positions: Vec<P>,
    triangles: Vec<[u32; 3]>,
    tri_face: Vec<u32>,
}

impl Soup {
    /// A parallelogram from `o` along `u` and `v`, `n` × `m` cells of two triangles, on `face`.
    fn patch(&mut self, o: P, u: P, v: P, n: usize, m: usize, face: u32) {
        let base = self.positions.len() as u32;
        for j in 0..=m {
            for i in 0..=n {
                let (s, t) = (i as f64 / n as f64, j as f64 / m as f64);
                self.positions.push(add(o, add(scale(u, s), scale(v, t))));
            }
        }
        let id = |i: usize, j: usize| base + (j * (n + 1) + i) as u32;
        for j in 0..m {
            for i in 0..n {
                self.triangles.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
                self.triangles.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
                self.tri_face.extend([face, face]);
            }
        }
    }

    /// An open cylinder about Z of radius `r` and height `h`, `n` facets round, on `face`.
    fn cylinder(&mut self, r: f64, h: f64, n: usize, face: u32) {
        let base = self.positions.len() as u32;
        for k in 0..n {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            self.positions.push([r * a.cos(), r * a.sin(), 0.0]);
            self.positions.push([r * a.cos(), r * a.sin(), h]);
        }
        for k in 0..n as u32 {
            let (a0, a1) = (base + 2 * k, base + 2 * k + 1);
            let (b0, b1) = (base + 2 * ((k + 1) % n as u32), base + 2 * ((k + 1) % n as u32) + 1);
            self.triangles.push([a0, b0, b1]);
            self.triangles.push([a0, b1, a1]);
            self.tri_face.extend([face, face]);
        }
    }

    fn mesh(&self, analytic: &[Option<AnalyticSurface>], size: f64) -> Result<ShellMesh> {
        let input = ShellInput {
            positions: &self.positions,
            triangles: &self.triangles,
            tri_face: &self.tri_face,
            weld_distance: 1e-9,
            analytic,
            imprint_distance: 1e-6,
        };
        shell_mesh(&input, &ShellOptions { size, ..ShellOptions::default() })
    }
}

fn area(m: &ShellMesh) -> f64 {
    m.triangles.iter().map(|t| 0.5 * norm(normal(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize]))).sum()
}

/// Edge → number of triangles.
fn edge_uses(m: &ShellMesh) -> std::collections::BTreeMap<(u32, u32), usize> {
    let mut uses = std::collections::BTreeMap::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    uses
}

#[test]
fn a_flat_square_gets_triangles_of_the_size() {
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1, 1, 0);
    let m = s.mesh(&[None], 0.1).unwrap();
    assert!((area(&m) - 1.0).abs() < 1e-9, "area {}", area(&m));
    // About 1 / (√3/4 · 0.01) ≈ 231 triangles.
    assert!((150..=350).contains(&m.triangles.len()), "{} triangles", m.triangles.len());
    assert!(m.report.min_angle > 25.0, "{:?}", m.report);
    assert_eq!(m.report.curves, 4, "{:?}", m.report);
    assert_eq!(m.report.corners, 4);
    // Every edge length near the size.
    for ((a, b), _) in edge_uses(&m) {
        let l = dist(m.points[a as usize], m.points[b as usize]);
        assert!((0.05..=0.14).contains(&l), "edge {l}");
    }
    // The corners stay.
    for c in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
        assert!(m.points.contains(&c), "corner {c:?} lost");
    }
    // Every triangle still faces +Z.
    for t in &m.triangles {
        assert!(normal(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize])[2] > 0.0);
    }
    // The boundary edges are the curve edges, each on one of the four sides.
    let free = edge_uses(&m).values().filter(|u| **u == 1).count();
    assert_eq!(free, m.curve_edges.len());
    assert_eq!(free, m.report.free_edges);
}

#[test]
fn a_cylinder_lands_on_its_exact_surface() {
    let mut s = Soup::default();
    s.cylinder(1.0, 2.0, 24, 0);
    let cyl = AnalyticSurface::Cylinder { origin: [0.0; 3], axis: [0.0, 0.0, 1.0], radius: 1.0 };
    let m = s.mesh(&[Some(cyl)], 0.15).unwrap();
    // Nodes off the rims are on the cylinder; rim nodes on the facet polylines (within the
    // chord's sagitta).
    let sagitta = 1.0 - (std::f64::consts::PI / 24.0).cos();
    for p in &m.points {
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        let on_rim = p[2].abs() < 1e-12 || (p[2] - 2.0).abs() < 1e-12;
        if on_rim {
            assert!(r <= 1.0 + 1e-12 && r >= 1.0 - sagitta - 1e-12, "rim node at r {r}");
        } else {
            assert!((r - 1.0).abs() < 1e-9, "node at r {r}");
        }
    }
    // Two rims, as closed curves, and no seam.
    assert_eq!(m.report.curves, 2, "{:?}", m.report);
    assert!(m.curves.iter().all(|c| c.closed));
    let uses = edge_uses(&m);
    let free = uses.values().filter(|u| **u == 1).count();
    assert_eq!(free, m.curve_edges.len());
    assert!(uses.values().all(|u| *u <= 2));
    assert!(m.report.min_angle > 20.0, "{:?}", m.report);
}

#[test]
fn faces_meeting_at_an_edge_share_their_nodes() {
    // An L: a floor and a wall on two faces (two bodies), the wall's own copy of the shared edge.
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 3, 3, 0);
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 5, 2, 1);
    let m = s.mesh(&[None, None], 0.1).unwrap();
    let uses = edge_uses(&m);
    // Along y = 0, z = 0 every edge has one triangle of each face.
    let on_hinge = |a: u32, b: u32| [a, b].iter().all(|&v| m.points[v as usize][1].abs() < 1e-12 && m.points[v as usize][2].abs() < 1e-12);
    let hinge: Vec<_> = uses.iter().filter(|((a, b), _)| on_hinge(*a, *b)).collect();
    assert!(hinge.len() >= 7, "{} hinge edges", hinge.len());
    assert!(hinge.iter().all(|(_, u)| **u == 2), "{hinge:?}");
    // The two faces' areas are kept.
    let face_area = |f: u32| -> f64 {
        m.triangles
            .iter()
            .zip(&m.tri_face)
            .filter(|(_, g)| **g == f)
            .map(|(t, _)| 0.5 * norm(normal(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize])))
            .sum()
    };
    assert!((face_area(0) - 1.0).abs() < 1e-9 && (face_area(1) - 1.0).abs() < 1e-9);
}

#[test]
fn a_junction_of_three_sheets_stays_conforming() {
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2, 2, 0);
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], 3, 3, 1);
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 4, 1, 2);
    let m = s.mesh(&[None, None, None], 0.12).unwrap();
    let uses = edge_uses(&m);
    let junction = uses.values().filter(|u| **u == 3).count();
    assert!(junction >= 7, "{junction} junction edges");
    assert!(uses.values().all(|u| *u <= 3));
    assert!(m.report.junction_edges > 0);
}

/// The elements in each connected piece of `m`, largest first.
fn pieces(m: &ShellMesh) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..m.points.len()).collect();
    fn root(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for t in &m.triangles {
        for k in 1..3 {
            let (a, b) = (root(&mut parent, t[0] as usize), root(&mut parent, t[k] as usize));
            parent[a] = b;
        }
    }
    let mut count = std::collections::BTreeMap::new();
    for t in &m.triangles {
        *count.entry(root(&mut parent, t[0] as usize)).or_insert(0) += 1;
    }
    let mut v: Vec<usize> = count.into_values().collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

#[test]
fn an_edge_ending_inside_another_face_is_imprinted_on_it() {
    // A floor and a fin standing on it whose foot crosses the floor's triangles anywhere: the
    // fin's free edge at z = 0 lies inside the floor, not on its edges.
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 3, 3, 0);
    s.patch([0.13, 0.41, 0.0], [0.71, 0.0, 0.0], [0.0, 0.0, 0.5], 4, 2, 1);
    let unjoined = ShellInput {
        positions: &s.positions,
        triangles: &s.triangles,
        tri_face: &s.tri_face,
        weld_distance: 1e-9,
        analytic: &[None, None],
        imprint_distance: 0.0,
    };
    let apart = shell_mesh(&unjoined, &ShellOptions { size: 0.08, ..Default::default() }).unwrap();
    assert_eq!(pieces(&apart).len(), 2);
    let m = s.mesh(&[None, None], 0.08).unwrap();
    assert_eq!(pieces(&m).len(), 1, "{:?}", m.report);
    assert!(m.report.imprinted.edges >= 4 && m.report.imprinted.left == 0, "{:?}", m.report.imprinted);
    // The foot is a junction along its whole length: edges on y = 0.41, z = 0 have three
    // triangles.
    let uses = edge_uses(&m);
    let foot: f64 = uses
        .iter()
        .filter(|((a, b), n)| {
            **n == 3 && [a, b].iter().all(|&&v| m.points[v as usize][2].abs() < 1e-12 && (m.points[v as usize][1] - 0.41).abs() < 1e-12)
        })
        .map(|((a, b), _)| dist(m.points[*a as usize], m.points[*b as usize]))
        .sum();
    assert!((foot - 0.71).abs() < 1e-9, "junction length {foot}");
    // The floor keeps its area.
    let floor: f64 = m
        .triangles
        .iter()
        .zip(&m.tri_face)
        .filter(|(_, f)| **f == 0)
        .map(|(t, _)| 0.5 * norm(normal(m.points[t[0] as usize], m.points[t[1] as usize], m.points[t[2] as usize])))
        .sum();
    assert!((floor - 1.0).abs() < 1e-9, "floor {floor}");
}

#[test]
fn the_same_input_gives_the_same_mesh() {
    let mut s = Soup::default();
    s.cylinder(1.0, 1.0, 16, 0);
    s.patch([-1.5, -1.5, 1.0], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0], 2, 2, 1);
    let a = s.mesh(&[None, None], 0.2).unwrap();
    let b = s.mesh(&[None, None], 0.2).unwrap();
    assert_eq!(a, b);
}

#[test]
fn the_thread_count_does_not_change_the_mesh() {
    let mut s = Soup::default();
    s.cylinder(1.0, 2.0, 32, 0);
    s.patch([-1.5, -1.5, 0.0], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0], 3, 3, 1);
    let one = fieldcraft_parallel::with_threads(1, || s.mesh(&[None, None], 0.05).unwrap());
    let four = fieldcraft_parallel::with_threads(4, || s.mesh(&[None, None], 0.05).unwrap());
    assert!(one.triangles.len() > 4 * GRAIN, "too small to spread over threads");
    assert_eq!(one, four);
}

#[test]
fn hostile_input_is_refused() {
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1, 1, 0);
    for size in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(s.mesh(&[None], size).is_err(), "size {size}");
    }
    // Too many elements for the cap.
    let input = ShellInput {
        positions: &s.positions,
        triangles: &s.triangles,
        tri_face: &s.tri_face,
        weld_distance: 0.0,
        analytic: &[],
        imprint_distance: 0.0,
    };
    assert!(matches!(
        shell_mesh(&input, &ShellOptions { size: 1e-4, max_elements: 1000, ..Default::default() }),
        Err(Error::Limit(_) | Error::Measured(..))
    ));
    // A bad coordinate, a bad index, mismatched tags.
    let mut bad = s.positions.clone();
    bad[0][1] = f64::NAN;
    let input = ShellInput { positions: &bad, ..input };
    assert!(shell_mesh(&input, &ShellOptions::default()).is_err());
    let tris = [[0, 1, 99]];
    let input = ShellInput { positions: &s.positions, triangles: &tris, tri_face: &[0], weld_distance: 0.0, analytic: &[], imprint_distance: 0.0 };
    assert!(shell_mesh(&input, &ShellOptions::default()).is_err());
    let input = ShellInput { tri_face: &[], ..input };
    assert!(shell_mesh(&input, &ShellOptions::default()).is_err());
    // Degenerate triangles only.
    let flat = [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
    let input = ShellInput { positions: &flat, triangles: &[[0, 1, 2]], tri_face: &[0], weld_distance: 0.0, analytic: &[], imprint_distance: 0.0 };
    assert!(shell_mesh(&input, &ShellOptions::default()).is_err());
    // Analytic data that is not finite is ignored, not trusted.
    let nan = AnalyticSurface::Cylinder { origin: [f64::NAN; 3], axis: [0.0, 0.0, 1.0], radius: 1.0 };
    let m = s.mesh(&[Some(nan)], 0.2).unwrap();
    assert!(m.points.iter().flatten().all(|c| c.is_finite()));
}

#[test]
fn imprinting_takes_unevenly_tessellated_faces() {
    // A floor 100 across in two triangles and a fin 0.71 long in 4096 standing inside it: an index
    // sized by the mean edge would list each floor triangle in millions of cells.
    let mut s = Soup::default();
    s.patch([-50.0, -50.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0], 1, 1, 0);
    s.patch([0.13, 0.41, 0.0], [0.71, 0.0, 0.0], [0.0, 0.0, 0.5], 64, 32, 1);
    let (mut points, mut tris, mut face) = (s.positions.clone(), s.triangles.clone(), s.tri_face.clone());
    let r = imprint::imprint(&mut points, &mut tris, &mut face, 1e-6, 1_000_000).unwrap();
    assert_eq!((r.vertices, r.edges, r.left), (65, 64, 0), "{r:?}");
    // The floor keeps its area and every triangle its facing.
    let area: f64 = tris
        .iter()
        .zip(&face)
        .filter(|(_, f)| **f == 0)
        .map(|(t, _)| 0.5 * normal(points[t[0] as usize], points[t[1] as usize], points[t[2] as usize])[2])
        .sum();
    assert!((area - 1e4).abs() < 1e-6, "floor {area}");
}

#[test]
fn the_fold_limits_are_one_angle() {
    assert!((libm::cos(FOLD_ANGLE.to_radians()) - FOLD_COSINE).abs() < 1e-15);
    assert!((imprint::off_plane() - libm::sin(FOLD_ANGLE.to_radians())).abs() < 1e-15);
}

#[test]
fn the_caps_reached_are_reported() {
    // One pass cannot bring a 1 × 1 square down to 0.01: the splits stop at their cap.
    let mut s = Soup::default();
    s.patch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1, 1, 0);
    let input = ShellInput {
        positions: &s.positions,
        triangles: &s.triangles,
        tri_face: &s.tri_face,
        weld_distance: 1e-9,
        analytic: &[None],
        imprint_distance: 0.0,
    };
    let m = shell_mesh(&input, &ShellOptions { size: 0.01, passes: 1, ..Default::default() }).unwrap();
    assert!(m.report.stopped.any(), "{:?}", m.report.stopped);
    let done = s.mesh(&[None], 0.25).unwrap();
    assert!(!done.report.stopped.split, "{:?}", done.report.stopped);
}

/// A working mesh of `tris` on `points`, every triangle on face 0, projected onto `target`.
fn work<'a>(points: Vec<P>, tris: Vec<[u32; 3]>, target: &'a Tessellation, size: f64) -> Work<'a> {
    let n = points.len();
    Work {
        points,
        place: vec![Place::Corner; n],
        face: vec![0; tris.len()],
        tris,
        curves: Vec::new(),
        corner_curves: Default::default(),
        target,
        size,
        max_elements: 1000,
        report: ShellReport::default(),
    }
}

#[test]
fn a_triangle_turned_over_or_flat_or_off_its_face_is_refused() {
    let square = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let target = Tessellation::of_faces(square.clone(), vec![[0, 1, 2], [0, 2, 3]], vec![0, 0], vec![None]);
    // Facing as the face: accepted.
    assert!(work(square.clone(), vec![[0, 1, 2], [0, 2, 3]], &target, 1.0).check_facing().is_ok());
    // One turned over.
    let e = work(square.clone(), vec![[0, 1, 2], [0, 3, 2]], &target, 1.0).check_facing().unwrap_err().to_string();
    assert!(e.contains("turned over"), "{e}");
    // One with no area.
    let mut flat = square.clone();
    flat.push([0.5, 0.0, 0.0]);
    let e = work(flat, vec![[0, 2, 3], [0, 4, 1]], &target, 1.0).check_facing().unwrap_err().to_string();
    assert!(e.contains("no area"), "{e}");
    // One on a face the target does not have: no normal to check it against.
    let mut w = work(square, vec![[0, 1, 2]], &target, 1.0);
    w.face = vec![7];
    let e = w.check_facing().unwrap_err().to_string();
    assert!(e.contains("no normal"), "{e}");
}

#[test]
fn a_split_whose_projected_midpoint_would_fold_keeps_it_on_the_chord() {
    // A thin triangle whose long edge a–b lies on a curve bulging past the opposite vertex x (a
    // hole's rim seen from a sliver beside it): the midpoint projected onto the curve,
    // (0.5, 0.5), would turn the half a, m, x over, so the split keeps (1, 0) on the chord.
    let (a, b, x) = ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 0.1, 0.0]);
    let target = Tessellation::of_faces(vec![a, b, x], vec![[0, 1, 2]], vec![0], vec![None]);
    let mut w = work(vec![a, b, x], vec![[0, 1, 2]], &target, 1.0);
    w.place[2] = Place::Face(0);
    w.curves = vec![Curve { faces: vec![0], points: vec![a, [1.0, 1.0, 0.0], b], closed: false }];
    w.corner_curves = [(0, vec![0]), (1, vec![0])].into_iter().collect();
    w.split().unwrap();
    assert_eq!(w.report.splits, 1);
    assert_eq!(w.points[3], [1.0, 0.0, 0.0]);
    assert_eq!(w.place[3], Place::Curve(0));
    assert!(w.check_facing().is_ok());
}

#[test]
fn imprinting_many_vertices_into_one_coarse_triangle_walks_a_few_triangles_each() {
    // 2001 foot vertices inside one floor triangle: each is found by a short walk from the last,
    // not by comparing every triangle split before it.
    let mut s = Soup::default();
    s.patch([-50.0, -50.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0], 1, 1, 0);
    s.patch([-40.0, -45.0, 0.0], [80.0, 0.0, 0.0], [0.0, 0.0, 0.5], 2000, 1, 1);
    let (mut points, mut tris, mut face) = (s.positions.clone(), s.triangles.clone(), s.tri_face.clone());
    imprint::LOCATED.with(|c| c.set(0));
    let r = imprint::imprint(&mut points, &mut tris, &mut face, 1e-6, 1_000_000).unwrap();
    assert_eq!((r.vertices, r.edges, r.left), (2001, 2000, 0), "{r:?}");
    // Comparing every triangle split before each vertex would look at millions (2001 vertices
    // times up to ~6000 splits); short walks look at a few per vertex.
    let looked = imprint::LOCATED.with(std::cell::Cell::get);
    assert!(looked < 20 * 2001, "{looked} triangles looked at");
}

/// A planar `n` × `n` grid of unit squares as a quad shell mesh on face 0.
fn grid(n: usize) -> ShellMesh {
    let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    let points = (0..=n).flat_map(|j| (0..=n).map(move |i| [i as f64, j as f64, 0.0])).collect();
    let quads: Vec<[u32; 4]> = (0..n).flat_map(|j| (0..n).map(move |i| [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)])).collect();
    let quad_face = vec![0; quads.len()];
    ShellMesh { points, quads, quad_face, ..ShellMesh::default() }
}

/// Nearest-rank percentiles, the mean in order, NaN left out, nothing to spread.
#[test]
fn spreads_take_nearest_rank_percentiles() {
    let hundred: Vec<f64> = (1..=100).rev().map(f64::from).collect();
    let s = Spread::of(hundred).unwrap();
    assert_eq!((s.count, s.min, s.max, s.mean, s.percentiles), (100, 1.0, 100.0, 50.5, [1.0, 5.0, 50.0, 95.0, 99.0]));
    let s = Spread::of(vec![3.0, f64::NAN, 1.0, 2.0]).unwrap();
    assert_eq!((s.count, s.mean, s.percentiles), (3, 2.0, [1.0, 1.0, 2.0, 3.0, 3.0]));
    assert_eq!(Spread::of(Vec::new()), None);
    assert_eq!(Spread::of(vec![f64::NAN]), None);
}

/// A grid of unit squares is perfect: right corners, scaled Jacobian and η 1, no warp, every
/// interior vertex regular (d4 = 1), and τ = 1 at size 1. Edges half or twice the size give
/// δ = −1/2 each, τ = e^(−1/2). A curve between two faces takes its vertices out of the interior;
/// two triangles in place of a quadrilateral make the vertices they touch irregular.
#[test]
fn a_grid_of_squares_measures_perfect() {
    let mesh = grid(3);
    let q = shell_quality(&mesh, 1.0).unwrap();
    assert_eq!((q.quads, q.triangles, q.edges, q.interior_vertices, q.regular_vertices), (9, 0, 24, 4, 4));
    assert_eq!(q.d4, Some(1.0));
    assert!((q.efficiency.unwrap() - 1.0).abs() < 1e-15);
    let a = q.corner_angle.unwrap();
    assert_eq!(a.count, 36);
    assert!((a.min - 90.0).abs() < 1e-12 && (a.max - 90.0).abs() < 1e-12, "{a:?}");
    let (sj, warp, eta) = (q.scaled_jacobian.unwrap(), q.warp.unwrap(), q.eta.unwrap());
    assert!((sj.min - 1.0).abs() < 1e-12 && warp.max.abs() < 1e-12 && (eta.min - 1.0).abs() < 1e-12, "{sj:?} {warp:?} {eta:?}");
    for size in [2.0, 0.5] {
        let tau = shell_quality(&mesh, size).unwrap().efficiency.unwrap();
        assert!((tau - (-0.5f64).exp()).abs() < 1e-15, "{size}: {tau}");
    }

    // The left column on another face: the vertices at x = 1 are on the curve between them.
    let mut two_faces = grid(3);
    for (k, f) in two_faces.quad_face.iter_mut().enumerate() {
        *f = u32::from(k % 3 == 0);
    }
    let q = shell_quality(&two_faces, 1.0).unwrap();
    assert_eq!((q.interior_vertices, q.regular_vertices), (2, 2));

    // The corner square as two triangles (45°, 45°, 90°): its interior vertex (1, 1) is irregular.
    let mut mixed = grid(3);
    let [a, b, c, d] = mixed.quads.remove(0);
    mixed.quad_face.remove(0);
    mixed.triangles = vec![[a, b, c], [a, c, d]];
    mixed.tri_face = vec![0, 0];
    let q = shell_quality(&mixed, 1.0).unwrap();
    assert_eq!((q.quads, q.triangles, q.edges, q.interior_vertices, q.regular_vertices), (8, 2, 25, 4, 3));
    assert_eq!(q.d4, Some(0.75));
    assert!((q.corner_angle.unwrap().min - 45.0).abs() < 1e-12);
    assert_eq!(q.scaled_jacobian.unwrap().count, 8);

    // A triangle mesh has no quadrilateral measures and no d4.
    let tris = ShellMesh { triangles: mixed.triangles.clone(), tri_face: vec![0, 0], points: mixed.points.clone(), ..ShellMesh::default() };
    let q = shell_quality(&tris, 1.0).unwrap();
    assert_eq!((q.scaled_jacobian, q.warp, q.eta, q.d4), (None, None, None, None));
    assert_eq!(q.interior_vertices, 0);

    // Hostile input is an error, not a panic.
    assert!(shell_quality(&mesh, 0.0).is_err() && shell_quality(&mesh, f64::NAN).is_err());
    let mut broken = grid(1);
    broken.quads[0][2] = 99;
    assert!(shell_quality(&broken, 1.0).is_err());
    assert_eq!(shell_quality(&ShellMesh::default(), 1.0).unwrap().efficiency, None);
}

/// A warped grid: lifting the middle vertex of a 2 × 2 grid by h warps its four squares alike,
/// each by the closed form of `quality`'s lifted square (60° at h = 1); η sees the corners, the
/// spread every quadrilateral.
#[test]
fn warped_quadrilaterals_are_measured() {
    let mut mesh = grid(2);
    mesh.points[4][2] = 1.0;
    let q = shell_quality(&mesh, 1.0).unwrap();
    let warp = q.warp.unwrap();
    assert_eq!(warp.count, 4);
    assert!((warp.min - 60.0).abs() < 1e-9 && (warp.max - 60.0).abs() < 1e-9, "{warp:?}");
    assert!(q.eta.unwrap().max < 1.0);
}

/// A concave quadrilateral's reflex corner is measured inside it: (0, 0), (2, 0), (0.5, 0.5),
/// (0, 2) has corners 90°, 18.43°, 360° − 126.87° = 233.13° and 18.43°, which add up to 360°, and η
/// is 0 (the reflex corner is 143° from a right angle).
#[test]
fn a_reflex_corner_is_measured_inside_the_quadrilateral() {
    let mesh = ShellMesh {
        points: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 2.0, 0.0]],
        quads: vec![[0, 1, 2, 3]],
        quad_face: vec![0],
        ..ShellMesh::default()
    };
    let q = shell_quality(&mesh, 1.0).unwrap();
    let a = q.corner_angle.unwrap();
    assert!((a.max - (360.0 - 2.0 * 63.434_948_822_922_01)).abs() < 1e-9, "{a:?}");
    assert!((a.mean * 4.0 - 360.0).abs() < 1e-9, "{a:?}");
    assert_eq!(q.eta.unwrap().max, 0.0);
}
