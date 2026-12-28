// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

use super::*;
use mitcad_model_testkit::temp::{remove_temp, unique_temp_dir};

fn tool(extra: Value) -> CamTool {
    let mut value = json!({
        "number": 3, "name": "10 mm flat", "shape": {"kind": "flat"}, "diameter": 10,
        "flute_length": 22, "length": 35
    });
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    serde_json::from_value(value).expect("a tool")
}

fn library_tool(version: u32, extra: Value) -> LibraryTool {
    LibraryTool {
        id: "t-abc123".to_owned(),
        version,
        tool: as_library_tool(&tool(extra)),
    }
}

/// A crib entry from version 1 of the library tool, with `extra` values and
/// `own` fields.
fn entry(own: &[&str], extra: Value) -> CamTool {
    let t = crib_entry(&library_tool(1, json!({})), CamLibrary::User, "shop", 3);
    let mut v = serde_json::to_value(&t).unwrap();
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    let mut t: CamTool = serde_json::from_value(v).unwrap();
    t.own = own.iter().map(|s| (*s).to_owned()).collect();
    t
}

#[test]
fn ids_are_new_each_time_and_well_formed() {
    let a = new_tool_id();
    let b = new_tool_id();
    assert_ne!(a, b);
    assert!(valid_tool_id(&a) && a.len() == 14, "{a}");
    assert!(!valid_tool_id("x-1") && !valid_tool_id("t-") && !valid_tool_id("t-a b"));
}

#[test]
fn a_crib_entry_names_its_library_tool() {
    let t = crib_entry(&library_tool(4, json!({})), CamLibrary::Project, "shop", 9);
    assert_eq!(t.number, 9);
    assert_eq!(
        t.source,
        Some(ToolSource {
            library: "project".into(),
            file: "shop".into(),
            tool: "t-abc123".into(),
            version: 4
        })
    );
    let (status, changes) = crib_status(&t, Some(&library_tool(4, json!({}))));
    assert_eq!((status, changes.len()), (CribStatus::UpToDate, 0));
    assert_eq!(crib_status(&t, None).0, CribStatus::LibraryToolGone);
    assert_eq!(crib_status(&tool(json!({})), None).0, CribStatus::CribOnly);
}

/// A changed library tool marks the entry; an update copies what the entry
/// does not keep, takes away what the library has not got, and leaves the
/// number and own fields.
#[test]
fn an_update_copies_all_but_the_entrys_own_fields() {
    let e = entry(
        &["length"],
        json!({"length": 40, "neck": {"diameter": 8, "length": 5}}),
    );
    let lib = library_tool(2, json!({"diameter": 12, "length": 50, "flutes": 3}));
    let (status, changes) = crib_status(&e, Some(&lib));
    assert_eq!(status, CribStatus::LibraryChanged);
    let fields: Vec<(&str, bool)> = changes.iter().map(|c| (c.field.as_str(), c.own)).collect();
    assert_eq!(
        fields,
        [
            ("diameter", false),
            ("flutes", false),
            ("neck", false),
            ("length", true)
        ]
    );
    let up = updated_entry(&e, &lib).unwrap();
    assert_eq!(
        (up.number, up.diameter, up.flutes, up.length),
        (3, 12.0, 3, 40.0)
    );
    assert_eq!(up.neck, None);
    assert_eq!(up.own, ["length"]);
    assert_eq!(up.source.as_ref().unwrap().version, 2);
    // Only own differences left: up to date.
    assert_eq!(crib_status(&up, Some(&lib)).0, CribStatus::UpToDate);
}

/// What an edit changed becomes the entry's own, unless it is the
/// library's value again; the rest keeps what it was.
#[test]
fn an_edit_makes_the_fields_it_changed_own() {
    let lib = library_tool(1, json!({}));
    let previous = entry(&["holder"], json!({"holder": "ER32"}));
    // The editor sends no source.
    let edited = tool(json!({"holder": "ER32", "length": 45}));
    let out = edited_entry(&previous, edited, Some(&lib));
    assert_eq!(out.own, ["holder", "length"]);
    assert_eq!(out.source, previous.source);
    // The stick-out typed back to the library's: no longer own.
    let mut back = out.clone();
    back.length = 35.0;
    let out = edited_entry(&out, back, Some(&lib));
    assert_eq!(out.own, ["holder"]);
    // A tool of the machine only stays one.
    let plain = edited_entry(&tool(json!({})), tool(json!({"length": 50})), None);
    assert!(plain.source.is_none() && plain.own.is_empty());
}

#[test]
fn a_field_goes_back_to_the_library() {
    let lib = library_tool(3, json!({"diameter": 12}));
    let e = entry(
        &["length", "holder"],
        json!({"length": 40, "holder": "ER32"}),
    );
    let out = entry_back_to_library(&e, &lib, "length").unwrap();
    assert_eq!(out.length, 35.0);
    assert_eq!(out.own, ["holder"]);
    // Nothing else follows the library by it.
    assert_eq!(out.diameter, 10.0);
    assert_eq!(out.holder.as_deref(), Some("ER32"));
    assert!(entry_back_to_library(&e, &lib, "number").is_err());
}

#[test]
fn own_names_only_tool_fields() {
    let mut t = tool(json!({}));
    t.own = vec!["number".into()];
    assert!(t.check().unwrap_err().contains("no tool field"));
    t.own = vec!["length".into()];
    assert!(t.check().is_ok());
}

/// A save names the version it read: one made elsewhere refuses it.
#[test]
fn a_library_file_refuses_a_save_over_another() {
    let dir = unique_temp_dir("tool-library-file");
    let tools = vec![library_tool(1, json!({}))];
    let (path, v) = write_tool_library(&dir, "shop", "Shop library", &tools, Some(0)).unwrap();
    assert_eq!(v, 1);
    assert!(
        write_tool_library(&dir, "shop", "Shop library", &tools, Some(0))
            .unwrap_err()
            .contains("exists already")
    );
    assert_eq!(
        write_tool_library(&dir, "shop", "Shop", &tools, Some(1))
            .unwrap()
            .1,
        2
    );
    let stale = write_tool_library(&dir, "shop", "Shop", &tools, Some(1)).unwrap_err();
    assert!(
        stale.contains("changed elsewhere") && stale.contains("version 2"),
        "{stale}"
    );
    let (found, problems) = read_tool_libraries(CamLibrary::User, &dir);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found[0].name, "Shop");
    assert_eq!(found[0].version, 2);
    assert_eq!(found[0].path, path);
    // Two tools of one id are refused; a lathe tool is kept.
    let twice = vec![library_tool(1, json!({})), library_tool(1, json!({}))];
    assert!(write_tool_library(&dir, "x", "X", &twice, None).is_err());
    let lathe = vec![LibraryTool {
        id: "t-1".into(),
        version: 1,
        tool: serde_json::from_value(json!({"number": 0, "shape": {"kind": "turning"},
            "diameter": 20, "flute_length": 4, "length": 30}))
        .unwrap(),
    }];
    write_tool_library(&dir, "lathe", "Lathe", &lathe, None).unwrap();
    let (found, problems) = read_tool_libraries(CamLibrary::User, &dir);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found.iter().find(|l| l.id == "lathe").unwrap().tools, lathe);
    remove_tool_library(&dir, "shop").unwrap();
    assert!(remove_tool_library(&dir, "shop").is_err());
    remove_temp(&dir);
}

/// A library tool without speeds and feeds or a holder leaves the crib's:
/// no change shown, none made by an update; one with them is followed.
#[test]
fn a_library_tool_without_machine_defaults_leaves_the_cribs() {
    let e = entry(
        &[],
        json!({"holder": "ER32", "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 300}}),
    );
    let lib = library_tool(2, json!({}));
    assert_eq!(crib_status(&e, Some(&lib)).0, CribStatus::UpToDate);
    let changed = library_tool(3, json!({"diameter": 11}));
    let up = updated_entry(&e, &changed).unwrap();
    assert_eq!(up.holder.as_deref(), Some("ER32"));
    assert!(up.cutting.is_some());
    assert_eq!(up.diameter, 11.0);
    let with = library_tool(4, json!({"holder": "BT40 ER32"}));
    let (status, changes) = crib_status(&e, Some(&with));
    assert_eq!(status, CribStatus::LibraryChanged);
    assert_eq!(changes[0].field, "holder");
}

#[test]
fn the_same_tool_in_two_cribs_makes_one_library_tool() {
    // Within a thousandth: the same tool; another diameter is not.
    let a = tool(json!({"holder": "ER32", "length": 35}));
    let b = tool(json!({"diameter": 10.0004, "holder": "ER32", "length": 40, "name": "ten"}));
    let c = tool(json!({"holder": "ER25", "name": "ten"}));
    assert_eq!(same_tool_key(&a), same_tool_key(&b));
    assert_ne!(
        same_tool_key(&a),
        same_tool_key(&tool(json!({"diameter": 10.01})))
    );
    // The name most of them have; the holder they do not share is left to
    // each crib, the first one's stick-out kept.
    let made = group_library_tool(&[&a, &b, &c]);
    assert_eq!(made.name, "ten");
    assert_eq!(made.holder, None);
    assert_eq!(made.length, 35.0);
    assert_eq!(made.number, 0);
    let shared = group_library_tool(&[&a, &b]);
    assert_eq!(shared.holder.as_deref(), Some("ER32"));
    // Linked: the values as they were, the differences its own.
    let lib = LibraryTool {
        id: "t-1".to_owned(),
        version: 1,
        tool: shared,
    };
    let linked = linked_entry(&b, &lib, CamLibrary::User, "shop");
    assert_eq!(linked.own, vec!["name", "diameter", "length"]);
    assert_eq!(linked.length, 40.0);
    assert_eq!(linked.source.as_ref().map(|s| s.tool.as_str()), Some("t-1"));
}

/// MitCad's default tool libraries: each file reads as a
/// standard library, every tool checked, ids `t-` fixed; copied into a
/// library folder once, never again once deleted, never over the user's.
#[test]
fn the_default_libraries_are_copied_once() {
    for (id, text) in DEFAULT_TOOL_LIBRARIES {
        let (_, name, tools) = parse_tool_library(text).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!name.is_empty() && tools.len() > 40, "{id}");
    }
    let folder = unique_temp_dir("default-libraries");
    let copied = install_default_tool_libraries(&folder).unwrap();
    assert_eq!(
        copied,
        [
            "mitcad-milling-metric",
            "mitcad-drills-metric",
            "mitcad-turning-metric"
        ]
    );
    let (found, problems) = read_tool_libraries(CamLibrary::User, &folder);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found.len(), 3);
    // Changed and one deleted: neither copied again.
    let milling = folder
        .join(TOOL_LIBRARIES_DIR)
        .join("mitcad-milling-metric.json");
    std::fs::write(&milling, tool_library_text("Mine", 3, &[])).unwrap();
    std::fs::remove_file(
        folder
            .join(TOOL_LIBRARIES_DIR)
            .join("mitcad-drills-metric.json"),
    )
    .unwrap();
    assert!(install_default_tool_libraries(&folder).unwrap().is_empty());
    assert_eq!(read_tool_libraries(CamLibrary::User, &folder).0.len(), 2);
    assert!(std::fs::read_to_string(&milling).unwrap().contains("Mine"));
    remove_temp(&folder);
    // A folder with a file of the same id: kept, listed.
    let folder = unique_temp_dir("default-libraries-own");
    std::fs::create_dir_all(folder.join(TOOL_LIBRARIES_DIR)).unwrap();
    std::fs::write(
        folder
            .join(TOOL_LIBRARIES_DIR)
            .join("mitcad-drills-metric.json"),
        tool_library_text("My drills", 1, &[]),
    )
    .unwrap();
    assert_eq!(
        install_default_tool_libraries(&folder).unwrap(),
        ["mitcad-milling-metric", "mitcad-turning-metric"]
    );
    remove_temp(&folder);
}

/// A lathe tool's insert and holder follow the library like its other
/// fields: into the crib, as a change, by an update, kept as its own.
#[test]
fn a_lathe_tools_insert_follows_its_library() {
    let (_, _, tools) = parse_tool_library(
        DEFAULT_TOOL_LIBRARIES
            .iter()
            .find(|(id, _)| *id == "mitcad-turning-metric")
            .unwrap()
            .1,
    )
    .unwrap();
    let get = |id: &str| tools.iter().find(|t| t.id == id).unwrap().clone();
    let mut library_tool = get("t-tn-pclnr-2525m12");
    let entry = crib_entry(&library_tool, CamLibrary::User, "x", 5);
    assert_eq!(entry.number, 5);
    assert_eq!(entry.insert, library_tool.tool.insert);
    assert!(entry.insert.is_some());
    assert_eq!(
        crib_status(&entry, Some(&library_tool)).0,
        CribStatus::UpToDate
    );
    // Another insert in the library: shown and followed.
    library_tool.tool.insert = get("t-tn-pdjnr-2525m15").tool.insert;
    library_tool.version = 2;
    let (status, changes) = crib_status(&entry, Some(&library_tool));
    assert_eq!(status, CribStatus::LibraryChanged);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].field, "insert");
    let updated = updated_entry(&entry, &library_tool).unwrap();
    assert_eq!(updated.insert, library_tool.tool.insert);
    assert_eq!(updated.number, 5);
    // Kept as the crib's own: left alone.
    let mut own = entry.clone();
    own.own = vec!["insert".to_owned()];
    assert_eq!(
        crib_status(&own, Some(&library_tool)).0,
        CribStatus::UpToDate
    );
    assert_eq!(
        updated_entry(&own, &library_tool).unwrap().insert,
        entry.insert
    );
}

/// The default lathe tools have the sizes their makers' catalogues give: the
/// smallest bore of a 12 mm threading bar, how deep a grooving holder goes,
/// the corner of a 3 mm insert. Those not found in one say so.
#[test]
fn the_default_lathe_tools_have_catalogue_sizes() {
    let text = DEFAULT_TOOL_LIBRARIES
        .iter()
        .find(|(id, _)| *id == "mitcad-turning-metric")
        .unwrap()
        .1;
    let library: serde_json::Value = serde_json::from_str(text).unwrap();
    let tools = library["tools"].as_array().unwrap();
    let get = |id: &str| &tools.iter().find(|t| t["id"] == id).unwrap()["tool"];
    let notes = |id: &str| get(id)["catalog"]["notes"].as_str().unwrap().to_string();
    for hand in ["r", "l"] {
        let bar = format!("t-tn-ithread-sn{hand}0012m11");
        assert!(notes(&bar).contains("smallest bore 15 mm"), "{bar}");
        assert!(get(&bar)["name"].as_str().unwrap().contains("min bore 15"));
        for (size, deepest, corner) in [
            ("1616-2", 14.5, 0.2),
            ("1616-3", 18.5, 0.4),
            ("2525-2", 14.5, 0.2),
            ("2525-3", 18.0, 0.4),
        ] {
            let holder = format!("t-tn-groove-{hand}-{size}");
            let tool = get(&holder);
            assert_eq!(tool["flute_length"], deepest, "{holder}");
            assert_eq!(tool["shape"]["nose_radius"], corner, "{holder}");
            assert!(!notes(&holder).contains("sizes are typical"), "{holder}");
        }
    }
    assert!(notes("t-tn-part-16-2").contains("sizes are typical"));
}

/// The user's copy of a default library with these tools.
fn copy_of(id: &str, tools: Vec<LibraryTool>) -> ToolLibrary {
    ToolLibrary {
        library: CamLibrary::User,
        id: id.to_owned(),
        name: String::new(),
        version: 1,
        path: PathBuf::new(),
        tools,
    }
}

/// A later default tool is offered in place of the copy's: a tool nobody
/// changed as such, whichever default it was copied from, and one the user
/// changed as changed.
#[test]
fn a_default_tool_the_user_changed_is_told_from_one_nobody_did() {
    // (Its stick-out changed three times, once without a later version.)
    let first = library_tool(1, json!({}));
    let second = library_tool(1, json!({"length": 40}));
    let third = library_tool(2, json!({"length": 45}));
    let now = library_tool(5, json!({"length": 50}));
    let earlier = [first.clone(), second.clone(), third.clone()];
    let edited = |have: LibraryTool| -> Option<bool> {
        let copy = copy_of("any", vec![have]);
        let found = offered(&copy, vec![now.clone()], &earlier);
        assert!(found.len() < 2 && found.iter().all(|d| d.tool == now && d.changes.is_some()));
        found.first().map(|d| d.edited)
    };
    for given in earlier.clone() {
        assert_eq!(edited(given), Some(false));
    }
    // A length of the user's own; a note; an older default's length typed
    // back in, which an edit counted up; a value changed in the file by hand.
    for (version, extra) in [
        (2, json!({"length": 37})),
        (
            3,
            json!({"length": 45, "catalog": {"notes": "the one with the chipped tooth"}}),
        ),
        (3, json!({"length": 40})),
        (1, json!({"length": 45})),
    ] {
        assert_eq!(
            edited(library_tool(version, extra.clone())),
            Some(true),
            "{extra}"
        );
    }
    // Nothing to offer: the same already, or edited past MitCad's version.
    assert_eq!(edited(library_tool(4, json!({"length": 50}))), None);
    assert_eq!(edited(library_tool(5, json!({"length": 37}))), None);
    // Not there at all: new, and nobody's change.
    let new = offered(&copy_of("any", Vec::new()), vec![now.clone()], &earlier);
    assert_eq!((new.len(), new[0].edited), (1, false));
    assert!(new[0].changes.is_none());
}

/// Every form a default tool had before is known, so a copy made by any
/// earlier MitCad is offered the newer tools as ones nobody changed.
#[test]
fn copies_of_every_earlier_default_library_count_as_unchanged() {
    let mut seen = 0;
    for (id, text) in DEFAULT_TOOL_LIBRARIES {
        let (_, _, now) = parse_tool_library(text).unwrap();
        let (_, known) = EARLIER_DEFAULT_TOOLS.iter().find(|(i, _)| i == id).unwrap();
        let earlier: Vec<LibraryTool> = serde_json::from_str(known).unwrap();
        assert_eq!(earlier_default_tools(id), earlier, "{id}");
        for old in earlier {
            check_library_tool(&old).unwrap();
            let Some(tool) = now.iter().find(|t| t.id == old.id) else {
                continue;
            };
            assert!(old.version < tool.version, "{}", old.id);
            let mut changed = old.clone();
            changed.tool.length += 1.0;
            for (have, edited) in [(old, false), (changed, true)] {
                let found = default_tools_for(&copy_of(id, vec![have.clone()]));
                let found = found.iter().find(|d| d.tool.id == have.id).unwrap();
                assert!(found.changes.is_some());
                assert_eq!(found.edited, edited, "{} {}", have.id, have.version);
            }
            seen += 1;
        }
    }
    assert!(seen >= 100, "{seen}");
}
