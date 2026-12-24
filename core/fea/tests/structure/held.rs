// SPDX-License-Identifier: MIT
//! Mixed models' supports, loads and contacts of mitcad#4809: a node held
//! in combinations of its degrees of freedom (a beam's end held along
//! turned axes, a member resting on a frictionless plane), forces and
//! moments given per node, and solid bodies bonded by a contact beside a
//! beam. Each against the same model held, loaded or joined the plain
//! way, or against beam theory.

use mitcad_fea::{
    BodySetup, BoundaryFace, Contact, ContactKind, Control, Coupling, CouplingTarget, Load,
    LoadKind, Mesh, Selection, SolverSettings, StructuralLoad, StructuralProblem,
    StructuralSupport, Support, SupportKind, Target, Tet10, solve_structure,
};

use crate::common::{E, add_member, held, node_at, rectangle, relative, solve, steel};
use crate::support::block;

/// A simply supported beam along X, 1000 long, ten elements: its left end
/// held by `left`, its right end by `right` (given the end nodes), 1000 N
/// down at its middle by `load` (given the middle node).
fn simple_beam(
    left: impl Fn(usize) -> StructuralSupport,
    right: impl Fn(usize) -> StructuralSupport,
    load: impl Fn(usize) -> StructuralLoad,
) -> (f64, Vec<mitcad_fea::Reaction>) {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(20.0, 40.0)],
        ..StructuralProblem::default()
    };
    let start = node_at(&mut problem, [0.0, 0.0, 0.0]);
    let nodes = add_member(
        &mut problem,
        "Beam",
        start,
        [1000.0, 0.0, 0.0],
        10,
        0,
        [0.0, 1.0, 0.0],
    );
    let (end, middle) = (nodes[10], nodes[5]);
    problem.supports = vec![left(start), right(end)];
    problem.loads = vec![load(middle)];
    let solution = solve(&problem);
    let case = &solution.cases[0];
    (case.nodes[middle][2], case.reactions.clone())
}

fn pinned_left(node: usize) -> StructuralSupport {
    // Its displacements and its turn about its own axis held.
    held("Left", vec![node], [true, true, true, true, false, false])
}

fn middle_force(node: usize) -> StructuralLoad {
    StructuralLoad::Nodes {
        name: "Middle".to_owned(),
        nodes: vec![node],
        force: [0.0, 0.0, -1000.0],
        moment: [0.0; 3],
    }
}

/// A roller end held along Y and Z as rows along axes turned 30° about
/// X deflects and reacts exactly as one held along Y and Z themselves,
/// and as beam theory (F L³ / 48 EI + F L / 4 κ G A); a force given per
/// node loads as the same force on the node.
#[test]
fn rows_along_turned_axes_hold_as_the_axes_do() {
    let (plain, plain_reactions) = simple_beam(
        pinned_left,
        |node| {
            held(
                "Right",
                vec![node],
                [false, true, true, false, false, false],
            )
        },
        middle_force,
    );
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let (rows, rows_reactions) = simple_beam(
        pinned_left,
        |node| StructuralSupport::Held {
            name: "Right".to_owned(),
            rows: vec![
                (node, [0.0, c, s, 0.0, 0.0, 0.0]),
                (node, [0.0, -s, c, 0.0, 0.0, 0.0]),
            ],
        },
        |node| StructuralLoad::NodeForces {
            name: "Middle".to_owned(),
            forces: vec![(node, [0.0, 0.0, -1000.0, 0.0, 0.0, 0.0])],
        },
    );
    assert!(relative(rows, plain) < 1e-9, "rows {rows}, plain {plain}");
    for (a, b) in rows_reactions.iter().zip(&plain_reactions) {
        assert_eq!(a.support, b.support);
        for k in 0..3 {
            assert!(
                (a.force[k] - b.force[k]).abs() < 1e-6,
                "{a:?} against {b:?}"
            );
        }
    }
    assert!((rows_reactions[1].force[2] - 500.0).abs() < 1e-6);
    // Beam theory; the rectangle's shear coefficient is nearly the same
    // about both axes, its shear term a two-hundredth of the deflection.
    let section = rectangle(20.0, 40.0);
    let inertia = 20.0 * 40f64.powi(3) / 12.0;
    let g = E / 2.6;
    let expected =
        1000.0 * 1e9 / (48.0 * E * inertia) + 1000.0 * 1000.0 / (4.0 * g * section.shear_areas[0]);
    assert!(
        relative(-rows, expected) < 0.01,
        "deflection {}, beam theory {expected}",
        -rows
    );
}

/// A member resting on a frictionless plane under it: the rows hold the
/// foot of each end (a line across the member, 10 below its line) along
/// the plane's normal, so the member neither sinks nor tilts across the
/// plane, as a member whose end nodes are held along Z and turned about X
/// would be; the reactions add up to the load.
#[test]
fn a_member_on_a_frictionless_plane() {
    // The rows of a foot's points (0, ±5, -10) from the node: the normal Z
    // and the offset crossed with it, r × n = (y, 0, 0).
    let foot = |node: usize| -> Vec<(usize, [f64; 6])> {
        [-5.0, 5.0]
            .iter()
            .map(|&y| (node, [0.0, 0.0, 1.0, y, 0.0, 0.0]))
            .collect()
    };
    // Held along Y at both ends and along X at the left one as well.
    let along = |node: usize, axis: usize| {
        let mut row = [0.0; 6];
        row[axis] = 1.0;
        (node, row)
    };
    let (rows, reactions) = simple_beam(
        |node| StructuralSupport::Held {
            name: "Left".to_owned(),
            rows: [foot(node), vec![along(node, 0), along(node, 1)]].concat(),
        },
        |node| StructuralSupport::Held {
            name: "Right".to_owned(),
            rows: [foot(node), vec![along(node, 1)]].concat(),
        },
        middle_force,
    );
    let (plain, _) = simple_beam(
        |node| held("Left", vec![node], [true, true, true, true, false, false]),
        |node| held("Right", vec![node], [false, true, true, true, false, false]),
        middle_force,
    );
    // The feet turn about their own points under the member, the plain
    // supports about the line: the middle's deflection is the same.
    assert!(relative(rows, plain) < 1e-6, "rows {rows}, plain {plain}");
    let total: f64 = reactions.iter().map(|r| r.force[2]).sum();
    assert!((total - 1000.0).abs() < 1e-6, "{reactions:?}");
}

/// Supports that hold one node in different ways are refused in words.
#[test]
fn a_node_held_two_ways_is_refused() {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(20.0, 40.0)],
        ..StructuralProblem::default()
    };
    let start = node_at(&mut problem, [0.0, 0.0, 0.0]);
    let nodes = add_member(
        &mut problem,
        "Beam",
        start,
        [1000.0, 0.0, 0.0],
        2,
        0,
        [0.0, 1.0, 0.0],
    );
    problem.supports = vec![
        StructuralSupport::Held {
            name: "Plane".to_owned(),
            rows: vec![(start, [0.0, 0.0, 1.0, 0.0, 0.0, 0.0])],
        },
        held("Wall", vec![start], [true; 6]),
    ];
    problem.loads = vec![middle_force(nodes[1])];
    let error = solve_structure(&problem, &SolverSettings::default(), &Control::none())
        .expect_err("refused");
    assert!(
        error
            .to_string()
            .contains("supports Plane and Wall hold one node in different ways"),
        "{error}"
    );
}

/// The meshes as the bodies of one mesh, body `b`'s face tags offset by
/// `6 · b`, the second moved by `shift`.
fn two_bodies(first: Mesh, mut second: Mesh, shift: [f64; 3]) -> Mesh {
    for p in &mut second.nodes {
        for k in 0..3 {
            p[k] += shift[k];
        }
    }
    let mut mesh = Mesh::default();
    for (body, part) in [first, second].into_iter().enumerate() {
        let offset = mesh.nodes.len();
        let first = mesh.elements.len();
        mesh.nodes.extend(part.nodes);
        mesh.elements
            .extend(part.elements.into_iter().map(|element| Tet10 {
                nodes: element.nodes.map(|node| node + offset),
                body,
            }));
        mesh.faces
            .extend(part.faces.into_iter().map(|face| BoundaryFace {
                element: face.element + first,
                local: face.local,
                face: face.face + 6 * body as u32,
            }));
    }
    mesh
}

/// A 10 × 10 solid bar 100 long (one body, or two halves bonded at
/// x = 50), held at x = 0, carrying a beam from x = 100 to 150 on its end
/// face (a distributing coupling), 100 N down at the beam's tip: the tip's
/// deflection.
fn bonded_bar(halves: bool, bonded: bool) -> Result<f64, mitcad_fea::FeaError> {
    let (mesh, bodies, end_tag, mut contacts) = if halves {
        let mesh = two_bodies(
            block([50.0, 10.0, 10.0], [10, 3, 3]),
            block([50.0, 10.0, 10.0], [10, 3, 3]),
            [50.0, 0.0, 0.0],
        );
        let contact = Contact {
            name: "Middle".to_owned(),
            kind: ContactKind::Bonded,
            sides: [vec![1], vec![6]],
            tolerance: 0.01,
            conductance: None,
        };
        (mesh, 2, 7, vec![contact])
    } else {
        (block([100.0, 10.0, 10.0], [20, 3, 3]), 1, 1, Vec::new())
    };
    if !bonded {
        contacts.clear();
    }
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh,
        bodies: (0..bodies)
            .map(|b| BodySetup {
                name: format!("Half {b}"),
                material: 0,
            })
            .collect(),
        sections: vec![rectangle(10.0, 10.0)],
        contacts,
        ..StructuralProblem::default()
    };
    let joint = node_at(&mut problem, [100.0, 5.0, 5.0]);
    let nodes = add_member(
        &mut problem,
        "Arm",
        joint,
        [150.0, 5.0, 5.0],
        5,
        0,
        [0.0, 1.0, 0.0],
    );
    let tip = *nodes.last().expect("a tip");
    problem.couplings = vec![Coupling {
        name: "Joint".to_owned(),
        node: joint,
        target: CouplingTarget::SolidFaces(vec![end_tag]),
        distributing: true,
    }];
    problem.supports = vec![StructuralSupport::Solid(Support {
        name: "Wall".to_owned(),
        selection: Selection::faces(&[0]),
        kind: SupportKind::Fixed,
    })];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Tip".to_owned(),
        nodes: vec![tip],
        force: [0.0, 0.0, -100.0],
        moment: [0.0; 3],
    }];
    let solution = solve_structure(&problem, &SolverSettings::default(), &Control::none())?;
    Ok(-solution.cases[0].nodes[tip][2])
}

/// Two halves of a bar bonded where they meet (their meshes matching
/// there) carry a beam as the whole bar does; without the contact the
/// outer half would move freely, which is refused in words.
#[test]
fn bonded_halves_carry_a_beam_as_one_bar() {
    let whole = bonded_bar(false, true).expect("the whole bar solves");
    let halves = bonded_bar(true, true).expect("the bonded halves solve");
    assert!(
        relative(halves, whole) < 1e-6,
        "halves {halves}, whole {whole}"
    );
    let loose = bonded_bar(true, false).expect_err("a loose half is refused");
    assert!(
        loose.to_string().contains("is held by no support"),
        "{loose}"
    );
}

/// A block turned askew with 100 N on its far end, beside a beam that is
/// held, so that the model is a mixed one: what the solve says.
fn beside_a_beam(size: [f64; 3], n: [usize; 3], support: Support) -> Result<f64, String> {
    let mut mesh = block(size, n);
    // Turned about Z, then about X: no edge along an axis.
    let ((sa, ca), (sb, cb)) = (0.4f64.sin_cos(), 0.7f64.sin_cos());
    for p in &mut mesh.nodes {
        let [x, y, z] = [ca * p[0] - sa * p[1], sa * p[0] + ca * p[1], p[2]];
        *p = [x, cb * y - sb * z, sb * y + cb * z];
    }
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh,
        bodies: vec![BodySetup {
            name: "Plate".to_owned(),
            material: 0,
        }],
        sections: vec![rectangle(10.0, 10.0)],
        ..StructuralProblem::default()
    };
    let wall = node_at(&mut problem, [0.0, 500.0, 0.0]);
    add_member(
        &mut problem,
        "Arm",
        wall,
        [100.0, 500.0, 0.0],
        2,
        0,
        [0.0, 1.0, 0.0],
    );
    problem.supports = vec![
        held("Wall", vec![wall], [true; 6]),
        StructuralSupport::Solid(support),
    ];
    problem.loads = vec![StructuralLoad::Solid(Load {
        name: "End".to_owned(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [100.0, 0.0, 50.0],
        },
    })];
    let solution = solve_structure(&problem, &SolverSettings::default(), &Control::none())
        .map_err(|e| e.to_string())?;
    Ok(solution.cases[0].max_displacement().2)
}

/// A solid that can still move is refused whatever rounding leaves of the
/// last pivot: a plate on one held edge turns about it, a bar on a
/// frictionless face slides along it. Statics decides, not the solver: a
/// line of held points leaves the turn about it, a plane's normals leave two
/// slides and a turn. Held on a whole face the same plate is solved.
#[test]
fn a_solid_that_can_move_beside_a_beam_is_refused() {
    let plate = ([60.0, 60.0, 3.0], [8, 8, 1]);
    let hinge = Support {
        name: "Edge".to_owned(),
        // The edge at x = 0, z = 0, along Y.
        selection: Selection {
            edges: vec![14],
            ..Selection::default()
        },
        kind: SupportKind::Fixed,
    };
    let said = beside_a_beam(plate.0, plate.1, hinge).expect_err("a hinged plate");
    assert!(
        said.starts_with("body Plate is not held enough: it can rotate about"),
        "{said}"
    );
    let base = Support {
        name: "Base".to_owned(),
        selection: Selection::faces(&[4]),
        kind: SupportKind::Frictionless,
    };
    let said = beside_a_beam([100.0, 10.0, 10.0], [12, 2, 2], base).expect_err("a sliding bar");
    assert!(
        said.starts_with("body Plate is not held enough: it can "),
        "{said}"
    );
    // The three motions, each along a direction askew.
    assert_eq!(said.matches("along").count(), 3, "{said}");
    let whole = Support {
        name: "Side".to_owned(),
        selection: Selection::faces(&[0]),
        kind: SupportKind::Fixed,
    };
    let moved = beside_a_beam(plate.0, plate.1, whole).expect("held on a face");
    assert!(moved > 0.0 && moved < 60.0, "{moved}");
}

/// A bar hung by its end's middle on a member with a pinned end: held as one
/// rigid whole, but free to swing about the pin. Refused by the solve, by
/// its pivot or by how far the bar moves.
#[test]
fn a_bar_that_swings_on_a_pinned_member_is_refused() {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh: block([100.0, 10.0, 10.0], [12, 2, 2]),
        bodies: vec![BodySetup {
            name: "Bar".to_owned(),
            material: 0,
        }],
        sections: vec![rectangle(10.0, 10.0)],
        ..StructuralProblem::default()
    };
    let wall = node_at(&mut problem, [-100.0, 5.0, 5.0]);
    add_member(
        &mut problem,
        "Hanger",
        wall,
        [0.0, 5.0, 5.0],
        2,
        0,
        [0.0, 1.0, 0.0],
    );
    let joint = node_at(&mut problem, [0.0, 5.0, 5.0]);
    problem.beams[1].pinned = [false, true];
    problem.couplings = vec![Coupling {
        name: "Joint".to_owned(),
        node: joint,
        target: CouplingTarget::SolidFaces(vec![0]),
        distributing: true,
    }];
    problem.supports = vec![held("Wall", vec![wall], [true; 6])];
    problem.loads = vec![StructuralLoad::Solid(Load {
        name: "End".to_owned(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    })];
    let said = solve_structure(&problem, &SolverSettings::default(), &Control::none())
        .expect_err("a swinging bar")
        .to_string();
    assert!(
        said.contains("is not held enough") || said.contains("more than ten times"),
        "{said}"
    );
}
