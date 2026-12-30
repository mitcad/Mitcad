// SPDX-License-Identifier: MIT
//! The unfinished features in a program started without `--experimental`
//! (mitcad#7998, `mitcad_model::unfinished`), with the mock kernel: their
//! commands, queries, study kinds and fields are refused in words, and a
//! design that has a loudspeaker study and driver data keeps both through a
//! change, undo, a copy and a save, and shows the study as one that cannot
//! be opened.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::unfinished::UNFINISHED;
use mitcad_model::unfinished::testing::started;
use mitcad_model_api::DocumentApi;

use super::driver_data_7998_tests::{refused, run, woofer};
use super::purchased_items_tests::query;

type Doc = Document<MockKernel>;

/// A woofer with a loudspeaker study and a static one of its body.
fn design() -> String {
    started(true, || {
        let mut doc = woofer();
        let body = doc.bodies()[0].uid;
        run(
            &mut doc,
            json!({"cmd": "add_simulation_study", "kind": "loudspeaker", "name": "Loudspeaker1",
                   "bodies": [body]}),
        );
        run(
            &mut doc,
            json!({"cmd": "add_simulation_study", "kind": "static", "name": "Static1",
                   "bodies": [body]}),
        );
        doc.to_json()
    })
}

fn opened(file: &str) -> Doc {
    let mut doc = Document::from_json(file, MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

/// What the file keeps of the feature: the driver data and the studies.
fn kept(file: &str) -> [Value; 2] {
    let file: Value = serde_json::from_str(file).unwrap();
    let parts = ["loudspeakers", "simulation"].map(|key| file[key].clone());
    assert!(parts.iter().all(|part| !part.is_null()), "{parts:?}");
    parts
}

fn refused_query(doc: &Doc, asked: Value) -> String {
    doc.query(&asked.to_string())
        .expect_err(&asked.to_string())
        .to_string()
}

#[test]
fn a_design_keeps_a_study_this_program_does_not_open() {
    let file = design();
    started(false, || {
        let mut doc = opened(&file);
        assert_eq!(kept(&doc.to_json()), kept(&file));

        // The study is listed by its name and why alone.
        let studies = query(&doc, json!({"query": "simulation_studies"}));
        let row = studies[0].as_object().unwrap();
        let keys: BTreeSet<&str> = row.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            BTreeSet::from(["available", "identity", "name", "why"])
        );
        assert_eq!(row["name"], "Loudspeaker1");
        assert_eq!(row["available"], false);
        let why = row["why"].as_str().unwrap();
        assert!(
            why.contains("cannot be opened in this version of MitCad"),
            "{why}"
        );
        assert_eq!(studies[1]["kind"], "static");

        // Another change, undone and done again.
        let before = doc.to_json();
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Width", "value": 50}),
        );
        assert_eq!(kept(&doc.to_json()), kept(&file));
        doc.undo().unwrap();
        assert_eq!(doc.to_json(), before);
        doc.redo().unwrap();
        // The static study's own changes leave the other alone.
        run(
            &mut doc,
            json!({"cmd": "edit_simulation_study", "name": "Static1", "mesh": {"max_size": 3}}),
        );
        let saved = doc.to_json();
        assert_eq!(kept(&saved)[0], kept(&file)[0]);
        doc.undo().unwrap();
        assert_eq!(kept(&doc.to_json()), kept(&file));

        // Saved, a copy opened and saved again.
        let copy = opened(&saved);
        assert_eq!(kept(&copy.to_json()), kept(&saved));

        // What names it is refused, and nothing changes.
        for step in [
            json!({"cmd": "edit_simulation_study", "name": "Loudspeaker1", "bodies": []}),
            json!({"cmd": "solve_simulation_study", "name": "Loudspeaker1"}),
        ] {
            let error = refused(&mut doc, step);
            assert!(error.contains("Loudspeaker1 cannot be opened"), "{error}");
        }
        let error = refused_query(
            &doc,
            json!({"query": "simulation_check", "study": "Loudspeaker1"}),
        );
        assert!(error.contains("Loudspeaker1 cannot be opened"), "{error}");

        // The script leaves it out and says so.
        let exported = run(&mut doc, json!({"cmd": "export_script"}));
        assert!(
            exported["omitted"]
                .to_string()
                .contains("this version of MitCad cannot open it"),
            "{}",
            exported["omitted"]
        );

        // It can be deleted, and that undone.
        let all = doc.to_json();
        run(
            &mut doc,
            json!({"cmd": "delete_simulation_study", "name": "Loudspeaker1"}),
        );
        let left = query(&doc, json!({"query": "simulation_studies"}));
        assert_eq!(left.as_array().unwrap().len(), 1);
        doc.undo().unwrap();
        assert_eq!(doc.to_json(), all);
    });
    // The same file with the option: the study as it was made.
    started(true, || {
        let studies = query(&opened(&file), json!({"query": "simulation_studies"}));
        assert_eq!(studies[0]["kind"], "loudspeaker");
    });
}

#[test]
fn a_hidden_features_names_are_refused_and_told_by_nothing() {
    let file = design();
    let features = || UNFINISHED.iter().filter(|feature| !feature.own_rule);
    started(false, || {
        let mut doc = opened(&file);
        for name in features().flat_map(|feature| feature.api_commands) {
            let error = refused(&mut doc, json!({"cmd": name}));
            let wanted = format!("{name} is not available in this version of MitCad");
            assert!(error.contains(&wanted), "{error}");
        }
        for name in features().flat_map(|feature| feature.api_queries) {
            let error = refused_query(&doc, json!({"query": name}));
            assert!(error.contains("is not available"), "{error}");
        }
        for kind in features().flat_map(|feature| feature.study_kinds) {
            let error = refused(
                &mut doc,
                json!({"cmd": "add_simulation_study", "kind": kind}),
            );
            assert!(error.contains("is not available"), "{error}");
        }
        for field in features().flat_map(|feature| feature.api_fields) {
            let error = refused(
                &mut doc,
                json!({"cmd": "solve_simulation_study", "name": "Static1", (*field): 1}),
            );
            assert!(error.contains("is not available"), "{error}");
        }
    });
    // An unknown name's refusal lists the known ones: the hidden ones only
    // with the option.
    let unknown = |experimental| {
        started(experimental, || {
            let mut doc = opened(&file);
            [
                refused(&mut doc, json!({"cmd": "no_such_command"})),
                refused_query(&doc, json!({"query": "no_such_query"})),
                refused(
                    &mut doc,
                    json!({"cmd": "add_simulation_study", "kind": "no_such_kind"}),
                ),
            ]
            .concat()
        })
    };
    assert!(!unknown(false).contains("loudspeaker"));
    assert!(unknown(true).contains("loudspeaker"));
}

/// A name written wrong in the list would hide nothing.
#[test]
fn the_list_names_what_the_api_has() {
    let [commands, queries] = started(true, || {
        [
            mitcad_model_api::classes::external_commands(),
            mitcad_model_api::classes::external_queries(),
        ]
    });
    for feature in UNFINISHED {
        for name in feature.api_commands {
            let known = mitcad_model_api::classes::command_class(name);
            assert!(known.is_some(), "{name}");
        }
        for name in feature.api_queries {
            let known = mitcad_model_api::classes::query_class(name);
            assert!(known.is_some(), "{name}");
        }
        started(false, || {
            for name in mitcad_model_api::classes::external_commands() {
                assert!(feature.own_rule || !feature.api_commands.contains(&name));
            }
            for name in mitcad_model_api::classes::external_queries() {
                assert!(feature.own_rule || !feature.api_queries.contains(&name));
            }
        });
    }
    assert!(commands.contains(&"set_driver_data"));
    assert!(queries.contains(&"loudspeaker_box"));
}
