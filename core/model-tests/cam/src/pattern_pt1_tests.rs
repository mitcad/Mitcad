// SPDX-License-Identifier: MIT
//! Toolpath patterns (PT1): a run of a setup's operations cut again at more
//! places. The block of `machined()` (stock 40 x 30, Facing, Pocket,
//! Contour, Drill on the router) with patterns: the copies and the spacing
//! worked out, the post, the simulation and the checks seeing every copy,
//! the refusals, and the patterns kept whole as operations move.

use super::*;

fn id_of(doc: &Document<MockKernel>, name: &str) -> u32 {
    operations(doc)
        .iter()
        .find(|o| o["name"] == json!(name))
        .and_then(|o| o["id"].as_u64())
        .unwrap_or_else(|| panic!("no operation {name}")) as u32
}

fn set_patterns(doc: &mut Document<MockKernel>, patterns: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": patterns}}),
    );
}

fn linuxcnc(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
}

fn post_text(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The block with Contour 1 and Drill 1 in a Linear pattern of three.
fn patterned(extra: Value) -> Document<MockKernel> {
    let mut doc = machined();
    linuxcnc(&mut doc);
    let mut pattern = json!({"name": "Plates", "operations": [id_of(&doc, "Contour 1"), id_of(&doc, "Drill 1")],
                             "kind": {"type": "linear", "count": 3}});
    if let (Some(p), Some(e)) = (pattern.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            p.insert(k.clone(), v.clone());
        }
    }
    set_patterns(&mut doc, json!([pattern]));
    doc
}

#[test]
fn a_pattern_without_a_spacing_puts_its_copies_the_stock_and_10_mm_apart() {
    let doc = patterned(json!({}));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let pattern = &setups["setups"][0]["patterns"][0];
    // The stock is 40 mm along X: 50 mm apart.
    assert_eq!(pattern["count"], json!(3));
    assert_eq!(pattern["spacings"], json!([50.0]));
    let shifts: Vec<Value> = pattern["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["shift"].clone())
        .collect();
    assert_eq!(
        shifts,
        vec![json!([0.0, 0.0]), json!([50.0, 0.0]), json!([100.0, 0.0])]
    );
}

#[test]
fn the_post_writes_every_copy_by_operation_and_no_pattern_posts_as_before() {
    let before = {
        let mut doc = machined();
        linuxcnc(&mut doc);
        post_text(&doc)
    };
    let mut doc = patterned(json!({}));
    let text = post_text(&doc);
    for name in [
        "(Contour 1, copy 1 of 3)",
        "(Contour 1, copy 3 of 3)",
        "(Drill 1, copy 2 of 3)",
    ] {
        assert!(text.contains(name), "{name}: {text}");
    }
    // Order by operation: each tool changed once.
    // (In the code's lines: a comment, the program's code, may hold "M6".)
    let changes = |t: &str| {
        t.lines()
            .filter(|l| !l.starts_with('(') && l.contains("M6"))
            .count()
    };
    assert_eq!(changes(&text), changes(&before), "{text}");
    // The drill's hole (20, 15) at every copy.
    for x in ["G0 X20 Y15\n", "G0 X70\n", "G0 X120\n"] {
        assert!(text.contains(x), "{x}: {text}");
    }
    // No patterns again: the program as before.
    set_patterns(&mut doc, json!([]));
    assert_eq!(post_text(&doc), before);
}

#[test]
fn the_simulation_cuts_every_copy_and_no_rapid_runs_into_a_copy() {
    let doc = patterned(json!({}));
    let sim = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining", "alone": true}),
    );
    // The stock grid spans the three copies: 0 to 140 mm along X.
    let grid = &sim["grid"];
    let width = grid["step"][0].as_f64().unwrap() * (grid["nx"].as_f64().unwrap() - 1.0);
    assert!((width - 140.0).abs() < 1e-6, "{grid}");
    assert_eq!(sim["rapid_cuts"], json!([]), "{sim}");
    assert_eq!(sim["rapid_cuts_alone"], json!([]), "{sim}");
    // Two more copies of the contour and the drill cut (the facing and
    // the pocket, a large share, only once).
    let single = {
        let mut one = machined();
        linuxcnc(&mut one);
        query(
            &one,
            json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
        )["removed"]
            .as_f64()
            .unwrap()
    };
    let removed = sim["removed"].as_f64().unwrap();
    assert!(removed > 1.5 * single, "{removed} vs {single}");
    // A place in a copy: until copy 2's contour.
    let contour = id_of(&doc, "Contour 1");
    let until = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining",
               "until": {"operation": contour, "move": 0, "copy": 2}}),
    );
    assert_eq!(until["until"]["copy"], json!(2), "{until}");
    let gone = doc.query(
        &json!({"query": "cam_simulate", "setup": 1, "result": "remaining",
                "until": {"operation": contour, "move": 0, "copy": 9}})
        .to_string(),
    );
    assert!(
        format!("{gone:?}").contains("That copy of the operation"),
        "{gone:?}"
    );
}

#[test]
fn the_timeline_and_the_findings_say_which_copy() {
    let doc = patterned(json!({"order": "preserve_order", "skipped": [2]}));
    let timeline = query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    let rows: Vec<(String, Value)> = timeline["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["name"].as_str().unwrap().to_owned(), o["copy"].clone()))
        .collect();
    let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Facing 1",
            "Pocket 1",
            "Contour 1, copy 1 of 3",
            "Drill 1, copy 1 of 3",
            "Contour 1, copy 3 of 3",
            "Drill 1, copy 3 of 3",
        ]
    );
    assert_eq!(rows[0].1, Value::Null);
    assert_eq!(rows[4].1, json!(3));
}

fn refused_patterns(doc: &mut Document<MockKernel>, patterns: Value) -> String {
    refused(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": patterns}}),
    )
}

#[test]
fn patterns_that_cannot_be_cut_are_refused_in_words() {
    let mut doc = machined();
    let pocket = id_of(&doc, "Pocket 1");
    let contour = id_of(&doc, "Contour 1");
    let drill = id_of(&doc, "Drill 1");
    let e = refused_patterns(&mut doc, json!([{"operations": [pocket, drill]}]));
    assert!(
        e.contains("must stand together") && e.contains("Contour 1"),
        "{e}"
    );
    let e = refused_patterns(
        &mut doc,
        json!([{"name": "A", "operations": [contour]}, {"name": "B", "operations": [contour, drill]}]),
    );
    assert!(e.contains("one pattern only"), "{e}");
    let e = refused_patterns(&mut doc, json!([{"operations": [999]}]));
    assert!(e.contains("does not have"), "{e}");
    let e = refused_patterns(&mut doc, json!([{"operations": []}]));
    assert!(e.contains("no operations"), "{e}");
    let e = refused_patterns(
        &mut doc,
        json!([{"operations": [contour], "kind": {"type": "linear", "count": 0}}]),
    );
    assert!(e.contains("at least 1"), "{e}");
    let e = refused_patterns(
        &mut doc,
        json!([{"operations": [contour], "kind": {"type": "grid", "direction": [1, 0], "direction2": [2, 0]}}]),
    );
    assert!(e.contains("along each other"), "{e}");
    let e = refused_patterns(
        &mut doc,
        json!([{"operations": [contour], "kind": {"type": "linear", "spacing": "-5 mm"}}]),
    );
    assert!(e.contains("more than zero"), "{e}");
    let e = refused_patterns(
        &mut doc,
        json!([{"operations": [contour], "skipped": [1, 2]}]),
    );
    assert!(e.contains("keep at least one"), "{e}");
}

#[test]
fn moves_deletes_and_copies_keep_a_pattern_whole() {
    let mut doc = patterned(json!({}));
    let contour = id_of(&doc, "Contour 1");
    let drill = id_of(&doc, "Drill 1");
    // Out of the run between them: refused.
    let facing = id_of(&doc, "Facing 1");
    let e = refused(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": facing, "index": 2}),
    );
    assert!(e.contains("must stand together"), "{e}");
    // A copy of a member is a member, right after it.
    let copy = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": contour}),
    );
    let copy_id = copy["operation"]
        .as_u64()
        .or_else(|| copy.as_u64())
        .unwrap() as u32;
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(
        setups["setups"][0]["patterns"][0]["operations"],
        json!([contour, drill, copy_id])
    );
    // Deleted members leave it; the last one takes it away.
    for id in [copy_id, contour, drill] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": id}),
        );
    }
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert!(setups["setups"][0].get("patterns").is_none(), "{setups}");
}

#[test]
fn a_work_offset_per_copy_writes_g55_and_g56_with_copy_1s_moves() {
    let doc = patterned(json!({"work_offsets": true}));
    let text = post_text(&doc);
    let at = text.find("(Drill 1, copy 3 of 3)").unwrap();
    let rest = &text[at..];
    assert!(rest.contains("G56"), "{text}");
    // Copy 3's hole written where copy 1's is.
    assert!(rest.contains("X20 Y15") && !rest.contains("X120"), "{text}");
    assert!(text.contains("G55"), "{text}");
    // Back to G54 before the end.
    let end = text.rfind("G54").unwrap();
    assert!(end > at, "{text}");
}

#[test]
fn the_player_lists_each_copy_and_finds_no_problem_in_a_clean_pattern() {
    let doc = patterned(json!({}));
    let first = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 40000, "at": {"done": 0}}),
    );
    let ops = first["operations"].as_array().unwrap();
    let copies: Vec<Value> = ops.iter().map(|o| o["copy"].clone()).collect();
    assert_eq!(
        copies,
        vec![
            Value::Null,
            Value::Null,
            json!(1),
            json!(2),
            json!(3),
            json!(1),
            json!(2),
            json!(3)
        ]
    );
    let contour = id_of(&doc, "Contour 1");
    assert_eq!(ops[3]["id"], json!(contour));
    // The stock of the three copies, 0 to 140 mm along X.
    let grid = &first["grid"];
    let width = grid["step"][0].as_f64().unwrap() * (grid["nx"].as_f64().unwrap() - 1.0);
    assert!((width - 140.0).abs() < 1e-6, "{grid}");
    let problems = first["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .all(|p| p["kind"] != json!("rapid") && p["kind"] != json!("alone")),
        "{problems:?}"
    );
}

#[test]
fn a_rest_machining_in_a_pattern_needs_what_it_follows_in_the_pattern_too() {
    let mut doc = machined();
    linuxcnc(&mut doc);
    let pocket = id_of(&doc, "Pocket 1");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Rest 1", "tool": 1,
            "kind": {"type": "rest", "source": {"kind": "operation", "operation": pocket}}}}),
    );
    let rest = id_of(&doc, "Rest 1");
    // The rest alone in the pattern: its copies would come down into
    // stock the pocket never cut. Refused by the post and the simulation.
    set_patterns(&mut doc, json!([{"name": "Plates", "operations": [rest]}]));
    let post = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    let e = format!("{post:?}");
    assert!(
        e.contains("Rest 1 follows Pocket 1, which is not in the pattern Plates"),
        "{e}"
    );
    let sim =
        doc.query(&json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}).to_string());
    assert!(
        format!("{sim:?}").contains("Add Pocket 1 to the pattern"),
        "{sim:?}"
    );
    // With the pocket (and what stands between) in the pattern: posted.
    let ids: Vec<u32> = ["Pocket 1", "Contour 1", "Drill 1", "Rest 1"]
        .iter()
        .map(|n| id_of(&doc, n))
        .collect();
    set_patterns(&mut doc, json!([{"name": "Plates", "operations": ids}]));
    let text = post_text(&doc);
    assert!(text.contains("(Rest 1, copy 2 of 2)"), "{text}");
}

#[test]
fn copies_closer_than_the_stock_is_wide_are_a_warning_only() {
    let doc = patterned(json!({}));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert!(setups["setups"][0]["patterns"][0].get("warning").is_none());
    // 20 mm apart, the stock 40 mm along X: overlapping, still posted.
    let doc = patterned(json!({"kind": {"type": "linear", "count": 3, "spacing": "20 mm"}}));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let warning = setups["setups"][0]["patterns"][0]["warning"]
        .as_str()
        .unwrap_or("");
    assert!(warning.contains("their stock overlaps"), "{setups}");
    assert!(post_text(&doc).contains("(Drill 1, copy 3 of 3)"));
}

#[test]
fn a_post_of_some_copies_writes_only_those_and_says_so() {
    // Idea B3: cut part 3 again after a broken tool.
    let doc = patterned(json!({}));
    let post = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "copies": [3]}),
    );
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("copy 3 only"), "{text}");
    assert!(text.contains("(Contour 1, copy 3 of 3)"), "{text}");
    assert!(text.contains("(Drill 1, copy 3 of 3)"), "{text}");
    for gone in ["copy 1 of 3", "copy 2 of 3"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    // Copy 3's hole only.
    assert!(text.contains("X120") && !text.contains("X70"), "{text}");
    // The setup is unchanged: every copy posts again.
    assert!(post_text(&doc).contains("copy 1 of 3"));
    // Copies 2 and 3, from 2 on.
    let two = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "copies": [2, 3]}),
    );
    let text = two["text"].as_str().unwrap();
    assert!(text.contains("copies 2, 3 only"), "{text}");
    assert!(!text.contains("copy 1 of 3"), "{text}");
    // Refused in words: no such copy, none named, no pattern.
    for (copies, words) in [
        (json!([4]), "There is no copy 4: the pattern has 3 copies."),
        (json!([]), "Name the copies to post"),
    ] {
        let r = doc.query(&json!({"query": "cam_post", "setup": 1, "copies": copies}).to_string());
        assert!(format!("{r:?}").contains(words), "{words}: {r:?}");
    }
    let mut plain = machined();
    linuxcnc(&mut plain);
    let r = plain.query(&json!({"query": "cam_post", "setup": 1, "copies": [1]}).to_string());
    assert!(format!("{r:?}").contains("no toolpath pattern"), "{r:?}");
}
