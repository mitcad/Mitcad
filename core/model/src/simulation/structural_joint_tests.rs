// SPDX-License-Identifier: MIT
//! Beams and shells in a study, the rest of phase 6 (mitcad#4809): a joint
//! of BUILD pins a member's end or holds it rigidly; frictionless
//! supports, moments and remote loads on a beam, a moment on a shell;
//! solid bodies bonded beside a beam; a sheet metal body's shell paired by
//! its sheet metal model and of its own thickness. Each against beam
//! theory, statics, or the same model made the plain way.

use serde_json::json;

use super::SimulationStudy;
use super::mesher::AnalysisBody;
use super::problem::{BodyInput, BodyMesh};
use super::structural::{
    BodyJoint, Connection, Idealisation, IdealisedBody, JointOther, SheetMidSurface, shell_shape,
    shell_thickness, solve_structural,
};
use super::tests::{FACES, block, box_analysis, steel};

fn study(value: serde_json::Value) -> SimulationStudy {
    serde_json::from_value(value).expect("a study")
}

/// A box's surface moved by `offset`, its faces named `F<feature>:…`.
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

fn beam(name: &str, analysis: AnalysisBody) -> IdealisedBody {
    IdealisedBody {
        name: name.to_owned(),
        material: steel(),
        analysis,
        kind: Idealisation::Beam {
            pinned: false,
            elements: 10,
        },
        sheet: None,
        joints: Vec::new(),
    }
}

fn solve(
    study: &SimulationStudy,
    solids: Vec<BodyInput>,
    idealised: Vec<IdealisedBody>,
) -> Result<mitcad_fea::store::StoredResults, String> {
    solve_structural(
        study,
        "key".to_owned(),
        solids,
        idealised,
        String::new(),
        Vec::new(),
        &mitcad_fea::Control::none(),
    )
}

/// An L frame: a column 40 × 40, 1000 high, fixed at its foot, and an arm
/// 1000 long on its top, held up at its far end and loaded down along its
/// top face, joined to the column by a joint of BUILD that is `connection`.
/// The arm's bending moments about both axes at the joint's end and the
/// largest along it.
fn l_frame(connection: Connection) -> ([f64; 2], f64, serde_json::Value) {
    let frame = study(json!({
        "name": "Frame",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [
            {"name": "Foot", "faces": ["F1:bottom"], "type": "fixed"},
            {"name": "Prop", "faces": ["F2:right"], "type": "displacement", "y": 0.0, "z": 0.0}
        ],
        "loads": [{"name": "Load", "faces": ["F2:top"], "type": "force", "force": [0.0, 0.0, -1000.0]}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}, {"body": "F2.b0", "as": "beam"}]
    }));
    let column = beam(
        "Column",
        moved(box_analysis([40.0, 40.0, 1000.0], 100.0), [0.0; 3], 1),
    );
    let mut arm = beam(
        "Arm",
        moved(
            box_analysis([1000.0, 40.0, 40.0], 100.0),
            [40.0, 0.0, 960.0],
            2,
        ),
    );
    arm.joints.push(BodyJoint {
        name: "Arm on Column".to_owned(),
        other: JointOther::Idealised(0),
        connection,
    });
    let results = solve(&frame, Vec::new(), vec![column, arm]).expect("solves");
    let structural = results.structural.as_ref().expect("beam results");
    let member = structural
        .members
        .iter()
        .find(|m| m.name == "Arm")
        .expect("the arm");
    let stations = &member.cases[0];
    // The arm's end at the column: the one nearer x = 0.
    let at_joint = if member.start[0] < member.end[0] {
        &stations[0]
    } else {
        &stations[stations.len() - 1]
    };
    let largest = stations
        .iter()
        .flat_map(|s| s.forces.bending)
        .fold(0.0f64, |a, b| a.max(b.abs()));
    let info: serde_json::Value = serde_json::from_str(&results.mesh_info).expect("json");
    (
        at_joint.forces.bending,
        largest,
        info["beams_and_shells"]["joints"].clone(),
    )
}

/// A pinned joint of BUILD carries no bending moment into the arm's end; a
/// rigid one carries the frame's corner moment; the results list the
/// joint with its connection.
#[test]
fn a_build_joint_pins_or_holds_a_member_end() {
    let (pinned, largest, joints) = l_frame(Connection::Pinned);
    assert!(largest > 0.0);
    for m in pinned {
        assert!(
            m.abs() < 1e-6 * largest,
            "moment {m} at a pinned end, largest {largest}"
        );
    }
    assert_eq!(
        joints,
        json!([{"joint": "Arm on Column", "member": "Arm", "other": "Column", "connection": "pinned"}])
    );
    let (rigid, largest, _) = l_frame(Connection::Rigid);
    let corner = rigid.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    assert!(
        corner > 0.05 * largest,
        "moment {corner} at a rigid corner, largest {largest}"
    );
}

/// A joint of BUILD that lets a member slide is refused in words.
#[test]
fn a_sliding_joint_is_refused() {
    let frame = study(json!({
        "name": "Frame",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "supports": [{"name": "Foot", "faces": ["F1:bottom"], "type": "fixed"}],
        "idealisations": [{"body": "F1.b0", "as": "beam"}, {"body": "F2.b0", "as": "beam"}]
    }));
    let column = beam(
        "Column",
        moved(box_analysis([40.0, 40.0, 1000.0], 100.0), [0.0; 3], 1),
    );
    let mut arm = beam(
        "Arm",
        moved(
            box_analysis([1000.0, 40.0, 40.0], 100.0),
            [40.0, 0.0, 960.0],
            2,
        ),
    );
    arm.joints.push(BodyJoint {
        name: "Carriage".to_owned(),
        other: JointOther::Idealised(0),
        connection: Connection::Sliding,
    });
    let error = solve(&frame, Vec::new(), vec![column, arm]).expect_err("refused");
    assert_eq!(
        error,
        "joint Carriage lets Arm slide on the part it is joined to: a beam is joined rigidly or pinned only"
    );
}

/// A cantilever 1000 long, 20 × 40, fixed at its left end, with the
/// supports and loads given on its right end: the right end's
/// displacement and rotation.
fn cantilever(supports: serde_json::Value, loads: serde_json::Value) -> [f64; 6] {
    let mut all = vec![json!({"name": "Wall", "faces": ["F1:left"], "type": "fixed"})];
    all.extend(supports.as_array().cloned().unwrap_or_default());
    let arm = study(json!({
        "name": "Arm",
        "bodies": [{"body": "F1.b0"}],
        "supports": all,
        "loads": loads,
        "idealisations": [{"body": "F1.b0", "as": "beam"}]
    }));
    let body = beam("Arm", box_analysis([1000.0, 20.0, 40.0], 100.0));
    let results = solve(&arm, Vec::new(), vec![body]).expect("solves");
    let member = &results.structural.as_ref().expect("beam results").members[0];
    let stations = &member.cases[0];
    if member.start[0] > member.end[0] {
        stations[0].displacement
    } else {
        stations[stations.len() - 1].displacement
    }
}

/// A moment on the free end bends the cantilever as beam theory says
/// (M L² / 2 EI, exact on the nodes); a remote force is its force and its
/// moment about the end; a frictionless end face keeps the end square to
/// the member (a guided end: F L³ / 12 EI + F L / κ G A under a force).
#[test]
fn moments_remote_loads_and_a_frictionless_end_on_a_beam() {
    let e = 210_000.0;
    let inertia_y = 20.0 * 40f64.powi(3) / 12.0;
    let m = 100_000.0;
    let bent = cantilever(
        json!([]),
        json!([{"name": "Turn", "faces": ["F1:right"], "type": "moment",
                "axis": {"origin": [1000.0, 10.0, 20.0], "direction": [0.0, 1.0, 0.0]}, "moment": m}]),
    );
    let expected = m * 1000f64.powi(2) / (2.0 * e * inertia_y);
    assert!(
        (bent[2].abs() - expected).abs() < 1e-6 * expected,
        "deflection {}, beam theory {expected}",
        bent[2]
    );
    // A force 100 beyond the end: the force at the end and its moment.
    let remote = cantilever(
        json!([]),
        json!([{"name": "Far", "faces": ["F1:right"], "type": "remote",
                "point": [1100.0, 10.0, 20.0], "force": [0.0, 0.0, -1000.0]}]),
    );
    let both = cantilever(
        json!([]),
        json!([
            {"name": "Force", "faces": ["F1:right"], "type": "force", "force": [0.0, 0.0, -1000.0]},
            {"name": "Turn", "faces": ["F1:right"], "type": "moment",
             "axis": {"origin": [1000.0, 10.0, 20.0], "direction": [0.0, 1.0, 0.0]}, "moment": 100_000.0}
        ]),
    );
    for k in 0..6 {
        assert!(
            (remote[k] - both[k]).abs() < 1e-9 * remote[2].abs(),
            "remote {remote:?}, force and moment {both:?}"
        );
    }
    // The guided end.
    let guided = cantilever(
        json!([{"name": "Guide", "faces": ["F1:right"], "type": "frictionless"}]),
        json!([{"name": "Push", "faces": ["F1:right"], "type": "force", "force": [0.0, 0.0, -1000.0]}]),
    );
    let section = mitcad_fea::section_properties(
        &mitcad_fea::SectionShape::rectangle(40.0, 20.0),
        None,
        &mitcad_fea::Control::none(),
    )
    .expect("a section");
    let g = e / 2.6;
    let expected =
        1000.0 * 1e9 / (12.0 * e * inertia_y) + 1000.0 * 1000.0 / (g * section.shear_areas[0]);
    assert!(
        (guided[2].abs() - expected).abs() < 0.005 * expected,
        "deflection {}, beam theory {expected}",
        guided[2]
    );
    for k in 3..6 {
        assert!(guided[k].abs() < 1e-9, "the guided end turned: {guided:?}");
    }
}

/// A moment on a plate's top face, the plate as a shell clamped at its
/// rim: the rim carries the moment back, and no force.
#[test]
fn a_moment_on_a_shell() {
    let plate = study(json!({
        "name": "Lid",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Rim", "faces": ["F1:left", "F1:right", "F1:front", "F1:back"], "type": "fixed"}],
        "loads": [{"name": "Twist", "faces": ["F1:top"], "type": "moment",
                   "axis": {"origin": [200.0, 200.0, 4.0], "direction": [1.0, 0.0, 0.0]}, "moment": 50_000.0}],
        "mesh": {"max_size": 50.0},
        "idealisations": [{"body": "F1.b0", "as": "shell", "thickness": 4.0}]
    }));
    let body = IdealisedBody {
        name: "Lid".to_owned(),
        material: steel(),
        analysis: box_analysis([400.0, 400.0, 4.0], 50.0),
        kind: Idealisation::Shell { thickness: 4.0 },
        sheet: None,
        joints: Vec::new(),
    };
    let results = solve(&plate, Vec::new(), vec![body]).expect("solves");
    let rim = &results.solution.cases[0].reactions[0];
    assert!(
        (rim.moment[0] + 50_000.0).abs() < 1e-6 * 50_000.0,
        "{rim:?}"
    );
    for k in 0..3 {
        assert!(rim.force[k].abs() < 1e-6, "{rim:?}");
    }
}

/// A box's solid body, `n` cells, moved by `offset`, its faces named
/// `F<feature>:…`.
fn solid(name: &str, size: [f64; 3], n: [usize; 3], offset: [f64; 3], feature: usize) -> BodyInput {
    let mut mesh = block(size, n);
    for p in &mut mesh.nodes {
        for k in 0..3 {
            p[k] += offset[k];
        }
    }
    BodyInput {
        name: name.to_owned(),
        material: steel(),
        mesh: BodyMesh {
            mesh,
            faces: FACES
                .iter()
                .map(|f| f.replace("F1", &format!("F{feature}")).parse().unwrap())
                .collect(),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    }
}

/// A beam standing out of a solid base 200 long: the base whole, or two
/// halves bonded where they meet; the beam's tip deflection.
fn bonded_base(halves: bool, bonded: bool) -> Result<f64, String> {
    let (solids, contacts, bodies) = if halves {
        (
            vec![
                solid("Base", [100.0, 40.0, 40.0], [2, 1, 1], [0.0; 3], 1),
                solid(
                    "Block",
                    [100.0, 40.0, 40.0],
                    [2, 1, 1],
                    [100.0, 0.0, 0.0],
                    2,
                ),
            ],
            json!([{"name": "Middle", "sides": [["F1:right"], ["F2:left"]]}]),
            json!([{"body": "F1.b0"}, {"body": "F2.b0"}, {"body": "F3.b0"}]),
        )
    } else {
        (
            vec![solid("Base", [200.0, 40.0, 40.0], [4, 1, 1], [0.0; 3], 1)],
            json!([]),
            json!([{"body": "F1.b0"}, {"body": "F3.b0"}]),
        )
    };
    let frame = study(json!({
        "name": "Post",
        "bodies": bodies,
        "supports": [{"name": "Floor", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F3:right"], "type": "force", "force": [0.0, 0.0, -1000.0]}],
        "contacts": if bonded { contacts } else { json!([]) },
        "idealisations": [{"body": "F3.b0", "as": "beam"}]
    }));
    let arm = beam(
        "Arm",
        moved(
            box_analysis([1000.0, 20.0, 20.0], 100.0),
            [200.0, 10.0, 10.0],
            3,
        ),
    );
    let results = solve(&frame, solids, vec![arm])?;
    let member = &results.structural.as_ref().expect("beam results").members[0];
    Ok(member.cases[0]
        .iter()
        .map(|s| s.displacement[2].abs())
        .fold(0.0, f64::max))
}

/// Solid bodies bonded beside a beam (mitcad#4809): two halves of a base
/// bonded where their meshes match carry the beam as the whole base does;
/// without the contact the outer half is held by nothing, refused in
/// words.
#[test]
fn bonded_solids_beside_a_beam() {
    let whole = bonded_base(false, true).expect("the whole base solves");
    let halves = bonded_base(true, true).expect("the bonded halves solve");
    assert!(
        (halves - whole).abs() < 1e-6 * whole,
        "halves {halves}, whole {whole}"
    );
    let loose = bonded_base(true, false).expect_err("a loose half is refused");
    assert!(loose.contains("is held by no support"), "{loose}");
}

/// A sheet metal body's shell (mitcad#4809): its faces paired on its
/// sheet metal model's panel, its thickness its Sheet Rules'; faces that
/// lie on no panel of the model are not paired, and a thickness other than
/// the sheet's is refused in words.
#[test]
fn a_shell_from_the_sheet_metal_model() {
    let body = box_analysis([400.0, 400.0, 4.0], 50.0);
    let sheet = SheetMidSurface {
        thickness: 4.0,
        panels: vec![([0.0, 0.0, 4.0], [0.0, 0.0, 1.0])],
        bends: Vec::new(),
    };
    assert_eq!(shell_thickness(0.0, Some(&sheet)), Ok(4.0));
    assert_eq!(
        shell_thickness(3.0, Some(&sheet)),
        Err(
            "its Sheet Rules make it 4 mm thick: leave the shell's thickness out to take it"
                .to_owned()
        )
    );
    let shell = shell_shape(&body, 4.0, 50.0, Some(&sheet)).expect("a shell");
    assert_eq!(shell.pairs.len(), 1);
    for p in &shell.points {
        assert!((p[2] - 2.0).abs() < 1e-9, "a point off the middle: {p:?}");
    }
    let elsewhere = SheetMidSurface {
        panels: vec![([0.0, 0.0, 100.0], [1.0, 0.0, 0.0])],
        ..sheet
    };
    assert_eq!(
        shell_shape(&body, 4.0, 50.0, Some(&elsewhere)).unwrap_err(),
        "it has no two faces 4 mm apart"
    );
}
