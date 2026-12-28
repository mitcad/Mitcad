// SPDX-License-Identifier: MIT
//! Accessibility Analysis on meshes built here (mitcad#2638): a block with
//! an open pocket reached from the open side and not from the other, the
//! pocket closed by a lid, the pocket's floor and walls with a tool radius,
//! a hole narrower than the tool radius and one wider than it, and the
//! plane method between two blocks. No kernel: the functions take a
//! `TriangleMesh` as `Kernel::triangle_mesh_faces` gives one (closed,
//! counter-clockwise seen from outside) with each triangle's face.

use std::f64::consts::PI;

use crate::accessibility::{self, AccessClass, Approach, FaceReach, Obstacles};
use crate::exchange::TriangleMesh;

/// What the meshes may be off (mm), as the query passes it for the 3MF
/// export's deviation of 0.03 mm.
const TOLERANCE: f64 = 0.09;
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// A mesh with each triangle's face.
#[derive(Default)]
struct Faced {
    mesh: TriangleMesh,
    faces: Vec<u32>,
}

impl Faced {
    /// Adds the rectangle `origin`, `origin + u`, `origin + u + v`,
    /// `origin + v` as two triangles of `face`, facing `u × v`.
    fn rect(&mut self, face: u32, origin: [f64; 3], u: [f64; 3], v: [f64; 3]) {
        let at = |a: f64, b: f64| -> [f64; 3] {
            std::array::from_fn(|i| origin[i] + a * u[i] + b * v[i])
        };
        self.quad(
            face,
            [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)],
        );
    }

    /// Adds the quadrilateral `p` (counter-clockwise seen from outside) as
    /// two triangles of `face`.
    fn quad(&mut self, face: u32, p: [[f64; 3]; 4]) {
        let first = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend(p);
        self.mesh
            .triangles
            .extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        self.faces.extend([face, face]);
    }

    /// Adds the triangle `p` (counter-clockwise seen from outside) to
    /// `face`.
    fn triangle(&mut self, face: u32, p: [[f64; 3]; 3]) {
        let first = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend(p);
        self.mesh.triangles.push([first, first + 1, first + 2]);
        self.faces.push(face);
    }

    /// The bottom (z = 0, face 0) and the four outer sides (face 1) of the
    /// block from (0, 0, 0) to (w, w, h).
    fn block_sides(&mut self, w: f64, h: f64) {
        let x = [w, 0.0, 0.0];
        let y = [0.0, w, 0.0];
        let z = [0.0, 0.0, h];
        self.rect(0, [0.0; 3], y, x); // -z
        self.rect(1, [0.0; 3], x, z); // -y
        self.rect(1, [0.0, w, 0.0], z, x); // +y
        self.rect(1, [0.0; 3], z, y); // -x
        self.rect(1, [w, 0.0, 0.0], y, z); // +x
    }
}

/// The faces of the pocket block.
const BOTTOM: usize = 0;
const OUTER: usize = 1;
const TOP: usize = 2;
const FLOOR: usize = 3;
const WALLS: usize = 4;

/// A 40 × 40 × 20 mm block with a 20 × 20 mm pocket 10 mm deep in the
/// middle of its top: the bottom (face 0), the outer sides (1), the top
/// around the pocket (2), the pocket's floor at z 10 (3) and its walls
/// (4), each facing out of the material.
fn pocket_block() -> Faced {
    let mut m = Faced::default();
    m.block_sides(40.0, 20.0);
    // The top around the pocket.
    m.rect(2, [0.0, 0.0, 20.0], [40.0, 0.0, 0.0], [0.0, 10.0, 0.0]);
    m.rect(2, [0.0, 30.0, 20.0], [40.0, 0.0, 0.0], [0.0, 10.0, 0.0]);
    m.rect(2, [0.0, 10.0, 20.0], [10.0, 0.0, 0.0], [0.0, 20.0, 0.0]);
    m.rect(2, [30.0, 10.0, 20.0], [10.0, 0.0, 0.0], [0.0, 20.0, 0.0]);
    // The floor and the walls, facing into the pocket.
    let (x, y, z) = ([20.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 10.0]);
    m.rect(3, [10.0, 10.0, 10.0], x, y);
    m.rect(4, [10.0, 10.0, 10.0], y, z); // x = 10, facing +x
    m.rect(4, [30.0, 10.0, 10.0], z, y); // x = 30, facing -x
    m.rect(4, [10.0, 10.0, 10.0], z, x); // y = 10, facing +y
    m.rect(4, [10.0, 30.0, 10.0], x, z); // y = 30, facing -y
    m
}

/// The box from `min` to `max`, facing out, as one mesh.
fn boxed(min: [f64; 3], max: [f64; 3]) -> TriangleMesh {
    let mut m = Faced::default();
    let [dx, dy, dz] = std::array::from_fn(|i| max[i] - min[i]);
    let (x, y, z) = ([dx, 0.0, 0.0], [0.0, dy, 0.0], [0.0, 0.0, dz]);
    m.rect(0, min, y, x); // -z
    m.rect(1, [min[0], min[1], max[2]], x, y); // +z
    m.rect(2, min, x, z); // -y
    m.rect(3, [min[0], max[1], min[2]], z, x); // +y
    m.rect(4, min, z, y); // -x
    m.rect(5, [max[0], min[1], min[2]], y, z); // +x
    m.mesh
}

/// The box from `min` to `max` with each side a face of its own (in the
/// order -z, +z, -y, +y, -x, +x).
fn faced_box(min: [f64; 3], max: [f64; 3]) -> Faced {
    let mesh = boxed(min, max);
    let faces = (0..mesh.triangles.len() as u32).map(|t| t / 2).collect();
    Faced { mesh, faces }
}

/// The faces of the hole block.
const HOLE_FLOOR: usize = 3;
const HOLE_WALL: usize = 4;

/// A 40 × 40 × 20 mm block with a round hole of `radius` (a prism of `n`
/// sides, a multiple of 8) 10 mm deep in the middle of its top: the bottom
/// (face 0), the outer sides (1), the top around the hole (2), the hole's
/// floor at z 10 (3) and its wall (4).
fn hole_block(radius: f64, n: usize) -> Faced {
    let mut m = Faced::default();
    m.block_sides(40.0, 20.0);
    let centre = [20.0, 20.0];
    let angle = |k: usize| 2.0 * PI * (k % n) as f64 / n as f64;
    let rim = |k: usize, z: f64| {
        let a = angle(k);
        [
            centre[0] + radius * a.cos(),
            centre[1] + radius * a.sin(),
            z,
        ]
    };
    // Where the ray from the centre at the angle of `k` leaves the block's
    // top: the square's corners are among them (n is a multiple of 8).
    let edge = |k: usize| {
        let (dx, dy) = (angle(k).cos(), angle(k).sin());
        let t = 20.0 / dx.abs().max(dy.abs());
        [centre[0] + t * dx, centre[1] + t * dy, 20.0]
    };
    for k in 0..n {
        // The top between the rim and the block's edge.
        m.quad(2, [rim(k, 20.0), edge(k), edge(k + 1), rim(k + 1, 20.0)]);
        // The floor, facing up.
        m.triangle(
            3,
            [[centre[0], centre[1], 10.0], rim(k, 10.0), rim(k + 1, 10.0)],
        );
    }
    // The wall, facing the hole's axis, its facets sharing their corners as
    // a face's mesh does (the surface's normals at the corners are then the
    // round wall's).
    let first = m.mesh.vertices.len() as u32;
    for k in 0..n {
        m.mesh.vertices.extend([rim(k, 10.0), rim(k, 20.0)]);
    }
    let low = |k: usize| first + 2 * (k % n) as u32;
    let high = |k: usize| low(k) + 1;
    for k in 0..n {
        m.mesh.triangles.extend([
            [low(k), high(k), high(k + 1)],
            [low(k), high(k + 1), low(k + 1)],
        ]);
        m.faces.extend([4, 4]);
    }
    m
}

fn reach(
    body: &Faced,
    obstacles: &[TriangleMesh],
    approach: Approach,
    radius: f64,
) -> Vec<FaceReach> {
    let obstacles = Obstacles::new(obstacles);
    let found = accessibility::reach(&body.mesh, &obstacles, approach, radius, TOLERANCE, &|| {
        false
    })
    .expect("not cancelled");
    assert_eq!(found.len(), body.mesh.triangles.len());
    accessibility::faces(&body.mesh, &body.faces, &found)
}

fn face(faces: &[FaceReach], index: usize) -> &FaceReach {
    faces
        .iter()
        .find(|f| f.face == index)
        .unwrap_or_else(|| panic!("no face {index}"))
}

fn class(faces: &[FaceReach], index: usize) -> AccessClass {
    face(faces, index).class()
}

#[test]
fn a_pockets_floor_is_reached_from_its_open_side_and_not_from_the_other() {
    let block = pocket_block();
    let faces = reach(&block, &[], Approach::Direction(UP), 0.0);
    assert_eq!(class(&faces, FLOOR), AccessClass::Accessible);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
    // Turned away from the tool, or square to it (a ray runs along them).
    assert_eq!(class(&faces, BOTTOM), AccessClass::Inaccessible);
    assert_eq!(class(&faces, WALLS), AccessClass::Inaccessible);
    assert_eq!(class(&faces, OUTER), AccessClass::Inaccessible);
    // The mesh's areas.
    assert!((face(&faces, FLOOR).area - 400.0).abs() < 1e-9);
    assert!((face(&faces, TOP).area - 1200.0).abs() < 1e-9);
    assert!((face(&faces, FLOOR).reached_share() - 1.0).abs() < 1e-12);

    // From the other side the floor is turned away; the bottom is reached.
    let faces = reach(&block, &[], Approach::Direction(DOWN), 0.0);
    assert_eq!(class(&faces, FLOOR), AccessClass::Inaccessible);
    assert_eq!(class(&faces, TOP), AccessClass::Inaccessible);
    assert_eq!(class(&faces, BOTTOM), AccessClass::Accessible);
    assert_eq!(face(&faces, FLOOR).reached_area, 0.0);
}

#[test]
fn a_lid_over_the_pocket_closes_it_from_the_open_side() {
    let block = pocket_block();
    // A lid 5 mm above the block, wider than the pocket, narrower than the
    // block: an obstacle of another body.
    let lid = boxed([5.0, 5.0, 25.0], [35.0, 35.0, 30.0]);
    let faces = reach(
        &block,
        std::slice::from_ref(&lid),
        Approach::Direction(UP),
        0.0,
    );
    assert_eq!(class(&faces, FLOOR), AccessClass::Inaccessible);
    // The top is covered where the lid is over it, open around it.
    assert_eq!(class(&faces, TOP), AccessClass::Partial);
    let share = face(&faces, TOP).reached_share();
    assert!(share > 0.3 && share < 0.8, "{share}");
    // Along +X the lid is not in the way, but the pocket's far wall is in
    // the way of the wall facing +x; of the outer sides only the one
    // facing +x is reached.
    let faces = reach(&block, &[lid], Approach::Direction([1.0, 0.0, 0.0]), 0.0);
    assert_eq!(class(&faces, FLOOR), AccessClass::Inaccessible);
    assert_eq!(class(&faces, WALLS), AccessClass::Inaccessible);
    assert_eq!(class(&faces, OUTER), AccessClass::Partial);
    let outer = face(&faces, OUTER).reached_share();
    assert!((outer - 0.25).abs() < 1e-9, "{outer}");
}

#[test]
fn a_tool_radius_leaves_the_pockets_corners_and_reaches_its_middle() {
    let block = pocket_block();
    // A 5 mm ball in a 20 mm pocket: the floor nearer a wall than 5 mm is
    // not reached, its middle is; the walls are reached where the ball
    // clears the floor; the top all over.
    let faces = reach(&block, &[], Approach::Direction(UP), 5.0);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
    assert_eq!(class(&faces, FLOOR), AccessClass::Partial);
    let floor = face(&faces, FLOOR).reached_share();
    assert!(floor > 0.1 && floor < 0.5, "floor {floor}");
    assert_eq!(class(&faces, WALLS), AccessClass::Partial);
    // A ball slides along the outer sides; the bottom is turned away.
    assert_eq!(class(&faces, OUTER), AccessClass::Accessible);
    assert_eq!(class(&faces, BOTTOM), AccessClass::Inaccessible);

    // A ball wider than the pocket reaches nothing in it.
    let faces = reach(&block, &[], Approach::Direction(UP), 11.0);
    assert_eq!(class(&faces, FLOOR), AccessClass::Inaccessible);
    assert_eq!(class(&faces, WALLS), AccessClass::Inaccessible);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
}

#[test]
fn a_hole_narrower_than_the_tool_radius_is_not_reached() {
    let block = hole_block(2.0, 16);
    // A ray reaches the hole's floor; its wall is square to it.
    let faces = reach(&block, &[], Approach::Direction(UP), 0.0);
    assert_eq!(class(&faces, HOLE_FLOOR), AccessClass::Accessible);
    assert_eq!(class(&faces, HOLE_WALL), AccessClass::Inaccessible);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
    // A 5 mm ball does not fit into a hole of 2 mm: neither its floor nor
    // its wall is reached; the top around it is.
    let faces = reach(&block, &[], Approach::Direction(UP), 5.0);
    assert_eq!(class(&faces, HOLE_FLOOR), AccessClass::Inaccessible);
    assert_eq!(class(&faces, HOLE_WALL), AccessClass::Inaccessible);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
}

#[test]
fn a_hole_wider_than_the_tool_radius_is_reached_where_the_ball_fits() {
    // A 5 mm ball in a hole of 7 mm: the faceted wall is no obstacle to
    // itself (the ball's centre along the surface's normal), so the wall is
    // reached where the ball clears the floor, and the floor in its middle.
    let block = hole_block(7.0, 32);
    let faces = reach(&block, &[], Approach::Direction(UP), 5.0);
    assert_eq!(class(&faces, HOLE_WALL), AccessClass::Partial);
    let wall = face(&faces, HOLE_WALL).reached_share();
    assert!(wall > 0.3 && wall < 0.7, "wall {wall}");
    assert_ne!(class(&faces, HOLE_FLOOR), AccessClass::Accessible);
    assert_eq!(class(&faces, TOP), AccessClass::Accessible);
}

#[test]
fn the_plane_method_reaches_each_side_up_to_the_plane() {
    // Block A from z 0 to 10 and block B from z 20 to 30 over it.
    let a = faced_box([0.0; 3], [20.0, 20.0, 10.0]);
    let b = faced_box([0.0, 0.0, 20.0], [20.0, 20.0, 30.0]);
    const A_TOP: usize = 1;
    const B_BOTTOM: usize = 0;
    // Along +Z, B is over A's top.
    let along = reach(
        &a,
        std::slice::from_ref(&b.mesh),
        Approach::Direction(UP),
        0.0,
    );
    assert_eq!(class(&along, A_TOP), AccessClass::Inaccessible);
    // To a plane between them, A's top goes up to it and B's bottom down
    // to it: neither is in the other's way.
    let between = Approach::Plane {
        origin: [0.0, 0.0, 15.0],
        normal: UP,
    };
    let faces = reach(&a, std::slice::from_ref(&b.mesh), between, 0.0);
    assert_eq!(class(&faces, A_TOP), AccessClass::Accessible);
    assert_eq!(class(&faces, B_BOTTOM), AccessClass::Inaccessible); // A's bottom
    let faces = reach(&b, std::slice::from_ref(&a.mesh), between, 0.0);
    assert_eq!(class(&faces, B_BOTTOM), AccessClass::Accessible);
    assert_eq!(class(&faces, A_TOP), AccessClass::Inaccessible); // B's top
    // The plane's normal may point either way.
    let flipped = Approach::Plane {
        origin: [0.0, 0.0, 15.0],
        normal: DOWN,
    };
    let faces = reach(&b, std::slice::from_ref(&a.mesh), flipped, 0.0);
    assert_eq!(class(&faces, B_BOTTOM), AccessClass::Accessible);
    // A plane above both: B is in the way of A's top.
    let above = Approach::Plane {
        origin: [0.0, 0.0, 40.0],
        normal: UP,
    };
    let faces = reach(&a, std::slice::from_ref(&b.mesh), above, 0.0);
    assert_eq!(class(&faces, A_TOP), AccessClass::Inaccessible);
    // A face on the plane is reached.
    let on = Approach::Plane {
        origin: [0.0, 0.0, 10.0],
        normal: UP,
    };
    let faces = reach(&a, std::slice::from_ref(&b.mesh), on, 0.0);
    assert_eq!(class(&faces, A_TOP), AccessClass::Accessible);
    // With a ball: the ball on A's top fits under the plane and moves to it.
    let faces = reach(&a, std::slice::from_ref(&b.mesh), between, 3.0);
    assert_eq!(class(&faces, A_TOP), AccessClass::Accessible);
    // A ball larger than the gap cuts into B.
    let faces = reach(&a, std::slice::from_ref(&b.mesh), between, 12.0);
    assert_eq!(class(&faces, A_TOP), AccessClass::Inaccessible);
}

#[test]
fn a_large_triangle_is_sampled_in_equal_pieces() {
    let p = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let points = accessibility::samples(&p);
    // The longest edge (14.1 mm) split 8 times: 64 pieces.
    assert_eq!(points.len(), 64);
    for (at, w) in &points {
        assert!(w.iter().all(|w| *w > 0.0 && *w < 1.0), "{w:?}");
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(at[0] + at[1] < 10.0 && at[0] > 0.0 && at[1] > 0.0);
    }
    // The pieces' centroids average to the triangle's centroid.
    let mean: [f64; 2] = std::array::from_fn(|i| {
        points.iter().map(|(at, _)| at[i]).sum::<f64>() / points.len() as f64
    });
    assert!((mean[0] - 10.0 / 3.0).abs() < 1e-9 && (mean[1] - 10.0 / 3.0).abs() < 1e-9);
    // A small triangle: its centroid alone.
    let small = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    assert_eq!(accessibility::samples(&small).len(), 1);
}

#[test]
fn a_segment_measures_its_distance_to_a_triangle() {
    let tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let d = accessibility::segment_triangle_distance;
    // Crossing it.
    assert_eq!(d([1.0, 1.0, -1.0], [1.0, 1.0, 1.0], &tri), 0.0);
    // Above its inside, square to it.
    assert!((d([1.0, 1.0, 2.0], [1.0, 1.0, 5.0], &tri) - 2.0).abs() < 1e-12);
    // Beside its long edge, parallel to it.
    let off = 5.0 + 1.0 / 2.0_f64.sqrt();
    assert!((d([off, off, 0.0], [off, off, 9.0], &tri) - 1.0).abs() < 1e-9);
    // Past a corner.
    assert!((d([-3.0, -4.0, 0.0], [-3.0, -4.0, 0.0], &tri) - 5.0).abs() < 1e-12);
}

#[test]
fn a_cancelled_analysis_stops() {
    let block = pocket_block();
    let obstacles = Obstacles::new(&[]);
    let result = accessibility::reach(
        &block.mesh,
        &obstacles,
        Approach::Direction(UP),
        0.0,
        TOLERANCE,
        &|| true,
    );
    assert!(result.is_err());
    assert_eq!(obstacles.triangles(), 0);
}

/// The band of a floor nearer a wall than the ball's radius (mitcad#7292):
/// not reached by the ball, reached by a tool of no width; the wall along
/// the tool is by both, and what another part of the body covers by none.
#[test]
fn a_tool_of_no_width_reaches_a_floor_up_to_its_wall() {
    let mut step = Faced::default();
    // The floor's band beside the wall (face 0), the rest of it (face 1),
    // the wall (face 2), and a roof over another floor (faces 3 and 4).
    step.rect(0, [0.0; 3], [10.0, 0.0, 0.0], [0.0, 0.02, 0.0]);
    step.rect(1, [0.0, 0.02, 0.0], [10.0, 0.0, 0.0], [0.0, 5.0, 0.0]);
    step.rect(2, [0.0; 3], [0.0, 0.0, 5.0], [10.0, 0.0, 0.0]);
    step.rect(3, [20.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 5.0, 0.0]);
    step.rect(4, [20.0, 0.0, 3.0], [0.0, 5.0, 0.0], [5.0, 0.0, 0.0]);
    let (radius, tolerance) = (0.05, 0.02);
    let of = |found: &[accessibility::Reach], face: u32| -> (u32, u32) {
        step.faces
            .iter()
            .zip(found)
            .filter(|(f, _)| **f == face)
            .fold((0, 0), |(n, k), (_, r)| (n + r.reached, k + r.samples))
    };
    let whole = |(reached, samples): (u32, u32)| samples > 0 && reached == samples;
    let ball = accessibility::reach(
        &step.mesh,
        &Obstacles::new(&[]),
        Approach::Direction(UP),
        radius,
        tolerance,
        &|| false,
    )
    .unwrap();
    assert_eq!(of(&ball, 0).0, 0);
    assert!(whole(of(&ball, 2)));
    let slim =
        accessibility::reach_of_no_width(&step.mesh, UP, radius, tolerance, &|| false).unwrap();
    for face in 0..3 {
        assert!(whole(of(&slim, face)), "face {face}");
    }
    assert_eq!(of(&slim, 3).0, 0);
    assert_eq!(of(&slim, 4).0, 0);
}
