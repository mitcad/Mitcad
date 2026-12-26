// SPDX-License-Identifier: MIT
//! A `.dwg` drawing's 2D content as a drawing (mitcad#4752):
//! `drafting_import_dwg` reads the 2D test drawing of `mitcad-dwg` (R2000
//! and R2018) into a new drawing whose model space holds it, its layout a
//! sheet with the layout's paper and its viewport onto the model space; a
//! 3D solid, an entity lifted off the plane and one shown by its proxy
//! graphics counted; a layout viewport looking at the model in 3D a base
//! view of the design's bodies. One undo step; a file that is no drawing
//! is refused with nothing added.

use serde_json::{Value, json};

use mitcad_dwg::{Version, sample2d};
use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

#[test]
fn a_dwg_file_becomes_a_drawing_with_its_layout_as_a_sheet() {
    let dir = unique_temp_dir("drafting-dwg-4752");
    for v in [Version::R2000, Version::R2018] {
        let path = dir.join(format!("plan-{}.dwg", v.name()));
        std::fs::write(&path, sample2d::drawing(v)).unwrap();
        let mut doc = Document::new(MockKernel::default());

        let imported = command(
            &mut doc,
            json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap()}),
        );
        assert_eq!(imported["drawing"], "D1", "{imported}");
        assert_eq!(imported["name"], format!("plan-{}", v.name()), "{imported}");
        assert_eq!(imported["version"], v.name(), "{imported}");
        assert_eq!(imported["units"]["unit"], "millimeters", "{imported}");
        assert_eq!(imported["defects"], json!([]), "{imported}");
        assert_eq!(imported["failed"], 0, "{imported}");
        assert!(imported["read"]["LINE"].as_u64() >= Some(1), "{imported}");
        assert_eq!(imported["three_d"]["3DSOLID"], 1, "{imported}");
        assert_eq!(imported["flattened"], 1, "{imported}");
        assert_eq!(imported["proxies"], 1, "{imported}");
        assert_eq!(imported["views_3d"], 0, "{imported}");
        assert_eq!(imported["not_drawn"], json!({}), "{imported}");
        assert_eq!(
            imported["notes"].as_array().map(Vec::len),
            Some(3),
            "{imported}"
        );
        assert!(
            imported["sheets"]
                .as_array()
                .unwrap()
                .contains(&json!("Layout1")),
            "{imported}"
        );
        let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
        assert_eq!(undo, format!("Add plan-{}", v.name()));

        // The layout's sheet: the paper's size, the viewport onto the
        // model space as a view.
        let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
        let sheet = drawing["sheets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "Layout1")
            .unwrap_or_else(|| panic!("{drawing}"))
            .clone();
        assert_eq!(sheet["size"], "A4", "{sheet}");
        assert_eq!(sheet["views"].as_array().map(Vec::len), Some(1), "{sheet}");
    }
}

/// A mixed drawing of 3D and 2D content whose layout's viewport looks at
/// the model from the front, right and above: its 2D content becomes the
/// drawing's model space, its layout a sheet, and the viewport a base
/// view of the design's bodies (here a box, as `import_dwg` brings the
/// drawing's solids) seen from that side, in place of a view of the model
/// space; the 3D solid is left to the 3D import.
#[test]
fn a_layout_viewport_in_3d_becomes_a_base_view_of_the_bodies() {
    let dir = unique_temp_dir("drafting-dwg-4752-3d");
    for v in [Version::R2000, Version::R2018] {
        let path = dir.join(format!("mixed-{}.dwg", v.name()));
        std::fs::write(&path, sample2d::drawing_viewed_from(v, [1.0, -1.0, 1.0])).unwrap();
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
                   "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
        );
        assert_eq!(
            query(&doc, json!({"query": "bodies"}))
                .as_array()
                .map(Vec::len),
            Some(1)
        );

        let imported = command(
            &mut doc,
            json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap()}),
        );
        assert_eq!(imported["drawing"], "D1", "{imported}");
        assert_eq!(imported["views_3d"], 1, "{imported}");
        assert_eq!(imported["three_d"]["3DSOLID"], 1, "{imported}");
        assert!(imported["read"]["LINE"].as_u64() >= Some(1), "{imported}");

        let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
        let sheet = drawing["sheets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "Layout1")
            .unwrap_or_else(|| panic!("{drawing}"))
            .clone();
        let views = sheet["views"].as_array().unwrap();
        assert_eq!(views.len(), 1, "{sheet}");
        let base = views
            .iter()
            .find(|view| view["type"] == "base")
            .unwrap_or_else(|| panic!("{v}: no base view in {sheet}"));
        let subject = base["subject"].to_string();
        assert!(
            subject.contains("design") || subject.contains("F1.b0"),
            "{v}: {subject}"
        );
    }
}

/// A layout viewport whose view target is off the origin (mitcad#6841)
/// shows the model about its view center from that target: 120 by 80 about
/// 40,20 from 300,-200.
#[test]
fn a_layout_viewport_with_a_view_target_shows_the_window_the_file_shows() {
    let dir = unique_temp_dir("drafting-dwg-6841");
    let path = dir.join("target.dwg");
    let bytes = sample2d::drawing_with_view_target(Version::R2018, [300.0, -200.0, 0.0]);
    std::fs::write(&path, bytes).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap()}),
    );
    let drawing = doc.find_drawing("D1").unwrap();
    let sheet = drawing.sheets.iter().find(|s| s.name == "Layout1").unwrap();
    assert_eq!(sheet.views.len(), 1);
    let (window, scale, _) = sheet.views[0]
        .subject
        .as_ref()
        .and_then(|s| s.model_space())
        .expect("a model space viewport");
    assert_eq!((window.min, window.max), ([280.0, -220.0], [400.0, -140.0]));
    assert_eq!(scale, 1.0);
}

#[test]
fn a_file_that_is_no_drawing_adds_nothing() {
    let dir = unique_temp_dir("drafting-dwg-4752-refused");
    let path = dir.join("not.dwg");
    std::fs::write(&path, b"AC1015 and nothing else").unwrap();
    let mut doc = Document::new(MockKernel::default());
    let refused = doc.command(
        &json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap()}).to_string(),
    );
    assert!(refused.is_err());
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));
}

/// File › Open of a `.dwg` reads its 2D content with `only_with_2d`: a
/// drawing with 2D content becomes a drawing; one without (an empty
/// drawing, as a drawing with only 3D content is to the 2D read) adds
/// nothing and says so with a null `drawing`.
#[test]
fn only_with_2d_adds_a_drawing_only_for_2d_content() {
    let dir = unique_temp_dir("drafting-dwg-4752-only-2d");
    let plan = dir.join("plan.dwg");
    std::fs::write(&plan, sample2d::drawing(Version::R2018)).unwrap();
    let empty = dir.join("empty.dwg");
    let bytes = mitcad_dwg::write::drawing(&Default::default(), &Default::default()).unwrap();
    std::fs::write(&empty, bytes).unwrap();
    let mut doc = Document::new(MockKernel::default());

    let skipped = command(
        &mut doc,
        json!({"cmd": "drafting_import_dwg", "path": empty.to_str().unwrap(), "only_with_2d": true}),
    );
    assert_eq!(skipped["drawing"], Value::Null, "{skipped}");
    assert_eq!(skipped["version"], "R2000", "{skipped}");
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));

    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dwg", "path": plan.to_str().unwrap(), "only_with_2d": true}),
    );
    assert_eq!(imported["drawing"], "D1", "{imported}");
    assert_eq!(imported["name"], "plan", "{imported}");
}
