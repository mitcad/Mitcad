// SPDX-License-Identifier: MIT
//! A study's load cases, forces by geometry, reactions and the mesh before
//! the solve through the api on the mock kernel (mitcad#6149): the cases
//! follow renamed and deleted loads in one undo step, a force into a face
//! turns with the design, and a generated mesh is the solve's until the
//! bodies or the sizes change. The mock kernel's triangles of a box are
//! the box's, so the solves are real; the exact kernel's are the ctest
//! `cli.simulation_loads_6149`.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::simulation::LoadSpec;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, PreparedSimulation};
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

/// Runs `run` on another thread and reads `progress` until it ends, as the
/// application's status line does but without a pause: each new answer.
fn watched<R: Send, P: PartialEq>(
    run: impl FnOnce() -> R + Send,
    progress: impl Fn() -> P,
) -> (R, Vec<P>) {
    let mut seen: Vec<P> = Vec::new();
    let mut look = || {
        let now = progress();
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    };
    look();
    let answer = std::thread::scope(|scope| {
        let running = scope.spawn(run);
        while !running.is_finished() {
            look();
            std::thread::yield_now();
        }
        running.join().unwrap()
    });
    look();
    (answer, seen)
}

/// The mesher's steps told of the study's one body, in the order they came.
fn steps_told(seen: &[Value], body: &Value) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for meshing in seen.iter().filter(|m| m["step"].is_string()) {
        assert_eq!(&meshing["body"], body, "{meshing}");
        assert_eq!(
            (&meshing["bodies"], &meshing["done"]),
            (&json!(1), &json!(0)),
            "{meshing}"
        );
        let step = meshing["step"].as_str().unwrap();
        if steps.last().is_none_or(|last| last != step) {
            steps.push(step.to_owned());
        }
    }
    steps
}

/// The steps of a meshing in their order: the ones `told` are some of them.
fn in_order(told: &[String]) -> bool {
    let all = [
        "surface",
        "surface_sizing",
        "fill",
        "sizing",
        "refine",
        "improve",
        "fit",
        "smooth",
    ];
    let mut places = told.iter().map(|step| all.iter().position(|s| s == step));
    let mut last = None;
    places.all(|place| {
        let forward = place.is_some() && place > last;
        last = place;
        forward
    })
}

/// A study of one body says what is done to it while it is meshed, by
/// Generate Mesh and by a solve, instead of 0 % until the end (mitcad#6747).
#[test]
fn a_study_of_one_body_tells_how_far_its_meshing_is() {
    let (mut doc, _) = design();
    doc.kernel().measures.set(true);
    edit(&mut doc, "mesh", json!({"max_size": 1.2}));
    let name = study(&doc)["body_names"][0].clone();
    let job = prepare_simulation_mesh(&doc, r#"{"cmd": "mesh_simulation_study", "name": "S"}"#)
        .expect("prepared");
    // Before it runs: at least so many elements, as the estimate says too.
    let first = job.progress();
    assert_eq!(first["body"], Value::Null, "{first}");
    let least = first["least_elements"].as_f64().unwrap();
    let estimate = query(
        &doc,
        json!({"query": "simulation_mesh_estimate", "study": "S"}),
    );
    assert!(
        least > 1000.0 && least <= estimate["elements"].as_f64().unwrap(),
        "{least}, {estimate}"
    );
    let (made, seen) = watched(|| job.run(), || job.progress());
    made.expect("meshed");
    let steps = steps_told(&seen, &name);
    assert!(steps.len() >= 3 && in_order(&steps), "{steps:?}");
    let last = seen.last().unwrap();
    assert_eq!(
        (&last["bodies"], &last["done"], &last["body"]),
        (&json!(1), &json!(1), &Value::Null)
    );
    // The mesh there is: nothing to wait for.
    let again = prepare_simulation_mesh(&doc, r#"{"cmd": "mesh_simulation_study", "name": "S"}"#)
        .expect("prepared");
    assert_eq!(again.progress(), Value::Null);

    // The solve's own meshing, of other sizes.
    edit(&mut doc, "mesh", json!({"max_size": 1.3}));
    edit(
        &mut doc,
        "loads",
        json!([push("Push", json!({"type": "normal"}))]),
    );
    let Ok(PreparedSimulation::Job(job)) = doc.prepare_simulation_solve("S", None) else {
        panic!("a solve to run");
    };
    // Stopped once it is meshed: the solving itself is not looked at.
    let (_, seen) = watched(
        || job.run(),
        || {
            let meshing = job.meshing();
            if meshing.bodies > 0 && meshing.done == meshing.bodies {
                job.cancel();
            }
            meshing
        },
    );
    let mut steps: Vec<_> = seen
        .iter()
        .filter_map(|meshing| meshing.body.as_ref()?.step)
        .collect();
    steps.dedup();
    assert!(steps.len() >= 3 && steps.is_sorted(), "{steps:?}");

    // What the application reads of it, here of a solve stopped before its
    // body was meshed.
    let job = prepare_simulation_solve(
        &doc,
        r#"{"cmd": "solve_simulation_study", "name": "S", "gpu": false}"#,
    )
    .expect("prepared");
    assert_eq!(job.progress()["meshing"], Value::Null);
    job.cancel();
    job.run().expect_err("cancelled");
    assert_eq!(
        job.progress(),
        json!({"stage": "mesh", "fraction": 1.0,
               "meshing": {"bodies": 1, "done": 1, "body": null, "step": null, "round": 0}})
    );
}

/// A generated mesh's answer as the solve's answer has it, which also says
/// what a mesh makes less sure in the results: nothing for a good one.
fn made_mesh(made: &Value) -> Value {
    json!({"nodes": made["nodes"], "elements": made["elements"], "bodies": made["bodies"],
           "warnings": []})
}

#[test]
fn a_study_without_a_mesh_has_none_to_make() {
    let (mut doc, _) = design();
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "name": "Wind",
               "bodies": ["F1.b0"], "airflow": {"speed": 5}}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "mesh_simulation_study", "name": "Wind"}),
    );
    assert!(error.contains("without a mesh"), "{error}");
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
