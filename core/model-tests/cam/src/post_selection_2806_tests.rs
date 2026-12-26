// SPDX-License-Identifier: MIT
//! Post Process of some of a setup's operations (mitcad#2806, GitHub
//! mitcad/Mitcad#875) through the JSON api on the mock kernel: `cam_post`
//! with `operations`. A milling subset (a rest machining among them) and
//! a turning subset keep the cutting moves they have in the whole
//! program, in the setup's order, with their own tool changes and spindle
//! starts; the program is named for them and for the earlier operations
//! left out. A lathe finish without its roughing is written as moves, not
//! as a G70 pointing at a G71 the program does not have. Manual G-code
//! goes with the operation it follows; a setup handing its part over to
//! the sub-spindle is posted whole; every operation named is the whole
//! program; an empty list, an operation of no setup's and suppressed
//! operations are refused in words.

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

/// `cam_post` of setup 1, the whole setup (`None`) or some operations.
fn post(doc: &Document<MockKernel>, operations: Option<Value>) -> Value {
    let mut asked = json!({"query": "cam_post", "setup": 1});
    if let Some(operations) = operations {
        asked["operations"] = operations;
    }
    query(doc, asked)
}

fn text(post: &Value) -> String {
    post["text"].as_str().unwrap().to_owned()
}

/// The refusal of `cam_post` of setup 1 with `operations`.
fn refused_post(doc: &Document<MockKernel>, operations: Value) -> String {
    let asked = json!({"query": "cam_post", "setup": 1, "operations": operations});
    match doc.query(&asked.to_string()) {
        Ok(answer) => panic!("{asked} was posted: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// Setup 1's operations' ids and names, in its order.
fn operations(doc: &Document<MockKernel>) -> Vec<(u64, String)> {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["id"].as_u64().unwrap(),
                o["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The cutting moves of an operation's part of a program: from its
/// comment line `name` to the next operation's (one of `others`), a
/// manual block or the end, each feed move as its motion mode and its
/// words without the line number, the motion code and the feed word (a
/// modal word a program may write or leave out). Rapids, tool changes,
/// spindle and mode lines are left out: those differ between a whole
/// program and one operation's.
fn cutting_moves(text: &str, name: &str, others: &[String]) -> Vec<String> {
    let start = text
        .find(&format!("{name}\n"))
        .unwrap_or_else(|| panic!("no {name} in\n{text}"))
        + name.len()
        + 1;
    let rest = &text[start..];
    let end = others
        .iter()
        .map(|o| format!("{o}\n"))
        .chain(["(MANUAL CODE BEGIN".to_owned()])
        .filter_map(|o| rest.find(&o))
        .min()
        .unwrap_or(rest.len());
    let mut mode: Option<&str> = None;
    let mut moves = Vec::new();
    for line in rest[..end].lines() {
        let words: Vec<&str> = line
            .split_whitespace()
            .filter(|w| {
                !(w.len() > 1 && w.starts_with('N') && w[1..].chars().all(|c| c.is_ascii_digit()))
            })
            .collect();
        let Some(&first) = words.first() else {
            continue;
        };
        if let Some(m) = motion(first) {
            mode = Some(m);
        } else if !first.starts_with(['X', 'Y', 'Z', 'U', 'W', 'I', 'J', 'K', 'R']) {
            // A tool change, a spindle or mode line, a comment.
            continue;
        }
        match mode {
            Some("G0") | None => {}
            Some(m) => {
                let kept: Vec<&str> = words
                    .iter()
                    .copied()
                    .filter(|&w| motion(w).is_none() && !w.starts_with('F'))
                    .collect();
                moves.push(format!("{m} {}", kept.join(" ")));
            }
        }
    }
    moves
}

/// A motion code's mode: rapid, feed, arcs, threading.
fn motion(word: &str) -> Option<&'static str> {
    match word {
        "G0" | "G00" => Some("G0"),
        "G1" | "G01" => Some("G1"),
        "G2" | "G02" => Some("G2"),
        "G3" | "G03" => Some("G3"),
        "G32" | "G33" => Some("G33"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Milling

/// The block 40 x 30 x 10 with a 12 x 10 pocket profile at (10, 10)
/// (F3); a router on grbl with a 6 mm flat end mill (1) and a 2 mm one
/// (3); one setup: facing, the pocket 3 mm deep with the 6 mm mill and a
/// rest machining of the pocket with the 2 mm one after the operations
/// before it.
fn milled() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
        ]),
    );
    let tool = |number: u32, name: &str, diameter: f64| {
        json!({"number": number, "name": name, "shape": {"kind": "flat"}, "diameter": diameter,
               "flute_length": diameter * 3.0, "length": 25,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                tool(1, "6 mm flat end mill", 6.0),
                tool(3, "2 mm flat end mill", 2.0),
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let area = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    for operation in [
        json!({"kind": {"type": "facing"}, "tool": 1}),
        json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": area,
               "depths": {"bottom": -3, "step_down": 3}}),
        json!({"kind": {"type": "rest", "source": {"kind": "previous_operations"}}, "tool": 3,
               "inputs": area, "depths": {"bottom": -3, "step_down": 3}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// One operation of a milling setup posted (Post Process… on its Browser
/// row), and two: each with the cutting moves it has in the whole program
/// (the rest machining's follow what the operations before it cut), only
/// its tools, the program named for them and the earlier operations left
/// out; `selection` says so, and the setup's program last posted is
/// neither compared nor recorded.
#[test]
fn some_operations_of_a_milling_setup_keep_their_moves_from_the_whole_program() {
    let doc = milled();
    let ops = operations(&doc);
    assert_eq!(ops.len(), 3);
    let comments: Vec<String> = ops.iter().map(|(_, n)| format!("({n})")).collect();
    let (facing, pocket, rest) = (ops[0].0, ops[1].0, ops[2].0);
    let whole_post = post(&doc, None);
    let whole = text(&whole_post);
    assert!(whole_post.get("compare").is_some(), "{whole_post}");
    assert!(whole_post.get("selection").is_none(), "{whole_post}");

    // The rest machining alone, after the facing and the pocket.
    let only = post(&doc, Some(json!([rest])));
    let alone = text(&only);
    assert!(
        alone.contains(&format!(
            "(Setup 1: {} only [after 2 earlier operations])\n",
            ops[2].1
        )),
        "{alone}"
    );
    for left_out in [comments[0].as_str(), comments[1].as_str(), "(T1 "] {
        assert!(!alone.contains(left_out), "{left_out} in {alone}");
    }
    assert!(alone.contains("(T3 "), "{alone}");
    let moves = cutting_moves(&alone, &comments[2], &comments);
    assert!(!moves.is_empty(), "{alone}");
    assert_eq!(moves, cutting_moves(&whole, &comments[2], &comments));
    assert_eq!(
        only["selection"],
        json!({"operations": [rest], "names": [ops[2].1], "earlier": 2,
               "name": format!("Setup 1: {} only (after 2 earlier operations)", ops[2].1)})
    );
    assert!(only.get("compare").is_none(), "{only}");
    assert!(only.get("record").is_none(), "{only}");
    // The experimental notice, as in every program.
    assert!(alone.contains("(WARNING: "), "{alone}");

    // The pocket and the facing asked out of order: in the setup's order,
    // nothing before them left out.
    let two = text(&post(&doc, Some(json!([pocket, facing]))));
    let named = format!("(Setup 1: {}, {} only)\n", ops[0].1, ops[1].1);
    assert!(two.contains(&named), "{two}");
    assert!(
        two.find(comments[0].as_str()) < two.find(comments[1].as_str()),
        "{two}"
    );
    assert!(!two.contains(comments[2].as_str()), "{two}");
    for comment in &comments[..2] {
        assert_eq!(
            cutting_moves(&two, comment, &comments),
            cutting_moves(&whole, comment, &comments),
            "{comment}"
        );
    }

    // Every operation named is the whole program.
    let all = post(&doc, Some(json!([facing, pocket, rest])));
    assert_eq!(text(&all), whole);
    assert!(all.get("selection").is_none(), "{all}");
}

/// The refusals in words: no operations, an operation that is not the
/// setup's, and operations that are all suppressed.
#[test]
fn an_empty_or_wrong_selection_of_operations_is_refused_in_words() {
    let mut doc = milled();
    let ops = operations(&doc);
    assert_eq!(
        refused_post(&doc, json!([])),
        "Choose the operations to post: none were chosen."
    );
    assert_eq!(
        refused_post(&doc, json!([ops[0].0, 999])),
        "An operation to post is not one of the setup's: post the operations of each setup \
         from that setup."
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": ops[0].0,
               "changes": {"suppressed": true}}),
    );
    assert_eq!(
        refused_post(&doc, json!([ops[0].0])),
        "The chosen operations are suppressed: unsuppress one to post it, or post the setup."
    );
    // A suppressed one with one that runs: the one that runs.
    let posted = text(&post(&doc, Some(json!([ops[0].0, ops[1].0]))));
    assert!(!posted.contains(&format!("({})\n", ops[0].1)), "{posted}");
    assert!(posted.contains(&format!("({})\n", ops[1].1)), "{posted}");
}

// ---------------------------------------------------------------------------
// Turning

/// A two-axis lathe on a Fanuc control (or `controller`) with a turning
/// tool, a parting blade and a threading tool.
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
             "diameter": 20, "flute_length": 25, "length": 30},
            {"number": 3, "name": "Thread", "shape": {"kind": "threading", "angle": 60},
             "diameter": 16, "flute_length": 2, "length": 30}
        ]}
    })
}

/// The block 40 x 30 x 10 turned on the lathe, canned cycles on or off:
/// facing, roughing, finishing, a thread and parting off.
fn turned(controller: &str, cycles: bool) -> Document<MockKernel> {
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
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe(controller)}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "post": {"canned_cycles": cycles},
            "lathe": {"program_number": 2001}
        }}),
    );
    for operation in [
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 40, "z_start": 0, "z_end": -8},
               "tool": 3}),
        json!({"kind": {"type": "turn_part_off"}, "tool": 2, "turning": {"peck": 3}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// The operations' comment lines as a lathe program writes them.
fn turning_comments(ops: &[(u64, String)]) -> Vec<String> {
    ops.iter()
        .map(|(_, n)| format!("({})", n.to_uppercase()))
        .collect()
}

/// The finish alone on the Fanuc control with canned cycles (to run again
/// after the roughing was measured): no G70, whose G71 is not in the
/// program, but the finish's moves, the same as the whole program writes
/// them with cycles off; its own tool change and spindle start; named for
/// itself after the two operations before it.
#[test]
fn a_lathe_finish_alone_is_written_as_moves_without_the_roughing_cycle() {
    let doc = turned("fanuc_turning", true);
    let ops = operations(&doc);
    let comments = turning_comments(&ops);
    assert_eq!(
        comments[..4],
        [
            "(TURN FACING 1)",
            "(TURN ROUGHING 1)",
            "(TURN FINISHING 1)",
            "(THREADING 1)"
        ]
    );
    let finish = ops[2].0;
    let whole = text(&post(&doc, None));
    assert!(whole.contains("G70 P"), "{whole}");

    let only = post(&doc, Some(json!([finish])));
    let alone = text(&only);
    assert!(
        alone.starts_with(
            "%\nO2001 (SETUP 1: TURN FINISHING 1 ONLY [AFTER 2 EARLIER OPERATIONS])\n"
        ),
        "{alone}"
    );
    for left_out in [
        "G70",
        "G71",
        "T0202",
        "T0303",
        comments[0].as_str(),
        comments[1].as_str(),
        comments[3].as_str(),
        comments[4].as_str(),
    ] {
        assert!(!alone.contains(left_out), "{left_out} in {alone}");
    }
    assert_eq!(only["cycles"], json!([]), "{only}");
    // Its tool change and spindle start, the program's start and end.
    let lines: Vec<&str> = alone.lines().collect();
    let change = lines.iter().position(|l| *l == "T0101").expect("T0101");
    assert!(
        lines[change..]
            .iter()
            .any(|l| l.starts_with("G96 S") && l.ends_with(" M3")),
        "{alone}"
    );
    assert!(alone.contains("\nM30\n"), "{alone}");
    assert!(alone.ends_with("%\n"), "{alone}");
    assert!(alone.contains("(WARNING: "), "{alone}");

    // The finish's moves as the whole program writes them without cycles.
    let longhand = turned("fanuc_turning", false);
    let longhand = text(&post(&longhand, None));
    let moves = cutting_moves(&alone, &comments[2], &comments);
    assert!(!moves.is_empty(), "{alone}");
    assert_eq!(moves, cutting_moves(&longhand, &comments[2], &comments));
    // Roughing and finishing together: the cycles as in the whole program.
    let both = post(&doc, Some(json!([ops[1].0, finish])));
    let kinds: Vec<&str> = both["cycles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c[0].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["G71", "G70"], "{both}");
}

/// The roughing and the thread on LinuxCNC, asked out of order: in the
/// setup's order, each with the moves it has in the whole program; the
/// finish between them left out and counted; every operation named is
/// the whole program.
#[test]
fn some_operations_of_a_lathe_setup_keep_their_moves_from_the_whole_program() {
    let doc = turned("linuxcnc_turning", false);
    let ops = operations(&doc);
    let comments = turning_comments(&ops);
    let whole = text(&post(&doc, None));
    let only = post(&doc, Some(json!([ops[3].0, ops[1].0])));
    let text_only = text(&only);
    assert!(
        text_only.contains(
            "(SETUP 1: TURN ROUGHING 1, THREADING 1 ONLY [AFTER 2 EARLIER OPERATIONS])\n"
        ),
        "{text_only}"
    );
    assert!(
        text_only.find(&comments[1]) < text_only.find(&comments[3]),
        "{text_only}"
    );
    for left_out in [&comments[0], &comments[2], &comments[4]] {
        assert!(
            !text_only.contains(left_out.as_str()),
            "{left_out} in {text_only}"
        );
    }
    assert!(text_only.contains("T1 M6 G43\n"), "{text_only}");
    assert!(text_only.contains("T3 M6 G43\n"), "{text_only}");
    for comment in [&comments[1], &comments[3]] {
        let moves = cutting_moves(&text_only, comment, &comments);
        assert!(!moves.is_empty(), "{comment} in {text_only}");
        assert_eq!(
            moves,
            cutting_moves(&whole, comment, &comments),
            "{comment}"
        );
    }
    assert_eq!(only["selection"]["earlier"], json!(2), "{only}");

    let ids: Vec<u64> = ops.iter().map(|(id, _)| *id).collect();
    assert_eq!(text(&post(&doc, Some(json!(ids)))), whole);
}

/// Manual G-code goes with the operation it follows: left out with an
/// operation left out, written after one posted; a block after an
/// operation the setup does not have is still refused.
#[test]
fn manual_code_goes_with_the_operation_it_follows() {
    let mut doc = turned("fanuc_turning", false);
    let ops = operations(&doc);
    let set_manual = |doc: &mut Document<MockKernel>, manual: Value| {
        doc.command(
            &json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
                "lathe": {"program_number": 2001, "manual_code": manual}
            }})
            .to_string(),
        )
    };
    set_manual(
        &mut doc,
        json!([
            {"name": "Measure", "after": ops[1].0, "text": "M0 (MEASURE THE DIAMETER)"},
            {"name": "Bar pull", "after": ops[4].0, "text": "M64 P1\nG4 P2.\nM65 P1"}
        ]),
    )
    .unwrap();
    let whole = text(&post(&doc, None));
    assert!(whole.contains("MANUAL CODE BEGIN: MEASURE"), "{whole}");
    assert!(whole.contains("MANUAL CODE BEGIN: BAR PULL"), "{whole}");

    // The finish alone: the roughing's block left out with it.
    let finish = post(&doc, Some(json!([ops[2].0])));
    let alone = text(&finish);
    assert!(!alone.contains("MANUAL CODE"), "{alone}");
    assert!(!alone.contains("M0 "), "{alone}");
    assert!(finish.get("manual").is_none(), "{finish}");

    // The roughing and parting off: both blocks, each after its own.
    let both = post(&doc, Some(json!([ops[1].0, ops[4].0])));
    let both_text = text(&both);
    let rough = both_text.find("(TURN ROUGHING 1)").unwrap();
    let measure = both_text.find("MANUAL CODE BEGIN: MEASURE").unwrap();
    let parting = both_text.find("(PARTING OFF 1)").unwrap();
    let pull = both_text.find("MANUAL CODE BEGIN: BAR PULL").unwrap();
    assert!(
        rough < measure && measure < parting && parting < pull,
        "{both_text}"
    );
    assert!(
        both_text.contains("M64 P1\nG4 P2.\nM65 P1\n"),
        "{both_text}"
    );
    assert_eq!(both["manual"].as_array().map(Vec::len), Some(2), "{both}");

    // A block after an operation the setup does not have: still refused.
    let wrong = set_manual(
        &mut doc,
        json!([{"name": "Lost", "after": 999, "text": "M0"}]),
    )
    .unwrap_err()
    .to_string();
    assert!(
        wrong.contains("The manual G-code Lost follows an operation the setup does not have."),
        "{wrong}"
    );
}

/// A setup that hands its part over to the sub-spindle is posted whole:
/// some of its operations are refused in words, the whole setup posts.
#[test]
fn a_setup_handing_over_to_the_sub_spindle_is_posted_whole() {
    let doc = crate::sub_live_tests::block();
    let ops = operations(&doc);
    assert_eq!(
        refused_post(&doc, json!([ops[0].0])),
        "A setup that hands the part over to the sub-spindle is posted whole: post the setup."
    );
    let ids: Vec<u64> = ops.iter().map(|(id, _)| *id).collect();
    assert_eq!(text(&post(&doc, Some(json!(ids)))), text(&post(&doc, None)));
}

/// Manual G-code in a milling setup (PT4): the setup's own `manual_code`,
/// written before the operation after the one it follows with the
/// spindle and the coolant off, kept in place when that operation is
/// deleted, left out with it when posting some operations; grbl writes
/// it, Estlcam refuses it in words; the setup without blocks posts as
/// before, and its simulation is unchanged by them.
#[test]
fn a_milling_setup_writes_its_manual_g_code_between_the_operations() {
    let mut doc = milled();
    let ops = operations(&doc);
    let before = text(&post(&doc, None));
    let simulated =
        |doc: &Document<MockKernel>| query(doc, json!({"query": "cam_simulate", "setup": 1}));
    let sim_before = simulated(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": [
            {"name": "Clamp change", "after": ops[0].0, "text": "M0 (move the clamp)\n\nG4 P1"},
            {"name": "Blow off", "after": ops[2].0, "text": "M0 (blow the chips out)"}
        ]}}),
    );
    let whole = text(&post(&doc, None));
    let facing = whole.find(&format!("({})", ops[0].1)).unwrap();
    let clamp = whole
        .find("(MANUAL CODE BEGIN: Clamp change, not simulated or read back)")
        .unwrap();
    let pocket = whole.find(&format!("({})", ops[1].1)).unwrap();
    let blow = whole.find("(MANUAL CODE BEGIN: Blow off").unwrap();
    let end = whole.rfind("M30").unwrap();
    assert!(
        facing < clamp && clamp < pocket && pocket < blow && blow < end,
        "{whole}"
    );
    assert!(
        whole.contains("M5\nM9\n(MANUAL CODE BEGIN: Clamp change"),
        "{whole}"
    );
    assert!(
        whole.contains("M0 (move the clamp)\nG4 P1\n(MANUAL CODE END)\nG90 G94 G17\nG21\nG54\n"),
        "{whole}"
    );
    // Only the blocks' lines added: every operation cuts as before.
    assert_eq!(simulated(&doc), sim_before);
    let comments: Vec<String> = ops.iter().map(|(_, name)| format!("({name})")).collect();
    for comment in &comments {
        let moves = cutting_moves(&whole, comment, &comments);
        assert!(!moves.is_empty(), "{comment} in {whole}");
        assert_eq!(
            moves,
            cutting_moves(&before, comment, &comments),
            "{comment}"
        );
    }

    // The pocket alone: the facing's block left out with the facing.
    let alone = text(&post(&doc, Some(json!([ops[1].0]))));
    assert!(!alone.contains("Clamp change"), "{alone}");

    // Estlcam writes none: refused in words.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "estlcam"}}),
    );
    let refused_post = doc
        .query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused_post.contains("Estlcam does not write manual G-code here"),
        "{refused_post}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": null}}),
    );

    // The facing deleted: its block comes first.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": ops[0].0}),
    );
    let setup = query(&doc, json!({"query": "cam_setups"}));
    let manual = &setup["setups"][0]["manual_code"];
    assert_eq!(manual[0]["name"], "Clamp change", "{setup}");
    assert!(manual[0].get("after").is_none(), "{setup}");

    // A block after an operation the setup does not have: refused.
    let wrong = doc
        .command(
            &json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": [
                {"name": "Lost", "after": 999, "text": "M0"}
            ]}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        wrong.contains("The manual G-code Lost follows an operation the setup does not have."),
        "{wrong}"
    );
    // Cleared: the program as before.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": []}}),
    );
    let cleared = text(&post(&doc, None));
    assert!(!cleared.contains("MANUAL CODE"), "{cleared}");
    // The program without the blocks posts as before they were set (the
    // facing deleted: the same as a fresh design without it).
    let mut fresh = milled();
    command(
        &mut fresh,
        json!({"cmd": "cam_operation_delete", "operation": ops[0].0}),
    );
    assert_eq!(cleared, text(&post(&fresh, None)));
}

/// Feed Height (LK4a) on the pocket: its rapids down end at the Feed
/// Height and the plunge feeds from there; the facing and the rest
/// machining untouched; above the retract height refused in the
/// operation's error; cleared, the program as before.
#[test]
fn a_feed_height_ends_the_rapid_down_where_the_feed_starts() {
    let mut doc = milled();
    let ops = operations(&doc);
    let before = text(&post(&doc, None));
    let moves = |doc: &Document<MockKernel>, id: u64| -> Vec<Value> {
        let paths = query(
            doc,
            json!({"query": "cam_toolpaths", "setup": 1, "operations": [id]}),
        );
        paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap_or_else(|| panic!("{paths}"))
            .clone()
    };
    // Where each rapid followed by a feed move down ends.
    let feed_starts = |moves: &[Value]| -> Vec<f64> {
        moves
            .windows(2)
            .filter(|w| {
                w[0]["kind"] == json!("rapid")
                    && w[1]["kind"] != json!("rapid")
                    && w[1]["to"][2].as_f64() < w[0]["to"][2].as_f64()
            })
            .map(|w| w[0]["to"][2].as_f64().unwrap())
            .collect()
    };
    let pocket = ops[1].0;
    let others = [ops[0].0, ops[2].0].map(|id| (id, moves(&doc, id)));
    let old = feed_starts(&moves(&doc, pocket));
    assert!(!old.is_empty());
    let top = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": pocket}),
    );
    let retract = top["values"]["retract"]["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{top}"));
    let stock_top = top["values"]["top"]["value"].as_f64().unwrap();
    assert!(
        old.iter().all(|z| (z - retract).abs() < 1e-9),
        "{old:?} {retract}"
    );
    assert_eq!(top["values"]["feed_height"]["source"], "retract", "{top}");

    let feed_height = stock_top + 0.5;
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket,
               "changes": {"heights": {"feed": feed_height}}}),
    );
    let new = feed_starts(&moves(&doc, pocket));
    assert!(
        !new.is_empty() && new.iter().all(|z| (z - feed_height).abs() < 1e-9),
        "{new:?}"
    );
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": pocket}),
    );
    assert_eq!(values["values"]["feed_height"]["source"], "set", "{values}");
    // The other operations untouched.
    for (id, as_before) in &others {
        assert_eq!(&moves(&doc, *id), as_before, "operation {id}");
    }
    assert_ne!(text(&post(&doc, None)), before);

    // Above the retract height: the operation's error says so.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket,
               "changes": {"heights": {"feed": retract + 5.0}}}),
    );
    let paths = query(
        &doc,
        json!({"query": "cam_toolpaths", "setup": 1, "operations": [pocket]}),
    );
    let error = paths["operations"][0]["error"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        error.contains("The feed height must not be above the retract height."),
        "{paths}"
    );

    // Cleared: as before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket,
               "changes": {"heights": {}}}),
    );
    assert_eq!(text(&post(&doc, None)), before);
}
