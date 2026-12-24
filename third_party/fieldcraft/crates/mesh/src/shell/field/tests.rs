use super::*;

/// A grid of `n` × `m` cells of two triangles each over `(i, j) ↦ at(i, j)`, counter-clockwise
/// when `at` runs along `i` then `j` counter-clockwise about the normal; `wrap` joins column `n`
/// to column 0. Returns the points and triangles, vertex `(i, j)` numbered `j·cols + i`.
fn grid(n: usize, m: usize, wrap: bool, at: impl Fn(usize, usize) -> P) -> (Vec<P>, Vec<[u32; 3]>) {
    let cols = if wrap { n } else { n + 1 };
    let mut points = Vec::new();
    for j in 0..=m {
        for i in 0..cols {
            points.push(at(i, j));
        }
    }
    let id = |i: usize, j: usize| (j * cols + i % cols) as u32;
    let mut tris = Vec::new();
    for j in 0..m {
        for i in 0..n {
            tris.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
            tris.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    (points, tris)
}

fn field_with(points: &[P], triangles: &[[u32; 3]], curve_edges: &[(u32, u32, u32)], options: &FieldOptions) -> Result<CrossField> {
    cross_field(&FieldInput { points, triangles, curve_edges, corners: &[] }, options)
}

fn field(points: &[P], triangles: &[[u32; 3]], curve_edges: &[(u32, u32, u32)]) -> CrossField {
    field_with(points, triangles, curve_edges, &FieldOptions::default()).unwrap()
}

/// The unit square in 12 × 12 cells, its four sides curves 0 to 3.
fn square() -> (Vec<P>, Vec<[u32; 3]>, Vec<(u32, u32, u32)>) {
    let n = 12;
    let (points, tris) = grid(n, n, false, |i, j| [i as f64 / n as f64, j as f64 / n as f64, 0.0]);
    let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    let mut curves = Vec::new();
    for k in 0..n {
        curves.push((id(k, 0), id(k + 1, 0), 0));
        curves.push((id(n, k), id(n, k + 1), 1));
        curves.push((id(k, n), id(k + 1, n), 2));
        curves.push((id(0, k), id(0, k + 1), 3));
    }
    (points, tris, curves)
}

/// An open cylinder of radius 1 about z from z = 0 to 2, normals outwards, its end circles curves
/// 0 and 1.
fn cylinder() -> (Vec<P>, Vec<[u32; 3]>, Vec<(u32, u32, u32)>) {
    let (n, m) = (32, 12);
    let (points, tris) = grid(n, m, true, |i, j| {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        [a.cos(), a.sin(), 2.0 * j as f64 / m as f64]
    });
    let id = |i: usize, j: usize| (j * n + i % n) as u32;
    let mut curves = Vec::new();
    for k in 0..n {
        curves.push((id(k, 0), id(k + 1, 0), 0));
        curves.push((id(k, m), id(k + 1, m), 1));
    }
    (points, tris, curves)
}

/// The unit sphere: an icosahedron with each triangle split in four `levels` times, the new points
/// put on the sphere; normals outwards.
fn sphere(levels: usize) -> (Vec<P>, Vec<[u32; 3]>) {
    let g = (1.0 + 5f64.sqrt()) / 2.0;
    let mut points: Vec<P> = [
        [-1.0, g, 0.0],
        [1.0, g, 0.0],
        [-1.0, -g, 0.0],
        [1.0, -g, 0.0],
        [0.0, -1.0, g],
        [0.0, 1.0, g],
        [0.0, -1.0, -g],
        [0.0, 1.0, -g],
        [g, 0.0, -1.0],
        [g, 0.0, 1.0],
        [-g, 0.0, -1.0],
        [-g, 0.0, 1.0],
    ]
    .iter()
    .map(|&p| unit(p).unwrap())
    .collect();
    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..levels {
        let mut mids = std::collections::BTreeMap::new();
        let mut mid = |a: u32, b: u32, points: &mut Vec<P>| -> u32 {
            *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push(unit(add(points[a as usize], points[b as usize])).unwrap());
                points.len() as u32 - 1
            })
        };
        let mut next = Vec::new();
        for [a, b, c] in tris {
            let (ab, bc, ca) = (mid(a, b, &mut points), mid(b, c, &mut points), mid(c, a, &mut points));
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    (points, tris)
}

/// The cap of the unit sphere within 60° of its north pole: a fan around the pole, then rings of
/// 48 points; normals outwards, the rim curve 0.
fn cap() -> (Vec<P>, Vec<[u32; 3]>, Vec<(u32, u32, u32)>) {
    let (m, rings) = (48usize, 12usize);
    let mut points = vec![[0.0, 0.0, 1.0]];
    for r in 1..=rings {
        let t = std::f64::consts::FRAC_PI_3 * r as f64 / rings as f64;
        for i in 0..m {
            let a = std::f64::consts::TAU * i as f64 / m as f64;
            points.push([t.sin() * a.cos(), t.sin() * a.sin(), t.cos()]);
        }
    }
    let id = |r: usize, i: usize| (1 + (r - 1) * m + i % m) as u32;
    let mut tris = Vec::new();
    for i in 0..m {
        tris.push([0, id(1, i), id(1, i + 1)]);
    }
    for r in 1..rings {
        for i in 0..m {
            tris.push([id(r, i), id(r + 1, i), id(r + 1, i + 1)]);
            tris.push([id(r, i), id(r + 1, i + 1), id(r, i + 1)]);
        }
    }
    let curves = (0..m).map(|i| (id(rings, i), id(rings, i + 1), 0)).collect();
    (points, tris, curves)
}

fn quarter_turns(f: &CrossField, tris: &[[u32; 3]]) -> i64 {
    f.singularities(tris).iter().map(|s| i64::from(s.quarter_turns)).sum()
}

/// The largest angle (radians) between the cross at `v` and the frame `x`, `y`.
fn off_frame(f: &CrossField, v: usize, x: P, y: P) -> f64 {
    let o = f.directions[v];
    dot(o, x).abs().max(dot(o, y).abs()).min(1.0).acos()
}

#[test]
fn a_plane_with_straight_sides_gets_the_sides_frame_everywhere() {
    let (points, tris, curves) = square();
    let f = field(&points, &tris, &curves);
    assert_eq!(f.report.corners, 4);
    assert_eq!(f.report.constrained, 4 * 11);
    for (v, o) in f.directions.iter().enumerate() {
        let along = [o[0].abs(), o[1].abs()];
        assert!(along.contains(&1.0) && o[2] == 0.0, "vertex {v}: {o:?} is not along a side");
    }
    assert!(f.singularities(&tris).is_empty());
    assert_eq!(f.energy(&tris), 0.0);
    assert_eq!(f.report.stopped, 0);
}

#[test]
fn a_cylinder_follows_its_axis_and_circumference() {
    let (points, tris, curves) = cylinder();
    let f = field(&points, &tris, &curves);
    assert_eq!(f.report.constrained, 64);
    assert_eq!(f.report.corners, 0);
    for (v, p) in points.iter().enumerate() {
        let around = [-p[1], p[0], 0.0];
        assert!(off_frame(&f, v, [0.0, 0.0, 1.0], around) < 1e-3, "vertex {v}: {:?}", f.directions[v]);
    }
    // Developable: no singularities.
    assert!(f.singularities(&tris).is_empty());
}

#[test]
fn curve_constraints_hold_exactly() {
    for (points, tris, curves) in [square(), cylinder(), cap()] {
        let f = field(&points, &tris, &curves);
        let mut ends: Vec<Vec<(u32, u32)>> = vec![Vec::new(); points.len()];
        for &(a, b, c) in &curves {
            ends[a as usize].push((b, c));
            ends[b as usize].push((a, c));
        }
        for (v, e) in ends.iter().enumerate() {
            if let [(p, c), (q, d)] = e.as_slice()
                && c == d
            {
                let (p, q) = (*p.min(q), *p.max(q));
                let t = unit(sub(points[q as usize], points[p as usize])).unwrap();
                assert!(f.constrained[v]);
                assert_eq!(f.directions[v], t, "vertex {v}");
                assert!(dot(f.normals[v], t).abs() < 1e-15);
            } else {
                assert!(!f.constrained[v]);
            }
        }
    }
}

#[test]
fn a_sphere_turns_by_its_euler_characteristic() {
    let (points, tris) = sphere(3);
    let f = field(&points, &tris, &[]);
    // Poincaré–Hopf: indices add up to χ = 2, eight quarter turns.
    assert_eq!(quarter_turns(&f, &tris), 8);
    // Even unsmoothed, the count holds (it is topology, not smoothness).
    let rough = field_with(&points, &tris, &[], &FieldOptions { max_sweeps: 0, ..FieldOptions::default() }).unwrap();
    assert_eq!(quarter_turns(&rough, &tris), 8);
    // No sweeps left every level unsmoothed, and the report says so.
    assert_eq!((rough.report.sweeps, rough.report.stopped), (0, rough.report.levels));
    assert!(f.energy(&tris) < rough.energy(&tris));
}

#[test]
fn a_sphere_cap_whose_rim_the_field_follows_turns_by_its_euler_characteristic() {
    let (points, tris, curves) = cap();
    let f = field(&points, &tris, &curves);
    // A disc, χ = 1: four quarter turns.
    assert_eq!(quarter_turns(&f, &tris), 4);
}

#[test]
fn the_same_input_gives_the_same_field() {
    let (points, tris) = sphere(3);
    assert_eq!(field(&points, &tris, &[]), field(&points, &tris, &[]));
}

#[test]
fn the_thread_count_does_not_change_the_field() {
    // Large enough that a colour phase spans several parallel blocks.
    let (points, tris) = sphere(5);
    let one = fieldcraft_parallel::with_threads(1, || field(&points, &tris, &[]));
    let four = fieldcraft_parallel::with_threads(4, || field(&points, &tris, &[]));
    assert!(points.len() > 4 * GRAIN);
    assert_eq!(one, four);
    // Bit for bit: equality alone would let 0.0 and −0.0 pass.
    let bits = |f: &CrossField| -> Vec<u64> {
        f.normals.iter().chain(&f.surface_normals).chain(&f.directions).flatten().chain([&f.report.change]).map(|x| x.to_bits()).collect()
    };
    assert_eq!(bits(&one), bits(&four));
}

#[test]
fn the_one_corner_of_a_loop_stays_free() {
    // A square whose boundary is one open curve from vertex 0 round to vertex 0: vertex 0 has two
    // edges of that curve but is its corner, so the field is free there.
    let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    let curve = super::super::Curve { faces: vec![0], points: vec![points[0], points[1], points[2], points[3], points[0]], closed: false };
    let mesh = ShellMesh {
        points: points.clone(),
        triangles: triangles.clone(),
        tri_face: vec![0, 0],
        curves: vec![curve],
        curve_edges: vec![(0, 1, 0), (0, 2, 0), (1, 2, 0), (1, 3, 0)],
        ..ShellMesh::default()
    };
    let (edges, ends) = (curve_edges(&mesh), corners(&mesh));
    assert_eq!(ends, vec![0]);
    let free =
        cross_field(&FieldInput { points: &points, triangles: &triangles, curve_edges: &edges, corners: &ends }, &FieldOptions::default()).unwrap();
    assert!(!free.constrained[0] && free.constrained[1..].iter().all(|c| *c), "{:?}", free.constrained);
    assert_eq!((free.report.corners, free.report.constrained), (1, 3));
    // A smooth closed loop (the cap's rim) declares no corner, and every rim vertex follows it.
    let (points, tris, curves) = cap();
    let rim = field(&points, &tris, &curves);
    assert_eq!(rim.report.corners, 0);
}

#[test]
fn a_shell_meshs_curves_carry_over() {
    let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let triangles = [[0, 1, 2], [0, 2, 3]];
    let input = super::super::ShellInput {
        positions: &positions,
        triangles: &triangles,
        tri_face: &[0, 0],
        weld_distance: 1e-9,
        analytic: &[None],
        imprint_distance: 0.0,
    };
    let mesh = super::super::shell_mesh(&input, &super::super::ShellOptions { size: 0.1, ..Default::default() }).unwrap();
    let edges = curve_edges(&mesh);
    assert!(!edges.is_empty() && edges.windows(2).all(|w| w[0] < w[1]));
    // The square's four corners are where its curves end.
    assert_eq!(corners(&mesh).len(), 4);
    let f = field(&mesh.points, &mesh.triangles, &edges);
    assert_eq!(f.report.corners, 4);
    assert!(f.report.constrained > 0);
    for o in &f.directions {
        assert!(o[0].abs().max(o[1].abs()) > 1.0 - 1e-9, "{o:?}");
    }
}

#[test]
fn the_debug_lines_draw_the_cross() {
    let (points, tris, curves) = square();
    let f = field(&points, &tris, &curves);
    let lines = f.segments(&points, 0.1).unwrap();
    assert_eq!(lines.len(), 2 * points.len());
    for (k, [a, b]) in lines.iter().enumerate() {
        let p = points[k / 2];
        assert!((crate::vec3::dist(*a, *b) - 0.1).abs() < 1e-15);
        assert!(crate::vec3::dist(crate::vec3::mid(*a, *b), p) < 1e-15);
    }
    assert!(f.segments(&points, 0.0).is_err());
    assert!(f.segments(&points, f64::NAN).is_err());
}

#[test]
fn the_sweep_cap_is_reported() {
    let (points, tris) = sphere(3);
    let options = FieldOptions { max_sweeps: 1, ..FieldOptions::default() };
    let f = field_with(&points, &tris, &[], &options).unwrap();
    assert!(f.report.stopped > 0);
    assert!(f.report.levels > 1 && f.report.levels <= MAX_LEVELS);
    assert!(f.report.change > 0.0);
    // A shell whose rim pins the field settles given the sweeps; the default cap stops where
    // only singularities drift, the energy already within 1% of the settled field's.
    let (points, tris, curves) = cap();
    let long = FieldOptions { max_sweeps: 1000, ..FieldOptions::default() };
    let settled = field_with(&points, &tris, &curves, &long).unwrap();
    assert_eq!(settled.report.stopped, 0);
    assert!(settled.report.change <= DEFAULT_TOLERANCE, "{}", settled.report.change);
    let default = field(&points, &tris, &curves);
    assert!((default.energy(&tris) / settled.energy(&tris) - 1.0).abs() < 0.01);
}

#[test]
fn hostile_input_is_refused_or_survived() {
    let p = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let t = [[0u32, 1, 2]];
    let run = field_with;
    let d = FieldOptions::default();
    assert!(run(&p, &[[0, 1, 3]], &[], &d).is_err());
    assert!(run(&p, &t, &[(0, 7, 0)], &d).is_err());
    assert!(run(&[[f64::NAN, 0.0, 0.0], p[1], p[2]], &t, &[], &d).is_err());
    assert!(run(&[[1e300, 0.0, 0.0], p[1], p[2]], &t, &[], &d).is_err());
    assert!(run(&p, &t, &[], &FieldOptions { max_sweeps: MAX_SWEEPS + 1, ..d.clone() }).is_err());
    assert!(run(&p, &t, &[], &FieldOptions { tolerance: f64::NAN, ..d.clone() }).is_err());
    assert!(run(&p, &t, &[], &FieldOptions { tolerance: -1.0, ..d.clone() }).is_err());
    let limit = run(&p, &t, &[], &FieldOptions { max_elements: 2, ..d.clone() }).unwrap_err();
    assert!(limit.is_limit());
    // Degenerate meshes: no area, repeated corners, isolated points, a curve edge on itself, a
    // vertex on three curves, nothing at all. Each gives a field of unit tangents.
    let flat = [[0.0; 3], [0.0; 3], [0.0; 3], [5.0, 5.0, 5.0]];
    for (points, triangles, curves) in [
        (&flat[..], &[[0u32, 1, 2], [0, 0, 0]][..], &[(0u32, 1u32, 0u32), (1, 2, 0)][..]),
        (&p[..], &t[..], &[(0, 0, 0), (0, 1, 0), (0, 2, 1), (1, 2, 2)][..]),
        (&p[..], &[][..], &[][..]),
        (&[][..], &[][..], &[][..]),
    ] {
        let f = run(points, triangles, curves, &d).unwrap();
        assert_eq!(f.directions.len(), points.len());
        for (o, n) in f.directions.iter().zip(&f.normals) {
            assert!((norm(*o) - 1.0).abs() < 1e-12 && (norm(*n) - 1.0).abs() < 1e-12 && dot(*o, *n).abs() < 1e-12, "{o:?} {n:?}");
        }
        f.singularities(triangles);
        f.energy(triangles);
    }
}

#[test]
fn a_triangles_index_does_not_depend_on_its_first_corner() {
    // Ties: the middle direction is 45° from both others.
    let a = 0.5f64.sqrt();
    let f = CrossField {
        normals: vec![[0.0, 0.0, 1.0]; 3],
        directions: vec![[1.0, 0.0, 0.0], [a, a, 0.0], [0.0, 1.0, 0.0]],
        constrained: vec![false; 3],
        ..CrossField::default()
    };
    let k = f.quarter_turns([0, 1, 2]);
    assert_eq!(f.quarter_turns([1, 2, 0]), k);
    assert_eq!(f.quarter_turns([2, 0, 1]), k);
    assert_eq!(f.quarter_turns([0, 2, 1]), -k);
}

#[test]
fn a_ties_resolution_depends_on_the_cross_not_its_stored_direction() {
    // X, 45° and Y (or X, the same cross) about Z: both ties turn counter-clockwise.
    let a = 0.5f64.sqrt();
    let flat = |last: P| CrossField {
        normals: vec![[0.0, 0.0, 1.0]; 3],
        directions: vec![[1.0, 0.0, 0.0], [a, a, 0.0], last],
        constrained: vec![false; 3],
        ..CrossField::default()
    };
    let k = flat([0.0, 1.0, 0.0]).quarter_turns([0, 1, 2]);
    assert_eq!(flat([1.0, 0.0, 0.0]).quarter_turns([0, 1, 2]), k);
    assert_eq!(flat([-1.0, 0.0, 0.0]).quarter_turns([0, 1, 2]), k);
    assert_eq!(k, 1);
}

#[test]
fn opposite_normals_are_joined_by_a_rotation() {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let f = CrossField { normals: vec![z, [0.0, 0.0, -1.0], x], directions: vec![x, x, y], constrained: vec![false; 3], ..CrossField::default() };
    let k = f.quarter_turns([0, 1, 2]);
    assert_eq!(f.quarter_turns([1, 2, 0]), k);
    assert_eq!(f.quarter_turns([2, 0, 1]), k);
    assert_eq!(f.quarter_turns([0, 2, 1]), -k);
    // A proper rotation, whose way back is its inverse.
    let (n, m) = (z, [0.0, 0.0, -1.0]);
    for v in [x, y] {
        let there = transport(v, n, m);
        assert!(dot(there, m).abs() < 1e-15 && (norm(there) - 1.0).abs() < 1e-15);
        assert!(crate::vec3::dist(transport(there, m, n), v) < 1e-15);
    }
    let (tx, ty) = (transport(x, n, m), transport(y, n, m));
    assert!((dot(cross(tx, ty), m) - 1.0).abs() < 1e-15, "{tx:?} {ty:?}");
}

#[test]
fn nearly_opposite_normals_take_the_smallest_rotation() {
    // From z to a normal 10⁻⁵ rad short of −z, about y: the smallest rotation turns x by π − t
    // about y and keeps y (CodeRabbit on #1407).
    let t: f64 = 1e-5;
    let (from, to) = ([0.0, 0.0, 1.0], [t.sin(), 0.0, -t.cos()]);
    let x = transport([1.0, 0.0, 0.0], from, to);
    assert!(crate::vec3::dist(x, [-t.cos(), 0.0, -t.sin()]) < 1e-12, "{x:?}");
    assert!(crate::vec3::dist(transport([0.0, 1.0, 0.0], from, to), [0.0, 1.0, 0.0]) < 1e-12);
    assert!(crate::vec3::dist(transport(x, to, from), [1.0, 0.0, 0.0]) < 1e-12);
}

#[test]
fn a_thin_box_keeps_its_whole_turns() {
    // A unit square box 10⁻⁵ thick, whose top and bottom vertex normals are nearly opposite; the
    // 10⁻⁴ box, joined by the ordinary formula, is the control (CodeRabbit on #1407).
    for h in [1e-5, 1e-4] {
        let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, h], [1.0, 0.0, h], [1.0, 1.0, h], [0.0, 1.0, h]];
        let tris =
            [[0, 3, 2], [0, 2, 1], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [0, 4, 7], [0, 7, 3]];
        assert_eq!(quarter_turns(&field(&points, &tris, &[]), &tris), 8, "{h}");
    }
}

#[test]
fn isolated_vertices_leave_the_hierarchy() {
    // A path of 64 vertices and 4096 points on no triangle: the coarse levels hold only the path.
    let mut points: Vec<P> = (0..64).map(|i| [i as f64, 0.0, 0.0]).collect();
    points.extend((0..4096).map(|i| [i as f64, 1.0, 0.0]));
    let tris: Vec<[u32; 3]> = (0..63).map(|i| [i, i + 1, i + 1]).collect();
    let f = field(&points, &tris, &[]);
    assert_eq!(f.directions.len(), points.len());
    for (o, n) in f.directions.iter().zip(&f.normals) {
        assert!((norm(*o) - 1.0).abs() < 1e-12 && dot(*o, *n).abs() < 1e-12, "{o:?} {n:?}");
    }
}

#[test]
fn a_coarse_closed_shell_keeps_its_whole_turns() {
    // The corner tetrahedron, outward: three faces whose normals' spherical triangle is more than
    // half a turn, which an angle in (−π, π] alone would lose.
    let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let tris = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let f = field(&points, &tris, &[]);
    assert_eq!(quarter_turns(&f, &tris), 8);
    // The refined sphere stays the control.
    let (points, tris) = sphere(2);
    assert_eq!(quarter_turns(&field(&points, &tris, &[]), &tris), 8);
}

#[test]
fn a_curve_on_a_coarse_closed_shell_keeps_its_whole_turns() {
    // A double pyramid whose curve (a closed loop of three edges) turns the normals of vertices 0,
    // 1 and 4 square to it, far enough to fold their spherical triangles: the indices are measured
    // on the surface's normals, so the count stays χ = 2 (CodeRabbit on #1407).
    let points = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [-2.0, -1.0, 2.0], [1.0, -2.0, -1.0]];
    let tris = [[0, 1, 3], [1, 2, 3], [2, 0, 3], [1, 0, 4], [2, 1, 4], [0, 2, 4]];
    let pinned = field(&points, &tris, &[(0, 1, 0), (1, 4, 0), (0, 4, 0)]);
    assert_eq!(pinned.report.constrained, 3);
    assert_ne!(pinned.normals, pinned.surface_normals);
    assert_eq!(quarter_turns(&pinned, &tris), 8);
    // Without the curve, the control.
    assert_eq!(quarter_turns(&field(&points, &tris, &[]), &tris), 8);
}

#[test]
fn a_normal_along_the_chord_is_kept_square_to_it() {
    // At vertex 0 the area-weighted normal and the chord both point along (1, 0, 1).
    let points = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [-2.0, 0.0, 0.0], [0.0, -1.0, 0.0]];
    let f = field(&points, &[[0, 1, 3], [0, 2, 4]], &[(0, 1, 0), (0, 2, 0)]);
    let (n, o) = (f.normals[0], f.directions[0]);
    assert!(f.constrained[0]);
    assert!(dot(n, o).abs() < 1e-12 && (norm(n) - 1.0).abs() < 1e-12, "{n:?} {o:?}");
    assert!((norm(turn(o, n)) - 1.0).abs() < 1e-12);
}

#[test]
fn energy_leaves_out_triangles_the_field_does_not_have() {
    let (points, tris, curves) = square();
    let f = field(&points, &tris, &curves);
    let mut stale = tris.clone();
    stale.push([0, 1, 1_000_000_000]);
    assert_eq!(f.energy(&stale), f.energy(&tris));
}

#[test]
fn a_cancelled_command_stops_the_sweeps() {
    let (points, tris) = sphere(2);
    let progress = fieldcraft_model::progress::Progress::new();
    progress.cancel();
    let out = fieldcraft_model::progress::scoped(Some(progress), || field_with(&points, &tris, &[], &FieldOptions::default()));
    assert!(matches!(out, Err(Error::Model(fieldcraft_model::Error::Cancelled))), "{out:?}");
}
