// SPDX-License-Identifier: MIT
//! Beams against beam theory: a cantilever (Timoshenko: bending and shear
//! deflection) under a tip force and a uniform load, a propped cantilever
//! made by a pinned member end, and a portal frame with fixed and with
//! hinged bases against the slope-deflection method.

use mitcad_fea::{LoadCase, StructuralLoad, StructuralProblem, StructuralSupport};

use crate::common::{
    E, NU, add_member, fixed, held, node_at, rectangle, relative, shear_modulus, solve, steel,
};

fn cantilever(pieces: usize, load: StructuralLoad) -> (StructuralProblem, Vec<usize>) {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(20.0, 40.0)],
        ..StructuralProblem::default()
    };
    let wall = node_at(&mut problem, [0.0, 0.0, 0.0]);
    let nodes = add_member(
        &mut problem,
        "Arm",
        wall,
        [1000.0, 0.0, 0.0],
        pieces,
        0,
        [0.0, 1.0, 0.0],
    );
    problem.supports = vec![fixed("Wall", vec![wall])];
    problem.loads = vec![load];
    (problem, nodes)
}

/// A tip force: the tip's deflection and rotation exact (Timoshenko's
/// beam: P L³ / 3 E I + P L / G A_s; P L² / 2 E I), the wall's reaction
/// and moment, the bending moment along the member and the bending
/// stress at the wall.
#[test]
fn cantilever_tip_force() {
    let force = -1000.0;
    let (problem, nodes) = cantilever(
        4,
        StructuralLoad::Nodes {
            name: "Tip".to_owned(),
            nodes: Vec::new(),
            force: [0.0, 0.0, force],
            moment: [0.0; 3],
        },
    );
    let tip = *nodes.last().expect("a tip");
    let mut problem = problem;
    if let StructuralLoad::Nodes { nodes, .. } = &mut problem.loads[0] {
        nodes.push(tip);
    }
    let section = &problem.sections[0];
    // The section's y along global Y, its z along −... x × y = Z: bending
    // under a Z force is about y, ∫ z² dA = 20 · 40³ / 12.
    let inertia = 20.0 * 40f64.powi(3) / 12.0;
    assert!(relative(section.i_y, inertia) < 1e-10);
    let shear_area = section.shear_areas[1];
    let length: f64 = 1000.0;
    let expected = force * length.powi(3) / (3.0 * E * inertia)
        + force * length / (shear_modulus(NU) * shear_area);
    let solution = solve(&problem);
    let case = &solution.cases[0];
    assert!(
        relative(case.nodes[tip][2], expected) < 1e-9,
        "tip {} against {expected}",
        case.nodes[tip][2]
    );
    // Rotation about Y: a downward tip turns the member about +Y.
    let rotation = -force * length * length / (2.0 * E * inertia);
    assert!(
        relative(case.nodes[tip][4], rotation) < 1e-9,
        "rotation {} against {rotation}",
        case.nodes[tip][4]
    );
    let reaction = &case.reactions[0];
    assert!((reaction.force[2] + force).abs() < 1e-9 * force.abs());
    assert!((reaction.moment[1] - force * length).abs() < 1e-6 * force.abs() * length);
    // The bending moment falls linearly from P L at the wall.
    let wall = case.beam_forces[0][0];
    assert!(relative(wall.bending[0].abs(), force.abs() * length) < 1e-9);
    assert!(relative(wall.shear[1].abs(), force.abs()) < 1e-9);
    let middle = case.beam_forces[1][1];
    assert!(relative(middle.bending[0].abs(), force.abs() * length / 2.0) < 1e-9);
    // The bending stress at the wall: M c / I.
    let stress = case.beam_stress[0][0];
    let nominal = force.abs() * length * 20.0 / inertia;
    assert!(relative(stress.normal_max, nominal) < 1e-9, "{stress:?}");
    assert!(relative(stress.normal_min, -nominal) < 1e-9, "{stress:?}");
    assert!(stress.equivalent >= nominal);
}

/// A uniform load: the tip's deflection exact (q L⁴ / 8 E I + q L² / 2 G
/// A_s), the wall's moment q L² / 2, the same on one element as on ten.
#[test]
fn cantilever_uniform_load() {
    let q = -2.0;
    let length: f64 = 1000.0;
    let load = StructuralLoad::Members {
        name: "Weight".to_owned(),
        members: vec![0],
        per_length: [0.0, 0.0, q],
    };
    for pieces in [1, 10] {
        let (problem, nodes) = cantilever(pieces, load.clone());
        let inertia = problem.sections[0].i_y;
        let shear_area = problem.sections[0].shear_areas[1];
        let expected = q * length.powi(4) / (8.0 * E * inertia)
            + q * length * length / (2.0 * shear_modulus(NU) * shear_area);
        let solution = solve(&problem);
        let case = &solution.cases[0];
        let tip = *nodes.last().expect("a tip");
        assert!(
            relative(case.nodes[tip][2], expected) < 1e-9,
            "{pieces} elements: tip {} against {expected}",
            case.nodes[tip][2]
        );
        let wall = case.beam_forces[0][0];
        assert!(relative(wall.bending[0].abs(), q.abs() * length * length / 2.0) < 1e-9);
        let free = case.beam_forces[pieces - 1][1];
        assert!(free.bending[0].abs() < 1e-6 * q.abs() * length * length);
        assert!(free.shear[1].abs() < 1e-9 * q.abs() * length);
    }
}

/// A member fixed at both ends but pinned at its second end's connection
/// is a propped cantilever: under a uniform load its wall moment is
/// q L² / 8, the pinned end carries no moment.
#[test]
fn pinned_end() {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(50.0, 50.0)],
        ..StructuralProblem::default()
    };
    let a = node_at(&mut problem, [0.0; 3]);
    let nodes = add_member(
        &mut problem,
        "Joist",
        a,
        [2000.0, 0.0, 0.0],
        8,
        0,
        [0.0, 1.0, 0.0],
    );
    let b = *nodes.last().expect("an end");
    let last = problem.beams.len() - 1;
    problem.beams[last].pinned[1] = true;
    problem.supports = vec![fixed("Wall", vec![a]), fixed("Post", vec![b])];
    let q = -1.0;
    problem.loads = vec![StructuralLoad::Members {
        name: "Floor".to_owned(),
        members: vec![0],
        per_length: [0.0, 0.0, q],
    }];
    let solution = solve(&problem);
    let case = &solution.cases[0];
    let length: f64 = 2000.0;
    let wall = case.beam_forces[0][0].bending[0].abs();
    let expected = q.abs() * length * length / 8.0;
    assert!(
        relative(wall, expected) < 0.005,
        "wall moment {wall} against {expected}"
    );
    let pinned = case.beam_forces[last][1];
    assert!(pinned.bending[0].abs() < 1e-9 * expected, "{pinned:?}");
    assert!(pinned.bending[1].abs() < 1e-9 * expected, "{pinned:?}");
    // The supports share the load: 5/8 and 3/8 of it.
    let total = q.abs() * length;
    assert!(relative(case.reactions[0].force[2], 5.0 / 8.0 * total) < 0.005);
    assert!(relative(case.reactions[1].force[2], 3.0 / 8.0 * total) < 0.005);
}

/// A portal frame: columns `h`, beam `l`, all of one square section, a
/// horizontal force `h_force` at a top corner.
fn portal(base: StructuralSupport, pieces: usize) -> (StructuralProblem, [usize; 4]) {
    let (h, l) = (3000.0, 4000.0);
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(100.0, 100.0)],
        ..StructuralProblem::default()
    };
    let a = node_at(&mut problem, [0.0, 0.0, 0.0]);
    let up = [0.0, 1.0, 0.0];
    let left = add_member(&mut problem, "Left column", a, [0.0, 0.0, h], pieces, 0, up);
    let b = *left.last().expect("a top");
    let beam = add_member(&mut problem, "Beam", b, [l, 0.0, h], pieces, 0, up);
    let c = *beam.last().expect("an end");
    let right = add_member(
        &mut problem,
        "Right column",
        c,
        [l, 0.0, 0.0],
        pieces,
        0,
        up,
    );
    let d = *right.last().expect("a base");
    let base = match base {
        StructuralSupport::Nodes { name, values, .. } => StructuralSupport::Nodes {
            name,
            nodes: vec![a, d],
            values,
        },
        other => other,
    };
    problem.supports = vec![base];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Wind".to_owned(),
        nodes: vec![b],
        force: [1000.0, 0.0, 0.0],
        moment: [0.0; 3],
    }];
    problem.load_cases = vec![LoadCase {
        name: "Wind".to_owned(),
        loads: vec![(0, 1.0)],
    }];
    (problem, [a, b, c, d])
}

/// Fixed bases: the sway and the base moment against the slope-deflection
/// method (bending only, rigid joints), within 1 %.
#[test]
fn portal_frame_fixed_bases() {
    let (h, l, force) = (3000.0, 4000.0, 1000.0);
    let (problem, [_, b, _, _]) = portal(fixed("Bases", Vec::new()), 4);
    let ei = E * 100f64.powi(4) / 12.0;
    // (2EI/h)(2θ − 3Δ/h) + 6EIθ/l = 0, (2EI/h)(3θ − 6Δ/h) = −H h / 2.
    let m = [
        [4.0 * ei / h + 6.0 * ei / l, -6.0 * ei / (h * h)],
        [6.0 * ei / h, -12.0 * ei / (h * h)],
    ];
    let rhs = [0.0, -force * h / 2.0];
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let theta = (rhs[0] * m[1][1] - m[0][1] * rhs[1]) / det;
    let sway = (m[0][0] * rhs[1] - m[1][0] * rhs[0]) / det;
    let base_moment = 2.0 * ei / h * (theta - 3.0 * sway / h);
    let solution = solve(&problem);
    let case = &solution.cases[0];
    assert!(
        relative(case.nodes[b][0], sway.abs()) < 0.01,
        "sway {} against {}",
        case.nodes[b][0],
        sway.abs()
    );
    let base = case.beam_forces[0][0].bending[0].abs();
    assert!(
        relative(base, base_moment.abs()) < 0.01,
        "base moment {base} against {}",
        base_moment.abs()
    );
    // The bases carry the force.
    assert!(relative(-case.reactions[0].force[0], force) < 1e-9);
}

/// Bases hinged about the frame's normal: no base moment; the left
/// column's top moment its shear times its height (statics, exact); the
/// columns share the force about evenly (H / 2 each within 1 %: exactly
/// only when the beam does not shorten, and it carries the right column's
/// share in compression); the sway against the slope-deflection method;
/// finer members do not change the exact nodal values.
#[test]
fn portal_frame_hinged_bases() {
    let (h, l, force) = (3000.0, 4000.0, 1000.0);
    let hinge = held("Hinges", Vec::new(), [true, true, true, true, false, true]);
    let ei = E * 100f64.powi(4) / 12.0;
    let theta = force * h / 2.0 * l / (6.0 * ei);
    let sway = h * theta + force * h.powi(3) / (6.0 * ei);
    let mut sways = Vec::new();
    for pieces in [2, 6] {
        let (problem, [_, b, _, _]) = portal(hinge.clone(), pieces);
        let solution = solve(&problem);
        let case = &solution.cases[0];
        assert!(
            relative(case.nodes[b][0], sway) < 0.01,
            "sway {} against {sway}",
            case.nodes[b][0]
        );
        let base = case.beam_forces[0][0].bending[0].abs();
        assert!(base < 1e-6 * force * h, "base moment {base}");
        // The column in the frame's plane: its shear along its section's
        // axis 2 (−X), its moment about axis 1 (Y).
        let top = case.beam_forces[pieces - 1][1].bending[0].abs();
        let shear = case.beam_forces[pieces - 1][1].shear[1].abs();
        assert!(
            relative(top, shear * h) < 1e-6,
            "top moment {top} against the shear {shear} times the height"
        );
        assert!(
            relative(shear, force / 2.0) < 0.01,
            "the left column's shear {shear} against {}",
            force / 2.0
        );
        sways.push(case.nodes[b][0]);
    }
    assert!(relative(sways[0], sways[1]) < 1e-9, "{sways:?}");
}

/// A frame that is not held is refused in words, naming the member.
#[test]
fn unsupported_member_refused() {
    let (mut problem, _) = portal(fixed("Bases", Vec::new()), 2);
    let loose = node_at(&mut problem, [0.0, 5000.0, 0.0]);
    add_member(
        &mut problem,
        "Loose",
        loose,
        [1000.0, 5000.0, 0.0],
        2,
        0,
        [0.0, 0.0, 1.0],
    );
    let error = mitcad_fea::solve_structure(
        &problem,
        &mitcad_fea::SolverSettings::default(),
        &mitcad_fea::Control::none(),
    )
    .expect_err("a loose member");
    assert_eq!(
        error.to_string(),
        "member Loose is held by no support: it would move freely"
    );
}
