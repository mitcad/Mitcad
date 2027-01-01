// SPDX-License-Identifier: MIT
//! The 3D views and size tables sent with a library (mitcad#8141) against
//! the fake service, which keeps them as the service does: of a component of
//! several sizes both, of one of one size its view, of one whose view could
//! not be made neither, and the library is sent all the same; unchanged, a
//! view is neither made nor uploaded again; one over the limit is left out.

use std::path::Path;

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_libraries};
use crate::library_views::MAX_VIEW_BYTES;

/// A screw's parameters with a closed table of two sizes: a text option, a
/// column in inches, a column that is a formula, and an option its rows
/// leave open.
fn screw() -> Value {
    json!({
        "format": "mitcad", "version": 2,
        "units": {"length": "mm", "angle": "deg"},
        "parameters": [
            {"name": "Size", "expression": "'M6'", "unit": "Text"},
            {"name": "L", "expression": "20 mm", "unit": "mm", "value": 20.0},
            {"name": "D", "expression": "6 mm", "unit": "mm", "value": 6.0},
            {"name": "Head", "expression": "D * 1.5", "unit": "mm", "value": 9.0},
            {"name": "Washer", "expression": "0.5 in", "unit": "in", "value": 12.7}
        ],
        "configurations": {
            "options": ["Size", "L"], "closed": true, "open": ["L"],
            "parameters": ["D", "Head", "Washer"], "default": "M8",
            "rows": [
                {"name": "M6", "values": {"Size": "'M6'", "D": "6 mm", "Head": "D * 1.5",
                                          "Washer": "0.5 in"}},
                {"name": "M8", "values": {"Size": "'M8'", "D": "8 mm", "Head": "D * 1.5",
                                          "Washer": "0.75 in"}}
            ]
        },
        "features": []
    })
}

fn write_library(dir: &Path, version: &str) {
    let component = |id: &str, name: &str| json!({"id": id, "path": format!("parts/{id}.mitcad"), "name": name, "category": "parts"});
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "ada-parts",
        "name": "Ada's parts", "license": "MIT", "library_version": version,
        "categories": [{"id": "parts", "name": "Brackets"}],
        "components": [component("screw", "Screw"), component("block", "Block"),
                       component("ghost", "Ghost")]});
    std::fs::write(dir.join("mitcad-library.json"), manifest.to_string()).expect("manifest");
}

#[test]
fn a_library_is_sent_with_its_views_and_size_tables() {
    let fake = FakeService::start(seeded_libraries());
    let base = scratch("library-views");
    let (dir, stage) = (base.join("ada-parts"), base.join("stage"));
    std::fs::create_dir_all(dir.join("parts")).expect("folder");
    let design = |id: &str, text: &str| {
        std::fs::write(dir.join(format!("parts/{id}.mitcad")), text).expect("design");
    };
    let empty = mitcad_model::file::empty_design();
    design("screw", &screw().to_string());
    design("block", &empty);
    design("ghost", &format!("{empty}\n"));
    write_library(&dir, "1.0.0");
    let asked = |name: &str, views: Value| {
        json!({"cmd": name, "service": fake.address, "dir": dir.to_string_lossy(),
               "stage": stage.to_string_lossy(), "views": views})
    };
    let needed = || -> Vec<String> {
        let answer = ok(asked("library_views", json!([])));
        let needed = answer["needed"].as_array().expect("needed");
        needed
            .iter()
            .map(|view| view["component"].as_str().expect("an id").to_owned())
            .collect()
    };
    let page = |component: &str| {
        ok(json!({"cmd": "library_component", "service": fake.address,
                  "library": "ada-parts", "component": component}))
    };
    let approve = || {
        control(
            &fake,
            "library-review",
            &json!({"library": "ada-parts", "decision": "approve"}),
        );
    };
    let uploads = |data: &[u8]| {
        let put = format!("/blobs/{}", crate::workcopy::sha256_hex(data));
        let world = fake.world();
        let log = world.log.iter();
        log.filter(|l| l.starts_with("PUT ") && l.ends_with(&put))
            .count()
    };
    let view = |name: &str, data: &[u8]| {
        let path = base.join(name);
        std::fs::write(&path, data).expect("view");
        path.to_string_lossy().into_owned()
    };

    sign_in(&fake);
    assert_eq!(needed(), ["screw", "block", "ghost"]);
    let of_screw = view("screw.glb", b"glTF of the screw");
    let of_block = view("block.glb", b"glTF of the block");
    let sent = ok(asked(
        "library_submit",
        json!([{"component": "screw", "file": of_screw},
               {"component": "block", "file": of_block},
               {"component": "ghost", "error": "it has no visible bodies"}]),
    ));
    assert_eq!(sent["review"]["state"], "in_review", "{sent}");
    assert_eq!(
        sent["views"],
        json!({"sent": 2, "uploaded": 2, "without": [{"component": "ghost", "name": "Ghost",
               "reason": "it has no visible bodies"}]})
    );
    assert_eq!(sent["tables"], json!({"sent": 1, "without": []}));
    approve();
    let screw_page = page("screw");
    // The sizes as Insert from Library shows them: texts, numbers in their
    // units, a formula's value in its row.
    assert_eq!(
        screw_page["configuration"],
        json!({"options": ["Size", "L"], "columns": ["D", "Head", "Washer"], "default": "M8",
               "rows": [{"name": "M6", "values": {"Size": "M6", "D": "6 mm", "Head": "9 mm",
                                                  "Washer": "0.5 in"}},
                        {"name": "M8", "values": {"Size": "M8", "D": "8 mm", "Head": "12 mm",
                                                  "Washer": "0.75 in"}}]}),
        "{screw_page}"
    );
    assert!(screw_page["viewer_url"].is_string(), "{screw_page}");
    let block_page = page("block");
    assert!(block_page["viewer_url"].is_string(), "{block_page}");
    assert!(block_page["configuration"].is_null(), "{block_page}");
    let ghost_page = page("ghost");
    assert!(ghost_page["viewer_url"].is_null(), "{ghost_page}");
    assert!(ghost_page["configuration"].is_null(), "{ghost_page}");

    // Unchanged: only the view that is not there is made, none uploaded.
    write_library(&dir, "1.0.1");
    assert_eq!(needed(), ["ghost"]);
    let again = ok(asked("library_submit", json!([])));
    assert_eq!(again["views"]["sent"], 2, "{again}");
    assert_eq!(again["views"]["uploaded"], 0, "{again}");
    assert_eq!(uploads(b"glTF of the screw"), 1);
    approve();
    assert!(page("screw")["viewer_url"].is_string());

    // A changed design's view is made again; one over the limit is not sent.
    design("block", &format!("{empty}\n\n"));
    write_library(&dir, "1.0.2");
    assert_eq!(needed(), ["block", "ghost"]);
    let large = view("large.glb", b"glTF");
    let file = std::fs::File::options().write(true).open(&large);
    file.and_then(|file| file.set_len(MAX_VIEW_BYTES + 1))
        .expect("a large file");
    let sent = ok(asked(
        "library_submit",
        json!([{"component": "block", "file": large}]),
    ));
    assert_eq!(
        sent["views"]["without"][0],
        json!({"component": "block", "name": "Block",
               "reason": "its 3D view is larger than MitCad Cloud takes"})
    );
    approve();
    assert!(page("block")["viewer_url"].is_null());
    assert!(page("screw")["viewer_url"].is_string());

    // A view for a component that the library lacks is a caller's mistake.
    let refused = cmd(asked(
        "library_submit",
        json!([{"component": "nut", "error": "none"}]),
    ));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
}
