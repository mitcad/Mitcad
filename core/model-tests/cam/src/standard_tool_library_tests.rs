// SPDX-License-Identifier: MIT
//! Standard tool libraries and tool cribs through the api: a library made
//! and its tools put (ids kept, versions counted); a library tool added to
//! a crib (the project library's router); the crib entry marked when its
//! library tool changes, an edit in the crib kept as its own, an update
//! that copies the rest, a field given back to the library; a save over
//! another refused; a design's copy marked when its crib changed and
//! updated in one undo step; a library taken out leaves its entries
//! working; a library built from the cribs, its entries linked with
//! their values unchanged.

use serde_json::{Value, json};

use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};

use super::{block, command, machined, query, refused};

fn libraries(
    doc: &mitcad_model::Document<mitcad_model::testing::MockKernel>,
    folder: &str,
) -> Value {
    query(
        doc,
        json!({"query": "cam_tool_libraries", "project": folder}),
    )
}

fn crib_tool(changes: &Value, number: u64) -> &Value {
    changes["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["number"] == json!(number))
        .unwrap()
}

fn field_names(tool: &Value) -> Vec<(String, bool)> {
    tool["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["field"].as_str().unwrap().to_owned(),
                c["own"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_library_tool_goes_into_a_crib_and_follows_the_library_when_asked() {
    let project = unique_temp_dir("standard-tool-library");
    let folder = project.display().to_string();
    let mut doc = machined();
    // The router (tools 1 and 2) as the project's crib.
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );

    // A standard library with one tool.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_put", "library": "project", "project": folder,
               "id": "shop", "name": "Shop library", "new": true}),
    );
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_tool_library_put", "library": "project", "project": folder,
                   "id": "shop", "name": "Again", "new": true})
        )
        .contains("exists already")
    );
    let put = command(
        &mut doc,
        json!({"cmd": "cam_tool_library_tool_put", "library": "project", "project": folder,
               "file": "shop",
               "tool": {"number": 1, "name": "10 mm 3F carbide", "shape": {"kind": "flat"},
                        "diameter": "10 mm", "flute_length": 22, "length": 35, "flutes": 3,
                        "tool_material": "carbide"}}),
    );
    let id = put["tool"]["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("t-"), "{put}");
    assert_eq!(put["tool"]["version"], json!(1));
    assert_eq!(put["tool"]["tool"]["number"], json!(0));
    assert_eq!(put["version"], json!(2));
    let listed = libraries(&doc, &folder);
    assert_eq!(listed["libraries"][0]["name"], json!("Shop library"));
    assert_eq!(listed["libraries"][0]["tools"][0]["id"], json!(id));
    // A lathe tool is kept with its insert, and refused by a mill's crib.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_put", "library": "project", "project": folder,
               "id": "turning", "name": "Turning", "new": true}),
    );
    let lathe = command(
        &mut doc,
        json!({"cmd": "cam_tool_library_tool_put", "library": "project", "project": folder,
               "file": "turning", "tool": {"number": 1, "shape": {"kind": "turning"},
               "diameter": 25, "insert": {"insert": "CNMG 120408", "holder": "PCLNL 2525 M12"}}}),
    );
    assert_eq!(
        lathe["tool"]["tool"]["insert"]["hand"],
        json!("left"),
        "{lathe}"
    );
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_crib_add", "library": "project", "project": folder,
                   "machine": "router",
                   "from": {"library": "project", "file": "turning", "tool": lathe["tool"]["id"]}})
        )
        .contains("milling tools only")
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_delete", "library": "project", "project": folder,
               "id": "turning"}),
    );

    // Into the crib: the next free number (3); a taken number refused.
    let from = json!({"library": "project", "file": "shop", "tool": id});
    let added = command(
        &mut doc,
        json!({"cmd": "cam_crib_add", "library": "project", "project": folder,
               "machine": "router", "from": from}),
    );
    assert_eq!(added["number"], json!(3));
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_crib_add", "library": "project", "project": folder,
                   "machine": "router", "from": from, "number": 2})
        )
        .contains("has a tool 2 already")
    );
    let changes = query(
        &doc,
        json!({"query": "cam_crib_changes", "library": "project", "project": folder,
               "machine": "router"}),
    );
    assert_eq!(crib_tool(&changes, 1)["status"], json!("crib_only"));
    assert_eq!(crib_tool(&changes, 3)["status"], json!("up_to_date"));
    assert_eq!(crib_tool(&changes, 3)["source"]["tool"], json!(id));

    // The crib's own stick-out: an edit there.
    command(
        &mut doc,
        json!({"cmd": "cam_library_tool_put", "library": "project", "project": folder,
               "machine": "router",
               "tool": {"number": 3, "name": "10 mm 3F carbide", "shape": {"kind": "flat"},
                        "diameter": 10, "flute_length": 22, "length": 45, "flutes": 3,
                        "tool_material": "carbide"}}),
    );
    // The library changes the diameter and the stick-out.
    let edited = command(
        &mut doc,
        json!({"cmd": "cam_tool_library_tool_put", "library": "project", "project": folder,
               "file": "shop", "tool_id": id,
               "tool": {"number": 1, "name": "10 mm 3F carbide", "shape": {"kind": "flat"},
                        "diameter": 10.5, "flute_length": 22, "length": 40, "flutes": 3,
                        "tool_material": "carbide"}}),
    );
    assert_eq!(edited["tool"]["version"], json!(2));
    let changes = query(
        &doc,
        json!({"query": "cam_crib_changes", "library": "project", "project": folder,
               "machine": "router"}),
    );
    let three = crib_tool(&changes, 3);
    assert_eq!(three["status"], json!("library_changed"));
    assert_eq!(three["library_version"], json!(2));
    assert_eq!(
        field_names(three),
        [("diameter".to_owned(), false), ("length".to_owned(), true)]
    );

    // A save over another is refused: the file is at version 3 now.
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_tool_library_tool_put", "library": "project", "project": folder,
                   "file": "shop", "tool_id": id, "expected_version": 2,
                   "tool": {"number": 1, "shape": {"kind": "flat"}, "diameter": 11}})
        )
        .contains("changed elsewhere")
    );

    // A design copies the crib and cuts with tool 3.
    let mut other = block();
    command(
        &mut other,
        json!({"cmd": "cam_machine_from_library", "library": "project", "id": "router",
               "project": folder}),
    );
    command(
        &mut other,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "router"}}),
    );
    command(
        &mut other,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill"}, "tool": 3,
            "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}], "depths": {"bottom": -2}}}),
    );
    let design = query(
        &other,
        json!({"query": "cam_design_tool_changes", "machine": "router", "project": folder}),
    );
    assert_eq!(crib_tool(&design, 3)["status"], json!("same"));

    // The crib updated: the diameter follows, its own stick-out stays.
    let updated = command(
        &mut doc,
        json!({"cmd": "cam_crib_update", "library": "project", "project": folder,
               "machine": "router"}),
    );
    assert_eq!(updated["updated"], json!([3]));
    let machine = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "project", "id": "router",
               "project": folder}),
    );
    let tool3 = &machine["machine"]["tools"]["tools"][2];
    assert_eq!(
        (tool3["diameter"].clone(), tool3["length"].clone()),
        (json!(10.5), json!(45.0))
    );
    assert_eq!(tool3["own"], json!(["length"]));
    assert_eq!(tool3["source"]["version"], json!(2));
    // Nothing more to update.
    let again = command(
        &mut doc,
        json!({"cmd": "cam_crib_update", "library": "project", "project": folder,
               "machine": "router"}),
    );
    assert_eq!(again["updated"], json!([]));

    // The design's copy is marked, with the operation that cuts with it;
    // the update is one undo step.
    let design = query(
        &other,
        json!({"query": "cam_design_tool_changes", "machine": "router", "project": folder}),
    );
    let d3 = crib_tool(&design, 3);
    assert_eq!(d3["status"], json!("crib_changed"));
    // Only the tool's values: not where it came from.
    assert_eq!(field_names(d3), [("diameter".to_owned(), false)]);
    assert_eq!(d3["used_by"][0]["name"], json!("Drill 1"));
    assert_eq!(crib_tool(&design, 1)["status"], json!("same"));
    let done = command(
        &mut other,
        json!({"cmd": "cam_design_tool_update", "machine": "router", "numbers": [3],
               "project": folder}),
    );
    assert_eq!(done["updated"], json!([3]));
    let design = query(
        &other,
        json!({"query": "cam_design_tool_changes", "machine": "router", "project": folder}),
    );
    assert_eq!(crib_tool(&design, 3)["status"], json!("same"));
    command(&mut other, json!({"cmd": "undo"}));
    let design = query(
        &other,
        json!({"query": "cam_design_tool_changes", "machine": "router", "project": folder}),
    );
    assert_eq!(crib_tool(&design, 3)["status"], json!("crib_changed"));

    // One field of the design's tool alone (mitcad#7226).
    let done = command(
        &mut other,
        json!({"cmd": "cam_design_tool_update", "machine": "router", "numbers": [3],
               "field": "diameter", "project": folder}),
    );
    assert_eq!(done["updated"], json!([3]));
    let design = query(
        &other,
        json!({"query": "cam_design_tool_changes", "machine": "router", "project": folder}),
    );
    assert_eq!(crib_tool(&design, 3)["status"], json!("same"));

    // The stick-out given back to the library.
    command(
        &mut doc,
        json!({"cmd": "cam_crib_back_to_library", "library": "project", "project": folder,
               "machine": "router", "number": 3, "field": "length"}),
    );
    let machine = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "project", "id": "router",
               "project": folder}),
    );
    let tool3 = &machine["machine"]["tools"]["tools"][2];
    assert_eq!(tool3["length"], json!(40.0));
    assert!(tool3.get("own").is_none(), "{tool3}");

    // The library taken out: the entry works on, marked.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_delete", "library": "project", "project": folder,
               "id": "shop"}),
    );
    let changes = query(
        &doc,
        json!({"query": "cam_crib_changes", "library": "project", "project": folder,
               "machine": "router"}),
    );
    assert_eq!(crib_tool(&changes, 3)["status"], json!("library_tool_gone"));
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_crib_update", "library": "project", "project": folder,
                   "machine": "router", "numbers": [3]})
        )
        .contains("library tool is gone")
    );
    remove_temp(&project);
}

/// Several crib entries edited in one save of the machine (Edit Tools,
/// moves): each keeps the fields it changed as its own, as one edited
/// alone; a milling tool's outline comes with `cam_tool_shape`.
#[test]
fn a_whole_machine_saved_keeps_the_entries_edits_as_their_own() {
    let project = unique_temp_dir("standard-tool-library-machine");
    let folder = project.display().to_string();
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_put", "library": "project", "project": folder,
               "id": "shop", "name": "Shop", "new": true}),
    );
    let put = command(
        &mut doc,
        json!({"cmd": "cam_tool_library_tool_put", "library": "project", "project": folder,
               "file": "shop",
               "tool": {"number": 1, "name": "8 mm flat", "shape": {"kind": "flat"},
                        "diameter": 8, "flute_length": 20, "length": 30}}),
    );
    let id = put["tool"]["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "cam_crib_add", "library": "project", "project": folder,
               "machine": "router", "from": {"library": "project", "file": "shop", "tool": id},
               "number": 5}),
    );
    let read = |doc: &mitcad_model::Document<mitcad_model::testing::MockKernel>| {
        query(
            doc,
            json!({"query": "cam_library_machine", "library": "project", "id": "router",
                   "project": folder}),
        )["machine"]
            .clone()
    };
    let mut machine = read(&doc);
    machine["tools"]["tools"][2]["length"] = json!(42);
    command(
        &mut doc,
        json!({"cmd": "cam_library_put", "library": "project", "project": folder,
               "machine": machine}),
    );
    let tool5 = read(&doc)["tools"]["tools"][2].clone();
    assert_eq!(
        (tool5["number"].clone(), tool5["own"].clone()),
        (json!(5), json!(["length"]))
    );

    let shape = query(
        &doc,
        json!({"query": "cam_tool_shape", "tool": {"number": 1, "shape": {"kind": "flat"},
               "diameter": 8, "flute_length": 20, "length": 30}}),
    );
    let profile = shape["profile"].as_array().unwrap();
    assert_eq!(profile.first().unwrap(), &json!([0.0, 0.0]));
    assert!(
        profile.iter().any(|p| p == &json!([4.0, 20.0])),
        "{profile:?}"
    );
    remove_temp(&project);
}

#[test]
fn a_library_built_from_the_cribs_links_them_without_a_value_changed() {
    let project = unique_temp_dir("standard-tool-library-from-cribs");
    let folder = project.display().to_string();
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );
    let read = |doc: &mitcad_model::Document<mitcad_model::testing::MockKernel>, id: &str| {
        query(
            doc,
            json!({"query": "cam_library_machine", "library": "project", "id": id,
                   "project": folder}),
        )["machine"]
            .clone()
    };
    // A second crib with the router's tools, T1 sticking out further.
    let mut second = read(&doc, "router");
    second["id"] = json!("router2");
    let longer = second["tools"]["tools"][0]["length"].as_f64().unwrap() + 5.0;
    second["tools"]["tools"][0]["length"] = json!(longer);
    command(
        &mut doc,
        json!({"cmd": "cam_library_put", "library": "project", "project": folder,
               "machine": second}),
    );
    let before = (read(&doc, "router"), read(&doc, "router2"));

    // Two groups: T1 of both (router2's stick-out its own), T2 of both.
    let groups = query(
        &doc,
        json!({"query": "cam_crib_groups", "library": "project", "project": folder}),
    );
    let groups = groups["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "{groups:?}");
    let owns: Vec<Value> = groups[0]["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!([m["machine"], m["number"], m["own"]]))
        .collect();
    assert_eq!(
        owns,
        vec![json!(["router", 1, []]), json!(["router2", 1, ["length"]])]
    );

    let refs =
        |n: u64| json!([{"machine": "router", "number": n}, {"machine": "router2", "number": n}]);
    let built = command(
        &mut doc,
        json!({"cmd": "cam_tool_library_from_cribs", "library": "project", "project": folder,
               "file": "shop", "name": "Shop", "new": true, "groups": [refs(1), refs(2)]}),
    );
    assert_eq!(built["linked"], json!(4));
    assert_eq!(built["tools"].as_array().unwrap().len(), 2);
    let library = &libraries(&doc, &folder)["libraries"][0];
    assert_eq!(library["tools"].as_array().unwrap().len(), 2);

    // Every value as it was; only the source and own values added.
    for (id, then) in [("router", &before.0), ("router2", &before.1)] {
        let now = read(&doc, id);
        for (a, b) in now["tools"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .zip(then["tools"]["tools"].as_array().unwrap())
        {
            let mut a = a.clone();
            assert_eq!(a["source"]["file"], json!("shop"));
            a.as_object_mut().unwrap().remove("source");
            a.as_object_mut().unwrap().remove("own");
            assert_eq!(&a, b, "{id}");
        }
        let changes = query(
            &doc,
            json!({"query": "cam_crib_changes", "library": "project", "project": folder,
                   "machine": id}),
        );
        for tool in changes["tools"].as_array().unwrap() {
            assert_eq!(tool["status"], json!("up_to_date"), "{id}: {tool}");
        }
    }
    assert_eq!(
        read(&doc, "router2")["tools"]["tools"][0]["own"],
        json!(["length"])
    );

    // Linked now: not offered again, and refused.
    let again = query(
        &doc,
        json!({"query": "cam_crib_groups", "library": "project", "project": folder}),
    );
    assert_eq!(again["groups"], json!([]));
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_tool_library_from_cribs", "library": "project",
                   "project": folder, "file": "shop", "groups": [refs(1)]})
        )
        .contains("from a tool library already")
    );
    remove_temp(&project);
}

#[test]
fn crib_groups_never_join_two_tools_of_one_machine_or_other_names() {
    let project = unique_temp_dir("standard-tool-library-groups");
    let folder = project.display().to_string();
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );
    let read = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "project", "id": "router",
               "project": folder}),
    )["machine"]
        .clone();
    // T7 as T1 (an up-cut beside a down-cut bit); a second machine with the
    // same tools, its T1 named otherwise.
    let mut machine = read.clone();
    let mut twin = machine["tools"]["tools"][0].clone();
    twin["number"] = json!(7);
    machine["tools"]["tools"].as_array_mut().unwrap().push(twin);
    let mut second = read;
    second["id"] = json!("router2");
    second["tools"]["tools"][0]["name"] = json!("Something else");
    for machine in [machine, second] {
        command(
            &mut doc,
            json!({"cmd": "cam_library_put", "library": "project", "project": folder,
                   "machine": machine}),
        );
    }
    let groups = query(
        &doc,
        json!({"query": "cam_crib_groups", "library": "project", "project": folder}),
    );
    let members: Vec<Vec<Value>> = groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| {
            let members = group["members"].as_array().unwrap().iter();
            members
                .map(|m| json!([m["machine"], m["number"]]))
                .collect()
        })
        .collect();
    // T2, alike in both, is the one tool joined.
    assert_eq!(
        members,
        vec![
            vec![json!(["router", 1])],
            vec![json!(["router", 2]), json!(["router2", 2])],
            vec![json!(["router", 7])],
            vec![json!(["router2", 1])],
        ],
        "{groups}"
    );
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_tool_library_from_cribs", "library": "project",
                   "project": folder, "file": "shop", "name": "Shop", "new": true,
                   "groups": [[{"machine": "router", "number": 1},
                               {"machine": "router", "number": 7}]]})
        )
        .contains("a machine holds a tool once")
    );
    remove_temp(&project);
}

/// A copy of a default library gets what MitCad added to it since, chosen
/// tools or all, and keeps its own tools and changes.
#[test]
fn a_copy_of_a_default_library_gets_the_new_default_tools() {
    let project = unique_temp_dir("default-tools");
    let folder = project.display().to_string();
    let id = "mitcad-turning-metric";
    let (_, shipped) = mitcad_model::cam::tool_library::DEFAULT_TOOL_LIBRARIES
        .iter()
        .find(|(i, _)| *i == id)
        .unwrap();
    // An older copy: its first tool renamed by the user, one bar without
    // its smallest bore, one with it changed by the user, one without it
    // whose stick-out the user changed, one tool not there yet, and a tool
    // of the user's own.
    let mut old: Value = serde_json::from_str(shipped).unwrap();
    let tools = old["tools"].as_array_mut().unwrap();
    let count = tools.len();
    let bars: Vec<usize> = (0..count)
        .filter(|i| tools[*i]["tool"].get("min_bore").is_some())
        .collect();
    assert!(bars.len() > 2 && !bars.contains(&0), "{bars:?}");
    let name_of = |t: &Value| t["id"].as_str().unwrap().to_owned();
    let (plain, edited) = (name_of(&tools[bars[0]]), name_of(&tools[bars[1]]));
    let longer = name_of(&tools[bars[2]]);
    tools[0]["tool"]["name"] = json!("Mine");
    for bar in [bars[0], bars[2]] {
        tools[bar]["version"] = json!(1);
        tools[bar]["tool"]
            .as_object_mut()
            .unwrap()
            .remove("min_bore");
    }
    tools[bars[2]]["tool"]["length"] = json!(77.0);
    tools[bars[1]]["tool"]["min_bore"] = json!(99.0);
    let mut own = tools[0].clone();
    own["id"] = json!("t-my-own");
    let missing = name_of(&tools.remove(1));
    tools.push(own);
    let dir = project
        .join(mitcad_model::cam::library::PROJECT_LIBRARY_DIR)
        .join(mitcad_model::cam::tool_library::TOOL_LIBRARIES_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{id}.json")), old.to_string()).unwrap();

    let mut doc = machined();
    let asked = json!({"query": "cam_default_tools", "library": "project", "project": folder,
                       "file": id});
    let offered = query(&doc, asked.clone())["tools"].clone();
    let offered = offered.as_array().unwrap();
    let ids: Vec<&str> = offered.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [missing.as_str(), plain.as_str(), longer.as_str()]);
    assert_eq!(offered[0]["changes"], Value::Null);
    assert_eq!(field_names(&offered[1]), [("min_bore".to_owned(), false)]);
    // Which the user changed is told.
    let changed_here: Vec<&Value> = offered.iter().map(|t| &t["edited"]).collect();
    assert_eq!(changed_here, [&json!(false), &json!(false), &json!(true)]);

    // One of them, then the rest; then only the one the user changed is
    // left, and it stays as it is until it is named.
    let add = |tools: Value| {
        let mut c = json!({"cmd": "cam_default_tools_add", "library": "project", "project": folder,
                           "file": id});
        if !tools.is_null() {
            c["tools"] = tools;
        }
        c
    };
    let done = command(&mut doc, add(json!([plain])));
    assert_eq!(
        (&done["added"], &done["changed"]),
        (&json!([]), &json!([plain]))
    );
    let done = command(&mut doc, add(Value::Null));
    assert_eq!(
        (&done["added"], &done["changed"]),
        (&json!([missing]), &json!([]))
    );
    let version = done["version"].clone();
    let left = query(&doc, asked.clone())["tools"].clone();
    assert_eq!(left.as_array().unwrap().len(), 1, "{left}");
    assert_eq!(left[0]["id"], json!(longer));
    assert_eq!(command(&mut doc, add(Value::Null))["version"], version);
    let kept = libraries(&doc, &folder)["libraries"][0]["tools"].clone();
    let kept = kept.as_array().unwrap().iter().find(|t| t["id"] == longer);
    assert_eq!(kept.unwrap()["tool"]["length"], json!(77.0));
    let done = command(&mut doc, add(json!([longer])));
    assert_eq!(done["changed"], json!([longer]));
    assert_eq!(query(&doc, asked)["tools"], json!([]));
    assert!(refused(&mut doc, add(json!([edited]))).contains("nothing new"));

    let now = libraries(&doc, &folder)["libraries"][0]["tools"].clone();
    let now = now.as_array().unwrap();
    assert_eq!(now.len(), count + 1);
    let get = |wanted: &str| now.iter().find(|t| t["id"] == wanted).unwrap();
    assert_eq!(now[0]["tool"]["name"], "Mine");
    assert_eq!(get(&edited)["tool"]["min_bore"], json!(99.0));
    assert_eq!(get("t-my-own")["tool"]["name"], "Mine");
    let shipped: Value = serde_json::from_str(shipped).unwrap();
    let as_shipped = |wanted: &str| {
        shipped["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == wanted)
            .unwrap()
            .clone()
    };
    assert_eq!(
        get(&plain)["tool"]["min_bore"],
        as_shipped(&plain)["tool"]["min_bore"]
    );
    assert_eq!(
        get(&missing)["tool"]["name"],
        as_shipped(&missing)["tool"]["name"]
    );

    // Another library has no default tools.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_put", "library": "project", "project": folder,
               "id": "shop", "name": "Shop", "new": true}),
    );
    let none = query(
        &doc,
        json!({"query": "cam_default_tools", "library": "project", "project": folder, "file": "shop"}),
    );
    assert_eq!(none["tools"], json!([]));
    remove_temp(&project);
}
