// SPDX-License-Identifier: MIT
//! Comparisons of designs with CAM (mitcad#7223), with the mock kernel: the
//! setups, operations, toolpath patterns, machines with their tools, nests,
//! posts and holders of a design's file before and after a change.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_diff::cam::{CamChange, CamItem};
use mitcad_model_diff::*;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Document<MockKernel>, commands: Value) {
    doc.command(&commands.to_string())
        .unwrap_or_else(|e| panic!("{commands}: {e}"));
}

/// A block with a router, the setup Setup 1 (1) and its operations Contour
/// 1 (2) at 800 mm/min down to `-depth`, Pocket 1 (3) and Pocket 2 (4).
fn machined() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let pocket = json!({"cmd": "cam_operation_add", "setup": 1, "operation":
        {"kind": {"type": "pocket"}, "tool": 1,
         "inputs": [{"kind": "region", "sketch": "F1", "region": R}]}});
    run(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "depth", "value": 5},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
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
                    {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                    {"number": 2, "name": "Finisher", "shape": {"kind": "flat"}, "diameter": 4,
                     "flute_length": 12, "length": 20}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"machine": "router"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation":
                {"kind": {"type": "contour", "side": "outside"}, "tool": 1,
                 "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
                 "depths": {"bottom": "-depth"}, "cutting": {"feed": 800}}},
            pocket,
            pocket,
        ]),
    );
    doc
}

/// The comparison of a document's design file before and after `commands`.
fn changed(doc: &mut Document<MockKernel>, commands: Value) -> DesignDiff {
    let before = doc.to_json();
    run(doc, commands);
    diff_files(&before, &doc.to_json()).unwrap()
}

/// The comparison of a design's file before and after an edit of its CAM
/// section.
fn edited(from: impl Fn(&mut Value), to: impl Fn(&mut Value)) -> DesignDiff {
    let text = machined().to_json();
    let file = |edit: &dyn Fn(&mut Value)| {
        let mut file: Value = serde_json::from_str(&text).unwrap();
        assert!(file["cam"]["setups"].is_array(), "{file}");
        edit(&mut file["cam"]);
        file.to_string()
    };
    diff_files(&file(&from), &file(&to)).unwrap()
}

fn texts(changes: &[CamChange]) -> Vec<&str> {
    changes.iter().map(|c| c.text.as_str()).collect()
}

/// The lines of what differs in the first setup listed.
fn in_setup(diff: &DesignDiff) -> Vec<&str> {
    texts(&diff.cam.setups[0].items)
}

#[test]
fn a_changed_feed_is_told_under_its_setup() {
    let mut doc = machined();
    let diff = changed(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {"cutting": {"feed": 1000}}}),
    );
    assert!(!diff.identical);
    assert_eq!(diff.summary, "1 CNC operation changed");
    assert_eq!(diff.plain_summary(), "CNC operations changed: 1");
    assert_eq!(
        diff.to_plain_text(),
        "Summary: CNC operations changed: 1\n\
         CNC:\n  Setup 1:\n    Contour 1: Feed 800 mm/min -> 1000 mm/min\n"
    );
    assert_eq!(
        diff.to_text(),
        "Summary: 1 CNC operation changed\n\
         CNC:\n  Setup 1 (setup 1):\n    Contour 1 (operation 2): Feed 800 mm/min -> 1000 mm/min\n"
    );
    // The answer names each by its id, for a program to find it again.
    let json = diff.to_json();
    let setup = &json["cam"]["setups"][0];
    assert_eq!(setup["cam_setup"], json!(1));
    assert_eq!(setup["fields"], json!([]));
    assert_eq!(
        setup["items"][0],
        json!({"cam_operation": 2, "kind": "modified", "name": "Contour 1", "moved": false,
               "fields": [{"field": "cutting.feed", "label": "Feed", "from": 800.0, "to": 1000.0,
                           "from_text": "800 mm/min", "to_text": "1000 mm/min",
                           "text": "Feed 800 mm/min -> 1000 mm/min"}],
               "text": "Contour 1 (operation 2): Feed 800 mm/min -> 1000 mm/min"})
    );
}

#[test]
fn values_are_told_in_the_designs_unit() {
    let mut doc = machined();
    run(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    let diff = changed(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {"cutting": {"feed": 1016}}}),
    );
    assert_eq!(
        in_setup(&diff),
        ["Contour 1 (operation 2): Feed 31.496063 in/min -> 40 in/min"]
    );
    // The unit alone changes nothing in the CAM.
    let diff = changed(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    assert!(diff.cam.is_empty(), "{:?}", diff.cam);
}

#[test]
fn an_expression_and_the_value_it_gives_are_told() {
    let mut doc = machined();
    // The value follows the parameter.
    let diff = changed(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "depth", "value": 6}),
    );
    assert_eq!(
        in_setup(&diff),
        ["Contour 1 (operation 2): Bottom -5 mm -> -6 mm (-depth)"]
    );
    // The expression itself.
    let diff = changed(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2,
               "changes": {"depths": {"bottom": "-depth - 1"}}}),
    );
    assert_eq!(
        in_setup(&diff),
        ["Contour 1 (operation 2): Bottom -depth -> -depth - 1 (-6 mm -> -7 mm)"]
    );
    // A renamed parameter is the parameter's change, not the operation's.
    let diff = changed(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "depth", "new_name": "how_deep"}),
    );
    assert_eq!(diff.parameters.len(), 1);
    assert!(diff.cam.is_empty(), "{:?}", diff.cam);
}

#[test]
fn operations_are_added_deleted_moved_and_renamed() {
    let mut doc = machined();
    let diff = changed(
        &mut doc,
        json!([
            {"cmd": "cam_operation_move", "operation": 4, "index": 0},
            {"cmd": "cam_operation_edit", "operation": 2,
             "changes": {"name": "Outline", "tool": 2, "suppressed": true}},
            {"cmd": "cam_operation_add", "setup": 1, "operation":
                {"name": "Last", "kind": {"type": "pocket"}, "tool": 1,
                 "inputs": [{"kind": "region", "sketch": "F1", "region": R}]}},
        ]),
    );
    let items = &diff.cam.setups[0].items;
    let of = |id: u32| {
        items
            .iter()
            .find(|c| c.item == CamItem::CamOperation(id))
            .unwrap_or_else(|| panic!("no operation {id}: {items:?}"))
    };
    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(
        (of(4).kind, of(4).moved, of(4).text.as_str()),
        (
            Kind::Moved,
            true,
            "Pocket 2 (operation 4): moved to the start"
        )
    );
    let outline = of(2);
    assert_eq!(outline.kind, Kind::Modified);
    let fields: Vec<&str> = outline.fields.iter().map(|f| f.text.as_str()).collect();
    assert!(fields.contains(&"renamed from Contour 1"), "{fields:?}");
    assert!(
        fields.contains(&"Tool T1 6 mm flat end mill -> T2 Finisher"),
        "{fields:?}"
    );
    assert!(fields.contains(&"suppressed"), "{fields:?}");
    assert_eq!(of(5).text, "Last (operation 5): added after Pocket 1");
    assert_eq!(
        diff.plain_summary(),
        "CNC operations added: 1, CNC operations changed: 2"
    );
    let diff = changed(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": 3}),
    );
    assert_eq!(in_setup(&diff), ["Pocket 1 (operation 3): deleted"]);
    assert_eq!(diff.cam.setups[0].items[0].kind, Kind::Deleted);
    assert_eq!(diff.plain_summary(), "CNC operations deleted: 1");
}

#[test]
fn setups_are_added_deleted_moved_and_changed() {
    let mut doc = machined();
    run(
        &mut doc,
        json!([
            {"cmd": "cam_setup_add", "setup": {"name": "Back", "machine": "router"}},
            {"cmd": "cam_setup_add", "setup": {"name": "Side", "machine": "router"}},
        ]),
    );
    let diff = changed(
        &mut doc,
        json!([
            {"cmd": "cam_setup_delete", "setup": "Side"},
            {"cmd": "cam_setup_move", "setup": "Back", "index": 0},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"safe_height": 20, "work_offset": 2}},
            {"cmd": "cam_setup_add", "setup": {"name": "New", "machine": "router"}},
        ]),
    );
    let lines: Vec<String> = diff
        .to_plain_text()
        .lines()
        .skip_while(|line| *line != "CNC:")
        .map(str::to_owned)
        .collect();
    let has = |line: &str| lines.iter().any(|l| l == line);
    assert!(has("  Side: deleted"), "{lines:?}");
    assert!(has("  New: added after Setup 1"), "{lines:?}");
    assert!(
        lines.iter().any(|l| l.starts_with("  Setup 1: ")
            && l.contains("Safe Height ")
            && l.contains(" -> 20 mm")
            && l.contains("Work Offset 1 -> 2")),
        "{lines:?}"
    );
    // One of the two changed places: the other keeps the order.
    let moved = diff.cam.setups.iter().filter(|c| c.moved).count();
    assert_eq!(moved, 1, "{lines:?}");
}

#[test]
fn a_design_that_gets_its_first_setup_lists_it_with_its_operations() {
    let doc = machined();
    let mut before: Value = serde_json::from_str(&doc.to_json()).unwrap();
    before.as_object_mut().unwrap().remove("cam");
    let diff = diff_files(&before.to_string(), &doc.to_json()).unwrap();
    let plain = diff.to_plain_text();
    assert!(
        plain.contains(
            "CNC:\n  Setup 1: added at the start\n    Contour 1: added at the start\n    \
             Pocket 1: added after Contour 1\n"
        ),
        "{plain}"
    );
    assert!(
        plain.contains("  Bench router (machine): added\n"),
        "{plain}"
    );
}

/// A field some operations' panels name otherwise than others', and a
/// switch that is on where the file leaves it out.
#[test]
fn a_slope_finishings_fields_have_its_panels_names() {
    let kind = |kind: Value| {
        move |cam: &mut Value| cam["setups"][0]["operations"][0]["kind"] = kind.clone()
    };
    let diff = edited(
        kind(json!({"type": "slope_finish", "slope": 30})),
        kind(json!({"type": "slope_finish", "slope": 45, "spiral_steep": false})),
    );
    assert_eq!(
        in_setup(&diff),
        ["Contour 1 (operation 2): Split Angle 30 deg -> 45 deg; Steep: Spiral on -> off"]
    );
    let diff = edited(
        kind(json!({"type": "raster_finish", "slope": 30})),
        kind(json!({"type": "raster_finish", "slope": 45})),
    );
    assert_eq!(
        in_setup(&diff),
        ["Contour 1 (operation 2): Steepest Slope 30 deg -> 45 deg"]
    );
}

#[test]
fn toolpath_patterns_are_compared_under_their_setup() {
    let pattern = |spacing: Value| {
        move |cam: &mut Value| {
            cam["setups"][0]["patterns"] = json!([{"name": "Plates", "operations": [2, 3],
                "kind": {"type": "linear", "count": 2, "spacing": spacing}}]);
        }
    };
    let diff = edited(pattern(json!(60)), pattern(json!("70 mm")));
    assert_eq!(
        in_setup(&diff),
        ["Plates (toolpath pattern of operation 2): Spacing 60 mm -> 70 mm"]
    );
    assert_eq!(diff.plain_summary(), "toolpath patterns changed: 1");
    let diff = edited(|_| {}, pattern(json!(60)));
    assert_eq!(
        in_setup(&diff),
        ["Plates (toolpath pattern of operation 2): added"]
    );
    let diff = edited(pattern(json!(60)), |_| {});
    assert_eq!(
        in_setup(&diff),
        ["Plates (toolpath pattern of operation 2): deleted"]
    );
}

/// Picks as a whole, a quantity in a number with one in an expression, and
/// a row become a circle (mitcad#7227).
#[test]
fn a_patterns_picks_and_quantities_are_told_by_their_names() {
    let pattern = |kind: Value| {
        move |cam: &mut Value| {
            cam["setups"][0]["patterns"] =
                json!([{"name": "Plates", "operations": [2, 3], "kind": kind}]);
        }
    };
    let changes = |from: Value, to: Value| -> Vec<String> {
        let diff = edited(pattern(from), pattern(to));
        let [setup] = &diff.cam.setups[..] else {
            panic!("{}", diff.to_text());
        };
        let [plates] = &setup.items[..] else {
            panic!("{}", diff.to_text());
        };
        plates.fields.iter().map(|f| f.text.clone()).collect()
    };
    let row = |direction: Value, count: Value| json!({"type": "linear", "direction": direction, "count": count});
    let axis = |extra: Value| {
        let mut kind = json!({"type": "circular", "axis": [0, 0], "count": 4});
        for (key, value) in extra.as_object().unwrap() {
            kind[key] = value.clone();
        }
        kind
    };
    let line = json!({"at": {"sketch": "F1", "curve": "c1"}});
    let flipped = json!({"at": {"sketch": "F1", "curve": "c1"}, "flip": true});
    assert_eq!(
        changes(row(json!([1, 0]), json!(2)), row(json!([1, 0]), json!(3))),
        ["Quantity 2 -> 3"]
    );
    assert_eq!(
        changes(
            row(json!([1, 0]), json!(2)),
            row(json!([1, 0]), json!("1 + 2"))
        ),
        ["Quantity 2 -> 1 + 2 (2 -> 3)"]
    );
    assert_eq!(
        changes(row(json!([1, 0]), json!(2)), row(line.clone(), json!(2))),
        ["Direction 1 changed"]
    );
    assert_eq!(
        changes(row(line, json!(2)), row(flipped, json!(2))),
        ["Direction 1 changed"]
    );
    assert_eq!(
        changes(
            axis(json!({})),
            axis(json!({"angle": 180, "rotate_copies": false}))
        ),
        ["Total Angle (none) -> 180 deg", "Rotate Copies on -> off"]
    );
}

#[test]
fn machines_and_their_tools_are_compared_by_number() {
    let diff = edited(
        |_| {},
        |cam| {
            let machine = &mut cam["machines"][0];
            machine["machine"]["name"] = json!("Big router");
            machine["machine"]["max_feed"] = json!(4000);
            let tools = machine["tools"]["tools"].as_array_mut().unwrap();
            tools[0]["diameter"] = json!(8);
            let mut added = tools[1].clone();
            tools.remove(1);
            added["number"] = json!(7);
            added["name"] = json!("Spare");
            tools.push(added);
        },
    );
    let machine = &diff.cam.machines[0];
    assert_eq!(
        machine.text,
        "Big router (machine router): Maximum Feed 5000 mm/min -> 4000 mm/min; \
         renamed from Bench router"
    );
    assert_eq!(
        texts(&machine.items),
        [
            "T1 6 mm flat end mill (tool 1): Diameter 6 mm -> 8 mm",
            "T2 Finisher (tool 2): deleted",
            "T7 Spare (tool 7): added",
        ]
    );
}

#[test]
fn nests_posts_and_holders_are_compared_by_id() {
    let kept = |spacing: f64, version: u32, gauge: f64| {
        move |cam: &mut Value| {
            cam["nests"] = json!([{"id": 1, "name": "Nest 1", "parts": [{"body": "F2.b0"}],
                "stocks": [{"kind": "rectangle", "width": 600, "height": 400}],
                "spacing": spacing}]);
            cam["posts"] =
                json!([{"id": "shop", "post": {"name": "Shop post", "version": version}}]);
            cam["holders"] =
                json!([{"id": "er16", "holder": {"name": "ER16", "gauge_length": gauge}}]);
        }
    };
    let diff = edited(kept(6.0, 1, 40.0), kept(8.0, 2, 45.0));
    assert_eq!(
        texts(&diff.cam.nests),
        ["Nest 1 (nest 1): Spacing 6 mm -> 8 mm"]
    );
    assert_eq!(
        texts(&diff.cam.posts),
        ["Shop post (post shop): Version 1 -> 2"]
    );
    assert_eq!(
        texts(&diff.cam.holders),
        ["ER16 (tool holder er16): Gauge length 40 mm -> 45 mm"]
    );
    assert_eq!(
        diff.plain_summary(),
        "sheet nests changed: 1, CNC posts changed: 1, tool holders changed: 1"
    );
}

/// The next id, the program last posted and the fingerprint of a kept
/// toolpath are not the user's changes.
#[test]
fn a_new_post_alone_is_no_change() {
    let diff = edited(
        |_| {},
        |cam| {
            cam["next_id"] = json!(40);
            cam["posted"] = json!([{"setup": 1, "date": "2026-12-01", "dialect": "grbl",
                "units": "millimetres", "program": "p", "choices": "c", "text": "G21\n",
                "text_hash": "h", "lines": 1}]);
            cam["setups"][0]["operations"][0]["generated"] =
                json!("0123456789abcdef0123456789abcdef");
        },
    );
    assert!(diff.identical, "{diff:?}");
    assert_eq!(diff.to_plain_text(), "No differences\n");
}

/// A setup's Stock Material is one field, told by the material's name, and
/// a cutting group's word of before is the material it means (mitcad#7215);
/// a tool's rows are told by what they are for.
#[test]
fn a_stock_material_is_told_by_its_name() {
    let mut doc = machined();
    let pick = |material: Value| json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": material}});
    let diff = changed(&mut doc, pick(json!({"material": "steel_1040"})));
    let setup = &diff.cam.setups[0];
    assert_eq!(
        setup.text,
        "Setup 1 (setup 1): Stock Material From Body -> Steel 1040"
    );
    assert_eq!(setup.fields.len(), 1, "{setup:?}");
    assert_eq!(setup.fields[0].to, json!({"material": "steel_1040"}));
    let diff = changed(&mut doc, pick(Value::Null));
    assert_eq!(
        diff.cam.setups[0].text,
        "Setup 1 (setup 1): Stock Material Steel 1040 -> (none)"
    );

    // The word of a design of before, and what the next edit makes of it.
    let stock = |material: Value, cut_as: Value| {
        move |cam: &mut Value| {
            let setup = cam["setups"][0].as_object_mut().unwrap();
            setup.insert("stock_material".to_owned(), material.clone());
            if !cut_as.is_null() {
                setup.insert("cut_as".to_owned(), cut_as.clone());
            }
        }
    };
    let word = json!("steel_1040");
    let settled = stock(json!({"material": "steel_1040"}), word.clone());
    let diff = edited(stock(word.clone(), Value::Null), settled);
    assert!(diff.cam.is_empty(), "{:?}", diff.cam);
    let diff = edited(
        stock(word, Value::Null),
        stock(json!({"material": "titanium"}), Value::Null),
    );
    assert_eq!(diff.cam.setups[0].fields.len(), 1, "{:?}", diff.cam);
    assert!(
        diff.cam.setups[0]
            .text
            .starts_with("Setup 1 (setup 1): Stock Material Steel 1040 -> "),
        "{:?}",
        diff.cam
    );

    let row = |material: &'static str| {
        move |cam: &mut Value| {
            cam["machines"][0]["tools"]["tools"][0]["cutting_data"] = json!([{"material": material,
                "spindle_rpm": 9000, "feed": 700, "plunge_feed": 200}]);
        }
    };
    let diff = edited(row("aluminium_6061"), row("steel_4140"));
    assert_eq!(
        texts(&diff.cam.machines[0].items),
        ["T1 6 mm flat end mill (tool 1): Material Aluminum 6061 -> Alloy steel 4140"]
    );
}

/// A design without CAM is answered as before it was compared.
#[test]
fn a_design_without_cam_has_no_cam_in_the_answer() {
    let mut doc = Document::new(MockKernel::default());
    let diff = changed(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "depth", "value": 5}),
    );
    assert!(diff.to_json().get("cam").is_none());
    assert_eq!(
        diff.to_text(),
        "Summary: +1 parameter\nParameters:\n  depth = 5 mm: added\n"
    );
}
