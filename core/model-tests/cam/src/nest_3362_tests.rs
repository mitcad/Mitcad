// SPDX-License-Identifier: MIT
//! Nest Parts (mitcad#3362) through the JSON api on the mock kernel, whose
//! projections are the bodies' boxes: a job of parts from two components
//! (one placed twice) and the design's own bodies, with grain, two stock
//! sizes and a concave offcut drawn as a sketch profile; the parts within
//! the stock with their edge clearance and spacing, along their stock's
//! grain; the offcut saving a new sheet; a part of another thickness, one
//! without a nominal thickness and one larger than every stock listed;
//! the layout kept through the design file; a job of 57 sheets with a
//! setup and a PDF page per sheet; a nest setup's pocket generated,
//! simulated and posted where each copy lies on its sheet.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::file::FileFormat;
use mitcad_model::testing::MockKernel;
use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A box body `length` x `width` x `height` with its corner at `x`, in
/// the active component; its body's id.
fn board(doc: &mut Document<MockKernel>, x: f64, length: f64, width: f64, height: f64) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [x, 0], "length": length, "width": width, "height": height,
            "operation": "new_body"
        }}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0"
}

/// The parts of a job: a component Side (700 x 400) placed twice, a
/// component Door (560 x 380), the design's own Shelf (300 x 200), all
/// 18 thick; a Back 12 thick, a Rail 3000 long, and Odd, whose underside
/// is curved. An L-shaped offcut drawn in a sketch: 900 x 900 without
/// its upper right 550 x 550.
struct Job {
    doc: Document<MockKernel>,
    side: (String, String, String),
    door: (String, String),
    shelf: String,
    back: String,
    rail: String,
    odd: String,
    offcut: (String, String),
}

fn job() -> Job {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let side_c = command(&mut doc, json!({"cmd": "create_component", "name": "Side"}));
    let side = board(&mut doc, 0.0, 700.0, 400.0, 18.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let second = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": side_c["occurrence"]}),
    );
    let door_c = command(&mut doc, json!({"cmd": "create_component", "name": "Door"}));
    let door = board(&mut doc, 800.0, 560.0, 380.0, 18.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let shelf = board(&mut doc, 1400.0, 300.0, 200.0, 18.0);
    let back = board(&mut doc, 1800.0, 500.0, 300.0, 12.0);
    let rail = board(&mut doc, 2400.0, 3000.0, 200.0, 18.0);
    let odd = board(&mut doc, 5500.0, 200.0, 200.0, 18.0);
    let odd_feature = odd.trim_end_matches(".b0").to_owned();
    doc.kernel().surfaces.borrow_mut().insert(
        format!("{odd_feature}:bottom"),
        SurfaceGeometry::Cylinder {
            origin: [5600.0, 100.0, -500.0],
            axis: [1.0, 0.0, 0.0],
            radius: 500.0,
        },
    );
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let corners = [
        [0.0, -2000.0],
        [900.0, -2000.0],
        [900.0, -1650.0],
        [350.0, -1650.0],
        [350.0, -1100.0],
        [0.0, -1100.0],
    ];
    // One outline: each line from the end of the one before, the last to
    // the first's start.
    // A line's end points by their ids, from the sketch.
    let ends = |doc: &Document<MockKernel>, line: &Value| -> (Value, Value) {
        let id = line["made"][0].clone();
        let drawn = query(doc, json!({"query": "sketch", "uid": sketch}));
        let entity = drawn["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {drawn}"))
            .clone();
        (entity["start"].clone(), entity["end"].clone())
    };
    let mut first_start = Value::Null;
    let mut previous_end = json!(corners[0]);
    for i in 0..6 {
        let end = if i == 5 {
            first_start.clone()
        } else {
            json!(corners[i + 1])
        };
        let line = command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": sketch, "start": previous_end, "end": end}),
        );
        let (start, end) = ends(&doc, &line);
        if i == 0 {
            first_start = start;
        }
        previous_end = end;
    }
    let profiles = query(&doc, json!({"query": "profiles", "sketch": sketch}));
    let region = profiles[0]["region"].as_str().unwrap().to_owned();
    let occurrence = |c: &Value| c["occurrence"].as_str().unwrap().to_owned();
    Job {
        side: (side, occurrence(&side_c), occurrence(&second)),
        door: (door, occurrence(&door_c)),
        shelf,
        back,
        rail,
        odd,
        offcut: (sketch, region),
        doc,
    }
}

/// The job's parts: each Side 1 with its grain along its length, the
/// Door twice with its grain across, six Shelves free, the others once.
fn parts(job: &Job) -> Value {
    json!([
        {"body": job.side.0, "occurrence": job.side.1, "grain": "length"},
        {"body": job.side.0, "occurrence": job.side.2, "grain": "length"},
        {"body": job.door.0, "occurrence": job.door.1, "count": 2, "grain": "width"},
        {"body": job.shelf, "count": 6},
        {"body": job.back},
        {"body": job.rail},
        {"body": job.odd},
    ])
}

/// Two stock sizes: two sheets 1220 x 610 grained along the width, as many
/// 1000 x 500 grained along the height as needed; the offcut when asked.
fn stocks(job: &Job, offcut: bool) -> Value {
    let mut stocks = vec![
        json!({"kind": "rectangle", "width": 1220, "height": 610, "count": 2}),
        json!({"kind": "rectangle", "width": 1000, "height": 500, "grain": "height"}),
    ];
    if offcut {
        stocks.push(json!({"kind": "offcut", "sketch": job.offcut.0, "region": job.offcut.1}));
    }
    json!(stocks)
}

fn nests(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_nests"}))["nests"].clone()
}

/// A 3 x 4 transform's point.
fn apply(t: &Value, p: [f64; 3]) -> [f64; 3] {
    let l = &t["linear"];
    let tr = &t["translation"];
    std::array::from_fn(|r| (0..3).map(|c| number(&l[r][c]) * p[c]).sum::<f64>() + number(&tr[r]))
}

/// A box's lower and upper corners.
type Footprint = ([f64; 3], [f64; 3]);

/// A copy's footprint in its sheet's coordinates: its body's box (in its
/// component, `size` from `corner`) where the copy's placement puts it.
fn footprint(copy: &Value, sheet: &Value, corner: [f64; 3], size: [f64; 3]) -> Footprint {
    let o = &sheet["origin"];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in 0..8 {
        let q = std::array::from_fn(|k| corner[k] + if i >> k & 1 == 1 { size[k] } else { 0.0 });
        let p = apply(&copy["placement"], q);
        for k in 0..3 {
            let v = p[k] - number(&o[k]);
            lo[k] = lo[k].min(v);
            hi[k] = hi[k].max(v);
        }
    }
    (lo, hi)
}

#[test]
fn a_job_nests_with_its_grain_clearances_and_offcut_and_lists_what_cannot_be_nested() {
    let mut job = job();
    let (parts_value, plain, with_offcut) = (parts(&job), stocks(&job, false), stocks(&job, true));
    let without = command(
        &mut job.doc,
        json!({"cmd": "nest_parts", "parts": parts_value.clone(), "stocks": plain,
               "spacing": 6, "edge": 10}),
    );
    assert_eq!(without["nest"], 1);
    // Sides and doors fill the two wide sheets; the shelves need a third.
    assert_eq!(without["sheets"].as_array().unwrap().len(), 3, "{without}");
    let with = command(
        &mut job.doc,
        json!({"cmd": "nest_parts", "nest": 1, "parts": parts_value, "stocks": with_offcut}),
    );
    assert_eq!(with["nest"], 1);
    assert_eq!(number(&with["thickness"]), 18.0);
    let nest = nests(&job.doc)[0].clone();
    let layout = &nest["layout"];
    let sheets = layout["sheets"].as_array().unwrap();
    // The offcut holds the shelves: one new sheet fewer.
    let new_sheets = sheets.iter().filter(|s| s["stock"] != 2).count();
    assert_eq!(new_sheets, 2, "{layout}");
    assert!(sheets.iter().any(|s| s["stock"] == 2));
    // Every placed copy of the ten in the stock, apart, along its grain.
    let copies = layout["copies"].as_array().unwrap();
    assert_eq!(copies.len(), 10, "{layout}");
    let boards: [(&str, [f64; 3], [f64; 3]); 3] = [
        (job.side.0.as_str(), [0.0, 0.0, 0.0], [700.0, 400.0, 18.0]),
        (job.door.0.as_str(), [800.0, 0.0, 0.0], [560.0, 380.0, 18.0]),
        (job.shelf.as_str(), [1400.0, 0.0, 0.0], [300.0, 200.0, 18.0]),
    ];
    let mut boxes: Vec<(String, Footprint)> = Vec::new();
    for copy in copies {
        let (_, corner, size) = boards
            .iter()
            .find(|(b, _, _)| copy["body"] == *b)
            .unwrap_or_else(|| panic!("{copy}"));
        let sheet = sheets.iter().find(|s| s["id"] == copy["sheet"]).unwrap();
        let (lo, hi) = footprint(copy, sheet, *corner, *size);
        let contour = sheet["contour"].as_array().unwrap();
        let w = contour.iter().map(|p| number(&p[0])).fold(0.0, f64::max);
        let h = contour.iter().map(|p| number(&p[1])).fold(0.0, f64::max);
        assert!(lo[0] >= 10.0 - 1e-6 && lo[1] >= 10.0 - 1e-6, "{copy}");
        assert!(
            hi[0] <= w - 10.0 + 1e-6 && hi[1] <= h - 10.0 + 1e-6,
            "{copy}"
        );
        // The machined face up, the blank on the sheet's underside.
        assert!(lo[2].abs() < 1e-6 && (hi[2] - 18.0).abs() < 1e-6, "{copy}");
        if sheet["stock"] == 2 {
            // Nothing in the offcut's missing corner (its contour from
            // its lower left corner: x and y beyond 350).
            assert!(!(hi[0] > 350.0 && hi[1] > 350.0), "{copy}");
        }
        // Along the grain: a side's length and a door's width run along
        // their sheet's grain.
        let grain_along_x = sheet["stock"] != 1;
        let along_x = hi[0] - lo[0] > hi[1] - lo[1];
        if copy["body"] == json!(job.side.0) {
            assert_eq!(along_x, grain_along_x, "{copy}");
        }
        if copy["body"] == json!(job.door.0) {
            assert_eq!(!along_x, grain_along_x, "{copy}");
        }
        boxes.push((copy["sheet"].as_str().unwrap().to_owned(), (lo, hi)));
    }
    for (i, (sa, a)) in boxes.iter().enumerate() {
        for (sb, b) in &boxes[i + 1..] {
            if sa != sb {
                continue;
            }
            let gap_x = (b.0[0] - a.1[0]).max(a.0[0] - b.1[0]);
            let gap_y = (b.0[1] - a.1[1]).max(a.0[1] - b.1[1]);
            assert!(gap_x.max(gap_y) >= 6.0 - 1e-6, "{a:?} {b:?}");
        }
    }
    // Keys are unique and name their sheet.
    let keys: Vec<&str> = copies.iter().map(|c| c["key"].as_str().unwrap()).collect();
    for (c, key) in copies.iter().zip(&keys) {
        assert!(key.starts_with(&format!("{}-", c["sheet"].as_str().unwrap())));
        assert_eq!(keys.iter().filter(|k| *k == key).count(), 1);
    }
    let names: Vec<&str> = copies.iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(
        names.contains(&"Side") && names.contains(&"Door"),
        "{names:?}"
    );
    // What cannot be nested, in words.
    let issues = layout["issues"].as_array().unwrap();
    let kind_of = |body: &str| -> Value {
        issues
            .iter()
            .find(|i| nest["parts"][number(&i["part"]) as usize]["body"] == body)
            .map(|i| i["kind"].clone())
            .unwrap_or(Value::Null)
    };
    assert_eq!(kind_of(&job.back), "thickness");
    assert_eq!(kind_of(&job.rail), "fits_no_stock");
    assert_eq!(kind_of(&job.odd), "no_nominal_thickness");
    assert_eq!(issues.len(), 3, "{issues:?}");
    let warnings = with["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 3);
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("12 mm thick")),
        "{warnings:?}"
    );
    // A setup per sheet, named by its sheet's id.
    let setups = query(&job.doc, json!({"query": "cam_setups"}))["setups"].clone();
    for sheet in sheets {
        let name = format!("Nest 1 {}", sheet["id"].as_str().unwrap());
        let setup = setups
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == json!(name))
            .unwrap_or_else(|| panic!("no setup {name}: {setups}"));
        assert_eq!(setup["nest"]["sheet"], sheet["id"]);
    }
}

#[test]
fn a_nest_is_kept_in_the_design_file() {
    let mut job = job();
    let (parts, stocks) = (parts(&job), stocks(&job, true));
    command(
        &mut job.doc,
        json!({"cmd": "nest_parts", "parts": parts, "stocks": stocks}),
    );
    let before = nests(&job.doc);
    let dir = unique_temp_dir("nest-3362");
    let path = dir.join("job.mitcad");
    job.doc.save_file(&path, FileFormat::Single).unwrap();
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    remove_temp(&dir);
    let after = nests(&opened);
    // Sources, sizes, sheet ids and placements as they were.
    assert_eq!(after, before);
    let setups = query(&opened, json!({"query": "cam_setups"}))["setups"].clone();
    for sheet in after[0]["setups"].as_array().unwrap() {
        assert!(
            setups
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"] == sheet["setup"] && s["nest"]["sheet"] == sheet["sheet"]),
            "{sheet}"
        );
    }
}

#[test]
fn a_job_of_57_sheets_has_a_setup_and_a_page_per_sheet() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    // Shelves of one name: one fits on each sheet.
    let shelf = board(&mut doc, 0.0, 1100.0, 500.0, 18.0);
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts", "name": "Kitchen",
               "parts": [{"body": shelf, "count": 57}],
               "stocks": [{"kind": "rectangle", "width": 1220, "height": 610}]}),
    );
    let sheets = nested["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 57);
    assert_eq!(sheets[0], "S01");
    assert_eq!(sheets[56], "S57");
    let nest = nests(&doc)[0].clone();
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    for (n, link) in nest["setups"].as_array().unwrap().iter().enumerate() {
        let id = format!("S{:02}", n + 1);
        assert_eq!(link["sheet"], json!(id));
        let setup = setups
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == link["setup"])
            .unwrap();
        assert_eq!(setup["name"], json!(format!("Kitchen {id}")));
        // The setup's body is the one copy on its sheet.
        let copies: Vec<&Value> = nest["layout"]["copies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["sheet"] == json!(id))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0]["key"], json!(format!("{id}-1")));
        assert_eq!(copies[0]["name"], "Body1");
    }
    let dir = unique_temp_dir("nest-pdf-3362");
    let path = dir.join("kitchen.pdf");
    let written = command(
        &mut doc,
        json!({"cmd": "export_nest_pdf", "nest": 1, "path": path.display().to_string()}),
    );
    assert_eq!(written["pages"], 57);
    let pdf = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    remove_temp(&dir);
    assert!(pdf.contains("/Count 57 >>"));
    for n in 1..=57 {
        let id = format!("S{n:02}");
        assert!(pdf.contains(&format!("(Kitchen {id})")), "{id}");
        assert!(pdf.contains(&format!("({id}-1)")), "{id}");
    }
}

/// A router with a 6 mm flat end mill.
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [2500, 1300, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

#[test]
fn a_nest_setup_pockets_every_copy_where_it_lies_on_its_sheet() {
    // A 40 x 30 block 10 thick (F1.b0, a box whose faces the mock kernel
    // measures) with a 12 x 10 pocket outline at (10, 10) drawn in a
    // sketch (F2).
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let block = board(&mut doc, 0.0, 40.0, 30.0, 10.0);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [10, 10], "width": 12, "height": 10},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"name": "Template"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F2", "region": R}],
                "depths": {"bottom": -4}}},
        ]),
    );
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts", "parts": [{"body": block, "count": 2}],
               "stocks": [{"kind": "rectangle", "width": 300, "height": 200}],
               "template": 1}),
    );
    assert_eq!(nested["sheets"], json!(["S01"]), "{nested}");
    let setup = nested["setups"][0].clone();
    let nest = nests(&doc)[0].clone();
    let sheet = nest["layout"]["sheets"][0].clone();
    // The setup's stock is its sheet, 10 thick, the work zero at its top's
    // front left corner.
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": setup}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["state"], json!("up_to_date"), "{ops:?}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": setup}));
    let bounds = &paths["operations"][0]["bounds"];
    let (lo, hi) = (&bounds[0], &bounds[1]);
    assert!((number(&lo[2]) + 4.0).abs() < 1e-6, "{bounds}");
    // Each copy's pocket, less the tool's radius, inside the toolpath's
    // extent; the extent inside the sheet.
    for copy in nest["layout"]["copies"].as_array().unwrap() {
        let (plo, phi) = footprint(copy, &sheet, [10.0, 10.0, 0.0], [12.0, 10.0, 0.0]);
        // Work X and Y from the sheet's corner.
        assert!(number(&lo[0]) <= plo[0] + 3.0 + 1e-6, "{bounds} {copy}");
        assert!(number(&lo[1]) <= plo[1] + 3.0 + 1e-6, "{bounds} {copy}");
        assert!(number(&hi[0]) >= phi[0] - 3.0 - 1e-6, "{bounds} {copy}");
        assert!(number(&hi[1]) >= phi[1] - 3.0 - 1e-6, "{bounds} {copy}");
    }
    assert!(
        number(&lo[0]) >= 10.0 && number(&hi[0]) <= 290.0,
        "{bounds}"
    );
    assert!(
        number(&lo[1]) >= 10.0 && number(&hi[1]) <= 190.0,
        "{bounds}"
    );
    // Simulated in the sheet's stock, and posted for that sheet.
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": setup}));
    assert!(number(&sim["removed"]) > 0.0, "{sim}");
    let post = query(&doc, json!({"query": "cam_post", "setup": setup}));
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("(Pocket 1)"), "{text}");
    assert!(text.lines().any(|l| l.contains("G54")), "{text}");
    // The template's own operation stays; the copy is the sheet's own.
    let template = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(template["operations"].as_array().unwrap().len(), 1);
}

/// A sheet's copy of the template's operations is named by the sheet's
/// manual G-code (mitcad#6618).
#[test]
fn a_nest_setup_keeps_the_template_s_manual_code_after_its_own_operation() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let block = board(&mut doc, 0.0, 40.0, 30.0, 10.0);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"name": "Template"}},
        ]),
    );
    let facing = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"kind": {"type": "facing"}, "tool": 1}}),
    )["operation"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes":
               {"manual_code": [{"name": "Hold", "after": facing, "text": "M0"}]}}),
    );
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts", "parts": [{"body": block, "count": 1}],
               "stocks": [{"kind": "rectangle", "width": 300, "height": 200}],
               "template": 1}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    let sheet = setups
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == nested["setups"][0])
        .unwrap();
    assert_ne!(sheet["operations"][0]["id"], facing, "{sheet}");
    assert_eq!(
        sheet["manual_code"][0]["after"], sheet["operations"][0]["id"],
        "{sheet}"
    );
}
