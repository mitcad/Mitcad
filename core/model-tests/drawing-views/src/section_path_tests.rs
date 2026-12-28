// SPDX-License-Identifier: MIT
//! Offset and angled sections, and a placed section's line and arrows
//! edited (mitcad#3954): Section View's path of corners keeps one cutting
//! path that the kernel cuts in legs, its mark stepped or bent on the
//! parent; a section's line drawn again keeps the view, its letters and the
//! way it looks; each arrow moves along its end leg, its letter with it, the
//! cut staying; undo, redo, saving and opening keep them; the PDF, SVG and
//! DXF draw the same mark.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::{CutPath, trim_number};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, ViewKind};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A block 40 x 30 x 20 from the origin and a drawing with its front view
/// at 1:1 in the middle of an A3 sheet at [100, 120]: the block's x 0..40
/// and z 0..20 on the sheet's 80..120 and 110..130.
fn front_view() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    doc
}

/// The corners of an offset line on the front view: along z 2 from x 5 to
/// 15, up to z 8 and along it to x 30 (on the sheet).
const OFFSET: [[f64; 2]; 4] = [[85.0, 112.0], [95.0, 112.0], [95.0, 118.0], [110.0, 118.0]];

/// A section of `cut` along `path` on the front view; its id.
fn path_section(doc: &mut Document<MockKernel>, cut: &str, path: &[[f64; 2]]) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "path": path, "cut": cut, "at": [250, 120]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// A straight section A-A across the front view along an upright line.
fn straight_section(doc: &mut Document<MockKernel>) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// A view of the first sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The section's mark on its parent: its chain lines in turn, how many
/// thick strokes it has, and its letters' places (the line's start's
/// first).
struct Mark {
    chain: Vec<[[f64; 2]; 2]>,
    thick: usize,
    letters: Vec<[f64; 2]>,
}

fn mark(doc: &Document<MockKernel>) -> Mark {
    let groups =
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "section-line")
        .cloned()
        .unwrap_or_else(|| panic!("no section line: {groups}"));
    let items = group["items"].as_array().unwrap();
    Mark {
        chain: items
            .iter()
            .filter(|i| i["pen"] == "chain")
            .map(|i| [point(&i["line"][0]), point(&i["line"][1])])
            .collect(),
        thick: items.iter().filter(|i| i["pen"] == "thick").count(),
        letters: items
            .iter()
            .filter(|i| i.get("text").is_some())
            .map(|i| point(&i["at"]))
            .collect(),
    }
}

/// The section view's kind as the design keeps it.
fn kind(doc: &Document<MockKernel>, id: u64) -> ViewKind {
    let d: &Drawing = doc.find_drawing("D1").unwrap();
    d.sheets[0].view(id as u32).unwrap().kind.clone()
}

/// The cutting path the kernel was last given.
fn last_path(doc: &Document<MockKernel>) -> CutPath {
    doc.kernel()
        .projected_paths
        .borrow()
        .iter()
        .rev()
        .find_map(Clone::clone)
        .expect("a cutting path given to the kernel")
}

#[test]
fn an_offset_section_cuts_in_legs_along_one_path() {
    let mut doc = front_view();
    // Clicks a little off square are squared to the first leg.
    let clicked = [[85.0, 112.0], [95.0, 112.0], [95.2, 118.0], [110.0, 118.3]];
    let id = path_section(&mut doc, "offset", &clicked);
    assert_eq!(view(&doc, id)["cut"], "offset");
    assert_eq!(view(&doc, id)["label"], "SECTION A-A");
    let ViewKind::Section {
        path: Some(path),
        normal,
        ..
    } = kind(&doc, id)
    else {
        panic!("a section of more than one leg");
    };
    assert_eq!(path.corners.len(), 4);
    // Its plane is the first leg's: the view looks down on the cut.
    assert!(near(normal[2], 1.0), "{normal:?}");
    // The kernel cuts each leg within its stretch, at its own depth, the
    // first and last open across the whole parent.
    let CutPath::Offset { legs, .. } = last_path(&doc) else {
        panic!("an offset cut");
    };
    assert_eq!(legs.len(), 2);
    assert!(legs[0].from.is_infinite() && legs[1].to.is_infinite());
    assert!(near(legs[0].to, 10.0) && near(legs[1].from, 10.0));
    assert!(near(legs[1].depth - legs[0].depth, 6.0));

    // Its mark runs through its corners, across the whole view at its ends
    // and 6 mm beyond them to its arrows, thick at its ends and at each
    // bend.
    let m = mark(&doc);
    let expected = [
        [[74.0, 112.0], [95.0, 112.0]],
        [[95.0, 112.0], [95.0, 118.0]],
        [[95.0, 118.0], [126.0, 118.0]],
    ];
    assert_eq!(m.chain.len(), 3, "{:?}", m.chain);
    for (got, want) in m.chain.iter().zip(&expected) {
        assert!(
            near2(got[0], want[0]) && near2(got[1], want[1]),
            "{got:?} {want:?}"
        );
    }
    assert_eq!(m.thick, 2 + 2 * 2);
    assert_eq!(m.letters.len(), 2);
    // Its handles: the cut's corners on the sheet, the arrows' ends.
    let handles = view(&doc, id)["cut_line"].clone();
    assert_eq!(handles["kind"], "offset");
    assert!(near2(point(&handles["corners"][2]), OFFSET[2]), "{handles}");
    assert!(
        near2(point(&handles["ends"][1]), [126.0, 118.0]),
        "{handles}"
    );
    assert!(
        near2(point(&handles["outward"][0]), [-1.0, 0.0]),
        "{handles}"
    );
}

#[test]
fn an_angled_section_bends_and_its_second_arrow_is_square_to_its_leg() {
    let mut doc = front_view();
    let id = path_section(
        &mut doc,
        "angled",
        &[[85.0, 112.0], [100.0, 112.0], [110.0, 122.0]],
    );
    assert_eq!(view(&doc, id)["cut"], "angled");
    let CutPath::Aligned(cut) = last_path(&doc) else {
        panic!("an aligned cut");
    };
    let h = std::f64::consts::FRAC_1_SQRT_2;
    // The second leg's plane cuts on the first's side of the line; its
    // part is turned about the bend into the first's plane.
    let [first, second] = cut.legs.as_slice() else {
        panic!("two legs: {cut:?}");
    };
    assert!(
        near(second.along[0], h) && near(second.along[2], h),
        "{cut:?}"
    );
    assert!(
        near(second.normal[0], -h) && near(second.normal[2], h),
        "{cut:?}"
    );
    assert!(first.from.is_infinite() && second.to.is_infinite());
    // The mark: two legs, thick at its ends and its bend; the second
    // arrow's end along the second leg.
    let m = mark(&doc);
    assert_eq!(m.chain.len(), 2);
    assert_eq!(m.thick, 2 + 2);
    let handles = view(&doc, id)["cut_line"].clone();
    assert!(near2(point(&handles["outward"][1]), [h, h]), "{handles}");
    // Legs in line make no bend.
    let refusal = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "path": [[85, 112], [100, 112], [110, 112]], "cut": "angled", "at": [250, 60]}),
    );
    assert!(refusal.contains("meet at an angle"), "{refusal}");
    // An offset line along one depth only is no offset section.
    let refusal = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "path": [[85, 112], [100, 112], [110, 112]], "cut": "offset", "at": [250, 60]}),
    );
    assert!(refusal.contains("two depths"), "{refusal}");
}

#[test]
fn a_section_line_drawn_again_keeps_its_view_letters_and_sight() {
    let mut doc = front_view();
    let id = straight_section(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 0, "by": [3, 4]}}),
    );
    let ViewKind::Section {
        normal: before,
        letter,
        ..
    } = kind(&doc, id)
    else {
        panic!("a section");
    };
    // Its ends dragged the other way round: it still looks as it looked.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "line": [[100, 128], [100, 112]]}),
    );
    assert_eq!(
        undo_label(&doc),
        "Edit the section line of view 2 of Drawing1"
    );
    let ViewKind::Section {
        origin,
        normal,
        letter: same_letter,
        path,
        ..
    } = kind(&doc, id)
    else {
        panic!("a section");
    };
    assert_eq!(normal, before);
    assert!(near(origin[0], 20.0), "{origin:?}");
    assert_eq!(same_letter, letter);
    assert!(path.is_none());
    assert_eq!(
        view(&doc, id)["letter_offsets"],
        json!([[3.0, 4.0], [0.0, 0.0]])
    );
    let edited = mark(&doc);
    assert!(near(edited.chain[0][0][0], 100.0), "{:?}", edited.chain);

    // Undone and done again.
    command(&mut doc, json!({"cmd": "undo"}));
    let ViewKind::Section { origin, .. } = kind(&doc, id) else {
        panic!("a section");
    };
    assert!(near(origin[0], 15.0), "{origin:?}");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(mark(&doc).chain, edited.chain);

    // Drawn again as an offset line: the same view, now of more legs.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "path": OFFSET, "cut": "offset"}),
    );
    assert_eq!(view(&doc, id)["cut"], "offset");
    assert_eq!(mark(&doc).chain.len(), 3);

    // Saved and opened again: the path, the letters and the mark as they
    // were.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][1]["kind"];
    assert_eq!(stored["path"]["kind"], "offset", "{stored}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(mark(&loaded).chain, mark(&doc).chain);
    assert_eq!(mark(&loaded).letters, mark(&doc).letters);

    // A view of another kind has no section line to draw again.
    let refusal = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "line": [[100, 128], [100, 112]]}),
    );
    assert!(refusal.contains("section line"), "{refusal}");
}

#[test]
fn an_arrow_moves_along_its_leg_its_letter_with_it_and_the_cut_stays() {
    let mut doc = front_view();
    let id = path_section(&mut doc, "offset", &OFFSET);
    let before = mark(&doc);
    let cut = last_path(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "arrow_move": {"end": 1, "by": 4}}),
    );
    assert_eq!(undo_label(&doc), "Move an arrow of view 2 of Drawing1");
    assert_eq!(view(&doc, id)["arrow_offsets"], json!([0.0, 4.0]));
    let moved = mark(&doc);
    // The line's end, where its arrow stands, 4 mm further away; its letter
    // with it; the other end and its letter as they were.
    assert!(
        near2(moved.chain[2][1], [130.0, 118.0]),
        "{:?}",
        moved.chain
    );
    assert!(near2(moved.chain[0][0], before.chain[0][0]));
    assert!(near2(
        moved.letters[1],
        [before.letters[1][0] + 4.0, before.letters[1][1]]
    ));
    assert!(near2(moved.letters[0], before.letters[0]));
    // The cut is the same.
    assert_eq!(last_path(&doc), cut);

    // Closer to the view: not into the cut, at its end at the nearest.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "arrow_move": {"end": 0, "by": -20}}),
    );
    assert!(
        near2(mark(&doc).chain[0][0], [80.0, 112.0]),
        "{:?}",
        mark(&doc).chain
    );
    // Each letter still dragged on its own, following its arrow.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 0, "by": [0, -3]}}),
    );
    let dragged = mark(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "arrow_reset": 0}),
    );
    assert_eq!(undo_label(&doc), "Reset an arrow of view 2 of Drawing1");
    let reset = mark(&doc);
    assert!(near2(reset.chain[0][0], before.chain[0][0]));
    assert!(near2(
        reset.letters[0],
        [dragged.letters[0][0] - 6.0, dragged.letters[0][1]]
    ));

    // Looked at the other way: a path keeps its start, its arrows and its
    // letters at their own ends.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flip": true}),
    );
    assert_eq!(view(&doc, id)["arrow_offsets"], json!([0.0, 4.0]));
    let flipped = mark(&doc);
    assert!(near2(flipped.chain[2][1], [130.0, 118.0]));
    // Only a section has arrows to move.
    let refusal = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "arrow_move": {"end": 0, "by": 2}}),
    );
    assert!(refusal.contains("arrows"), "{refusal}");
}

#[test]
fn the_exports_draw_the_stepped_mark() {
    let mut doc = front_view();
    path_section(&mut doc, "offset", &OFFSET);
    let m = mark(&doc);
    let dir = mitcad_model::testing::unique_temp_dir("section-path");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name).to_string_lossy().into_owned();
        command(
            doc,
            json!({"cmd": "export_drawing", "path": path, "drawing": "D1"}),
        );
        path
    };
    // The PDF: each leg of the chain line as the sheet draws it.
    let pdf = std::fs::read(export(&mut doc, "sheet.pdf")).unwrap();
    let text = String::from_utf8_lossy(&pdf).into_owned();
    let n = |v: f64| trim_number(v, 4);
    for [a, b] in &m.chain {
        let line = format!("{} {} m {} {} l S", n(a[0]), n(a[1]), n(b[0]), n(b[1]));
        assert!(text.contains(&line), "{line}");
    }
    // The SVG and the DXF: both letters.
    let svg = std::fs::read_to_string(export(&mut doc, "sheet.svg")).unwrap();
    assert!(
        svg.matches(">A</text>").count() >= 2,
        "the letters in the SVG"
    );
    let dxf = std::fs::read_to_string(export(&mut doc, "sheet.dxf")).unwrap();
    assert!(dxf.matches("\nA\r\n").count() + dxf.matches("\nA\n").count() >= 2);
    std::fs::remove_dir_all(&dir).ok();
}
