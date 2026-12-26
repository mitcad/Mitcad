// SPDX-License-Identifier: MIT
//! The contacts' and bolts' refusals in words, the static analysis taking
//! its nonlinear contacts to the contact analysis, and the results file
//! keeping the contacts' and bolts' results.

use mitcad_fea::bolts::{Bolt, BoltKind, Preload};
use mitcad_fea::contact_analysis::{ContactQuantity, contact_surface_field};
use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::{
    Axis, ContactKind, ContactSettings, Control, FeaError, Load, LoadKind, StaticProblem,
    SupportKind, solve_contact_static, solve_static,
};

use crate::blocks::{block, join};
use crate::setup::{STEEL_E, contact, direct, displacement, material, problem, support};

/// A slider on a fixed base (as in `friction`), pressed by `pressure`
/// (negative: pulled off), held along X and Y at its top.
fn slider(kind: ContactKind, pressure: f64, tolerance: f64, lift: f64) -> StaticProblem {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [20.0, 20.0, 5.0], [2, 2, 1]),
        block([5.0, 5.0, 5.0 + lift], [10.0, 10.0, 2.0], [2, 2, 1]),
    ]);
    let mut setup = problem(
        mesh,
        &[("Base", 0), ("Slider", 0)],
        vec![material("Steel", STEEL_E, 0.3)],
    );
    setup.supports = vec![
        support("Ground", &[4], SupportKind::Fixed),
        support("Drive", &[11], displacement([Some(0.0), Some(0.0), None])),
    ];
    setup.loads = vec![Load {
        name: "Press".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![11],
            pressure,
        },
    }];
    setup.contacts = vec![contact("Slide", kind, &[10], &[5], tolerance)];
    setup
}

fn refusal(setup: &StaticProblem, bolts: &[Bolt]) -> String {
    match solve_contact_static(
        setup,
        bolts,
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    ) {
        Err(FeaError::Setup(text)) => text,
        other => panic!("refused in words, not {other:?}"),
    }
}

#[test]
fn contacts_refuse_in_words() {
    let text = refusal(
        &slider(ContactKind::Friction { coefficient: -0.1 }, 10.0, 0.01, 0.0),
        &[],
    );
    assert!(text.contains("must not be negative"), "{text}");
    // A gap wider than the tolerance: the faces never meet.
    let text = refusal(&slider(ContactKind::Frictionless, 10.0, 0.01, 0.5), &[]);
    assert!(text.contains("do not come within its tolerance"), "{text}");
    // Pulled off, the slider is held by nothing along Z.
    let text = refusal(&slider(ContactKind::Frictionless, -10.0, 0.01, 0.0), &[]);
    assert!(text.contains("free to move"), "{text}");
}

#[test]
fn bolts_refuse_in_words() {
    let setup = slider(ContactKind::Frictionless, 10.0, 0.01, 0.0);
    let bolt = |origin: [f64; 3], preload: Preload| Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Body {
            body: 1,
            section: Axis {
                origin,
                direction: [0.0, 0.0, 1.0],
            },
        },
        preload,
    };
    // A section beside the slider does not cross it.
    let text = refusal(&setup, &[bolt([0.0, 0.0, 50.0], Preload::Force(100.0))]);
    assert!(text.contains("does not cross its body"), "{text}");
    let text = refusal(&setup, &[bolt([0.0, 0.0, 6.0], Preload::Force(f64::NAN))]);
    assert!(text.contains("not finite"), "{text}");
    // A section through nodes a support holds along the shank.
    let mut held = setup.clone();
    held.supports
        .push(support("Side", &[6], SupportKind::Fixed));
    let text = refusal(&held, &[bolt([0.0, 0.0, 6.0], Preload::Force(100.0))]);
    assert!(text.contains("crosses a support"), "{text}");
    // A connector whose ends are one place.
    let connector = Bolt {
        name: "Bolt2".to_string(),
        kind: BoltKind::Connector {
            ends: [vec![11], vec![11]],
            area: 10.0,
            youngs_modulus: STEEL_E,
            expansion: None,
        },
        preload: Preload::Force(100.0),
    };
    let text = refusal(&setup, &[connector]);
    assert!(text.contains("lie at one place"), "{text}");
}

#[test]
fn static_analysis_solves_its_nonlinear_contacts() {
    // `solve_static` takes a problem with contacts that open and slide to
    // the contact analysis: the same results.
    let setup = slider(ContactKind::Frictionless, 10.0, 0.01, 0.0);
    let through_static = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let contact = solve_contact_static(
        &setup,
        &[],
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("solves");
    assert_eq!(through_static.cases.len(), 1);
    assert_eq!(through_static, contact.solution);
    // The slider's weight of pressure goes through the contact to the
    // ground.
    let ground = &through_static.cases[0].reactions[0];
    assert!(
        (ground.force[2] - 1000.0).abs() < 1e-6 * 1000.0,
        "{ground:?}"
    );
}

#[test]
fn results_file_keeps_the_contacts_and_bolts() {
    let setup = slider(ContactKind::Friction { coefficient: 0.2 }, 10.0, 0.01, 0.0);
    let bolts = [Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Connector {
            ends: [vec![11], vec![4]],
            area: 10.0,
            youngs_modulus: STEEL_E,
            expansion: None,
        },
        preload: Preload::Force(500.0),
    }];
    let solved = solve_contact_static(
        &setup,
        &bolts,
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("solves");
    assert_eq!(solved.contact.cases.len(), 2);
    let results = StoredResults {
        key: "contact".to_string(),
        mesh: solved.mesh.clone(),
        bodies: vec!["Base".to_string(), "Slider".to_string()],
        mesh_info: String::new(),
        solution: solved.solution.clone(),
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: Some(solved.contact.clone()),
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    };
    let bytes = encode(&results);
    assert_eq!(decode(&bytes).expect("reads back"), results);
    // A contact quantity on the outside: the pressure where the sides
    // touch, nothing elsewhere.
    let field = contact_surface_field(
        &solved.mesh,
        &solved.solution.cases[1],
        &solved.contact.cases[1],
        ContactQuantity::Pressure,
        0.0,
    );
    assert!(
        field.max > 0.0 && field.min == 0.0,
        "{} to {}",
        field.min,
        field.max
    );
    assert_eq!(
        ContactQuantity::named("contact_status"),
        Some(ContactQuantity::Status)
    );
    // Cut short: refused.
    assert!(decode(&bytes[..bytes.len() - 3]).is_err());
}
