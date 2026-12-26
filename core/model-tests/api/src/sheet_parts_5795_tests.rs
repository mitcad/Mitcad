// SPDX-License-Identifier: MIT
//! Insert Sheet Parts (mitcad#5795): `sheet.insert_source` makes one source
//! sketch of a DXF, DWG or SVG sheet with its record and its automatic
//! choice of profiles, and `sheet.parts_from_sketch` makes a component of
//! each chosen profile at the drawing's place, with its layer's thickness
//! as a shared parameter, its material and a Face; the result follows the
//! profiles picked by hand, congruent parts are occurrences of one
//! component, bend lines are refused on Laser Sheet, an open outline is
//! reported and a gap closed by the tolerance, and one undo takes it all
//! back. Folds, the cut sheet and the nest need the real kernel:
//! `tools/cli/sheet-parts-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::cancelled_leaves_redo;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|answer| panic!("{command} was taken: {answer}"))
        .unwrap_err()
        .0
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn line(layer: &str, a: [f64; 2], b: [f64; 2]) -> String {
    format!(
        "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
        a[0], a[1], b[0], b[1]
    )
}

fn rect(layer: &str, at: [f64; 2], w: f64, h: f64) -> String {
    let [x, y] = at;
    [
        line(layer, [x, y], [x + w, y]),
        line(layer, [x + w, y], [x + w, y + h]),
        line(layer, [x + w, y + h], [x, y + h]),
        line(layer, [x, y + h], [x, y]),
    ]
    .concat()
}

fn circle(layer: &str, at: [f64; 2], r: f64) -> String {
    format!(
        "0\nCIRCLE\n8\n{layer}\n10\n{}\n20\n{}\n40\n{r}\n",
        at[0], at[1]
    )
}

fn text(layer: &str, at: [f64; 2], content: &str) -> String {
    format!(
        "0\nTEXT\n8\n{layer}\n10\n{}\n20\n{}\n40\n5\n1\n{content}\n",
        at[0], at[1]
    )
}

/// A DXF drawing in millimetres of these entities.
fn dxf(entities: &[String]) -> String {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
        entities.concat()
    )
}

/// Three plywood panels: Side (200 x 100 with two holes, PLY10), an
/// unnamed one (120 x 80, PLY10) and Lid (100 x 100, PLY15), and a note
/// outside them on the layer NOTES.
fn panels() -> String {
    dxf(&[
        rect("PLY10", [0.0, 0.0], 200.0, 100.0),
        circle("PLY10", [40.0, 30.0], 10.0),
        circle("PLY10", [160.0, 30.0], 10.0),
        text("PLY10", [90.0, 60.0], "Side"),
        rect("PLY10", [250.0, 0.0], 120.0, 80.0),
        rect("PLY15", [0.0, 150.0], 100.0, 100.0),
        text("PLY15", [40.0, 190.0], "Lid"),
        text("NOTES", [400.0, 300.0], "Cut from birch plywood"),
    ])
}

/// The drawing written to a file of its own.
fn file(text: &str, tag: &str, name: &str) -> String {
    let dir = mitcad_model::testing::unique_temp_dir(tag);
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn source(path: &str) -> Value {
    json!({"cmd": "sheet.insert_source", "plane": "xy", "path": path})
}

/// The answered region whose box starts at `lo`, with `loops` loops.
fn region_at(answer: &Value, lo: [f64; 2], loops: u64) -> Value {
    answer["regions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            let min = &r["bounds"]["min"];
            r["loops"] == loops
                && (min[0].as_f64().unwrap() - lo[0]).abs() < 1e-6
                && (min[1].as_f64().unwrap() - lo[1]).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("no region at {lo:?}: {answer}"))
        .clone()
}

fn layers() -> Value {
    json!([{"name": "PLY10", "thickness": "10 mm", "material": "plywood_birch"},
           {"name": "PLY15", "thickness": "15 mm", "material": "plywood_birch"}])
}

/// The chosen regions as the command takes them, each with its layer.
fn profiles(regions: &[&Value]) -> Value {
    regions
        .iter()
        .map(|r| json!({"region": r["region"], "layer": r["layer"]}))
        .collect()
}

fn names(answer: &Value) -> Vec<String> {
    answer["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Where an answered occurrence lies in the design.
fn placed_at(doc: &Document<MockKernel>, occurrence: &Value) -> [f64; 3] {
    let uid: OccurrenceUid = serde_json::from_value(occurrence.clone()).unwrap();
    doc.placement(uid).expect("placed").translation
}

/// How many occurrences the design's top component holds.
fn component_count(doc: &Document<MockKernel>) -> usize {
    doc.assembly().children(ComponentUid::ROOT).count()
}

#[test]
fn a_dxf_sheet_becomes_a_source_sketch_with_its_record_and_choice() {
    let path = file(&panels(), "sheet-parts-source", "panels.dxf");
    let mut doc = Document::new(MockKernel::default());
    let answer = command(&mut doc, source(&path));
    // Twelve lines and two circles; the texts set aside, not glyphs.
    assert_eq!(answer["curves"], 14, "{answer}");
    assert_eq!(answer["record"].as_array().unwrap().len(), 14);
    let sketch = query(&doc, json!({"query": "sketch", "uid": answer["sketch"]}));
    assert!(
        sketch["texts"].as_array().is_none_or(Vec::is_empty),
        "{sketch}"
    );
    // The panels, the holes' discs: five profiles, the panels chosen.
    assert_eq!(answer["regions"].as_array().unwrap().len(), 5, "{answer}");
    assert_eq!(answer["automatic"].as_array().unwrap().len(), 3);
    let side = region_at(&answer, [0.0, 0.0], 3);
    assert_eq!(side["layer"], "PLY10");
    assert_eq!(side["label"], "Side");
    assert_eq!(side["automatic"], true);
    let lid = region_at(&answer, [0.0, 150.0], 1);
    assert_eq!(
        (lid["layer"].as_str(), lid["label"].as_str()),
        (Some("PLY15"), Some("Lid"))
    );
    let disc = region_at(&answer, [30.0, 20.0], 1);
    assert_eq!(disc["automatic"], false, "a hole's disc is no part");
    assert_eq!(disc["depth"], 1);
    // Every curve of the record names its layer.
    let record = answer["record"].as_array().unwrap();
    assert_eq!(record.iter().filter(|r| r["layer"] == "PLY15").count(), 4);
    assert!(answer["open_ends"].as_array().unwrap().is_empty());
    assert_eq!(answer["texts"].as_array().unwrap().len(), 3);
    // One undo step of its own.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Insert Sheet Parts from panels.dxf"
    );
    // The layers before anything is made.
    let info = query(&doc, json!({"query": "sheet_source_info", "path": path}));
    assert_eq!(info["format"], "dxf");
    assert_eq!(info["unitless"], false);
    let listed: Vec<&str> = info["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["PLY10", "PLY15", "NOTES"]);
}

#[test]
fn each_chosen_profile_is_a_component_at_the_drawing_s_place() {
    let path = file(&panels(), "sheet-parts-components", "panels.dxf");
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, source(&path));
    let side = region_at(&made, [0.0, 0.0], 3);
    let other = region_at(&made, [250.0, 0.0], 1);
    let lid = region_at(&made, [0.0, 150.0], 1);
    let answer = command(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
               "profiles": profiles(&[&side, &other, &lid]), "layers": layers(),
               "texts": made["texts"], "with_source_step": true}),
    );
    assert_eq!(names(&answer), ["Side", "PLY10 1", "Lid"], "{answer}");
    assert_eq!(
        answer["parameters"],
        json!(["Thickness_PLY10", "Thickness_PLY15"])
    );
    // The three side by side in the top component, none inside another.
    assert_eq!(component_count(&doc), 3);
    let components = answer["components"].as_array().unwrap();
    for (component, (at, thickness)) in components.iter().zip([
        ([0.0, 0.0], 10.0),
        ([250.0, 0.0], 10.0),
        ([0.0, 150.0], 15.0),
    ]) {
        let occurrence = &component["occurrences"][0]["occurrence"];
        let t = placed_at(&doc, occurrence);
        assert!(
            (t[0] - at[0]).abs() < 1e-9 && (t[1] - at[1]).abs() < 1e-9 && t[2].abs() < 1e-9,
            "{component}: {t:?}"
        );
        assert_eq!(component["thickness"], thickness);
        let rules = query(
            &doc,
            json!({"query": "sheet_rules", "feature": component["rules"]}),
        );
        assert_eq!(rules["rules"]["thickness"], thickness, "{rules}");
        let uid: ComponentUid = serde_json::from_value(component["component"].clone()).unwrap();
        assert_eq!(doc.component_material(uid), Some("plywood_birch"));
        let face: mitcad_model::ids::FeatureUid =
            serde_json::from_value(component["face"].clone()).unwrap();
        assert_eq!(
            doc.status(face),
            Some(&mitcad_model::FeatureStatus::Ok),
            "{component}"
        );
    }
    // The Side's sketch has its outline and both holes: one profile of
    // three loops beside the holes' discs.
    let sketch = query(
        &doc,
        json!({"query": "sketch", "uid": components[0]["sketch"]}),
    );
    let loops: Vec<usize> = sketch["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["loops"].as_array().map_or(0, Vec::len))
        .collect();
    assert!(loops.contains(&3), "{sketch}");
    // The source sketch is hidden, and one undo takes back all of it.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Insert Sheet Parts from panels.dxf"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.features().count(), 0);
    assert_eq!(component_count(&doc), 0);
}

#[test]
fn the_parts_follow_the_profiles_picked_by_hand() {
    let path = file(&panels(), "sheet-parts-picks", "panels.dxf");
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, source(&path));
    let side = region_at(&made, [0.0, 0.0], 3);
    let lid = region_at(&made, [0.0, 150.0], 1);
    // The unnamed panel taken out, a hole's disc clicked in (a part of its
    // own, cut from the hole).
    let disc = region_at(&made, [150.0, 20.0], 1);
    let answer = command(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
               "profiles": profiles(&[&side, &disc, &lid]), "layers": layers(),
               "texts": made["texts"]}),
    );
    assert_eq!(names(&answer), ["Side", "PLY10 1", "Lid"], "{answer}");
    let disc_at = placed_at(
        &doc,
        &answer["components"][1]["occurrences"][0]["occurrence"],
    );
    assert!((disc_at[0] - 150.0).abs() < 1e-9 && (disc_at[1] - 20.0).abs() < 1e-9);
    // A profile chosen twice, and one of another sketch, are refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
               "profiles": profiles(&[&side, &side]), "layers": layers()}),
    );
    assert!(error.contains("chosen twice"), "{error}");
    // No thickness for a layer: said in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
               "profiles": profiles(&[&lid])}),
    );
    assert!(error.contains("Give a thickness"), "{error}");
}

#[test]
fn an_open_outline_is_reported_and_a_gap_closed_by_the_tolerance() {
    // A 40 x 20 panel whose last corner is open by 0.05 mm.
    let drawing = dxf(&[
        line("P", [0.0, 0.0], [40.0, 0.0]),
        line("P", [40.0, 0.0], [40.0, 20.0]),
        line("P", [40.0, 20.0], [0.0, 20.0]),
        line("P", [0.0, 20.0], [0.0, 0.05]),
    ]);
    let path = file(&drawing, "sheet-parts-gap", "gap.dxf");
    let mut doc = Document::new(MockKernel::default());
    let open = command(
        &mut doc,
        json!({"cmd": "sheet.insert_source", "path": path, "gap_tolerance": 0.01}),
    );
    assert_eq!(open["gaps_closed"], 0);
    assert!(open["regions"].as_array().unwrap().is_empty(), "{open}");
    let ends = open["open_ends"].as_array().unwrap();
    assert_eq!(ends.len(), 2, "{open}");
    let reason = ends[0]["reason"].as_str().unwrap();
    assert!(
        reason.contains("does not close") && reason.contains("0.05 mm"),
        "{reason}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let closed = command(
        &mut doc,
        json!({"cmd": "sheet.insert_source", "path": path, "gap_tolerance": 0.1}),
    );
    assert_eq!(closed["gaps_closed"], 1, "{closed}");
    assert!(closed["open_ends"].as_array().unwrap().is_empty());
    assert_eq!(closed["automatic"].as_array().unwrap().len(), 1);
    // A line drawn twice is kept once.
    let twice = dxf(&[
        rect("P", [0.0, 0.0], 40.0, 20.0),
        line("P", [40.0, 0.0], [0.0, 0.0]),
    ]);
    let path = file(&twice, "sheet-parts-twice", "twice.dxf");
    let answer = command(&mut doc, source(&path));
    assert_eq!(answer["duplicates_removed"], 1);
    assert_eq!(answer["curves"], 4);
}

/// An L of arms 60 and 40, 10 wide, its corner at `at`, turned a quarter
/// turn left when `turned`, mirrored across the y axis when `mirrored`.
fn ell(at: [f64; 2], turned: bool, mirrored: bool) -> String {
    let corners = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 10.0],
        [10.0, 10.0],
        [10.0, 40.0],
        [0.0, 40.0],
    ];
    let place = |p: [f64; 2]| {
        let p = if mirrored { [-p[0], p[1]] } else { p };
        let p = if turned { [-p[1], p[0]] } else { p };
        [at[0] + p[0], at[1] + p[1]]
    };
    (0..corners.len())
        .map(|i| {
            line(
                "ELL",
                place(corners[i]),
                place(corners[(i + 1) % corners.len()]),
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

#[test]
fn parts_of_one_shape_are_occurrences_of_one_component() {
    let drawing = dxf(&[
        ell([0.0, 0.0], false, false),
        ell([200.0, 0.0], true, false),
        ell([400.0, 0.0], false, true),
    ]);
    let path = file(&drawing, "sheet-parts-same", "ells.dxf");
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, source(&path));
    assert_eq!(made["automatic"].as_array().unwrap().len(), 3, "{made}");
    // By their boxes, the unturned L first: the others are its copies.
    let (first, turned, mirrored) = (
        region_at(&made, [0.0, 0.0], 1),
        region_at(&made, [160.0, 0.0], 1),
        region_at(&made, [340.0, 0.0], 1),
    );
    let chosen = profiles(&[&first, &turned, &mirrored]);
    let parts = |same: bool| {
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"], "profiles": chosen,
               "layers": [{"name": "ELL", "thickness": 6, "material": "steel"}],
               "same_shapes": same})
    };
    let answer = command(&mut doc, parts(true));
    let components = answer["components"].as_array().unwrap();
    assert_eq!(components.len(), 1, "{answer}");
    let occurrences = components[0]["occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), 3);
    assert_eq!(component_count(&doc), 3, "the copies in the top component");
    assert_eq!(answer["parts"], 3);
    assert_eq!(
        occurrences.iter().filter(|o| o["mirrored"] == true).count(),
        1,
        "{answer}"
    );
    // Each copy lies on its own drawn L: its corner where the drawing has
    // it, on the sheet's plane (the mirrored one turned over in place).
    let corners = [[0.0, 0.0, 0.0], [200.0, 0.0, 0.0], [400.0, 0.0, 6.0]];
    for (occurrence, corner) in occurrences.iter().zip(corners) {
        let t = placed_at(&doc, &occurrence["occurrence"]);
        assert!(
            (0..3).all(|k| (t[k] - corner[k]).abs() < 1e-6),
            "{t:?}, drawn at {corner:?}"
        );
        assert_eq!(occurrence["mirrored"], corner[2] > 0.0, "{answer}");
    }
    command(&mut doc, json!({"cmd": "undo"}));
    // Kept apart when asked.
    let apart = command(&mut doc, parts(false));
    assert_eq!(apart["components"].as_array().unwrap().len(), 3, "{apart}");
    assert_eq!(component_count(&doc), 3, "beside each other");
}

#[test]
fn bend_lines_are_refused_on_laser_sheet_and_outside_the_parts() {
    // A 100 x 60 blank with a bend line across it on the layer BEND.
    let drawing = dxf(&[
        rect("BLANK", [0.0, 0.0], 100.0, 60.0),
        line("BEND", [50.0, 0.0], [50.0, 60.0]),
        line("BEND", [150.0, 0.0], [150.0, 60.0]),
    ]);
    let path = file(&drawing, "sheet-parts-bends", "blank.dxf");
    let mut doc = Document::new(MockKernel::default());
    let made = command(
        &mut doc,
        json!({"cmd": "sheet.insert_source", "path": path, "bend_layers": ["BEND"]}),
    );
    // The bend lines are construction lines: the blank is one profile.
    assert_eq!(made["automatic"].as_array().unwrap().len(), 1, "{made}");
    let bends = made["bend_lines"].as_array().unwrap();
    assert_eq!(bends.len(), 2);
    let blank = json!([{"region": made["automatic"][0], "layer": "BLANK"}]);
    let features = doc.features().count();
    // Plywood is Laser Sheet: it does not fold.
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"], "profiles": blank,
               "layers": [{"name": "BLANK", "thickness": 6, "material": "plywood_birch"}],
               "bend_lines": [{"curve": bends[0]}]}),
    );
    assert!(error.contains("Kerf Bend"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"], "profiles": blank,
               "layers": [{"name": "BLANK", "thickness": 2, "process": "laser_sheet"}],
               "bend_lines": [{"curve": bends[0]}]}),
    );
    assert!(error.contains("Kerf Bend"), "{error}");
    // The line beside the blank folds nothing.
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"], "profiles": blank,
               "layers": [{"name": "BLANK", "thickness": 2, "material": "steel"}],
               "bend_lines": [{"curve": bends[1]}]}),
    );
    assert!(error.contains("none of the chosen profiles"), "{error}");
    // Nothing of the refused commands is left.
    assert_eq!(doc.features().count(), features);
    assert_eq!(component_count(&doc), 0);
}

#[test]
fn cancel_leaves_nothing() {
    let path = file(&panels(), "sheet-parts-cancel", "panels.dxf");
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, source(&path));
    assert_eq!(doc.features().count(), 1);
    // The panel's Cancel takes the source step back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.features().count(), 0);
    assert_eq!(component_count(&doc), 0);
}

/// Cancelled when the source sketch is made and the drawing goes into it:
/// the sketch goes, though the monitor is cancelled, and Redo offers the
/// step the user had undone (mitcad#6786).
#[test]
fn a_source_whose_drawing_is_cancelled_leaves_redo() {
    let path = file(&panels(), "sheet-parts-cancelled", "panels.dxf");
    let command = source(&path).to_string();
    cancelled_leaves_redo(
        4,
        || Document::new(MockKernel::default()),
        |doc| doc.command(&command),
    );
}

/// Cancelled while the parts are made, as the panel makes them (in one step
/// with the source sketch's): the components and parameters made so far go,
/// though the monitor is cancelled, the source sketch stays, and Redo offers
/// the step the user had undone (mitcad#6792).
#[test]
fn parts_that_are_cancelled_leave_redo() {
    let path = file(&panels(), "sheet-parts-parts-cancelled", "panels.dxf");
    let sketched = || {
        let mut doc = Document::new(MockKernel::default());
        let made = command(&mut doc, source(&path));
        (doc, made)
    };
    let (_, made) = sketched();
    let side = region_at(&made, [0.0, 0.0], 3);
    let lid = region_at(&made, [0.0, 150.0], 1);
    let parts = json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
                       "profiles": profiles(&[&side, &lid]), "layers": layers(),
                       "texts": made["texts"], "with_source_step": true})
    .to_string();
    cancelled_leaves_redo(4, || sketched().0, |doc| doc.command(&parts));
}

#[test]
fn the_same_sheet_as_dwg_gives_the_same_parts() {
    let dxf_path = file(&panels(), "sheet-parts-dwg", "panels.dxf");
    let read = mitcad_model::drafting::dxf::read_file(&dxf_path).unwrap();
    let dwg_path = dxf_path.replace("panels.dxf", "panels.dwg");
    mitcad_model::drafting::dwg::write_file(
        &read.drafting,
        &mitcad_model::drafting::dxf::WriteOptions::default(),
        None,
        &dwg_path,
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, source(&dwg_path));
    assert_eq!(made["format"], "dwg");
    assert_eq!(made["automatic"].as_array().unwrap().len(), 3, "{made}");
    let side = region_at(&made, [0.0, 0.0], 3);
    assert_eq!(side["layer"], "PLY10");
    assert_eq!(side["label"], "Side");
    let other = region_at(&made, [250.0, 0.0], 1);
    let lid = region_at(&made, [0.0, 150.0], 1);
    let answer = command(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"],
               "profiles": profiles(&[&side, &other, &lid]), "layers": layers(),
               "texts": made["texts"]}),
    );
    assert_eq!(names(&answer), ["Side", "PLY10 1", "Lid"], "{answer}");
}

#[test]
fn the_same_sheet_as_svg_gives_the_same_parts() {
    // The panels at 1 mm per unit; the thickness given for all of them.
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400mm\" height=\"300mm\" \
               viewBox=\"0 0 400 300\">\
               <path d=\"M0 0 H200 V100 H0 Z\" fill=\"none\" stroke=\"black\"/>\
               <circle cx=\"40\" cy=\"30\" r=\"10\" fill=\"none\" stroke=\"black\"/>\
               <circle cx=\"160\" cy=\"30\" r=\"10\" fill=\"none\" stroke=\"black\"/>\
               <path d=\"M250 0 H370 V80 H250 Z\" fill=\"none\" stroke=\"black\"/>\
               <path d=\"M0 150 H100 V250 H0 Z\" fill=\"none\" stroke=\"black\"/>\
               </svg>";
    let path = file(svg, "sheet-parts-svg", "panels.svg");
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, source(&path));
    assert_eq!(made["format"], "svg");
    assert_eq!(made["regions"].as_array().unwrap().len(), 5, "{made}");
    let chosen: Vec<Value> = made["automatic"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| json!({"region": r}))
        .collect();
    assert_eq!(chosen.len(), 3);
    let answer = command(
        &mut doc,
        json!({"cmd": "sheet.parts_from_sketch", "sketch": made["sketch"], "profiles": chosen,
               "thickness": "10 mm"}),
    );
    assert_eq!(
        answer["components"].as_array().unwrap().len(),
        3,
        "{answer}"
    );
    assert_eq!(answer["parameters"], json!(["Sheet_Thickness"]));
}
