// SPDX-License-Identifier: MIT
//! Piping components of a library (mitcad#7161): `library_add` writes the
//! pipe ends of a design into `mounts` and keeps the `piping` block,
//! `library check` refuses a wrong end and a block that does not match the
//! design's frames in one of its sizes, the index keeps the ends of every
//! size, and the resolver lists the components with them, from the index
//! without the design; a version for a newer MitCad is not listed
//! (mitcad#7445). An option that the rows leave open may change how an end
//! is joined, also in a library whose index knows the rows alone
//! (mitcad#7573). Nothing goes over the network.

use std::sync::Arc;

use serde_json::{Value, json};

use super::remote::slashes;
use super::*;
use crate::library::index::LIBRARY_INDEX;
use crate::library::manifest::Manifest;
use crate::library::piping::{keep_offers, offered_parts};
use crate::library::{LibraryCache, LibraryResolver, api};
use mitcad_model::LinkResolver;
use mitcad_model::piping_parts::PipeShape;

fn library_command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

/// A press elbow in the sizes 22 and 28 of two materials: the ends' pipe
/// diameter, depth and size follow the row.
fn elbow() -> String {
    let mut doc = Document::new(MockKernel::default());
    let socket = |name: &str, normal: [f64; 3]| {
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 0], "normal": normal, "x_axis": [0, 1, 0]},
            "mount": {"name": name, "kind": "hole",
                "port": {"joint": "press", "side": "inside", "size": "Size",
                         "diameter": "D", "depth": "Depth"}}}})
    };
    for command in [
        json!({"cmd": "add_parameter", "name": "Size", "unit": "Text", "expression": "'22'"}),
        json!({"cmd": "add_parameter", "name": "Grade", "unit": "Text", "expression": "'1.4404'"}),
        json!({"cmd": "add_parameter", "name": "D", "expression": "22 mm"}),
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "21 mm"}),
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
            "length": 40, "width": 40, "height": 30, "operation": "new_body"}}),
        socket("end_a", [0.0, 0.0, -1.0]),
        socket("end_b", [1.0, 0.0, 0.0]),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size", "Grade"], "closed": true, "parameters": ["D", "Depth"],
            "rows": [
                {"name": "22 A4", "values": {"Size": "'22'", "Grade": "'1.4404'",
                 "D": "22 mm", "Depth": "21 mm"}},
                {"name": "28 A4", "values": {"Size": "'28'", "Grade": "'1.4404'",
                 "D": "28 mm", "Depth": "23 mm"}},
                {"name": "22 C", "values": {"Size": "'22'", "Grade": "'E195'",
                 "D": "22 mm", "Depth": "21 mm"}}]}}),
    ] {
        doc.command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    doc.to_json()
}

fn piping() -> Value {
    json!({"shape": "elbow_90",
        "material": {"option": "Grade",
                     "values": {"1.4404": "Stainless steel", "E195": "Steel"}},
        "ends": [{"name": "end_a", "joint": "press", "side": "inside"},
                 {"name": "end_b", "joint": "press", "side": "inside"}]})
}

fn errors(cache: &LibraryCache, dir: &str) -> Vec<String> {
    let answer = library_command(cache, json!({"cmd": "library_check", "dir": dir}));
    serde_json::from_value(answer["errors"].clone()).unwrap()
}

fn has(errors: &[String], text: &str) {
    assert!(
        errors.iter().any(|e| e.contains(text)),
        "{text}\n{errors:#?}"
    );
}

#[test]
fn a_piping_components_ends_are_checked_and_listed_from_the_index() {
    let scratch = Scratch::new("library-piping-7161");
    let cache = LibraryCache::new(scratch.join("cache"));
    let path = scratch.join("pipes");
    let dir = slashes(&path);
    library_command(
        &cache,
        json!({"cmd": "library_init", "dir": dir, "id": "test-pipes", "name": "Test pipes",
               "license": "CC0-1.0", "authors": ["Pipe makers"]}),
    );
    let added = library_command(
        &cache,
        json!({"cmd": "library_add", "dir": dir, "text": elbow(), "id": "elbow",
               "name": "Press elbow", "category": "press", "piping": piping()}),
    );
    assert_eq!(added["errors"], json!([]), "{added}");
    let file = path.join("mitcad-library.json");
    let manifest: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let elbow_entry = &manifest["components"][0];
    assert_eq!(elbow_entry["piping"], piping());
    // The ends with the values of the design as it is saved.
    assert_eq!(
        elbow_entry["mounts"][0],
        json!({"name": "end_a", "kind": "hole", "joint": "rigid",
               "port": {"joint": "press", "side": "inside", "size": "22", "diameter": 22.0,
                        "depth": 21.0}})
    );
    assert_eq!(errors(&cache, &dir), Vec::<String>::new());

    // A block that does not match the design's frames, a shape with another
    // number of ends and a value of the option left out.
    let write = |change: &dyn Fn(&mut Value)| {
        let mut changed = manifest.clone();
        change(&mut changed["components"][0]);
        fs::write(&file, changed.to_string()).unwrap();
        errors(&cache, &dir)
    };
    let wrong = write(&|c| c["piping"]["ends"][1]["joint"] = json!("solder"));
    has(
        &wrong,
        "the end end_b is solder inside in the manifest and press inside in the design",
    );
    let wrong = write(&|c| c["piping"]["ends"][1]["name"] = json!("end_c"));
    has(&wrong, "the end end_c is no pipe end of the design");
    has(
        &wrong,
        "the pipe end end_b of the design is not in the block's ends",
    );
    has(
        &write(&|c| c["piping"]["shape"] = json!("tee")),
        "a component of the shape tee has 3 ends, not 2",
    );
    has(
        &write(&|c| {
            c["piping"]["material"]["values"]
                .as_object_mut()
                .unwrap()
                .remove("E195");
        }),
        "the value E195 of the option Grade is not listed",
    );
    has(
        &write(&|c| c["piping"]["shape"] = json!("spiral")),
        "piping cannot be read: there is no shape spiral",
    );
    // A wrong port: a socket without its depth, one that says other than the
    // design.
    has(
        &write(&|c| {
            c["mounts"][0]["port"]
                .as_object_mut()
                .unwrap()
                .remove("depth");
        }),
        "a socket gives its insertion depth",
    );
    has(
        &write(&|c| c["mounts"][0]["port"]["diameter"] = json!("28 mm")),
        "press end inside 22, outside diameter 22 mm, depth 21 mm in the design",
    );
    fs::write(&file, manifest.to_string()).unwrap();

    // The index keeps the ends of every size; one without them is not that
    // of another design, and the design is read instead.
    let written = library_command(&cache, json!({"cmd": "library_index", "dir": dir}));
    assert_eq!(written["ok"], true, "{written}");
    let index: Value =
        serde_json::from_str(&fs::read_to_string(path.join(LIBRARY_INDEX)).unwrap()).unwrap();
    let sizes = &index["designs"]["press/elbow.mitcad"]["pipe_ends"];
    assert_eq!(sizes.as_array().unwrap().len(), 3, "{sizes}");
    assert_eq!(sizes[1]["config"], "28 A4");
    assert_eq!(sizes[1]["ends"][0]["port"]["diameter"], 28.0);
    assert_eq!(errors(&cache, &dir), Vec::<String>::new());
}

#[test]
fn the_resolver_lists_the_components_from_the_index_without_the_design() {
    let Some(cli) = super::remote::system_git() else {
        eprintln!("skipped: no git");
        return;
    };
    let scratch = Scratch::new("library-piping-listed-7161");
    let cache = LibraryCache::new(scratch.join("cache"));
    let path = scratch.join("pipes");
    let dir = slashes(&path);
    for command in [
        json!({"cmd": "library_init", "dir": dir, "id": "test-pipes", "name": "Test pipes",
               "license": "CC0-1.0", "authors": ["Pipe makers"]}),
        json!({"cmd": "library_add", "dir": dir, "text": elbow(), "id": "elbow",
               "name": "Press elbow", "category": "press", "piping": piping()}),
        json!({"cmd": "library_index", "dir": dir}),
    ] {
        library_command(&cache, command);
    }
    // Another size in the index than in the design shows which is read.
    let file = path.join(LIBRARY_INDEX);
    let text = fs::read_to_string(&file).unwrap();
    let changed = text.replacen("\"diameter\":28.0", "\"diameter\":35.0", 2);
    assert_ne!(text, changed);
    fs::write(&file, changed).unwrap();
    super::library_index_6102::publish(&cache, &cli, &path, "v1.0.0");

    let resolver = LibraryResolver::new(cache);
    let libraries = resolver.piping_parts().unwrap();
    assert_eq!(libraries.len(), 1);
    let parts = &libraries[0];
    assert_eq!(parts.len(), 1, "{parts:?}");
    let elbow = &parts[0];
    assert_eq!(
        (elbow.library.as_str(), elbow.component.as_str()),
        ("test-pipes", "elbow")
    );
    assert_eq!(elbow.sizes.len(), 3);
    // The order its options are asked in (mitcad#7429).
    assert_eq!(elbow.order, ["Size", "Grade"]);
    assert_eq!(elbow.threads, Some(false));
    assert!(elbow.sizes.iter().all(|s| s.shape == PipeShape::Elbow90));
    let materials: Vec<&str> = elbow.sizes.iter().map(|s| s.material.as_str()).collect();
    assert_eq!(materials, ["Stainless steel", "Stainless steel", "Steel"]);
    let end = elbow.sizes[1].ends[0].end().unwrap();
    assert_eq!(end.diameter(), Some(35.0));
}

/// The components are those of the newest version that this MitCad can use;
/// a library without such a version is not listed, and does not show the
/// Piping group either (mitcad#7445).
#[test]
fn a_version_for_a_newer_mitcad_gives_no_piping_components() {
    let scratch = Scratch::new("library-piping-needs-7445");
    let cache = LibraryCache::new(scratch.join("cache"));
    let resolver = LibraryResolver::new(cache.clone());
    let keep = |version: &str, oldest: &str, component: &str| {
        let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-pipes",
            "name": "Test pipes", "license": "MIT", "min_mitcad": oldest,
            "components": [{"id": component, "path": "elbow.mitcad", "name": "Press elbow",
                            "piping": piping()}]});
        let files = [
            (
                "mitcad-library.json".to_owned(),
                manifest.to_string().into_bytes(),
            ),
            ("elbow.mitcad".to_owned(), elbow().into_bytes()),
        ];
        let url = "https://cloud.example.invalid/libraries/test-pipes";
        cache.keep_snapshot(url, version, 0, &files).unwrap().rev
    };
    let listed = || -> Vec<(String, String)> {
        let libraries = resolver.piping_parts().unwrap();
        libraries
            .iter()
            .flat_map(|parts| parts.iter())
            .map(|part| (part.component.clone(), part.rev.clone()))
            .collect()
    };
    let here = || {
        let answer = library_command(&cache, json!({"cmd": "library_piping"}));
        answer["libraries"].as_array().unwrap().len()
    };

    keep("2.0.0", "999.0.0", "newer-elbow");
    assert_eq!((listed(), here()), (Vec::new(), 0));
    let works = keep("1.0.0", "0.1.0", "elbow");
    assert_eq!(listed(), [("elbow".to_owned(), works)]);
    assert_eq!(here(), 1);
}

/// A pipe in the sizes 1/2 and 3/4 whose option Ends the rows leave open:
/// threaded at both ends, at one, or plain, to be welded. `faulty`: the row
/// 3/4 has no thread at end_a, whatever is chosen. `finishes`: how many
/// values another open option has.
fn threaded_pipe(faulty: bool, finishes: usize) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut run = |command: Value| -> Value {
        let answer = doc
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
        serde_json::from_str(&answer).unwrap()
    };
    for command in [
        json!({"cmd": "add_parameter", "name": "Size", "unit": "Text", "expression": "'1/2'"}),
        json!({"cmd": "add_parameter", "name": "Ends", "unit": "Text", "expression": "'both'",
               "values": ["'one'", "'both'", "'plain'"]}),
        json!({"cmd": "add_parameter", "name": "D", "expression": "21.3 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "500 mm"}),
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-5, -5],
            "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    ] {
        run(command);
    }
    let mut open = vec!["Ends", "L"];
    if finishes > 0 {
        let values: Vec<String> = (0..finishes).map(|k| format!("'F{k}'")).collect();
        run(
            json!({"cmd": "add_parameter", "name": "Finish", "unit": "Text",
                   "expression": "'F0'", "values": values}),
        );
        open.push("Finish");
    }
    let plain_a = if faulty {
        "or(Ends == 'plain'; Size == '3/4')"
    } else {
        "Ends == 'plain'"
    };
    // Each end twice, threaded and plain, one of them suppressed.
    for (name, normal, offset, plain) in [
        ("end_a", [0, 0, -1], json!(0), plain_a),
        ("end_b", [0, 0, 1], json!("L"), "Ends <> 'both'"),
    ] {
        for threaded in [true, false] {
            let mount = if threaded {
                json!({"name": name, "kind": "shaft",
                       "port": {"joint": "thread", "side": "outside", "size": "Size"},
                       "thread": {"side": "outside", "designation": "R 1/2",
                                  "standard": "iso_taper", "length": 13}})
            } else {
                json!({"name": name, "kind": "face",
                       "port": {"joint": "butt_weld", "size": "Size", "diameter": "D",
                                "wall": 2.6, "gap": 2}})
            };
            let made = run(json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": [0, 0, 0], "normal": normal, "x_axis": [1, 0, 0]},
                "offset": offset, "mount": mount}}));
            let when = if threaded {
                plain.to_owned()
            } else {
                format!("not({plain})")
            };
            run(json!({"cmd": "suppress_feature", "uid": made["uid"], "expression": when}));
        }
    }
    let row = |size: &str, diameter: &str| {
        let values = json!({"Size": format!("'{size}'"), "D": diameter});
        json!({"name": size, "values": values})
    };
    let options: Vec<&str> = ["Size"].into_iter().chain(open.iter().copied()).collect();
    run(json!({"cmd": "set_configurations", "configurations": {
        "options": options, "closed": true, "open": open,
        "parameters": ["D"], "rows": [row("1/2", "21.3 mm"), row("3/4", "26.9 mm")]}}));
    doc.to_json()
}

/// A library with the pipe, its block stating the joints of the saved
/// choice, threads at both ends; and what is wrong with it.
fn pipe_library(cache: &LibraryCache, dir: &str, design: String) -> Vec<String> {
    let threaded = |name: &str| json!({"name": name, "joint": "thread", "side": "outside"});
    library_command(
        cache,
        json!({"cmd": "library_init", "dir": dir, "id": "test-pipes", "name": "Test pipes",
               "license": "CC0-1.0", "authors": ["Pipe makers"]}),
    );
    library_command(
        cache,
        json!({"cmd": "library_add", "dir": dir, "text": design, "id": "pipe",
               "name": "Threaded pipe", "category": "threaded",
               "piping": {"shape": "pipe", "material": "Steel",
                          "length": {"parameter": "L", "min": "30 mm", "max": "6 m"},
                          "ends": [threaded("end_a"), threaded("end_b")]}}),
    );
    errors(cache, dir)
}

#[test]
fn an_open_option_may_change_an_ends_joint_but_not_contradict_the_block() {
    let scratch = Scratch::new("library-piping-open-joint-7573");
    let cache = LibraryCache::new(scratch.join("cache"));
    let path = scratch.join("pipes");
    let dir = slashes(&path);
    assert_eq!(
        pipe_library(&cache, &dir, threaded_pipe(false, 0)),
        Vec::<String>::new()
    );

    let file = path.join("mitcad-library.json");
    let manifest: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let with_ends = |a: Value, b: Value| {
        let mut changed = manifest.clone();
        let ends = &mut changed["components"][0]["piping"]["ends"];
        for (at, (name, mut end)) in [("end_a", a), ("end_b", b)].into_iter().enumerate() {
            end["name"] = json!(name);
            ends[at] = end;
        }
        fs::write(&file, changed.to_string()).unwrap();
        errors(&cache, &dir)
    };
    let thread = json!({"joint": "thread", "side": "outside"});
    let weld = json!({"joint": "butt_weld"});
    // The joints of another choice are as good.
    assert_eq!(with_ends(weld.clone(), weld.clone()), Vec::<String>::new());
    // A joint of no choice, and two that no choice has together.
    let wrong = with_ends(json!({"joint": "press", "side": "outside"}), thread.clone());
    assert_eq!(wrong.len(), 1, "{wrong:#?}");
    has(
        &wrong,
        "the end end_a is press outside in the manifest and ",
    );
    has(&wrong, "thread outside");
    let wrong = with_ends(weld, thread);
    assert_eq!(wrong.len(), 1, "{wrong:#?}");
    has(
        &wrong,
        "no choice of the design has all the ends as the manifest lists them: end_a butt_weld, \
         end_b thread outside",
    );

    // A row that has other joints than the rest in the choice stated.
    let other = slashes(&scratch.join("faulty"));
    let wrong = pipe_library(&cache, &other, threaded_pipe(true, 0));
    has(
        &wrong,
        "the end end_a is thread outside in the manifest and butt_weld in the design",
    );
}

#[test]
fn an_index_that_knows_the_rows_alone_is_read_and_its_component_placed_in_every_choice() {
    let Some(cli) = super::remote::system_git() else {
        eprintln!("skipped: no git");
        return;
    };
    let scratch = Scratch::new("library-piping-old-index-7573");
    let cache = LibraryCache::new(scratch.join("cache"));
    let path = scratch.join("pipes");
    let dir = slashes(&path);
    pipe_library(&cache, &dir, threaded_pipe(false, 0));
    library_command(&cache, json!({"cmd": "library_index", "dir": dir}));
    // As an index was written before it had the values of the open options:
    // each row once, with the option as it is saved.
    let file = path.join(LIBRARY_INDEX);
    let mut index: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let sizes = index["designs"]["threaded/pipe.mitcad"]["pipe_ends"]
        .as_array_mut()
        .unwrap();
    assert_eq!(sizes.len(), 6, "{sizes:?}");
    sizes.retain(|size| size["options"]["Ends"] == "both");
    for size in sizes.iter_mut() {
        size.as_object_mut().unwrap().remove("values").unwrap();
    }
    assert_eq!(sizes.len(), 2);
    fs::write(&file, index.to_string()).unwrap();
    has(
        &errors(&cache, &dir),
        "the library's index does not match its designs",
    );
    super::library_index_6102::publish(&cache, &cli, &path, "v1.0.0");

    let ask = |doc: &Document<MockKernel>, query: Value| -> Value {
        serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
    };
    let joints = |doc: &Document<MockKernel>, placed: &Value| -> Vec<Value> {
        ask(doc, json!({"query": "build_piping_ends"}))["ends"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|end| end["occurrence"] == placed["occurrence"])
            .map(|end| end["joint"].clone())
            .collect()
    };
    // Installed: every choice is there, and what is placed has its joints.
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache))));
    let run = |doc: &mut Document<MockKernel>, command: Value| -> Value {
        let answer = doc
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
        serde_json::from_str(&answer).unwrap()
    };
    let choice = |joint: &str, ends: &str| {
        json!({"material": "Steel", "joint": joint, "shape": "pipe", "size": "3/4",
               "options": {"Ends": ends}})
    };
    for (joint, ends, expected) in [
        ("threaded", "both", ["thread", "thread"]),
        ("threaded", "one", ["thread", "butt_weld"]),
        ("welded", "plain", ["butt_weld", "butt_weld"]),
    ] {
        let placed = run(
            &mut doc,
            json!({"cmd": "build_piping", "length": 500, "choice": choice(joint, ends)}),
        );
        assert_eq!(joints(&doc, &placed), expected, "{ends}: {placed}");
        // Changed in its length alone it keeps its ends.
        let occurrence = &placed["occurrence"];
        let now = ask(
            &doc,
            json!({"query": "build_piping_part", "occurrence": occurrence}),
        );
        run(
            &mut doc,
            json!({"cmd": "build_piping_edit", "occurrence": occurrence, "length": 300,
                   "choice": now["choice"]}),
        );
        assert_eq!(joints(&doc, &placed), expected, "{ends}: {now}");
    }

    // Offered by MitCad Cloud: no design is there to ask, so the rows with
    // the option as it is saved, which is not asked.
    let manifest = fs::read_to_string(path.join("mitcad-library.json")).unwrap();
    let manifest: Manifest = serde_json::from_str(&manifest).unwrap();
    let parts = offered_parts(&manifest, index.to_string().as_bytes(), "", "1.0.0", "pro");
    let elsewhere = LibraryCache::new(scratch.join("elsewhere"));
    keep_offers(&elsewhere, &[parts]).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(elsewhere))));
    let shown = ask(
        &doc,
        json!({"query": "build_piping_choices", "choice": choice("welded", "plain")}),
    );
    assert_eq!(shown["choice"]["joint"], "threaded", "{shown}");
    assert_eq!(shown["picked"]["offered"], "1.0.0", "{shown}");
    assert_eq!(shown["picked"]["config"], "3/4", "{shown}");
    assert_eq!(shown["picked"]["options"]["Ends"], "both", "{shown}");
    assert_eq!(shown["options"], json!([]), "{shown}");
}

#[test]
fn a_component_with_more_choices_than_are_looked_through_stays_in_piping_with_its_rows() {
    let Some(cli) = super::remote::system_git() else {
        eprintln!("skipped: no git");
        return;
    };
    let scratch = Scratch::new("library-piping-many-choices-7573");
    let cache = LibraryCache::new(scratch.join("cache"));
    let path = scratch.join("pipes");
    // Two rows, three kinds of ends and 900 finishes are 5400 sizes. A
    // library without an index, as one published before there were choices.
    let wrong = pipe_library(&cache, &slashes(&path), threaded_pipe(false, 900));
    has(&wrong, "it has more than 5000 sizes");
    super::library_index_6102::publish(&cache, &cli, &path, "v1.0.0");
    let libraries = LibraryResolver::new(cache).piping_parts().unwrap();
    let rows: Vec<Option<&str>> = libraries[0][0]
        .sizes
        .iter()
        .map(|size| size.config.as_deref())
        .collect();
    assert_eq!(rows, [Some("1/2"), Some("3/4")]);
}
