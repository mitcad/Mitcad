// SPDX-License-Identifier: MIT
//! A library's index (mitcad#6102): `library_index` writes it, and a
//! library read with it answers as it does without one: `library_show`
//! (sizes, options, part numbers, the parts' mount frames),
//! `library_search` by a size's part number, `library_configure`,
//! `library_build_candidates`, the installed libraries and the Build parts.
//! The index is what is read (one with another size shows it), an entry of
//! a design changed since is not, `library check` says that it does not
//! match, `library add` keeps it up and a library with a design that cannot
//! be read gets none. Nothing goes over the network; the parts that fetch
//! are skipped without git.

use serde_json::{Value, json};

use super::remote::{slashes, system_git};
use super::*;
use crate::library::index::{LIBRARY_INDEX, LibraryIndex};
use crate::library::{LibraryCache, LibraryResolver, api};
use crate::remote::GitCli;
use mitcad_model::LinkResolver;

const NO_MATCH: &str = "the library's index does not match its designs";

pub(super) fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

pub(super) fn design(commands: &[Value]) -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in commands {
        doc.command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    doc.to_json()
}

/// A block of the parameters `d` and `L` in the rows M4x10 and M4x16, whose
/// part numbers end with `mark`; L is published.
pub(super) fn pin(mark: &str) -> String {
    design(&[
        json!({"cmd": "add_parameter", "name": "d", "expression": "4 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "10 mm"}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "d", "height": "d"}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}}),
        json!({"cmd": "set_configurations", "configurations": {
        "options": ["d", "L"], "default": "M4x16",
        "rows": [
            {"name": "M4x10", "values": {"d": "4 mm", "L": "10 mm"}, "part_number": format!("P-10-{mark}")},
            {"name": "M4x16", "values": {"d": "4 mm", "L": "16 mm"}, "part_number": format!("P-16-{mark}"),
             "designation": "Pin 4 x 16"}
        ]}}),
        json!({"cmd": "set_parameter", "name": "L", "published": true}),
    ])
}

/// Two blocks, the bodies Shell and Lid, and the mount frame foot.
pub(super) fn case() -> String {
    let mut commands = Vec::new();
    for (sketch, depth) in [("F1", 20), ("F3", 5)] {
        commands.push(json!({"cmd": "sketch.create"}));
        commands.push(
            json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
                             "width": 40, "height": 30}),
        );
        commands.push(json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": depth}, "operation": "new_body"}}));
    }
    commands.push(json!({"cmd": "rename_body", "uid": "F2.b0", "name": "Shell"}));
    commands.push(json!({"cmd": "rename_body", "uid": "F4.b0", "name": "Lid"}));
    commands.push(json!({"cmd": "add_feature", "def": {"type": "joint_origin",
        "geometry": {"origin": [20, 15, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
        "mount": {"name": "foot", "kind": "face"}}}));
    design(&commands)
}

/// A rod cut to length (a Build part) without a length option of its own,
/// threaded: the only one of the designs with a thread (mitcad#6716).
pub(super) fn rod() -> String {
    design(&[
        json!({"cmd": "add_parameter", "name": "D", "expression": "8 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "1980 mm"}),
        json!({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
            "diameter": "D", "height": "L", "operation": "new_body"}}),
        json!({"cmd": "add_feature", "def": {"type": "thread",
            "faces": [{"body": "F1.b0", "face": "F1:side0"}],
            "thread": {"standard": "trapezoidal", "designation": "Tr8x1.5"}, "modeled": false}}),
    ])
}

/// The library folder: the pin, the case of two parts and the rod.
fn write_library(dir: &Path) {
    fs::create_dir_all(dir.join("parts")).unwrap();
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-index",
    "name": "Test index", "license": "MIT",
    "categories": [{"id": "parts", "name": "Parts"}],
    "components": [
        {"id": "pin", "path": "parts/pin.mitcad", "name": "Pin", "category": "parts",
         "designation": "Pin {d} x {L}"},
        {"id": "case", "path": "parts/case.mitcad", "name": "Case", "category": "parts",
         "parts": [{"id": "shell", "name": "Shell", "bodies": ["Shell"]},
                   {"id": "lid", "name": "Lid", "bodies": ["Lid"], "mounts": ["foot"]}]},
        {"id": "rod", "path": "parts/rod.mitcad", "name": "Rod", "category": "parts",
         "build": {"role": "linear",
             "length": {"parameter": "L", "min": "20 mm", "max": "1980 mm"},
             "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"}],
             "linear": {"kind": "screw", "size": "Tr8x1.5", "lead": "1.5 mm", "pitch": "1.5 mm"}}}
    ]});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join(".gitattributes"), "* -text\n").unwrap();
    fs::write(dir.join("parts/pin.mitcad"), pin("a")).unwrap();
    fs::write(dir.join("parts/case.mitcad"), case()).unwrap();
    fs::write(dir.join("parts/rod.mitcad"), rod()).unwrap();
}

/// The library recorded as version `tag` and fetched.
pub(super) fn publish(cache: &LibraryCache, cli: &GitCli, dir: &Path, tag: &str) {
    if !dir.join(".git").exists() {
        git(dir, &["init", "-q"]).unwrap();
    }
    git(dir, &["add", "-A"]).unwrap();
    git(dir, &["commit", "-q", "-m", tag]).unwrap();
    git(dir, &["tag", tag]).unwrap();
    let fetched = library_command(
        cache,
        Some(cli),
        json!({"cmd": "library_fetch", "url": slashes(dir)}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
}

/// What the lists answer about the library's newest version, without what
/// names the version.
fn answers(cache: &LibraryCache) -> Value {
    let run = |command: Value| library_command(cache, None, command);
    let shown = run(json!({"cmd": "library_show", "id": "test-index"}));
    let found = |number: &str| -> Vec<Value> {
        run(json!({"cmd": "library_search", "part_number": number}))["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].clone())
            .collect()
    };
    let candidates = run(json!({"cmd": "library_build_candidates", "role": "linear"}));
    let candidates: Vec<Value> = candidates["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!([c["id"], c["configurations"], c["options"]]))
        .collect();
    let configured = |id: &str| {
        let mut answer = run(json!({"cmd": "library_configure", "id": "test-index",
                                    "component": id, "values": {"L": "30 mm"}}));
        answer.as_object_mut().unwrap().remove("rev");
        answer
    };
    let resolver = LibraryResolver::new(cache.clone());
    let installed: Vec<Value> = resolver.installed_libraries().unwrap()[0]
        .components
        .iter()
        .map(|c| json!([c.id, c.options, c.rows, c.default_row, c.published]))
        .collect();
    let build: Vec<Value> = resolver
        .build_parts("linear", None)
        .unwrap()
        .iter()
        .map(|p| json!([p.component, p.rows]))
        .collect();
    json!({"show": shown["components"], "candidates": candidates, "installed": installed,
           "a": found("p-16-a"), "b": found("P-16-b"), "build": build,
           "pin": configured("pin"), "rod": configured("rod")})
}

fn index_errors(cache: &LibraryCache, dir: &Path) -> Vec<String> {
    library_command(cache, None, json!({"cmd": "library_check", "dir": dir}))["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|e| e.starts_with("the library's index"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_library_answers_the_same_with_an_index() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-index");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    write_library(&dir);
    publish(&cache, &cli, &dir, "v1.0.0");
    let without = answers(&cache);
    // The scenario has what is read from the designs.
    let pin_shown = &without["show"][0];
    assert_eq!(
        pin_shown["configurations"]["rows"][1]["part_number"],
        "P-16-a"
    );
    assert_eq!(pin_shown["options"].as_array().unwrap().len(), 2);
    assert_eq!(without["show"][1]["parts"][1]["frames"], json!(["foot"]));
    assert_eq!(without["show"][2]["options"][0]["name"], "L", "{without}");
    assert_eq!(without["a"], json!(["pin"]));
    assert_eq!(without["b"], json!([]));
    assert_eq!(without["installed"][0][4], json!(["L"]));
    assert_eq!(without["build"], json!([["rod", []]]));
    // Whether a component has threads, and its choice Modeled Threads.
    for (component, threads, choice) in [(0, false, Value::Null), (2, true, json!(false))] {
        let shown = &without["show"][component];
        assert_eq!(shown["threads"], threads, "{shown}");
        assert_eq!(shown["modeled_threads"], choice, "{shown}");
    }
    assert_eq!(without["pin"]["modeled_threads"], Value::Null);
    assert_eq!(without["rod"]["modeled_threads"], false);

    // The index written: one line per design, by the id git gives it.
    let written = library_command(&cache, None, json!({"cmd": "library_index", "dir": dir}));
    assert_eq!(written["ok"], true, "{written}");
    assert_eq!(written["designs"], 3, "{written}");
    assert_eq!(index_errors(&cache, &dir), Vec::<String>::new());
    let file = dir.join(LIBRARY_INDEX);
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(written["bytes"], json!(text.len()));
    assert_eq!(text.lines().filter(|l| l.contains(".mitcad\"")).count(), 3);
    let index = LibraryIndex::parse(text.as_bytes()).unwrap();
    assert_eq!(index.text(), text);
    let id = git(&dir, &["rev-parse", "HEAD:parts/pin.mitcad"]).unwrap();
    assert_eq!(index.designs["parts/pin.mitcad"].design, id.trim());
    // A design with nothing to choose has no choices, one of several parts
    // its frames.
    let case = &index.designs["parts/case.mitcad"];
    assert_eq!(case.choices, None);
    assert_eq!(case.frames.as_ref().map(Vec::len), Some(1));
    assert!(!text.contains("extrude"), "{text}");
    publish(&cache, &cli, &dir, "v1.1.0");
    assert_eq!(answers(&cache), without);

    // The index is what is read: one that names a row otherwise shows it,
    // and the check says that it does not match.
    fs::write(&file, text.replace("P-16-a", "P-16-b")).unwrap();
    let errors = index_errors(&cache, &dir);
    assert!(
        errors.len() == 1 && errors[0].starts_with(NO_MATCH),
        "{errors:?}"
    );
    publish(&cache, &cli, &dir, "v1.2.0");
    let other = answers(&cache);
    assert_eq!((&other["a"], &other["b"]), (&json!([]), &json!(["pin"])));

    // A design changed after the index: the design is read, not its entry.
    fs::write(&file, &text).unwrap();
    fs::write(dir.join("parts/pin.mitcad"), pin("b")).unwrap();
    let errors = index_errors(&cache, &dir);
    assert!(
        errors.len() == 1 && errors[0].starts_with(NO_MATCH),
        "{errors:?}"
    );
    publish(&cache, &cli, &dir, "v1.3.0");
    let changed = answers(&cache);
    assert_eq!(
        (&changed["a"], &changed["b"]),
        (&json!([]), &json!(["pin"]))
    );
    assert_eq!(changed["show"][1], without["show"][1]);

    // An index this MitCad does not read: the designs are read.
    fs::write(&file, text.replacen("\"version\": 1", "\"version\": 99", 1)).unwrap();
    let errors = index_errors(&cache, &dir);
    assert!(
        errors.len() == 1 && errors[0].contains("cannot be read"),
        "{errors:?}"
    );
    publish(&cache, &cli, &dir, "v1.4.0");
    assert_eq!(answers(&cache), changed);
}

#[test]
fn library_add_keeps_the_index_and_a_design_not_read_gets_none() {
    let scratch = Scratch::new("library-index-add");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("pins");
    let run = |command: Value| library_command(&cache, None, command);
    run(
        json!({"cmd": "library_init", "dir": dir, "id": "test-pins", "name": "Pins",
               "license": "CC0-1.0"}),
    );
    let add = |mark: &str| {
        run(
            json!({"cmd": "library_add", "dir": dir, "text": pin(mark), "id": "pin",
                   "name": "Pin", "category": "pins"}),
        )
    };
    // No index: none made.
    let added = add("a");
    assert_eq!(
        added["written"],
        json!(["pins/pin.mitcad", "mitcad-library.json"])
    );
    assert!(!dir.join(LIBRARY_INDEX).exists());
    assert_eq!(index_errors(&cache, &dir), Vec::<String>::new());
    // With one, a design replaced takes its entry along.
    assert_eq!(run(json!({"cmd": "library_index", "dir": dir}))["ok"], true);
    let added = add("b");
    assert_eq!(
        added["written"],
        json!(["pins/pin.mitcad", "mitcad-library.json", LIBRARY_INDEX])
    );
    assert_eq!(index_errors(&cache, &dir), Vec::<String>::new());
    let text = fs::read_to_string(dir.join(LIBRARY_INDEX)).unwrap();
    assert!(
        text.contains("P-16-b") && !text.contains("P-16-a"),
        "{text}"
    );
    // A design that cannot be read: nothing is written.
    fs::write(dir.join("pins/pin.mitcad"), "no design").unwrap();
    let refused = run(json!({"cmd": "library_index", "dir": dir}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["errors"].as_array().unwrap().len(), 1, "{refused}");
    assert_eq!(fs::read_to_string(dir.join(LIBRARY_INDEX)).unwrap(), text);
    let command = json!({"cmd": "library_index", "dir": dir}).to_string();
    let told = api::describe(&command, &refused.to_string()).unwrap_err();
    assert!(
        told.to_string().contains("The index is not written."),
        "{told}"
    );
}
