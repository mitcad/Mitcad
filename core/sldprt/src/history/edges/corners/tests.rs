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

/// A block's corner (10, 10, 10) mm whose two top edges one feature
/// chamfered by 2 mm, the strips mitred with each other: each edge runs to
/// the corner, not to where the other strip's plane cuts it at 8 mm.
/// (CTC 1's Chamfer1, round a hexagon's top.)
#[test]
fn a_chamfer_s_edge_runs_through_the_mitre_to_the_corner() {
    let slope = std::f64::consts::FRAC_1_SQRT_2;
    let (b, ids) = body(
        vec![
            (
                plane([10.0, 0.0, 8.0], [slope, 0.0, slope]),
                9,
                vec![0, 1, 2, 3],
            ),
            (
                plane([0.0, 10.0, 8.0], [0.0, slope, slope]),
                9,
                vec![4, 5, 6, 3],
            ),
            (plane([10.0, 0.0, 0.0], X), 1, vec![0]),
            (plane([0.0, 10.0, 0.0], Y), 1, vec![4]),
            (plane([0.0, 0.0, 10.0], Z), 1, vec![1, 5]),
            (plane([0.0; 3], [0.0, -1.0, 0.0]), 1, vec![2]),
            (plane([0.0; 3], [-1.0, 0.0, 0.0]), 1, vec![6]),
        ],
        vec![
            (line([10.0, 0.0, 8.0], Y), [0.0, 10.0]),
            (line([8.0, 0.0, 10.0], Y), [0.0, 8.0]),
            (line([10.0, 0.0, 8.0], [-2.0, 0.0, 2.0]), [0.0, 1.0]),
            (line([10.0, 10.0, 8.0], [-2.0, -2.0, 2.0]), [0.0, 1.0]),
            (line([0.0, 10.0, 8.0], X), [0.0, 10.0]),
            (line([0.0, 8.0, 10.0], X), [0.0, 8.0]),
            (line([0.0, 10.0, 8.0], [0.0, -2.0, 2.0]), [0.0, 1.0]),
        ],
    );
    let (_, chamfers) = blend_edges_named(&b, &ids);
    assert_eq!(chamfers.len(), 2, "{chamfers:?}");
    for end in [[10.0, 0.0, 10.0], [0.0, 10.0, 10.0]] {
        assert!(
            chamfers.iter().any(|e| runs(e, end, [10.0; 3])),
            "{chamfers:?}"
        );
    }
}

/// A ball of 2 mm that rolls all the way round a post of 10 mm radius on a
/// plane, the plane a B-spline surface too (as a drafted ellipse's wall is
/// stored): the closed edge is the circle at the post's foot, by points
/// round it. (CTC 2's Fillet3 round its drafted bosses.)
#[test]
fn a_rolling_ball_all_the_way_round_has_a_closed_edge() {
    use std::f64::consts::TAU;
    let flat = mitcad_asm::brep::BSplineSurface {
        u_degree: 1,
        v_degree: 1,
        u_knots: vec![0.0, 1.0],
        u_mults: vec![2, 2],
        v_knots: vec![0.0, 1.0],
        v_mults: vec![2, 2],
        nu: 2,
        nv: 2,
        poles: vec![
            [-20.0, -20.0, 0.0],
            [-20.0, 20.0, 0.0],
            [20.0, -20.0, 0.0],
            [20.0, 20.0, 0.0],
        ],
        weights: None,
        u_periodic: false,
        v_periodic: false,
        u_closed: false,
        v_closed: false,
    };
    for foot in [plane([0.0; 3], Z), Surface::BSpline(flat)] {
        let post = cylinder([0.0; 3], Z, 10.0);
        let (b, ids) = body(
            vec![
                (
                    Surface::RollingBall {
                        supports: Box::new([
                            mitcad_asm::brep::BlendSupport::Surface(plane([0.0; 3], Z)),
                            mitcad_asm::brep::BlendSupport::Surface(post.clone()),
                        ]),
                        spine: circle([0.0, 0.0, 2.0], Z, X, 12.0),
                        range: [0.0, TAU],
                        needed: [0.0, TAU],
                        radius: 2.0,
                        stored: None,
                    },
                    9,
                    vec![0, 1],
                ),
                (foot, 1, vec![0]),
                (post, 1, vec![1]),
            ],
            vec![
                (circle([0.0; 3], Z, X, 12.0), [0.0, TAU]),
                (circle([0.0, 0.0, 2.0], Z, X, 10.0), [0.0, TAU]),
            ],
        );
        let (fillets, _) = blend_edges_named(&b, &ids);
        assert_eq!(fillets.len(), 1, "{fillets:?}");
        let along = fillets[0].along.expect("its middle and length");
        let round = along.round.expect("its points");
        for p in round {
            assert!((p[0].hypot(p[1]) * 1000.0 - 10.0).abs() < 1e-6, "{p:?}");
            assert!(p[2].abs() * 1000.0 < 1e-6, "{p:?}");
        }
        assert!(near(along.mid, [-10.0, 0.0, 0.0]), "{along:?}");
        assert!((along.length * 1000.0 - TAU * 10.0).abs() < 1e-3);
    }
}
