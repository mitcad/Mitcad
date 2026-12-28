// SPDX-License-Identifier: MIT
//! Cross-sections (mitcad#3892, ISO 128-44): a section's type, a section
//! view (what lies in the plane and behind it) or a cross-section (only
//! what lies in the plane), and a cross-section's placement, removed
//! beside its parent or revolved onto its line. The type changes by
//! editing the view and survives saving; drawings from before open with
//! their sections as they were.
//!
//! The mock kernel draws a box's edges, a section's what lies behind its
//! plane of them and its cut face, and a cross-section's cut face and its
//! sides alone.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::{CutPath, trim_number};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, SectionPlacement, SectionType, ViewKind};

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A block 40 x 30 x 20 from the origin that the section plane x = 20
/// cuts, and a post 10 x 10 x 40 at x 60..70 behind that plane (on the
/// side the section keeps), which it does not cut; a drawing with their
/// front view at 1:1.
fn block_and_post() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [60, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().cuts_sections.set(true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 200], "scale": "1:1"}),
    );
    doc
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

/// The front view's place: the model's origin on the sheet (its x the
/// model's x, its y the model's z).
fn front_place(doc: &Document<MockKernel>) -> [f64; 2] {
    point(&view(doc, 1)["place"])
}

/// The section line along the model's z at x = 20 on the front view, two
/// sheet points.
fn line(doc: &Document<MockKernel>) -> Value {
    let p = front_place(doc);
    json!([[p[0] + 20.0, p[1] + 5.0], [p[0] + 20.0, p[1] + 15.0]])
}

/// A section of the front view along `line`, with its extra fields; its
/// id.
fn section(doc: &mut Document<MockKernel>, extra: Value) -> u64 {
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "line": line(doc)});
    for (k, v) in extra.as_object().unwrap() {
        add[k] = v.clone();
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// The sheet's groups.
fn groups(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .clone()
}

/// The lines of the view group `id` (its outlines and hatching): their
/// pens and ends, sheet mm.
fn lines(doc: &Document<MockKernel>, id: &str) -> Vec<(String, [f64; 2], [f64; 2])> {
    let all = groups(doc);
    let group = all
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == id)
        .unwrap_or_else(|| panic!("no view group {id}: {all:?}"));
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item.get("line").is_some())
        .map(|item| {
            (
                item["pen"].as_str().unwrap_or_default().to_owned(),
                point(&item["line"][0]),
                point(&item["line"][1]),
            )
        })
        .collect()
}

/// The box of the view group's lines on the sheet: lowest and highest
/// corner.
fn extent(doc: &Document<MockKernel>, id: &str) -> ([f64; 2], [f64; 2]) {
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (_, a, b) in lines(doc, id) {
        for p in [a, b] {
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    assert!(low[0].is_finite(), "view group {id} has no lines");
    (low, high)
}

fn size(doc: &Document<MockKernel>, id: &str) -> [f64; 2] {
    let (low, high) = extent(doc, id);
    [high[0] - low[0], high[1] - low[1]]
}

fn kind(doc: &Document<MockKernel>, id: u64) -> ViewKind {
    let d: &Drawing = doc.find_drawing("D1").unwrap();
    d.sheets[0].view(id as u32).unwrap().kind.clone()
}

#[test]
fn a_cross_section_has_nothing_behind_its_plane_where_a_section_view_does() {
    let mut doc = block_and_post();
    // The same cutting line: a section view, then a cross-section.
    let full = section(&mut doc, json!({"at": [300, 200]}));
    let cross = section(
        &mut doc,
        json!({"at": [300, 80], "section_type": "cross_section"}),
    );
    assert_eq!(view(&doc, full)["section_type"], "view");
    assert_eq!(view(&doc, full)["placement"], "removed");
    assert_eq!(view(&doc, cross)["section_type"], "cross_section");
    assert_eq!(view(&doc, cross)["placement"], "removed");
    assert_eq!(view(&doc, cross)["label"], "SECTION B-B");

    // The section view: the block's cut face (30 deep, 20 high) and the
    // post behind it, 40 high. The cross-section: the cut face alone.
    let seen = size(&doc, "view-section");
    assert!(near(seen[1], 40.0), "{seen:?}");
    let cut = size(&doc, "view-V3");
    assert!(near(cut[0], 30.0) && near(cut[1], 20.0), "{cut:?}");
    // Its outline: the cut face's four sides, wide, and its hatching.
    let outline: Vec<_> = lines(&doc, "view-V3")
        .into_iter()
        .filter(|(pen, _, _)| pen != "hatch")
        .collect();
    assert_eq!(outline.len(), 4, "{outline:?}");
    assert!(
        lines(&doc, "view-V3")
            .iter()
            .any(|(pen, _, _)| pen == "hatch"),
        "the cut face is hatched"
    );
    // The kernel was asked for a cross-section of the same plane.
    let planes = doc.kernel().projected_sections.borrow().clone();
    let asked: Vec<_> = planes.iter().flatten().collect();
    assert!(asked.iter().any(|p| p.cross_section), "{asked:?}");
    assert!(asked.iter().any(|p| !p.cross_section), "{asked:?}");
    let (a, b) = (asked[0], asked[asked.len() - 1]);
    assert!(near(a.normal[0], b.normal[0]) && near(a.origin[0], b.origin[0]));

    // PDF output draws the same outline.
    let dir = mitcad_model::testing::unique_temp_dir("cross-section");
    let pdf = dir.join("cross.pdf").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": pdf, "drawing": "D1"}),
    );
    let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
    let n = |v: f64| trim_number(v, 4);
    let drawn =
        |a: [f64; 2], b: [f64; 2]| format!("{} {} m {} {} l", n(a[0]), n(a[1]), n(b[0]), n(b[1]));
    assert!(
        outline
            .iter()
            .any(|(_, a, b)| text.contains(&drawn(*a, *b)) || text.contains(&drawn(*b, *a))),
        "{outline:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_type_changes_by_editing_and_survives_saving() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({"at": [300, 200]}));
    let id_str = "view-section";
    assert!(near(size(&doc, id_str)[1], 40.0));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "section_type": "cross_section"}),
    );
    assert_eq!(view(&doc, id)["section_type"], "cross_section");
    assert!(near(size(&doc, id_str)[1], 20.0));
    // The same view: its letter, place and line stay.
    assert_eq!(view(&doc, id)["letter"], "A");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, id)["section_type"], "view");
    assert!(near(size(&doc, id_str)[1], 40.0));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(view(&doc, id)["section_type"], "cross_section");

    // Saved and opened again: a cross-section still.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][1]["kind"];
    assert_eq!(stored["section_type"], "cross_section", "{stored}");
    assert!(stored.get("placement").is_none(), "{stored}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.kernel().cuts_sections.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(view(&loaded, id)["section_type"], "cross_section");
    assert!(near(size(&loaded, id_str)[1], 20.0));
    assert!(matches!(
        kind(&loaded, id),
        ViewKind::Section {
            section_type: SectionType::CrossSection,
            placement: SectionPlacement::Removed,
            ..
        }
    ));

    // And back to a section view.
    command(
        &mut loaded,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "section_type": "view"}),
    );
    assert!(near(size(&loaded, id_str)[1], 40.0));
    // Only a section has a type.
    let error = refused(
        &mut loaded,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "section_type": "cross_section"}),
    );
    assert!(error.contains("has no section type"), "{error}");
}

#[test]
fn a_revolved_cross_section_lies_on_its_line_and_follows_its_parent() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({"placement": "revolved"}));
    let v = view(&doc, id);
    assert_eq!(v["section_type"], "cross_section");
    assert_eq!(v["placement"], "revolved");
    assert!(v["label"].is_null(), "{v}");
    assert_eq!(v["scale"], view(&doc, 1)["scale"]);
    // Its line is not marked on the parent.
    assert!(
        !groups(&doc).iter().any(|g| g["class"] == "section-line"),
        "a revolved section's line is not marked"
    );
    // The block's cut face (y 0..30, z 0..20 in the plane x = 20) turned a
    // quarter about the upright through its middle (y = 15) onto the
    // front view: x 5..35, z 0..20.
    let check_on_parent = |doc: &Document<MockKernel>| {
        let p = front_place(doc);
        let (low, high) = extent(doc, "view-section");
        assert!(
            near(low[0], p[0] + 5.0) && near(high[0], p[0] + 35.0),
            "{low:?} {high:?} {p:?}"
        );
        assert!(
            near(low[1], p[1]) && near(high[1], p[1] + 20.0),
            "{low:?} {high:?} {p:?}"
        );
    };
    check_on_parent(&doc);
    // Drawn in continuous narrow lines over its parent (mitcad#4013, ISO
    // 128-44), hatched.
    let pens = |doc: &Document<MockKernel>| -> Vec<String> {
        lines(doc, "view-section")
            .into_iter()
            .map(|(pen, _, _)| pen)
            .filter(|pen| pen != "hatch")
            .collect()
    };
    let narrow = pens(&doc);
    assert_eq!(narrow.len(), 4, "{narrow:?}");
    assert!(narrow.iter().all(|pen| pen == "thin"), "{narrow:?}");
    assert!(
        lines(&doc, "view-section")
            .iter()
            .any(|(pen, _, _)| pen == "hatch"),
        "the revolved section is hatched"
    );
    // The front view moved: it moves with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [-20, 15]}),
    );
    check_on_parent(&doc);
    // Saved and opened again: on its line still.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().cuts_sections.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    check_on_parent(&loaded);

    // Removed again: beside the front view, labelled, its line marked.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "placement": "removed"}),
    );
    let v = view(&doc, id);
    assert_eq!(v["placement"], "removed");
    assert_eq!(v["section_type"], "cross_section");
    assert_eq!(v["label"], "SECTION A-A");
    assert!(groups(&doc).iter().any(|g| g["class"] == "section-line"));
    // A removed one in wide lines, as a view of its own.
    let wide = pens(&doc);
    assert_eq!(wide.len(), 4, "{wide:?}");
    assert!(wide.iter().all(|pen| pen == "thick"), "{wide:?}");
    // Clear of the front view (the block and the post: x 0..70).
    let p = front_place(&doc);
    let (low, high) = extent(&doc, "view-section");
    assert!(
        low[0] > p[0] + 70.0 || high[0] < p[0],
        "{low:?} {high:?} {p:?}"
    );

    // A section view is not revolved.
    let drawn = line(&doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": drawn, "section_type": "view", "placement": "revolved"}),
    );
    assert!(
        error.contains("only a cross-section is revolved"),
        "{error}"
    );
}

#[test]
fn a_saved_section_from_before_opens_as_it_was() {
    // A section as files had it before mitcad#3892: no type, no placement;
    // and before mitcad#2479: no `bounded`.
    let old = json!({
        "uid": "D1",
        "name": "Drawing1",
        "sheets": [{"name": "Sheet1", "size": "A3", "views": [
            {"id": 1, "kind": {"type": "base", "direction": "front"}, "place": [100, 120],
             "scale": 1.0},
            {"id": 2, "kind": {"type": "section", "parent": 1, "origin": [20.0, 0.0, 0.0],
             "normal": [-1.0, 0.0, 0.0], "span": [-5.0, 25.0], "letter": "A"},
             "place": [250, 120]}
        ]}]
    });
    let drawing: Drawing = serde_json::from_value(old.clone()).unwrap();
    drawing.check().unwrap();
    let ViewKind::Section {
        section_type,
        placement,
        bounded,
        ..
    } = &drawing.sheets[0].views[1].kind
    else {
        panic!("a section");
    };
    assert_eq!(*section_type, SectionType::View);
    assert_eq!(*placement, SectionPlacement::Removed);
    assert!(!bounded);
    // A section view's spec: what lies behind the plane too, and the whole
    // plane.
    let spec = drawing.sheets[0].spec(2).unwrap();
    assert!(
        spec.section
            .is_some_and(|plane| !plane.cross_section && plane.bound.is_none())
    );
    // Where it was, at its own place, with its label.
    assert_eq!(drawing.sheets[0].views[1].place, [250.0, 120.0]);
    assert_eq!(drawing.sheets[0].label(2).as_deref(), Some("SECTION A-A"));
    // Written again as it was read.
    let again = serde_json::to_value(&drawing).unwrap();
    assert_eq!(
        again["sheets"][0]["views"][1]["kind"], old["sheets"][0]["views"][1]["kind"],
        "{again}"
    );
    assert!(!again.to_string().contains("section_type"), "{again}");
    assert!(!again.to_string().contains("placement"), "{again}");
}

/// The outline lines of the view group `id` (not its hatching): their
/// lengths, sheet mm, shortest first.
fn outline_lengths(doc: &Document<MockKernel>, id: &str) -> Vec<f64> {
    let mut lengths: Vec<f64> = lines(doc, id)
        .into_iter()
        .filter(|(pen, _, _)| pen != "hatch")
        .map(|(_, a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
        .collect();
    lengths.sort_by(f64::total_cmp);
    lengths
}

/// A cross-section along an offset line of the sections of more than one
/// leg (mitcad#3954, mitcad#4013): each leg's cut faces within its stretch
/// of the line alone, hatched, nothing behind them; made by adding it or by
/// an edit of the section view along the same line, undone and saved. A
/// revolved one is turned about a straight line: refused along legs.
#[test]
fn a_cross_section_along_an_offset_line_draws_each_legs_cut_faces() {
    let mut doc = block_and_post();
    let p = front_place(&doc);
    // Through the block at z = 8 to x = 20, across, and on at z = 25 over
    // it and through the post (x 60..70, y 0..10, z 0..40).
    let path = json!([
        [p[0] + 5.0, p[1] + 8.0],
        [p[0] + 20.0, p[1] + 8.0],
        [p[0] + 20.0, p[1] + 25.0],
        [p[0] + 75.0, p[1] + 25.0]
    ]);
    let add = |extra: Value| {
        let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                             "parent": 1, "path": path.clone(), "cut": "offset",
                             "at": [300, 200]});
        for (k, v) in extra.as_object().unwrap() {
            add[k] = v.clone();
        }
        add
    };
    let id = command(&mut doc, add(json!({"section_type": "cross_section"})))["view"]
        .as_u64()
        .unwrap();
    let v = view(&doc, id);
    assert_eq!(v["section_type"], "cross_section", "{v}");
    assert_eq!(v["cut"], "offset", "{v}");
    assert_eq!(v["placement"], "removed", "{v}");
    assert_eq!(v["label"], "SECTION A-A", "{v}");
    // The kernel was asked for a cross-section along the two legs.
    let planes = doc.kernel().projected_sections.borrow().clone();
    assert!(planes.last().unwrap().is_some_and(|c| c.cross_section));
    let paths = doc.kernel().projected_paths.borrow().clone();
    let Some(Some(CutPath::Offset { legs, .. })) = paths.last() else {
        panic!("{paths:?}");
    };
    assert_eq!(legs.len(), 2, "{legs:?}");

    // The first leg's cut of the block within its stretch, 20 along the
    // line and 30 deep (not the block's whole 40: the second leg passes
    // over it), and the second leg's of the post, 10 x 10; each hatched.
    let cut = [10.0, 10.0, 10.0, 10.0, 20.0, 20.0, 30.0, 30.0];
    let drawn = outline_lengths(&doc, "view-section");
    assert_eq!(drawn.len(), cut.len(), "{drawn:?}");
    assert!(drawn.iter().zip(cut).all(|(a, b)| near(*a, b)), "{drawn:?}");
    assert!(
        lines(&doc, "view-section")
            .iter()
            .any(|(pen, _, _)| pen == "hatch"),
        "the cut faces are hatched"
    );

    // The section view along the same line, then a cross-section by an
    // edit, undone and redone.
    command(&mut doc, json!({"cmd": "undo"}));
    let id = command(&mut doc, add(json!({})))["view"].as_u64().unwrap();
    assert_eq!(view(&doc, id)["section_type"], "view");
    // The section view draws the whole block and post behind the legs, not
    // only the cut faces in their stretches.
    let seen = outline_lengths(&doc, "view-section");
    assert!(
        seen.len() != cut.len() || seen.iter().zip(cut).any(|(a, b)| !near(*a, b)),
        "{seen:?}"
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "section_type": "cross_section"}),
    );
    let after = view(&doc, id);
    assert_eq!(after["section_type"], "cross_section", "{after}");
    assert_eq!(after["cut"], "offset", "{after}");
    let drawn = outline_lengths(&doc, "view-section");
    assert!(
        drawn.len() == cut.len() && drawn.iter().zip(cut).all(|(a, b)| near(*a, b)),
        "{drawn:?}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, id)["section_type"], "view");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(view(&doc, id)["section_type"], "cross_section");

    // Saved and opened again: a cross-section along its legs still.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().cuts_sections.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    let drawn = outline_lengths(&loaded, "view-section");
    assert!(
        drawn.len() == cut.len() && drawn.iter().zip(cut).all(|(a, b)| near(*a, b)),
        "{drawn:?}"
    );

    // A revolved cross-section is turned about a straight line.
    let straight = "a revolved cross-section is cut along a straight line";
    let error = refused(&mut doc, add(json!({"placement": "revolved"})));
    assert!(error.contains(straight), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "placement": "revolved"}),
    );
    assert!(error.contains(straight), "{error}");
    assert_eq!(view(&doc, id)["placement"], "removed");
}
