// SPDX-License-Identifier: MIT
//! A study's load cases, forces by geometry, reactions and the mesh before
//! the solve through the api on the mock kernel (mitcad#6149): the cases
//! follow renamed and deleted loads in one undo step, a force into a face
//! turns with the design, and a generated mesh is the solve's until the
//! bodies or the sizes change. The mock kernel's triangles of a box are
//! the box's, so the solves are real; the exact kernel's are the ctest
//! `cli.simulation_loads_6149`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::simulation::LoadSpec;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::{
    DocumentApi, prepare_simulation_mesh, prepare_simulation_mesh_estimate,
    prepare_simulation_solve,
};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was done: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A block 10 mm wide, long and high in a component of its own (its
/// occurrence is returned) and one in the root, whose sides are planes. The
/// study S holds the first by its bottom.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let block = json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
        "corner": [0, 0], "length": 10, "width": 10, "height": 10, "operation": "new_body"}});
    let arm = command(&mut doc, json!({"cmd": "create_component", "name": "Arm"}));
    command(&mut doc, block.clone());
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, block);
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0"],
               "supports": [{"name": "Floor", "faces": ["F1:bottom"], "type": "fixed"}],
               "mesh": {"max_size": 5}}),
    );
    let occurrence = arm["occurrence"].as_str().unwrap().to_owned();
    (doc, occurrence)
}

fn push(name: &str, direction: Value) -> Value {
    json!({"name": name, "faces": ["F1:top"], "type": "force", "force": [100, 0, 0],
           "direction": direction})
}

fn edit(doc: &mut Document<MockKernel>, field: &str, value: Value) {
    let mut request = json!({"cmd": "edit_simulation_study", "name": "S"});
    request[field] = value;
    command(doc, request);
}

fn study(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "simulation_studies"}))[0].clone()
}

fn check(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "simulation_check", "study": "S"}))
}

/// The force the study's first load applies in the design.
fn applied(doc: &Document<MockKernel>) -> [f64; 3] {
    let placed = doc
        .simulation_study_in_design(doc.simulation_study("S").unwrap())
        .into_owned();
    assert!(placed.loads[0].direction.is_none(), "worked out");
    match placed.loads[0].kind {
        LoadSpec::Force { force } => force,
        ref other => panic!("{other:?}"),
    }
}

fn near(actual: [f64; 3], expected: [f64; 3]) {
    assert!(
        mitcad_vec3::distance(actual, expected) < 1e-3,
        "{actual:?} instead of {expected:?}"
    );
}

fn vector(value: &Value) -> [f64; 3] {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"))
}

#[test]
fn the_cases_follow_a_renamed_and_a_deleted_load_in_one_undo_step() {
    let (mut doc, _) = design();
    let wind = json!({"name": "Wind", "faces": ["F1:side1"], "type": "force", "force": [3, 0, 0]});
    let tip = json!({"name": "Tip", "faces": ["F1:top"], "type": "force", "force": [0, 0, -5]});
    edit(&mut doc, "loads", json!([tip, wind]));
    edit(
        &mut doc,
        "load_cases",
        json!([{"name": "Working", "loads": [["Tip", 1.0], ["Wind", 1.0]]},
               {"name": "Limit", "loads": [["Tip", 1.5]]}]),
    );
    let before = study(&doc)["load_cases"].clone();

    let mut end = tip.clone();
    end["name"] = json!("End");
    edit(&mut doc, "loads", json!([end, wind]));
    assert_eq!(
        study(&doc)["load_cases"],
        json!([{"name": "Working", "loads": [["End", 1.0], ["Wind", 1.0]]},
               {"name": "Limit", "loads": [["End", 1.5]]}])
    );
    // One step back: the load and the cases together.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(study(&doc)["loads"][0]["name"], json!("Tip"));
    assert_eq!(study(&doc)["load_cases"], before);

    // The load gone: the case it was alone in has none.
    edit(&mut doc, "loads", json!([wind]));
    assert_eq!(
        study(&doc)["load_cases"],
        json!([{"name": "Working", "loads": [["Wind", 1.0]]}, {"name": "Limit", "loads": []}])
    );
    let answer = check(&doc);
    assert_eq!(answer["ready"], json!(true), "{answer}");
    assert_eq!(
        answer["notes"],
        json!(["load case Limit has no loads"]),
        "{answer}"
    );

    // A load added beside the cases is in none, which the check says.
    edit(&mut doc, "loads", json!([wind, tip]));
    let notes = check(&doc)["notes"].to_string();
    assert!(notes.contains("load Tip is in no load case"), "{notes}");
    // A case that names no load of the study is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "load_cases": [{"name": "Working", "loads": [["Snow", 1.0]]}]}),
    );
    assert!(error.contains("names no load Snow"), "{error}");
}

#[test]
fn a_fatigue_studys_load_cycles_follow_a_renamed_case() {
    let (mut doc, _) = design();
    let tip = json!({"name": "Tip", "faces": ["F1:top"], "type": "force", "force": [0, 0, -5]});
    edit(&mut doc, "loads", json!([tip]));
    edit(
        &mut doc,
        "load_cases",
        json!([{"name": "Working", "loads": [["Tip", 1.0]]}, {"name": "Limit", "loads": [["Tip", 1.5]]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "fatigue", "name": "Life", "fatigue": {"study": "S",
               "events": [{"cycles": 1000, "type": "between", "load_case": "Working", "other": "Limit"},
                          {"cycles": 10, "type": "reversed", "load_case": "Limit"}]}}),
    );
    let events = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "simulation_studies"}))[1]["fatigue"]["events"].clone()
    };
    let before = events(&doc);
    edit(
        &mut doc,
        "load_cases",
        json!([{"name": "Working", "loads": [["Tip", 1.0]]}, {"name": "Extreme", "loads": [["Tip", 1.5]]}]),
    );
    let after = events(&doc);
    assert_eq!(after[0]["load_case"], json!("Working"));
    assert_eq!(after[0]["other"], json!("Extreme"));
    assert_eq!(after[1]["load_case"], json!("Extreme"));
    // One undo step with the study's own edit.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(events(&doc), before);
}

#[test]
fn a_force_into_a_face_turns_with_the_design() {
    let (mut doc, arm) = design();
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    near(applied(&doc), [0.0, 0.0, -100.0]);
    let key = doc.simulation_key("S").unwrap();
    // The component turned about X: its top looks along -Y.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": arm,
               "transform": {"rotation": {"axis": [1, 0, 0], "angle": "90 deg"}}}),
    );
    near(applied(&doc), [0.0, 100.0, 0.0]);
    assert_ne!(doc.simulation_key("S").unwrap(), key, "out of date");
    assert_eq!(check(&doc)["ready"], json!(true));
    // Pulled instead.
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal", "flip": true}))]),
    );
    near(applied(&doc), [0.0, -100.0, 0.0]);
    // The study keeps the choice, not the numbers it gives now.
    assert_eq!(study(&doc)["loads"][0]["force"], json!([100.0, 0.0, 0.0]));

    // Round, the face has no one normal: told by the check, and refused
    // for a load that is made so.
    doc.kernel().surfaces.borrow_mut().insert(
        "F1:top".to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let problems = check(&doc)["problems"].to_string();
    assert!(problems.contains("use a pressure"), "{problems}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "loads": [push("Push", json!({"type": "normal"}))]}),
    );
    assert!(error.contains("use a pressure"), "{error}");
}

#[test]
fn a_force_along_a_picked_face_follows_it_until_it_is_gone() {
    let (mut doc, _) = design();
    let along = |flip: bool| json!({"type": "along", "reference": {"body": "F2.b0", "face": "F2:side1"}, "flip": flip});
    edit(&mut doc, "loads", json!([push("Push", along(false))]));
    near(applied(&doc), [100.0, 0.0, 0.0]);
    edit(&mut doc, "loads", json!([push("Push", along(true))]));
    near(applied(&doc), [-100.0, 0.0, 0.0]);

    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let answer = check(&doc);
    assert_eq!(answer["ready"], json!(false));
    let problem = answer["problems"][0].as_str().unwrap();
    assert!(
        problem.starts_with("load Push: its direction: "),
        "{problem}"
    );
    assert!(
        !problem.contains("F2:"),
        "words, not the name of the face: {problem}"
    );
    // The rest of the study can still be changed.
    edit(&mut doc, "mesh", json!({"max_size": 4}));
}

#[test]
fn the_generated_mesh_is_the_solves_until_the_sizes_change() {
    let (mut doc, _) = design();
    let mesh = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "simulation_mesh", "study": "S", "worst": 1}),
        )
    };
    assert_eq!(mesh(&doc)["meshed"], json!(false));
    // How many elements first: more with smaller ones, and too many for the
    // memory with tiny ones.
    let estimate = |doc: &Document<MockKernel>, size: f64| {
        let request = json!({"study": "S", "mesh": {"max_size": size}});
        prepare_simulation_mesh_estimate(doc, &request.to_string())
            .expect("prepared")
            .run(doc.kernel())
    };
    let (coarse, fine) = (estimate(&doc, 5.0), estimate(&doc, 2.0));
    let count = |answer: &Value| answer["elements"].as_u64().unwrap();
    assert!(
        count(&coarse) > 0 && count(&fine) > 4 * count(&coarse),
        "{coarse} {fine}"
    );
    assert_eq!(coarse["fits"], json!(true));
    assert_eq!(coarse["bodies"][0]["refused"], Value::Null, "{coarse}");
    // The memory's limit follows what the computer has free at the moment of
    // each question, so the two answers are compared without it.
    let without_limit = |mut answer: Value| {
        let limit = answer["memory"]["limit"].take();
        assert!(limit.as_u64().is_some_and(|limit| limit > 0), "{answer}");
        answer
    };
    assert_eq!(
        without_limit(coarse),
        without_limit(query(
            &doc,
            json!({"query": "simulation_mesh_estimate", "study": "S"})
        )),
        "the study's own sizes"
    );

    // Made without a load, on another thread as the application does.
    let job = prepare_simulation_mesh(&doc, r#"{"cmd": "mesh_simulation_study", "name": "S"}"#)
        .expect("prepared");
    let made = std::thread::scope(|scope| scope.spawn(|| job.run()).join().unwrap()).unwrap();
    assert_eq!(made["from_cache"], json!(false));
    let elements = made["elements"].as_u64().unwrap();
    assert!(elements > 0);
    let shown = mesh(&doc);
    assert_eq!(shown["meshed"], json!(true));
    assert_eq!(shown["solved"], json!(false));
    assert_eq!(shown["mesh"]["elements"], json!(elements));
    assert_eq!(shown["worst"][0]["body"], study(&doc)["body_names"][0]);
    let brief = query(
        &doc,
        json!({"query": "simulation_mesh", "study": "S", "brief": true}),
    );
    assert_eq!(brief["mesh"], shown["mesh"]);
    assert_eq!(
        (&brief["meshed"], &brief["points"]),
        (&json!(true), &Value::Null)
    );
    let again = command(
        &mut doc,
        json!({"cmd": "mesh_simulation_study", "name": "S"}),
    );
    assert_eq!(again["from_cache"], json!(true));

    // Two load cases solved on it: a load changes no mesh. The body's
    // meshing time tells that it was not meshed again.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "loads": [push("Push", json!({"type": "normal"}))],
               "load_cases": [{"name": "Working", "loads": [["Push", 1]]},
                              {"name": "Limit", "loads": [["Push", 1.5]]}]}),
    );
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    assert_eq!(solved["mesh"], made_mesh(&made));
    for (case, size) in [(0, 100.0), (1, 150.0)] {
        let case = &solved["cases"][case];
        near(vector(&case["applied"]["force"]), [0.0, 0.0, -size]);
        near(vector(&case["reactions_sum"]["force"]), [0.0, 0.0, size]);
        near(vector(&case["reactions"][0]["force"]), [0.0, 0.0, size]);
    }
    assert_eq!(mesh(&doc)["solved"], json!(true));

    // Other sizes: another mesh. The solved one is out of date.
    edit(&mut doc, "mesh", json!({"max_size": 3}));
    let shown = mesh(&doc);
    assert_eq!(
        (&shown["solved"], &shown["current"]),
        (&json!(true), &json!(false))
    );
    let finer = command(
        &mut doc,
        json!({"cmd": "mesh_simulation_study", "name": "S"}),
    );
    assert_eq!(finer["from_cache"], json!(false));
    assert!(finer["elements"].as_u64().unwrap() > elements);
    let shown = mesh(&doc);
    assert_eq!(
        (&shown["solved"], &shown["current"]),
        (&json!(false), &json!(true))
    );
}

/// A name is no input (mitcad#7419): a renamed study finds its results in
/// the results folder, and so does the solve of its copy; another load is
/// another key.
#[test]
fn a_renamed_and_a_copied_study_find_the_results() {
    let (mut doc, _) = design();
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    let folder = unique_temp_dir("simulation-names");
    let cache = folder.to_string_lossy();
    let solve = |doc: &mut Document<MockKernel>, name: &str| {
        command(
            doc,
            json!({"cmd": "solve_simulation_study", "name": name, "gpu": false, "cache": cache}),
        )
    };
    let results = |doc: &Document<MockKernel>, name: &str| {
        query(
            doc,
            json!({"query": "simulation_results", "study": name, "cache": cache}),
        )
    };
    assert_eq!(solve(&mut doc, "S")["from_cache"], json!(false));
    let key = doc.simulation_key("S").unwrap();

    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S", "new_name": "Holder"}),
    );
    let renamed = results(&doc, "Holder");
    assert_eq!(
        (&renamed["solved"], &renamed["current"]),
        (&json!(true), &json!(true))
    );

    command(
        &mut doc,
        json!({"cmd": "copy_simulation_study", "name": "Holder", "new_name": "Stiffer"}),
    );
    assert_eq!(solve(&mut doc, "Stiffer")["from_cache"], json!(true));

    let mut harder = push("Push", json!({"type": "normal"}));
    harder["force"] = json!([200, 0, 0]);
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Stiffer", "loads": [harder]}),
    );
    assert_ne!(doc.simulation_key("Stiffer").unwrap(), key);
    assert_eq!(results(&doc, "Stiffer")["current"], json!(false));
    assert_eq!(results(&doc, "Holder")["current"], json!(true));
}

/// A plate thinner than its largest element size gets about as many elements
/// as its estimate says (mitcad#7092): its elements are as flat as it is, so
/// their number follows its area. The number known before the meshing says so
/// too (mitcad#7099); the volume alone says far fewer.
#[test]
fn a_thin_plates_estimate_is_near_its_finished_mesh() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
            "corner": [0, 0], "length": 60, "width": 40, "height": 3, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0"],
               "mesh": {"max_size": 5}}),
    );
    let estimate = query(
        &doc,
        json!({"query": "simulation_mesh_estimate", "study": "S"}),
    );
    assert_eq!(estimate["bodies"][0]["refused"], Value::Null, "{estimate}");
    let estimated = estimate["elements"].as_f64().unwrap();
    let job = prepare_simulation_mesh(&doc, r#"{"cmd": "mesh_simulation_study", "name": "S"}"#)
        .expect("prepared");
    let about = job.progress()["about_elements"].as_f64().unwrap();
    let made = job.run().expect("meshed");
    let elements = made["elements"].as_f64().unwrap();
    assert!(
        (estimated / elements - 1.0).abs() < 0.25,
        "{estimated} estimated, {elements} made"
    );
    assert!(
        (about / estimated - 1.0).abs() < 0.25,
        "{about} at first, {estimated} estimated"
    );
    // 0.84 for each regular element of 5 mm in its 7,200 cubic millimeters.
    let by_volume = 0.84 * 7200.0 * 72.0_f64.sqrt() / 125.0;
    assert!(
        by_volume < 0.75 * elements && by_volume < 0.75 * about,
        "{by_volume} by the volume, {about} at first, {elements} made"
    );
}

/// A generated mesh's answer as the solve's answer has it, which also says
/// what a mesh makes less sure in the results: nothing for a good one.
fn made_mesh(made: &Value) -> Value {
    json!({"nodes": made["nodes"], "elements": made["elements"], "bodies": made["bodies"],
           "warnings": []})
}

#[test]
fn a_mesh_too_large_for_the_memory_is_counted_and_not_made() {
    let (doc, _) = design();
    doc.kernel().measures.set(true);
    let tiny = query(
        &doc,
        json!({"query": "simulation_mesh_estimate", "study": "S", "mesh": {"max_size": 0.01}}),
    );
    assert_eq!(tiny["at_least"], json!(true), "{tiny}");
    assert_eq!(tiny["fits"], json!(false), "{tiny}");
    assert!(tiny["elements"].as_f64().unwrap() > 1e9, "{tiny}");
    let memory = &tiny["memory"];
    assert!(
        memory["needed"].as_f64().unwrap() > memory["limit"].as_f64().unwrap(),
        "{tiny}"
    );
}

/// The report a solve writes lists the study's kept probes with the values
/// Save Report… gives them (mitcad#6634): it left them out.
#[test]
fn the_solves_report_lists_the_kept_probes() {
    let (mut doc, _) = design();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "loads": [push("Push", json!({"type": "normal"}))],
               "probes": [{"name": "Middle", "at": [5, 5, 5]}, {"name": "Away", "at": [50, 0, 0]}]}),
    );
    let folder = unique_temp_dir("report-probes");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("report.html").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false, "report": path}),
    );
    let probes = |html: &str| {
        let start = html.find("<h3>Probes</h3>").expect("the probes");
        let end = start + html[start..].find("</table>").expect("their table");
        html[start..end].to_owned()
    };
    let written = probes(&std::fs::read_to_string(&path).unwrap());
    assert!(written.contains("Middle: (5, 5, 5)\u{a0}mm"), "{written}");
    assert!(written.contains("Away: (50, 0, 0)\u{a0}mm") && written.contains("outside the bodies"));
    let saved = query(&doc, json!({"query": "simulation_report", "study": "S"}));
    assert_eq!(written, probes(saved["html"].as_str().unwrap()));
    let _ = std::fs::remove_dir_all(&folder);
}

/// 100 N on 100 mm² of steel that yields at hundreds of MPa: a safety factor
/// over 100, which the field caps and says so (mitcad#6634).
#[test]
fn a_capped_safety_factor_is_that_or_more() {
    let (mut doc, _) = design();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "steel"}),
    );
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    let field = |quantity: &str| {
        query(
            &doc,
            json!({"query": "simulation_field", "study": "S", "quantity": quantity}),
        )
    };
    let safety = field("safety_factor");
    assert_eq!(safety["max"], json!(100.0));
    assert_eq!(safety["or_more"], json!(100.0));
    assert_eq!(field("von_mises")["or_more"], Value::Null);
}

/// Results shown beside are out of date by themselves: T's load is changed
/// after its solve, S's is not (mitcad#6634).
#[test]
fn a_study_beside_says_whether_it_is_current() {
    let (mut doc, _) = design();
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_simulation_study", "name": "S", "new_name": "T"}),
    );
    for name in ["S", "T"] {
        command(
            &mut doc,
            json!({"cmd": "solve_simulation_study", "name": name, "gpu": false}),
        );
    }
    let field = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "simulation_field", "study": "S", "quantity": "von_mises",
                   "beside": {"study": "T"}}),
        )
    };
    assert_eq!(field(&doc)["beside"]["current"], json!(true));
    let mut more = push("Push", json!({"type": "normal"}));
    more["force"] = json!([200, 0, 0]);
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "T", "loads": [more]}),
    );
    let answer = field(&doc);
    assert_eq!(answer["current"], json!(true));
    assert_eq!(answer["beside"]["current"], json!(false));
}

/// The field's shear strain is the engineering one, γ = 2 ε (Timoshenko and
/// Goodier, Theory of Elasticity, chapter 1), a point's the tensor's: the
/// shear stress over twice it is G = E / (2 (1 + ν)) (mitcad#6634).
#[test]
fn a_points_shear_strain_is_half_of_the_shown_one() {
    let (mut doc, _) = design();
    edit(
        &mut doc,
        "loads",
        json!([{"name": "Side", "faces": ["F1:top"], "type": "force", "force": [1000, 0, 0]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    let at = json!([5.0, 5.0, 5.0]);
    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "S", "at": at}),
    );
    let case = &results["probe"]["cases"][0];
    let (stress, strain) = (
        case["stress"][5].as_f64().unwrap(),
        case["strain"][5].as_f64().unwrap(),
    );
    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "S", "quantity": "strain_zx",
               "probes": [{"name": "P1", "at": at}]}),
    );
    let shown = field["probes"][0]["value"].as_f64().unwrap();
    assert!(strain.abs() > 1e-6, "{strain}");
    assert!((shown / strain - 2.0).abs() < 1e-9, "{shown}, {strain}");
    let properties = &doc
        .material(mitcad_model::material::DEFAULT_MATERIAL)
        .unwrap()
        .properties;
    let (youngs, ratio) = (
        properties.youngs_modulus.unwrap(),
        properties.poissons_ratio.unwrap(),
    );
    let shear = youngs / (2.0 * (1.0 + ratio));
    assert!(
        (stress / (2.0 * strain) / shear - 1.0).abs() < 1e-9,
        "{stress}, {strain}"
    );
}

/// Runs a job on another thread, cancels it a moment later and says why it
/// ended, which it does within two seconds.
fn stopped(run: impl FnOnce() -> Result<Value, String> + Send, cancel: impl FnOnce()) -> String {
    use std::time::{Duration, Instant};
    let (ran, waited) = std::thread::scope(|scope| {
        let running = scope.spawn(move || (run(), Instant::now()));
        std::thread::sleep(Duration::from_millis(20));
        let asked = Instant::now();
        cancel();
        let (ran, ended) = running.join().expect("the job's thread");
        (ran, ended.saturating_duration_since(asked))
    });
    assert!(waited < Duration::from_secs(2), "it ended {waited:?} later");
    ran.expect_err("cancelled")
}

/// The triangles of the bodies of a solve and of Generate Mesh are made in
/// the job (mitcad#6426), not when it is prepared: a cancel before them
/// makes none, and one that comes while the kernel makes a body's stops it
/// there.
#[test]
fn a_cancel_stops_the_reading_of_solid_bodies() {
    let (mut doc, _) = design();
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    doc.kernel().mesh_tolerances.borrow_mut().clear();
    let meshing = || {
        prepare_simulation_mesh(&doc, r#"{"cmd": "mesh_simulation_study", "name": "S"}"#)
            .expect("a meshing to run")
    };
    let solve = || {
        prepare_simulation_solve(
            &doc,
            r#"{"cmd": "solve_simulation_study", "name": "S", "gpu": false}"#,
        )
        .expect("a solve to run")
    };
    let cancelled = "S: the analysis was canceled";
    let (mesh, job) = (meshing(), solve());
    assert!(
        doc.kernel().mesh_tolerances.borrow().is_empty(),
        "the bodies were read on the document's thread"
    );
    mesh.cancel();
    assert!(mesh.run().unwrap_err().to_string().ends_with(cancelled));
    job.cancel();
    assert!(job.run().unwrap_err().to_string().ends_with(cancelled));

    // The kernel's triangulation goes on until its monitor is cancelled.
    doc.kernel().meshes_wait_for_cancel.set(true);
    let (mesh, job) = (&meshing(), &solve());
    let said = stopped(|| mesh.run().map_err(|e| e.to_string()), || mesh.cancel());
    assert!(said.ends_with(cancelled), "{said}");
    let said = stopped(|| job.run().map_err(|e| e.to_string()), || job.cancel());
    assert!(said.ends_with(cancelled), "{said}");
}

/// A solve that refines its mesh until it settles, and the mesh sizes edited
/// while it runs (mitcad#7364): it ends with the results of the study it was
/// started on, which are out of date for the study as it is now, and the next
/// solve's are current. What it says of its systems for the log is each
/// mesh, its solver and its device.
#[test]
fn a_solve_started_before_an_edit_is_out_of_date_after_it() {
    let (mut doc, _) = design();
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    edit(
        &mut doc,
        "convergence",
        json!({"tolerance": 0.0001, "max_solves": 2}),
    );
    let request = r#"{"cmd": "solve_simulation_study", "name": "S", "gpu": false}"#;
    let results = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "simulation_results", "study": "S"}))
    };
    let job = prepare_simulation_solve(&doc, request).expect("a solve to run");
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "mesh": {"max_size": 10, "growth": 2}, "convergence": null}),
    );
    job.run().expect("solved as it was started");
    let earlier = results(&doc);
    assert_eq!(earlier["current"], json!(false));
    let systems = job.progress()["systems"].clone();
    let systems: Vec<&str> = systems
        .as_array()
        .expect("told")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let told = |start: &str| systems.iter().filter(|s| s.starts_with(start)).count();
    assert_eq!(told("mesh of "), 2, "{systems:?}");
    assert_eq!(told("direct solver, "), 2, "{systems:?}");

    command(&mut doc, serde_json::from_str(request).unwrap());
    let now = results(&doc);
    assert_eq!(now["current"], json!(true));
    assert!(
        now["mesh"]["elements"].as_u64() < earlier["mesh"]["elements"].as_u64(),
        "{} and {}",
        now["mesh"],
        earlier["mesh"]
    );
}
