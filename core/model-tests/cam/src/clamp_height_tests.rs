// SPDX-License-Identifier: MIT
//! The Clamp Height: ticked, every move across that is
//! not a cut goes at or above it; the cuts the same; a Clearance Height
//! below it raised with a note; a drilling without its low hops; unset,
//! the program as before.

use super::*;
use mitcad_model::notice::FeatureError;

/// The heights the tool goes across at in a program: for every rapid
/// that moves in X or Y, the higher of the Z before and after it.
fn rapids_across(text: &str) -> Vec<(f64, String)> {
    let mut at = [f64::NAN; 3];
    let mut out = Vec::new();
    for line in text.lines() {
        let code = line.split('(').next().unwrap_or("");
        let words: Vec<&str> = code.split_whitespace().collect();
        let word = |c: char| {
            words
                .iter()
                .find(|w| w.starts_with(c))
                .and_then(|w| w[1..].parse::<f64>().ok())
        };
        let rapid = words.contains(&"G0") || words.contains(&"G00");
        let before = at;
        for (k, c) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            if let Some(v) = word(c) {
                at[k] = v;
            }
        }
        if rapid
            && !words
                .iter()
                .any(|w| w.starts_with("G53") || w.starts_with("G28"))
        {
            let across = (word('X').is_some() && word('X') != Some(before[0]))
                || (word('Y').is_some() && word('Y') != Some(before[1]));
            if across {
                out.push((before[2].max(at[2]), line.to_owned()));
            }
        }
    }
    out
}

/// The cutting lines (G1, G2, G3) of a program.
fn cuts(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            ["G1", "G2", "G3", "G01", "G02", "G03"]
                .iter()
                .any(|g| w.contains(g))
        })
        .map(str::to_owned)
        .collect()
}

fn posted(doc: &mut Document<MockKernel>) -> (Value, String) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let text = query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    (generated, text)
}

#[test]
fn every_move_across_goes_at_or_above_the_clamp_height_and_the_cuts_stay() {
    let mut doc = machined();
    // Two holes: a hop between them.
    let drill = operations(&doc)[3]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"inputs": [
            {"kind": "point", "at": {"point": [20, 15, 10]}},
            {"kind": "point", "at": {"point": [30, 15, 10]}}]}}),
    );
    let (before_gen, before) = posted(&mut doc);
    for o in before_gen["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(o["state"], json!("up_to_date"), "{before_gen:#}");
    }
    // Low moves across today (the retract height, a few mm over the top).
    assert!(
        rapids_across(&before).iter().any(|(z, _)| *z < 10.0),
        "{before}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"clamp_height": 40}}),
    );
    // Every operation out of date: the setup's value is in each one's
    // fingerprint.
    assert!(
        states(&doc).iter().all(|s| s == "out_of_date"),
        "{:?}",
        states(&doc)
    );
    let (generated, text) = posted(&mut doc);
    for o in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(o["state"], json!("up_to_date"), "{generated:#}");
    }
    let across = rapids_across(&text);
    assert!(!across.is_empty());
    for (z, line) in &across {
        assert!(*z >= 40.0 - 1e-6, "across at Z{z}: {line}\n{text}");
    }
    // The cuts are the same lines, in the same order.
    assert_eq!(cuts(&text), cuts(&before));
    // (Here the drilling's hop was the only low move across: with a Clamp
    // Height it hops at the Clearance Height, so nothing needs lifting.)
    // Cleared: the program as before, every operation computed again.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"clamp_height": null}}),
    );
    let (_, again) = posted(&mut doc);
    assert_eq!(again, before);
}

#[test]
fn a_clearance_height_below_the_clamp_height_is_raised_with_a_note() {
    let mut doc = machined();
    let contour = operations(&doc)[2]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": contour,
               "changes": {"heights": {"clearance": 5}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"clamp_height": 30}}),
    );
    let (generated, text) = posted(&mut doc);
    let op = generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == contour)
        .unwrap()
        .clone();
    assert_eq!(op["state"], json!("up_to_date"), "{generated:#}");
    assert!(
        op["notes"]
            .to_string()
            .contains("Clearance Height Z5 is below the setup's Clamp Height: raised to Z30"),
        "{op:#}"
    );
    // For the person each height with its unit, for agents and the log as
    // before (mitcad#6648).
    let raised = op["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| FeatureError::from_text(n.as_str().unwrap()))
        .find(|n| n.message.starts_with("Its Clearance Height"))
        .unwrap();
    assert_eq!(
        raised.message,
        "Its Clearance Height Z5 mm is below the setup's Clamp Height: raised to Z30 mm."
    );
    assert_eq!(
        raised.agent_text(),
        "Its Clearance Height Z5 is below the setup's Clamp Height: raised to Z30."
    );
    for (z, line) in rapids_across(&text) {
        assert!(z >= 30.0 - 1e-6, "across at Z{z}: {line}\n{text}");
    }
    // The panel's Auto value says why: raised from the typed 5, and the
    // setup's Safe Height (stock top + 15) below the clamp too.
    for (id, why) in [
        (contour.clone(), "clamp"),
        (operations(&doc)[0]["id"].clone(), "clamp"),
    ] {
        let auto = query(
            &doc,
            json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
        );
        assert_eq!(
            auto["values"]["clearance"]["source"],
            json!(why),
            "{auto:#}"
        );
        assert_eq!(
            auto["values"]["clearance"]["value"],
            json!(30.0),
            "{auto:#}"
        );
    }
}

#[test]
fn drilling_with_a_clamp_height_hops_at_the_clearance_never_g99() {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "post": {"canned_cycles": true}, "clamp_height": 25}}),
    );
    let drill = operations(&doc)[3]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"inputs": [
            {"kind": "point", "at": {"point": [20, 15, 10]}},
            {"kind": "point", "at": {"point": [30, 15, 10]}}]}}),
    );
    let (generated, text) = posted(&mut doc);
    for o in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(o["state"], json!("up_to_date"), "{generated:#}");
    }
    assert!(!text.contains("G99"), "{text}");
    for (z, line) in rapids_across(&text) {
        assert!(z >= 25.0 - 1e-6, "across at Z{z}: {line}\n{text}");
    }
}

#[test]
fn a_clearance_height_not_above_the_stock_is_refused() {
    let mut doc = machined();
    let contour = operations(&doc)[2]["id"].clone();
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let top = setups["setups"][0]["work"]["stock_max"][2]
        .as_f64()
        .unwrap();
    let mut state = |clearance: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": contour,
                   "changes": {"heights": {"clearance": clearance, "retract": null}}}),
        );
        command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        operations(&doc)
            .into_iter()
            .find(|o| o["id"] == contour)
            .unwrap()
    };
    // On the stock's top the tool would still rub over it.
    let refused = state(json!(top));
    assert!(
        refused["error"]
            .to_string()
            .contains("must be above the stock's top"),
        "{refused:#}"
    );
    for good in [json!(top + 1.0), Value::Null] {
        let op = state(good);
        assert_eq!(op["error"], Value::Null, "{op:#}");
    }
}
