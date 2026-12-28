// SPDX-License-Identifier: MIT
//! Jog in a document (mitcad#7240): its parameters, undo, save and reopen,
//! what its preview says of the least offset and what it refuses in words,
//! with the mock kernel, which trims no sheet: the steps themselves are
//! checked in `core/model/src/sheet/folded/jog_tests.rs` (no kernel) and
//! with the real kernel by `cli.sheet_jog`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};
use std::f64::consts::FRAC_PI_4;

struct Sheet {
    doc: Document<MockKernel>,
    body: BodyUid,
    /// A sketch with the bend line `c1` across the sheet at x = 50.
    line: FeatureUid,
}

impl Sheet {
    /// A 100 x 40 sheet, 2 thick, bends of radius 3.
    fn new(process: Option<&str>) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let mut rules = json!({"type":"sheet_rules","thickness":2,"bend_radius":3,
            "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
            "bend_relief":{"type":"round","width":2,"depth":3},
            "corner_relief":{"type":"round","width":2,"depth":3}});
        if let Some(process) = process {
            rules["process"] = json!(process);
        }
        let rules = doc.add_feature(&def(rules), None).unwrap().uid;
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(40.0))
            .unwrap()
            .region;
        let face = json!({"type":"sheet_face","rules":rules,
            "profiles":[{"sketch":sketch,"region":region}]});
        let face = doc.add_feature(&def(face), None).unwrap().uid;
        assert_eq!(doc.status(face), Some(&FeatureStatus::Ok));
        let line = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        doc.command(
            &json!({"cmd":"sketch.add_line","sketch":line,"start":[50,0],"end":[50,40]})
                .to_string(),
        )
        .unwrap();
        Self {
            doc,
            body: BodyUid::new(face, 0),
            line,
        }
    }

    fn jog(&self, offset: Value) -> Value {
        json!({"type":"sheet_jog","body":self.body,
            "panel":{"feature":self.body.feature,"slot":0},
            "line":{"sketch":self.line,"curve":"c1"},
            "stationary_side":"left","offset":offset})
    }

    fn preview(&mut self, feature: &Value) -> Value {
        let add = json!({"cmd":"add_feature","def":feature});
        serde_json::from_str(&self.doc.preview(&add.to_string()).unwrap()).unwrap()
    }

    fn query(&self, query: Value) -> Value {
        serde_json::from_str(&self.doc.query(&query.to_string()).unwrap()).unwrap()
    }
}

#[test]
fn too_small_an_offset_is_refused_with_the_least_that_fits() {
    let mut sheet = Sheet::new(None);
    // The two bends rise 3 + 3 + 2 = 8 by themselves at 90 degrees.
    for (measure, least) in [("outside", 8.0), ("inside", 6.0), ("overall", 10.0)] {
        let mut jog = sheet.jog(json!(least - 0.5));
        jog["measure"] = json!(measure);
        let preview = sheet.preview(&jog);
        assert_eq!(preview["status"], "error", "{preview}");
        let error = preview["error"].as_str().unwrap();
        assert!(
            error.contains(&format!("the least that fits is {least} mm")),
            "{error}"
        );
        // For the panel's offer; no arrow for an offset that is not built.
        assert_eq!(preview["flange_sizes"]["least_offset"], least);
        assert!(preview["flange_sizes"].get("offset").is_none(), "{preview}");
        assert!(preview["flange_sizes"]["angle"].is_object(), "{preview}");
    }
    let mut jog = sheet.jog(json!(2));
    jog["angle"] = json!(FRAC_PI_4);
    // 8 (1 - 1/√2) = 2.3431, told rounded up.
    assert_eq!(sheet.preview(&jog)["flange_sizes"]["least_offset"], 2.344);
}

#[test]
fn an_offset_that_fits_is_drawn_from_its_surface() {
    let mut sheet = Sheet::new(None);
    let sizes = sheet.preview(&sheet.jog(json!(10)))["flange_sizes"].clone();
    assert!(sizes.get("least_offset").is_none(), "{sizes}");
    // Where the second bend ends: 8 past the first one's start, which lies
    // half its allowance before the line.
    let x = sizes["offset"]["origin"][0].as_f64().unwrap();
    let half = std::f64::consts::FRAC_PI_2 * 3.8 / 2.0;
    assert!((x - (50.0 - half + 8.0)).abs() < 1e-9, "{sizes}");
    let way = sizes["offset"]["direction"][2].as_f64().unwrap();
    assert!((way.abs() - 1.0).abs() < 1e-12, "{sizes}");
    let mut flipped = sheet.jog(json!(10));
    flipped["flip"] = json!(true);
    let sizes = sheet.preview(&flipped)["flange_sizes"].clone();
    assert_eq!(sizes["offset"]["direction"][2].as_f64(), Some(-way));
}

#[test]
fn a_laser_sheet_a_curved_line_and_wrong_values_are_refused_in_words() {
    let mut sheet = Sheet::new(Some("laser_sheet"));
    let error = sheet.preview(&sheet.jog(json!(10)))["error"].to_string();
    assert!(
        error.contains("Laser Sheet") && error.contains("Kerf Bend"),
        "{error}"
    );
    let process = sheet.query(json!({"query":"sheet_process"}));
    let command = process["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["command"] == "sheet.jog")
        .expect("sheet.jog is filtered");
    assert_eq!(command["available"], false);
    assert!(
        command["reason"].as_str().unwrap().contains("Kerf Bend"),
        "{command}"
    );

    sheet = Sheet::new(Some("board"));
    let arc = json!({"cmd":"sketch.arc","sketch":sheet.line,"mode":"three_point",
        "start":[60,0],"through":[64,20],"end":[60,40]});
    sheet.doc.command(&arc.to_string()).unwrap();
    let drawn = sheet.query(json!({"query":"sketch","uid":sheet.line}));
    let arc = drawn["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "arc")
        .unwrap()["id"]
        .clone();
    let mut jog = sheet.jog(json!(10));
    jog["line"]["curve"] = arc;
    let error = sheet.preview(&jog)["error"].to_string();
    assert!(error.contains("one straight sketch line"), "{error}");
    for (offset, angle, words) in [(0.0, 1.0, "more than 0"), (10.0, 1.8, "at most 90")] {
        let mut jog = sheet.jog(json!(offset));
        jog["angle"] = json!(angle);
        let answer = sheet
            .doc
            .preview(&json!({"cmd":"add_feature","def":jog}).to_string());
        let said = match answer {
            Ok(report) => report,
            Err(error) => error.to_string(),
        };
        assert!(said.contains(words), "{said}");
    }
}

#[test]
fn its_values_are_parameters_kept_over_undo_and_a_save() {
    let mut sheet = Sheet::new(None);
    sheet
        .doc
        .command(&json!({"cmd":"add_parameter","name":"step","value":"12 mm"}).to_string())
        .unwrap();
    let mut jog = sheet.jog(json!("step / 2"));
    jog["angle"] = json!("45 deg");
    jog["measure"] = json!("overall");
    jog["keep_length"] = json!(false);
    let depth = sheet.doc.undo_depth();
    let uid = sheet.doc.add_feature(&def(jog.clone()), None).unwrap().uid;
    assert_eq!(sheet.doc.undo_depth(), depth + 1);
    let name = sheet
        .doc
        .features()
        .find(|f| f.uid == uid)
        .map(|f| f.name.clone());
    assert_eq!(name.as_deref(), Some("SheetJog1"));
    let kept = |doc: &Document<MockKernel>| -> Value {
        let query = json!({"query":"feature","uid":uid}).to_string();
        let feature: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
        feature["def"].clone()
    };
    let made = kept(&sheet.doc);
    assert_eq!(made["measure"], "overall");
    assert_eq!(made["keep_length"], false);
    // Saved and opened: the same definition.
    let opened = Document::from_json(&sheet.doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(kept(&opened), made);
    // Changed and undone, then taken out.
    sheet
        .doc
        .edit_feature(uid, &def(sheet.jog(json!(20))))
        .unwrap();
    assert_ne!(kept(&sheet.doc), made);
    sheet.doc.undo();
    assert_eq!(kept(&sheet.doc), made);
    sheet.doc.undo();
    assert!(sheet.doc.status(uid).is_none());
}
