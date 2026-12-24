// SPDX-License-Identifier: MIT
//! Posts of the user's own and the changed lines of a repeat post
//! (mitcad#2838, GitHub mitcad/Mitcad#895) through the JSON api on the mock
//! kernel: a router on grbl and a lathe on a Fanuc control each copy their
//! built-in post (Save as My Post), write the same program with the copy,
//! write what an edit says, refuse a post the design does not keep, one a
//! newer MitCad saved and one of the other kind in words with the
//! machine's controller kept; Post Process's record of the program last
//! posted survives a reopened design, a post that writes the same program
//! differently gives its changed lines, other toolpaths and other choices
//! are told apart, and a post goes to the project's library and comes back
//! with its machine.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// A router on grbl with a 6 mm flat end mill (1) and a 5 mm drill (2).
fn router(controller: &str) -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": controller,
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 5, "flute_length": 15, "length": 25,
             "cutting": {"spindle_rpm": 10000, "feed": 400, "plunge_feed": 200}}
        ]}
    })
}

/// A 40 x 30 block 10 high.
fn block() -> Document<MockKernel> {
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
    doc
}

/// The block on the router: an outside contour and a hole at (20, 15).
fn milled() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router("grbl")}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    for operation in [
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -11}}),
        json!({"kind": {"type": "drill"}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
               "depths": {"bottom": -11}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// A lathe on a Fanuc control with a turning tool and a parting blade.
fn lathe(controller: &str) -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe",
            "controller": controller,
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30},
            {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
             "diameter": 20, "flute_length": 25, "length": 30}
        ]}
    })
}

/// The block turned on the lathe: faced, roughed and finished as cycles,
/// parted off.
fn turned() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe("fanuc_turning")}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "post": {"canned_cycles": true},
            "lathe": {"program_number": 2001}
        }}),
    );
    for operation in [
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
        json!({"kind": {"type": "turn_part_off"}, "tool": 2, "turning": {"peck": 3}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// Save as My Post: the copy of `dialect` put into the design; its
/// controller.
fn save_as_my_post(doc: &mut Document<MockKernel>, dialect: &str, name: &str) -> (String, Value) {
    let template = query(
        doc,
        json!({"query": "cam_my_post_template", "dialect": dialect, "name": name}),
    );
    let id = template["id"].as_str().unwrap().to_owned();
    let put = command(
        doc,
        json!({"cmd": "cam_my_post_put", "id": id, "post": template["post"]}),
    );
    assert_eq!(put["version"], json!(1));
    assert_eq!(put["controller"], template["controller"]);
    (
        put["controller"].as_str().unwrap().to_owned(),
        template["post"].clone(),
    )
}

fn text(post: &Value) -> String {
    post["text"].as_str().unwrap().to_owned()
}

#[test]
fn a_mill_s_copy_posts_as_its_dialect_and_writes_its_edits() {
    let mut doc = milled();
    let builtin = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    assert!(builtin.ends_with("\nM30\n"), "{builtin}");
    let (controller, post) = save_as_my_post(&mut doc, "grbl", "Shop grbl");
    assert_eq!(controller, "my:shop-grbl");
    assert_eq!(post["base"], json!("grbl"));
    let dialects = query(&doc, json!({"query": "cam_dialects"}));
    assert!(
        dialects["dialects"].as_array().unwrap().contains(&json!({
            "id": "my:shop-grbl", "label": "Shop grbl", "extension": "nc",
            "my_post": true, "version": 1
        })),
        "{dialects}"
    );
    // The same program with the copy, chosen for the post or as the
    // machine's controller.
    let mine = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "dialect": controller}),
    );
    assert_eq!(text(&mine), builtin);
    assert_eq!(mine["label"], json!("Shop grbl"));
    assert_eq!(mine["dialect"], json!("my:shop-grbl"));
    assert_eq!(
        mine["my_post"],
        json!({"name": "Shop grbl", "version": 1, "base": "grbl"})
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(&controller)}),
    );
    assert_eq!(
        text(&query(&doc, json!({"query": "cam_post", "setup": 1}))),
        builtin
    );
    // Explicit edits: a header line of its own and M2 at the end.
    let mut edited = post.clone();
    edited["milling"]["header"] = json!(["G90 G94 G17", "G40", "{units}", "{work_offset}"]);
    edited["milling"]["program_end"] = json!(["M2"]);
    let put = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "shop-grbl", "post": edited}),
    );
    assert_eq!(put["version"], json!(2));
    let written = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    let expected = builtin
        .replacen("G90 G94 G17\n", "G90 G94 G17\nG40\n", 1)
        .strip_suffix("M30\n")
        .unwrap()
        .to_owned()
        + "M2\n";
    assert_eq!(written, expected);
    // Put again unchanged: the same version.
    let again = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "shop-grbl", "post": edited}),
    );
    assert_eq!(again["version"], json!(2));
    // Refused while the machine writes with it.
    assert_eq!(
        refused(
            &mut doc,
            json!({"cmd": "cam_my_post_delete", "id": "shop-grbl"})
        ),
        "A machine or a setup writes with the post: choose another controller for it first."
    );
}

#[test]
fn a_lathe_s_copy_posts_as_its_dialect_and_writes_its_edits() {
    let mut doc = turned();
    let builtin_post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let builtin = text(&builtin_post);
    assert!(builtin.starts_with("%\nO2001 (SETUP 1)\n"), "{builtin}");
    let (controller, post) = save_as_my_post(&mut doc, "fanuc_turning", "Shop lathe");
    assert_eq!(controller, "my:shop-lathe");
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe(&controller)}),
    );
    let mine = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(text(&mine), builtin);
    // Read back as the Fanuc control reads it, the same cycles.
    assert_eq!(mine["cycles"], builtin_post["cycles"]);
    assert_eq!(mine["extension"], json!("nc"));
    // The program's number without its name, the tool change position by
    // G30: written, and read back as the Fanuc control reads it.
    let mut edited = post.clone();
    edited["turning"]["start"] = json!(["%", "O{number}"]);
    edited["turning"]["change_position"] = json!("g30");
    command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "shop-lathe", "post": edited}),
    );
    let written = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    assert!(written.starts_with("%\nO2001\n("), "{written}");
    assert!(written.contains("\nG30 U0. W0.\nT0"), "{written}");
    assert!(!builtin.contains("G30"), "{builtin}");
}

#[test]
fn a_missing_newer_or_other_kind_of_post_is_refused_and_the_controller_kept() {
    let mut doc = milled();
    // A post the design does not keep.
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router("my:gone")}),
    );
    assert_eq!(
        query_refused(&doc, json!({"query": "cam_post", "setup": 1})),
        "The controller is a post of your own that this design does not keep: put the post \
         into the design again (Save as My Post, or from the library) or choose another \
         controller."
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["controller"],
        json!("my:gone")
    );
    // A turning post on a mill.
    let (turning, _) = save_as_my_post(&mut doc, "fanuc_turning", "Lathe post");
    assert_eq!(
        query_refused(
            &doc,
            json!({"query": "cam_post", "setup": 1, "dialect": turning})
        ),
        "The post of your own the machine writes with is a turning post: a milling machine \
         needs a milling post."
    );
    // A post a newer MitCad saved: not taken in, and refused when a design
    // file brings it.
    let (controller, post) = save_as_my_post(&mut doc, "grbl", "Shop grbl");
    let mut newer = post.clone();
    newer["revision"] = json!(2);
    let newer_message = "This post was saved by a newer MitCad, which writes programs in ways \
                         this MitCad does not know: it refuses to post with it rather than \
                         write the program differently.";
    assert_eq!(
        refused(
            &mut doc,
            json!({"cmd": "cam_my_post_put", "id": "shop-grbl", "post": newer})
        ),
        newer_message
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(&controller)}),
    );
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let posts = file["cam"]["posts"].as_array_mut().unwrap();
    let stored = posts.iter_mut().find(|p| p["id"] == "shop-grbl").unwrap();
    stored["post"]["revision"] = json!(2);
    let mut reopened = Document::from_json(&file.to_string(), MockKernel::default())
        .unwrap_or_else(|e| panic!("the design does not open: {e}"));
    reopened.recompute();
    assert_eq!(
        query_refused(&reopened, json!({"query": "cam_post", "setup": 1})),
        newer_message
    );
    let machines = query(&reopened, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["controller"],
        json!("my:shop-grbl")
    );
    // Listed with what is wrong with it.
    let dialects = query(&reopened, json!({"query": "cam_dialects"}));
    let listed = dialects["dialects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "my:shop-grbl")
        .unwrap()
        .clone();
    assert_eq!(listed["problem"], json!(newer_message));
}

/// Records what `cam_post` gave as written on `date`, with `text` (the
/// text written).
fn record(doc: &mut Document<MockKernel>, post: &Value, text: &str, date: &str) {
    let mut record = post["record"].clone();
    record["text"] = json!(text);
    record["date"] = json!(date);
    command(
        doc,
        json!({"cmd": "cam_post_record", "setup": 1, "record": record}),
    );
}

#[test]
fn a_repeat_post_is_compared_with_the_program_last_posted() {
    let mut doc = milled();
    let first = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(first["compare"], json!({"state": "first"}));
    assert_eq!(first["record"]["dialect"], json!("grbl"));
    let written = text(&first);
    record(&mut doc, &first, &written, "2026-12-01");
    // The same output: nothing to compare.
    let same = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(same["compare"]["state"], json!("same"));
    assert_eq!(same["compare"]["posted"], json!("2026-12-01"));
    // The program as an earlier post wrote it (M2 where this one writes
    // M30): the same toolpaths and choices, the changed line.
    let earlier = written.strip_suffix("M30\n").unwrap().to_owned() + "M2\n";
    record(&mut doc, &first, &earlier, "2026-12-01");
    let lines = written.lines().count();
    let changed = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let compare = &changed["compare"];
    assert_eq!(compare["state"], json!("post_changed"));
    assert_eq!(compare["changed"], json!(1));
    assert_eq!(
        compare["changes"],
        json!([{"old_line": lines, "new_line": lines, "old": ["M2"], "new": ["M30"]}])
    );
    assert_eq!(compare["complete"], json!(true));
    assert_eq!(compare["toolpaths_changed"], json!(false));
    assert_eq!(compare["choices_changed"], json!(false));
    // Reopened from its file: the record is kept, the comparison the same;
    // without a record (cancelled, or the file not written) it stays.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    for _ in 0..2 {
        let again = query(&reopened, json!({"query": "cam_post", "setup": 1}));
        assert_eq!(again["compare"], changed["compare"]);
    }
    // Other posting choices and other toolpaths are told apart.
    let inches = query(
        &reopened,
        json!({"query": "cam_post", "setup": 1, "units": "inches"}),
    );
    assert_eq!(inches["compare"]["state"], json!("choices_changed"));
    assert!(inches["compare"].get("changes").is_none());
    let setups = query(&reopened, json!({"query": "cam_setups"}));
    assert_eq!(
        setups["setups"][0]["last_post"],
        json!({"date": "2026-12-01", "dialect": "grbl", "units": "millimetres",
               "lines": lines})
    );
    let contour = setups["setups"][0]["operations"][0]["id"].clone();
    command(
        &mut reopened,
        json!({"cmd": "cam_operation_edit", "operation": contour,
               "changes": {"cutting": {"feed": 900}}}),
    );
    let other = query(&reopened, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(other["compare"]["state"], json!("toolpaths_changed"));
    assert_eq!(other["compare"]["toolpaths_changed"], json!(true));
    // A successful write becomes the program the next post compares with.
    let now = text(&other);
    record(&mut reopened, &other, &now, "2026-12-02");
    let next = query(&reopened, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(next["compare"]["state"], json!("same"));
    assert_eq!(next["compare"]["posted"], json!("2026-12-02"));
    // The record is no input of the toolpaths: they stay up to date.
    command(&mut reopened, json!({"cmd": "cam_generate", "setup": 1}));
    record(&mut reopened, &next, &now, "2026-12-03");
    let ops = query(&reopened, json!({"query": "cam_operations", "setup": 1}));
    for op in ops["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

#[test]
fn a_lathe_s_repeat_post_is_compared_too() {
    let mut doc = turned();
    let first = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(first["compare"], json!({"state": "first"}));
    let written = text(&first);
    let earlier = written.replacen("G50 S3000", "G50 S2500", 1);
    assert_ne!(earlier, written);
    record(&mut doc, &first, &earlier, "2026-12-01");
    let changed = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(changed["compare"]["state"], json!("post_changed"));
    assert_eq!(
        changed["compare"]["changes"][0]["old"],
        json!(["G50 S2500"])
    );
    assert_eq!(
        changed["compare"]["changes"][0]["new"],
        json!(["G50 S3000"])
    );
}

#[test]
fn a_post_goes_to_the_project_library_and_comes_with_its_machine() {
    let project = unique_temp_dir("cam-my-post-project");
    let folder = project.display().to_string();
    let mut doc = milled();
    let (controller, _) = save_as_my_post(&mut doc, "grbl", "Shop grbl");
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(&controller)}),
    );
    let builtin_like = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_my_post_to_library", "id": "shop-grbl", "library": "project",
               "project": folder}),
    );
    let path = std::path::PathBuf::from(saved["path"].as_str().unwrap());
    assert!(path.starts_with(&project));
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains("\"format\": \"mitcad-cam-post\""), "{file}");
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );
    let library = query(&doc, json!({"query": "cam_library", "project": folder}));
    let posts = library["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1, "{library}");
    assert_eq!(posts[0]["id"], json!("shop-grbl"));
    assert_eq!(posts[0]["controller"], json!("my:shop-grbl"));
    assert_eq!(posts[0]["in_design"], json!(true));
    // Another design takes the machine and the post comes with it.
    let mut other = block();
    command(
        &mut other,
        json!({"cmd": "cam_machine_from_library", "library": "project", "id": "router",
               "project": folder}),
    );
    let dialects = query(&other, json!({"query": "cam_dialects"}));
    assert!(
        dialects["dialects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == "my:shop-grbl"),
        "{dialects}"
    );
    command(
        &mut other,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    for operation in [
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -11}}),
        json!({"kind": {"type": "drill"}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
               "depths": {"bottom": -11}}),
    ] {
        command(
            &mut other,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    assert_eq!(
        text(&query(&other, json!({"query": "cam_post", "setup": 1}))),
        builtin_like
    );
    // Taken from the library by itself as well.
    let mut third = block();
    let copied = command(
        &mut third,
        json!({"cmd": "cam_my_post_from_library", "library": "project", "id": "shop-grbl",
               "project": folder}),
    );
    assert_eq!(copied["controller"], json!("my:shop-grbl"));
    remove_temp(&project);
}

/// The program's code (setup sheets SS1d): one comment line in a built-in
/// milling post; none in a lathe's program.
#[test]
fn a_milling_program_starts_with_its_code_and_a_lathe_program_does_not() {
    let doc = milled();
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let written = text(&post);
    let code = post["record"]["code"].as_str().unwrap().to_owned();
    let lines: Vec<&str> = written
        .lines()
        .filter(|l| l.contains("MitCad program code"))
        .collect();
    assert_eq!(lines.len(), 1, "{written}");
    assert!(lines[0].contains(&code), "{written}");
    let sheet = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}));
    assert_eq!(sheet["code"], json!(code));
    // The same program posts with the same code; in inches another one.
    let again = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(again["record"]["code"], json!(code));
    let inches = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "units": "inches"}),
    );
    assert_ne!(inches["record"]["code"], json!(code));

    let turned = turned();
    let post = query(&turned, json!({"query": "cam_post", "setup": 1}));
    let turned_text = text(&post);
    assert!(
        !turned_text.contains("MitCad program code"),
        "{turned_text}"
    );
    assert!(post["record"].get("code").is_none(), "{post}");
    let sheet = query(&turned, json!({"query": "cam_setup_sheet", "setup": 1}));
    assert!(sheet.get("code").is_none(), "{sheet}");
}
