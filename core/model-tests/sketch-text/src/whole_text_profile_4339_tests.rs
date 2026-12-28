// SPDX-License-Identifier: MIT
//! A whole sketch text as one profile (mitcad#4339, GitHub
//! mitcad/Mitcad#1506), with the mock kernel (its letters: a block each,
//! an `O` with one counter, a `B` with two): a profile reference
//! `r{t<n>}` means every region of the text's ink as the text lays out at
//! each evaluation, the letters' strokes and never their counters. An
//! Extrude and an Emboss of it follow the text when its text parameter
//! changes and when a configuration row sets it, without a warning; a pick
//! of one letter or of a counter still means that region alone; the design
//! file keeps the reference; Explode Text turns it into one profile per
//! letter. The other features of whole profiles take it the same way, and
//! the `profiles` query tells a text's letters from the openings in them
//! (mitcad#7368).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn timeline_status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .unwrap_or_else(|| panic!("no {uid} in the timeline"))["status"]
        .clone()
}

/// Sketch1 (F1): a rectangle round the text, and a text 10 mm high that
/// follows the text parameter `Label` (`'IO'`); then F2, the rectangle's
/// area (the letters its holes) extruded 3 mm down as the base, F3 an
/// Extrude of the whole text as a new body and F4 an Emboss of it raised
/// 0.5 mm on the base. Returns the document and the text's id.
fn labelled() -> (Document<MockKernel>, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    // Without a unit, a text expression makes a text parameter.
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'IO'"}),
    );
    let rectangle = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-10, -10],
               "width": 60, "height": 30}),
    );
    let base = rectangle["region"].as_str().unwrap().to_owned();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "value": "Label", "at": [0, 0],
               "height": 10}),
    );
    let text = made["texts"][0].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": base}],
               "extent": {"type": "distance", "distance": -3}, "operation": "new_body"}}),
    );
    let whole = json!([{"sketch": "F1", "region": format!("r{{{text}}}")}]);
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": whole,
               "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss", "profiles": whole,
               "depth": 0.5}}),
    );
    (d, text)
}

/// The regions a feature's end faces are named by, over every body,
/// sorted: the regions it extruded.
fn ends(doc: &Document<MockKernel>, feature: &str) -> Vec<String> {
    let prefix = format!("{feature}:end(");
    let mut regions: Vec<String> = doc
        .bodies()
        .iter()
        .flat_map(|b| b.shape.faces.iter().map(ToString::to_string))
        .filter_map(|f| {
            f.strip_prefix(&prefix)
                .and_then(|r| r.strip_suffix(')'))
                .map(str::to_owned)
        })
        .collect();
    regions.sort();
    regions.dedup();
    regions
}

/// The keys of the letters of a text of `count` letters: each letter's
/// outer contour bounds its region (its counters are holes in it).
fn letters(text: &str, count: usize) -> Vec<String> {
    (0..count).map(|g| format!("r{{{text}.g{g}.c0}}")).collect()
}

/// F3 and F4 evaluated without a warning and made of exactly the `count`
/// letters, no counter.
fn every_letter(doc: &Document<MockKernel>, text: &str, count: usize, when: &str) {
    for uid in ["F2", "F3", "F4"] {
        assert_eq!(timeline_status(doc, uid), json!("ok"), "{uid} {when}");
    }
    let expected = letters(text, count);
    assert_eq!(ends(doc, "F3"), expected, "Extrude {when}");
    assert_eq!(ends(doc, "F4"), expected, "Emboss {when}");
    // What the view highlights for the reference: the same letters.
    let means = query(
        doc,
        json!({"query": "profile", "sketch": "F1", "region": format!("r{{{text}}}")}),
    );
    assert_eq!(means["exact"], json!(true), "{when}: {means}");
    let mut found: Vec<String> = means["regions"]
        .as_array()
        .unwrap_or_else(|| panic!("{when}: {means}"))
        .iter()
        .map(|k| k.as_str().unwrap().to_owned())
        .collect();
    found.sort();
    assert_eq!(found, expected, "{when}");
}

#[test]
fn a_whole_text_follows_its_text_parameter() {
    let (mut d, t) = labelled();
    every_letter(&d, &t, 2, "with IO");
    // A letter added, one changed for one with a counter, and one letter
    // with two counters: every letter each time, the counters open. In
    // either kind of quotes, as another text parameter and joined of texts
    // (mitcad#7368).
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "Word", "expression": "'BO'"}),
    );
    for (label, count) in [
        ("'IOX'", 3),
        ("'lO'", 2),
        ("'B'", 1),
        ("\"BOB\"", 3),
        ("Word", 2),
        ("Word & \"IX\"", 4),
    ] {
        command(
            &mut d,
            json!({"cmd": "set_parameter", "name": "Label", "expression": label}),
        );
        every_letter(&d, &t, count, &format!("with {label}"));
    }
}

#[test]
fn a_whole_text_follows_a_configuration_row() {
    let (mut d, t) = labelled();
    command(
        &mut d,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Label"],
            "default": "Short",
            "rows": [{"name": "Short", "values": {"Label": "'IO'"}},
                     {"name": "Long", "values": {"Label": "'IOX'"}},
                     {"name": "Small", "values": {"Label": "'lO'"}},
                     {"name": "Bold", "values": {"Label": "'B'"}}]}}),
    );
    for (row, count) in [("Long", 3), ("Small", 2), ("Bold", 1), ("Short", 2)] {
        command(&mut d, json!({"cmd": "apply_configuration", "name": row}));
        every_letter(&d, &t, count, &format!("in row {row}"));
    }
}

#[test]
fn a_letter_or_a_counter_picked_alone_stays_alone() {
    let (mut d, t) = labelled();
    for (region, uid) in [
        (format!("r{{{t}.g1.c0}}"), "F5"),
        (format!("r{{{t}.g1.c1}}"), "F6"),
    ] {
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "extrude",
                   "profiles": [{"sketch": "F1", "region": region}],
                   "extent": {"type": "distance", "distance": 1}, "operation": "new_body"}}),
        );
        assert_eq!(timeline_status(&d, uid), json!("ok"), "{uid}");
        assert_eq!(ends(&d, uid), std::slice::from_ref(&region), "{uid}");
    }
    // The O changed for an X: the pick of the O's stroke is that letter's
    // place still, the whole text's features have every letter.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "Label", "expression": "'IOX'"}),
    );
    every_letter(&d, &t, 3, "with IOX");
    assert_eq!(ends(&d, "F5"), [format!("r{{{t}.g1.c0}}")]);
}

#[test]
fn a_text_without_letters_is_told_in_words() {
    let (mut d, _) = labelled();
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "Label", "expression": "''"}),
    );
    let entry = query(&d, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F3")
        .cloned()
        .unwrap();
    assert_eq!(entry["status"], json!("error"), "{entry}");
    assert!(
        entry
            .to_string()
            .contains("the text picked in Sketch1 has no letters"),
        "{entry}"
    );
}

#[test]
fn the_design_file_keeps_the_whole_text() {
    let (d, t) = labelled();
    let file = d.to_json();
    let saved: Value = serde_json::from_str(&file).unwrap();
    let extrude = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F3")
        .unwrap_or_else(|| panic!("no F3 in {saved}"));
    assert_eq!(
        extrude
            .to_string()
            .matches(&format!("\"r{{{t}}}\""))
            .count(),
        1,
        "{extrude}"
    );
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    every_letter(&back, &t, 2, "read again");
    command(
        &mut back,
        json!({"cmd": "set_parameter", "name": "Label", "expression": "'IOX'"}),
    );
    every_letter(&back, &t, 3, "read again with IOX");
}

/// The keys of the regions of text `text` that the `sketch` query marks as
/// its material (`letter`), sorted.
fn material(doc: &Document<MockKernel>, text: &str) -> Vec<String> {
    let s = query(doc, json!({"query": "sketch", "uid": "F1"}));
    let mut keys: Vec<String> = s["regions"]
        .as_array()
        .unwrap_or_else(|| panic!("{s}"))
        .iter()
        .filter(|r| r["text"] == text && r["letter"] == true)
        .map(|r| r["key"].as_str().unwrap().to_owned())
        .collect();
    keys.sort();
    keys
}

/// The regions the profile query finds for the whole text, sorted.
fn whole_text_regions(doc: &Document<MockKernel>, text: &str) -> Vec<String> {
    let means = query(
        doc,
        json!({"query": "profile", "sketch": "F1", "region": format!("r{{{text}}}")}),
    );
    let mut found: Vec<String> = means["regions"]
        .as_array()
        .unwrap_or_else(|| panic!("{means}"))
        .iter()
        .map(|k| k.as_str().unwrap().to_owned())
        .collect();
    found.sort();
    found
}

#[test]
fn a_whole_qr_code_is_its_dark_modules() {
    // The same rule as the letters: the regions within an odd number of
    // the code's contours, as the sketch query marks its material.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F1", "text": "https://mitcad.org",
               "at": [10, 20], "module": 0.5, "ecc": "Q"}),
    );
    let code = made["texts"][0].as_str().unwrap().to_owned();
    let dark = material(&d, &code);
    assert!(dark.len() > 1, "{dark:?}");
    assert_eq!(whole_text_regions(&d, &code), dark);
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": format!("r{{{code}}}")}],
               "extent": {"type": "distance", "distance": 1}, "operation": "new_body"}}),
    );
    assert_eq!(timeline_status(&d, "F2"), json!("ok"));
    assert_eq!(ends(&d, "F2"), dark);
    // The letters of a text the same.
    let (d, t) = labelled();
    assert_eq!(whole_text_regions(&d, &t), material(&d, &t));
}

#[test]
fn explode_text_makes_a_profile_of_each_letter() {
    let (mut d, t) = labelled();
    let before = ends(&d, "F3");
    let exploded = command(
        &mut d,
        json!({"cmd": "sketch.explode_text", "sketch": "F1", "text": t}),
    );
    assert_eq!(exploded.get("warnings"), None, "{exploded}");
    let feature = query(&d, json!({"query": "feature", "uid": "F3"}));
    let profiles = feature["def"]["profiles"]
        .as_array()
        .unwrap_or_else(|| panic!("{feature}"));
    assert_eq!(profiles.len(), before.len(), "{feature}");
    assert!(
        profiles
            .iter()
            .all(|p| !p["region"].as_str().unwrap().contains(&t)),
        "{feature}"
    );
    for uid in ["F3", "F4"] {
        assert_eq!(timeline_status(&d, uid), json!("ok"), "{uid}");
        assert_eq!(ends(&d, uid).len(), before.len(), "{uid}");
    }
}

/// A feature of every kind that takes whole profiles besides Extrude and
/// Emboss, of `profiles`, on [`labelled`] with a line along Z (F5) and a
/// plate's outline (F6) more: Revolve, Sweep and Helix, solid and surface,
/// a surface Extrude, Patch, and Cell Grid with them as its profiles and as
/// its keep-out profiles. Sheet Cut and a joined Face need the real
/// kernel's trims: `cli.whole_text_profiles`.
fn takers(profiles: &Value) -> Vec<(String, Value)> {
    let mut defs = Vec::new();
    for surface in [false, true] {
        for (name, extra) in [
            (
                "extrude",
                json!({"extent": {"type": "distance", "distance": 4}}),
            ),
            ("revolve", json!({"axis": "y", "extent": {"type": "full"}})),
            ("sweep", json!({"path": {"sketch": "F5", "curves": ["c1"]}})),
            ("helix", json!({"axis": "y", "pitch": 9, "revolutions": 2})),
        ] {
            if name == "extrude" && !surface {
                continue; // `labelled` has it
            }
            let mut def = extra;
            def["type"] = json!(name);
            def["profiles"] = profiles.clone();
            def["operation"] = json!("new_body");
            if surface {
                def["surface"] = json!(true);
            }
            let kind = if surface { "surface" } else { "solid" };
            defs.push((format!("{kind} {name}"), def));
        }
    }
    defs.push((
        "patch".to_owned(),
        json!({"type": "patch", "profiles": profiles}),
    ));
    let cells = json!({"type": "cell_grid", "size": 1, "web": 0.5, "depth": 1,
        "direction": "positive"});
    let mut field = cells.clone();
    field["profiles"] = profiles.clone();
    defs.push(("cell grid".to_owned(), field));
    let mut kept = cells;
    kept["profiles"] = json!([{"sketch": "F6", "region": RECT}]);
    kept["keepouts"] = profiles.clone();
    defs.push(("cell grid's keep-out".to_owned(), kept));
    defs
}

/// The region of a sketch's only rectangle.
const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// What the feature `def` makes on a new [`labelled`] whose text reads
/// `first` as it is added and `then` after: every body's faces, and what the
/// feature says of itself.
fn made(def: &Value, first: &str, then: &str, what: &str) -> (Vec<String>, Value) {
    let (mut d, _) = labelled();
    let label = |d: &mut Document<MockKernel>, text: &str| {
        command(
            d,
            json!({"cmd": "set_parameter", "name": "Label", "expression": text}),
        );
    };
    label(&mut d, first);
    command(&mut d, json!({"cmd": "sketch.create", "plane": "xz"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F5", "start": [0, 0], "end": [0, 20]}),
    );
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [-5, -5],
               "width": 40, "height": 20}),
    );
    command(&mut d, json!({"cmd": "add_feature", "def": def}));
    label(&mut d, then);
    assert_eq!(timeline_status(&d, "F7"), json!("ok"), "{what}");
    let mut faces: Vec<String> = d
        .bodies()
        .iter()
        .flat_map(|b| b.shape.faces.iter().map(ToString::to_string))
        .collect();
    faces.sort();
    let feature = query(&d, json!({"query": "feature", "uid": "F7"}));
    (faces, feature["remarks"].clone())
}

#[test]
fn every_profile_feature_takes_a_text_as_its_letters() {
    // Made while the text reads "IO" and followed to "BOX": what the three
    // letters picked one by one make of "BOX", and more than its first.
    let (_, t) = labelled();
    let whole = takers(&json!([{"sketch": "F1", "region": format!("r{{{t}}}")}]));
    let picked: Vec<Value> = letters(&t, 3)
        .iter()
        .map(|region| json!({"sketch": "F1", "region": region}))
        .collect();
    let each = takers(&json!(picked));
    let first = takers(&json!([picked[0]]));
    for (((name, whole), (_, each)), (_, first)) in whole.iter().zip(&each).zip(&first) {
        let followed = made(whole, "'IO'", "'BOX'", name);
        assert_eq!(followed, made(each, "'BOX'", "'BOX'", name), "{name}");
        assert_ne!(followed, made(first, "'BOX'", "'BOX'", name), "{name}");
    }
}

/// The regions of sketch `sketch` that the `profiles` query with `texts`
/// marks with `role` for text `text`, sorted.
fn marked(doc: &Document<MockKernel>, sketch: &str, role: &str, text: &str) -> Vec<String> {
    let rows = query(
        doc,
        json!({"query": "profiles", "sketch": sketch, "texts": true}),
    );
    let mut regions: Vec<String> = rows
        .as_array()
        .unwrap_or_else(|| panic!("{rows}"))
        .iter()
        .filter(|row| {
            row[role]
                .as_array()
                .is_some_and(|texts| texts.contains(&json!(text)))
        })
        .map(|row| row["region"].as_str().unwrap().to_owned())
        .collect();
    regions.sort();
    regions
}

#[test]
fn the_profiles_query_tells_a_texts_letters_from_its_openings() {
    let (mut d, t) = labelled();
    let opening = [format!("r{{{t}.g1.c1}}")];
    assert_eq!(marked(&d, "F1", "text_ink", &t), letters(&t, 2));
    assert_eq!(marked(&d, "F1", "text_openings", &t), opening);
    // Asked for only: the plain query is as it was.
    let plain = query(&d, json!({"query": "profiles", "sketch": "F1"}));
    assert!(!plain.to_string().contains("text_"), "{plain}");
    // A line across the I makes two pieces of its stroke, both the text's
    // and what the whole text means; a circle in the O's opening is a shape
    // of its own; a second text has its own letters.
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 3], "end": [7, 3]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [10.5, 3.5], "diameter": 1}),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "I", "at": [30, 0],
               "height": 10}),
    );
    let second = made["texts"][0].as_str().unwrap().to_owned();
    let ink = marked(&d, "F1", "text_ink", &t);
    assert_eq!(ink.len(), 3, "{ink:?}");
    assert_eq!(ink, whole_text_regions(&d, &t));
    assert_eq!(marked(&d, "F1", "text_openings", &t), opening);
    assert_eq!(marked(&d, "F1", "text_ink", &second), letters(&second, 1));
    // A QR code is no text of letters.
    let sketch = command(&mut d, json!({"cmd": "sketch.create"}));
    assert_eq!(sketch["uid"], json!("F5"), "{sketch}");
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F5", "text": "A", "at": [0, 0],
               "module": 1}),
    );
    let code = made["texts"][0].as_str().unwrap().to_owned();
    assert_eq!(marked(&d, "F5", "text_ink", &code), Vec::<String>::new());
}
