// SPDX-License-Identifier: MIT
//! Haas mills on the classic control (mitcad#2901, GitHub
//! mitcad/Mitcad#814) on the mock kernel: the controller is offered with
//! the other milling dialects, MitCad's example machine (a Mini Mill on
//! the classic control) is listed with the libraries' machines, copied
//! into a design and edited there, and a setup on it posts with its
//! controller unless the setup chooses another: a program between `%`
//! lines with its program number, tool changes with length offsets, arcs,
//! drilling as canned cycles, every number with its decimal point, feeds
//! per minute without a feed mode code, and no rapid across in X and Y
//! together.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The example machine's id.
const MINI_MILL: &str = "haas-mini-mill-pre-ngc";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The example machines `cam_library` lists.
fn examples(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_library"}))["machines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["library"] == json!("examples"))
        .cloned()
        .collect()
}

/// A 40 x 30 block 10 high; the example machine copied in, with a 10 mm
/// flat end mill (1) and a 6.8 mm drill (2) added to its tools; a setup on
/// it with canned cycles, an outside contour of the block and two holes
/// across from each other in X and Y. With the drilling's id.
fn on_the_mini_mill() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "cam_machine_from_library", "library": "examples", "id": MINI_MILL}),
    );
    assert_eq!(copied["machine"], json!(MINI_MILL), "{copied}");
    for tool in [
        json!({"number": 1, "name": "10 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 10,
               "flute_length": 22, "length": 35,
               "cutting": {"spindle_rpm": 5000, "feed": 1200, "plunge_feed": 300}}),
        json!({"number": 2, "name": "6.8 mm drill", "shape": {"kind": "drill", "point_angle": 118},
               "diameter": 6.8, "flute_length": 40, "length": 60,
               "cutting": {"spindle_rpm": 2000, "feed": 200, "plunge_feed": 150}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_put", "machine": MINI_MILL, "tool": tool}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": MINI_MILL,
               "stock": {"kind": "around_bodies", "top": 1},
               "post": {"canned_cycles": true}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"kind": {"type": "contour", "side": "outside"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
                "depths": {"bottom": -11}}}),
    );
    let drill = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"kind": {"type": "drill"}, "tool": 2,
                "inputs": [{"kind": "point", "at": {"point": [10, 8, 10]}},
                           {"kind": "point", "at": {"point": [30, 22, 10]}}],
                "depths": {"bottom": -11}}}),
    )["operation"]
        .clone();
    (doc, drill)
}

fn post(doc: &Document<MockKernel>, units: &str) -> Value {
    query(
        doc,
        json!({"query": "cam_post", "setup": 1, "units": units}),
    )
}

/// The words of the lines that are not comments.
fn words(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .filter(|l| !l.starts_with('('))
        .map(|l| l.split_whitespace().collect())
        .collect()
}

#[test]
fn the_classic_haas_control_is_a_milling_controller_of_its_own() {
    let doc = Document::new(MockKernel::default());
    let dialects = query(&doc, json!({"query": "cam_dialects"}));
    assert!(
        dialects["dialects"]
            .as_array()
            .unwrap()
            .contains(&json!({"id": "haas_pre_ngc", "label": "Haas pre-NGC", "extension": "nc"})),
        "{dialects}"
    );
}

#[test]
fn the_example_mini_mill_is_listed_copied_and_edited_in_the_design() {
    let mut doc = Document::new(MockKernel::default());
    let listed = examples(&doc);
    // The first example (the Tormach 1100M after it).
    assert_eq!(
        listed[0],
        json!({"library": "examples", "id": MINI_MILL, "name": "Haas Mini Mill (pre-NGC)",
            "controller": "haas_pre_ngc", "version": 1, "tools": 0, "path": null,
            "in_design": null})
    );
    assert_eq!(listed[1]["id"], json!("tormach-1100m"));
    // The whole machine, as a library's machine is given.
    let whole = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "examples", "id": MINI_MILL}),
    );
    assert_eq!(
        whole["machine"]["machine"]["controller"],
        json!("haas_pre_ngc")
    );
    assert_eq!(whole["machine"]["machine"]["max_feed"], json!(12700.0));
    assert_eq!(
        whole["machine"]["machine"]["tool_changer"],
        json!({"kind": "controller"})
    );
    // An unknown example is refused in words.
    let refused = doc
        .command(
            &json!({"cmd": "cam_machine_from_library", "library": "examples", "id": "nothing"})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert_eq!(refused, "MitCad has no example machine of that id.");

    // Copied into the design, with the example as its origin.
    command(
        &mut doc,
        json!({"cmd": "cam_machine_from_library", "library": "examples", "id": MINI_MILL}),
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    let machine = machines["machines"][0].clone();
    assert_eq!(machine["id"], json!(MINI_MILL));
    assert_eq!(
        machine["origin"],
        json!({"library": "examples", "id": MINI_MILL, "version": 1})
    );
    assert_eq!(examples(&doc)[0]["in_design"], json!(MINI_MILL));

    // The design's copy is its own to edit: a slower fastest feed.
    let mut edited = machine["machine"].clone();
    edited["max_feed"] = json!(10000);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {"id": MINI_MILL, "machine": edited,
               "tools": machine["tools"]}}),
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["max_feed"],
        json!(10000.0)
    );
    // The example stays as it was.
    let whole = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "examples", "id": MINI_MILL}),
    );
    assert_eq!(whole["machine"]["machine"]["max_feed"], json!(12700.0));
}

#[test]
fn a_setup_on_the_mini_mill_posts_with_its_controller_unless_it_chooses_another() {
    let (mut doc, drill) = on_the_mini_mill();
    let mm = post(&doc, "millimetres");
    assert_eq!(mm["dialect"], json!("haas_pre_ngc"));
    assert_eq!(mm["label"], json!("Haas pre-NGC"));
    assert_eq!(mm["extension"], json!("nc"));
    let text = mm["text"].as_str().unwrap();
    // The tape marks, the program number, the safe start without a feed
    // mode code.
    assert!(text.starts_with("%\nO1000\n(WARNING: "), "{text}");
    assert!(text.ends_with("\nM30\n%\n"), "{text}");
    assert!(
        text.contains("\nG0 G17 G40 G49 G80 G90\nG21\nG54\n"),
        "{text}"
    );
    // Each tool by the carousel with its length offset; nothing moves Z
    // before the first length offset (M6 takes Z up itself).
    assert!(text.contains("\nT1 M6\nG43 H1\nG0 Z"), "{text}");
    assert!(text.contains("\nM5\nT2 M6\nG43 H2\nG0 Z"), "{text}");
    let first_z = text.find("\nG0 Z").unwrap();
    assert!(first_z > text.find("\nG43 H1\n").unwrap(), "{text}");
    // The example's spin-up as a dwell in seconds.
    assert!(text.contains("\nS5000 M3\nG4 P2.\n"), "{text}");
    // Arcs, and the holes as the cycle: the way to the second, across in
    // X and Y together, is clear at the retract height (B1), so G99, the
    // tool across there by a G1 at the machine's fastest feed, the cycle
    // again (G99), and up to the clearance height after G80.
    assert!(
        text.lines()
            .any(|l| l.starts_with("G2 ") || l.starts_with("G3 ")),
        "{text}"
    );
    let lines: Vec<&str> = text.lines().collect();
    let cycles: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].starts_with("G99 G81 "))
        .collect();
    assert_eq!(cycles.len(), 2, "{text}");
    let across = lines[cycles[1] - 1];
    assert!(
        across.starts_with("G1 X") && across.contains(" Y") && across.ends_with(" F12700."),
        "{text}"
    );
    assert_eq!(lines[cycles[1] + 1], "G80", "{text}");
    assert!(lines[cycles[1] + 2].starts_with("G0 Z"), "{text}");
    for l in words(text) {
        for code in ["G93", "G94", "G95"] {
            assert!(!l.contains(&code), "{l:?}");
        }
        // A rapid moves one axis; X and Y together go by G1.
        if l.first() == Some(&"G0") {
            let axes = l.iter().filter(|w| w.starts_with(['X', 'Y', 'Z'])).count();
            assert!(axes <= 1, "{l:?}");
        }
        for w in &l {
            if w.starts_with(['X', 'Y', 'Z', 'I', 'J', 'R', 'F', 'P']) {
                assert!(w.contains('.'), "{w} in {l:?}");
            }
        }
    }

    // In inches: the fastest feed converted.
    let inch = post(&doc, "inches");
    let text = inch["text"].as_str().unwrap();
    assert!(text.contains("\nG20\nG54\n"), "{text}");
    assert!(text.contains(" F500.\n"), "{text}");

    // The setup chooses another controller, then its machine's again.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
    let other = post(&doc, "millimetres");
    assert_eq!(other["dialect"], json!("linuxcnc"));
    assert!(!other["text"].as_str().unwrap().contains("O1000"));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": null}}),
    );
    assert_eq!(post(&doc, "millimetres")["dialect"], json!("haas_pre_ngc"));

    // Mist coolant is refused in words.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill,
               "changes": {"coolant": "mist"}}),
    );
    let error = doc
        .query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "Haas pre-NGC has no command for mist coolant; use flood coolant."
    );
}
