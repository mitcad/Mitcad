// SPDX-License-Identifier: MIT
//! My Part Numbers against a fetched library (mitcad#6168): a CSV with two
//! sizes of a supplier no library knows is imported
//! (`import_my_part_numbers`), the library commands then give that
//! supplier and its articles (the Supplier filters and Supplier Articles),
//! and the parts list of a design with one of the sizes shows the number;
//! the library, the design and the import of the same file again change
//! nothing. Nothing goes over the network; skipped without git.

use std::sync::Arc;

use serde_json::{Value, json};

use super::remote::{slashes, system_git};
use super::*;
use crate::library::kept_designs::KeptDesigns;
use crate::library::{LibraryCache, LibraryResolver, api};
use crate::remote::GitCli;
use mitcad_model_api::DocumentApi;

fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

/// A bolt of three sizes, named by standards no other test has: the user's
/// library folder is the process's, and other tests run beside this one.
fn write_library(dir: &Path) {
    let mut doc = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "add_parameter", "name": "d", "expression": "6 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "10 mm"}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "d", "height": "d"}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}}),
        json!({"cmd": "set_configurations", "configurations": {
        "selectors": ["Size", "Length"], "parameters": ["d", "L"], "default": "M6x10",
        "rows": [
            {"name": "M6x10", "select": {"Size": "M6", "Length": "10"}, "values": {"d": "6 mm", "L": "10 mm"}},
            {"name": "M6x20", "select": {"Size": "M6", "Length": "20"}, "values": {"d": "6 mm", "L": "20 mm"}},
            {"name": "M6x30", "select": {"Size": "M6", "Length": "30"}, "values": {"d": "6 mm", "L": "30 mm"}}
        ]}}),
    ] {
        doc.command(&command.to_string()).unwrap();
    }
    let article = json!({"supplier": "acme", "part_number": "A 6 10", "checked": "2026-10-30"});
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-own-numbers",
    "name": "Test bolts", "license": "MIT",
    "suppliers": [{"id": "acme", "name": "Acme"}],
    "categories": [{"id": "bolts", "name": "Bolts"}],
    "components": [
        {"id": "bolt", "path": "bolt.mitcad", "name": "Bolt", "category": "bolts",
         "standard": "QN 6168 / QD 6168", "designation": "{standard} {Size}x{Length}, 8.8 zinc plated",
         "rows": {"M6x10": {"standards": ["QN 6168", "QD 6168"], "supplier_parts": [article]},
                  "M6x20": {"standards": ["QN 6168", "QD 6168"]},
                  "M6x30": {"standards": ["QN 6168", "QD 6168"]}}},
        {"id": "plate", "path": "plate.mitcad", "name": "Plate QN 6168", "category": "bolts"}
    ]});
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join("bolt.mitcad"), doc.to_json()).unwrap();
    let plate = Document::new(MockKernel::default());
    fs::write(dir.join("plate.mitcad"), plate.to_json()).unwrap();
    git(dir, &["init", "-q"]).unwrap();
    git(dir, &["add", "-A"]).unwrap();
    git(dir, &["commit", "-q", "-m", "Bolts"]).unwrap();
    git(dir, &["tag", "v1.0.0"]).unwrap();
}

/// The process's user library folder while the test runs.
struct UserLibrary;

impl UserLibrary {
    fn at(folder: &Path) -> Self {
        mitcad_model::print_library::set_user_library(Some(folder.to_path_buf()));
        Self
    }
}

impl Drop for UserLibrary {
    fn drop(&mut self) {
        mitcad_model::print_library::set_user_library(None);
    }
}

/// Two sizes of a supplier no library knows, one by its other standard,
/// and a designation no library has.
const LIST: &str = "Component;Supplier;Part Number;Pieces in Pack;Product Page\n\
    QN 6168 M6x10, 8.8 zinc plated;Screw Shop;0061 10;100;https://shop.example/0061-10\n\
    QD 6168 M6x20, 8.8 zinc plated;Screw Shop;0061 20;;\n\
    QN 6168 M6x21, 8.8 zinc plated;Screw Shop;0061 21;;\n";

fn counts(answer: &Value) -> [u64; 4] {
    [
        answer["new"].as_u64().unwrap(),
        answer["changed"].as_u64().unwrap(),
        answer["same"].as_u64().unwrap(),
        answer["unmatched"].as_array().unwrap().len() as u64,
    ]
}

#[test]
fn a_list_of_a_supplier_no_library_knows_is_filtered_by_and_listed() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("part-numbers-6168");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("bolts");
    write_library(&dir);
    let url = slashes(&dir);
    let fetched = library_command(
        &cache,
        Some(&cli),
        json!({"cmd": "library_fetch", "url": url}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
    let folder = scratch.join("print-library");
    let _user = UserLibrary::at(&folder);
    let run = |command: Value| library_command(&cache, None, command);

    // Checked first: nothing is saved.
    let check = run(json!({"cmd": "import_my_part_numbers", "text": LIST, "check": true}));
    assert_eq!(counts(&check), [2, 0, 0, 1], "{check}");
    assert_eq!(check["saved"], false);
    assert_eq!(check["unmatched"][0]["line"], 4);
    assert_eq!(
        check["unmatched"][0]["reason"],
        "No library on this computer has a size with this designation"
    );
    assert!(!folder.exists());
    assert_eq!(run(json!({"cmd": "my_part_numbers"}))["count"], 0);

    // Imported, and the same file again changes nothing.
    let imported = run(json!({"cmd": "import_my_part_numbers", "text": LIST}));
    assert_eq!(counts(&imported), [2, 0, 0, 1], "{imported}");
    assert_eq!(imported["saved"], true);
    let file = folder.join(mitcad_model::part_numbers::FILE);
    let saved = fs::read(&file).unwrap();
    let again = run(json!({"cmd": "import_my_part_numbers", "text": LIST}));
    assert_eq!(counts(&again), [0, 0, 2, 1], "{again}");
    assert_eq!(again["saved"], false);
    assert_eq!(fs::read(&file).unwrap(), saved);
    let list = run(json!({"cmd": "my_part_numbers", "csv": true}));
    assert_eq!(
        list["suppliers"],
        json!([{"id": "Screw Shop", "name": "Screw Shop", "count": 2}])
    );
    assert!(
        list["csv"].as_str().unwrap().contains(
            "\"QN 6168 M6x10, 8.8 zinc plated\",Screw Shop,0061 10,,100,https://shop.example/0061-10\r\n"
        ),
        "{list}"
    );

    // The part grid's filter: the supplier, and only the component it sells.
    let all = run(json!({"cmd": "library_search"}));
    assert_eq!(all["components"].as_array().unwrap().len(), 2, "{all}");
    let found = run(json!({"cmd": "library_search", "supplier": "screw shop"}))["components"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["id"], "bolt");
    assert_eq!(found[0]["suppliers"][0]["id"], "acme");
    assert_eq!(
        found[0]["suppliers"][1],
        json!({"id": "Screw Shop", "name": "Screw Shop", "own": true})
    );
    let by_number = run(json!({"cmd": "library_search", "part_number": "0061 20"}));
    assert_eq!(by_number["components"][0]["id"], "bolt");

    // The size choosers' filter: the rows with the supplier's articles, the
    // user's number before the library's.
    let shown = run(json!({"cmd": "library_show", "url": url}));
    let configured = run(
        json!({"cmd": "library_configure", "url": url, "component": "bolt", "config": "M6x10"}),
    );
    for rows in [
        &shown["components"][0]["configurations"]["rows"],
        &configured["rows"],
    ] {
        let sold: Vec<&str> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                row["supplier_parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|part| part["supplier"] == "Screw Shop")
            })
            .map(|row| row["name"].as_str().unwrap())
            .collect();
        assert_eq!(sold, ["M6x10", "M6x20"], "{rows}");
    }
    let parts = &configured["supplier_parts"];
    assert_eq!(parts[0]["part_number"], "0061 10", "{parts}");
    assert_eq!(parts[0]["own"], true);
    assert_eq!(parts[1]["part_number"], "A 6 10");
    // Its product page opens as a shop's link does, without a region too.
    let linked = run(json!({"cmd": "supplier_links", "region": "", "parts": parts}));
    assert_eq!(
        linked["parts"][0]["product_url"],
        "https://shop.example/0061-10"
    );
    assert_eq!(linked["parts"][1].get("product_url"), None);

    // One component asked for (mitcad#7269): the list as it is now, a
    // changed one at once, though the designs are not read again.
    let reads = || KeptDesigns::shared().reads();
    let before = reads();
    // The list's articles are matched by the sizes read before.
    let quick = run(json!({"cmd": "library_search", "read_designs": false}));
    assert_eq!(quick["designs_unread"], false, "{quick}");
    assert_eq!(quick["components"], all["components"]);
    let bolt = || {
        run(json!({"cmd": "library_show", "url": url, "component": "bolt"}))["components"][0]
            .clone()
    };
    assert_eq!(bolt(), shown["components"][0]);
    let changed = LIST.replace("0061 10;", "0061 11;");
    run(json!({"cmd": "import_my_part_numbers", "text": changed}));
    let number = |bolt: &Value| {
        bolt["configurations"]["rows"][0]["supplier_parts"][0]["part_number"].clone()
    };
    assert_eq!(number(&bolt()), "0061 11");
    run(json!({"cmd": "import_my_part_numbers", "text": LIST}));
    assert_eq!(bolt(), shown["components"][0]);
    assert_eq!(reads(), before);

    // The shops that can be checked: the user's suppliers in every region.
    for region in ["", "FI"] {
        let chosen = run(json!({"cmd": "supplier_shops", "region": region,
                                "shops": ["Screw Shop", "nobody"]}));
        assert_eq!(chosen["chosen"], json!(["Screw Shop"]), "{region}");
    }

    // A design with one of the sizes, named by the other standard: its
    // parts list has the number, its file has not.
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache.clone()))));
    doc.command(
        &json!({"cmd": "insert_component", "library": {"id": "test-own-numbers", "url": url,
                "rev": "v1.0.0", "component": "bolt", "config": "M6x20", "standard": "QN 6168"},
                "link": true})
        .to_string(),
    )
    .unwrap();
    let parts_list = |doc: &Document<MockKernel>| -> Value {
        let answer = doc.query(r#"{"query": "parts_list"}"#).unwrap();
        serde_json::from_str::<Value>(&answer).unwrap()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["designation"] == "QN 6168 M6x20, 8.8 zinc plated")
            .unwrap()
            .clone()
    };
    let row = parts_list(&doc);
    assert_eq!(
        row["supplier_parts_text"], "Screw Shop 0061 20 (my number)",
        "{row}"
    );
    assert_eq!(row["supplier_parts"][0]["own"], true);
    assert!(!doc.to_json().contains("0061 20"));
    // The document's own query and commands are the same list's.
    let query: Value =
        serde_json::from_str(&doc.query(r#"{"query": "my_part_numbers"}"#).unwrap()).unwrap();
    assert_eq!(query["count"], 2);
    let check = doc
        .command(&json!({"cmd": "import_my_part_numbers", "text": LIST, "check": true}).to_string())
        .unwrap();
    let check: Value = serde_json::from_str(&check).unwrap();
    assert_eq!(counts(&check), [0, 0, 2, 1], "{check}");

    // Removed: the supplier is gone from the filter and the parts list.
    let removed = run(json!({"cmd": "remove_my_part_numbers", "supplier": "Screw Shop"}));
    assert_eq!(removed["removed"], 2);
    let none = run(json!({"cmd": "library_search", "supplier": "Screw Shop"}));
    assert_eq!(none["components"], json!([]));
    assert_eq!(parts_list(&doc)["supplier_parts_text"], "");
    assert_eq!(number(&bolt()), "A 6 10");
    assert_eq!(reads(), before);
}
