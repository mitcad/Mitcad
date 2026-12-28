// SPDX-License-Identifier: MIT
//! A bolted joint's preload against the analytic bolt and joint stiffness
//! (mitcad#1335 section 16, phase 4): a bolt and a clamped member side by
//! side between a stiff plate and a fixed base, Poisson's ratio 0, so that
//! each is a bar in uniform tension or compression (stiffness `E A / L`).
//! The bolt is preloaded, then locked while a load pulls the plate off:
//! the bolt's force rises by the load's share `k_b / (k_b + k_j)` while the
//! joint stays shut, and carries the whole load once it opens. The same
//! with a bolt connector between two faces and no modelled bolt, also
//! warmed, and one between two holes' walls.
//!
//! The results are exact on every mesh (uniform stress is in the
//! elements' space, the contact's and the tie's meshes match); the
//! refined mesh shows it.

use std::f64::consts::FRAC_PI_2;

use mitcad_fea::bolts::{Bolt, BoltKind, Preload};
use mitcad_fea::contact_analysis::{ContactSolution, PRELOAD_CASE};
use mitcad_fea::{
    Axis, ContactKind, ContactSettings, Control, Load, LoadCase, LoadKind, Mesh, StaticProblem,
    SupportKind, Target, ThermalStrain, solve_contact_static,
};

use crate::blocks::{block, join};
use crate::setup::{STEEL_E, contact, direct, displacement, material, problem, relative, support};

/// The bolt's and the member's stiffness (half model): `E A / L` with
/// A = 2 × 4 and 4 × 4, L = 20.
const BOLT_STIFFNESS: f64 = STEEL_E * 8.0 / 20.0;
const JOINT_STIFFNESS: f64 = STEEL_E * 16.0 / 20.0;
const PRELOAD: f64 = 10_000.0;
const PULL: f64 = 6_000.0;
const OPENING: f64 = 20_000.0;
/// Steel's and aluminum's coefficients of thermal expansion per degree
/// (EN 1993-1-1, 3.2.6; EN 1999-1-1, 3.2.5).
const STEEL_GROWTH: f64 = 12e-6;
const ALUMINUM_GROWTH: f64 = 23e-6;

/// The half model (symmetry plane x = 0): the bolt x ∈ [0, 2], the member
/// x ∈ [6, 10], both y ∈ [0, 4], z ∈ [0, 20], fixed at z = 0; the plate
/// z ∈ [20, 25] over both, bonded to the bolt and touching the member
/// (frictionless). `fine` doubles every count of cells.
fn joint(fine: bool) -> StaticProblem {
    let k = if fine { 2 } else { 1 };
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [2.0, 4.0, 20.0], [k, 2 * k, 4 * k]),
        block([6.0, 0.0, 0.0], [4.0, 4.0, 20.0], [2 * k, 2 * k, 4 * k]),
        block([0.0, 0.0, 20.0], [10.0, 4.0, 5.0], [5 * k, 2 * k, k]),
    ]);
    // Bolt 0..5, member 6..11, plate 12..17.
    let mut setup = problem(
        mesh,
        &[("Bolt", 0), ("Member", 0), ("Plate", 1)],
        vec![
            material("Steel", STEEL_E, 0.0),
            material("Stiff", STEEL_E * 1e5, 0.0),
        ],
    );
    setup.supports = vec![
        support("Bolt end", &[4], SupportKind::Fixed),
        support("Member end", &[10], SupportKind::Fixed),
        support("Symmetry", &[0, 12], SupportKind::Frictionless),
    ];
    setup.contacts = vec![
        contact("Head", ContactKind::Bonded, &[5], &[16], 0.01),
        contact("Joint", ContactKind::Frictionless, &[11], &[16], 0.01),
    ];
    setup.loads = vec![Load {
        name: "Pull".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![17]),
            force: [0.0, 0.0, PULL],
        },
    }];
    setup.load_cases = vec![
        LoadCase {
            name: "Service".to_string(),
            loads: vec![(0, 1.0)],
        },
        LoadCase {
            name: "Opening".to_string(),
            loads: vec![(0, OPENING / PULL)],
        },
    ];
    setup
}

fn bolt(preload: Preload) -> Bolt {
    Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Body {
            body: 0,
            section: Axis {
                origin: [1.0, 2.0, 10.0],
                direction: [0.0, 0.0, 1.0],
            },
        },
        preload,
    }
}

fn solve(setup: &StaticProblem, bolts: &[Bolt]) -> ContactSolution {
    solve_contact_static(
        setup,
        bolts,
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("solves")
}

/// The bolt's force, the joint's contact force and the bolt's shortening
/// of a case.
fn case_values(solved: &ContactSolution, name: &str) -> (f64, f64, f64) {
    let case = solved
        .contact
        .cases
        .iter()
        .find(|c| c.load_case == name)
        .unwrap_or_else(|| panic!("a case {name}"));
    let joint = case
        .contacts
        .iter()
        .find(|c| c.contact == "Joint")
        .expect("the joint's contact");
    (
        case.bolts[0].force,
        joint.normal_force,
        case.bolts[0].shortening,
    )
}

fn check_joint(solved: &ContactSolution) {
    let names: Vec<&str> = solved
        .solution
        .cases
        .iter()
        .map(|c| c.load_case.as_str())
        .collect();
    assert_eq!(names, [PRELOAD_CASE, "Service", "Opening"]);
    // The preload: the bolt pulls with its force, the member pushes back
    // with the same; the shortening is the force over both springs.
    let (force, pressed, shortening) = case_values(solved, PRELOAD_CASE);
    assert!(relative(force, PRELOAD) < 1e-9, "preload {force}");
    assert!(relative(pressed, PRELOAD) < 1e-4, "joint {pressed}");
    let expected = PRELOAD * (1.0 / BOLT_STIFFNESS + 1.0 / JOINT_STIFFNESS);
    assert!(
        relative(shortening, expected) < 1e-4,
        "shortening {shortening}, analytic {expected}"
    );
    // Locked, pulled: the bolt takes the load's share k_b / (k_b + k_j).
    let (force, pressed, _) = case_values(solved, "Service");
    let share = BOLT_STIFFNESS / (BOLT_STIFFNESS + JOINT_STIFFNESS);
    let analytic = PRELOAD + share * PULL;
    assert!(
        relative(force, analytic) < 1e-4,
        "bolt force {force}, analytic {analytic}"
    );
    assert!(
        relative(pressed, analytic - PULL) < 1e-4,
        "clamping force {pressed}, analytic {}",
        analytic - PULL
    );
    // Past the separation load the joint opens and the bolt carries it all.
    let separation = PRELOAD / (1.0 - share);
    assert!(OPENING > separation);
    let (force, pressed, _) = case_values(solved, "Opening");
    assert!(relative(force, OPENING) < 1e-4, "open bolt force {force}");
    assert!(pressed.abs() < 1e-6 * OPENING, "open joint {pressed}");
    let opening = solved
        .contact
        .cases
        .iter()
        .find(|c| c.load_case == "Opening")
        .expect("the opening case");
    let joint = &opening.contacts[0];
    assert_eq!(joint.contact, "Joint");
    assert!(joint.touching_area < 1e-9, "open: {}", joint.touching_area);
}

#[test]
fn bolt_body_preload_against_bolt_and_joint_stiffness() {
    let setup = joint(false);
    let solved = solve(&setup, &[bolt(Preload::Force(PRELOAD))]);
    check_joint(&solved);
    // The reactions: the bolt's end holds it down with its force.
    let service = &solved.solution.cases[1];
    let bolt_end = &service.reactions[0];
    let share = BOLT_STIFFNESS / (BOLT_STIFFNESS + JOINT_STIFFNESS);
    assert!(
        relative(-bolt_end.force[2], PRELOAD + share * PULL) < 1e-4,
        "{:?}",
        bolt_end.force
    );
    // The section doubled the nodes it crosses.
    assert!(solved.mesh.nodes.len() > setup.mesh.nodes.len());
    assert_eq!(
        solved.copies.len(),
        solved.mesh.nodes.len() - setup.mesh.nodes.len()
    );
}

#[test]
fn bolt_body_preload_exact_on_a_refined_mesh() {
    // The convergence check: the values are exact on every mesh, the
    // refined one as the coarse one.
    let solved = solve(&joint(true), &[bolt(Preload::Force(PRELOAD))]);
    check_joint(&solved);
}

#[test]
fn bolt_body_shortening_gives_the_springs_force() {
    let shortening = 0.1;
    let solved = solve(&joint(false), &[bolt(Preload::Shortening(shortening))]);
    let (force, pressed, kept) = case_values(&solved, PRELOAD_CASE);
    let analytic =
        shortening * BOLT_STIFFNESS * JOINT_STIFFNESS / (BOLT_STIFFNESS + JOINT_STIFFNESS);
    assert!(
        relative(force, analytic) < 1e-4,
        "{force} against {analytic}"
    );
    assert!(relative(pressed, analytic) < 1e-4, "{pressed}");
    assert!(relative(kept, shortening) < 1e-12);
}

/// Two blocks stacked, 4 × 4 × 10 each (a quarter model: symmetry planes
/// x = 0 and y = 0), touching without friction, the lower fixed at z = 0;
/// a bolt connector from the upper block's top to the lower block's
/// bottom, 20 long, of area 8: the same springs as the bolt body's joint.
fn stacked() -> StaticProblem {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [4.0, 4.0, 10.0], [2, 2, 2]),
        block([0.0, 0.0, 10.0], [4.0, 4.0, 10.0], [2, 2, 2]),
    ]);
    let mut setup = problem(
        mesh,
        &[("Lower", 0), ("Upper", 0)],
        vec![material("Steel", STEEL_E, 0.0)],
    );
    setup.supports = vec![
        support("Base", &[4], SupportKind::Fixed),
        support("Symmetry X", &[0, 6], SupportKind::Frictionless),
        support("Symmetry Y", &[2, 8], SupportKind::Frictionless),
    ];
    setup.contacts = vec![contact(
        "Joint",
        ContactKind::Frictionless,
        &[10],
        &[5],
        0.01,
    )];
    setup.loads = vec![Load {
        name: "Pull".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![11]),
            force: [0.0, 0.0, PULL],
        },
    }];
    setup.load_cases = vec![
        LoadCase {
            name: "Service".to_string(),
            loads: vec![(0, 1.0)],
        },
        LoadCase {
            name: "Opening".to_string(),
            loads: vec![(0, OPENING / PULL)],
        },
    ];
    setup
}

fn connector(preload: Preload) -> Bolt {
    Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Connector {
            ends: [vec![11], vec![4]],
            area: 8.0,
            youngs_modulus: STEEL_E,
            expansion: Some(STEEL_GROWTH),
        },
        preload,
    }
}

#[test]
fn bolt_connector_preload_against_bolt_and_joint_stiffness() {
    // The joint: two blocks in series, E · 16 / 10 each.
    let solved = solve(&stacked(), &[connector(Preload::Force(PRELOAD))]);
    check_joint(&solved);
    // It reaches from the top to the bottom, 20 mm.
    let length = solved.contact.cases[0].bolts[0].length;
    assert!((length.expect("a connector's") - 20.0).abs() < 1e-9);
    // The mesh is not cut for a connector.
    assert!(solved.copies.is_empty());
}

#[test]
fn bolt_connector_shortening_gives_the_springs_force() {
    let shortening = 0.1;
    let solved = solve(&stacked(), &[connector(Preload::Shortening(shortening))]);
    let (force, pressed, _) = case_values(&solved, PRELOAD_CASE);
    let analytic =
        shortening * BOLT_STIFFNESS * JOINT_STIFFNESS / (BOLT_STIFFNESS + JOINT_STIFFNESS);
    assert!(
        relative(force, analytic) < 1e-4,
        "{force} against {analytic}"
    );
    assert!(relative(pressed, analytic) < 1e-4, "{pressed}");
}

/// The joint of two blocks and a steel connector preloaded, then warmed
/// evenly by 60 degrees with no load: the change of the bolt's force is
/// `(α_j − α_b) ΔT L / (1 / k_b + 1 / k_j)` (NASA TM-106943, eq. 10). None
/// where bolt and blocks are of one material; for blocks that grow as
/// aluminum does (their stiffness kept) 739 N more.
#[test]
fn a_warmed_bolt_connector_grows_with_its_joint() {
    let (rise, length) = (60.0, 20.0);
    let mut setup = stacked();
    // Free to grow across: held along Z only, beside the symmetry planes.
    setup.supports[0].kind = SupportKind::Frictionless;
    setup.load_cases = vec![LoadCase {
        name: "Warm".to_string(),
        loads: Vec::new(),
    }];
    for growth in [STEEL_GROWTH, ALUMINUM_GROWTH] {
        let warm = ThermalStrain::uniform(&setup.mesh, 20.0 + rise, 20.0, vec![growth; 2]);
        let solved = solve_contact_static(
            &setup,
            &[connector(Preload::Force(PRELOAD))],
            Some(&warm),
            &ContactSettings::default(),
            &direct(),
            &Control::none(),
        )
        .expect("solves");
        let change = (growth - STEEL_GROWTH) * rise * length
            / (1.0 / BOLT_STIFFNESS + 1.0 / JOINT_STIFFNESS);
        for (name, analytic) in [(PRELOAD_CASE, PRELOAD), ("Warm", PRELOAD + change)] {
            let (force, pressed, _) = case_values(&solved, name);
            assert!(
                relative(force, analytic) < 1e-4,
                "{name}, {growth}: bolt force {force}, analytic {analytic}"
            );
            assert!(
                relative(pressed, analytic) < 1e-4,
                "{name}, {growth}: clamping force {pressed}, analytic {analytic}"
            );
        }
    }
}

/// The same for a modeled bolt: 739 N more where the member grows as
/// aluminum does round a steel bolt that is warmed by 60 degrees, as much
/// less where it is cooled or the bolt grows more than the member, and no
/// change where they grow alike. The plate grows as the bolt it is bonded
/// to, so that nothing holds either across.
#[test]
fn a_warmed_bolt_body_grows_against_its_member() {
    let mut setup = joint(false);
    setup.supports = vec![
        support("Ends", &[4, 10], SupportKind::Frictionless),
        support("Symmetry", &[0, 12], SupportKind::Frictionless),
        support("Guides", &[2, 6, 8, 14], SupportKind::Frictionless),
    ];
    setup.load_cases = vec![LoadCase {
        name: "Warm".to_string(),
        loads: Vec::new(),
    }];
    for (of_bolt, of_member, rise) in [
        (STEEL_GROWTH, ALUMINUM_GROWTH, 60.0),
        (STEEL_GROWTH, ALUMINUM_GROWTH, -60.0),
        (ALUMINUM_GROWTH, STEEL_GROWTH, 60.0),
        (STEEL_GROWTH, STEEL_GROWTH, 60.0),
    ] {
        let growth = vec![of_bolt, of_member, of_bolt];
        let warm = ThermalStrain::uniform(&setup.mesh, 20.0 + rise, 20.0, growth);
        let solved = solve_contact_static(
            &setup,
            &[bolt(Preload::Force(PRELOAD))],
            Some(&warm),
            &ContactSettings::default(),
            &direct(),
            &Control::none(),
        )
        .expect("solves");
        let change =
            (of_member - of_bolt) * rise * 20.0 / (1.0 / BOLT_STIFFNESS + 1.0 / JOINT_STIFFNESS);
        for (name, analytic) in [(PRELOAD_CASE, PRELOAD), ("Warm", PRELOAD + change)] {
            let (force, pressed, _) = case_values(&solved, name);
            assert!(
                relative(force, analytic) < 1e-4,
                "{name}, {change} N: bolt force {force}, analytic {analytic}"
            );
            assert!(
                relative(pressed, analytic) < 1e-4,
                "{name}, {change} N: clamping force {pressed}, analytic {analytic}"
            );
        }
    }
}

/// A load case the user names as the bolts' own: without bolts it is a case
/// as any other, its thermal strain taken off the stress. Two blocks
/// between two walls, 60 degrees warmer: `−E α ΔT` = −151.2 MPa. With bolts
/// the name is refused.
#[test]
fn a_load_case_named_as_the_preload_keeps_its_thermal_strain() {
    let mut setup = stacked();
    setup.supports[0].kind = SupportKind::Frictionless;
    setup.supports[0].selection.faces = vec![4, 11];
    setup.load_cases = vec![LoadCase {
        name: PRELOAD_CASE.to_string(),
        loads: Vec::new(),
    }];
    let warm = ThermalStrain::uniform(&setup.mesh, 80.0, 20.0, vec![STEEL_GROWTH; 2]);
    let solve = |bolts: &[Bolt]| {
        solve_contact_static(
            &setup,
            bolts,
            Some(&warm),
            &ContactSettings::default(),
            &direct(),
            &Control::none(),
        )
    };
    let solved = solve(&[]).expect("solves");
    let analytic = -STEEL_E * STEEL_GROWTH * 60.0;
    for stress in solved.solution.cases[0].stress.iter().flatten() {
        assert!(
            relative(stress.0[2], analytic) < 1e-4,
            "{} MPa, analytic {analytic}",
            stress.0[2]
        );
    }
    let text = solve(&[connector(Preload::Force(PRELOAD))])
        .expect_err("refused")
        .to_string();
    assert!(text.contains("rename it"), "{text}");
}

/// A quarter of a round plate 10 thick from `z`, 40 across with a 9 mm hole
/// in its middle; its cells grow outward from the hole.
fn round_plate(z: f64) -> Mesh {
    let mut mesh = block([0.0, 0.0, z], [1.0, FRAC_PI_2, 10.0], [8, 4, 5]);
    for p in &mut mesh.nodes {
        let radius = HOLE * (20.0 / HOLE).powf(p[0]);
        let (sin, cos) = p[1].sin_cos();
        *p = [radius * cos, radius * sin, p[2]];
    }
    mesh
}

/// The hole's radius and the thread's stress area of an M8 bolt.
const HOLE: f64 = 4.5;
const M8_AREA: f64 = 36.6;

/// [`round_plate`] at z = 10 whose hole opens in its last 3 mm, `wider`
/// each side at the top; that cone is the face 12, once joined over
/// another plate.
fn sunk_plate(wider: f64) -> Mesh {
    let mut mesh = block([0.0, 0.0, 0.0], [1.0, FRAC_PI_2, 1.0], [8, 4, 5]);
    for p in &mut mesh.nodes {
        // The third of the five layers ends where the cone starts.
        let (z, open) = if p[2] < 0.6 {
            (p[2] / 0.6 * 7.0, 0.0)
        } else {
            let t = (p[2] - 0.6) / 0.4;
            (7.0 + 3.0 * t, wider * t)
        };
        let hole = HOLE + open;
        let radius = hole * (20.0 / hole).powf(p[0]);
        let (sin, cos) = p[1].sin_cos();
        *p = [radius * cos, radius * sin, 10.0 + z];
    }
    for index in 0..mesh.faces.len() {
        let nodes = mesh.face_nodes(&mesh.faces[index]);
        if mesh.faces[index].face == 0 && nodes.iter().all(|n| mesh.nodes[*n][2] > 17.0 - 1e-9) {
            mesh.faces[index].face = 6;
        }
    }
    mesh
}

/// The preload of an M8 connector between `ends` of a lower plate from
/// z = 0 to 10 and an upper one, both of the stiffness `plates`.
fn plates_bolted(
    upper: Mesh,
    plates: f64,
    ends: [Vec<u32>; 2],
    shortening: f64,
) -> Result<f64, String> {
    let mut setup = problem(
        join(vec![round_plate(0.0), upper]),
        &[("Lower", 0), ("Upper", 0)],
        vec![material("Plates", plates, 0.3)],
    );
    setup.supports = vec![
        support("Rim", &[1], displacement([None, None, Some(0.0)])),
        support("Symmetry", &[2, 3, 8, 9], SupportKind::Frictionless),
    ];
    setup.contacts = vec![contact(
        "Joint",
        ContactKind::Frictionless,
        &[5],
        &[10],
        0.01,
    )];
    setup.load_cases = vec![LoadCase {
        name: "Nothing".to_string(),
        loads: Vec::new(),
    }];
    let bolt = Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Connector {
            ends,
            area: M8_AREA / 4.0,
            youngs_modulus: STEEL_E,
            expansion: None,
        },
        preload: Preload::Shortening(shortening),
    };
    solve_contact_static(
        &setup,
        &[bolt],
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .map(|solved| 4.0 * case_values(&solved, PRELOAD_CASE).0)
    .map_err(|e| e.to_string())
}

/// A hole that opens into a countersink, picked by its wall: the head
/// presses on the countersink, so the bolt reaches from the lower plate's
/// bottom to the middle of the cone's surface. A cone of 45° from the radius
/// 4.5 to 7.5 has its middle at the mean radius 2/3 (7.5³ − 4.5³) / (7.5² −
/// 4.5²) = 6.125, 1.625 above its start at 17: 18.625 mm, and between rigid
/// plates `E A δ / L` = 20 634 N. (From the wall's middle it was 13.5 mm
/// long and held 28 467 N.)
#[test]
fn a_bolt_connector_presses_on_a_countersink() {
    let shortening = 0.05;
    let walls = || [vec![6], vec![0]];
    let rigid = plates_bolted(sunk_plate(3.0), 1e5 * STEEL_E, walls(), shortening).expect("solves");
    let analytic = STEEL_E * M8_AREA * shortening / 18.625;
    assert!(
        relative(rigid, analytic) < 2e-3,
        "{rigid} N, analytic {analytic} N"
    );
}

/// A hole that opens so steeply that no head can press there is refused,
/// not given a bolt that ends in the wall's middle.
#[test]
fn a_bolt_connector_without_a_seat_for_its_head_is_refused() {
    let why = plates_bolted(sunk_plate(0.5), STEEL_E, [vec![6], vec![0]], 0.05).unwrap_err();
    assert!(
        why.contains("does not open onto a face that a head can press on"),
        "{why}"
    );
}

/// A connector whose ends are the holes' walls in two plates of 10 mm,
/// shortened by 0.05 mm. The bolt is as long as the plates are thick
/// together, 20 mm (NASA TM-106943, eq. 31): between rigid plates it holds
/// `E A δ / L` = 19 215 N. Steel plates give way under its head: by VDI
/// 2230's cone 14 900 N are left, by finite elements written apart from
/// these 14 300 N; within 10 % of their middle on this mesh. (From the
/// middle of the one wall to that of the other the bolt was 10 mm long and
/// held 24 000 to 30 500 N.)
#[test]
fn a_bolt_connector_between_hole_walls_reaches_over_both_plates() {
    let shortening = 0.05;
    let force = |plates: f64, ends: [Vec<u32>; 2]| {
        plates_bolted(round_plate(10.0), plates, ends, shortening).expect("solves")
    };
    let walls = [vec![6], vec![0]];
    let rigid = force(1e5 * STEEL_E, walls.clone());
    let analytic = STEEL_E * M8_AREA * shortening / 20.0;
    assert!(
        relative(rigid, analytic) < 1e-3,
        "{rigid} N, analytic {analytic} N"
    );
    let steel = force(STEEL_E, walls);
    assert!(relative(steel, 14_600.0) < 0.1, "{steel} N");
    // One hole cut through both plates has one name: picked at both ends.
    let one = force(STEEL_E, [vec![0, 6], vec![0, 6]]);
    assert!(relative(one, steel) < 1e-6, "{one} N, {steel} N");
}
