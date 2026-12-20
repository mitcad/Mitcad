// SPDX-License-Identifier: MIT
//! User coordinate systems through the drafting command line (mitcad#4902):
//! the command `ucs` by origin, by two points and by an entity, typed
//! coordinates in the UCS and with `*` in the world's, ortho along a
//! turned UCS in `drafting_snap`, a model space viewport's own UCS
//! (`drafting_command_line` with `view`), the UCS `drafting_view` gives,
//! and a DXF file's named UCSs restored by name.

use serde_json::{Value, json};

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

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Types each text on D1's command line (the model space).
fn typed(doc: &mut Document<MockKernel>, texts: &[&str]) -> Value {
    let mut last = Value::Null;
    for text in texts {
        let input = if text.is_empty() {
            json!({"input": "enter"})
        } else {
            json!({"input": "text", "text": text})
        };
        last = command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
        );
        assert!(last.get("message").is_none(), "{text}: {last}");
    }
    last
}

/// Types each text on D1's command line through the model space viewport
/// `view` of sheet 0.
fn typed_in_view(doc: &mut Document<MockKernel>, view: u64, texts: &[&str]) {
    for text in texts {
        let input = if text.is_empty() {
            json!({"input": "enter"})
        } else {
            json!({"input": "text", "text": text})
        };
        let r = command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0,
                   "view": view, "input": input}),
        );
        assert!(r.get("message").is_none(), "{text}: {r}");
    }
}

/// The UCS `drafting_view` gives for the model space, or a viewport.
fn ucs(doc: &Document<MockKernel>, view: Option<u64>) -> Value {
    let mut q = json!({"query": "drafting_view", "drawing": "D1", "pixel": 1,
                       "window": [[-100, -100], [100, 100]]});
    if let Some(view) = view {
        q["sheet"] = json!(0);
        q["view"] = json!(view);
    }
    query(doc, q)["ucs"].clone()
}

fn xy(v: &Value) -> [f64; 2] {
    let p = v.as_array().unwrap_or_else(|| panic!("{v}"));
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

/// The last `LINE` of the model space, as start and end.
fn last_line(doc: &Document<MockKernel>) -> ([f64; 2], [f64; 2]) {
    let entities = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]]}),
    )["entities"]
        .clone();
    let line = entities
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e["type"] == "LINE")
        .unwrap_or_else(|| panic!("{entities}"))
        .clone();
    (xy(&line["start"]), xy(&line["end"]))
}

#[test]
fn ucs_by_origin_two_points_and_entity_and_typed_input_in_both() {
    let mut doc = drawing();
    assert_eq!(ucs(&doc, None)["world"], true);
    // By origin: typed points are read from it; `*` gives the world's.
    typed(&mut doc, &["ucs", "100,50", ""]);
    let u = ucs(&doc, None);
    assert!(near(xy(&u["origin"]), [100.0, 50.0]), "{u}");
    assert_eq!(u["world"], false);
    typed(&mut doc, &["l", "0,0", "10,0", ""]);
    assert_eq!(last_line(&doc), ([100.0, 50.0], [110.0, 50.0]));
    typed(&mut doc, &["l", "*0,0", "*10,0", ""]);
    assert_eq!(last_line(&doc), ([0.0, 0.0], [10.0, 0.0]));

    // By two points: the x axis through the second.
    typed(&mut doc, &["ucs", "*0,0", "*0,10"]);
    let u = ucs(&doc, None);
    assert!((u["angle"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    typed(&mut doc, &["l", "0,0", "@5,0", ""]);
    let (a, b) = last_line(&doc);
    assert!(near(a, [0.0, 0.0]) && near(b, [0.0, 5.0]), "{b:?}");

    // By an entity: the line just drawn, its end nearer the point the
    // origin (the UCS's 4.5,0 is the world's 0,4.5).
    typed(&mut doc, &["ucs", "e", "4.5,0"]);
    let u = ucs(&doc, None);
    assert!(near(xy(&u["origin"]), [0.0, 5.0]), "{u}");
    assert!((u["angle"].as_f64().unwrap() + std::f64::consts::FRAC_PI_2).abs() < 1e-12);

    // World again, and the change was one undo step.
    let r = typed(&mut doc, &["ucs", "w"]);
    assert_eq!(r["undo"], "UCS in the model space of Drawing1", "{r}");
    assert_eq!(ucs(&doc, None)["world"], true);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(ucs(&doc, None)["world"], false);
}

#[test]
fn ortho_follows_a_turned_ucs() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": false,
               "tracking": false, "polar": false, "ortho": true}),
    );
    typed(&mut doc, &["ucs", "0,0", "@10<30"]);
    typed(&mut doc, &["l", "0,0"]);
    let r = query(
        &doc,
        json!({"query": "drafting_snap", "drawing": "D1", "at": [10.0, 3.0], "aperture": 1}),
    );
    assert_eq!(r["guide"], "ortho", "{r}");
    let x = [30f64.to_radians().cos(), 30f64.to_radians().sin()];
    let along = 10.0 * x[0] + 3.0 * x[1];
    assert!(near(xy(&r["point"]), [along * x[0], along * x[1]]), "{r}");
}

#[test]
fn a_model_space_viewport_has_its_own_ucs() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]}
        ]}),
    );
    let subject = json!({"type": "model_space",
                         "window": {"min": [-5.0, -5.0], "max": [105.0, 25.0]},
                         "scale": 0.5});
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": subject, "at": [100, 100]}),
    );
    let view = added["view"].as_u64().unwrap();
    typed_in_view(&mut doc, view, &["ucs", "20,0", ""]);
    assert!(near(xy(&ucs(&doc, Some(view))["origin"]), [20.0, 0.0]));
    assert_eq!(ucs(&doc, None)["world"], true, "the model space's stays");
    // A line typed through the viewport is drawn in the model space, in
    // the viewport's UCS.
    typed_in_view(&mut doc, view, &["l", "0,5", "10,5", ""]);
    assert_eq!(last_line(&doc), ([20.0, 5.0], [30.0, 5.0]));
    // A view that is none, or no sheet.
    let wrong = doc.command(
        &json!({"cmd": "drafting_command_line", "drawing": "D1", "view": view,
                "input": {"input": "text", "text": "ucs"}})
        .to_string(),
    );
    assert!(wrong.unwrap_err().to_string().contains("give its sheet"));
    let wrong = doc.command(
        &json!({"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0, "view": 999,
                "input": {"input": "text", "text": "ucs"}})
        .to_string(),
    );
    assert!(wrong.unwrap_err().to_string().contains("no view 999"));
}

#[test]
fn a_dxf_files_named_ucs_is_restored_by_name() {
    let groups = "0|SECTION|2|HEADER|9|$INSUNITS|70|4|0|ENDSEC\
        |0|SECTION|2|TABLES|0|TABLE|2|UCS|5|7|70|1\
        |0|UCS|5|40|100|AcDbSymbolTableRecord|100|AcDbUCSTableRecord|2|Plan|70|0\
        |10|100|20|50|30|0|11|0|21|1|31|0|12|-1|22|0|32|0\
        |0|ENDTAB|0|ENDSEC|0|SECTION|2|ENTITIES|0|LINE|8|0|10|0|20|0|11|1|21|0\
        |0|ENDSEC|0|EOF";
    let text: String = groups
        .split('|')
        .collect::<Vec<_>>()
        .chunks(2)
        .map(|pair| format!("{}\n{}\n", pair[0], pair[1]))
        .collect();
    let dir = unique_temp_dir("drafting-ucs-4902");
    let path = dir.join("plan.dxf");
    std::fs::write(&path, text).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(imported["drawing"], "D1", "{imported}");
    // Restore offers the file's named UCS.
    let r = typed(&mut doc, &["ucs", "n", "r"]);
    assert_eq!(r["prompt"]["options"][0]["name"], "Plan", "{r}");
    typed(&mut doc, &["plan"]);
    let u = ucs(&doc, None);
    assert_eq!(u["name"], "Plan", "{u}");
    assert!(near(xy(&u["origin"]), [100.0, 50.0]), "{u}");
}
