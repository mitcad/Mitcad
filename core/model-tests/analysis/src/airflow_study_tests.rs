// SPDX-License-Identifier: MIT
//! Airflow studies through the api on the mock kernel (mitcad#6076), whose
//! triangles of a box are the box's: a 20 mm cube on 8.3 cells in a slow,
//! sticky wind (a Reynolds number of 67, the fewest cells that a checked
//! drag there takes), solved on the CPU. The exact
//! kernel's surfaces are the ctest `cli.simulation_airflow`; the solver's
//! own numbers `core.flow`.

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::{DocumentApi, prepare_simulation_solve};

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

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// The cube and its study, the wind along the design's Y.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 20, "width": 20, "height": 20, "operation": "new_body"}}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"],
               "airflow": {"direction": [0, 3, 0], "speed": 1, "cell_size": 2.4,
                           "fluid": {"density": 1.2, "viscosity": 3.6e-4}}}),
    );
    assert_eq!(added["name"], json!("ExternalFlow1"));
    doc
}

fn close(value: &Value, expected: f64, share: f64) {
    let value = value.as_f64().unwrap_or(f64::NAN);
    assert!(
        (value - expected).abs() <= share * expected.abs(),
        "{value} for {expected}"
    );
}

fn floats(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

#[test]
fn a_cube_in_a_wind_is_estimated_solved_and_drawn() {
    let mut doc = design();
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["kind"], json!("airflow"));
    assert_eq!(studies[0]["airflow"]["temperature"], json!(15.0));
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "ExternalFlow1"}),
    );
    assert_eq!(check["ready"], json!(true), "{check}");

    let estimate = query(
        &doc,
        json!({"query": "simulation_airflow_estimate", "study": "ExternalFlow1", "gpu": false}),
    );
    close(&estimate["reynolds"], 200.0 / 3.0, 1e-9);
    close(&estimate["frontal_area"], 400.0, 1e-3);
    close(&estimate["cells_across"], 25.0 / 3.0, 1e-9);
    assert_eq!(estimate["checked"], json!(true));
    assert_eq!(estimate["warning"], Value::Null);
    assert_eq!(estimate["device"], json!("CPU"));
    assert!(estimate["memory"].as_u64().unwrap() > estimate["cells"].as_u64().unwrap() * 100);

    // Another wind is estimated without the study taking it.
    let other = query(
        &doc,
        json!({"query": "simulation_airflow_estimate", "study": "ExternalFlow1", "gpu": false,
               "airflow": {"speed": 2, "cell_size": 1, "fluid": {"density": 1.2, "viscosity": 2.5e-4}}}),
    );
    close(&other["reynolds"], 192.0, 1e-9);
    close(&other["cells_across"], 20.0, 1e-9);
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["airflow"]["speed"], json!(1.0));

    // Nothing to show before it is solved.
    for picture in [
        "simulation_results",
        "simulation_flow_lines",
        "simulation_vortices",
    ] {
        let answer = query(&doc, json!({"query": picture, "study": "ExternalFlow1"}));
        assert_eq!(answer["solved"], json!(false), "{picture}");
    }

    let folder = unique_temp_dir("airflow-study");
    let cache = folder.join("results").to_string_lossy().into_owned();
    let vtk = folder.join("flow.vtm").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1",
               "probes": [{"name": "Ahead", "at": [10, -15, 10]}]}),
    );
    let report = folder.join("report.html").to_string_lossy().into_owned();
    std::fs::create_dir_all(&folder).unwrap();
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1", "gpu": false,
               "cache": cache, "vtk": vtk, "report": report}),
    );
    assert_eq!(solved["analysis"], json!("airflow"));
    assert_eq!(solved["from_cache"], json!(false));
    assert_eq!(solved["vtk_files"].as_array().unwrap().len(), 6);
    assert!(std::fs::metadata(&vtk).unwrap().len() > 100);
    let html = std::fs::read_to_string(&report).unwrap();
    assert!(html.contains("Drag coefficient") && html.contains("one density"));
    // The study's kept probe (mitcad#6634).
    assert!(html.contains("<h3>Probes</h3>") && html.contains("Ahead"));
    // Said wherever the numbers go: the solve's answer, the report, the file
    // for other programs and the results' query.
    let experimental = "MitCad Simulate is experimental: its results can be wrong.";
    let says = |answer: &Value| {
        answer["experimental"] == json!(true)
            && answer["experimental_notice"]
                .as_str()
                .is_some_and(|text| text.starts_with(experimental))
    };
    assert!(says(&solved), "{solved}");
    assert!(html.contains(experimental));
    assert!(
        std::fs::read_to_string(&vtk)
            .unwrap()
            .contains(experimental)
    );

    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "ExternalFlow1", "at": [10, -15, 10]}),
    );
    assert_eq!(results["current"], json!(true));
    assert!(says(&results));
    let flow = &results["airflow"];
    // The drag is its coefficient on the cube's face (0.24 mN). At a Reynolds
    // number of 96 a cube face on has 1.47 (Haider and Levenspiel 1989, their
    // fit for its sphericity of 0.806, on its face). A program written beside
    // this one finds 1.44 with 10 cells across on one even grid, 2 % under it.
    // The study solves in four boxes of cells instead: 8 % are allowed for
    // them, as the sphere in `core.flow` has, 4 % for the walls of the tunnel
    // and 1 % for the windows the drag is averaged over; 15 % in all. Half the
    // drag, which passed before, does not.
    let coefficient = flow["drag_coefficient"].as_f64().unwrap();
    assert!((1.25..1.70).contains(&coefficient), "{coefficient}");
    close(&flow["drag"], coefficient * 0.6 * 400e-6, 1e-3);
    close(&flow["force"][1], flow["drag"].as_f64().unwrap(), 1e-9);
    assert!(flow["lift_coefficient"].as_f64().unwrap().abs() < 0.05);
    assert_eq!(flow["settled"], json!(true));
    assert_eq!(flow["device"], json!("CPU"));
    assert_eq!(flow["limits"].as_array().unwrap().len(), 9);
    // The largest force across the wind at a moment is told beside the means.
    let across = flow["largest_across"].as_f64().unwrap();
    let mean = flow["lift"]
        .as_f64()
        .unwrap()
        .hypot(flow["side"].as_f64().unwrap());
    assert!(across >= mean * (1.0 - 1e-9) && across < flow["drag"].as_f64().unwrap());
    assert!(html.contains("External Flow: the drag") && !names_air(&html));
    assert!(html.contains("Mean lift") && html.contains("Largest force across the flow"));
    assert_eq!(
        floats(&flow["history"]["time"]).len(),
        floats(&flow["history"]["drag"]).len()
    );
    // Ahead of the cube the air slows down and its pressure rises.
    let probe = &results["probe"];
    assert!(probe["air_speed"].as_f64().unwrap() < 1.0);
    assert!(probe["pressure"].as_f64().unwrap() > 0.0);

    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "ExternalFlow1",
               "quantity": "pressure_coefficient",
               "section": {"normal": [0, 0, 1]},
               "probes": [{"name": "Ahead", "at": [10, -15, 10]},
                          {"name": "Inside", "at": [10, 10, 10]}]}),
    );
    let points = floats(&field["points"]);
    assert_eq!(points.len(), 3 * floats(&field["values"]).len());
    assert!(field["max"].as_f64().unwrap() > 0.8);
    assert!(field["min"].as_f64().unwrap() < 0.0);
    assert_eq!(field["unresolved"], json!(0));
    let from = field["section"]["from_triangle"].as_u64().unwrap();
    let cut = field["section"]["cut_triangles"].as_u64().unwrap();
    // The box of 4.8 mm cells around the cube and its near wake is 20 by 12
    // of them, 480 triangles, less those over the cube.
    assert!((352..480).contains(&cut), "{cut}");
    assert_eq!(
        field["triangles"].as_array().unwrap().len() as u64,
        3 * (from + cut)
    );
    assert!(field["probes"][0]["value"].as_f64().unwrap() > 0.0);
    assert_eq!(field["probes"][1]["value"], Value::Null);

    let lines = query(
        &doc,
        json!({"query": "simulation_flow_lines", "study": "ExternalFlow1", "count": 12}),
    );
    let lines = lines["lines"].as_array().unwrap();
    assert!(lines.len() >= 10);
    let first = floats(&lines[0]["points"]);
    assert_eq!(first.len(), 3 * floats(&lines[0]["speeds"]).len());
    // Down the wind, along Y.
    assert!(first[first.len() - 2] > first[1] + 20.0);

    let vortices = query(
        &doc,
        json!({"query": "simulation_vortices", "study": "ExternalFlow1", "strength": 0.25}),
    );
    assert!(!vortices["triangles"].as_array().unwrap().is_empty());

    // The solve of the same study in another design takes the results from the
    // folder, which has no results of its own before (mitcad#7414).
    let mut other = design();
    let results = json!({"query": "simulation_results", "study": "ExternalFlow1", "cache": cache});
    assert_eq!(query(&other, results.clone())["solved"], json!(false));
    let taken = command(
        &mut other,
        json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1", "gpu": false,
               "cache": cache}),
    );
    assert_eq!(taken["from_cache"], json!(true));
    let read = query(&other, results);
    assert_eq!(read["solved"], json!(true));
    assert_eq!(read["airflow"]["drag"], flow["drag"]);
    let size = query(&other, json!({"query": "simulation_cache", "cache": cache}));
    assert_eq!(size["files"], json!(1), "{size}");
    assert!(size["bytes"].as_u64().unwrap() > 1000, "{size}");

    // A faster wind makes them out of date.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1",
               "airflow": {"direction": [0, 1, 0], "speed": 2, "cell_size": 2.4,
                           "fluid": {"density": 1.2, "viscosity": 3.6e-4}}}),
    );
    let old = query(
        &doc,
        json!({"query": "simulation_results", "study": "ExternalFlow1"}),
    );
    assert_eq!(old["current"], json!(false));
}

/// A design stored before the study was called External Flow
/// (mitcad#7164), its study under the default name of then, opens with it
/// and its results are current; the next study takes the new name.
#[test]
fn a_stored_airflow1_keeps_its_name_and_its_results() {
    let folder = unique_temp_dir("airflow-stored");
    std::fs::create_dir_all(&folder).unwrap();
    let cache = folder.join("results").to_string_lossy().into_owned();
    let path = folder.join("stored.mitcad");
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1", "new_name": "Airflow1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Airflow1", "gpu": false, "cache": cache}),
    );
    doc.save_file(&path, FileFormat::Single).unwrap();

    let mut opened = Document::load_design(&path, MockKernel::default()).unwrap();
    opened.recompute();
    let studies = query(&opened, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["name"], json!("Airflow1"));
    assert_eq!(studies[0]["kind"], json!("airflow"));
    assert_eq!(studies[0]["airflow"]["cell_size"], json!(2.4));
    let results = query(
        &opened,
        json!({"query": "simulation_results", "study": "Airflow1", "cache": cache}),
    );
    assert_eq!(results["solved"], json!(true), "{results}");
    assert_eq!(results["current"], json!(true));
    assert_eq!(results["analysis"], json!("airflow"));
    let added = command(
        &mut opened,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"]}),
    );
    assert_eq!(added["name"], json!("ExternalFlow1"));
}

/// A study made again under the name of a deleted one has none of its results
/// before Solve, not in the session and not from the results folder, also when
/// the deleted one's solve ends only then; Undo brings them back with their
/// study (mitcad#7414).
#[test]
fn a_study_made_again_starts_without_the_deleted_ones_results() {
    let mut doc = design();
    let cache = unique_temp_dir("airflow-again").join("results");
    let cache = cache.to_string_lossy().into_owned();
    let solve = json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1", "gpu": false,
                       "cache": cache});
    let add = |speed: f64| {
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"],
               "airflow": {"direction": [0, 3, 0], "speed": speed, "cell_size": 2.4,
                           "fluid": {"density": 1.2, "viscosity": 3.6e-4}}})
    };
    let delete = json!({"cmd": "delete_simulation_study", "name": "ExternalFlow1"});
    let nothing = |doc: &Document<MockKernel>| {
        for request in [
            json!({"query": "simulation_results", "study": "ExternalFlow1"}),
            json!({"query": "simulation_results", "study": "ExternalFlow1", "cache": cache}),
            json!({"query": "simulation_field", "study": "ExternalFlow1"}),
            json!({"query": "simulation_flow_lines", "study": "ExternalFlow1"}),
        ] {
            assert_eq!(
                query(doc, request.clone())["solved"],
                json!(false),
                "{request}"
            );
        }
        let study = query(doc, json!({"query": "simulation_studies"}))[0].clone();
        assert!(study.get("airflow_results").is_none(), "{study}");
        study["identity"].clone()
    };
    let first = nothing(&doc);

    // Deleted while it is solved; the next study takes the same name.
    let late = prepare_simulation_solve(&doc, &solve.to_string()).expect("a job");
    command(&mut doc, delete.clone());
    assert_eq!(command(&mut doc, add(1.0))["name"], json!("ExternalFlow1"));
    late.run().expect("solved");
    assert_ne!(nothing(&doc), first);

    // Its own Solve takes the same flow's results from the folder.
    assert_eq!(command(&mut doc, solve)["from_cache"], json!(true));
    let row = query(&doc, json!({"query": "simulation_studies"}))[0].clone();
    assert_eq!(row["airflow_results"]["current"], json!(true), "{row}");

    // A copy of it waits for its own Solve too.
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_simulation_study", "name": "ExternalFlow1"}),
    );
    let copied = query(
        &doc,
        json!({"query": "simulation_results", "study": copy["name"], "cache": cache}),
    );
    assert_eq!(copied["solved"], json!(false));
    command(&mut doc, json!({"cmd": "undo"}));

    // Another flow under the name: neither of them.
    command(&mut doc, delete);
    command(&mut doc, add(2.0));
    nothing(&doc);

    // Back to the first study, with what its late solve left it.
    for _ in 0..4 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    let study = query(&doc, json!({"query": "simulation_studies"}))[0].clone();
    assert_eq!(study["identity"], first);
    assert_eq!(study["airflow_results"]["current"], json!(true), "{study}");
    // And forward to the second flow's.
    for _ in 0..4 {
        command(&mut doc, json!({"cmd": "redo"}));
    }
    nothing(&doc);
}

/// Whether a text has the word wind or airflow.
fn names_air(text: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|word| word == "wind" || word == "airflow")
}

/// No text of the study's answers and report calls its flow a wind or the
/// study an airflow, with water as with air (mitcad#7164).
#[test]
fn the_words_fit_any_fluid() {
    let mut doc = design();
    for fluid in [
        json!("air"),
        json!("water"),
        json!({"density": 900, "viscosity": 0.1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1",
                   "airflow": {"speed": 2, "ground": 50, "fluid": fluid}}),
        );
        let estimate = query(
            &doc,
            json!({"query": "simulation_airflow_estimate", "study": "ExternalFlow1", "gpu": false}),
        );
        let limits = estimate["limits"].as_array().unwrap();
        assert_eq!(limits.len(), 9);
        for limit in limits {
            assert!(!names_air(limit.as_str().unwrap()), "{limit}");
        }
    }
    // What it does not solve is said plainly.
    let limits = query(
        &doc,
        json!({"query": "simulation_airflow_estimate", "study": "ExternalFlow1", "gpu": false}),
    )["limits"]
        .to_string();
    assert!(limits.contains("inside a pipe") && limits.contains("water surface"));
    // Each refusal of the set-up, and of a solve that is too fast.
    for wrong in [
        json!({"direction": [0, 0, 0]}),
        json!({"speed": 0}),
        json!({"ground": -1}),
    ] {
        let said = refused(
            &mut doc,
            json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1", "airflow": wrong}),
        );
        assert!(!names_air(&said), "{said}");
    }
    for wrong in [
        json!({"speed": 200}),
        json!({"ground": 50, "direction": [0, 0, 1]}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1", "airflow": wrong}),
        );
        let said = query_error(
            &doc,
            json!({"query": "simulation_airflow_estimate", "study": "ExternalFlow1", "gpu": false}),
        );
        assert!(!names_air(&said), "{said}");
    }
}

#[test]
fn what_an_airflow_does_not_take_is_refused_in_words() {
    let mut doc = design();
    let said = refused(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Plain", "bodies": ["F1.b0"],
               "airflow": {"speed": 5}}),
    );
    assert!(
        said.contains("only an external flow study takes an incoming flow"),
        "{said}"
    );
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1", "load_case": "Service"}),
    );
    assert!(said.contains("no load cases"), "{said}");
    let said = query_error(
        &doc,
        json!({"query": "simulation_field", "study": "ExternalFlow1", "quantity": "von_mises"}),
    );
    assert!(said.contains("no quantity"), "{said}");
    let said = query_error(
        &doc,
        json!({"query": "simulation_flow_lines", "study": "ExternalFlow1", "count": 0}),
    );
    assert!(said.contains("from 1 to 2000"), "{said}");
    // Too fast for air of one density: the check says so, and the solve.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1", "airflow": {"speed": 200}}),
    );
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "ExternalFlow1"}),
    );
    assert_eq!(check["ready"], json!(false));
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1"}),
    );
    assert!(said.contains("one density"), "{said}");
    // Another kind of study drops the wind.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "ExternalFlow1", "kind": "static"}),
    );
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert!(studies[0].get("airflow").is_none());
    let said = query_error(
        &doc,
        json!({"query": "simulation_vortices", "study": "ExternalFlow1"}),
    );
    assert!(said.contains("not an external flow study"), "{said}");
}

#[test]
fn a_prepared_solve_runs_beside_the_document_and_stops() {
    let doc = design();
    let request = r#"{"cmd": "solve_simulation_study", "name": "ExternalFlow1", "gpu": false}"#;
    let solve = prepare_simulation_solve(&doc, request).expect("a job");
    assert_eq!(solve.progress()["fraction"], json!(0.0));
    solve.cancel();
    let said = match solve.run() {
        Ok(answer) => panic!("not cancelled: {answer}"),
        Err(e) => e.to_string(),
    };
    assert!(said.contains("canceled"), "{said}");
    let answer = query(
        &doc,
        json!({"query": "simulation_results", "study": "ExternalFlow1"}),
    );
    assert_eq!(answer["solved"], json!(false));
}

/// A cancel from another thread, at whatever time it comes, ends the job
/// within two seconds (mitcad#6426), and a solve stopped with the flow so
/// far writes no results file: it is solved again next time.
#[test]
fn a_solve_cancelled_at_any_time_ends_within_two_seconds_unwritten() {
    use std::time::{Duration, Instant};

    use mitcad_model::PreparedAirflow;
    use mitcad_model::simulation::cache::ResultsFolder;

    let doc = design();
    let root = unique_temp_dir("airflow-cancel");
    let folder = ResultsFolder::new(root.join("results"));
    for delay in [0, 5, 40, 150] {
        // A solve that ended on its own before its cancel leaves current
        // results: nothing more to cancel.
        let PreparedAirflow::Job(mut job) = doc
            .prepare_airflow_solve("ExternalFlow1", Some(&folder))
            .expect("a job")
        else {
            break;
        };
        job.set_gpu(false);
        let job = &*job;
        let (ran, waited) = std::thread::scope(|scope| {
            let running = scope.spawn(move || {
                let ran = job.run();
                (ran, Instant::now())
            });
            std::thread::sleep(Duration::from_millis(delay));
            let asked = Instant::now();
            job.cancel();
            let (ran, ended) = running.join().expect("the job's thread");
            (ran, ended.saturating_duration_since(asked))
        });
        assert!(
            waited < Duration::from_secs(2),
            "cancelled after {delay} ms, it ended {waited:?} later"
        );
        match ran {
            Err(said) => assert!(said.contains("canceled"), "{said}"),
            Ok(report) if report.results.ended.as_str() == "stopped" => {
                assert!(report.file.is_none(), "a stopped solve was written");
            }
            // Ended on its own as the cancel came: written or not.
            Ok(_) => {}
        }
    }
}

/// The bodies' triangles are made in the job (mitcad#6426), not when it is
/// prepared: a cancel before them makes none, and one that comes while the
/// kernel makes a body's stops it there.
#[test]
fn a_cancel_stops_the_reading_of_the_bodies() {
    use std::time::{Duration, Instant};

    use mitcad_model::PreparedAirflow;

    let job_of = |doc: &Document<MockKernel>| {
        doc.kernel().mesh_tolerances.borrow_mut().clear();
        let PreparedAirflow::Job(mut job) = doc
            .prepare_airflow_solve("ExternalFlow1", None)
            .expect("a job")
        else {
            panic!("no results were there");
        };
        job.set_gpu(false);
        assert!(
            doc.kernel().mesh_tolerances.borrow().is_empty(),
            "the bodies were read on the document's thread"
        );
        job
    };
    let doc = design();
    let job = job_of(&doc);
    job.cancel();
    let said = job.run().expect_err("cancelled before it ran");
    assert_eq!(said, "ExternalFlow1: the analysis was canceled");

    // The kernel's triangulation goes on until its monitor is cancelled.
    doc.kernel().meshes_wait_for_cancel.set(true);
    let job = job_of(&doc);
    let job = &*job;
    let (ran, waited) = std::thread::scope(|scope| {
        let running = scope.spawn(move || (job.run().map(|_| ()), Instant::now()));
        std::thread::sleep(Duration::from_millis(20));
        let asked = Instant::now();
        job.cancel();
        let (ran, ended) = running.join().expect("the job's thread");
        (ran, ended.saturating_duration_since(asked))
    });
    assert_eq!(
        ran,
        Err("ExternalFlow1: the analysis was canceled".to_owned())
    );
    assert!(waited < Duration::from_secs(2), "it ended {waited:?} later");
}
