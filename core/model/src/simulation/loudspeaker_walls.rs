// SPDX-License-Identifier: MIT
//! The walls of a loudspeaker study's box as they swing (mitcad#7998): their
//! modes by the finite element solver a vibration study has, the bodies
//! joined where they touch, the drivers as masses where their frames are
//! held and the box on its feet. Each mode comes with what the air needs of
//! it: its frequency, its modal mass, its loss factor by how much of its
//! energy bends which body, and its shape on the walls' surface.

use mitcad_acoustics::{WallMode, Walls};
use mitcad_fea::modal::{ModalSettings, ModeRequest, solve_modal};
use mitcad_fea::{
    BoundaryFace, Control, Load, LoadKind, Mesh, Selection, StaticProblem, StaticResult, Support,
    SupportKind, SymTensor, TaggedVertex,
};
use mitcad_vec3::{self as v3, Vec3};

use super::SimulationStudy;
use super::loudspeaker::Standing;
use super::loudspeaker_mesh::{Stand, meters};
use super::problem::{BodyInput, build_problem, solver_settings};
use crate::mesh_tools::bvh::closest_on_triangle;

/// The walls' modes are found up to so many times the highest frequency, as
/// the air's are.
const BEYOND: f64 = 1.5;
/// A foot's radius, mm, and how far from the box's edges its middle stands,
/// as a share of the box's width and depth.
const FOOT: f64 = 12.0;
const FOOT_INSET: f64 = 0.1;
/// Faces this near the lowest place are the box's bottom, mm.
const BOTTOM: f64 = 0.05;
/// Tonnes to kilograms.
const TONNE: f64 = 1e3;

/// A driver on the walls.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverMass {
    pub name: String,
    /// The middle of its bodies' mass, mm.
    pub center: Vec3,
    /// What does not move with its cone, kg.
    pub mass: f64,
    /// Where its frame is held, mm.
    pub frame: Vec<Vec3>,
}

/// What the walls' modes are solved of.
pub struct WallInput {
    /// The walls alone, with their contacts: its names and its contact
    /// tolerance.
    pub study: SimulationStudy,
    pub bodies: Vec<BodyInput>,
    /// By body: its material's loss factor.
    pub losses: Vec<f64>,
    pub drivers: Vec<DriverMass>,
    pub standing: Standing,
    pub stand: Stand,
    /// Hz.
    pub highest: f64,
}

/// The walls solved.
pub struct SolvedWalls {
    pub walls: Walls,
    /// By mode: whether the box moves as one piece.
    pub rigid: Vec<bool>,
    pub elements: usize,
}

/// `σ : ε` summed over a tetrahedron from the values at its corners, both
/// linear in it.
fn energy(volume: f64, stress: &[SymTensor; 10], strain: &[SymTensor; 10]) -> f64 {
    (0..6)
        .map(|c| {
            let twice = if c < 3 { 1.0 } else { 2.0 };
            let (mut alike, mut sum_s, mut sum_e) = (0.0, 0.0, 0.0);
            for k in 0..4 {
                let (s, e) = (stress[k].0[c], strain[k].0[c]);
                alike += s * e;
                sum_s += s;
                sum_e += e;
            }
            twice * (alike + sum_s * sum_e)
        })
        .sum::<f64>()
        * volume
        / 20.0
}

fn volume_of(mesh: &Mesh, element: usize) -> f64 {
    let [a, b, c, d] = [0, 1, 2, 3].map(|k| mesh.nodes[mesh.elements[element].nodes[k]]);
    v3::dot(v3::cross(v3::sub(b, a), v3::sub(c, a)), v3::sub(d, a)).abs() / 6.0
}

/// A motion of the whole box as one piece: the speed of a place and the
/// turn about it.
struct Rigid {
    at: Vec3,
    moved: Vec3,
    turned: Vec3,
}

impl Rigid {
    /// The one the nodes make.
    fn of(nodes: &[Vec3], shape: &[Vec3]) -> Self {
        let share = 1.0 / nodes.len().max(1) as f64;
        let mean =
            |all: &[Vec3]| v3::scale(all.iter().fold([0.0; 3], |sum, v| v3::add(sum, *v)), share);
        let (at, moved) = (mean(nodes), mean(shape));
        // Least squares: (Σ d² I − d dᵀ) θ = Σ d × u.
        let (mut matrix, mut right) = ([[0.0; 3]; 3], [0.0; 3]);
        for (p, u) in nodes.iter().zip(shape) {
            let d = v3::sub(*p, at);
            let square = v3::dot(d, d);
            for i in 0..3 {
                matrix[i][i] += square;
                for j in 0..3 {
                    matrix[i][j] -= d[i] * d[j];
                }
            }
            right = v3::add(right, v3::cross(d, v3::sub(*u, moved)));
        }
        let [a, b, c] = matrix;
        let whole = v3::dot(a, v3::cross(b, c));
        // Cramer's rule; the matrix is symmetric.
        let turned = if whole.abs() > 0.0 {
            [
                v3::dot(right, v3::cross(b, c)) / whole,
                v3::dot(right, v3::cross(c, a)) / whole,
                v3::dot(right, v3::cross(a, b)) / whole,
            ]
        } else {
            [0.0; 3]
        };
        Self { at, moved, turned }
    }

    fn of_place(&self, p: Vec3) -> Vec3 {
        v3::add(self.moved, v3::cross(self.turned, v3::sub(p, self.at)))
    }
}

/// `∫ ρ u² dV` of a rigid motion over the walls with the drivers' masses,
/// tonnes.
fn rigid_mass(problem: &StaticProblem, drivers: &[DriverMass], motion: &Rigid) -> f64 {
    let mesh = &problem.mesh;
    let walls: f64 = (0..mesh.elements.len())
        .map(|e| {
            let element = &mesh.elements[e];
            let density = problem
                .bodies
                .get(element.body)
                .and_then(|body| problem.materials.get(body.material)?.density)
                .unwrap_or(0.0);
            // The motion is linear, its square quadratic: as in `energy`.
            let speeds = [0, 1, 2, 3].map(|k| motion.of_place(mesh.nodes[element.nodes[k]]));
            let sum = speeds.iter().fold([0.0; 3], |sum, u| v3::add(sum, *u));
            let alike: f64 = speeds.iter().map(|u| v3::dot(*u, *u)).sum();
            density * volume_of(mesh, e) / 20.0 * (alike + v3::dot(sum, sum))
        })
        .sum();
    let held: f64 = drivers
        .iter()
        .filter(|driver| !driver.frame.is_empty())
        .map(|driver| {
            let u = motion.of_place(driver.center);
            driver.mass / TONNE * v3::dot(u, u)
        })
        .sum();
    walls + held
}

/// The nodes a box stands on by its feet, one list for each.
fn feet(mesh: &Mesh, stand: &Stand) -> Vec<Vec<usize>> {
    let (bottom, _) = bottom(mesh, stand);
    let sides = [stand.right(), stand.front];
    let spans = sides.map(|axis| {
        bottom
            .iter()
            .map(|node| v3::dot(mesh.nodes[*node], axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                (low.min(at), high.max(at))
            })
    });
    let place = |(low, high): (f64, f64), end: bool| {
        let inset = (FOOT_INSET * (high - low)).min(4.0 * FOOT);
        if end { high - inset } else { low + inset }
    };
    [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .map(|(right, front)| {
            let middle = [place(spans[0], right), place(spans[1], front)];
            let away = |node: usize| {
                let p = mesh.nodes[node];
                let d = [0, 1].map(|k| v3::dot(p, sides[k]) - middle[k]);
                d[0].hypot(d[1])
            };
            let mut near: Vec<(f64, usize)> =
                bottom.iter().map(|node| (away(*node), *node)).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            // A coarse mesh has few nodes under a foot: the three nearest
            // hold it then.
            near.iter()
                .enumerate()
                .filter(|(at, (distance, _))| *at < 3 || *distance <= FOOT)
                .map(|(_, (_, node))| *node)
                .collect()
        })
        .collect()
}

/// The nodes of the box's bottom, and its height along the way up.
fn bottom(mesh: &Mesh, stand: &Stand) -> (Vec<usize>, f64) {
    let mut nodes: Vec<usize> = mesh
        .faces
        .iter()
        .flat_map(|face| mesh.face_nodes(face))
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    let height = |node: &usize| v3::dot(mesh.nodes[*node], stand.up);
    let lowest = nodes.iter().map(height).fold(f64::INFINITY, f64::min);
    nodes.retain(|node| height(node) <= lowest + BOTTOM);
    (nodes, lowest)
}

/// Holds nodes: each a vertex of its own to the solver.
fn hold(problem: &mut StaticProblem, name: String, nodes: &[usize]) {
    let mesh = &mut problem.mesh;
    let first = mesh
        .vertices
        .iter()
        .map(|v| v.vertex + 1)
        .max()
        .unwrap_or(0);
    let tags: Vec<u32> = (0..nodes.len() as u32).map(|k| first + k).collect();
    mesh.vertices
        .extend(nodes.iter().zip(&tags).map(|(node, tag)| TaggedVertex {
            node: *node,
            vertex: *tag,
        }));
    problem.supports.push(Support {
        name,
        selection: Selection {
            vertices: tags,
            ..Selection::default()
        },
        kind: SupportKind::Fixed,
    });
}

/// Hangs a driver's mass on the faces its frame is held at.
fn hang(problem: &mut StaticProblem, driver: &DriverMass) {
    let mesh = &mut problem.mesh;
    let mut held: Vec<usize> = driver
        .frame
        .iter()
        .filter_map(|p| {
            let away = |face: &BoundaryFace| {
                let nodes = mesh.face_nodes(face);
                let corners = [0, 1, 2].map(|k| mesh.nodes[nodes[k]]);
                v3::distance(*p, closest_on_triangle(*p, &corners))
            };
            (0..mesh.faces.len())
                .map(|at| (away(&mesh.faces[at]), at))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, at)| at)
        })
        .collect();
    held.sort_unstable();
    held.dedup();
    if held.is_empty() || driver.mass <= 0.0 {
        return;
    }
    let tag = mesh.faces.iter().map(|f| f.face + 1).max().unwrap_or(0);
    for at in held {
        let own = mesh.faces[at];
        mesh.faces.push(BoundaryFace { face: tag, ..own });
    }
    problem.loads.push(Load {
        name: driver.name.clone(),
        kind: LoadKind::PointMass {
            faces: vec![tag],
            point: driver.center,
            mass: driver.mass / TONNE,
            inertia: [[0.0; 3]; 3],
        },
    });
}

/// The walls' surface: each face of an element in four triangles, so that
/// its middles count too; the nodes by their places in the mesh.
fn surface_of(mesh: &Mesh) -> (Vec<usize>, Vec<[u32; 3]>) {
    let mut place = vec![u32::MAX; mesh.nodes.len()];
    let mut nodes = Vec::new();
    let mut triangles = Vec::new();
    for face in &mesh.faces {
        let own = mesh.face_nodes(face).map(|node| {
            if place[node] == u32::MAX {
                place[node] = nodes.len() as u32;
                nodes.push(node);
            }
            place[node]
        });
        for [a, b, c] in [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]] {
            triangles.push([own[a], own[b], own[c]]);
        }
    }
    (nodes, triangles)
}

/// A mode's modal mass (kg, its shape as the solver scales it) and loss
/// factor by the energy it bends each body with.
fn worth(
    problem: &StaticProblem,
    case: &StaticResult,
    losses: &[f64],
    eigenvalue: f64,
) -> (f64, f64) {
    let mesh = &problem.mesh;
    let (mut whole, mut lost) = (0.0, 0.0);
    for (e, element) in mesh.elements.iter().enumerate() {
        let own = energy(volume_of(mesh, e), &case.stress[e], &case.strain[e]);
        whole += own;
        lost += losses.get(element.body).copied().unwrap_or(0.0) * own;
    }
    let loss = if whole > 0.0 { lost / whole } else { 0.0 };
    (whole / eigenvalue * TONNE, loss)
}

/// Solves the walls' modes.
pub fn solve_walls(input: WallInput, control: &Control) -> Result<SolvedWalls, String> {
    let WallInput {
        study,
        bodies,
        losses,
        drivers,
        standing,
        stand,
        highest,
    } = input;
    let settings = solver_settings(&study);
    let mut problem = build_problem(&study, bodies)?;
    problem.supports.clear();
    problem.loads.clear();
    problem.load_cases.clear();
    // The surface before the drivers' own faces are added to it.
    let (nodes, triangles) = surface_of(&problem.mesh);
    match standing {
        Standing::Feet => {
            for (k, own) in feet(&problem.mesh, &stand).into_iter().enumerate() {
                hold(&mut problem, format!("Foot {}", k + 1), &own);
            }
        }
        Standing::Floor => {
            let (own, _) = bottom(&problem.mesh, &stand);
            hold(&mut problem, "Floor".to_owned(), &own);
        }
        Standing::Free => {}
    }
    for driver in &drivers {
        hang(&mut problem, driver);
    }
    let wanted = ModalSettings {
        modes: ModeRequest::Range {
            min: 0.0,
            max: BEYOND * highest,
        },
        prestress: None,
    };
    let solved = solve_modal(&problem, &wanted, &settings, control).map_err(|e| e.to_string())?;
    let mut rigid = Vec::new();
    let mut modes = Vec::new();
    for (info, case) in solved.summary.modes.iter().zip(&solved.shapes.cases) {
        let (mass, loss) = if info.rigid {
            let motion = Rigid::of(&problem.mesh.nodes, &case.displacement);
            (rigid_mass(&problem, &drivers, &motion) * TONNE, 0.0)
        } else {
            worth(&problem, case, &losses, info.eigenvalue)
        };
        // A rigid motion of a box that nothing holds: as if on the softest
        // of springs, so that its frequency is above zero.
        let frequency = if info.rigid { 0.1 } else { info.frequency() };
        if !(mass > 0.0 && frequency > 0.0) {
            continue;
        }
        rigid.push(info.rigid);
        modes.push(WallMode {
            frequency,
            mass,
            loss,
            shape: nodes.iter().map(|node| case.displacement[*node]).collect(),
        });
    }
    Ok(SolvedWalls {
        walls: Walls {
            nodes: nodes
                .iter()
                .map(|n| meters(problem.mesh.nodes[*n]))
                .collect(),
            triangles,
            modes,
        },
        rigid,
        elements: problem.mesh.elements.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_fea::{BodySetup, Material, Tet10};

    /// Six tetrahedra that fill a block of `x`, `y`, `z` millimeters.
    fn block([x, y, z]: [f64; 3]) -> Mesh {
        let mut nodes: Vec<Vec3> = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { 0.0 } else { x },
                    if i & 2 == 0 { 0.0 } else { y },
                    if i & 4 == 0 { 0.0 } else { z },
                ]
            })
            .collect();
        let corners = [
            [0, 1, 3, 7],
            [0, 3, 2, 7],
            [0, 2, 6, 7],
            [0, 6, 4, 7],
            [0, 4, 5, 7],
            [0, 5, 1, 7],
        ];
        let elements = corners
            .into_iter()
            .map(|c: [usize; 4]| {
                let mut own = [0; 10];
                own[..4].copy_from_slice(&c);
                for (k, (a, b)) in [(0, 1), (1, 2), (0, 2), (0, 3), (1, 3), (2, 3)]
                    .into_iter()
                    .enumerate()
                {
                    own[4 + k] = nodes.len();
                    nodes.push(v3::scale(v3::add(nodes[c[a]], nodes[c[b]]), 0.5));
                }
                Tet10 {
                    nodes: own,
                    body: 0,
                }
            })
            .collect();
        Mesh {
            nodes,
            elements,
            ..Mesh::default()
        }
    }

    fn problem(size: [f64; 3], density: f64) -> StaticProblem {
        StaticProblem {
            mesh: block(size),
            bodies: vec![BodySetup {
                name: "Block".to_owned(),
                material: 0,
            }],
            materials: vec![Material {
                name: "Any".to_owned(),
                youngs_modulus: Some(1.0),
                poisson_ratio: Some(0.3),
                density: Some(density),
                yield_strength: None,
            }],
            ..StaticProblem::default()
        }
    }

    /// A block that turns about its middle has the mass
    /// `m (x² + y²) / 12 · θ²`, a driver on it adds its own at its place, and
    /// a shift has the whole mass: the motion is found from the nodes alone.
    #[test]
    fn a_box_that_moves_as_one_piece_has_its_whole_mass() {
        let [x, y, z] = [200.0, 300.0, 50.0];
        let problem = problem([x, y, z], 7e-10);
        let mass = 7e-10 * x * y * z;
        let middle = [x / 2.0, y / 2.0, z / 2.0];
        let turn = [0.0, 0.0, 2e-3];
        let shift = [0.0, 0.0, 0.7];
        let nodes = &problem.mesh.nodes;
        let shape: Vec<Vec3> = nodes
            .iter()
            .map(|p| v3::add(shift, v3::cross(turn, v3::sub(*p, middle))))
            .collect();
        let motion = Rigid::of(nodes, &shape);
        for (p, u) in nodes.iter().zip(&shape) {
            assert!(v3::distance(motion.of_place(*p), *u) < 1e-9);
        }
        let own = mass * (0.7f64.powi(2) + turn[2].powi(2) * (x * x + y * y) / 12.0);
        let bare = rigid_mass(&problem, &[], &motion);
        assert!((bare / own - 1.0).abs() < 1e-9, "{bare} {own}");
        let driver = DriverMass {
            name: "Woofer".to_owned(),
            center: v3::add(middle, [100.0, 0.0, 0.0]),
            mass: 2.0,
            frame: vec![middle],
        };
        let with = rigid_mass(&problem, &[driver], &motion);
        let added = 2e-3 * (0.7f64.powi(2) + (turn[2] * 100.0).powi(2));
        assert!((with - bare - added).abs() < 1e-9 * with);
    }

    /// The energy of an even stretch is stress times strain times volume,
    /// shears counted twice; one that grows from 0 along the block is a
    /// third of its largest.
    #[test]
    fn the_energy_of_a_tetrahedron_is_exact_for_linear_strains() {
        let mesh = block([10.0, 10.0, 10.0]);
        let whole = |value: &dyn Fn(Vec3) -> f64| -> f64 {
            (0..mesh.elements.len())
                .map(|e| {
                    let at = mesh.elements[e].nodes.map(|node| value(mesh.nodes[node]));
                    let stress = at.map(|v| SymTensor([3.0 * v, 0.0, 0.0, 2.0 * v, 0.0, 0.0]));
                    let strain = at.map(|v| SymTensor([v, 0.0, 0.0, 0.5 * v, 0.0, 0.0]));
                    energy(volume_of(&mesh, e), &stress, &strain)
                })
                .sum()
        };
        assert!((whole(&|_| 1.0) - 5.0 * 1000.0).abs() < 1e-9);
        assert!((whole(&|p| p[0] / 10.0) - 5.0 * 1000.0 / 3.0).abs() < 1e-9);
    }
}
