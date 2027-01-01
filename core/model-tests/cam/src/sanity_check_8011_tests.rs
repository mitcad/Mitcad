// SPDX-License-Identifier: MIT
//! The Sanity Check (mitcad#8011) through the JSON api on the mock kernel: a
//! 50 x 60 part in a 130 x 181 sheet, contoured on a router. The flags of
//! operations that cannot be posted, the coolants, the plunges, the stock
//! left and the loose piece of mitcad#7308; the heights, the pictures and
//! the tool changes; the saved file against the reviewed program.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The part from X40 Y60 to X90 Y120, 10 mm high, in the sheet's box `top`
/// thicker than it, the work zero at the part's top front left corner.
fn part(top: f64, setup: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mill = |number: u32, diameter: f64| {
        json!({"number": number, "name": format!("End mill {number}"), "shape": {"kind": "flat"},
               "diameter": diameter, "flute_length": 18, "length": 40,
               "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [40, 60], "width": 50, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude",
             "profiles": [{"sketch": "F1", "region": R}],
             "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {
                    "name": "Bench router", "controller": "linuxcnc",
                    "travel": {"min": [-100, -100, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}
                },
                "tools": {"tools": [mill(1, 6.0), mill(2, 4.0)]}}},
        ]),
    );
    let mut new = json!({"machine": "router", "bodies": ["F2.b0"],
        "wcs": {"origin": {"kind": "model", "corner": "top_front_left"}},
        "stock": {"kind": "fixed", "x": 130, "y": 181, "z": 10.0 + top, "top": top, "y_offset": 0.5}});
    for (key, value) in setup.as_object().unwrap() {
        new[key] = value.clone();
    }
    command(&mut doc, json!({"cmd": "cam_setup_add", "setup": new}));
    doc
}

/// A Contour outside the part, with `more` of its own; its id.
fn contour(doc: &mut Document<MockKernel>, more: Value) -> Value {
    let mut operation = json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
        "depths": {"bottom": -4, "step_down": 10}});
    for (key, value) in more.as_object().unwrap() {
        operation[key] = value.clone();
    }
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .clone()
}

fn generate(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
}

fn check(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_sanity_check", "setup": 1}))
}

/// The flags of a check: level, operation's name, message.
fn flags<'a>(answer: &'a Value, of: &str) -> Vec<(&'a str, &'a str, &'a str)> {
    let list = answer["flags"].as_array().unwrap();
    list.iter()
        .filter(|f| f["check"] == of)
        .map(|f| {
            (
                f["level"].as_str().unwrap(),
                f["name"].as_str().unwrap_or(""),
                f["message"].as_str().unwrap(),
            )
        })
        .collect()
}

/// The report's pictures as SVG, in their order.
fn pictures(answer: &Value) -> Vec<String> {
    let html = answer["html"].as_str().unwrap();
    html.split("data:image/svg+xml;base64,")
        .skip(1)
        .map(|rest| {
            let data = &rest[..rest.find('"').unwrap()];
            String::from_utf8(mitcad_model::internal::base64::decode(data).unwrap()).unwrap()
        })
        .collect()
}

/// Every state an operation can be in has its flag with the reason, a
/// suppressed one is apart, and nothing that needs the whole program is
/// passed; the coolants are judged all the same, and nothing is generated.
#[test]
fn operations_that_cannot_be_posted_are_flagged_and_the_coolants_still_judged() {
    let mut doc = part(0.0, json!({"stock_material": "mdf"}));
    let stale = contour(&mut doc, json!({"name": "Stale", "coolant": "air"}));
    contour(&mut doc, json!({"name": "Good", "coolant": "air"}));
    contour(
        &mut doc,
        json!({"name": "Broken", "coolant": "flood", "depths": {"bottom": 5}}),
    );
    let out = contour(&mut doc, json!({"name": "Left out", "coolant": "mist"}));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": out, "changes": {"suppressed": true}}),
    );
    generate(&mut doc);
    contour(&mut doc, json!({"name": "New", "coolant": "air"}));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": stale,
               "changes": {"cutting": {"spindle_rpm": 12000}}}),
    );

    let answer = check(&doc);
    let toolpaths = flags(&answer, "toolpath");
    let of = |name: &str| *toolpaths.iter().find(|f| f.1 == name).unwrap();
    assert_eq!(toolpaths.len(), 4, "{toolpaths:?}");
    assert!(of("Stale").0 == "fail" && of("Stale").2.starts_with("Out of date"));
    assert!(of("New").0 == "fail" && of("New").2.starts_with("Never generated"));
    assert!(of("Broken").0 == "fail" && of("Broken").2.starts_with("The toolpath failed: "));
    assert!(of("Broken").2.len() > "The toolpath failed: ".len());
    assert_eq!(of("Good").0, "pass");
    let html = answer["html"].as_str().unwrap();
    assert!(
        html.contains("Suppressed operations, not in the program: Left out"),
        "{html}"
    );
    for check in ["program", "plunge", "leftover", "loose"] {
        let found = flags(&answer, check);
        assert!(found.len() == 1 && found[0].0 == "unchecked", "{found:?}");
    }
    assert_eq!(answer["passed"], json!(false));
    assert!(answer.get("reviewed").is_none());
    // The one toolpath up to date is drawn, beside the stock's two.
    assert_eq!(pictures(&answer).len(), 4);

    // One coolant differs from the rest, and does not go with MDF.
    let coolants = flags(&answer, "coolant");
    assert_eq!(coolants.len(), 1, "{coolants:?}");
    assert_eq!(
        coolants[0],
        (
            "look",
            "Broken",
            "Flood coolant, while the other operations have Air blast."
        )
    );
    let material: Vec<_> = flags(&answer, "material");
    assert_eq!(material[0].0, "fail");
    assert_eq!(material[0].1, "Broken");
    assert!(material[0].2.contains("swells wood"), "{material:?}");
    assert!(material[1..].iter().all(|f| f.0 == "pass"), "{material:?}");

    // Asking generated nothing.
    let states = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    let states: Vec<&Value> = states["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["state"])
        .collect();
    assert_eq!(
        json!(states),
        json!([
            "out_of_date",
            "up_to_date",
            "failed",
            "suppressed",
            "not_generated"
        ])
    );

    // As many with one coolant as with another: every group is shown.
    let mut doc = part(0.0, json!({}));
    contour(&mut doc, json!({"name": "Wet", "coolant": "flood"}));
    contour(&mut doc, json!({"name": "Dry"}));
    let answer = check(&doc);
    let coolants = flags(&answer, "coolant");
    assert_eq!(coolants.len(), 1, "{coolants:?}");
    assert!(
        coolants[0]
            .2
            .contains("Flood coolant (Wet); Coolant off (Dry)"),
        "{coolants:?}"
    );
    let material = flags(&answer, "material");
    assert!(
        material.len() == 1 && material[0].0 == "unchecked",
        "{material:?}"
    );
}

/// The heights with what they are measured from (the stock's top at Z5, a
/// Safe Height of 15 raised to the Clamp Height at Z25), the stock from the
/// work zero, each toolpath in two views, and a tool loaded twice.
#[test]
fn heights_pictures_and_tool_changes_are_those_of_the_program() {
    let mut doc = part(5.0, json!({"safe_height": 15, "clamp_height": 25}));
    contour(&mut doc, json!({"name": "First"}));
    contour(&mut doc, json!({"name": "Second", "tool": 2}));
    contour(&mut doc, json!({"name": "Third", "depths": {"bottom": -6}}));
    contour(&mut doc, json!({"name": "Fourth", "stock_to_leave": 6}));
    generate(&mut doc);
    let answer = check(&doc);
    let html = answer["html"].as_str().unwrap();
    for row in [
        "<tr><th>Safe Height</th><td></td><td>15 mm, raised to the Clamp Height</td><td>The stock top</td><td>Z 25 mm</td><td>20 mm</td></tr>",
        "<tr><th>Clamp Height</th><td></td><td>25 mm</td><td>The work zero</td><td>Z 25 mm</td><td>20 mm</td></tr>",
        "<tr><th>Clearance Height</th><td>First, Second, Third, Fourth</td>",
        "<tr><th>Retract Height</th><td>First, Second, Third, Fourth</td><td>Automatic value, 2 mm</td><td>The operation&#39;s Top</td><td>Z 7 mm</td><td>2 mm</td></tr>",
        "travels between operations at Z 25 mm, which is 20 mm above the stock top",
    ] {
        let row = row.replace("&#39;", "'");
        assert!(html.contains(&row), "{row}: {html}");
    }

    let pictures = pictures(&answer);
    assert_eq!(pictures.len(), 2 + 4 * 2);
    for side in ["X -40", "X 90", "Y -60", "Y 121", "130 mm", "181 mm"] {
        assert!(pictures[0].contains(&format!(">{side}</text>")), "{side}");
    }
    for side in ["Z -10", "Z 5", "15 mm"] {
        assert!(pictures[1].contains(&format!(">{side}</text>")), "{side}");
    }
    // Rapids and plunges by their own kinds of line; from above a plunge is
    // a ring, from the front the deepest cut is on the scale.
    let (above, front) = (&pictures[6], &pictures[7]);
    let (rapid, cut) = ("stroke-dasharray=\"7 4\"", "stroke=\"#0050a0\"");
    for picture in [above, front] {
        assert!(picture.contains(cut), "{picture}");
    }
    // After a tool change the tool comes from straight above, which shows
    // from the front only; the fourth contour starts beside the third's end.
    assert!(front.contains(rapid), "{front}");
    assert!(!above.contains(rapid), "{above}");
    assert!(pictures[8].contains(rapid), "{}", pictures[8]);
    assert!(above.contains("r=\"5\""), "{above}");
    assert!(front.contains("stroke-dasharray=\"2 2\""), "{front}");
    assert!(front.contains(">Z -6 mm</text>"), "{front}");

    // The tool changes, the first tool's second load too, and the total.
    let changes = &html[html.find("<h2>Tool changes in order</h2>").unwrap()..];
    let loads: Vec<usize> = ["T1 End mill 1", "T2 End mill 2"]
        .iter()
        .map(|t| changes.matches(t).count())
        .collect();
    assert_eq!(loads, [2, 1], "{changes}");
    assert_eq!(changes.matches("Loaded again").count(), 1, "{changes}");
    let timeline = query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    let total = timeline["total"].as_f64().unwrap().round() as u64;
    let total = format!("Total time: {}:{:02}<", total / 60, total % 60);
    assert!(changes.contains(&total), "{total}: {changes}");
}

/// A plunge is judged by the stock just before it: solid in the first
/// contour, cleared in the same one again. The stock left over the part is
/// flagged unless the operations leave it on purpose, and a part cut
/// through without tabs is one loose piece, in Simulate's words.
#[test]
fn plunges_leftover_stock_and_a_loose_piece_are_found_in_the_cut_stock() {
    let mut doc = part(1.0, json!({}));
    contour(&mut doc, json!({"name": "First"}));
    contour(&mut doc, json!({"name": "Again"}));
    generate(&mut doc);
    let answer = check(&doc);
    let plunges = flags(&answer, "plunge");
    assert_eq!(plunges.len(), 1, "{plunges:?}");
    assert!(
        plunges[0].0 == "fail" && plunges[0].1 == "First",
        "{plunges:?}"
    );
    assert!(
        plunges[0].2.contains("1 times, up to 5 mm deep"),
        "{plunges:?}"
    );
    let left = flags(&answer, "leftover");
    assert_eq!(left[0].0, "fail", "{left:?}");
    assert!(
        left[0].2.starts_with("Up to 1 mm is left above the part"),
        "{left:?}"
    );
    assert_eq!(flags(&answer, "loose")[0].0, "pass");
    // These are for the user to judge: they hold neither the program nor
    // the text that is kept.
    assert_eq!(answer["passed"], json!(true), "{:?}", answer["flags"]);

    let mut doc = part(1.0, json!({}));
    let meant = json!({"stock_to_leave": 1, "axial_stock_to_leave": 1});
    contour(&mut doc, meant);
    generate(&mut doc);
    let answer = check(&doc);
    let left = flags(&answer, "leftover");
    assert_eq!(left[0].0, "pass", "{left:?}");

    let mut doc = part(0.0, json!({}));
    contour(
        &mut doc,
        json!({"name": "Through", "depths": {"bottom": -10}}),
    );
    generate(&mut doc);
    let answer = check(&doc);
    let loose = flags(&answer, "loose");
    assert_eq!(loose.len(), 1, "{loose:?}");
    assert!(loose[0].0 == "fail" && loose[0].1 == "Through", "{loose:?}");
    for words in ["a piece of 50 × 60 mm", "held from its sides only"] {
        assert!(loose[0].2.contains(words), "{loose:?}");
    }
}

/// The saved file against the reviewed program: the same (whatever its line
/// ends), a line edited by hand, another feed, other units, some operations
/// only; and what keeps it from being compared is never a match.
#[test]
fn the_saved_file_is_compared_with_the_reviewed_program() {
    let mut doc = part(0.0, json!({}));
    let first = contour(&mut doc, json!({"name": "First"}));
    contour(&mut doc, json!({"name": "Second", "tool": 2}));
    generate(&mut doc);
    let reviewed = check(&doc)["reviewed"].clone();
    let post = |doc: &Document<MockKernel>, more: Value| {
        let mut ask = json!({"query": "cam_post", "setup": 1});
        for (key, value) in more.as_object().unwrap() {
            ask[key] = value.clone();
        }
        query(doc, ask)
    };
    let saved = |post: &Value| {
        json!({"file": "part.ngc", "text": post["text"], "dialect": post["dialect"],
               "label": post["label"], "units": post["units"]})
    };
    let compare = |doc: &Document<MockKernel>, reviewed: &Value, posted: Value| {
        let mut ask = json!({"query": "cam_sanity_check", "setup": 1, "posted": posted});
        if !reviewed.is_null() {
            ask["reviewed"] = reviewed.clone();
        }
        query(doc, ask)
    };
    let whole = post(&doc, json!({}));
    assert_eq!(reviewed["text"], whole["text"]);

    let mut file = saved(&whole);
    file["text"] = json!(whole["text"].as_str().unwrap().replace('\n', "\r\n"));
    let same = compare(&doc, &reviewed, file.clone());
    assert_eq!(same["compare"]["state"], "same", "{}", same["compare"]);
    assert!(
        same["html"]
            .as_str()
            .unwrap()
            .contains("This does not say that the program is safe to run.")
    );

    let text = whole["text"].as_str().unwrap();
    file["text"] = json!(text.replacen("G21", "G21 (by hand)", 1));
    let edited = &compare(&doc, &reviewed, file.clone())["compare"];
    assert_eq!(edited["state"], "changed");
    assert_eq!(edited["changed"], 1, "{edited}");
    assert_eq!(edited["choices"], json!([]));

    let inches = saved(&post(&doc, json!({"units": "inches"})));
    let inches = &compare(&doc, &reviewed, inches)["compare"];
    assert_eq!(inches["state"], "changed");
    assert_eq!(inches["choices"], json!(["units"]));

    let mut some = saved(&post(&doc, json!({"operations": [first]})));
    some["operations"] = json!([first]);
    let some = &compare(&doc, &reviewed, some)["compare"];
    assert_eq!(some["state"], "changed");
    assert_eq!(some["choices"], json!(["operations"]));
    assert!(some["removed"].as_u64().unwrap() > 0, "{some}");

    // Without a reviewed program, or with a file that cannot be read.
    let nothing = compare(&doc, &Value::Null, saved(&whole));
    assert_eq!(nothing["compare"], json!({"state": "not_kept"}));
    let gone = json!({"file": "part.ngc", "error": "No such file",
                      "dialect": whole["dialect"], "units": whole["units"]});
    let gone = compare(&doc, &reviewed, gone);
    assert_eq!(gone["compare"], json!({"state": "unreadable"}));

    // Another feed: out of date first, which reviews nothing; posted, the
    // file differs from the program reviewed before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": first,
               "changes": {"cutting": {"feed": 900}}}),
    );
    assert!(check(&doc).get("reviewed").is_none());
    generate(&mut doc);
    let faster = saved(&post(&doc, json!({})));
    let answer = compare(&doc, &reviewed, faster);
    assert_eq!(answer["compare"]["state"], "changed");
    assert_eq!(answer["compare"]["choices"], json!([]));
    assert_ne!(answer["reviewed"]["text"], reviewed["text"]);
}
