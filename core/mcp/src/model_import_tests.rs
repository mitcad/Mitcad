// SPDX-License-Identifier: MIT
//! `model_import` (mitcad#4405): the tool in both catalogues with its
//! schema, and the checks both servers run on a call before the file is
//! read: `..`, the formats `import_file` reads, inline data's name, its
//! base64 and its limit, and the `import_file` command a path and the same
//! bytes inline make. The imports themselves (a small STL by path and
//! inline, one mesh body in one undo step; a path outside the folders) run
//! on the real kernel: `tools/cli/mcp-test.py`
//! (`test_model_import_by_path_and_inline`) headless, `tools/ui-mcp-live.py`
//! (`check_live_import`) live. The private file of inline bytes and the
//! live plan are tested at the end (mitcad#4433).

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::catalog;
use crate::model_import::{
    IMPORT_DATA_BYTES, ImportSource, InlineFile, check_extension, import_command, import_source,
    live_plan, remove_inline_file,
};

/// A cube's two facets' worth of ASCII STL: a small file of its own.
const STL: &str = "solid cube\n facet normal 0 0 -1\n  outer loop\n   vertex 0 0 0\n   vertex 10 0 0\n   vertex 10 10 0\n  endloop\n endfacet\nendsolid cube\n";

fn base64(bytes: &[u8]) -> String {
    const SYMBOLS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().enumerate().fold(0u32, |group, (i, b)| {
            group | (u32::from(*b) << (16 - 8 * i))
        });
        for i in 0..4 {
            if i <= chunk.len() {
                text.push(char::from(SYMBOLS[((group >> (18 - 6 * i)) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

fn tool<'a>(tools: &'a [Value], name: &str) -> &'a Value {
    tools
        .iter()
        .find(|tool| tool["name"] == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

fn refused(arguments: Value) -> String {
    match import_source(&arguments) {
        Ok(source) => panic!("{arguments} was not refused: {source:?}"),
        Err(error) => error,
    }
}

#[test]
fn model_import_is_in_both_catalogues_with_its_schema() {
    let headless = catalog::tools();
    let live = catalog::live_tools();
    for (tools, required) in [(&headless, json!(["document"])), (&live, json!([]))] {
        let import = tool(tools, "model_import");
        let schema = &import["inputSchema"];
        let mut fields: Vec<&str> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "annotations",
                "data",
                "document",
                "filename",
                "name",
                "path",
                "unit_mm",
                "wrap"
            ]
        );
        assert_eq!(schema["required"], required, "{import}");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["properties"]["unit_mm"]["exclusiveMinimum"], 0);
        assert_eq!(schema["properties"]["wrap"]["type"], "boolean");
        assert_eq!(import["annotations"]["readOnlyHint"], false);
        let description = import["description"].as_str().unwrap();
        for phrase in [
            "import_file",
            "at most 4 MiB of file",
            "filename",
            ".stl",
            "One undo step",
            "Designs with their history",
        ] {
            assert!(description.contains(phrase), "{phrase:?}: {description}");
        }
    }
    // Where a path may be: the workspace, or the folders for designs.
    let path = |tools: &[Value]| {
        tool(tools, "model_import")["inputSchema"]["properties"]["path"]["description"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(path(&headless).contains("configured workspace"));
    assert!(path(&live).contains("a folder the user allows agents to use"));
    let live_import = tool(&live, "model_import")["description"].as_str().unwrap();
    assert!(live_import.contains("labeled (agent)"), "{live_import}");
    assert!(live_import.contains("a sketch is edited"), "{live_import}");
    // document_list no longer says that only boards come in.
    let listing = tool(&live, "document_list")["description"]
        .as_str()
        .unwrap();
    assert!(listing.contains("model_import"), "{listing}");
    assert!(
        !listing.contains("other than model_insert_board"),
        "{listing}"
    );
}

#[test]
fn a_path_with_dotdot_or_a_format_import_file_does_not_read_is_refused() {
    for path in [
        "../part.stl",
        "parts/../../part.stl",
        "..\\part.stl",
        "a\\..\\b.step",
    ] {
        assert!(refused(json!({"path": path})).contains("'..'"), "{path}");
    }
    for path in [
        "design.f3d",
        "part.ipt",
        "board.kicad_pcb",
        "notes",
        "part.stl/",
    ] {
        let error = refused(json!({"path": path}));
        assert!(error.contains("model_import reads STEP"), "{path}: {error}");
    }
    let error = refused(json!({"path": "design.f3d"}));
    assert!(error.contains("a .f3d file is not one of them"), "{error}");
    assert!(error.contains("Designs with their history"), "{error}");
    // Every format import_file reads, without case.
    for extension in [
        "step", "STP", "iges", "igs", "brep", "brp", "stl", "Obj", "glb", "gltf", "3mf", "serp",
        "par", "PSM", "asm",
    ] {
        let path = format!("folder/part.{extension}");
        assert_eq!(
            import_source(&json!({"path": path})),
            Ok(ImportSource::Path(path.clone()))
        );
        check_extension(&path).unwrap();
    }
}

/// The files `import_par` reads (mitcad#6766): their own command, which
/// takes an assembly's linked files from its own folder only, and no fields
/// of `import_file`'s.
#[test]
fn a_par_psm_or_asm_file_comes_in_with_its_own_command() {
    for name in ["plate.par", "folder/tray.PSM", "folder/rig.asm"] {
        assert_eq!(
            import_command(name, &json!({"path": name})),
            json!({"cmd": "import_par", "path": name, "own_folder": true})
        );
        let plan = live_plan(&json!({"path": name})).unwrap();
        assert_eq!(plan["path"], name);
        assert_eq!(
            plan["command"],
            json!({"cmd": "import_par", "own_folder": true})
        );
        for (field, value) in [
            ("name", json!("Plate")),
            ("unit_mm", json!(25.4)),
            ("wrap", json!(true)),
            ("annotations", json!(false)),
        ] {
            let mut call = json!({"path": name});
            call[field] = value;
            let error = refused(call);
            assert!(error.contains(field), "{error}");
            assert!(error.contains("their own names and unit"), "{error}");
        }
    }
}

#[test]
fn path_and_data_go_alone_and_data_needs_a_plain_filename() {
    let data = base64(STL.as_bytes());
    assert!(
        refused(json!({"path": "a.stl", "data": data, "filename": "a.stl"})).contains("not both")
    );
    assert!(refused(json!({})).contains("path, or its bytes in data"));
    assert!(refused(json!({"path": "a.stl", "filename": "a.stl"})).contains("goes with data"));
    assert!(refused(json!({"data": data})).contains("data needs filename"));
    assert!(refused(json!({"path": ""})).contains("path is empty"));
    assert!(refused(json!({"path": 3})).contains("path must be a string"));
    for name in [
        "../part.stl",
        "parts/part.stl",
        "parts\\part.stl",
        "c:part.stl",
        ".stl",
        "part.stl.",
        " part.stl",
        "NUL.stl",
        "com1.stl",
        "Lpt9.stl",
        "part\u{7}.stl",
        "part?.stl",
    ] {
        let error = refused(json!({"data": data, "filename": name}));
        assert!(error.contains("plain file name"), "{name}: {error}");
    }
    for name in ["part.f3d", "part"] {
        let error = refused(json!({"data": data, "filename": name}));
        assert!(error.contains("model_import reads STEP"), "{name}: {error}");
    }
    // Names that are plain are taken as they are.
    for name in [
        "Ramp part (v2).STL",
        "console.stl",
        "com10.stl",
        "café part.obj",
    ] {
        match import_source(&json!({"data": data, "filename": name})) {
            Ok(ImportSource::Data { filename, .. }) => assert_eq!(filename, name),
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn inline_data_is_base64_of_at_most_4_mib() {
    // Line breaks and URL-safe symbols are read; padding is optional.
    let bytes: Vec<u8> = (0..=255).collect();
    let text = base64(&bytes);
    let broken: String = text
        .as_bytes()
        .chunks(76)
        .map(|line| String::from_utf8_lossy(line).into_owned())
        .collect::<Vec<_>>()
        .join("\r\n");
    for data in [
        text.clone(),
        broken,
        text.replace('+', "-").replace('/', "_"),
        text.trim_end_matches('=').to_owned(),
    ] {
        match import_source(&json!({"data": data, "filename": "bytes.stl"})) {
            Ok(ImportSource::Data { bytes: read, .. }) => assert_eq!(read, bytes),
            other => panic!("{other:?}"),
        }
    }
    for data in ["not base64!", "QUJD=RA==", "QUJDR"] {
        let error = refused(json!({"data": data, "filename": "a.stl"}));
        assert!(
            error.contains("not the file's bytes in base64"),
            "{data}: {error}"
        );
    }
    assert!(refused(json!({"data": "====", "filename": "a.stl"})).contains("no bytes"));
    // The limit itself is taken, a byte more is refused in words before
    // it is decoded.
    let at_limit = "AAAA".repeat(IMPORT_DATA_BYTES / 3) + "AA==";
    match import_source(&json!({"data": at_limit, "filename": "big.stl"})) {
        Ok(ImportSource::Data { bytes, .. }) => assert_eq!(bytes.len(), IMPORT_DATA_BYTES),
        other => panic!("{:?}", other.map(|_| ())),
    }
    let over = "AAAA".repeat(IMPORT_DATA_BYTES / 3 + 1);
    let error = refused(json!({"data": over, "filename": "big.stl"}));
    assert!(
        error.contains("at most 4 MiB can be sent inline"),
        "{error}"
    );
    assert!(error.contains("give its path instead"), "{error}");
    // The base64 of the limit fits a request within the transport's limit.
    assert!(4 * IMPORT_DATA_BYTES.div_ceil(3) + 4096 < crate::MAX_FRAME_BYTES);
}

#[test]
fn a_path_and_the_same_bytes_inline_make_the_same_import() {
    let arguments = json!({"document": "d", "path": "parts/ramp.stl", "name": "Ramp",
                           "unit_mm": 25.4, "wrap": true});
    let ImportSource::Path(path) = import_source(&arguments).unwrap() else {
        panic!("not a path");
    };
    let by_path = import_command(&path, &arguments);
    assert_eq!(
        by_path,
        json!({"cmd": "import_file", "path": "parts/ramp.stl", "name": "Ramp",
               "unit_mm": 25.4, "wrap": true})
    );
    // Inline, the server's private file has the name given, so the
    // feature's source and the undo step are the same.
    let inline = json!({"document": "d", "data": base64(STL.as_bytes()), "filename": "ramp.stl",
                        "name": "Ramp", "unit_mm": 25.4, "wrap": true});
    let ImportSource::Data { filename, bytes } = import_source(&inline).unwrap() else {
        panic!("not data");
    };
    assert_eq!(
        (filename.as_str(), bytes.as_slice()),
        ("ramp.stl", STL.as_bytes())
    );
    let private = format!("/private/folder/{filename}");
    let mut by_data = import_command(&private, &inline);
    by_data["path"] = json!("parts/ramp.stl");
    assert_eq!(by_data, by_path);
    // Left out or null: import_file's defaults; nothing else is passed on.
    assert_eq!(
        import_command(
            "a.stl",
            &json!({"path": "a.stl", "wrap": null, "data": null})
        ),
        json!({"cmd": "import_file", "path": "a.stl"})
    );
}

/// The live plan of inline bytes (mitcad#4405; here since mitcad#4433, the
/// bridges' crate has no test binary): the bytes in a private file named as
/// sent, in a new folder only this user can read, which the import reads
/// and `remove_inline_file` removes after; no other path is removed.
#[test]
fn inline_bytes_are_a_private_file_named_as_sent_and_removed_after() {
    let plan = live_plan(&json!({"data": base64(b"solid a\nendsolid a\n"),
                                 "filename": "ramp part.stl", "unit_mm": 2}))
    .unwrap();
    let temporary = PathBuf::from(plan["temporary"].as_str().unwrap());
    assert_eq!(temporary.file_name().unwrap(), "ramp part.stl");
    assert_eq!(fs::read(&temporary).unwrap(), b"solid a\nendsolid a\n");
    assert_eq!(plan["filename"], "ramp part.stl");
    assert_eq!(plan["command"]["cmd"], "import_file");
    assert_eq!(plan["command"]["path"], plan["temporary"]);
    assert_eq!(plan["command"]["unit_mm"], 2);
    let folder = temporary.parent().unwrap().to_owned();
    assert_eq!(folder.parent(), Some(std::env::temp_dir().as_path()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&temporary).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    // Another path is not removed: a file in the folder for temporary
    // files itself, and one in a folder of the private folders' name that
    // is not directly in it.
    let other = folder.with_file_name(format!("mitcad-other-file-{}.stl", std::process::id()));
    fs::write(&other, b"x").unwrap();
    remove_inline_file(&other);
    assert!(other.exists());
    let _ = fs::remove_file(&other);
    let outer = folder.with_file_name(format!("mitcad-mcp-other-{}", std::process::id()));
    let nested = outer.join("mitcad-mcp-import-nested").join("ramp part.stl");
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    fs::write(&nested, b"x").unwrap();
    remove_inline_file(&nested);
    assert!(nested.exists());
    let _ = fs::remove_dir_all(&outer);
    // The plan's file and its folder go after the import.
    remove_inline_file(&temporary);
    assert!(!temporary.exists() && !folder.exists());
    // A dropped inline file goes with its folder; a second one of the same
    // name gets a folder of its own.
    let inline = InlineFile::write("a.stl", b"solid a\n").unwrap();
    let again = InlineFile::write("a.stl", b"solid b\n").unwrap();
    assert_ne!(inline.path(), again.path());
    let file = inline.path().to_owned();
    assert!(file.exists());
    drop(inline);
    assert!(!file.exists() && !file.parent().unwrap().exists());
    assert_eq!(fs::read(again.path()).unwrap(), b"solid b\n");
    // A kept file stays until it is removed.
    let kept = again.keep();
    assert!(kept.exists());
    remove_inline_file(&kept);
    assert!(!kept.exists() && !kept.parent().unwrap().exists());
}

/// The live plan of a path: the path as given with the formats, which the
/// application checks against its folders for designs, and the command
/// without its path; a refused call writes nothing.
#[test]
fn a_path_is_left_to_the_application_with_the_formats() {
    let plan =
        live_plan(&json!({"path": "parts/ramp.stl", "wrap": false, "name": "Ramp"})).unwrap();
    assert_eq!(plan["path"], "parts/ramp.stl");
    assert!(
        plan["extensions"]
            .as_array()
            .unwrap()
            .contains(&json!("stl"))
    );
    assert_eq!(
        plan["command"],
        json!({"cmd": "import_file", "wrap": false, "name": "Ramp"})
    );
    assert!(plan.get("temporary").is_none());
    let refused = live_plan(&json!({"path": "../ramp.stl"})).unwrap_err();
    assert!(refused.contains("'..'"), "{refused}");
    let refused = live_plan(&json!({"data": "not base64!", "filename": "a.stl"})).unwrap_err();
    assert!(refused.contains("base64"), "{refused}");
}

/// A STEP file's annotations stay out when asked (mitcad#7236).
#[test]
fn a_step_files_annotations_are_passed_on() {
    let arguments = json!({"path": "part.step", "annotations": false});
    assert_eq!(
        import_command("part.step", &arguments),
        json!({"cmd": "import_file", "path": "part.step", "annotations": false})
    );
}
