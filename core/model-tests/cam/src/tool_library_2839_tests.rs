// SPDX-License-Identifier: MIT
//! Machines and Tools…' libraries edited in place and its tool tables
//! (mitcad#2839, GitHub mitcad/Mitcad#902): a library's machine edited
//! without a design while the designs that copied it keep their own tools
//! and zones; bulk changes of a design's machines as one undo step, the
//! operations following a renumbered tool and a renumber refused that
//! would hand an operation another cutter; the operations a machine's
//! tools have; tools placed clear of the numbers operations wait for; a
//! machine file and a tools file read back, and the spreadsheet's values
//! as the tool list has them.

use serde_json::{Value, json};

use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use super::{block, command, machined, query, refused, router};

fn tool_numbers(machine: &Value) -> Vec<u64> {
    machine["tools"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["number"].as_u64().unwrap())
        .collect()
}

fn design_machine(
    doc: &mitcad_model::Document<mitcad_model::testing::MockKernel>,
    id: &str,
) -> Value {
    query(doc, json!({"query": "cam_machines"}))["machines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == json!(id))
        .cloned()
        .unwrap_or(Value::Null)
}

fn op_tools(doc: &mitcad_model::Document<mitcad_model::testing::MockKernel>) -> Vec<u64> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| op["tool"].as_u64().unwrap())
        .collect()
}

/// The machine as `cam_machine_put` takes it (without `used_by`).
fn put_form(mut machine: Value) -> Value {
    machine.as_object_mut().unwrap().remove("used_by");
    machine
}

#[test]
fn a_library_is_edited_in_place_and_designs_keep_their_copies() {
    let project = unique_temp_dir("cam-library-2839");
    let folder = project.display().to_string();
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": folder}),
    );
    // A second design copies the library's machine.
    let mut other = block();
    command(
        &mut other,
        json!({"cmd": "cam_machine_from_library", "library": "project", "id": "router",
               "project": folder}),
    );
    assert_eq!(tool_numbers(&design_machine(&other, "router")), [1, 2]);

    // A tool put into the library with units: a new version of its file.
    let put = command(
        &mut doc,
        json!({"cmd": "cam_library_tool_put", "library": "project", "project": folder,
               "machine": "router",
               "tool": {"number": 7, "name": "1/4 flat", "shape": {"kind": "flat"},
                        "diameter": "0.25 in", "flute_length": "10 mm", "length": 20}}),
    );
    assert_eq!(put["version"], json!(2));
    assert_eq!(put["tool"]["diameter"], json!(6.35));
    // The whole machine written with a keep-out zone: version 3.
    let mut machine = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "project", "project": folder,
               "id": "router"}),
    );
    assert_eq!(machine["version"], json!(2));
    assert_eq!(tool_numbers(&machine["machine"]), [1, 2, 7]);
    machine["machine"]["machine"]["zones"] =
        json!([{"name": "Clamp", "bounds": {"min": [0, 0, -120], "max": [40, 40, 0]}}]);
    let written = command(
        &mut doc,
        json!({"cmd": "cam_library_put", "library": "project", "project": folder,
               "machine": machine["machine"]}),
    );
    assert_eq!(written["version"], json!(3));
    // Read again: the edits persist.
    let again = query(
        &doc,
        json!({"query": "cam_library_machine", "library": "project", "project": folder,
               "id": "router"}),
    );
    assert_eq!(again["version"], json!(3));
    assert_eq!(tool_numbers(&again["machine"]), [1, 2, 7]);
    assert_eq!(
        again["machine"]["machine"]["zones"][0]["name"],
        json!("Clamp")
    );

    // The designs keep their own tools and zones.
    for design in [&doc, &other] {
        let kept = design_machine(design, "router");
        assert_eq!(tool_numbers(&kept), [1, 2]);
        assert_eq!(kept["machine"]["zones"], json!([]));
    }

    // An import that must not replace the entry is refused in words.
    let replaced = refused(
        &mut doc,
        json!({"cmd": "cam_library_put", "library": "project", "project": folder,
               "machine": again["machine"], "new": true}),
    );
    assert!(
        replaced.contains("replace it or add it as a copy"),
        "{replaced}"
    );
    // A lathe tool is refused on the milling machine.
    let lathe_tool = refused(
        &mut doc,
        json!({"cmd": "cam_library_tool_put", "library": "project", "project": folder,
               "machine": "router",
               "tool": {"number": 8, "shape": {"kind": "turning", "nose_radius": 0.4},
                        "diameter": 20, "flute_length": 3, "length": 30}}),
    );
    assert!(lathe_tool.contains("milling tools only"), "{lathe_tool}");
    let deleted = command(
        &mut doc,
        json!({"cmd": "cam_library_tool_delete", "library": "project", "project": folder,
               "machine": "router", "number": 7}),
    );
    assert_eq!(deleted["version"], json!(4));
    let gone = refused(
        &mut doc,
        json!({"cmd": "cam_library_tool_delete", "library": "project", "project": folder,
               "machine": "router", "number": 7}),
    );
    assert!(gone.contains("no tool 7"), "{gone}");

    // The library's machine taken out: the copies stay.
    command(
        &mut doc,
        json!({"cmd": "cam_library_delete", "library": "project", "project": folder,
               "id": "router"}),
    );
    let library = query(&doc, json!({"query": "cam_library", "project": folder}));
    assert!(
        !library["machines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["library"] == json!("project")),
        "{library}"
    );
    assert_eq!(tool_numbers(&design_machine(&other, "router")), [1, 2]);
    remove_temp(&project);
}

#[test]
fn bulk_changes_are_one_step_and_operations_keep_their_cutters() {
    let mut doc = machined();
    assert_eq!(op_tools(&doc), [1, 1, 1, 2]);
    let mut second = router();
    second["id"] = json!("router-2");
    second["tools"]["tools"] = json!([]);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": second}),
    );

    // Renumbered together: T1 to 5 and T2 to 1; the operations follow.
    let mut renumbered = put_form(design_machine(&doc, "router"));
    renumbered["tools"]["tools"][0]["number"] = json!(5);
    renumbered["tools"]["tools"][1]["number"] = json!(1);
    command(
        &mut doc,
        json!({"cmd": "cam_machines_put", "machines": [renumbered],
               "renumbered": [{"machine": "router", "from": 1, "to": 5},
                              {"machine": "router", "from": 2, "to": 1}]}),
    );
    assert_eq!(op_tools(&doc), [5, 5, 5, 1]);
    let tools = design_machine(&doc, "router");
    assert_eq!(tool_numbers(&tools), [1, 5]);
    assert_eq!(tools["tools"]["tools"][0]["shape"]["kind"], json!("drill"));
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        json!("Set CAM Machines")
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(op_tools(&doc), [1, 1, 1, 2]);
    assert_eq!(tool_numbers(&design_machine(&doc, "router")), [1, 2]);

    // The drill moved to the second machine: both in one step.
    let mut from = put_form(design_machine(&doc, "router"));
    let drill = from["tools"]["tools"][1].clone();
    let flat_tool = from["tools"]["tools"][0].clone();
    from["tools"]["tools"] = json!([flat_tool]);
    let mut to = put_form(design_machine(&doc, "router-2"));
    to["tools"]["tools"] = json!([drill]);
    command(
        &mut doc,
        json!({"cmd": "cam_machines_put", "machines": [to, from]}),
    );
    assert_eq!(tool_numbers(&design_machine(&doc, "router")), [1]);
    assert_eq!(tool_numbers(&design_machine(&doc, "router-2")), [2]);
    // The drilling has no tool now, and says so.
    let uses = query(&doc, json!({"query": "cam_tool_uses", "machine": "router"}));
    assert_eq!(uses["missing"], json!([2]));
    let used: Vec<(u64, bool)> = uses["uses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            (
                u["tool"].as_u64().unwrap(),
                u["has_tool"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(used, [(1, true), (1, true), (1, true), (2, false)]);
    assert_eq!(uses["uses"][3]["setup"], json!(1));
    assert_eq!(uses["uses"][3]["role"], json!("tool"));

    // A renumber onto the number the drilling waits for is refused: it
    // would cut with the end mill. Nothing changes.
    let mut onto = put_form(design_machine(&doc, "router"));
    onto["tools"]["tools"][0]["number"] = json!(2);
    let silent = refused(
        &mut doc,
        json!({"cmd": "cam_machines_put", "machines": [onto],
               "renumbered": [{"machine": "router", "from": 1, "to": 2}]}),
    );
    assert!(silent.contains("would then cut with that tool"), "{silent}");
    assert_eq!(op_tools(&doc), [1, 1, 1, 2]);
    assert_eq!(tool_numbers(&design_machine(&doc, "router")), [1]);
    // Asked first (`take_waiting`), the drilling takes the end mill.
    command(
        &mut doc,
        json!({"cmd": "cam_machines_put", "machines": [onto],
               "renumbered": [{"machine": "router", "from": 1, "to": 2}], "take_waiting": [2]}),
    );
    assert_eq!(op_tools(&doc), [2, 2, 2, 2]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(op_tools(&doc), [1, 1, 1, 2]);

    // Tools placed on the machine never take the waited-for number.
    let mut flat = design_machine(&doc, "router")["tools"]["tools"][0].clone();
    flat["number"] = json!(1);
    let placed = query(
        &doc,
        json!({"query": "cam_tools_place", "machine": put_form(design_machine(&doc, "router")),
               "tools": [flat.clone(), flat], "reserved": uses["missing"]}),
    );
    assert_eq!(
        placed["placed"],
        json!([{"from": 1, "to": 3, "name": "6 mm flat end mill"},
               {"from": 1, "to": 4, "name": "6 mm flat end mill"}])
    );
    assert_eq!(tool_numbers(&placed["machine"]), [1, 3, 4]);
    // The query keeps nothing.
    assert_eq!(tool_numbers(&design_machine(&doc, "router")), [1]);

    // Undo takes the move back as one step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(tool_numbers(&design_machine(&doc, "router")), [1, 2]);
    assert!(
        design_machine(&doc, "router-2")["tools"]["tools"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn machine_and_tool_files_round_trip_and_the_spreadsheet_agrees() {
    let dir = unique_temp_dir("cam-tool-files-2839");
    let doc = machined();
    let machine = put_form(design_machine(&doc, "router"));

    let exported = query(
        &doc,
        json!({"query": "cam_tools_export", "machine": machine, "format": "machine"}),
    );
    let path = dir.join("backup.json");
    std::fs::write(&path, exported["text"].as_str().unwrap()).unwrap();
    let read = query(
        &doc,
        json!({"query": "cam_tools_read", "path": path.display().to_string()}),
    );
    assert_eq!(read["kind"], json!("machine"));
    assert_eq!(read["machine"]["id"], json!("router"));
    assert_eq!(read["machine"]["machine"], machine["machine"]);
    assert_eq!(read["machine"]["tools"], machine["tools"]);

    let exported = query(
        &doc,
        json!({"query": "cam_tools_export", "machine": machine, "numbers": [2],
               "format": "tools"}),
    );
    let path = dir.join("drill.json");
    std::fs::write(&path, exported["text"].as_str().unwrap()).unwrap();
    let read = query(
        &doc,
        json!({"query": "cam_tools_read", "path": path.display().to_string()}),
    );
    assert_eq!(read["kind"], json!("tools"));
    assert_eq!(read["tools"], json!([machine["tools"]["tools"][1]]));

    // The spreadsheet's values are the tool list's, in the units its
    // headings name.
    let csv = query(
        &doc,
        json!({"query": "cam_tools_export", "machine": machine, "format": "csv"}),
    );
    let text = csv["text"].as_str().unwrap();
    let rows: Vec<Vec<&str>> = text
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| l.split(',').collect())
        .collect();
    let headings = &rows[0];
    let column = |name: &str| headings.iter().position(|h| *h == name).unwrap();
    for (row, tool) in rows[1..]
        .iter()
        .zip(machine["tools"]["tools"].as_array().unwrap())
    {
        let value = |name: &str| row[column(name)].parse::<f64>().unwrap();
        assert_eq!(value("Number"), tool["number"].as_f64().unwrap());
        assert_eq!(value("Diameter (mm)"), tool["diameter"].as_f64().unwrap());
        assert_eq!(
            value("Flute Length (mm)"),
            tool["flute_length"].as_f64().unwrap()
        );
        assert_eq!(value("Stick-Out (mm)"), tool["length"].as_f64().unwrap());
        assert_eq!(
            value("Spindle Speed (rpm)"),
            tool["cutting"]["spindle_rpm"].as_f64().unwrap()
        );
        assert_eq!(
            value("Feed (mm/min)"),
            tool["cutting"]["feed"].as_f64().unwrap()
        );
        assert_eq!(
            value("Plunge Feed (mm/min)"),
            tool["cutting"]["plunge_feed"].as_f64().unwrap()
        );
    }
    assert_eq!(rows.len(), 3);

    let unknown = doc
        .query(&json!({"query": "cam_tools_read", "path": dir.join("none.json").display().to_string()}).to_string())
        .unwrap_err()
        .to_string();
    assert!(unknown.contains("The file cannot be read."), "{unknown}");
    remove_temp(&dir);
}
