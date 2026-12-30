// SPDX-License-Identifier: MIT
//! `model_reference` and the errors that give the choices (mitcad#714).

use super::*;

/// A backend that names a few permitted queries, commands and feature
/// types, and answers every call with `answer` (an error when it is one).
#[derive(Default)]
struct NamingBackend {
    calls: usize,
    answer: Option<Result<ToolResult, String>>,
}

impl Backend for NamingBackend {
    fn call(&mut self, _name: &str, _arguments: &Value) -> Result<ToolResult, String> {
        self.calls += 1;
        match self.answer.take() {
            Some(answer) => answer,
            None => Ok(ToolResult {
                value: json!({"document": "D1"}),
                is_error: false,
            }),
        }
    }

    fn vocabulary(&self) -> Vocabulary {
        names()
    }
}

fn names() -> Vocabulary {
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    Vocabulary {
        queries: owned(&["bodies", "faces", "timeline"]),
        commands: owned(&["add_feature", "edit_feature", "sketch.add_line", "undo"]),
        features: owned(&[
            "extrude",
            "construction_plane",
            "split_body",
            "rectangular_pattern",
        ]),
    }
}

fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn initialize() -> Value {
    request(
        1,
        "initialize",
        json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}
        }),
    )
}

fn initialized() -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
}

fn ready(backend: NamingBackend) -> Session<NamingBackend> {
    let mut session = Session::new(backend);
    assert!(
        session
            .handle(initialize())
            .unwrap()
            .get("result")
            .is_some()
    );
    assert!(session.handle(initialized()).is_none());
    session
}

fn call(name: &str, arguments: Value) -> Value {
    request(
        2,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

/// `model_reference`'s answer and whether it is an error.
fn lookup(session: &mut Session<NamingBackend>, arguments: Value) -> (Value, bool) {
    let response = session.handle(call("model_reference", arguments)).unwrap();
    let result = &response["result"];
    assert_eq!(
        result["content"][0]["text"].as_str().unwrap(),
        result["structuredContent"].to_string()
    );
    (
        result["structuredContent"].clone(),
        result["isError"].as_bool().unwrap(),
    )
}

fn text(answer: &Value) -> &str {
    answer["text"].as_str().unwrap()
}

#[test]
fn without_arguments_the_contents_and_the_permitted_names() {
    let mut session = ready(NamingBackend::default());
    let (answer, is_error) = lookup(&mut session, json!({}));
    assert!(!is_error);
    let contents = answer["contents"].as_str().unwrap();
    assert!(contents.lines().any(|line| line == "Feature definitions"));
    assert!(contents.lines().any(|line| line == "# Sheet metal"));
    assert!(contents.lines().any(|line| line == "Queries"));
    // The subsections are their topic's (mitcad#7889); `####` headings are
    // left out there too.
    assert!(!contents.lines().any(|line| line == "  sketch"));
    let (topic, is_error) = lookup(&mut session, json!({"topic": "Sketch geometry"}));
    assert!(!is_error);
    let sections = topic["contents"].as_str().unwrap();
    assert!(sections.lines().any(|line| line == "  sketch"));
    let (topic, _) = lookup(&mut session, json!({"topic": "Sweeps, lofts and surfaces"}));
    assert!(
        !topic["contents"]
            .as_str()
            .unwrap()
            .contains("A fixed binormal")
    );
    assert_eq!(answer["queries"], json!(["bodies", "faces", "timeline"]));
    assert_eq!(answer["commands"][2], "sketch.add_line");
    assert_eq!(answer["features"][1], "construction_plane");
    assert!(answer["usage"].as_str().unwrap().contains("search"));
    // The protocol answers it: the backend does nothing.
    assert_eq!(session.backend.calls, 0);
}

#[test]
fn a_section_by_its_heading_or_a_name_it_lists() {
    let mut session = ready(NamingBackend::default());
    let (answer, is_error) = lookup(&mut session, json!({"section": "Values"}));
    assert!(!is_error);
    assert_eq!(answer["section"], "Values");
    assert!(text(&answer).starts_with("## Values"));
    assert!(!text(&answer).contains("\n## References to geometry"));
    assert_eq!(answer["truncated"], false);
    // A feature type's own entry (mitcad#5384), and a name a heading lists.
    let (answer, _) = lookup(&mut session, json!({"section": "split_body"}));
    assert_eq!(answer["section"], "split_body");
    assert!(text(&answer).starts_with("### split_body"));
    let (answer, _) = lookup(&mut session, json!({"section": "face_run"}));
    assert_eq!(answer["section"], "press_pull and face_run");
    assert!(text(&answer).contains("face_run"));
    let (answer, _) = lookup(
        &mut session,
        json!({"section": "sketch commands", "extended": true}),
    );
    assert_eq!(answer["section"], "Sketch commands");
    // How a sketch's ids are given out, which model_command's description
    // gives in short (mitcad#1269, mitcad#1506), is at its start.
    for phrase in [
        "curves and texts share one numbering",
        "A new point `[x, y]` is always a point of its own",
        "join the two ends afterwards with a `coincident`",
        "never predict\nthe ids a command will make",
        "a later entry\ntakes an earlier entry's ids from its result by name",
    ] {
        assert!(text(&answer).contains(phrase), "{phrase}");
    }
    let (answer, is_error) = lookup(&mut session, json!({"section": "No such heading"}));
    assert!(is_error);
    assert!(answer["error"].as_str().unwrap().contains("search"));
}

#[test]
fn a_query_or_a_command_by_its_reference_row() {
    let mut session = ready(NamingBackend::default());
    let (answer, is_error) = lookup(&mut session, json!({"query": "faces"}));
    assert!(!is_error);
    assert_eq!(answer["query"], "faces");
    assert!(text(&answer).contains("| Query | Fields | Result |"));
    assert!(text(&answer).contains("| `faces` |"));
    // Only the rows of that query.
    assert!(!text(&answer).contains("| `edges` |"));
    assert_eq!(answer["permitted"], true);
    // What the query is for, from the query catalog (mitcad#2636).
    assert_eq!(
        answer["purpose"].as_str(),
        crate::query_purposes::query_purpose("faces")
    );
    assert!(answer["purpose"].as_str().is_some());
    // A query whose topic file has no example gets the catalog's
    // (mitcad#5594); one with its own has none added.
    assert_eq!(answer.get("example"), None);
    let datums = crate::reference::answer(&json!({"query": "datums"}), &Vocabulary::default())
        .expect("the datums query's entry");
    assert_eq!(
        datums["example"],
        json!({"query": "datums", "origin": true})
    );
    let (answer, _) = lookup(&mut session, json!({"command": "sketch.add_line"}));
    assert!(text(&answer).contains("| Command | Fields | Notes |"));
    assert!(text(&answer).contains("| `sketch.add_line` | `start`, `end`"));
    assert!(text(&answer).starts_with("Sketch commands"));
    assert_eq!(answer["permitted"], true);
    // A command the reference has but MCP refuses says so.
    let (answer, is_error) = lookup(&mut session, json!({"command": "begin_command"}));
    assert!(!is_error);
    assert!(text(&answer).contains("`begin_command`"));
    assert_eq!(answer["permitted"], false);
    assert!(answer["note"].as_str().unwrap().contains("not available"));
    // A name the reference does not have gives the nearest permitted one.
    let (answer, is_error) = lookup(&mut session, json!({"query": "body_bbox"}));
    assert!(is_error);
    let error = answer["error"].as_str().unwrap();
    assert!(error.contains("unknown query body_bbox"));
    assert!(error.contains("MCP permits: bodies. "), "{error}");
}

#[test]
fn a_feature_type_by_its_section_with_an_example() {
    let mut session = ready(NamingBackend::default());
    let (answer, is_error) = lookup(&mut session, json!({"feature": "construction_plane"}));
    assert!(!is_error);
    assert_eq!(answer["feature"], "construction_plane");
    assert!(
        answer["section"]
            .as_str()
            .unwrap()
            .starts_with("construction_plane")
    );
    assert!(
        answer["example"]
            .as_str()
            .unwrap()
            .contains("{\"type\": \"construction_plane\", \"definition\": {\"type\": \"offset\"")
    );
    assert!(!answer["example"].as_str().unwrap().contains("```"));
    assert!(text(&answer).contains("| plane | `offset` | `plane`, `distance` |"));
    assert_eq!(answer["permitted"], true);
    // A type with a heading of its own inside a section of several:
    // that heading, with its path.
    let (answer, _) = lookup(&mut session, json!({"feature": "rectangular_pattern"}));
    assert_eq!(answer["section"], "rectangular_pattern");
    assert_eq!(
        answer["path"],
        "Feature definitions > Patterns > rectangular_pattern"
    );
    assert!(
        answer["example"]
            .as_str()
            .unwrap()
            .starts_with("{\"type\": \"rectangular_pattern\"")
    );
    let (answer, is_error) = lookup(&mut session, json!({"feature": "construction_plan"}));
    assert!(is_error);
    let error = answer["error"].as_str().unwrap();
    assert!(error.contains("unknown feature type construction_plan"));
    assert!(
        error.contains("MCP permits: construction_plane. "),
        "{error}"
    );
    assert!(error.contains("{\"feature\": \"<name>\"}"));
}

/// A section by its path as a search gives it, whole or its last parts
/// (mitcad#7465): of the sections of one heading the path picks its own.
#[test]
fn a_section_is_found_by_its_path() {
    let look = |arguments: Value| reference::answer(&arguments, &Vocabulary::default());
    let found = look(json!({"search": "`build_place`"})).unwrap();
    let path = found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hit| hit["section"].as_str())
        .find(|path| path.ends_with(" > Commands"))
        .unwrap_or_else(|| panic!("{found}"))
        .to_owned();
    assert_eq!(path, "BUILD: profile assemblies > Commands");
    for name in [path.as_str(), "build: profile assemblies>commands"] {
        let answer = look(json!({"section": name})).unwrap();
        assert_eq!(answer["section"], "Commands");
        assert_eq!(answer["path"], path);
    }
    // The heading alone finds one of them and gives the others' paths.
    let answer = look(json!({"section": "Commands"})).unwrap();
    let mut paths: Vec<&str> = answer["other_sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    paths.push(answer["path"].as_str().unwrap());
    assert!(paths.contains(&path.as_str()), "{paths:?}");
    // Each finds a section of its own, also where two topics have a section
    // of that heading (mitcad#7889).
    assert!(paths.contains(&"Solid features > Commands"), "{paths:?}");
    let texts: std::collections::BTreeSet<String> = paths
        .iter()
        .map(|path| {
            let answer = look(json!({"section": path, "extended": true})).unwrap();
            text(&answer).to_owned()
        })
        .collect();
    assert_eq!(texts.len(), paths.len(), "{paths:?}");
    // A path no section has.
    assert!(look(json!({"section": "Values > Commands"})).is_err());
}

#[test]
fn a_search_gives_sections_and_excerpts() {
    let mut session = ready(NamingBackend::default());
    let (answer, is_error) = lookup(&mut session, json!({"search": "BBox"}));
    assert!(!is_error);
    let hits = answer["hits"].as_array().unwrap();
    assert!(!hits.is_empty());
    assert_eq!(answer["total"], hits.len());
    assert_eq!(answer["truncated"], false);
    for hit in hits {
        assert!(!hit["section"].as_str().unwrap().is_empty());
        let excerpt = hit["excerpt"].as_str().unwrap();
        assert!(excerpt.to_lowercase().contains("bbox"), "{excerpt}");
        assert!(excerpt.chars().count() <= 242, "{excerpt}");
    }
    assert!(hits.iter().any(|hit| hit["section"] == "Queries"));
    // Many hits come in pages.
    let (answer, _) = lookup(&mut session, json!({"search": "the"}));
    assert_eq!(answer["truncated"], true);
    let next = answer["next_offset"].as_u64().unwrap();
    assert_eq!(answer["hits"].as_array().unwrap().len() as u64, next);
    let (more, _) = lookup(&mut session, json!({"search": "the", "offset": next}));
    assert_eq!(more["total"], answer["total"]);
    assert!(!more["hits"].as_array().unwrap().is_empty());
    assert_ne!(more["hits"][0], answer["hits"][0]);
}

#[test]
fn a_long_section_is_cut_and_continues_from_its_offset() {
    let mut session = ready(NamingBackend::default());
    // The section as agents see it (mitcad#1509).
    // One of the longest sections (since the reference is in topic files,
    // mitcad#5291, `Feature definitions` is a short hub there): to the
    // next heading of its level or the next topic file's title.
    let reference = reference_text(&names());
    let start = reference.find("\n## Import and export\n").unwrap() + 1;
    let end = start
        + ["\n## ", "\n# "]
            .iter()
            .filter_map(|heading| reference[start..].find(heading))
            .min()
            .unwrap();
    let whole = &reference[start..end];
    assert!(whole.len() > 2 * reference::LIMIT);
    let (first, is_error) = lookup(
        &mut session,
        json!({"section": "Import and export", "extended": true}),
    );
    assert!(!is_error);
    assert_eq!(first["truncated"], true);
    assert!(text(&first).len() <= reference::LIMIT);
    assert!(text(&first).ends_with('\n'));
    assert!(first["note"].as_str().unwrap().contains("offset"));
    let subsections = first["subsections"].as_array().unwrap();
    assert!(subsections.contains(&json!("Mesh refinement")));
    let mut pages = text(&first).to_owned();
    let mut next = first["next_offset"].as_u64();
    while let Some(offset) = next {
        let (page, is_error) = lookup(
            &mut session,
            json!({"section": "Import and export", "offset": offset, "extended": true}),
        );
        assert!(!is_error);
        assert!(text(&page).len() <= reference::LIMIT);
        pages.push_str(text(&page));
        next = page["next_offset"].as_u64();
    }
    assert_eq!(pages, whole);
    let (answer, is_error) = lookup(
        &mut session,
        json!({"section": "Values", "offset": 99_999_999}),
    );
    assert!(is_error);
    assert!(answer["error"].as_str().unwrap().contains("next_offset"));
}

/// The lines of every topic's contents for a vocabulary (mitcad#7889).
fn contents(vocabulary: &Vocabulary) -> Vec<String> {
    let answer = reference::answer(&json!({}), vocabulary).unwrap();
    let mut lines = Vec::new();
    for topic in answer["topics"].as_array().unwrap() {
        let mut arguments = json!({"topic": topic});
        loop {
            let page = reference::answer(&arguments, vocabulary).unwrap();
            lines.extend(
                page["contents"]
                    .as_str()
                    .unwrap()
                    .lines()
                    .map(str::to_owned),
            );
            let Some(next) = page.get("next_offset") else {
                break;
            };
            arguments["offset"] = next.clone();
        }
    }
    lines
}

/// mitcad#1509: a section whose command and query tables name only names
/// MCP does not permit is left out of the agents' reference.
#[test]
fn sections_of_names_mcp_does_not_permit_are_left_out() {
    let mut session = ready(NamingBackend::default());
    let shown = contents(&names());
    // Edit locks' and Projects' tables name only their own commands;
    // Remote repositories' too, and its subsection without names of its
    // own goes with it.
    for heading in [
        "Edit locks",
        "Projects",
        "Remote repositories",
        "  Sync and conflicts",
        "  Following a remote",
    ] {
        assert!(!shown.contains(&heading.to_owned()), "{heading}");
    }
    for heading in ["Sketch commands", "Queries", "Values", "Import and export"] {
        assert!(shown.contains(&heading.to_owned()), "{heading}");
    }
    let (answer, is_error) = lookup(&mut session, json!({"section": "Edit locks"}));
    assert!(is_error, "{answer}");
    let (answer, is_error) = lookup(&mut session, json!({"search": "lock_take"}));
    assert!(!is_error);
    assert_eq!(answer["total"], 0);
    assert_eq!(answer["hits"], json!([]));
    // A command that only such a section describes is not available.
    let (answer, is_error) = lookup(&mut session, json!({"command": "lock_take"}));
    assert!(is_error);
    let error = answer["error"].as_str().unwrap();
    assert!(
        error.starts_with(
            "the command lock_take is not available through MCP; model_reference without arguments lists the commands"
        ),
        "{error}"
    );
    // Nor is it in the resource.
    let resource = reference_text(&names());
    assert!(!resource.contains("\n## Edit locks\n"));
    assert!(!resource.contains("`lock_take`"));
    assert!(resource.contains("\n## Sketch commands\n"));
    // A vocabulary that does not say what is permitted keeps them.
    assert!(contents(&Vocabulary::default()).contains(&"Edit locks".to_owned()));
    let whole =
        reference::answer(&json!({"section": "Edit locks"}), &Vocabulary::default()).unwrap();
    assert!(text(&whole).contains("`lock_take`"));
}

/// mitcad#7785: `####` headings right under a `##` one are not in the
/// contents, so the section names them.
#[test]
fn a_section_names_its_subsections_past_a_left_out_level() {
    let vocabulary = Vocabulary::default();
    let section = "Wing edges, skins, joints";
    let shown = contents(&vocabulary);
    assert!(shown.contains(&section.to_owned()));
    assert!(!shown.contains(&"  Edge stock".to_owned()));
    let answer = reference::answer(&json!({"section": section}), &vocabulary).unwrap();
    let named = answer["subsections"].as_array().unwrap();
    for heading in ["Edge stock", "Control surfaces"] {
        assert!(named.contains(&json!(heading)), "{heading}: {named:?}");
    }
}

/// mitcad#1509: a section marked as internal is left out, whatever the
/// vocabulary; a subsection with a permitted name of its own stays under
/// its heading.
#[test]
fn sections_marked_internal_are_left_out() {
    // The developers' file keeps them, under the marker.
    assert!(COMMANDS_REFERENCE.contains(&format!("\n## Adding to the API\n\n{INTERNAL_MARKER}\n")));
    for vocabulary in [names(), Vocabulary::default()] {
        let shown = contents(&vocabulary);
        for heading in [
            "Adding to the API",
            "Recompute workers",
            "Classes of commands and queries",
            "Readers of files in the application's process",
            "The reference in parts over MCP",
            "Live updates",
            "  Topics and payloads",
            "Progress and cancellation",
        ] {
            assert!(!shown.contains(&heading.to_owned()), "{heading}");
        }
        assert!(reference::answer(&json!({"section": "Recompute workers"}), &vocabulary).is_err());
        let search =
            reference::answer(&json!({"search": "set_recompute_workers"}), &vocabulary).unwrap();
        assert_eq!(search["total"], 0);
        let resource = reference_text(&vocabulary);
        assert!(!resource.contains(INTERNAL_MARKER));
        assert!(!resource.contains("\n## Adding to the API\n"));
    }
    // Caches is marked; its subsection of the cache query stays when that
    // query is permitted, under the heading Caches, without Caches' own
    // text and its other subsections.
    let cache = Vocabulary {
        queries: vec!["cache".to_owned()],
        ..Vocabulary::default()
    };
    let shown = contents(&cache);
    assert!(shown.contains(&"Caches".to_owned()));
    assert!(shown.contains(&"  Memory cache and diagnostics".to_owned()));
    assert!(!shown.contains(&"  Result store".to_owned()));
    let section =
        reference::answer(&json!({"section": "Caches", "extended": true}), &cache).unwrap();
    assert!(
        text(&section).starts_with("## Caches\n### Memory cache and diagnostics\n"),
        "{section}"
    );
    let rows = reference::answer(&json!({"query": "cache"}), &cache).unwrap();
    assert!(text(&rows).contains("| `cache` query |"));
    assert!(!contents(&names()).contains(&"Caches".to_owned()));
}

/// mitcad#1509: headings are shown without their issue numbers and found
/// by their titles in any case.
#[test]
fn headings_are_shown_without_their_issue_numbers() {
    let mut session = ready(NamingBackend::default());
    let shown = contents(&names());
    assert!(shown.contains(&"Splits".to_owned()));
    assert!(shown.contains(&"  Section Analysis of many bodies".to_owned()));
    for name in ["Joins that lose volume", "joins that lose volume"] {
        let (answer, is_error) = lookup(&mut session, json!({"section": name}));
        assert!(!is_error, "{name}: {answer}");
        assert_eq!(answer["section"], "Joins that lose volume", "{name}");
        assert_eq!(
            text(&answer).lines().next(),
            Some("#### Joins that lose volume")
        );
    }
    let (answer, _) = lookup(&mut session, json!({"search": "lose volume"}));
    assert_eq!(answer["headings"], json!(["Joins that lose volume"]));
    for (heading, shown) in [
        ("Frames of members (mitcad#485)", "Frames of members"),
        ("Walls (#12, mitcad#14) that meet", "Walls that meet"),
        ("Face features: shell, draft", "Face features: shell, draft"),
        ("Spacing (in mm)", "Spacing (in mm)"),
        ("(mitcad#5)", "(mitcad#5)"),
    ] {
        assert_eq!(reference::shown_title(heading), shown);
    }
}

/// mitcad#1509: every permitted command, query and feature type still
/// finds its rows or its section in the agents' reference; with the names
/// the backend permits in `reference_entries_tests.rs`.
#[test]
fn every_permitted_name_keeps_its_reference() {
    assert_eq!(reference_losses(&names()), Vec::<String>::new());
    let mut session = ready(NamingBackend::default());
    for (kind, name) in [
        ("query", "bodies"),
        ("query", "faces"),
        ("query", "timeline"),
        ("command", "add_feature"),
        ("command", "edit_feature"),
        ("command", "sketch.add_line"),
        ("command", "undo"),
    ] {
        let (answer, is_error) = lookup(&mut session, json!({kind: name}));
        assert!(!is_error, "{name}: {answer}");
        assert!(text(&answer).contains(&format!("| `{name}`")), "{name}");
    }
    for name in [
        "extrude",
        "construction_plane",
        "split_body",
        "rectangular_pattern",
    ] {
        let (answer, is_error) = lookup(&mut session, json!({"feature": name}));
        assert!(!is_error, "{name}: {answer}");
        assert_eq!(answer["permitted"], true);
    }
}

#[test]
fn unknown_names_give_the_nearest_permitted_ones_and_a_missing_name_shows_the_form() {
    let error = unknown_query("bbox", &names());
    assert!(
        error.starts_with(
            "unknown query bbox; model_reference without arguments lists the queries, "
        ),
        "{error}"
    );
    assert!(error.contains("{\"query\": \"<name>\"}"));
    // At most five, of the server's own names (mitcad#7465).
    let mut all = names();
    all.commands = mitcad_model_api::classes::external_commands()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let error = unknown_command("delete_component", &all);
    let near = error
        .strip_prefix("unknown command delete_component; the nearest commands MCP permits: ")
        .and_then(|rest| rest.split_once(". "))
        .unwrap_or_else(|| panic!("{error}"))
        .0;
    let near: Vec<&str> = near.split(", ").collect();
    assert!(near.len() <= 5, "{error}");
    assert!(
        near.contains(&"delete_occurrence") && near.contains(&"build_remove"),
        "{error}"
    );
    assert!(error.contains("model_reference without arguments lists the commands"));
    let error = unknown_feature_type("extrud", &names());
    assert!(
        error.starts_with(
            "unknown feature type extrud; the nearest feature types MCP permits: extrude. "
        ),
        "{error}"
    );
    assert!(unknown_query("bbox", &Vocabulary::default()).contains("model_reference"));
    // `{"command": "list"}` inside model_command's command.
    let error = missing_name(&json!({"command": "list"}), "cmd");
    assert!(error.contains("{\"cmd\": \"add_feature\", \"def\": {...}}"));
    assert!(error.contains("no cmd (its fields: command)"));
    let error = missing_name(&json!({"cmd": ""}), "cmd");
    assert!(error.contains("its cmd is not a nonempty string"));
    let error = missing_name(&json!({}), "query");
    assert!(error.contains("{\"query\": \"bodies\", \"properties\": true}"));
    assert!(error.contains("this one is empty"));
}

#[test]
fn missing_fields_get_the_reference_of_the_feature_type() {
    let backend = NamingBackend {
        answer: Some(Err("invalid command: missing field `definition`".to_owned())),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "add_feature", "def": {"type": "construction_plane"}}}),
        ))
        .unwrap();
    let result = &response["result"];
    assert_eq!(result["isError"], true);
    let value = &result["structuredContent"];
    let error = value["error"].as_str().unwrap();
    assert!(error.starts_with("invalid command: missing field `definition`; "));
    assert!(error.contains("model_reference {\"feature\": \"construction_plane\"}"));
    assert_eq!(value["reference"]["feature"], "construction_plane");
    assert!(
        value["reference"]["example"].as_str().unwrap().contains(
            "\"definition\": {\"type\": \"offset\", \"plane\": \"xy\", \"distance\": 10}"
        )
    );
    assert!(
        value["reference"]["text"]
            .as_str()
            .unwrap()
            .contains("`offset_through_point`")
    );
    assert_eq!(result["content"][0]["text"], value.to_string());
}

#[test]
fn missing_fields_of_a_command_get_its_rows() {
    // An array's refused entry (the model's error for entry 1).
    let backend = NamingBackend {
        answer: Some(Ok(ToolResult {
            value: json!({"document": "D1", "applied": false, "entry": 1, "undone": 1,
                "error": "commands[1]: invalid command: missing field `end`; the 1 step(s) of the entries before it were undone"}),
            is_error: true,
        })),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": [
                {"cmd": "undo"},
                {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0]}]}),
        ))
        .unwrap();
    let value = &response["result"]["structuredContent"];
    assert_eq!(value["reference"]["command"], "sketch.add_line");
    assert!(
        value["reference"]["text"]
            .as_str()
            .unwrap()
            .contains("| `sketch.add_line` |")
    );
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("model_reference {\"command\": \"sketch.add_line\"}")
    );
    // A field of the command itself, not of the definition.
    let backend = NamingBackend {
        answer: Some(Err("invalid command: missing field `uid`".to_owned())),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "edit_feature", "def": {"type": "extrude"}}}),
        ))
        .unwrap();
    assert_eq!(
        response["result"]["structuredContent"]["reference"]["command"],
        "edit_feature"
    );
    // Other errors stay as they are.
    let refusal = "invalid command: unknown variant `offst`, expected one of `offset`, `angle`";
    let backend = NamingBackend {
        answer: Some(Err(refusal.to_owned())),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "add_feature", "def": {"type": "construction_plane"}}}),
        ))
        .unwrap();
    assert_eq!(
        response["result"]["structuredContent"],
        json!({"error": refusal})
    );
}

#[test]
fn the_live_server_answers_the_reference_and_explains_its_refusals() {
    let mut session = LiveSession::with_vocabulary(names());
    let prepared =
        |session: &mut LiveSession, message: Value| match session.prepare(message).unwrap() {
            PreparedMessage::Response(response) => response,
            PreparedMessage::Tool { .. } => None,
        };
    assert!(prepared(&mut session, initialize()).is_some());
    assert!(prepared(&mut session, initialized()).is_none());
    // The protocol answers model_reference; the application runs nothing.
    let response = prepared(&mut session, call("model_reference", json!({}))).unwrap();
    assert_eq!(
        response["result"]["structuredContent"]["features"][2],
        "split_body"
    );
    assert!(session.finish(json!({}), false).is_err());
    // The application's refusal of a definition that misses a field.
    let command = json!({"document": "L1", "command": {"cmd": "add_feature",
        "def": {"type": "construction_plane", "definition": {"type": "offset"}}}});
    assert!(matches!(
        session.prepare(call("model_command", command)).unwrap(),
        PreparedMessage::Tool { .. }
    ));
    let response = session
        .finish(
            json!({"error": "invalid command: missing field `plane`"}),
            true,
        )
        .unwrap();
    assert_eq!(response["result"]["isError"], true);
    let value = &response["result"]["structuredContent"];
    assert_eq!(value["reference"]["feature"], "construction_plane");
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("missing field `plane`; the fields of the feature type construction_plane")
    );
}

/// mitcad#1587: a feature type's section comes in brief by default (the
/// example, the fields, no nested details or issue numbers), and whole
/// with `extended`.
#[test]
fn a_feature_type_in_brief_and_whole_on_request() {
    let brief = reference::answer(&json!({"feature": "sketch"}), &Vocabulary::default()).unwrap();
    let whole = reference::answer(
        &json!({"feature": "sketch", "extended": true}),
        &Vocabulary::default(),
    )
    .unwrap();
    assert_eq!(brief["brief"], true);
    assert!(whole.get("brief").is_none());
    assert!(whole.get("note").is_none());
    let (brief_text, whole_text) = (text(&brief), text(&whole));
    assert!(
        brief_text.len() * 2 < whole_text.len(),
        "{}",
        brief_text.len()
    );
    // The example and every field stay.
    assert!(brief_text.contains("```json"));
    for field in [
        "`plane`",
        "`frame`",
        "`entities`",
        "`constraints`",
        "`dimensions`",
        "`offsets`",
    ] {
        assert!(brief_text.contains(field), "{field}");
    }
    // Nested details are the whole text's only.
    assert!(whole_text.contains("**An independent set**"));
    assert!(!brief_text.contains("**An independent set**"));
    assert!(brief["note"].as_str().unwrap().contains("extended: true"));
    // Every paragraph and list item keeps to its limit.
    let mut fenced = false;
    for line in brief_text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && !line.starts_with('|') {
            assert!(line.len() <= 800 + 4, "{line}");
        }
    }
    // Issue numbers in parentheses are left out (of a section's brief:
    // `reference_entries_tests.rs`).
    assert_eq!(
        reference::without_issue_numbers("a cut (mitcad#547; mitcad#539) of (2, 3)"),
        "a cut of (2, 3)"
    );
}

/// mitcad#1587: an unknown field gets the feature type's brief reference,
/// and a definition's `name` says where a name goes.
#[test]
fn an_unknown_field_gets_the_reference_and_where_a_name_goes() {
    let backend = NamingBackend {
        answer: Some(Err(
            "commands[0]: invalid command: unknown field `name`, expected one of `plane`, `frame`, `entities`".to_owned(),
        )),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "add_feature", "def": {"type": "construction_plane", "name": "Diagonal"}}}),
        ))
        .unwrap();
    let value = &response["result"]["structuredContent"];
    let error = value["error"].as_str().unwrap();
    assert!(
        error.contains("a feature's name is not part of its definition"),
        "{error}"
    );
    assert!(error.contains("rename_feature"), "{error}");
    assert!(!error.contains("sketch.create"), "{error}");
    assert_eq!(value["reference"]["feature"], "construction_plane");
    assert!(
        value["reference"]["text"]
            .as_str()
            .unwrap()
            .contains("`offset_through_point`")
    );
    // A field of the command itself gets the command's rows.
    let backend = NamingBackend {
        answer: Some(Err("invalid command: unknown field `strat`".to_owned())),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "sketch.add_line", "strat": [0, 0], "end": [1, 0]}}),
        ))
        .unwrap();
    let value = &response["result"]["structuredContent"];
    assert_eq!(value["reference"]["command"], "sketch.add_line");
}

/// mitcad#1587: a parameter named like a function says to choose another
/// name.
#[test]
fn a_reserved_parameter_name_suggests_another() {
    let backend = NamingBackend {
        answer: Some(Err("commands[4]: Round is a function, not a parameter name; the 4 step(s) of the entries before it were undone".to_owned())),
        ..NamingBackend::default()
    };
    let mut session = ready(backend);
    let response = session
        .handle(call(
            "model_command",
            json!({"document": "D1", "command": {"cmd": "add_parameter", "name": "Round", "value": 2}}),
        ))
        .unwrap();
    let error = response["result"]["structuredContent"]["error"]
        .as_str()
        .unwrap();
    assert!(error.contains("e.g. RoundValue"), "{error}");
}

/// mitcad#1587: MCP's profiles queries ask for each region's area and
/// centre unless the agent says otherwise.
#[test]
fn profiles_queries_ask_for_the_measures() {
    let asked = mcp_defaults("model_query", &json!({"query": {"query": "profiles"}}));
    assert_eq!(asked["query"]["measures"], true);
    let kept = mcp_defaults(
        "model_query",
        &json!({"query": {"query": "profiles", "measures": false}}),
    );
    assert_eq!(kept["query"]["measures"], false);
    let other = mcp_defaults("model_query", &json!({"query": {"query": "bodies"}}));
    assert!(other["query"].get("measures").is_none());
}

// Complete command entries (mitcad#1897): a command described in prose
// gets its section, brief answers are told from cut ones, and every
// permitted command's lookup is checked.

/// The names the backend permits, as the bridge gives them
/// (`core/ffi/src/mcp.rs`), with the headless server's two print imports.
fn permitted() -> Vocabulary {
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let mut commands = owned(&mitcad_model_api::classes::external_commands());
    commands.extend(owned(&["import_print_profile", "import_slicer_presets"]));
    Vocabulary {
        queries: owned(&mitcad_model_api::classes::external_queries()),
        commands,
        features: owned(<mitcad_model::FeatureDef>::TYPE_NAMES),
    }
}

/// `model_reference {"command": name, ...}` with the permitted names.
fn command_entry(name: &str, extra: Value) -> Value {
    let mut arguments = json!({"command": name});
    if let (Some(arguments), Some(extra)) = (arguments.as_object_mut(), extra.as_object()) {
        arguments.extend(extra.clone());
    }
    reference::answer(&arguments, &permitted()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// Other commands described in prose, so that the plates are no special
/// case: a sketch command in a subsection and a design-wide one; and a
/// row whose first cell says whose it is.
#[test]
fn other_commands_described_in_prose_get_their_sections() {
    let scale = command_entry("sketch.scale", json!({}));
    assert_eq!(scale["section"], "Scaling a sketch");
    assert!(
        scale["path"]
            .as_str()
            .unwrap()
            .ends_with("Scaling a sketch")
    );
    let scale_text = text(&scale);
    assert!(
        scale_text.starts_with("### Scaling a sketch\n"),
        "{scale_text}"
    );
    assert!(scale_text.contains("`factor` (a\nnumber greater than zero)"));
    assert!(
        scale_text.contains("{\"cmd\": \"sketch.scale\", \"sketch\": \"F1\", \"factor\": 2.5}")
    );
    let reorient = command_entry("reorient_design", json!({}));
    assert_eq!(reorient["section"], "reorient_design");
    assert!(
        text(&reorient)
            .contains("{\"cmd\": \"reorient_design\", \"axis\": \"x\", \"degrees\": 90}")
    );
    let table = command_entry("set_table", json!({}));
    assert!(
        text(&table).contains("| `set_table` | `name`, `table`"),
        "{table}"
    );
    assert_eq!(table["section"], "Tables");
}

/// A brief entry says so and what extended: true adds; extended: true
/// gives the rest, and pages when cut. (No permitted command is described
/// only in prose in a section over the whole-entry size today, so the
/// excerpt of such a section is not reached through the real reference.)
#[test]
fn a_brief_entry_is_told_from_a_cut_one_and_extended_gives_the_rest() {
    // A command with rows: the rows in brief; extended: true adds every
    // example and paragraph that names it, which is cut and pages.
    let rows = command_entry("add_feature", json!({}));
    assert_eq!(rows["brief"], true);
    assert_eq!(rows["truncated"], false);
    assert!(text(&rows).contains("| `add_feature` |"));
    assert!(rows["note"].as_str().unwrap().contains("table rows"));
    let first = command_entry("add_feature", json!({"extended": true}));
    assert_eq!(first["brief"], false);
    assert!(text(&first).starts_with(text(&rows)));
    assert!(text(&first).len() > text(&rows).len());
    if first["truncated"] != true {
        // All of it fits one answer; paging is tested with a long section
        // (a_long_section_is_cut_and_continues_from_its_offset).
        return;
    }
    let note = first["note"].as_str().unwrap();
    assert!(note.starts_with("cut at 64 kB"), "{note}");
    let mut pages = text(&first).len();
    let mut next = first["next_offset"].as_u64();
    let mut count = 1;
    while let Some(offset) = next {
        let page = command_entry("add_feature", json!({"extended": true, "offset": offset}));
        assert!(text(&page).len() <= reference::LIMIT);
        pages += text(&page).len();
        next = page["next_offset"].as_u64();
        count += 1;
        assert!(count < 100, "add_feature's pages do not end");
    }
    assert!(pages > reference::LIMIT);
}

/// mitcad#1897's audit: every command MCP permits gets an entry with its
/// section; one without table rows gets the section that describes it,
/// which shows or names it.
#[test]
fn every_permitted_command_gets_a_complete_entry() {
    let vocabulary = permitted();
    let mut problems = Vec::new();
    let mut prose = Vec::new();
    for name in &vocabulary.commands {
        let answer = match reference::answer(&json!({"command": name}), &vocabulary) {
            Ok(answer) => answer,
            Err(error) => {
                problems.push(format!("{name}: {error}"));
                continue;
            }
        };
        let entry = text(&answer);
        if answer["section"].as_str().is_none_or(str::is_empty) || entry.is_empty() {
            problems.push(format!("{name}: no section or text"));
            continue;
        }
        if !entry.contains(&format!("| `{name}`"))
            && !entry.contains(&format!("| command `{name}`"))
        {
            prose.push(name.as_str());
            let example = entry.contains(&format!("\"cmd\": \"{name}\""));
            let named = entry.contains(&format!("`{name}`"));
            if !example && !named {
                problems.push(format!("{name}: its entry neither shows nor names it"));
            }
        }
        if answer["truncated"] == true {
            problems.push(format!("{name}: its entry is cut"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    // The prose-only commands of the audit are among them.
    for name in [
        "edit_print_plate",
        "place_on_plate",
        "sketch.scale",
        "reorient_design",
    ] {
        assert!(prose.contains(&name), "{name}: {prose:?}");
    }
}

/// A command's JSON Schema comes with its entry, on demand, with the
/// server's restrictions; one MCP does not permit has none, and the tool
/// listing carries none (mitcad#1897).
#[test]
fn a_commands_schema_comes_with_its_entry_only() {
    let vocabulary = permitted();
    let headless =
        reference::answer_in(&json!({"command": "place_on_plate"}), &vocabulary, false).unwrap();
    let schema = &headless["schema"];
    assert_eq!(schema["properties"]["cmd"]["const"], "place_on_plate");
    assert_eq!(schema["required"], json!(["cmd", "plate", "items"]));
    assert_eq!(schema["x-mitcad-server"], "headless");
    let live =
        reference::answer_in(&json!({"command": "place_on_plate"}), &vocabulary, true).unwrap();
    assert_eq!(live["schema"]["x-mitcad-server"], "live");
    // The feature types are the permitted ones.
    let add = reference::answer_in(&json!({"command": "add_feature"}), &vocabulary, true).unwrap();
    assert_eq!(
        add["schema"]["properties"]["def"]["properties"]["type"]["enum"],
        json!(vocabulary.features)
    );
    // Not for a command MCP refuses, nor for a query.
    let refused = reference::answer(&json!({"command": "begin_command"}), &names()).unwrap();
    assert!(refused.get("schema").is_none());
    let query = reference::answer(&json!({"query": "bodies"}), &vocabulary).unwrap();
    assert!(query.get("schema").is_none());
    // The contents name the commands without one: none of the model's own
    // that MCP permits, and of the servers' additions the print imports.
    let without_schema = |vocabulary: &Vocabulary| {
        reference::answer(&json!({}), vocabulary).unwrap()["commands_without_schema"].clone()
    };
    assert_eq!(
        without_schema(&vocabulary),
        json!(["import_print_profile", "import_slicer_presets"])
    );
    let mut own = vocabulary.clone();
    own.commands = mitcad_model_api::classes::external_commands()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    assert_eq!(without_schema(&own), json!([]));
    // The tool listing holds no schema.
    for tools in [catalog::tools(), catalog::live_tools()] {
        let listing = Value::Array(tools).to_string();
        assert!(!listing.contains("x-mitcad-restrictions"));
        assert!(!listing.contains("json-schema.org"));
    }
}

/// mitcad#1897: model_command's description, the server instructions and
/// the long export and render descriptions are short labelled lines; the
/// array's composition and the sketch ids' rules are next to each other,
/// and the batch references point to the reference's Array section.
#[test]
fn descriptions_and_instructions_are_labelled_lines() {
    for (tools, server) in [
        (catalog::tools(), "Headless: "),
        (catalog::live_tools(), "Live: "),
    ] {
        let command = tools
            .iter()
            .find(|tool| tool["name"] == "model_command")
            .unwrap()["description"]
            .as_str()
            .unwrap();
        let labels: Vec<&str> = command
            .lines()
            .skip(1)
            .map(|line| line.split_once(": ").map_or(line, |(label, _)| label))
            .collect();
        assert_eq!(
            labels,
            [
                "Array",
                "Sketch IDs and points",
                "Result",
                "Errors",
                server.trim_end_matches(": ")
            ],
            "{command}"
        );
        let array = command.lines().nth(1).unwrap();
        for part in [
            "\"as\": \"<name>\"",
            "{\"ref\": \"<name>.<path>\"}",
            "see the Array section of model_reference",
            "undoes the entries before it",
            "stopped_at",
        ] {
            assert!(array.contains(part), "{part}: {array}");
        }
        assert!(command.lines().nth(2).unwrap().contains("its id or ref"));
        for name in ["model_export", "model_render", "model_reference"] {
            let description =
                tools.iter().find(|tool| tool["name"] == name).unwrap()["description"]
                    .as_str()
                    .unwrap();
            assert!(description.lines().count() >= 4, "{name}: {description}");
        }
    }
    for profile in [Profile::Headless, Profile::Live] {
        let text = instructions(profile);
        for label in [
            "Documents: ",
            "Reference: ",
            "Units: ",
            "Modeling: ",
            "Commands: ",
        ] {
            assert!(text.lines().any(|line| line.starts_with(label)), "{label}");
        }
    }
}
