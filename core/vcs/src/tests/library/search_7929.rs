// SPDX-License-Identifier: MIT
//! What a search finds in a library and what comes first (mitcad#7929), on
//! the names, standards and keywords that real parts have: sizes and their
//! rows from the index alone, standards however they are written, singular
//! and plural, a misspelled word, and a general part before an accessory
//! that only mentions it. Skipped without git.

use serde_json::{Value, json};

use crate::library::LibraryCache;
use crate::library::kept_designs::KeptDesigns;
use crate::tests::library_index_6102::{design, library_command, publish};
use crate::tests::remote::{slashes, system_git};
use crate::tests::*;

/// A design without a body whose table has these rows, each with the value
/// of its option Size.
fn sized(rows: &[(&str, &str)]) -> String {
    let rows: Vec<Value> = rows
        .iter()
        .map(|(name, size)| json!({"name": name, "values": {"Size": format!("'{size}'")}}))
        .collect();
    design(&[
        json!({"cmd": "add_parameter", "name": "Size", "expression": rows[0]["values"]["Size"]}),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size"], "default": rows[0]["name"], "rows": rows}}),
    ])
}

/// The library: accessories first, as in the parts library.
fn write_library(dir: &Path) {
    fs::create_dir_all(dir.join("parts")).unwrap();
    let screw = sized(&[("M5x16", "M5"), ("M5x20", "M5"), ("M6x20", "M6")]);
    let plain = design(&[json!({"cmd": "add_parameter", "name": "a", "expression": "5 mm"})]);
    let threads = sized(&[("M4", "M4"), ("M5", "M5"), ("M8", "M8")]);
    let parts = [
        (
            "castor",
            "castors",
            "Castor 50, single bolt hole",
            json!({}),
            &plain,
        ),
        (
            "slotted-block",
            "slot-nuts",
            "Slotted block heavy B-type slot 8",
            json!({}),
            &threads,
        ),
        (
            "spacer",
            "tubes",
            "Spacer for screw M5, L=3 mm",
            json!({}),
            &plain,
        ),
        (
            "connector-screw",
            "slot-screws",
            "Special screw for automatic connector DIN 912 M4x30, I-type slot 5",
            json!({}),
            &plain,
        ),
        (
            "flange-nut",
            "slot-nuts",
            "Flange nut DIN 6923",
            json!({"standard": "DIN 6923"}),
            &plain,
        ),
        (
            "iso4017",
            "screws",
            "Hexagon head screw, thread to the head",
            json!({"standard": "ISO 4017 / DIN 933", "keywords": ["hex head", "hex bolt", "set screw"]}),
            &screw,
        ),
        (
            "iso4762",
            "screws",
            "Hexagon socket head cap screw",
            json!({"standard": "ISO 4762 / DIN 912", "keywords": ["socket head", "cap screw", "allen"]}),
            &screw,
        ),
        (
            "iso14579",
            "screws",
            "Hexalobular socket head cap screw",
            json!({"standard": "ISO 14579", "keywords": ["torx", "TX"]}),
            &sized(&[("M5x12", "M5"), ("M6x12", "M6")]),
        ),
        (
            "iso4032",
            "nuts",
            "Hexagon nut",
            json!({"standard": "ISO 4032 / DIN 934", "keywords": ["hex nut", "nut"]}),
            &sized(&[("M5", "M5"), ("M6", "M6")]),
        ),
        (
            "pin",
            "pins",
            "Parallel pin",
            json!({"rows": {"6x20": {"standards": ["ISO 2338", "JIS B 1354"]}}}),
            &sized(&[("6x20", "6")]),
        ),
        (
            "hinge-butt",
            "hardware",
            "Butt hinge",
            json!({"keywords": ["box", "lid"]}),
            &plain,
        ),
        (
            "hinge-cup",
            "hardware",
            "Concealed cup hinge 35 mm",
            json!({"keywords": ["cabinet", "door"]}),
            &plain,
        ),
    ];
    let mut components = Vec::new();
    for (id, category, name, fields, design) in parts {
        let path = format!("parts/{id}.mitcad");
        fs::write(dir.join(&path), design).unwrap();
        let mut component = json!({"id": id, "path": path, "name": name, "category": category});
        for (key, value) in fields.as_object().unwrap() {
            component[key.as_str()] = value.clone();
        }
        components.push(component);
    }
    let categories = [
        ("castors", "Hardware/Castors and wheels"),
        ("slot-nuts", "Slot profile/Slot nuts"),
        ("slot-screws", "Slot profile/Slot screws"),
        ("tubes", "Slot profile/Tubes"),
        ("screws", "General fasteners/Screws"),
        ("nuts", "General fasteners/Nuts"),
        ("pins", "General fasteners/Pins"),
        ("hardware", "Hardware/Cabinet hardware"),
    ]
    .map(|(id, name)| json!({"id": id, "name": name}));
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-search",
        "name": "Test search", "license": "CC0-1.0", "categories": categories,
        "components": components});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "CC0-1.0\n").unwrap();
    fs::write(dir.join(".gitattributes"), "* -text\n").unwrap();
}

#[test]
fn a_search_finds_sizes_and_standards_and_puts_the_best_match_first() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-search");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    let run = |command: Value| library_command(&cache, None, command);
    write_library(&dir);
    run(json!({"cmd": "library_index", "dir": slashes(&dir)}));
    publish(&cache, &cli, &dir, "v1.0.0");
    let search = |text: &str| run(json!({"cmd": "library_search", "text": text}));
    let ids = |answer: &Value| -> Vec<String> {
        let found = answer["components"].as_array().unwrap().iter();
        found
            .map(|c| c["id"].as_str().unwrap().to_owned())
            .collect()
    };

    let before = KeptDesigns::shared().reads();
    let screws: &[&str] = &["iso4762", "iso4017"];
    let hinges: &[&str] = &["hinge-butt", "hinge-cup"];
    let cases: &[(&str, &[&str])] = &[
        ("M5x20", screws),
        ("M5 x 20", screws),
        ("M5 × 20", screws),
        ("screw M5x20", screws),
        // Two words, one of them a size.
        ("torx M5", &["iso14579"]),
        ("socket head M5", &["iso4762", "iso14579"]),
        // As it is typed; never the start of another thread.
        ("M5x2", screws),
        ("M50", &[]),
        // The standard, before what only names it.
        ("DIN912", &["iso4762", "connector-screw"]),
        ("DIN 912", &["iso4762", "connector-screw"]),
        ("din-912", &["iso4762", "connector-screw"]),
        ("ISO4762", &["iso4762"]),
        ("4762", &["iso4762"]),
        // Named by a row alone.
        ("ISO 2338", &["pin"]),
        ("jis b1354", &["pin"]),
        ("hinge", hinges),
        ("hinges", hinges),
        // What it is before an accessory that mentions it.
        ("bolt", &["iso4017", "castor"]),
        ("nut", &["iso4032", "flange-nut", "slotted-block"]),
        // An unknown word like no other.
        ("mutteri", &[]),
        ("??", &[]),
    ];
    for (text, wanted) in cases {
        let answer = search(text);
        assert_eq!(ids(&answer), *wanted, "{text}");
        assert_eq!(answer["corrected"], Value::Null, "{text}");
    }
    assert_eq!(
        KeptDesigns::shared().reads(),
        before,
        "a search opens no design"
    );

    // The rows that a size names, for the size a placement starts with.
    let rows = |text: &str| search(text)["components"][0]["found_rows"].clone();
    assert_eq!(rows("M5 × 20"), json!(["M5x20"]));
    assert_eq!(rows("4762 M5"), json!(["M5x16", "M5x20"]));
    assert_eq!(rows("4762"), Value::Null);

    // A letter wrong: the nearest known word, and said.
    let corrected = search("Scew M5x20");
    assert_eq!(corrected["corrected"]["text"], "screw M5x20");
    assert_eq!(corrected["corrected"]["cloud_text"], "screw m5x20");
    assert_eq!(ids(&corrected), screws);
    let as_written = run(json!({"cmd": "library_search", "text": "scew", "correct": false}));
    assert_eq!(ids(&as_written), [""; 0]);
    let screw = ids(&search("scew"));
    assert_eq!(screw.first().map(String::as_str), Some("iso4762"));
    assert_eq!(screw.last().map(String::as_str), Some("spacer"));

    // As MitCad Cloud is asked, whose search takes words by their start.
    assert_eq!(search("DIN912 hinges")["cloud_text"], "din 912 hinge");

    // Without words the library's own order.
    let all = run(json!({"cmd": "library_search"}));
    assert_eq!(ids(&all)[..3], ["castor", "slotted-block", "spacer"]);
    assert_eq!(all["components"][0].get("match"), None);
}

/// The application's own list by the same rules: the Build tab's rows and
/// what MitCad Cloud's search gave, which knows more of its components.
#[test]
fn a_list_is_searched_by_the_same_rules() {
    let scratch = Scratch::new("library-match");
    let cache = LibraryCache::new(scratch.join("cache"));
    let items = json!([
        {"name": "Cover cap for screws", "id": "cap"},
        {"name": "Flat bar", "id": "bar", "groups": ["Steel"], "found": true},
        {"name": "Hexagon head screw", "id": "iso4017", "standards": ["DIN 933"],
         "sizes": [["M8x20", "M8"], "M8x25"]},
        {"name": "Tube", "id": "tube", "sizes": ["3x3x3/16"]},
    ]);
    let matched = |text: &str| {
        library_command(
            &cache,
            None,
            json!({"cmd": "library_match", "text": text, "items": items}),
        )
    };
    assert_eq!(
        matched("screw")["found"],
        json!([{"at": 2, "match": 1}, {"at": 0, "match": 4}, {"at": 1, "match": 5}])
    );
    assert_eq!(
        matched("M8 x 25")["found"],
        json!([{"at": 2, "match": 0, "found_rows": ["M8x25"]}, {"at": 1, "match": 2}])
    );
    assert_eq!(matched("3 x 3 x 3/16")["found"][0]["at"], 3);
}
