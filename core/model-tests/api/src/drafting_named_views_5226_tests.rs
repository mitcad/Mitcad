// SPDX-License-Identifier: MIT
//! Named views of 2D drafting (mitcad#5226): `drafting_named_view` saves a
//! window by its middle or its corners, of the model space or a sheet's
//! paper space, renames, describes and deletes one, each one undo step;
//! `drafting_named_views` lists them; View on the command line saves the
//! window shown (`shown`) and a window by corners, and Restore gives the
//! view's window as a view change with its sheet; the views and the active
//! view written as DXF and read back.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A design with one drawing, D1, of one sheet.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn views(doc: &Document<MockKernel>, drawing: &str) -> Value {
    query(
        doc,
        json!({"query": "drafting_named_views", "drawing": drawing}),
    )
}

fn view<'v>(views: &'v Value, name: &str) -> Option<&'v Value> {
    views["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
}

fn xy(v: &Value) -> [f64; 2] {
    let p = v.as_array().unwrap_or_else(|| panic!("{v}"));
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

/// Types each text (Enter for an empty one) on D1's command line, in the
/// model space or with `sheet` on that sheet, telling it what is shown.
fn typed(
    doc: &mut Document<MockKernel>,
    sheet: Option<usize>,
    shown: Value,
    texts: &[&str],
) -> Value {
    let mut last = Value::Null;
    for text in texts {
        let input = if text.is_empty() {
            json!({"input": "enter"})
        } else {
            json!({"input": "text", "text": text})
        };
        let mut c = json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input,
                           "shown": shown});
        if let Some(si) = sheet {
            c["sheet"] = json!(si);
        }
        last = command(doc, c);
        assert!(last.get("message").is_none(), "{text}: {last}");
    }
    last
}

#[test]
fn views_are_saved_renamed_described_and_deleted_as_json() {
    let mut doc = drawing();
    assert_eq!(views(&doc, "D1")["views"], json!([]));
    assert_eq!(views(&doc, "D1")["active"], Value::Null);
    // By two corners, in the model space.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail A",
               "window": [[200, 120], [0, 0]]}),
    );
    assert_eq!(r["space"], "model", "{r}");
    assert!(near(xy(&r["center"]), [100.0, 60.0]), "{r}");
    assert_eq!(
        (r["height"].as_f64(), r["width"].as_f64()),
        (Some(120.0), Some(200.0))
    );
    // By its middle on the sheet: paper millimetres, the width the height.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Title block",
               "sheet": 0, "center": [380, 30], "height": 60}),
    );
    assert_eq!(
        (r["space"].as_str(), r["sheet"].as_u64()),
        (Some("paper"), Some(0)),
        "{r}"
    );
    assert_eq!(r["width"].as_f64(), Some(60.0));
    let list = views(&doc, "D1");
    assert_eq!(list["views"].as_array().unwrap().len(), 2, "{list}");
    assert!(view(&list, "Title block").is_some());

    // Renamed and described: one undo step, undone.
    command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "detail a",
               "rename": "Detail B", "category": "Details", "description": "The corner"}),
    );
    let list = views(&doc, "D1");
    let b = view(&list, "Detail B").unwrap_or_else(|| panic!("{list}"));
    assert_eq!(
        (b["category"].as_str(), b["description"].as_str()),
        (Some("Details"), Some("The corner"))
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(view(&views(&doc, "D1"), "Detail A").is_some());
    command(&mut doc, json!({"cmd": "redo"}));

    // Refusals: both ways of a window, no size, no such view, a name DXF
    // does not take.
    for bad in [
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "X",
               "window": [[0, 0], [1, 1]], "center": [0, 0], "height": 1}),
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "X",
               "window": [[0, 0], [5, 0]]}),
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Nothing",
               "category": "C"}),
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "a:b",
               "center": [0, 0], "height": 1}),
    ] {
        refused(&mut doc, bad);
    }

    // Deleted.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail B",
               "delete": true}),
    );
    assert_eq!(r["deleted"], "Detail B");
    assert!(view(&views(&doc, "D1"), "Detail B").is_none());
}

#[test]
fn view_saves_and_restores_through_the_command_line() {
    let mut doc = drawing();
    let shown = json!([[0, 0], [100, 50]]);
    // Save: the window shown, one undo step named after View.
    let r = typed(&mut doc, None, shown.clone(), &["view", "s", "Plan"]);
    assert_eq!(r["undo"], "View in the model space of Drawing1", "{r}");
    let list = views(&doc, "D1");
    let plan = view(&list, "Plan").unwrap_or_else(|| panic!("{list}"));
    assert!(near(xy(&plan["center"]), [50.0, 25.0]), "{plan}");
    // Window: a name and two corners.
    typed(
        &mut doc,
        None,
        shown.clone(),
        &["v", "w", "Corner", "10,10", "30,20"],
    );
    let list = views(&doc, "D1");
    let corner = view(&list, "Corner").unwrap();
    assert!(near(xy(&corner["center"]), [20.0, 15.0]), "{corner}");
    // A view of the sheet, saved on it.
    typed(
        &mut doc,
        Some(0),
        json!([[0, 0], [420, 297]]),
        &["v", "s", "Sheet"],
    );
    assert_eq!(view(&views(&doc, "D1"), "Sheet").unwrap()["sheet"], 0);

    // Restore: the window as a view change, no undo step; the sheet's
    // view restored from the model space names its sheet.
    let r = typed(&mut doc, None, shown.clone(), &["v", "r", "plan"]);
    assert_eq!(r["view"]["change"], "restore", "{r}");
    assert!(near(xy(&r["view"]["min"]), [0.0, 0.0]), "{r}");
    assert!(near(xy(&r["view"]["max"]), [100.0, 50.0]), "{r}");
    assert!(r.get("undo").is_none(), "{r}");
    assert!(r["view"].get("sheet").is_none(), "{r}");
    let r = typed(&mut doc, None, shown.clone(), &["v", "r", "Sheet"]);
    assert_eq!(r["view"]["sheet"], 0, "{r}");
    assert!(near(xy(&r["view"]["max"]), [420.0, 297.0]), "{r}");
    // The names offered at Restore.
    let r = typed(&mut doc, None, shown, &["v", "r"]);
    let offered: Vec<&str> = r["prompt"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert!(
        offered.contains(&"Plan") && offered.contains(&"Sheet"),
        "{r}"
    );
}

#[test]
fn the_views_and_active_view_are_written_as_dxf_and_read_back() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1",
               "entities": [{"type": "LINE", "start": [0, 0], "end": [100, 50]}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Plan",
               "center": [50, 25], "height": 30, "width": 60, "twist": 0.5,
               "category": "Plans"}),
    );
    // A view of the sheet's layout, in paper millimetres.
    command(
        &mut doc,
        json!({"cmd": "drafting_named_view", "drawing": "D1", "name": "Title", "sheet": 0,
               "center": [380, 30], "height": 60, "width": 80}),
    );
    // With MITCAD_DXF_PROBE_DIR set, the files are kept under 5226/ and
    // named in 5226/manifest.tsv for a strict reader's probe (probe-dxf.ps1,
    // mitcad#5193): each opened with no discarded drawing and no errors,
    // its views listed as saved.
    let probe =
        std::env::var_os("MITCAD_DXF_PROBE_DIR").map(|p| std::path::PathBuf::from(p).join("5226"));
    let dir = match &probe {
        Some(probe) => {
            std::fs::create_dir_all(probe).unwrap();
            probe.clone()
        }
        None => unique_temp_dir("drafting-views-5226"),
    };
    let mut manifest = String::from("file\tversion\tholds\n");
    for version in ["r2000", "r2018"] {
        let file = format!("views-{version}.dxf");
        manifest.push_str(&format!(
            "{file}\t{version}\tthe model space's named view Plan (turned, category \
             Plans) and the layout's named view Title, the active view written\n"
        ));
        let path = dir.join(&file);
        let path = path.to_str().unwrap();
        command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path,
                   "version": version, "active_view": [[-10, -10], [110, 60]]}),
        );
        let mut read = Document::new(MockKernel::default());
        let imported = command(
            &mut read,
            json!({"cmd": "drafting_import_dxf", "path": path}),
        );
        let id = imported["drawing"].as_str().unwrap().to_string();
        let list = views(&read, &id);
        let plan = view(&list, "Plan").unwrap_or_else(|| panic!("{version}: {list}"));
        assert!(near(xy(&plan["center"]), [50.0, 25.0]), "{version}: {plan}");
        assert!(
            (plan["twist"].as_f64().unwrap() - 0.5).abs() < 1e-9,
            "{plan}"
        );
        assert_eq!(plan["category"], "Plans");
        let active = &list["active"];
        assert!(
            near(xy(&active["center"]), [50.0, 25.0]),
            "{version}: {list}"
        );
        assert!(
            (active["width"].as_f64().unwrap() - 120.0).abs() < 1e-9,
            "{list}"
        );
        let title = view(&list, "Title").unwrap_or_else(|| panic!("{version}: {list}"));
        assert_eq!(title["space"], "paper", "{version}: {title}");
        assert_eq!(title["sheet"], 0, "{version}: {title}");
        assert!(
            near(xy(&title["center"]), [380.0, 30.0]),
            "{version}: {title}"
        );
        assert!(
            (title["height"].as_f64().unwrap() - 60.0).abs() < 1e-9,
            "{title}"
        );
    }
    if let Some(probe) = probe {
        std::fs::write(probe.join("manifest.tsv"), manifest).unwrap();
    }
    // The drawing itself keeps no active view: the export's is the file's.
    assert_eq!(views(&doc, "D1")["active"], Value::Null);
}
