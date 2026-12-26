// SPDX-License-Identifier: MIT
//! What an impact analysis finds: the highest stress of the whole time at
//! every node, the bodies' shapes at a number of moments, the shape they are
//! left with, and the forces, the decelerations and the energies over time.
//!
//! The results are on the study's own mesh. Two load cases of a
//! [`StaticSolution`](crate::StaticSolution) show them as every other
//! study's: [`HIGHEST`], the most stressed element's stress at each node at
//! the node's own worst moment, on the bodies as they were when the highest
//! one of all occurred, and [`END`]. The bodies at any kept moment come from
//! [`ImpactResults::case_at`].

use std::collections::HashSet;

use mitcad_vec3::{self as v3, Vec3};

use super::linear::{Linear, PIECES, facets};
use crate::analysis::StaticResult;
use crate::applied::Applied;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::mesh::Mesh;
use crate::surface::SurfaceField;
use crate::tensor::SymTensor;

/// The case of the highest stresses of the whole time.
pub const HIGHEST: &str = "Highest stress";
/// The case of the last moment solved.
pub const END: &str = "End";

/// The bodies at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub time: f64,
    /// Each node's displacement from where it started, the flight and the
    /// turning of the body included.
    pub displacement: Vec<[f32; 3]>,
    /// Each node's stress (xx, yy, zz, xy, yz, zx).
    pub stress: Vec<[f32; 6]>,
    /// Each node's equivalent plastic strain; empty when no body yields.
    pub plastic: Vec<f32>,
}

/// An element that broke: a piece of one of the mesh's elements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrokenElement {
    /// The piece: `number / 8` is the mesh's element.
    pub number: u32,
    pub time: f64,
}

/// A largest value and when it was.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub value: f64,
    pub time: f64,
}

/// What happened to one body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyImpact {
    /// Its mass, without any added.
    pub mass: f64,
    /// Whether it may yield, break and is stronger when strained fast.
    pub yields: bool,
    pub breaks: bool,
    pub follows_speed: bool,
    /// Its Young's modulus and Poisson's ratio, for the elastic strain of a
    /// moment.
    pub elastic: [f64; 2],
    /// The largest equivalent plastic strain at a node, and its node.
    pub plastic: f64,
    pub plastic_node: usize,
    /// The largest acceleration of its center of mass, a mean over each
    /// interval of the curves.
    pub acceleration: Peak,
    /// The largest change of its shape it is left with, and its node; 0 when
    /// it did not yield.
    pub permanent: f64,
    pub permanent_node: usize,
    /// Its pieces that broke.
    pub broken: usize,
}

/// Where the energy is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Energies {
    /// Of motion, the ball's with it.
    pub kinetic: f64,
    /// Held in the bodies' elastic strain.
    pub elastic: f64,
    /// Taken by yielding.
    pub plastic: f64,
    /// Taken by the viscosity that keeps the waves smooth.
    pub viscous: f64,
    /// Taken by the floor from the nodes that land on it, friction left out,
    /// and by the supports.
    pub landing: f64,
    /// Taken by friction.
    pub friction: f64,
    /// Held in the contact between the bodies and with the ball.
    pub contact: f64,
    /// Given by gravity since the start.
    pub gravity: f64,
    /// What the sum misses: 0 for an exact solve.
    pub missing: f64,
}

impl Energies {
    /// The values in the order of their fields.
    pub fn values(&self) -> [f64; 9] {
        [
            self.kinetic,
            self.elastic,
            self.plastic,
            self.viscous,
            self.landing,
            self.friction,
            self.contact,
            self.gravity,
            self.missing,
        ]
    }

    /// The energies of [`Energies::values`].
    pub fn of(values: [f64; 9]) -> Self {
        let [
            kinetic,
            elastic,
            plastic,
            viscous,
            landing,
            friction,
            contact,
            gravity,
            missing,
        ] = values;
        Self {
            kinetic,
            elastic,
            plastic,
            viscous,
            landing,
            friction,
            contact,
            gravity,
            missing,
        }
    }
}

/// The curves over time. Forces and accelerations are means over the time
/// since the point before, so that a curve's area is the whole push however
/// short its spikes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub times: Vec<f64>,
    /// The force across the floor.
    pub floor: Vec<f64>,
    /// The force on the ball.
    pub ball: Vec<f64>,
    /// The force of all supports together.
    pub supports: Vec<f64>,
    /// The acceleration of each body's center of mass, body after body at
    /// each time.
    pub accelerations: Vec<f64>,
    pub energies: Vec<Energies>,
}

/// The results of an impact analysis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImpactResults {
    /// The time solved, and the time it was to solve.
    pub end: f64,
    pub planned: f64,
    /// Whether the time was found by itself.
    pub automatic: bool,
    /// Whether something still touched the bodies at the end.
    pub touching: bool,
    /// The first and the last moment something touched them; none: nothing
    /// did.
    pub touched: Option<[f64; 2]>,
    pub steps: usize,
    /// The shortest step taken.
    pub shortest_step: f64,
    /// The linear elements moved, and the mesh's elements whose edges were
    /// made straight for them.
    pub elements: usize,
    pub straightened: usize,
    /// The mass mass scaling added, and the bodies' own.
    pub added_mass: f64,
    pub mass: f64,
    /// The time the solve was to take when it started and the time it took,
    /// in seconds of the clock.
    pub estimated_seconds: f64,
    pub seconds: f64,
    pub bodies: Vec<BodyImpact>,
    /// The highest von Mises stress of the whole time: the node, the stress
    /// and the moment.
    pub highest_node: usize,
    pub highest: Peak,
    /// When each node's stress was highest.
    pub highest_times: Vec<f32>,
    /// The highest force across the floor and on the ball.
    pub floor_force: Peak,
    pub ball_force: Peak,
    /// Each node's change of shape at the end, the body's own motion taken
    /// off; empty when no body yielded.
    pub permanent: Vec<[f32; 3]>,
    pub broken: Vec<BrokenElement>,
    pub frames: Vec<Frame>,
    pub history: History,
}

/// The elastic strain of a stress.
fn elastic_strain(stress: &SymTensor, [youngs, poisson]: [f64; 2]) -> SymTensor {
    if youngs <= 0.0 {
        return SymTensor::default();
    }
    let trace = stress.trace();
    let mut strain = stress.0.map(|s| s * (1.0 + poisson) / youngs);
    for value in &mut strain[..3] {
        *value -= poisson * trace / youngs;
    }
    SymTensor(strain)
}

/// A case of nodes' stresses and displacements, its strain the elastic one.
pub(super) fn case_of(
    mesh: &Mesh,
    bodies: &[BodyImpact],
    name: &str,
    displacement: Vec<Vec3>,
    stress: impl Fn(usize) -> SymTensor,
) -> StaticResult {
    let stresses: Vec<[SymTensor; 10]> =
        mesh.elements.iter().map(|e| e.nodes.map(&stress)).collect();
    let strain = mesh
        .elements
        .iter()
        .zip(&stresses)
        .map(|(element, values)| {
            let elastic = bodies.get(element.body).map_or([0.0; 2], |b| b.elastic);
            values.map(|s| elastic_strain(&s, elastic))
        })
        .collect();
    StaticResult {
        load_case: name.to_owned(),
        displacement,
        strain,
        stress: stresses,
        reactions: Vec::new(),
        iterations: 0,
        applied: Applied::default(),
    }
}

impl Frame {
    fn displacements(&self) -> Vec<Vec3> {
        self.displacement.iter().map(|u| u.map(f64::from)).collect()
    }
}

impl ImpactResults {
    /// The kept moment nearest `time`.
    pub fn nearest(&self, time: f64) -> Option<&Frame> {
        self.frames
            .iter()
            .min_by(|a, b| (a.time - time).abs().total_cmp(&(b.time - time).abs()))
    }

    /// The bodies at the kept moment nearest `time`, as a load case of
    /// `name`; none when no moment was kept.
    pub fn case_at(&self, mesh: &Mesh, time: f64, name: &str) -> Option<StaticResult> {
        let frame = self.nearest(time)?;
        Some(case_of(
            mesh,
            &self.bodies,
            name,
            frame.displacements(),
            |node| {
                frame
                    .stress
                    .get(node)
                    .map_or_else(SymTensor::default, |s| SymTensor(s.map(f64::from)))
            },
        ))
    }

    /// The nodes' plastic strains at the kept moment nearest `time`, or at
    /// the end; none when no body yields.
    pub fn plastic_at(&self, time: Option<f64>) -> Option<Vec<f64>> {
        let frame = match time {
            Some(time) => self.nearest(time)?,
            None => self.frames.last()?,
        };
        (!frame.plastic.is_empty()).then(|| frame.plastic.iter().map(|p| f64::from(*p)).collect())
    }

    /// Where the energy is at the end.
    pub fn energies(&self) -> Energies {
        self.history.energies.last().copied().unwrap_or_default()
    }

    /// What the energies miss at most over the time, as a share of all the
    /// energy there was: the solve's own check.
    pub fn energy_error(&self) -> f64 {
        let all = self
            .history
            .energies
            .iter()
            .map(|e| e.kinetic + e.elastic)
            .fold(0.0, f64::max);
        let missing = self
            .history
            .energies
            .iter()
            .map(|e| e.missing.abs())
            .fold(0.0, f64::max);
        if all > 0.0 { missing / all } else { 0.0 }
    }

    /// The outside of the bodies without what has broken by `time`, the
    /// points moved by `displacement` times `scale`; none when nothing had.
    pub fn broken_surface(
        &self,
        mesh: &Mesh,
        values: &[f64],
        displacement: &[Vec3],
        scale: f64,
        time: f64,
    ) -> Result<Option<SurfaceField>, FeaError> {
        let gone: HashSet<u32> = self
            .broken
            .iter()
            .filter(|b| b.time <= time)
            .map(|b| b.number)
            .collect();
        if gone.is_empty() {
            return Ok(None);
        }
        let linear = Linear::of(mesh)?;
        // The faces of what is left that no other piece left has.
        let mut faces: std::collections::HashMap<[u32; 3], Option<[u32; 3]>> =
            std::collections::HashMap::new();
        for (index, tet) in linear.tets.iter().enumerate() {
            if gone.contains(&(index as u32)) {
                continue;
            }
            let [a, b, c, d] = *tet;
            for face in [[b, c, d], [a, d, c], [a, b, d], [a, c, b]] {
                let mut key = face;
                key.sort_unstable();
                faces
                    .entry(key)
                    .and_modify(|seen| *seen = None)
                    .or_insert(Some(face));
            }
        }
        let mut outside: Vec<[u32; 3]> = faces.into_values().flatten().collect();
        outside.sort_unstable();
        let mut field = SurfaceField {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            ..SurfaceField::default()
        };
        let mut vertex_of = vec![u32::MAX; mesh.nodes.len()];
        for face in outside {
            field.triangles.push(face.map(|node| {
                let n = node as usize;
                if vertex_of[n] == u32::MAX {
                    vertex_of[n] = field.points.len() as u32;
                    let value = values.get(n).copied().unwrap_or(0.0);
                    let u = displacement.get(n).copied().unwrap_or_default();
                    field.points.push(v3::add_scaled(mesh.nodes[n], u, scale));
                    field.values.push(value);
                    field.min = field.min.min(value);
                    field.max = field.max.max(value);
                }
                vertex_of[n]
            }));
        }
        if field.values.is_empty() {
            field.min = 0.0;
            field.max = 0.0;
        }
        Ok(Some(field))
    }

    /// How many pieces there are of the mesh's elements.
    pub fn pieces(mesh: &Mesh) -> usize {
        PIECES * mesh.elements.len()
    }
}

/// The outside of `mesh` as an impact moves it, for the sizes of its faces.
pub(super) fn outside_area(mesh: &Mesh, linear: &Linear) -> f64 {
    facets(mesh, linear)
        .iter()
        .map(|f| crate::contacts::triangle_area(&f.nodes.map(|n| linear.nodes[n as usize])))
        .sum()
}

/// The displacements `moved` of the nodes `nodes` at `places` without the
/// motion of the whole (its shift, and the turn that fits best by the
/// masses: Horn, "Closed-form solution of absolute orientation using unit
/// quaternions", 1987), in the axes the body started in.
pub(super) fn shape_change(
    places: &[Vec3],
    moved: &[Vec3],
    masses: &[f64],
    nodes: &[usize],
) -> Vec<Vec3> {
    let total: f64 = nodes.iter().map(|n| masses[*n]).sum();
    if total <= 0.0 {
        return vec![[0.0; 3]; nodes.len()];
    }
    let (mut before, mut shift) = ([0.0; 3], [0.0; 3]);
    for n in nodes {
        before = v3::add_scaled(before, places[*n], masses[*n] / total);
        shift = v3::add_scaled(shift, moved[*n], masses[*n] / total);
    }
    let mut s = [[0.0; 3]; 3];
    for n in nodes {
        let from = v3::sub(places[*n], before);
        let to = v3::add(from, v3::sub(moved[*n], shift));
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += masses[*n] * from[i] * to[j];
            }
        }
    }
    let matrix = [
        s[0][0] + s[1][1] + s[2][2],
        s[1][2] - s[2][1],
        s[2][0] - s[0][2],
        s[0][1] - s[1][0],
        s[1][2] - s[2][1],
        s[0][0] - s[1][1] - s[2][2],
        s[0][1] + s[1][0],
        s[2][0] + s[0][2],
        s[2][0] - s[0][2],
        s[0][1] + s[1][0],
        s[1][1] - s[0][0] - s[2][2],
        s[1][2] + s[2][1],
        s[0][1] - s[1][0],
        s[2][0] + s[0][2],
        s[1][2] + s[2][1],
        s[2][2] - s[0][0] - s[1][1],
    ];
    let (_, vectors) = symmetric_eigen(&matrix, 4);
    // The vector of the largest value is the turn.
    let [w, x, y, z] = match vectors.last().map(Vec::as_slice) {
        Some(&[w, x, y, z]) => [w, x, y, z],
        _ => [1.0, 0.0, 0.0, 0.0],
    };
    let turn = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    nodes
        .iter()
        .map(|n| {
            let from = v3::sub(places[*n], before);
            let to = v3::add(from, v3::sub(moved[*n], shift));
            // Turned back: the transpose.
            let back = [0, 1, 2].map(|j| (0..3).map(|i| turn[i][j] * to[i]).sum::<f64>());
            v3::sub(back, from)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_and_shifted_body_has_kept_its_shape() {
        let places = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 6.0, 0.0],
            [0.0, 0.0, 3.0],
            [4.0, 4.0, 4.0],
        ];
        let (sin, cos) = 2.0_f64.sin_cos();
        let moved = places.map(|p| {
            let turned = [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1], p[2]];
            v3::add(v3::sub(turned, p), [5.0, -7.0, 2.0])
        });
        let nodes = [0, 1, 2, 3, 4];
        let masses = [1.0, 2.0, 1.0, 3.0, 1.0];
        for change in shape_change(&places, &moved, &masses, &nodes) {
            assert!(v3::norm(change) < 1e-9, "{change:?}");
        }
        // One node pressed in: the change is there, in the first axes.
        let mut pressed = moved;
        pressed[3] = v3::add(pressed[3], [0.0, 0.0, -0.5]);
        let change = shape_change(&places, &pressed, &[1.0, 1.0, 1.0, 1e-9, 1.0], &nodes);
        assert!(v3::distance(change[3], [0.0, 0.0, -0.5]) < 1e-6);
    }

    #[test]
    fn the_elastic_strain_of_a_pulled_bar() {
        let stress = SymTensor([200.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let strain = elastic_strain(&stress, [200_000.0, 0.3]);
        assert!((strain.0[0] - 1e-3).abs() < 1e-15);
        assert!((strain.0[1] + 3e-4).abs() < 1e-15);
    }
}
