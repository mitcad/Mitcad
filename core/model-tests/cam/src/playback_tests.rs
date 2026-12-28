// SPDX-License-Identifier: MIT
//! `cam_playback` (docs/cam.md "Simulation playback"): a session's stock
//! at any place, given whole once and then as the nodes changed, forwards
//! and backwards; the session kept while nothing changes and made again
//! when the design does. On the mock kernel's box (40 x 30 x 10).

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A mill with a 10 mm (1) and a 6 mm (3) end mill; Facing 1 to -1 with
/// T1, Facing 2 to -2.5 with T3.
fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 10000, "spin_up_seconds": 2,
                                "nose_diameter": 60, "nose_length": 80},
                    "max_feed": 6000, "rapid_feed": 6000,
                    "tool_changer": {"kind": "controller"}},
                "tools": {"tools": [
                    {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
                     "flute_length": 25, "length": 40,
                     "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}},
                    {"number": 3, "name": "6 mm end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 15, "length": 30,
                     "cutting": {"spindle_rpm": 9000, "feed": 800, "plunge_feed": 200}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill",
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -2.5}}},
        ]),
    );
    doc
}

fn runs(v: &Value) -> Vec<i64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_i64().unwrap())
        .collect()
}

/// Applies runs (whole, or changes with `0, -n` for unchanged nodes).
fn apply(heights: &mut [i64], runs: &[i64]) {
    let mut k = 0usize;
    for pair in runs.chunks(2) {
        let n = pair[1].unsigned_abs() as usize;
        if pair[1] > 0 {
            for h in &mut heights[k..k + n] {
                *h = pair[0];
            }
        }
        k += n;
    }
    assert_eq!(k, heights.len(), "the runs cover the grid");
}

fn expand(runs: &[i64]) -> Vec<i64> {
    let mut out = Vec::new();
    for pair in runs.chunks(2) {
        out.extend(std::iter::repeat_n(pair[0], pair[1] as usize));
    }
    out
}

#[test]
fn a_session_gives_the_stock_anywhere_as_changes() {
    let doc = part();
    let first = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                                   "at": {"done": 0}}),
    );
    assert_eq!(first["full"], json!(true), "{}", first["grid"]);
    let session = first["session"].as_u64().unwrap();
    let total = first["moves"].as_u64().unwrap() as usize;
    assert!(total > 10);
    // The operations' first moves.
    let ops = first["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0]["first"], json!(0));
    assert_eq!(
        ops[1]["first"].as_u64().unwrap(),
        ops[0]["moves"].as_u64().unwrap()
    );
    // Before the cut: the stock as it was.
    let initial = expand(&runs(&first["initial"]));
    let mut shown = expand(&runs(&first["heights"]));
    assert_eq!(shown, initial);
    // Forwards, back, half a move, to the end and back to the start: the
    // changes applied give what a new session gives whole.
    let places = [
        (5, 0.0),
        (total / 2, 0.0),
        (3, 0.5),
        (total, 0.0),
        (total - 2, 0.25),
        (0, 0.0),
        (7, 1.0),
    ];
    for (done, fraction) in places {
        let step = query(
            &doc,
            json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                                      "session": session, "at": {"done": done, "fraction": fraction}}),
        );
        assert_eq!(step["full"], json!(false));
        assert_eq!(step["session"].as_u64(), Some(session), "the same session");
        apply(&mut shown, &runs(&step["runs"]));
        // Asked without the session: whole.
        let whole = query(
            &doc,
            json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                                       "at": {"done": done, "fraction": fraction}}),
        );
        assert_eq!(whole["full"], json!(true));
        assert_eq!(
            shown,
            expand(&runs(&whole["heights"])),
            "at {done} + {fraction}"
        );
        assert_eq!(step["tip"], whole["tip"]);
        // The whole answer became what the session last gave: carry on
        // from it.
        shown = expand(&runs(&whole["heights"]));
    }
    // In finer units than a micrometre: the same heights.
    let fine = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000, "per_mm": 100_000,
                                   "at": {"done": 7, "fraction": 1.0}}),
    );
    let fine = expand(&runs(&fine["heights"]));
    assert_eq!(fine.len(), shown.len());
    assert!(
        fine.iter()
            .zip(&shown)
            .all(|(fine, micrometres)| (fine - 100 * micrometres).abs() <= 50)
    );
    // At the end something was cut; the tip is the last move's end.
    let end = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    assert_ne!(expand(&runs(&end["heights"])), initial);
    assert_eq!(end["at"]["done"].as_u64(), Some(total as u64));
    assert!(
        end["remaining"].is_object(),
        "the material left over the part"
    );
}

#[test]
fn a_change_to_the_design_makes_a_new_session() {
    let mut doc = part();
    let a = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    let b = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                               "session": a["session"]}),
    );
    assert_eq!(a["session"], b["session"]);
    assert_eq!(b["full"], json!(false));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3, "changes": {"depths": {"bottom": -3}}}),
    );
    let c = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                               "session": a["session"]}),
    );
    assert_ne!(c["session"], a["session"]);
    assert_eq!(c["full"], json!(true));
    // Another grid: a new session too.
    let d = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 10000,
                               "session": c["session"]}),
    );
    assert_ne!(d["session"], c["session"]);
}

/// The toolpaths kept at a revision (S4d) are those computed afresh: the
/// same program again, a new one after an edit (equal to a new document's
/// with the edit), the old one back by undo, also after Generate.
#[test]
fn kept_toolpaths_follow_every_change() {
    let post = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let deeper = |doc: &mut Document<MockKernel>| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": 3, "changes": {"depths": {"bottom": -3}}}),
        );
    };
    let mut doc = part();
    let first = post(&doc);
    // Computed once for the timeline, kept for the post.
    query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    assert_eq!(post(&doc), first);
    assert_eq!(post(&part()), first, "kept = computed afresh");
    deeper(&mut doc);
    let edited = post(&doc);
    assert_ne!(edited, first, "an edit is computed again");
    let mut fresh = part();
    deeper(&mut fresh);
    assert_eq!(edited, post(&fresh));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(post(&doc), edited, "Generate's revision computes the same");
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(post(&doc), first, "undo brings the first program back");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(post(&doc), edited);
}

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// A block 40 x 30 x 10 (the mock turns it as a box) on a two-axis lathe
/// spinning up in 1.5 s: faced and roughed with tool 1, finished with
/// tool 2.
fn turned() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "lathe",
                "machine": {
                    "name": "Lathe", "controller": "fanuc_turning",
                    "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                    "spindle": {"min_rpm": 50, "max_rpm": 3000, "spin_up_seconds": 1.5,
                                "nose_diameter": 0, "nose_length": 0},
                    "max_feed": 5000, "rapid_feed": 20000,
                    "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "Roughing", "shape": {"kind": "turning", "nose_radius": 0.8},
                     "diameter": 20, "flute_length": 3, "length": 30},
                    {"number": 2, "name": "Finishing", "shape": {"kind": "turning", "nose_radius": 0.4},
                     "diameter": 20, "flute_length": 3, "length": 30}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "turn_face"}, "tool": 1}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "turn_finish", "side": "outside"}, "tool": 2}},
        ]),
    );
    doc
}

#[test]
fn a_lathe_setups_timeline_matches_generate_and_changes_at_the_turret() {
    let mut doc = turned();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let t = query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    assert_eq!(t["turning"], json!(true));
    assert!(t["machine_origin"].is_null());
    let ops = t["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 3, "{t}");
    let made = generated["setups"][0]["operations"].as_array().unwrap();
    for (timed, made) in ops.iter().zip(made) {
        let minutes = made["duration"].as_f64().unwrap();
        let seconds = timed["duration"].as_f64().unwrap();
        assert!(
            (seconds - minutes * 60.0).abs() < 1e-3,
            "{}: {seconds} s, {minutes} min",
            timed["name"]
        );
        // Feed moves carry the spindle's speed and the feed per rev.
        let row = timed["moves"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m[2] != json!("rapid"))
            .unwrap();
        assert_eq!(row.as_array().unwrap().len(), 9, "{row}");
        let (feed, rpm, per_rev) = (
            row[3].as_f64().unwrap(),
            row[7].as_f64().unwrap(),
            row[8].as_f64().unwrap(),
        );
        assert!((feed - rpm * per_rev).abs() < 1e-6);
    }
    let kinds: Vec<&str> = t["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "reposition",
            "tool_change",
            "spin_up",
            "reposition",
            "tool_change",
            "spin_up",
            "reposition"
        ]
    );
    assert_eq!(t["events"][4]["change"], json!("controller"));
    assert_eq!(
        (t["tool_changes"].as_u64(), t["operator_stops"].as_u64()),
        (Some(2), Some(0))
    );
}

/// Applies a lathe answer's radii (whole or as changes).
fn apply_radii(inner: &mut [i64], outer: &mut [i64], radii: &Value) {
    apply(inner, &runs(&radii["inner"]));
    apply(outer, &runs(&radii["outer"]));
}

#[test]
fn a_lathe_session_gives_the_turned_section_anywhere_as_changes() {
    let doc = turned();
    let first = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "at": {"done": 0}}),
    );
    assert_eq!(first["turning"], json!(true));
    assert_eq!(first["full"], json!(true));
    let session = first["session"].as_u64().unwrap();
    let total = first["moves"].as_u64().unwrap() as usize;
    let n = first["section"].as_array().unwrap().len();
    assert!(n > 100 && total > 5, "{n} nodes, {total} moves");
    let mut inner = expand(&runs(&first["initial"]["inner"]));
    let mut outer = expand(&runs(&first["initial"]["outer"]));
    assert_eq!(inner.len(), n);
    assert_eq!(
        (
            expand(&runs(&first["heights"]["inner"])),
            expand(&runs(&first["heights"]["outer"]))
        ),
        (inner.clone(), outer.clone())
    );
    let places = [
        (total / 2, 0.5),
        (3, 0.0),
        (total, 0.0),
        (1, 0.25),
        (total - 1, 1.0),
    ];
    for (done, fraction) in places {
        let step = query(
            &doc,
            json!({"query": "cam_playback", "setup": 1, "session": session,
                                      "at": {"done": done, "fraction": fraction}}),
        );
        assert_eq!(step["full"], json!(false));
        apply_radii(&mut inner, &mut outer, &step["runs"]);
        let whole = query(
            &doc,
            json!({"query": "cam_playback", "setup": 1, "at": {"done": done, "fraction": fraction}}),
        );
        let (wi, wo) = (
            expand(&runs(&whole["heights"]["inner"])),
            expand(&runs(&whole["heights"]["outer"])),
        );
        assert_eq!((&inner, &outer), (&wi, &wo), "at {done} + {fraction}");
        assert_eq!(step["tip"], whole["tip"]);
        assert_eq!(step["tip"][1], json!(0.0), "in the X-Z plane");
        (inner, outer) = (wi, wo);
    }
    // The end is cam_simulate's turned stock, to the micrometre.
    let end = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    let microns = |v: &Value| -> Vec<i64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| (x.as_f64().unwrap() * 1000.0).round() as i64)
            .collect()
    };
    assert_eq!(
        expand(&runs(&end["heights"]["outer"])),
        microns(&simulated["stock"]["outer"])
    );
    assert_eq!(
        expand(&runs(&end["heights"]["inner"])),
        microns(&simulated["stock"]["inner"])
    );
    assert_eq!(end["left"], simulated["left"]);
    assert_eq!(end["gouges"], simulated["gouges"]);
    assert_eq!(
        end["turret"].as_array().map(Vec::len),
        simulated["turret"].as_array().map(Vec::len)
    );
}

/// The whole answer's stock (`heights`), expanded: a milling setup's
/// heights or a lathe setup's outer radii then inner.
fn whole(answer: &Value) -> Vec<i64> {
    let h = &answer["heights"];
    if h.is_object() {
        let mut v = expand(&runs(&h["outer"]));
        v.extend(expand(&runs(&h["inner"])));
        v
    } else {
        expand(&runs(h))
    }
}

fn ids(answer: &Value) -> Vec<u64> {
    answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

/// Simulate of some operations: from the stock the operations left out
/// before the last one chosen leave (as Post takes them as cut), the end
/// is the whole setup's; from the raw stock it starts from the raw stock;
/// the moves are the selection's timeline's.
fn selections_end_as_the_whole_setup(doc: &Document<MockKernel>, chosen: &[usize], earlier: usize) {
    let all = query(doc, json!({"query": "cam_playback", "setup": 1}));
    let id = ids(&all);
    let picked: Vec<u64> = chosen.iter().map(|&k| id[k]).collect();
    let from_earlier = query(
        doc,
        json!({"query": "cam_playback", "setup": 1, "operations": picked}),
    );
    assert_eq!(
        from_earlier["full"],
        json!(true),
        "a selection is its own session"
    );
    assert_eq!(ids(&from_earlier), picked);
    assert_eq!(from_earlier["selection"]["start"], json!("earlier"));
    assert_eq!(from_earlier["selection"]["earlier_cut"], json!(earlier));
    assert_eq!(whole(&from_earlier), whole(&all), "the whole setup's end");
    let timeline = query(
        doc,
        json!({"query": "cam_timeline", "setup": 1, "operations": picked}),
    );
    let timed: usize = timeline["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["moves"].as_array().unwrap().len())
        .sum();
    assert_eq!(from_earlier["moves"].as_u64(), Some(timed as u64));
    let raw = query(
        doc,
        json!({"query": "cam_playback", "setup": 1, "operations": picked, "start": "raw"}),
    );
    assert_eq!(raw["selection"]["earlier_cut"], json!(0));
    // At the start: the stock as the left-out operations leave it, or the
    // raw stock (the selection may end the same from either).
    let start = query(
        doc,
        json!({"query": "cam_playback", "setup": 1, "operations": picked, "at": {"done": 0}}),
    );
    let raw_start = query(
        doc,
        json!({"query": "cam_playback", "setup": 1, "operations": picked, "start": "raw", "at": {"done": 0}}),
    );
    assert_ne!(whole(&start), whole(&raw_start));
}

#[test]
fn a_selection_plays_from_the_stock_the_left_out_operations_leave() {
    // The 6 mm facing alone, after the 10 mm facing.
    selections_end_as_the_whole_setup(&part(), &[1], 1);
    // The lathe's finish alone (facing and roughing cut first), and the
    // facing with the finish (the roughing between them cut first).
    let lathe = turned();
    selections_end_as_the_whole_setup(&lathe, &[2], 2);
    selections_end_as_the_whole_setup(&lathe, &[0, 2], 1);
}

#[test]
fn a_selection_is_refused_in_simulates_words() {
    let mut doc = part();
    let all = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    let id = ids(&all);
    let refused =
        |doc: &Document<MockKernel>, q: Value| doc.query(&q.to_string()).unwrap_err().to_string();
    let e = refused(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "operations": [999]}),
    );
    assert!(e.contains("to simulate"), "{e}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id[1], "changes": {"suppressed": true}}),
    );
    let e = refused(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "operations": [id[1]]}),
    );
    assert!(e.contains("unsuppress one to simulate it"), "{e}");
}

/// The problems of a session's answer (simulation S5): kind, operation id,
/// index and last.
fn problems(answer: &Value) -> Vec<(String, u64, u64, u64)> {
    answer["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["kind"].as_str().unwrap().to_owned(),
                p["operation"].as_u64().unwrap(),
                p["index"].as_u64().unwrap(),
                p["last"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn the_problems_are_on_the_timeline_at_their_moves() {
    // The box's top is 1 below the stock's: Facing 1 to -1 cuts to it,
    // Facing 2 to -2.5 cuts 1.5 mm into it.
    let mut doc = part();
    let answer = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    let ops = answer["operations"].as_array().unwrap().clone();
    let span = |k: usize| {
        let first = ops[k]["first"].as_u64().unwrap();
        first..first + ops[k]["moves"].as_u64().unwrap()
    };
    let id = |k: usize| ops[k]["id"].as_u64().unwrap();
    let found = problems(&answer);
    assert_eq!(found.len(), 1, "{}", answer["problems"]);
    let (kind, operation, index, last) = &found[0];
    assert_eq!((kind.as_str(), *operation), ("gouge", id(1)));
    assert!(span(1).contains(index) && span(1).contains(last) && index <= last);
    let gouge = &answer["problems"][0];
    let depth = gouge["depth"].as_f64().unwrap();
    assert!((depth - 1.5).abs() < 0.02, "{gouge}");
    assert!(
        gouge["message"]
            .as_str()
            .unwrap()
            .contains("cuts into the part, 1.50 mm deep")
    );
    // The deepest gouge is the remaining material's.
    let end = answer["remaining"]["gouge"].as_f64().unwrap();
    assert!((end - depth).abs() < 1e-9, "{end} vs {depth}");

    // Facing 2 up to the part's top: no problem; the machine's feed down
    // to 900 mm/min: Facing 1's 1000 is over it from its first cut.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id(1), "changes": {"depths": {"bottom": -1}}}),
    );
    let answer = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    assert!(problems(&answer).is_empty(), "{}", answer["problems"]);
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    machine["machine"]["max_feed"] = json!(900);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let answer = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    let found = problems(&answer);
    assert_eq!(found.len(), 1, "{}", answer["problems"]);
    let (kind, operation, index, _) = &found[0];
    assert_eq!((kind.as_str(), *operation), ("feed", id(0)));
    assert!(span(0).contains(index));
    assert!(
        *index > span(0).start,
        "the first move is the rapid to the start"
    );
}

#[test]
fn a_holder_or_the_spindle_in_the_stock_is_a_problem_at_its_move() {
    // T3 2 mm out of the spindle, Facing 2 from -1 to -2.5: simulated
    // alone from the raw stock its spindle nose (60 mm across) comes 0.5 mm
    // below the stock's top beside its passes; from what Facing 1 leaves
    // (all of it at -1) it misses it by 0.5 mm, a near miss within the
    // holder clearance (idea HA1), not a hit.
    let mut doc = part();
    let ops = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    )["operations"]
        .as_array()
        .unwrap()
        .clone();
    let facing2 = ops[1]["id"].as_u64().unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": facing2,
               "changes": {"depths": {"top": -1, "bottom": -2.5}}}),
    );
    let simulate = |doc: &Document<MockKernel>, start: &str| {
        query(
            doc,
            json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                   "operations": [facing2], "start": start}),
        )
    };
    let holders = |answer: &Value| -> Vec<Value> {
        answer["problems"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "holder")
            .cloned()
            .collect()
    };
    // T3 as the design has it (30 mm out): clear either way.
    assert!(holders(&simulate(&doc, "raw")).is_empty());
    for (holder, words) in [
        (None, "the spindle runs into the stock."),
        (Some("BT40-ER32-70"), "the tool holder runs into the stock."),
    ] {
        let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
        let tool = &mut machine["tools"]["tools"][1];
        tool["length"] = json!(2);
        tool["flute_length"] = json!(2);
        tool["holder"] = json!(holder);
        command(
            &mut doc,
            json!({"cmd": "cam_machine_put", "machine": machine}),
        );
        let raw = simulate(&doc, "raw");
        let hits = holders(&raw);
        assert_eq!(hits.len(), 1, "{holder:?}: {}", raw["problems"]);
        let hit = &hits[0];
        assert_eq!(hit["operation"].as_u64(), Some(facing2));
        let moves = raw["moves"].as_u64().unwrap();
        assert!(hit["index"].as_u64().unwrap() < moves, "{hit}");
        let message = hit["message"].as_str().unwrap();
        assert!(message.ends_with(words), "{holder:?}: {message}");
        let earlier = simulate(&doc, "earlier");
        let near = holders(&earlier);
        assert!(
            !near.is_empty()
                && near.iter().all(|h| h["message"]
                    .as_str()
                    .unwrap()
                    .ends_with("comes within 1 mm of the stock.")),
            "{holder:?}: {}",
            earlier["problems"]
        );
    }
}

#[test]
fn a_rapid_that_cuts_only_when_its_operation_runs_alone_is_found() {
    // A drill from -2.5 down to -6 in the middle: its rapid down to its
    // retract, 2 above its top, ends at -0.5. After Facing 1 (down to -1)
    // that is clear; run on its own from the uncut stock (top at 0) it
    // cuts 0.5 deep. Facing 2, run alone, only feeds into the stock.
    let mut doc = part();
    let kinds = |answer: &Value| -> Vec<String> {
        answer["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["kind"].as_str().unwrap().to_owned())
            .filter(|k| k != "gouge")
            .collect()
    };
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(generated["setups"][0]["findings"], json!([]));
    let drill = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill", "canned_cycle": false}, "tool": 3,
            "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
            "depths": {"top": -2.5, "bottom": -6}}}),
    )["operation"]
        .as_u64()
        .unwrap();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let findings = generated["setups"][0]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0]["kind"], "alone");
    assert_eq!(findings[0]["operation"], 2);
    assert_eq!(
        findings[0]["message"],
        "Drill 1: run on its own from uncut stock, a rapid move takes the cutter into the stock."
    );
    // Simulate: no rapid into the stock as the whole program cuts it, the
    // run-alone one at its move.
    let answer = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    // (Facing 2 down to -2.5 cuts into the part, 1 below its top.)
    assert_eq!(kinds(&answer), ["alone"], "{}", answer["problems"]);
    let alone = answer["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "alone")
        .unwrap();
    assert_eq!(alone["operation"].as_u64(), Some(drill));
    assert_eq!(alone["message"], findings[0]["message"]);
    assert!(
        (alone["depth"].as_f64().unwrap() - 0.5).abs() < 0.01,
        "{alone}"
    );
    // Simulated alone from the raw stock, that rapid is a rapid into the
    // stock, and only that.
    let raw = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
               "operations": [drill], "start": "raw"}),
    );
    assert_eq!(kinds(&raw), ["rapid"], "{}", raw["problems"]);
}

/// The `compare` of a playback answer at a place (S6).
fn compared(
    doc: &Document<MockKernel>,
    session: Option<u64>,
    done: usize,
    compare: Value,
) -> Value {
    let mut q = json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                       "at": {"done": done}, "compare": compare});
    if let Some(s) = session {
        q["session"] = json!(s);
    }
    query(doc, q)
}

#[test]
fn the_stock_is_compared_with_the_part_anywhere_as_changes() {
    // The box's top is 1 under the stock's; Facing 2 goes 1.5 into it.
    let doc = part();
    let first = compared(&doc, None, 0, json!({}));
    let session = first["session"].as_u64().unwrap();
    assert_eq!(first["leftover"], json!({"value": 0.0, "agreed": true}));
    let c = &first["compare"];
    assert_eq!(c["part"], json!(true));
    assert_eq!(c["leftover"], json!(0.0));
    assert_eq!(c["tolerance"], json!(0.05));
    // Before the cut: 1 left over the top, nothing gouged.
    let report = &c["report"];
    assert!(report["worst_gouge"].is_null());
    let left = report["worst_left"]["value"].as_f64().unwrap();
    assert!(left >= 1.0 - 1e-9, "{report}");
    let mut shown = expand(&runs(&c["classes"]));
    // Forwards and back: the changes applied give what a new answer gives
    // whole.
    let total = first["moves"].as_u64().unwrap() as usize;
    for done in [total / 3, total, 2, total] {
        let step = compared(&doc, Some(session), done, json!({}));
        apply(&mut shown, &runs(&step["compare"]["runs"]));
        let whole = compared(&doc, None, done, json!({}));
        assert_eq!(
            shown,
            expand(&runs(&whole["compare"]["classes"])),
            "at {done}"
        );
        shown = expand(&runs(&whole["compare"]["classes"]));
    }
    // At the end: the top gouged 1.5 deep (Gouge = 4).
    let end = compared(&doc, Some(session), total, json!({}));
    let gouge = &end["compare"]["report"]["worst_gouge"];
    assert!(
        (gouge["value"].as_f64().unwrap() - 1.5).abs() < 1e-6,
        "{gouge}"
    );
    assert!(shown.contains(&4));
    // Another leftover: classes whole again; 1.0 expected at the start is
    // within over the top.
    let start = compared(&doc, Some(session), 0, json!({"leftover": 1.0}));
    assert!(start["compare"]["classes"].is_array());
    let area = &start["compare"]["report"]["area"];
    assert!(
        area["within"].as_f64().unwrap() >= 40.0 * 30.0 - 1e-6,
        "{area}"
    );
    // Stock to Model at a point 0.4 over the box's top, between nodes.
    let top = first["grid"]["top"].as_f64().unwrap() - 1.0;
    let origin = first["grid"]["origin"].as_array().unwrap();
    let (x, y) = (
        origin[0].as_f64().unwrap() + 2.0 + 17.3,
        origin[1].as_f64().unwrap() + 2.0 + 11.7,
    );
    let probe = compared(&doc, Some(session), 0, json!({"point": [x, y, top + 0.4]}));
    let s2m = &probe["compare"]["stock_to_model"];
    assert!(
        (s2m["distance"].as_f64().unwrap() - 0.4).abs() < 1e-6,
        "{s2m}"
    );
    assert_eq!(s2m["judged"], json!(true));
}

#[test]
fn the_leftover_is_the_operations_stock_to_leave_when_they_agree() {
    // Facing's Stock to Leave is all round.
    let mut doc = part();
    let leftover =
        |doc: &Document<MockKernel>| compared(doc, None, 0, json!({}))["leftover"].clone();
    let ops: Vec<u64> = compared(&doc, None, 0, json!({}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    for &op in &ops {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": op,
                   "changes": {"stock_to_leave": 0.3}}),
        );
    }
    assert_eq!(leftover(&doc), json!({"value": 0.3, "agreed": true}));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": ops[1],
               "changes": {"stock_to_leave": 0.1}}),
    );
    assert_eq!(leftover(&doc), json!({"value": 0.0, "agreed": false}));
}

#[test]
fn a_canceled_comparison_keeps_nothing_and_the_next_answer_is_whole() {
    let doc = &mut part();
    // The session, without a comparison.
    let first = query(
        doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000, "at": {"done": 0}}),
    );
    let session = first["session"].as_u64().unwrap();
    let total = first["moves"].as_u64().unwrap() as usize;
    let ask = json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000,
                     "at": {"done": total}, "session": session, "compare": {}});
    let monitor = std::sync::Arc::new(mitcad_model::RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let refused = doc.query(&ask.to_string()).unwrap_err().to_string();
    assert!(refused.contains("canceled"), "{refused}");
    doc.set_monitor(None);
    // The session was kept, and the stock the canceled answer had with it
    // was not taken as given.
    let next = query(doc, ask);
    assert_eq!(next["session"], json!(session));
    assert_eq!(next["full"], json!(true));
    assert!(next["heights"].is_array(), "{next}");
    let whole = compared(doc, None, total, json!({}));
    assert_eq!(next["compare"]["classes"], whole["compare"]["classes"]);
    assert_eq!(next["compare"]["report"], whole["compare"]["report"]);
}
