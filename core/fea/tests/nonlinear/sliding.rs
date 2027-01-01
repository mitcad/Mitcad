// SPDX-License-Identifier: MIT
//! Contacts that open and slide far (mitcad#6434): an O-ring's section
//! pressed by a hard plate, by Hertz's line contact at a small squeeze; one
//! drawn into its plate; the whole section held by nothing but two plates,
//! free to roll, at 25 %; a rubber block dragged over a plate with friction;
//! a rubber bend whose arms close on each other; and a plastic one before they
//! do.

use std::collections::BTreeSet;

use crate::common::{direct, load, problem, steel, support};
use crate::rubber::{LAWS, pulled, reaction, rubber, solve, solve_with_rounds, steps};
use crate::support::{MidNodes, block, mapped, mapped_from};

use mitcad_fea::{
    BodyLaws, BodySetup, BoundaryFace, Contact, ContactKind, ContactRound, ContactSummary, Control,
    Hardening, LoadKind, Mesh, NonlinearSolution, StaticProblem, SupportKind, Tet10,
    solve_nonlinear_laws,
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

/// The section's cells across.
const CELLS: usize = 6;

/// The whole section between two plates, held by `kind` of contacts alone, its
/// mesh turned by 10 degrees so that nothing is symmetric: it could roll.
fn between_plates(kind: ContactKind) -> StaticProblem {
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
    let down = 0.5 * RADIUS;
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
#[test]
fn a_ring_held_by_its_plates_alone_is_squeezed_by_a_quarter() {
    let depth = 2.0 * RADIUS / CELLS as f64;
    let friction = ContactKind::Friction { coefficient: 0.2 };
    let mut setup = between_plates(friction);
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
/// The bend's cells from one held end to the other: an even number, so that a
/// cell plane lies in the middle of the turn.
const ALONG: usize = 20;

/// A U of two arms 8 mm long and 1 mm apart, held at the arms' ends and
/// pressed from outside. The cells are cut outwards from the middle of the turn
/// ([`mapped_from`]), so that the arms are each other's mirror image, as the part
/// and its load are, and meet in the middle. Cut all the same way along the U,
/// one arm gives a little more than the other: they lean 0.024 mm to its side
/// together, and as far to the other side with every cell cut the other way
/// (mitcad#7034).
fn bend() -> StaticProblem {
    const INNER: f64 = 0.5;
    const WALL: f64 = 0.6;
    let around = std::f64::consts::PI * (INNER + 0.5 * WALL);
    let whole = 2.0 * ARM + around;
    let mesh = mapped_from(
        [ALONG / 2, 0, 0],
        [ALONG, 1, 1],
        MidNodes::Mapped,
        |[u, v, w]| {
            let (s, off, z) = (u * whole, INNER + WALL * v, 0.8 * w);
            if s < ARM {
                [s, -off, z]
            } else if s > ARM + around {
                [whole - s, off, z]
            } else {
                let turn = std::f64::consts::PI * (s - ARM) / around;
                [ARM + off * turn.sin(), -off * turn.cos(), z]
            }
        },
    );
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

/// The nodes of the bend's inner wall.
fn inner_wall(mesh: &Mesh) -> BTreeSet<usize> {
    let faces = mesh.faces.iter().filter(|f| f.face == 2);
    faces.flat_map(|f| mesh.face_nodes(f)).collect()
}

/// The nodes of the lower arm's inner wall, each with the one opposite it on the
/// upper arm, from the held ends on.
fn opposite(mesh: &Mesh) -> Vec<[usize; 2]> {
    let inner = inner_wall(mesh);
    let mut pairs: Vec<[usize; 2]> = inner
        .iter()
        .filter_map(|&low| {
            let [x, y, z] = mesh.nodes[low];
            let across = |high: &usize| {
                let at = mesh.nodes[*high];
                (at[0] - x).abs() + (at[1] + y).abs() + (at[2] - z).abs() < 1e-9
            };
            let high = inner.iter().copied().find(across)?;
            (y < 0.0 && x < ARM).then_some([low, high])
        })
        .collect();
    pairs.sort_by(|a, b| mesh.nodes[a[0]][0].total_cmp(&mesh.nodes[b[0]][0]));
    pairs
}

/// How far the bend's arms lean to one side together, step by step
/// (mitcad#7034): the most that the middle between two opposite nodes is off the
/// middle of the bend as drawn, the tip's, and in how many directions the
/// tangent gave way (in any iteration taken, and in the last).
fn how_it_leans(
    setup: &StaticProblem,
    solution: &NonlinearSolution,
    rounds: &[ContactRound],
) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let mesh = &setup.mesh;
    let pairs = opposite(mesh);
    // The inner wall's node furthest from the held ends.
    let tip = inner_wall(mesh)
        .into_iter()
        .max_by(|a, b| mesh.nodes[*a][0].total_cmp(&mesh.nodes[*b][0]))
        .expect("an inner wall");
    let contact = solution.contact.as_ref().expect("contact results");
    let mut from = 0.0;
    for (index, case) in solution.steps.cases.iter().enumerate() {
        let to = solution.summary.factors[index];
        let up = |node: usize| case.displacement[node][1];
        let lean = |pair: &[usize; 2]| 0.5 * (up(pair[0]) + up(pair[1]));
        let most = pairs
            .iter()
            .filter(|pair| mesh.nodes[pair[0]][0] < 0.75 * ARM)
            .max_by(|a, b| lean(a).abs().total_cmp(&lean(b).abs()))
            .expect("opposite nodes");
        let taken: Vec<_> = rounds
            .iter()
            .filter(|r| r.failed.is_none() && r.to > from + 1e-9 && r.to < to + 1e-9)
            .flat_map(|r| &r.iterations)
            .filter(|i| i.share > 0.0)
            .collect();
        let _ = writeln!(
            text,
            "  at {to:.3} of the load: leans by {:+.5} at x = {:.3}, its tip by {:+.5}, pressed with {:.5} N, {} negative at most and {} at the end, {:.1e} of the tangent its own at least",
            lean(most),
            mesh.nodes[most[0]][0],
            up(tip),
            contact.cases[index].contacts[0].normal_force,
            taken.iter().map(|i| i.negative).max().unwrap_or(0),
            taken.last().map_or(0, |i| i.negative),
            taken.iter().map(|i| i.own).fold(1.0, f64::min),
        );
        from = to;
    }
    text
}

/// Where each node of both inner walls is at the last step, with its gap and its
/// pressure, beside the one opposite it (mitcad#7034).
fn where_the_walls_are(setup: &StaticProblem, solution: &NonlinearSolution) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let last = solution.steps.cases.last().expect("a step");
    let contact = solution.contact.as_ref().and_then(|c| c.cases.last());
    let contact = contact.expect("a step's contacts");
    let now = |node: usize| setup.mesh.nodes[node][1] + last.displacement[node][1];
    let pressed = |node: usize| {
        let value = contact.nodes.iter().find(|value| value.node == node);
        value.map_or("not near".to_string(), |value| {
            format!(
                "gap {:.1e}, pressure {:.5}, {:?}",
                value.gap, value.pressure, value.status
            )
        })
    };
    for [low, high] in opposite(&setup.mesh) {
        let [x, _, z] = setup.mesh.nodes[low];
        let _ = writeln!(
            text,
            "  x = {x:.3}, z = {z:.1}: lower at {:+.5} ({}), upper at {:+.5} ({}), middle {:+.5}",
            now(low),
            pressed(low),
            now(high),
            pressed(high),
            0.5 * (now(low) + now(high)),
        );
    }
    text
}

/// The arms close and carry each other.
#[test]
fn a_bend_closes_on_itself() {
    let mut setup = bend();
    let law = Some(rubber(LAWS[0]));
    let (solution, rounds) = solve_with_rounds(&mut setup, &[law], &steps(10));
    let summary = seal(&solution);
    assert!(
        summary.normal_force > 0.0 && summary.touching_area > 0.0,
        "{summary:?}"
    );
    // No inner wall is past the middle by more than a trace; the furthest first.
    let last = solution.steps.cases.last().expect("a step");
    let mut past = Vec::new();
    for node in inner_wall(&setup.mesh) {
        let (at, moved) = (setup.mesh.nodes[node], last.displacement[node]);
        if at[0] < 0.75 * ARM {
            let now = at[1] + moved[1];
            let own_side = now * at[1].signum() > -0.02;
            if !own_side {
                past.push((at, now));
            }
        }
    }
    past.sort_by(|(_, a), (_, b)| b.abs().total_cmp(&a.abs()));
    let past: Vec<String> = past
        .iter()
        .map(|(at, now)| format!("{at:?} is now at {now}"))
        .collect();
    assert!(
        past.is_empty(),
        "{}\n{}{}",
        past.join("\n"),
        how_it_leans(&setup, &solution, &rounds),
        where_the_walls_are(&setup, &solution)
    );
}

/// A plastic body that can touch itself is solved as one that cannot, to the
/// same iterations, until it does: with the contacts' own the reported lattice
/// halved its load steps before any strut met another (mitcad#8099). Pressed
/// further, its arms carry each other.
#[test]
fn a_body_is_solved_as_without_its_contact_until_it_touches_itself() {
    let solved = |pressure: f64, touches: bool, hardening: Option<Hardening>| {
        let mut setup = bend();
        let material = &mut setup.materials[0];
        material.youngs_modulus = Some(3.0);
        material.poisson_ratio = Some(0.3);
        setup.loads[0].kind = LoadKind::Pressure {
            faces: vec![3],
            pressure,
        };
        if !touches {
            setup.contacts.clear();
        }
        let laws = BodyLaws {
            hardening: &[hardening],
            ..BodyLaws::default()
        };
        let solution = solve_nonlinear_laws(&setup, &laws, &steps(4), &direct(), &Control::none())
            .expect("the bend solves");
        let stopped = &solution.summary.stopped;
        assert!(stopped.is_none(), "{stopped:?}");
        solution
    };
    let yields = Some(Hardening::Bilinear {
        yield_strength: 0.004,
        tangent_modulus: 2.0,
    });
    let apart = solved(1e-4, true, yields.clone());
    let alone = solved(1e-4, false, yields);
    let flowed = apart.plastic_strain.iter().flatten().flatten();
    assert!(flowed.copied().fold(0.0, f64::max) > 0.0, "nothing yields");
    assert_eq!(seal(&apart).normal_force, 0.0);
    let tried = |solution: &NonlinearSolution| -> Vec<Vec<f64>> {
        let increments = &solution.summary.increments;
        increments.iter().map(|i| i.residuals.clone()).collect()
    };
    assert_eq!(tried(&apart), tried(&alone));
    for (a, b) in apart.steps.cases.iter().zip(&alone.steps.cases) {
        assert_eq!(a.displacement, b.displacement);
    }
    let closed = seal(&solved(0.01, true, None));
    assert!(
        closed.normal_force > 0.0 && closed.touching_area > 0.0,
        "{closed:?}"
    );
}
