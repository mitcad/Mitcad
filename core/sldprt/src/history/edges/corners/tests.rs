// SPDX-License-Identifier: MIT
//! Chains of one feature's blends, as the stored bodies of NIST's public
//! test models have them (mitcad#2930), with round numbers.

use mitcad_asm::brep::{Body, Coedge, Curve, Edge, Face, Surface, Vertex};

use crate::history::edges::{BlendEdge, blend_edges_named};

type V = [f64; 3];

const X: V = [1.0, 0.0, 0.0];
const Y: V = [0.0, 1.0, 0.0];
const Z: V = [0.0, 0.0, 1.0];

fn plane(origin: V, normal: V) -> Surface {
    Surface::Plane {
        origin,
        normal,
        u_dir: [0.0; 3],
    }
}

fn cylinder(origin: V, axis: V, radius: f64) -> Surface {
    Surface::Cone {
        origin,
        axis,
        ref_dir: if axis == X { Y } else { X },
        radius,
        half_angle: 0.0,
    }
}

fn sphere(center: V, radius: f64) -> Surface {
    Surface::Sphere {
        center,
        axis: Z,
        ref_dir: X,
        radius,
    }
}

/// A circle about `normal`, from `zero` round through `normal × zero`.
fn circle(center: V, normal: V, zero: V, radius: f64) -> Curve {
    Curve::Ellipse {
        center,
        normal,
        major_dir: zero,
        major: radius,
        minor: radius,
    }
}

fn line(origin: V, dir: V) -> Curve {
    Curve::Line { origin, dir }
}

/// A body of faces (a surface, the feature that made it, its edges) and
/// edges (a curve and where it runs, with vertices of its own), and the
/// faces' names.
fn body(
    faces: Vec<(Surface, i64, Vec<usize>)>,
    edges: Vec<(Curve, [f64; 2])>,
) -> (Body, Vec<Vec<Vec<i64>>>) {
    let mut out = Body::default();
    let mut ids = Vec::new();
    for (k, (curve, t)) in edges.into_iter().enumerate() {
        for point in t.map(|t| curve.eval(t)) {
            out.vertices.push(Vertex {
                point,
                tolerance: 1e-6,
            });
        }
        out.curves.push(curve);
        out.edges.push(Edge {
            curve: k,
            t,
            vertices: [2 * k, 2 * k + 1],
            tolerance: 1e-6,
        });
    }
    for (k, (surface, feature, edges)) in faces.into_iter().enumerate() {
        out.surfaces.push(surface);
        out.faces.push(Face {
            surface: k,
            reversed: false,
            double_sided: false,
            loops: vec![
                edges
                    .into_iter()
                    .map(|edge| Coedge {
                        edge,
                        forward: true,
                    })
                    .collect(),
            ],
            point_loops: Vec::new(),
        });
        ids.push(vec![vec![0, feature]]);
    }
    (out, ids)
}

fn near(p: V, mm: V) -> bool {
    (0..3).all(|i| (p[i] * 1000.0 - mm[i]).abs() < 1e-6)
}

/// Whether the edge runs between the two points (mm), either way.
fn runs(e: &BlendEdge, a: V, b: V) -> bool {
    (near(e.start, a) && near(e.end, b)) || (near(e.start, b) && near(e.end, a))
}

/// A block's corner (10, 10, 10) mm with its three edges rounded with 2 mm,
/// a ball in the corner: the edge along z runs from the block's foot to the
/// corner, not to the ball. (FTC 10's Fillet2, FTC 8's Fillet8 and
/// Fillet9.)
#[test]
fn an_edge_runs_through_the_ball_to_the_corner() {
    let quarter = [0.0, std::f64::consts::FRAC_PI_2];
    let (b, ids) = body(
        vec![
            (cylinder([8.0, 8.0, 0.0], Z, 2.0), 9, vec![0, 1, 2, 3]),
            (cylinder([0.0, 8.0, 8.0], X, 2.0), 9, vec![4, 5, 6]),
            (cylinder([8.0, 0.0, 8.0], Y, 2.0), 9, vec![7, 8, 9]),
            (sphere([8.0, 8.0, 8.0], 2.0), 9, vec![3, 6, 9]),
            (plane([10.0, 0.0, 0.0], X), 1, vec![0, 7]),
            (plane([0.0, 10.0, 0.0], Y), 1, vec![1, 4]),
            (plane([0.0, 0.0, 10.0], Z), 1, vec![5, 8]),
            (plane([0.0; 3], [0.0, 0.0, -1.0]), 1, vec![2]),
        ],
        vec![
            (line([10.0, 8.0, 0.0], Z), [0.0, 8.0]),
            (line([8.0, 10.0, 0.0], Z), [0.0, 8.0]),
            (circle([8.0, 8.0, 0.0], Z, X, 2.0), quarter),
            (circle([8.0, 8.0, 8.0], Z, X, 2.0), quarter),
            (line([0.0, 10.0, 8.0], X), [0.0, 8.0]),
            (line([0.0, 8.0, 10.0], X), [0.0, 8.0]),
            (circle([8.0, 8.0, 8.0], X, Y, 2.0), quarter),
            (line([10.0, 0.0, 8.0], Y), [0.0, 8.0]),
            (line([8.0, 0.0, 10.0], Y), [0.0, 8.0]),
            (circle([8.0, 8.0, 8.0], Y, Z, 2.0), quarter),
        ],
    );
    let (fillets, _) = blend_edges_named(&b, &ids);
    // The other two blends have no faces at their far ends here.
    assert_eq!(fillets.len(), 1, "{fillets:?}");
    assert!(
        runs(&fillets[0], [10.0, 10.0, 0.0], [10.0, 10.0, 10.0]),
        "{fillets:?}"
    );
}

/// A pocket's edge along y that runs from the pocket's rounded corner, a
/// cylinder of radius 25 mm made earlier it touches at y = -150, to the
/// corner at y = -125 with the next edge of the chain: the rounded corner's
/// other wall (y = -125) is no end of it, though its plane passes there.
/// (CTC 1's Fillet1.)
#[test]
fn an_edge_starts_on_the_rounded_corner_an_earlier_feature_made() {
    let (b, ids) = body(
        vec![
            (
                cylinder([240.0, 0.0, -60.0], Y, 10.0),
                165,
                vec![0, 1, 2, 3],
            ),
            (plane([0.0, 0.0, -50.0], Z), 163, vec![1, 5]),
            (plane([250.0, 0.0, 0.0], X), 66, vec![3, 6]),
            (cylinder([225.0, -150.0, 0.0], Z, 25.0), 66, vec![0, 6, 7]),
            (cylinder([0.0, -115.0, -60.0], X, 10.0), 165, vec![2, 4, 5]),
            (plane([0.0, -125.0, 0.0], Y), 163, vec![4, 7]),
        ],
        vec![
            (
                line([250.0, -150.0, -60.0], [-10.0, 20.0, 10.0]),
                [0.0, 1.0],
            ),
            (line([240.0, 0.0, -50.0], Y), [-130.0, -115.0]),
            (
                line([240.0, -115.0, -50.0], [10.0, -10.0, -10.0]),
                [0.0, 1.0],
            ),
            (line([250.0, 0.0, -60.0], Y), [-150.0, -125.0]),
            (line([0.0, -125.0, -60.0], X), [250.0, 400.0]),
            (line([0.0, -115.0, -50.0], X), [240.0, 400.0]),
            (line([250.0, -150.0, 0.0], Z), [-90.0, -60.0]),
            (line([225.0, -125.0, 0.0], Z), [-90.0, -60.0]),
        ],
    );
    let (fillets, _) = blend_edges_named(&b, &ids);
    let along_y: Vec<_> = fillets
        .iter()
        .filter(|f| f.axis.is_some_and(|(_, a)| a[1].abs() > 0.5))
        .collect();
    assert_eq!(along_y.len(), 1, "{fillets:?}");
    assert!(
        runs(along_y[0], [250.0, -150.0, -50.0], [250.0, -125.0, -50.0]),
        "{along_y:?}"
    );
}

/// An inner corner along y at x = 0, z = 20 mm and the top edges (y = 10)
/// that meet there, rounded with 2 mm in one feature: the top's blend runs
/// round the upright's. The two top edges ran to the corner itself, not to
/// the upright's blend, and the toroidal piece between them rounded no edge.
/// (FTC 10's Fillet1.)
#[test]
fn edges_run_to_the_corner_their_own_upright_filled() {
    let quarter = [0.0, std::f64::consts::FRAC_PI_2];
    let (down, left) = ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]);
    let (b, ids) = body(
        vec![
            (cylinder([-2.0, 8.0, 0.0], Z, 2.0), 9, vec![0, 1, 2, 3]),
            (
                Surface::Torus {
                    center: [2.0, 8.0, 18.0],
                    axis: Y,
                    ref_dir: X,
                    major: 4.0,
                    minor: 2.0,
                },
                9,
                vec![3, 4, 5, 6],
            ),
            (cylinder([2.0, 0.0, 18.0], Y, 2.0), 9, vec![4, 7, 8, 9]),
            (cylinder([0.0, 8.0, 22.0], X, 2.0), 9, vec![6, 10, 11, 12]),
            (plane([0.0; 3], X), 1, vec![1, 7]),
            (plane([0.0, 0.0, 20.0], down), 1, vec![8, 11]),
            (plane([0.0, 10.0, 0.0], Y), 1, vec![0, 5, 10]),
            (plane([0.0; 3], down), 1, vec![2]),
            (plane([30.0, 0.0, 0.0], X), 1, vec![12]),
            (plane([0.0; 3], [0.0, -1.0, 0.0]), 1, vec![9]),
        ],
        vec![
            (line([-2.0, 10.0, 0.0], Z), [0.0, 18.0]),
            (line([0.0, 8.0, 0.0], Z), [0.0, 18.0]),
            (circle([-2.0, 8.0, 0.0], down, Y, 2.0), quarter),
            (circle([-2.0, 8.0, 18.0], down, Y, 2.0), quarter),
            (circle([2.0, 8.0, 18.0], Y, left, 2.0), quarter),
            (circle([2.0, 10.0, 18.0], Y, left, 4.0), quarter),
            (circle([2.0, 8.0, 22.0], left, Y, 2.0), quarter),
            (line([0.0, 0.0, 18.0], Y), [0.0, 8.0]),
            (line([2.0, 0.0, 20.0], Y), [0.0, 8.0]),
            (circle([2.0, 0.0, 18.0], Y, left, 2.0), quarter),
            (line([0.0, 10.0, 22.0], X), [2.0, 30.0]),
            (line([0.0, 8.0, 20.0], X), [2.0, 30.0]),
            (circle([30.0, 8.0, 22.0], left, Y, 2.0), quarter),
        ],
    );
    let (fillets, _) = blend_edges_named(&b, &ids);
    assert_eq!(fillets.len(), 3, "{fillets:?}");
    let corner = [0.0, 10.0, 20.0];
    for far in [[0.0, 10.0, 0.0], [30.0, 10.0, 20.0], [0.0, 0.0, 20.0]] {
        assert!(
            fillets.iter().any(|f| runs(f, far, corner)),
            "{far:?}: {fillets:?}"
        );
    }
}

/// The foot of a boss of radius 20 mm where it stands in a wall at
/// y = 10: the foot's edge on the floor is an arc of 120 degrees between
/// the points where the boss meets the wall, the balls in those corners
/// standing before them. (CTC 5's Fillet1.)
#[test]
fn a_circular_edge_runs_to_the_wall_behind_the_balls() {
    let x = (22.0_f64 * 22.0 - 12.0 * 12.0).sqrt();
    let from = (12.0_f64 / 22.0).asin();
    let sweep = [from, std::f64::consts::PI - from];
    let ball = |x: f64| [x, 12.0, 2.0];
    // The torus's section at each end, from the floor up to the boss.
    let section = |x: f64| {
        let out = [-x / 22.0, -12.0 / 22.0, 0.0];
        // normal × down = the way to the boss.
        let normal = [out[1], -out[0], 0.0];
        circle(ball(x), normal, [0.0, 0.0, -1.0], 2.0)
    };
    let quarter = [0.0, std::f64::consts::FRAC_PI_2];
    let (b, ids) = body(
        vec![
            (
                Surface::Torus {
                    center: [0.0, 0.0, 2.0],
                    axis: Z,
                    ref_dir: X,
                    major: 22.0,
                    minor: 2.0,
                },
                9,
                vec![0, 1, 2, 3],
            ),
            (cylinder([0.0; 3], Z, 20.0), 1, vec![1]),
            (plane([0.0; 3], Z), 1, vec![0, 4, 6]),
            (plane([0.0, 10.0, 0.0], Y), 1, vec![5, 7]),
            (sphere(ball(x), 2.0), 9, vec![2, 8]),
            (sphere(ball(-x), 2.0), 9, vec![3, 9]),
            (cylinder([0.0, 12.0, 2.0], X, 2.0), 9, vec![4, 5, 8]),
            (cylinder([0.0, 12.0, 2.0], X, 2.0), 9, vec![6, 7, 9]),
        ],
        vec![
            (circle([0.0; 3], Z, X, 22.0), sweep),
            (circle([0.0, 0.0, 2.0], Z, X, 20.0), sweep),
            (section(x), quarter),
            (section(-x), quarter),
            (line([0.0, 12.0, 0.0], X), [x, 50.0]),
            (line([0.0, 10.0, 2.0], X), [x, 50.0]),
            (line([0.0, 12.0, 0.0], X), [-50.0, -x]),
            (line([0.0, 10.0, 2.0], X), [-50.0, -x]),
            (circle(ball(x), X, [0.0, -1.0, 0.0], 2.0), quarter),
            (circle(ball(-x), X, [0.0, -1.0, 0.0], 2.0), quarter),
        ],
    );
    let (fillets, _) = blend_edges_named(&b, &ids);
    let arcs: Vec<_> = fillets.iter().filter(|f| f.arc.is_some()).collect();
    assert_eq!(arcs.len(), 1, "{fillets:?}");
    let half = 300.0_f64.sqrt();
    assert!(
        runs(arcs[0], [half, 10.0, 0.0], [-half, 10.0, 0.0]),
        "{arcs:?}"
    );
    let arc = arcs[0].arc.unwrap();
    assert!((arc.radius - 0.02).abs() < 1e-9, "{arc:?}");
    assert!(near(arc.mid, [0.0, 20.0, 0.0]), "{arc:?}");
    let length = 20.0 * std::f64::consts::TAU / 3.0;
    assert!((arc.length * 1000.0 - length).abs() < 1e-6, "{arc:?}");
}

/// A ball of 2 mm rolling inside between a wall x = 10 and a cylinder of
/// radius 30 about x, from y = -15 to 15: the edge is the circle they meet
/// in between those two walls, 60 degrees of it, and its ends lie on them.
/// (CTC 5's Fillet1 where its cylinders cross.)
#[test]
fn a_rolling_ball_s_edge_is_where_its_sides_meet() {
    // An angle from z towards y about x: y = r sin, z = r cos.
    let round = |x: f64, r: f64| circle([x, 0.0, 0.0], [-1.0, 0.0, 0.0], Z, r);
    let on = |x: f64, r: f64, a: f64| [x, r * a.sin(), r * a.cos()];
    let (wall, top) = ((15.0_f64 / 28.0).asin(), (15.0_f64 / 30.0).asin());
    let chord = |s: f64| {
        let (p, q) = (on(10.0, 28.0, s * wall), on(8.0, 30.0, s * top));
        line(p, [q[0] - p[0], q[1] - p[1], q[2] - p[2]])
    };
    let (b, ids) = body(
        vec![
            (
                Surface::RollingBall {
                    supports: Box::new([
                        mitcad_asm::brep::BlendSupport::Surface(plane([10.0, 0.0, 0.0], X)),
                        mitcad_asm::brep::BlendSupport::Surface(cylinder([0.0; 3], X, 30.0)),
                    ]),
                    spine: round(8.0, 28.0),
                    range: [-wall, wall],
                    needed: [-wall, wall],
                    radius: 2.0,
                    stored: None,
                },
                9,
                vec![0, 1, 2, 3],
            ),
            (plane([10.0, 0.0, 0.0], X), 1, vec![0]),
            (cylinder([0.0; 3], X, 30.0), 1, vec![1]),
            (plane([0.0, -15.0, 0.0], Y), 1, vec![2]),
            (plane([0.0, 15.0, 0.0], Y), 1, vec![3]),
        ],
        vec![
            (round(10.0, 28.0), [-wall, wall]),
            (round(8.0, 30.0), [-top, top]),
            (chord(-1.0), [0.0, 1.0]),
            (chord(1.0), [0.0, 1.0]),
        ],
    );
    let (fillets, _) = blend_edges_named(&b, &ids);
    assert_eq!(fillets.len(), 1, "{fillets:?}");
    let e = &fillets[0];
    let z = 675.0_f64.sqrt();
    assert!(runs(e, [10.0, -15.0, z], [10.0, 15.0, z]), "{e:?}");
    let along = e.along.expect("its middle and length");
    let off = (0..3)
        .map(|i| (along.mid[i] * 1000.0 - [10.0, 0.0, 30.0][i]).abs())
        .fold(0.0, f64::max);
    assert!(off < 1e-3, "{along:?}");
    let length = 30.0 * std::f64::consts::PI / 3.0;
    assert!((along.length * 1000.0 - length).abs() < 1e-3, "{along:?}");
}
