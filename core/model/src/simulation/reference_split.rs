// SPDX-License-Identifier: MIT
//! The reference mesh made finer without the mesher that made it
//! (mitcad#7358), so that what the agreed study
//! ([`super::reference_results`]) says of it is the body's answer and not
//! that mesh's own error.
//!
//! **The split:** each quadratic tetrahedron becomes eight, on its ten nodes
//! as their corners. The new mid-edge nodes lie on the element's own map, so
//! the pieces fill exactly the shape it had, curved sides too, and every
//! displacement the whole mesh could take the split one can: its error only
//! falls. The pieces of element `e` are the elements `8 e` to `8 e + 7`.
//!
//! **The stress at a point** inside a split element is read from a quadratic
//! fit through the stresses at its pieces' integration points. The average at
//! a node, which a probe shows, is up to 4 % off there even on the split mesh;
//! the fit through eight pieces and through 64 agree within 0.5 % at 31 of the
//! 32 points tried (1.4 % at the last).

use std::collections::HashMap;

use mitcad_fea::element::{self, GAUSS4, NODE_NATURAL};
use mitcad_fea::mesh::TET10_EDGES;
use mitcad_fea::{Mesh, StaticResult, SymTensor, Tet10};
use mitcad_vec3::{self as v3, Vec3};

/// The corners of an element's eight pieces among its ten nodes, each
/// positively oriented: one at each corner, four round the inside diagonal
/// from the middle of edge 0–1 to that of 2–3.
const PIECES: [[usize; 4]; 8] = [
    [0, 4, 6, 7],
    [4, 1, 5, 8],
    [6, 5, 2, 9],
    [7, 8, 9, 3],
    [4, 9, 5, 6],
    [4, 9, 6, 7],
    [4, 9, 7, 8],
    [4, 9, 8, 5],
];

/// The terms of a quadratic in three variables.
const TERMS: usize = 10;

/// The mesh with every element split into eight; its boundary is not tagged.
pub(super) fn split(mesh: &Mesh) -> Mesh {
    let mut nodes = mesh.nodes.clone();
    let mut between: HashMap<(usize, usize), usize> = HashMap::new();
    let mut elements = Vec::with_capacity(8 * mesh.elements.len());
    for (index, whole) in mesh.elements.iter().enumerate() {
        let points = mesh.element_points(index);
        for piece in PIECES {
            let mut new = [0usize; 10];
            for (k, local) in piece.iter().enumerate() {
                new[k] = whole.nodes[*local];
            }
            for (k, [a, b]) in TET10_EDGES.iter().enumerate() {
                let (p, q) = (piece[*a], piece[*b]);
                let (m, n) = (whole.nodes[p], whole.nodes[q]);
                new[4 + k] = *between.entry((m.min(n), m.max(n))).or_insert_with(|| {
                    let xi =
                        std::array::from_fn(|i| 0.5 * (NODE_NATURAL[p][i] + NODE_NATURAL[q][i]));
                    nodes.push(position(&points, xi));
                    nodes.len() - 1
                });
            }
            elements.push(Tet10 {
                nodes: new,
                body: whole.body,
            });
        }
    }
    Mesh {
        nodes,
        elements,
        ..Mesh::default()
    }
}

fn position(points: &[Vec3; 10], xi: [f64; 3]) -> Vec3 {
    points
        .iter()
        .zip(element::shape(xi))
        .fold([0.0; 3], |sum, (p, share)| v3::add_scaled(sum, *p, share))
}

/// The stress at `at`, inside the element `whole` of the mesh that was split
/// `splits` times (at least once) into `mesh`: a quadratic fitted to the
/// stresses at the integration points of its pieces, each by the volume it
/// stands for. `size` is the element size, for the fit's scale. `None` when
/// the points do not determine a quadratic.
pub(super) fn stress_at(
    mesh: &Mesh,
    result: &StaticResult,
    whole: usize,
    splits: u32,
    at: Vec3,
    size: f64,
) -> Option<SymTensor> {
    let pieces = 8usize.pow(splits);
    // The normal equations: a row per term, then the six stress components.
    let mut rows = [[0.0; TERMS + 6]; TERMS];
    for index in whole * pieces..(whole + 1) * pieces {
        let points = mesh.element_points(index);
        for (xi, weight) in GAUSS4 {
            let share = weight * element::geometry_at(&points, xi)?.det;
            let [x, y, z] = v3::scale(v3::sub(position(&points, xi), at), 1.0 / size);
            let terms = [1.0, x, y, z, x * x, y * y, z * z, x * y, y * z, z * x];
            let mut stress = [0.0; 6];
            for (own, n) in result.stress[index].iter().zip(element::shape(xi)) {
                for (sum, value) in stress.iter_mut().zip(own.0) {
                    *sum += n * value;
                }
            }
            for (row, term) in rows.iter_mut().zip(terms) {
                for (entry, other) in row.iter_mut().zip(terms.iter().chain(&stress)) {
                    *entry += share * term * other;
                }
            }
        }
    }
    // The fit's value at `at` is its constant term.
    solve(rows).map(|solution| SymTensor(solution[0]))
}

/// The solution of the equations `rows` (the matrix, then six right-hand
/// sides) by Gaussian elimination with the largest pivot of each column.
fn solve(mut rows: [[f64; TERMS + 6]; TERMS]) -> Option<[[f64; 6]; TERMS]> {
    let scale = rows[0][0].abs();
    for column in 0..TERMS {
        let pivot = (column..TERMS)
            .max_by(|a, b| rows[*a][column].abs().total_cmp(&rows[*b][column].abs()))?;
        if rows[pivot][column].is_nan() || rows[pivot][column].abs() <= 1e-14 * scale {
            return None;
        }
        rows.swap(column, pivot);
        let from = rows[column];
        for (index, row) in rows.iter_mut().enumerate() {
            if index != column {
                let factor = row[column] / from[column];
                for (entry, above) in row.iter_mut().zip(from) {
                    *entry -= factor * above;
                }
            }
        }
    }
    Some(std::array::from_fn(|k| {
        std::array::from_fn(|i| rows[k][TERMS + i] / rows[k][k])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One tetrahedron with one edge's middle moved out: a curved element.
    fn curved() -> Mesh {
        let mut nodes: Vec<Vec3> = NODE_NATURAL.iter().map(|p| v3::scale(*p, 2.0)).collect();
        nodes[5] = [1.1, 1.1, 0.0];
        Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: std::array::from_fn(|k| k),
                body: 0,
            }],
            ..Mesh::default()
        }
    }

    fn volume(mesh: &Mesh) -> f64 {
        (0..mesh.elements.len())
            .flat_map(|index| {
                let points = mesh.element_points(index);
                GAUSS4.map(|(xi, weight)| {
                    let det = element::geometry_at(&points, xi).unwrap().det;
                    assert!(det > 0.0, "element {index}");
                    weight * det
                })
            })
            .sum()
    }

    #[test]
    fn a_split_keeps_the_shape_and_shares_the_new_nodes() {
        let once = split(&curved());
        assert_eq!(once.elements.len(), 8);
        // Ten nodes and one in the middle of each of the 24 half edges and
        // edges on the sides and the inside diagonal.
        assert_eq!(once.nodes.len(), 10 + 24 + 1);
        once.validate(1).unwrap();
        // On the element's own map: the half edge beside the moved middle.
        let on = position(&curved().element_points(0), [0.75, 0.25, 0.0]);
        assert!(
            once.nodes.iter().any(|n| v3::distance(*n, on) < 1e-12),
            "{on:?}"
        );
        let twice = split(&once);
        assert_eq!(twice.elements.len(), 64);
        twice.validate(1).unwrap();
        // The straight tetrahedron's volume to rounding.
        let mut straight = curved();
        straight.nodes[5] = [1.0, 1.0, 0.0];
        for mesh in [&straight, &split(&straight), &split(&split(&straight))] {
            assert!((volume(mesh) - 8.0 / 6.0).abs() < 1e-12);
        }
    }

    #[test]
    fn a_stress_quadratic_in_the_place_is_read_exactly() {
        let mut whole = curved();
        whole.nodes[5] = [1.0, 1.0, 0.0];
        let mesh = split(&split(&whole));
        let field = |p: Vec3| 3.0 + p[0] - 2.0 * p[1] * p[2] + 0.5 * p[2] * p[2];
        // Values linear in each piece, right at its integration points: the
        // value there extrapolated to the nodes.
        let result = StaticResult {
            load_case: String::new(),
            displacement: Vec::new(),
            strain: Vec::new(),
            stress: (0..mesh.elements.len())
                .map(|index| {
                    let points = mesh.element_points(index);
                    let own = GAUSS4.map(|(xi, _)| field(position(&points, xi)));
                    NODE_NATURAL.map(|xi| {
                        // A linear field from its values at the four points,
                        // whose volume coordinates are a and three b.
                        let (a, b) = (0.585_410_196_624_968_5, 0.138_196_601_125_010_5);
                        let l = [1.0 - xi[0] - xi[1] - xi[2], xi[0], xi[1], xi[2]];
                        let value: f64 = l
                            .iter()
                            .zip(own)
                            .map(|(l, value)| (l - b) / (a - b) * value)
                            .sum();
                        SymTensor([value, 0.0, 0.0, 0.0, 2.0 * value, 0.0])
                    })
                })
                .collect(),
            reactions: Vec::new(),
            iterations: 0,
            applied: Default::default(),
        };
        let at = [0.5, 0.5, 0.5];
        let read = stress_at(&mesh, &result, 0, 2, at, 2.0).unwrap();
        assert!((read.0[0] - field(at)).abs() < 1e-9, "{read:?}");
        assert!((read.0[4] - 2.0 * field(at)).abs() < 1e-9, "{read:?}");
        assert!(read.0[1].abs() < 1e-9, "{read:?}");
    }
}
