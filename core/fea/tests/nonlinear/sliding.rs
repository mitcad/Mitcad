// SPDX-License-Identifier: MIT
//! Contacts that open and slide far (mitcad#6434): an O-ring's section
//! pressed by a hard plate, by Hertz's line contact at a small squeeze and
//! by the balance of its forces and a second mesh at 25 %; one drawn into
//! its plate; the whole section held by nothing but two plates, free to
//! roll, also with its numbers changed in the last digits; a rubber block
//! dragged over a plate with friction; a rubber bend whose arms close on each
//! other; and which of them is told that it could roll.

use crate::common::{direct, load, problem, steel, support};
use crate::rubber::{LAWS, pulled, reaction, rubber, solve, steps, tried};
use crate::support::{MidNodes, block, mapped, mapped_from};

use mitcad_fea::{
    BodySetup, BoundaryFace, Contact, ContactKind, ContactSummary, Control, LoadKind, Mesh,
    NonlinearSettings, NonlinearSolution, Rubber, StaticProblem, SupportKind, Tet10,
    solve_nonlinear,
};

/// What the second body's face tags start from.
const SECOND: u32 = 100;
/// The O-ring's section: 5 mm across.
const RADIUS: f64 = 2.5;

/// Two bodies in one mesh, the second's face tags from [`SECOND`] on.
fn joined(first: Mesh, second: &Mesh) -> Mesh {
    let mut mesh = first;
    let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
    mesh.nodes.extend_from_slice(&second.nodes);
    mesh.elements.extend(second.elements.iter().map(|e| Tet10 {
        nodes: e.nodes.map(|node| node + nodes),
        body: 1,
    }));
    mesh.faces.extend(second.faces.iter().map(|f| BoundaryFace {
        element: f.element + elements,
        face: f.face + SECOND,
        ..*f
    }));
    mesh.edges.clear();
    mesh.vertices.clear();
    mesh
}

fn contact(kind: ContactKind, sides: [Vec<u32>; 2]) -> Contact {
    Contact {
        name: "Seal".to_string(),
        kind,
        sides,
        tolerance: 0.1,
        conductance: None,
    }
}

/// The rubber body, then the steel one.
fn two_bodies(mesh: Mesh, contact: Contact) -> StaticProblem {
    let mut setup = problem(mesh, "Rubber part");
    setup.materials.push(steel());
    setup.bodies.push(BodySetup {
        name: "Plate".to_string(),
        material: 1,
    });
    setup.contacts = vec![contact];
    setup
}

fn seal(solution: &NonlinearSolution) -> ContactSummary {
    let contact = solution.contact.as_ref().expect("contact results");
    assert_eq!(contact.cases.len(), solution.steps.cases.len());
    let last = contact.cases.last().expect("a step");
    assert_eq!(
        last.load_case,
        solution.steps.cases.last().expect("a step").load_case
    );
    last.contacts[0].clone()
}

/// A quarter of the ring's section, one layer of `cells` by `cells` deep:
/// square cells in the middle, round at the rim (faces 1 and 3).
fn quarter(cells: usize) -> (Mesh, f64) {
    let depth = RADIUS / cells as f64;
    let mesh = mapped([cells, cells, 1], MidNodes::Mapped, |[u, v, w]| {
        let across = u.max(v);
        let length = u.hypot(v);
        let round = if length > 0.0 { across / length } else { 1.0 };
        let pulled_in = 1.0 + (round - 1.0) * across;
        [RADIUS * u * pulled_in, RADIUS * v * pulled_in, depth * w]
    });
    (mesh, depth)
}

/// The section squeezed by a share `squeeze` of its thickness: by moving
/// the plate, or (`drawn`) with the plate drawn into it. The force per
/// length and the contact.
fn squeezed(cells: usize, squeeze: f64, kind: ContactKind, drawn: bool) -> (f64, ContactSummary) {
    let (ring, depth) = quarter(cells);
    let down = squeeze * RADIUS;
    let mut plate = block([4.0, 1.0, depth], [cells, 1, 1]);
    for node in &mut plate.nodes {
        node[1] += RADIUS - if drawn { down } else { 0.0 };
    }
    let mut setup = two_bodies(
        joined(ring, &plate),
        contact(kind, [vec![1, 3], vec![SECOND + 2]]),
    );
    let still = |name: &str, face| support(name, &[face], SupportKind::Frictionless);
    setup.supports = vec![
        still("Middle X", 0),
        still("Middle Y", 2),
        still("Near", 4),
        still("Far", 5),
        still("Plate near", SECOND + 4),
        still("Plate far", SECOND + 5),
        pulled(
            "Plate",
            SECOND + 3,
            [Some(0.0), Some(if drawn { 0.0 } else { -down }), None],
        ),
    ];
    let solution = solve(&mut setup, &[Some(rubber(LAWS[0])), None], &steps(10));
    let summary = seal(&solution);
    // What presses the ring is what the plate is held with.
    let held = reaction(&solution, "Plate")[1].abs();
    assert!(
        (held - summary.normal_force).abs() < 0.01 * held,
        "held with {held} N, pressed with {} N",
        summary.normal_force
    );
    assert!(summary.max_penetration < 1e-3 * RADIUS, "{summary:?}");
    // Both halves of the section, per length.
    (2.0 * held / depth, summary)
}

/// The force per length that brings two plates on a cylinder of `RADIUS`
/// nearer by `approach` in all: `δ = 4F/(πE*) (ln(4R/b) − 1/2)`,
/// `b² = 4FR/(πE*)` (Johnson, "Contact Mechanics", section 5.6).
fn hertz(approach: f64) -> f64 {
    let (e, nu) = rubber(LAWS[0]).small_strain();
    let modulus = std::f64::consts::PI * e / (1.0 - nu * nu);
    let (mut low, mut high) = (1e-9, 50.0);
    for _ in 0..80 {
        let force: f64 = 0.5 * (low + high);
        let half_width = (4.0 * force * RADIUS / modulus).sqrt();
        if 4.0 * force / modulus * ((4.0 * RADIUS / half_width).ln() - 0.5) < approach {
            low = force;
        } else {
            high = force;
        }
    }
    0.5 * (low + high)
}

#[test]
fn a_ring_squeezed_a_little_presses_as_hertz_says() {
    let right = hertz(0.05 * 2.0 * RADIUS);
    let (moved, _) = squeezed(6, 0.05, ContactKind::Frictionless, false);
    assert!((moved / right - 1.0).abs() < 0.02, "{moved}, Hertz {right}");
    // Drawn that far into the plate it is pressed out to the same.
    let (drawn, _) = squeezed(6, 0.05, ContactKind::Frictionless, true);
    assert!((drawn / moved - 1.0).abs() < 0.01, "{drawn} {moved}");
}

/// The ticket's case in the crate: 25 %, well past Hertz (some 20 % above
/// it), the same on two meshes; friction makes it a little stiffer.
#[test]
fn a_ring_squeezed_by_a_quarter_has_its_force_and_pressure() {
    let (coarse, _) = squeezed(6, 0.25, ContactKind::Frictionless, false);
    let (fine, summary) = squeezed(8, 0.25, ContactKind::Frictionless, false);
    assert!((coarse / fine - 1.0).abs() < 0.02, "{coarse} {fine}");
    let over = fine / hertz(0.25 * 2.0 * RADIUS);
    assert!((1.1..1.3).contains(&over), "{over} times Hertz");
    let (e, _) = rubber(LAWS[0]).small_strain();
    let peak = summary.max_pressure / e;
    assert!((0.42..0.54).contains(&peak), "the peak is {peak} E");
    let friction = ContactKind::Friction { coefficient: 0.3 };
    let (rough, summary) = squeezed(6, 0.25, friction, false);
    assert!((1.0..1.08).contains(&(rough / coarse)), "{rough} {coarse}");
    assert!(summary.friction_force > 0.0);
}

/// The section's cells across.
const CELLS: usize = 6;

/// The whole section between two plates, held by `kind` of contacts alone, its
/// mesh turned by 10 degrees so that nothing is symmetric: it could roll.
/// `another_order` numbers the nodes the other way round and moves the lid by a
/// relative 1e-12 more.
fn between_plates(kind: ContactKind, another_order: bool) -> StaticProblem {
    // The lower plate's faces from SECOND on, the upper one's from LID on.
    const LID: u32 = 2 * SECOND;
    let depth = 2.0 * RADIUS / CELLS as f64;
    let (sin, cos) = 10f64.to_radians().sin_cos();
    let middle = [CELLS / 2, CELLS / 2, 0];
    let ring = mapped_from(middle, [CELLS, CELLS, 1], MidNodes::Mapped, |[u, v, w]| {
        let (a, b) = (2.0 * u - 1.0, 2.0 * v - 1.0);
        let across = a.abs().max(b.abs());
        let length = a.hypot(b);
        let round = if length > 0.0 { across / length } else { 1.0 };
        let size = RADIUS * (1.0 + (round - 1.0) * across);
        [
            size * (cos * a - sin * b),
            size * (sin * a + cos * b),
            depth * w,
        ]
    });
    let plate = |low: f64| {
        let mut plate = block([8.0, 1.0, depth], [CELLS, 1, 1]);
        for node in &mut plate.nodes {
            node[0] -= 4.0;
            node[1] += low;
        }
        plate
    };
    let plates = joined(plate(-RADIUS - 1.0), &plate(RADIUS));
    let mut setup = two_bodies(
        joined(ring, &plates),
        contact(kind, [vec![0, 1, 2, 3], vec![SECOND + 3, LID + 2]]),
    );
    let mut down = 0.5 * RADIUS;
    if another_order {
        down *= 1.0 + 1e-12;
        let last = setup.mesh.nodes.len() - 1;
        setup.mesh.nodes.reverse();
        for element in &mut setup.mesh.elements {
            element.nodes = element.nodes.map(|node| last - node);
        }
    }
    let still = |name: &str, faces: &[u32]| support(name, faces, SupportKind::Frictionless);
    setup.supports = vec![
        still("Near", &[4, SECOND + 4, LID + 4]),
        still("Far", &[5, SECOND + 5, LID + 5]),
        support("Under", &[SECOND + 2], SupportKind::Fixed),
        pulled("Lid", LID + 3, [Some(0.0), Some(-down), None]),
    ];
    setup
}

/// Held by its plates' friction alone the section takes the force of the one
/// held in its middle.
fn held_by_its_plates(another_order: bool) {
    let depth = 2.0 * RADIUS / CELLS as f64;
    let friction = ContactKind::Friction { coefficient: 0.2 };
    let mut setup = between_plates(friction, another_order);
    let solution = solve(&mut setup, &[Some(rubber(LAWS[0])), None], &steps(10));
    let (lid, under) = (
        reaction(&solution, "Lid")[1].abs(),
        reaction(&solution, "Under")[1].abs(),
    );
    assert!((lid / under - 1.0).abs() < 0.01, "{lid} {under}");
    // Both plates' pressing forces.
    let summary = seal(&solution);
    assert!(
        (summary.normal_force / (lid + under) - 1.0).abs() < 0.01,
        "{summary:?}, held with {lid} N"
    );
    let over = lid / depth / hertz(0.25 * 2.0 * RADIUS);
    assert!((1.15..1.25).contains(&over), "{over} times Hertz");
}

#[test]
fn a_ring_held_by_its_plates_alone_is_squeezed_by_a_quarter() {
    held_by_its_plates(false);
}

/// The same to the same bounds when every sum rounds another way
/// (mitcad#6897): what holds the ring may not hang on a last digit.
#[test]
fn a_ring_held_by_its_plates_alone_does_not_hang_on_a_last_digit() {
    held_by_its_plates(true);
}

/// A block glued to a holder and dragged three times its element's length
/// over a plate: the friction is its coefficient times the pressing force.
#[test]
fn a_block_dragged_far_rubs_with_its_coefficient() {
    let coefficient = 0.3;
    let mut plate = block([10.0, 1.0, 0.5], [10, 1, 1]);
    for node in &mut plate.nodes {
        node[1] -= 1.0;
    }
    let mut setup = two_bodies(
        joined(block([2.0, 1.0, 0.5], [4, 2, 1]), &plate),
        contact(
            ContactKind::Friction { coefficient },
            [vec![2], vec![SECOND + 3]],
        ),
    );
    for node in &mut setup.mesh.nodes[..9 * 5 * 3] {
        node[0] += 2.0;
    }
    let still = |name: &str, face| support(name, &[face], SupportKind::Frictionless);
    setup.supports = vec![
        still("Near", 4),
        still("Far", 5),
        pulled("Holder", 3, [Some(1.5), Some(-0.05), None]),
        support("Plate", &[SECOND + 2], SupportKind::Fixed),
    ];
    let solution = solve(&mut setup, &[Some(rubber(LAWS[0])), None], &steps(20));
    let summary = seal(&solution);
    let [along, up, _] = reaction(&solution, "Plate");
    assert!(
        (along.abs() / up.abs() / coefficient - 1.0).abs() < 0.02,
        "{along} N along, {up} N up"
    );
    assert!(
        summary.sliding_area > 0.9 * summary.touching_area,
        "{summary:?}"
    );
}

/// The bend's arms.
const ARM: f64 = 8.0;

/// A U of two arms 8 mm long and 1 mm apart, held at the arms' ends and
/// pressed from outside.
fn bend() -> StaticProblem {
    const INNER: f64 = 0.5;
    const WALL: f64 = 0.6;
    let around = std::f64::consts::PI * (INNER + 0.5 * WALL);
    let whole = 2.0 * ARM + around;
    let mesh = mapped([20, 1, 1], MidNodes::Mapped, |[u, v, w]| {
        let (s, off, z) = (u * whole, INNER + WALL * v, 0.8 * w);
        if s < ARM {
            [s, -off, z]
        } else if s > ARM + around {
            [whole - s, off, z]
        } else {
            let turn = std::f64::consts::PI * (s - ARM) / around;
            [ARM + off * turn.sin(), -off * turn.cos(), z]
        }
    });
    let mut setup = problem(mesh, "Bend");
    setup.supports = vec![
        support("Ends", &[0, 1], SupportKind::Fixed),
        support("Near", &[4], SupportKind::Frictionless),
        support("Far", &[5], SupportKind::Frictionless),
    ];
    setup.loads = vec![load(
        "Outside",
        LoadKind::Pressure {
            faces: vec![3],
            pressure: 0.01,
        },
    )];
    setup.contacts = vec![contact(ContactKind::Frictionless, [vec![2], vec![2]])];
    setup
}

/// The arms close and carry each other.
#[test]
fn a_bend_closes_on_itself() {
    let mut setup = bend();
    let solution = solve(&mut setup, &[Some(rubber(LAWS[0]))], &steps(10));
    let summary = seal(&solution);
    assert!(
        summary.normal_force > 0.0 && summary.touching_area > 0.0,
        "{summary:?}"
    );
    // No inner wall is past the middle by more than a trace.
    let last = solution.steps.cases.last().expect("a step");
    for face in setup.mesh.faces.iter().filter(|f| f.face == 2) {
        for node in setup.mesh.face_nodes(face) {
            let (at, moved) = (setup.mesh.nodes[node], last.displacement[node]);
            if at[0] < 0.75 * ARM {
                let now = at[1] + moved[1];
                assert!(now * at[1].signum() > -0.02, "{at:?} is now at {now}");
            }
        }
    }
}

/// Only a part that can roll is given the advice against it (mitcad#7034): not
/// the bend, held at its ends, but the whole section between plates without
/// friction. One iteration solves neither.
#[test]
fn friction_is_advised_only_where_a_part_can_roll() {
    let settings = NonlinearSettings {
        max_iterations: 1,
        max_bisections: 0,
        ..steps(1)
    };
    let stopped = |mut setup: StaticProblem, laws: &[Option<Rubber>]| {
        tried(&mut setup, laws, &settings, &Control::none())
            .expect_err("no step is solved")
            .to_string()
    };
    let law = Some(rubber(LAWS[0]));
    let held = stopped(bend(), &[law]);
    let free = stopped(
        between_plates(ContactKind::Frictionless, false),
        &[law, None],
    );
    for why in [&held, &free] {
        assert!(why.contains("did not converge"), "{why}");
    }
    assert!(!held.contains("free to roll"), "{held}");
    assert!(free.contains("free to roll"), "{free}");
}

#[test]
fn small_displacements_take_no_opening_contact() {
    let (ring, _) = quarter(2);
    let plate = block([4.0, 1.0, 1.0], [1, 1, 1]);
    let mut setup = two_bodies(
        joined(ring, &plate),
        contact(ContactKind::Frictionless, [vec![1, 3], vec![SECOND + 2]]),
    );
    setup.supports = vec![support("All", &[0, 2, 4, SECOND + 3], SupportKind::Fixed)];
    let settings = NonlinearSettings {
        large_displacements: false,
        ..steps(1)
    };
    let why = solve_nonlinear(&setup, &[], &settings, &direct(), &Control::none())
        .expect_err("refused")
        .to_string();
    assert!(why.contains("need large displacements"), "{why}");
}
