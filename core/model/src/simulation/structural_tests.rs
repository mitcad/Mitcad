// SPDX-License-Identifier: MIT
//! Beams and shells in a study (mitcad#3280): their file form and checks,
//! a beam and a shell read from a body's surface, and studies solved as
//! mixed models: a cantilever beam body, a clamped plate as a shell, a
//! beam body standing on a solid body.

use mitcad_fea::surface::Quantity;
use serde_json::json;

use super::structural::{
    Idealisation, IdealisedBody, beam_shape, faces_away, shell_shape, solve_structural, stays_solid,
};
use super::tests::{FACES, body_input, box_analysis, steel};
use super::{AxisSpec, SimulationStudy, StudyKind};
use crate::simulation::mesher::AnalysisBody;

fn study(value: serde_json::Value) -> SimulationStudy {
    serde_json::from_value(value).expect("a study")
}

/// The Z displacement of the station that moves most along Z.
fn largest_z(stations: &[mitcad_fea::MemberStation]) -> f64 {
    stations
        .iter()
        .map(|s| s.displacement[2])
        .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a })
}

/// A box's surface moved by `offset`, its faces named `F<n>:…`.
fn moved(mut body: AnalysisBody, offset: [f64; 3], feature: usize) -> AnalysisBody {
    for p in &mut body.surface.triangulation.points {
        for k in 0..3 {
            p[k] += offset[k];
        }
    }
    for surface in &mut body.surface.surfaces {
        if let mitcad_tetmesh::FaceSurface::Plane { point, .. } = surface {
            for k in 0..3 {
                point[k] += offset[k];
            }
        }
    }
    body.faces = FACES
        .iter()
        .map(|f| vec![f.replace("F1", &format!("F{feature}")).parse().unwrap()])
        .collect();
    body.edges.clear();
    body
}

#[test]
fn the_file_form_and_the_checks() {
    let value = json!({
        "name": "Frame",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "idealisations": [
            {"body": "F1.b0", "as": "beam", "pinned": true},
            {"body": "F2.b0", "as": "shell", "thickness": 3.0}
        ]
    });
    let frame = study(value.clone());
    assert_eq!(
        frame.idealisations[0].kind,
        Idealisation::Beam {
            pinned: true,
            elements: 10
        }
    );
    assert_eq!(
        frame.idealisations[1].kind,
        Idealisation::Shell { thickness: 3.0 }
    );
    frame.check().expect("a good study");
    let written = serde_json::to_value(&frame).expect("writes");
    assert_eq!(written["idealisations"], value["idealisations"]);
    let mut modal = frame.clone();
    modal.kind = StudyKind::Modal;
    assert_eq!(
        modal.check().unwrap_err(),
        "Frame: beams and shells are for static studies only"
    );
    let mut thin = frame.clone();
    // 0 is a sheet metal body's own thickness (mitcad#4809); less is none.
    thin.idealisations[1].kind = Idealisation::Shell { thickness: -1.0 };
    assert_eq!(
        thin.check().unwrap_err(),
        "Frame: a shell's thickness must be positive"
    );
    let mut twice = frame.clone();
    twice.idealisations[1].body = twice.idealisations[0].body;
    assert_eq!(
        twice.check().unwrap_err(),
        "Frame: a body is made a beam or a shell more than once"
    );
    let mut stranger = frame;
    stranger.bodies.pop();
    assert_eq!(
        stranger.check().unwrap_err(),
        "Frame: a beam or shell is made of a body the study does not analyse"
    );
}

/// A long box is a beam along its length through its centroid, its
/// section the box's cross-section; a cube is no beam.
#[test]
fn a_beam_from_a_long_box() {
    let body = box_analysis([1000.0, 20.0, 40.0], 100.0);
    let beam = beam_shape(&body.surface.triangulation).expect("a beam");
    assert!(
        (beam.axis[0].abs() - 1.0).abs() < 1e-9,
        "axis {:?}",
        beam.axis
    );
    assert!((beam.to - beam.from - 1000.0).abs() < 1e-9);
    for (c, expected) in beam.centre.iter().zip([500.0, 10.0, 20.0]) {
        assert!((c - expected).abs() < 1e-9, "centre {:?}", beam.centre);
    }
    let section = mitcad_fea::section_properties(&beam.section, None, &mitcad_fea::Control::none())
        .expect("a section");
    assert!((section.area - 800.0).abs() < 1e-6, "area {}", section.area);
    let polar = 20.0 * 40f64.powi(3) / 12.0 + 40.0 * 20f64.powi(3) / 12.0;
    assert!((section.i_y + section.i_z - polar).abs() < 1e-6 * polar);
    let cube = box_analysis([100.0, 100.0, 100.0], 100.0);
    assert_eq!(
        beam_shape(&cube.surface.triangulation).unwrap_err(),
        "it is not slender enough to be a beam: its length is less than twice its width"
    );
}

/// A thin box is a shell on its middle plane, its faces paired and its
/// sides thin edges; a cube's mid-surface cannot be found, so it stays
/// solid.
#[test]
fn a_shell_from_a_thin_box() {
    let body = box_analysis([400.0, 400.0, 4.0], 50.0);
    let shell = shell_shape(&body, 4.0, 50.0, None).expect("a shell");
    assert_eq!(shell.pairs.len(), 1);
    assert_eq!(shell.edges.len(), 4);
    for p in &shell.points {
        assert!((p[2] - 2.0).abs() < 1e-9, "a point off the middle: {p:?}");
    }
    // Two triangles refined four times, three quadrilaterals each.
    assert_eq!(shell.quads.len(), 2 * 4usize.pow(4) * 3);
    let cube = box_analysis([100.0, 100.0, 100.0], 50.0);
    assert_eq!(
        stays_solid(&cube, Idealisation::Shell { thickness: 4.0 }, None).as_deref(),
        Some("it has no two faces 4 mm apart")
    );
    assert_eq!(
        stays_solid(&body, Idealisation::Shell { thickness: 4.0 }, None),
        None
    );
    // Without a thickness, only a sheet metal body is a shell (mitcad#4809).
    assert_eq!(
        stays_solid(&body, Idealisation::Shell { thickness: 0.0 }, None).as_deref(),
        Some("it is no sheet metal body, so its shell needs a thickness")
    );
}

/// A cantilever beam body: the tip's deflection as Timoshenko's beam
/// (exact on the member's nodes), the wall's reaction, the bending stress
/// on the body's surface at the wall.
#[test]
fn a_cantilever_beam_body() {
    let frame = study(json!({
        "name": "Arm",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F1:right"], "type": "force", "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}]
    }));
    let body = IdealisedBody {
        name: "Arm".to_owned(),
        material: steel(),
        analysis: box_analysis([1000.0, 20.0, 40.0], 100.0),
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve_structural(
        &frame,
        "key".to_owned(),
        Vec::new(),
        vec![body],
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
    .expect("solves");
    let structural = results.structural.as_ref().expect("beam results");
    let member = &structural.members[0];
    assert_eq!(member.name, "Arm");
    assert_eq!(member.cases[0].len(), 11);
    let section = mitcad_fea::section_properties(
        &mitcad_fea::SectionShape::rectangle(40.0, 20.0),
        None,
        &mitcad_fea::Control::none(),
    )
    .expect("a section");
    let inertia = 20.0 * 40f64.powi(3) / 12.0;
    let g = 210_000.0 / 2.6;
    // The shear area along Z: the 40 mm side's (the rectangle's y here).
    let expected =
        1000.0 * 1e9 / (3.0 * 210_000.0 * inertia) + 1000.0 * 1000.0 / (g * section.shear_areas[0]);
    // The tip: the station that moves most (the member may run either
    // way along the box).
    let tip = largest_z(&member.cases[0]);
    assert!(
        (tip + expected).abs() < 0.005 * expected,
        "tip {tip}, expected {}",
        -expected
    );
    let wall = &results.solution.cases[0].reactions[0];
    assert_eq!(wall.support, "Wall");
    assert!((wall.force[2] - 1000.0).abs() < 1e-6);
    // The surface's largest bending stress, at the wall: M c / I.
    let field = structural.field(0, Quantity::StressComponent(0), 0.0);
    let nominal = 1000.0 * 1000.0 * 20.0 / inertia;
    assert!(
        (field.max - nominal).abs() < 1e-6 * nominal,
        "max {}",
        field.max
    );
    // With the shear force's stress beside it: √(σ² + 3τ²), τ = 1.5 V / A
    // in a rectangle.
    let shear = 1.5 * 1000.0 / 800.0;
    let combined = (nominal * nominal + 3.0 * shear * shear).sqrt();
    let field = structural.field(0, Quantity::VonMises, 0.0);
    assert!(
        (field.max - combined).abs() < 5e-5 * combined,
        "max {}, expected {combined}",
        field.max
    );
    assert_eq!(field.triangles.len(), 12);
    let info: serde_json::Value = serde_json::from_str(&results.mesh_info).unwrap();
    assert_eq!(info["beams_and_shells"]["members"], 1);
}

/// A twisted beam body is colored with its shear stress: a square bar of
/// side a has τ = 4.81 T / a³ at most (Saint-Venant; Timoshenko and Goodier,
/// torsion of a rectangular bar), √3 times that as von Mises stress. It was
/// colored as unloaded.
#[test]
fn a_twisted_beam_body_is_not_unloaded() {
    let shaft = study(json!({
        "name": "Shaft",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Twist", "faces": ["F1:right"], "type": "moment",
                   "axis": {"origin": [500.0, 10.0, 10.0], "direction": [1.0, 0.0, 0.0]},
                   "moment": 200_000.0}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}]
    }));
    let body = IdealisedBody {
        name: "Shaft".to_owned(),
        material: steel(),
        analysis: box_analysis([500.0, 20.0, 20.0], 100.0),
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve_structural(
        &shaft,
        "key".to_owned(),
        Vec::new(),
        vec![body],
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
    .expect("solves");
    let structural = results.structural.as_ref().expect("beam results");
    let expected = 3f64.sqrt() * 4.81 * 200_000.0 / 20f64.powi(3);
    let field = structural.field(0, Quantity::VonMises, 0.0);
    for shown in [field.min, field.max] {
        assert!(
            (shown - expected).abs() < 0.03 * expected,
            "shown {shown}, expected {expected}"
        );
    }
}

/// A thin plate clamped on its edges under pressure, as a shell: its
/// centre's deflection near the plate theory's 0.00126 q a⁴ / D.
#[test]
fn a_clamped_plate_as_a_shell() {
    let plate = study(json!({
        "name": "Lid",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Rim", "faces": ["F1:left", "F1:right", "F1:front", "F1:back"], "type": "fixed"}],
        "loads": [{"name": "Water", "faces": ["F1:top"], "type": "pressure", "pressure": 0.01}],
        "mesh": {"max_size": 25.0},
        "idealisations": [{"body": "F1.b0", "as": "shell", "thickness": 4.0}]
    }));
    let body = IdealisedBody {
        name: "Lid".to_owned(),
        material: steel(),
        analysis: box_analysis([400.0, 400.0, 4.0], 25.0),
        kind: Idealisation::Shell { thickness: 4.0 },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve_structural(
        &plate,
        "key".to_owned(),
        Vec::new(),
        vec![body],
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
    .expect("solves");
    let structural = results.structural.as_ref().expect("shell results");
    let d = 210_000.0 * 64.0 / (12.0 * (1.0 - 0.09));
    let expected = 0.001_265_32 * 0.01 * 400f64.powi(4) / d;
    let largest = structural.shells[0].cases[0].max_displacement;
    assert!(
        (largest - expected).abs() < 0.05 * expected,
        "deflection {largest}, expected {expected}"
    );
    // The pressure pushes the plate down, the rim holds it up.
    let rim = &results.solution.cases[0].reactions[0];
    assert!((rim.force[2] - 0.01 * 400.0 * 400.0).abs() < 1e-6 * 1600.0);
    assert!(structural.shells[0].cases[0].max_von_mises[0] > 0.0);
}

/// A beam body standing on a solid body: joined at the solid's face, it
/// deflects a little more than a beam on a rigid wall.
#[test]
fn a_beam_on_a_solid() {
    let frame = study(json!({
        "name": "Post",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Floor", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F2:right"], "type": "force", "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F2.b0", "as": "beam"}]
    }));
    let base = body_input("Base", [100.0, 40.0, 40.0]);
    let arm = IdealisedBody {
        name: "Arm".to_owned(),
        material: steel(),
        analysis: moved(
            box_analysis([1000.0, 20.0, 20.0], 100.0),
            [100.0, 10.0, 10.0],
            2,
        ),
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve_structural(
        &frame,
        "key".to_owned(),
        vec![base],
        vec![arm],
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
    .expect("solves");
    let structural = results.structural.as_ref().expect("beam results");
    let tip = -largest_z(&structural.members[0].cases[0]);
    let rigid = 1000.0 * 1e9 / (3.0 * 210_000.0 * 20f64.powi(4) / 12.0);
    assert!(
        tip > rigid && tip < 1.1 * rigid,
        "tip {tip}, on a rigid wall {rigid}"
    );
    let floor = &results.solution.cases[0].reactions[0];
    assert!((floor.force[2] - 1000.0).abs() < 1e-6, "{floor:?}");
    assert!(!results.solution.cases[0].displacement.is_empty());
}

/// A post 40 × 40 × 1000 along X, `across` along Y, its faces `F<n>:…`.
fn post(name: &str, across: f64, feature: usize) -> IdealisedBody {
    IdealisedBody {
        name: name.to_owned(),
        material: steel(),
        analysis: moved(
            box_analysis([1000.0, 40.0, 40.0], 100.0),
            [0.0, across, 0.0],
            feature,
        ),
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    }
}

fn solved(
    study: &SimulationStudy,
    solids: Vec<super::problem::BodyInput>,
    idealised: Vec<IdealisedBody>,
) -> mitcad_fea::store::StoredResults {
    solve_structural(
        study,
        "key".to_owned(),
        solids,
        idealised,
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
    .expect("solves")
}

/// The tip of a cantilever post under 500 N across it, `F L³ / 3 E I`, and
/// its shear's thousandth: 3.72 mm.
fn under_half_a_load(tip: f64) {
    let expected = 500.0 * 1e9 / (3.0 * 210_000.0 * 40f64.powi(4) / 12.0);
    assert!(
        (tip.abs() - expected).abs() < 0.005 * expected,
        "tip {tip}, expected {expected}"
    );
}

/// One force of 1000 N on the ends of two posts is 500 N on each, as over
/// two solid bodies.
#[test]
fn one_force_on_two_beams_is_shared() {
    let frame = study(json!({
        "name": "Posts",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left", "F2:left"], "type": "fixed"}],
        "loads": [{"name": "Push", "faces": ["F1:right", "F2:right"], "type": "force",
                   "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}, {"body": "F2.b0", "as": "beam"}]
    }));
    let results = solved(
        &frame,
        Vec::new(),
        vec![post("One", 0.0, 1), post("Two", 500.0, 2)],
    );
    let members = &results.structural.as_ref().expect("beam results").members;
    assert_eq!(members.len(), 2);
    for member in members {
        under_half_a_load(largest_z(&member.cases[0]));
    }
    let wall = &results.solution.cases[0].reactions[0];
    assert!((wall.force[2] - 1000.0).abs() < 1e-6, "{wall:?}");
}

/// A post that the study has in two placements has each face's name twice:
/// both feet are held and each top takes half of the force.
#[test]
fn a_beam_placed_twice_is_held_and_loaded_in_both_placements() {
    let frame = study(json!({
        "name": "Posts",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Push", "faces": ["F1:right"], "type": "force",
                   "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}]
    }));
    let results = solved(
        &frame,
        Vec::new(),
        vec![post("One", 0.0, 1), post("Two", 500.0, 1)],
    );
    for member in &results.structural.as_ref().expect("beam results").members {
        under_half_a_load(largest_z(&member.cases[0]));
    }
    let wall = &results.solution.cases[0].reactions[0];
    assert!((wall.force[2] - 1000.0).abs() < 1e-6, "{wall:?}");
}

/// A force on a beam's end and on a solid body's face of the same size:
/// half on each.
#[test]
fn a_force_on_a_beam_and_a_solid_is_shared() {
    let frame = study(json!({
        "name": "Mixed",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Block", "faces": ["F1:left"], "type": "fixed"},
                     {"name": "Post", "faces": ["F2:left"], "type": "fixed"}],
        "loads": [{"name": "Push", "faces": ["F1:right", "F2:right"], "type": "force",
                   "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F2.b0", "as": "beam"}]
    }));
    let results = solved(
        &frame,
        vec![body_input("Block", [100.0, 40.0, 40.0])],
        vec![post("Post", 500.0, 2)],
    );
    let members = &results.structural.as_ref().expect("beam results").members;
    under_half_a_load(largest_z(&members[0].cases[0]));
    for support in &results.solution.cases[0].reactions {
        assert!((support.force[2] - 500.0).abs() < 1e-5, "{support:?}");
    }
}

/// 600 N over flanges of 100 × 50 and 100 × 10: by their areas, 500 N and
/// 100 N.
#[test]
fn a_force_on_shells_is_shared_by_area() {
    let frame = study(json!({
        "name": "Flanges",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Wide", "faces": ["F1:left"], "type": "fixed"},
                     {"name": "Narrow", "faces": ["F2:left"], "type": "fixed"}],
        "loads": [{"name": "Push", "faces": ["F1:top", "F2:top"], "type": "force",
                   "force": [0.0, 0.0, -600.0]}],
        "mesh": {"max_size": 5.0},
        "idealisations": [{"body": "F1.b0", "as": "shell", "thickness": 1.0},
                          {"body": "F2.b0", "as": "shell", "thickness": 1.0}]
    }));
    let flange = |name: &str, width: f64, across: f64, feature: usize| IdealisedBody {
        name: name.to_owned(),
        material: steel(),
        analysis: moved(
            box_analysis([100.0, width, 1.0], 5.0),
            [0.0, across, 0.0],
            feature,
        ),
        kind: Idealisation::Shell { thickness: 1.0 },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solved(
        &frame,
        Vec::new(),
        vec![
            flange("Wide", 50.0, 0.0, 1),
            flange("Narrow", 10.0, 200.0, 2),
        ],
    );
    let reactions = &results.solution.cases[0].reactions;
    for (name, expected) in [("Wide", 500.0), ("Narrow", 100.0)] {
        let reaction = reactions
            .iter()
            .find(|r| r.support == name)
            .expect("a reaction");
        assert!(
            (reaction.force[2] - expected).abs() < 1e-5,
            "{name}: {reaction:?}"
        );
    }
}

/// A bearing load on a tube's outside presses the half that faces the
/// force, on its inside the half the force points to: told by whether the
/// face looks away from the axis.
#[test]
fn the_outside_of_a_tube_looks_away_from_its_axis() {
    let body = box_analysis([40.0, 20.0, 10.0], 10.0);
    let t = &body.surface.triangulation;
    let axis = |x: f64| AxisSpec {
        origin: [x, 10.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    // The faces left (at x = 0) and right (at x = 40), and the top, square
    // to the axis.
    assert!(faces_away(t, 1, &axis(20.0)));
    assert!(faces_away(t, 0, &axis(20.0)));
    assert!(!faces_away(t, 0, &axis(-30.0)));
    assert!(faces_away(t, 1, &axis(-30.0)));
    assert!(!faces_away(t, 5, &axis(20.0)));
}
