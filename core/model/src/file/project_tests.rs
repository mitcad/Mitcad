// SPDX-License-Identifier: MIT
//! Design files of version 3 and the B-rep store (P12a), with the mock
//! kernel.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::FeatureStatus;
use crate::features::Brep;
use crate::ids::FeatureUid;
use crate::test_support::{block, def};
use crate::testing::MockKernel;

fn brep(data: &str) -> Value {
    serde_json::to_value(Brep::new(data.as_bytes().to_vec())).unwrap()
}

/// The block with two base features: Base1 with two bodies of the same
/// data, Base2 with another.
fn with_bases() -> Document<MockKernel> {
    let mut b = block();
    for definition in [
        json!({"type": "base", "bodies": [
            {"name": "Left", "brep": brep("6 bolt")},
            {"name": "Right", "brep": brep("6 bolt")}]}),
        json!({"type": "base", "bodies": [{"brep": brep("4 wedge")}], "source": "wedge.step"}),
    ] {
        b.doc.add_feature(&def(definition), None).unwrap();
    }
    b.doc
}

/// The bodies with what made them, after a recompute.
fn bodies(doc: &mut Document<MockKernel>) -> Vec<(String, String, String)> {
    doc.recompute();
    doc.bodies()
        .into_iter()
        .map(|b| (b.uid.to_string(), b.name, b.shape.history.clone()))
        .collect()
}

fn value(json: &str) -> Value {
    serde_json::from_str(json).unwrap()
}

/// A fresh folder in the temporary directory.
fn scratch(name: &str) -> PathBuf {
    crate::testing::unique_temp_dir(&format!("p12a-{name}"))
}

/// The files under `dir`, relative and sorted.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                out.push(relative.replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn version_3_refers_to_the_store_and_round_trips() {
    let mut doc = with_bases();
    let expected = bodies(&mut doc);
    let single = doc.to_json();
    assert_eq!(value(&single)["version"], 2);

    let store = MemoryStore::new();
    let v3 = doc.to_project_json(&store).unwrap();
    let file = value(&v3);
    assert_eq!(file["version"], 3);
    // The same data is stored once.
    assert_eq!(store.len(), 2);
    let bolt = Sha256::of(b"6 bolt");
    let left = &file["features"][2]["bodies"][0]["brep"];
    assert_eq!(
        *left,
        json!({"format": "occt", "compression": "zlib", "size": 6, "sha256": bolt.to_string()})
    );
    assert_eq!(file["features"][2]["bodies"][1]["brep"], *left);
    assert!(!v3.contains("\"data\""));
    // Apart from the B-rep data and the version, the files are the same.
    let mut without = value(&single);
    for (i, j) in [(2, 0), (2, 1), (3, 0)] {
        without["features"][i]["bodies"][j]["brep"] =
            file["features"][i]["bodies"][j]["brep"].clone();
    }
    without["version"] = json!(3);
    assert_eq!(without, file);

    // Saving again writes no B-rep file.
    assert_eq!(doc.to_project_json(&store).unwrap(), v3);
    assert_eq!(store.writes(), 2);

    // Read back: the same bodies, and the single file is the same text.
    let mut back = Document::from_json_in(&v3, &store, MockKernel::default()).unwrap();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    assert_eq!(bodies(&mut back), expected);
    assert_eq!(back.to_json(), single);
    // Bodies with the same data share it.
    let FeatureDef::Base(base) = &back.state().features[2].def else {
        panic!("a base feature");
    };
    assert!(std::ptr::eq(
        base.bodies[0].brep.data().unwrap(),
        base.bodies[1].brep.data().unwrap()
    ));
}

#[test]
fn documents_without_base_features_are_the_same_in_both_versions() {
    let b = block();
    let store = MemoryStore::new();
    assert_eq!(b.doc.to_project_json(&store).unwrap(), b.doc.to_json());
    assert!(store.is_empty());
    assert_eq!(value(&b.doc.to_json())["version"], 2);
}

#[test]
fn missing_and_damaged_data_fail_the_base_feature() {
    let doc = with_bases();
    let store = MemoryStore::new();
    let v3 = doc.to_project_json(&store).unwrap();
    let bolt = Sha256::of(b"6 bolt");
    let wedge = Sha256::of(b"4 wedge");
    store.remove(&bolt);
    store.replace(wedge, Brep::new(b"4 wedgf".to_vec()).stored().unwrap());

    let mut back = Document::from_json_in(&v3, &store, MockKernel::default()).unwrap();
    assert_eq!(
        back.load_warnings(),
        [
            format!(
                "features[2] (Base1): bodies[0]: its B-rep data {bolt} is missing from the \
                 project store (.mitcad/brep)"
            ),
            format!(
                "features[3] (Base2): bodies[0]: the file {} is damaged: its data has the \
                 SHA-256 {}",
                brep_path(&wedge),
                Sha256::of(b"4 wedgf")
            ),
        ]
    );
    back.recompute();
    assert_eq!(
        back.status(FeatureUid(3)),
        Some(&FeatureStatus::failed(format!(
            "body 0: its B-rep data {bolt} is missing from the project store (.mitcad/brep)"
        )))
    );
    assert!(matches!(
        back.status(FeatureUid(4)),
        Some(FeatureStatus::Failed(_))
    ));
    // The block before them is fine.
    assert_eq!(back.status(FeatureUid(2)), Some(&FeatureStatus::Ok));

    // Saved again, a missing reference stays one, also in a single file,
    // which is then version 3.
    let single = back.to_json();
    assert_eq!(value(&single)["version"], 3);
    assert_eq!(
        value(&single)["features"][2]["bodies"][0]["brep"]["sha256"],
        bolt.to_string()
    );
    // Without a store at all, the references stay too.
    let plain = Document::from_json(&v3, MockKernel::default()).unwrap();
    assert!(plain.load_warnings().is_empty());
    assert_eq!(plain.to_json(), v3);
}

#[cfg(unix)]
#[test]
fn atomic_replace_preserves_private_and_group_writable_modes() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let root = scratch("permissions");
    let path = root.join("design.mitcad");
    write_atomically(&path, b"new design").unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);

    for mode in [0o600, 0o660] {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        write_atomically(&path, b"saved").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            mode
        );
        assert_eq!(fs::read(&path).unwrap(), b"saved");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn atomic_write_leaves_an_existing_temporary_entry_alone() {
    use std::fs;
    use std::sync::atomic::AtomicU64;

    let root = scratch("temporary-entry");
    let path = root.join("design.mitcad");
    let occupied = root.join(format!(".design.mitcad.{}.0.tmp", std::process::id()));
    fs::write(&occupied, b"original").unwrap();
    project::write_atomically_numbered(&path, b"saved", &AtomicU64::new(0)).unwrap();
    assert_eq!(fs::read(&occupied).unwrap(), b"original");
    assert_eq!(fs::read(&path).unwrap(), b"saved");

    // A failed replacement cleans up only the temporary file it created.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(project::write_atomically_numbered(&path, b"failed", &AtomicU64::new(0)).is_err());
    assert_eq!(fs::read(&occupied).unwrap(), b"original");
    assert!(
        !root
            .join(format!(".design.mitcad.{}.1.tmp", std::process::id()))
            .exists()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn newer_versions_are_refused() {
    let doc = with_bases();
    let v3 = doc.to_project_json(&MemoryStore::new()).unwrap();
    let v4 = v3.replace("\"version\": 3", "\"version\": 4");
    let error = Document::from_json(&v4, MockKernel::default())
        .err()
        .expect("refused")
        .to_string();
    assert!(
        error.contains("version 4, newer than this MitCad can read (version 3)"),
        "{error}"
    );
}

#[test]
fn saving_in_and_outside_a_project() {
    let dir = scratch("save");
    let doc = with_bases();
    let expected = bodies(&mut with_bases());

    // Outside a project: one file, version 2, nothing else written.
    let outside = dir.join("outside.mitcad");
    let text = doc.save_file(&outside, FileFormat::Auto).unwrap();
    assert_eq!(text, doc.to_json());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), text);
    assert_eq!(files(&dir), ["outside.mitcad"]);
    let error = doc
        .save_file(&outside, FileFormat::Project)
        .unwrap_err()
        .to_string();
    assert!(error.contains("is not in a MitCad project"), "{error}");

    // In a project (a sub-folder of it): version 3 and the store.
    let root = dir.join("project");
    let (project, written) = Project::init(&root).unwrap();
    assert_eq!(
        written,
        [".mitcad/project.json", ".gitattributes", ".gitignore"]
    );
    let path = root.join("parts").join("bracket.mitcad");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert_eq!(Project::find(&path), Some(project.clone()));
    let text = doc.save_file(&path, FileFormat::Auto).unwrap();
    assert_eq!(value(&text)["version"], 3);
    let bolt = brep_path(&Sha256::of(b"6 bolt"));
    let wedge = brep_path(&Sha256::of(b"4 wedge"));
    let mut expected_files = vec![
        ".gitattributes".to_owned(),
        ".gitignore".to_owned(),
        ".mitcad/project.json".to_owned(),
        bolt.clone(),
        wedge.clone(),
        "parts/bracket.mitcad".to_owned(),
    ];
    expected_files.sort();
    assert_eq!(files(&root), expected_files);
    assert!(bolt.starts_with(".mitcad/brep/") && bolt.ends_with(".brep.zlib"));
    // A single copy in the project: version 2.
    let copy = root.join("copy.mitcad");
    assert_eq!(
        doc.save_file(&copy, FileFormat::Single).unwrap(),
        doc.to_json()
    );

    // Opened, from the project's store.
    let mut back = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    assert_eq!(bodies(&mut back), expected);
    // Moved out of the project, the data is not found.
    let moved = dir.join("moved.mitcad");
    std::fs::copy(&path, &moved).unwrap();
    let lost = Document::load_design(&moved, MockKernel::default()).unwrap();
    assert!(
        lost.load_warnings()[0].contains("is not in a MitCad project"),
        "{:?}",
        lost.load_warnings()
    );
    // Converted back to a single file, it opens anywhere.
    back.save_file(&moved, FileFormat::Single).unwrap();
    let mut single = Document::load_design(&moved, MockKernel::default()).unwrap();
    assert_eq!(bodies(&mut single), expected);
    assert_eq!(single.to_json(), doc.to_json());
    // No temporary files are left.
    assert!(!files(&dir).iter().any(|f| f.ends_with(".tmp")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn init_keeps_what_is_there() {
    let dir = scratch("init");
    std::fs::write(dir.join(".gitignore"), "build/\n.mitcad/cache/").unwrap();
    let (project, written) = Project::init(&dir).unwrap();
    assert_eq!(
        written,
        [".mitcad/project.json", ".gitattributes", ".gitignore"]
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
        "build/\n.mitcad/cache/\n.mitcad/local/\n.*.tmp\n*.points/\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitattributes")).unwrap(),
        GITATTRIBUTES
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(PROJECT_MARKER)).unwrap(),
        "{\"format\": \"mitcad-project\", \"version\": 1}\n"
    );
    // Again: nothing to do.
    let (again, written) = Project::init(&dir).unwrap();
    assert_eq!(again, project);
    assert!(written.is_empty());
    assert_eq!(Project::open(&dir), Some(project.clone()));
    assert_eq!(
        project.store().dir(),
        project.root().join(".mitcad").join("brep")
    );
    assert_eq!(Project::open(&dir.join(".mitcad")), None);
    // Paths with `..` are folded before walking up.
    let dotted = dir.join("sub").join("..").join("a.mitcad");
    assert_eq!(Project::find(&dotted), Some(project.clone()));
    assert_eq!(
        project.local_state_path(&dotted),
        project.local_state_path(&dir.join("a.mitcad"))
    );
    assert!(Project::find(&dir.join("..").join("a.mitcad")).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project made before design files were merged as whole files (P12
/// remote) gets `merge=binary` in place of its older line; the user's own
/// lines stay.
#[test]
fn init_brings_older_attributes_up_to_date() {
    let dir = scratch("attributes");
    let older = "\
# MitCad project files are text with LF line ends on every platform.
*.mitcad   text eol=lf
*.png binary
# B-rep data of base features: content-addressed, never changed.
.mitcad/brep/** binary
";
    std::fs::write(dir.join(".gitattributes"), older).unwrap();
    std::fs::create_dir_all(dir.join(".mitcad")).unwrap();
    std::fs::write(dir.join(PROJECT_MARKER), "{}").unwrap();
    std::fs::write(dir.join(".gitignore"), GITIGNORE).unwrap();
    let (_, written) = Project::init(&dir).unwrap();
    assert_eq!(written, [".gitattributes"]);
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitattributes")).unwrap(),
        older.replace(
            "*.mitcad   text eol=lf",
            "*.mitcad text eol=lf merge=binary"
        ) + ".mitcad/drafting/** binary\n"
    );
    let (_, written) = Project::init(&dir).unwrap();
    assert!(written.is_empty());
    // A line of the user's for the same pattern with other attributes stays.
    std::fs::write(dir.join(".gitattributes"), "*.mitcad diff=mitcad\n").unwrap();
    Project::init(&dir).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitattributes")).unwrap(),
        "*.mitcad diff=mitcad\n*.mitcad text eol=lf merge=binary\n.mitcad/brep/** binary\n\
         .mitcad/drafting/** binary\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_folder_store_writes_a_file_once() {
    let dir = scratch("store");
    let store = FsStore::new(dir.join("brep"));
    let sha = Sha256::of(b"data");
    assert_eq!(store.get(&sha).unwrap(), None);
    assert!(!store.contains(&sha).unwrap());
    store.put(&sha, b"first").unwrap();
    store.put(&sha, b"second").unwrap();
    assert_eq!(store.get(&sha).unwrap().as_deref(), Some(&b"first"[..]));
    assert!(store.contains(&sha).unwrap());
    let name = sha.to_string();
    assert_eq!(
        store.path(&sha),
        dir.join("brep")
            .join(&name[..2])
            .join(format!("{name}.brep.zlib"))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn the_folder_store_refuses_links_in_files_shards_and_project_metadata() {
    use std::os::unix::fs::symlink;
    for level in ["file", "shard", "store", "metadata"] {
        let dir = scratch("store-links");
        let root = dir.join("project");
        Project::init(&root).unwrap();
        let store = Project::open(&root).unwrap().store();
        let sha = Sha256::of(b"data");
        store.put(&sha, b"original").unwrap();
        let path = store.path(&sha);
        let link = match level {
            "file" => path,
            "shard" => path.parent().unwrap().to_path_buf(),
            "store" => store.dir().to_path_buf(),
            _ => root.join(".mitcad"),
        };
        let outside = dir.join("outside");
        std::fs::rename(&link, &outside).unwrap();
        symlink(&outside, &link).unwrap();
        for error in [
            store.get(&sha).unwrap_err(),
            store.contains(&sha).unwrap_err(),
            store.put(&sha, b"changed").unwrap_err(),
        ] {
            assert_eq!(
                error.kind(),
                std::io::ErrorKind::InvalidData,
                "{level}: {error}"
            );
            assert!(error.to_string().contains("not a regular file or folder"));
        }
        if level == "file" {
            assert_eq!(std::fs::read(&outside).unwrap(), b"original");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn linked_components_read_their_data_from_their_project() {
    let dir = scratch("link");
    let root = dir.join("project");
    Project::init(&root).unwrap();
    let part = with_bases();
    part.save_file(&root.join("part.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut assembly = Document::new(MockKernel::default());
    let options = crate::document::InsertOptions {
        link: true,
        base: Some(root.clone()),
        ..Default::default()
    };
    assembly.insert_component("part.mitcad", &options).unwrap();
    let names: Vec<String> = bodies(&mut assembly).into_iter().map(|b| b.1).collect();
    // The part's block and its three base feature bodies.
    assert_eq!(names.len(), 4, "{names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_as_in_another_project_folder_keeps_the_original_link() {
    use crate::drawing::def::{Drawing, DrawingSheet, DrawingUid};
    use crate::ids::ComponentUid;
    use crate::{BookDrawing, DrawingBook};

    let root = scratch("save-as-link");
    Project::init(&root).unwrap();
    let old_folder = root.join("old");
    let old_part = old_folder.join("part.mitcad");
    let old_assembly = old_folder.join("assembly.mitcad");
    let new_folder = root.join("new");
    let new_part = new_folder.join("part.mitcad");
    let new_assembly = new_folder.join("assembly.mitcad");
    let mut source = with_bases();
    let drawing = source
        .add_drawing(Drawing {
            uid: DrawingUid(0),
            name: "Part drawing".to_owned(),
            component: ComponentUid::ROOT,
            sheets: vec![DrawingSheet::new("Sheet1").into()],
            revisions: Vec::new(),
            exported: 0,
            defaults: Default::default(),
            cut_sheet: None,
            instructions: None,
            drafting: Default::default(),
        })
        .unwrap();
    source.save_file(&old_part, FileFormat::Auto).unwrap();
    block().doc.save_file(&new_part, FileFormat::Auto).unwrap();

    let mut assembly = Document::new(MockKernel::default());
    assembly
        .insert_component(
            "part.mitcad",
            &crate::document::InsertOptions {
                link: true,
                base: Some(old_folder),
                ..Default::default()
            },
        )
        .unwrap();
    assembly
        .set_drawing_book(DrawingBook {
            drawings: vec![BookDrawing {
                source: Some("part.mitcad".to_owned()),
                drawing,
                name: "Part drawing".to_owned(),
            }],
            ..Default::default()
        })
        .unwrap();
    let original = assembly.save_file(&old_assembly, FileFormat::Auto).unwrap();
    let uid = assembly.link_states(None)[0].component;
    assembly.rename_component(uid, "Linked part").unwrap();
    let stamp = SaveStamp::now();

    let blocked = root.join("blocked/assembly.mitcad");
    std::fs::create_dir_all(&blocked).unwrap();
    assert!(
        assembly
            .save_file_as_previewed(&old_assembly, &blocked, FileFormat::Auto, &stamp, None)
            .is_err()
    );
    assert_eq!(assembly.link_states(None)[0].path, "part.mitcad");
    assert_eq!(
        assembly.drawing_book().drawings[0].source.as_deref(),
        Some("part.mitcad")
    );
    assert_eq!(assembly.link_states(None)[0].file.as_ref(), Some(&old_part));

    assembly
        .save_file_as_previewed(&old_assembly, &new_assembly, FileFormat::Auto, &stamp, None)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&old_assembly).unwrap(), original);
    assert_eq!(assembly.link_states(None)[0].path, "../old/part.mitcad");
    assert_eq!(assembly.link_states(None)[0].file.as_ref(), Some(&old_part));
    assert!(assembly.undo().is_some());
    assert_eq!(assembly.link_states(None)[0].file.as_ref(), Some(&old_part));
    assert_eq!(
        assembly.drawing_book().drawings[0].source.as_deref(),
        Some("../old/part.mitcad")
    );
    assert!(assembly.redo().is_some());
    assert_eq!(assembly.link_states(None)[0].file.as_ref(), Some(&old_part));

    let mut reopened = Document::load_design(&new_assembly, MockKernel::default()).unwrap();
    assert_eq!(reopened.link_states(None)[0].file.as_ref(), Some(&old_part));
    let entries = reopened.drawing_book_entries(&reopened.drawing_book_sources(None));
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Part drawing");
    assert_eq!(entries[0].sheets, 1);
    assert_eq!(entries[0].problem, None);
    assert_eq!(bodies(&mut reopened).len(), 4);
    source.delete_feature(FeatureUid(3), false).unwrap();
    source.save_file(&old_part, FileFormat::Auto).unwrap();
    assert_eq!(
        reopened.update_link(Some(uid), None).unwrap().updated,
        [uid]
    );
    assert_eq!(bodies(&mut reopened).len(), 2);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_display_state_is_kept_apart_in_a_project() {
    let dir = scratch("display");
    let root = dir.join("project");
    let (project, _) = Project::init(&root).unwrap();
    let mut doc = with_bases();
    let path = root.join("bracket.mitcad");
    let plain = doc.save_file(&path, FileFormat::Auto).unwrap();
    doc.set_origin_visible(true).unwrap();
    doc.set_isolation(vec![crate::document::Isolated {
        body: Some("F2.b0".parse().unwrap()),
        occurrence: String::new(),
    }])
    .unwrap();
    // The versioned file does not change with the display state.
    let text = doc.save_file(&path, FileFormat::Auto).unwrap();
    assert_eq!(text, plain);
    assert!(value(&text).get("display").is_none());
    let local = root
        .join(".mitcad")
        .join("local")
        .join("display")
        .join("bracket.mitcad.json");
    assert_eq!(project.local_state_path(&path), Some(local.clone()));
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&local).unwrap()).unwrap();
    assert_eq!(
        kept,
        json!({"format": "mitcad-local", "version": 1,
               "display": {"origin": true, "isolated": [{"body": "F2.b0"}]}})
    );
    // A single file keeps it inside, as version 2 does.
    assert_eq!(value(&doc.to_json())["display"]["origin"], true);

    // Opened, the display state comes back.
    let back = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(back.display(), doc.display());
    // A damaged one is left out with a warning.
    std::fs::write(&local, "{").unwrap();
    let back = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(back.display().is_default());
    assert!(
        back.load_warnings()[0].contains("the display state in"),
        "{:?}",
        back.load_warnings()
    );
    // Back to the defaults, the file goes.
    doc.set_origin_visible(false).unwrap();
    doc.set_isolation(Vec::new()).unwrap();
    doc.save_file(&path, FileFormat::Auto).unwrap();
    assert!(!local.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_display_state_follows_a_renamed_file() {
    let dir = scratch("display-rename");
    let root = dir.join("project");
    let (project, _) = Project::init(&root).unwrap();
    let mut doc = with_bases();
    doc.set_origin_visible(true).unwrap();
    let old = root.join("bracket.mitcad");
    doc.save_file(&old, FileFormat::Auto).unwrap();
    let new = root.join("parts").join("plate.mitcad");
    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    std::fs::rename(&old, &new).unwrap();
    // Before it follows, the renamed file opens without it.
    assert!(
        Document::load_design(&new, MockKernel::default())
            .unwrap()
            .display()
            .is_default()
    );
    assert!(project.move_local_state(&old, &new).unwrap());
    assert!(!project.local_state_path(&old).unwrap().exists());
    let back = Document::load_design(&new, MockKernel::default()).unwrap();
    assert!(back.display().origin);
    // Nothing to move the second time; a file's own state stays.
    assert!(!project.move_local_state(&old, &new).unwrap());
    doc.save_file(&old, FileFormat::Auto).unwrap();
    assert!(!project.move_local_state(&old, &new).unwrap());
    assert!(!project.local_state_path(&old).unwrap().exists());
    assert!(project.local_state_path(&new).unwrap().exists());
    // A file that is gone takes its state along.
    assert!(project.remove_local_state(&new).unwrap());
    assert!(!project.remove_local_state(&new).unwrap());
    // Outside the project there is no state to move.
    assert!(
        !project
            .move_local_state(&dir.join("x.mitcad"), &new)
            .unwrap()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_rename_is_tried_again_while_another_program_holds_the_file() {
    use std::cell::Cell;
    use std::time::Duration;
    let locked = || io::Error::from_raw_os_error(32);
    let transient = |e: &io::Error| e.raw_os_error() == Some(32);
    // Free after three tries.
    let tries = Cell::new(0);
    let result: io::Result<()> = super::project::retrying(
        || {
            tries.set(tries.get() + 1);
            if tries.get() < 4 {
                Err(locked())
            } else {
                Ok(())
            }
        },
        transient,
        Duration::from_secs(2),
    );
    assert!(result.is_ok());
    assert_eq!(tries.get(), 4);
    // Held for good: it gives up after its patience.
    let tries = Cell::new(0);
    let start = std::time::Instant::now();
    let result: io::Result<()> = super::project::retrying(
        || {
            tries.set(tries.get() + 1);
            Err(locked())
        },
        transient,
        Duration::from_millis(100),
    );
    assert_eq!(result.unwrap_err().raw_os_error(), Some(32));
    assert!(tries.get() > 1);
    mitcad_test_time::assert_within(
        "giving up after the patience",
        start.elapsed(),
        Duration::from_secs(1),
    );
    // Another error is not tried again.
    let tries = Cell::new(0);
    let result: io::Result<()> = super::project::retrying(
        || {
            tries.set(tries.get() + 1);
            Err(io::Error::from(io::ErrorKind::NotFound))
        },
        transient,
        Duration::from_secs(2),
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
    assert_eq!(tries.get(), 1);
}

#[test]
fn references_are_read_without_loading() {
    let doc = with_bases();
    let store = MemoryStore::new();
    let v3 = doc.to_project_json(&store).unwrap();
    let expected: BTreeSet<Sha256> = [Sha256::of(b"6 bolt"), Sha256::of(b"4 wedge")].into();
    assert_eq!(brep_references(&v3).unwrap(), expected);
    // Data inside the file is no reference.
    assert!(brep_references(&doc.to_json()).unwrap().is_empty());
    assert!(matches!(brep_references("{}"), Err(FileError::NotADesign)));
    assert!(matches!(brep_references("[1"), Err(FileError::Syntax(_))));
    let newer = v3.replacen("\"version\": 3", "\"version\": 9", 1);
    assert!(matches!(
        brep_references(&newer),
        Err(FileError::Version(_))
    ));
    let damaged = v3.replacen("\"sha256\": \"", "\"sha256\": \"x", 1);
    assert!(matches!(
        brep_references(&damaged),
        Err(FileError::Invalid(_))
    ));
}

/// Windows' file system steps on this one (mitcad#4218): the first tries of
/// a step fail with an os error (5, access denied, unless said), as a sync
/// client or a virus scanner holding the file or its folder makes them.
struct RefusingSteps {
    windows: bool,
    patience: std::time::Duration,
    error: i32,
    open_refusals: std::cell::Cell<u32>,
    create_refusals: std::cell::Cell<u32>,
    rename_refusals: std::cell::Cell<u32>,
    creates: std::cell::Cell<u32>,
    renames: std::cell::Cell<u32>,
}

impl RefusingSteps {
    fn new(open: u32, create: u32, rename: u32, patience_ms: u64) -> Self {
        Self {
            windows: true,
            patience: std::time::Duration::from_millis(patience_ms),
            error: 5,
            open_refusals: open.into(),
            create_refusals: create.into(),
            rename_refusals: rename.into(),
            creates: 0.into(),
            renames: 0.into(),
        }
    }

    fn refused(&self, refusals: &std::cell::Cell<u32>) -> Option<io::Error> {
        let left = refusals.get();
        (left > 0).then(|| {
            refusals.set(left - 1);
            io::Error::from_raw_os_error(self.error)
        })
    }
}

impl project::WriteSteps for RefusingSteps {
    fn open_existing(&self, path: &Path) -> io::Result<()> {
        match self.refused(&self.open_refusals) {
            Some(error) => Err(error),
            None => project::WriteSteps::open_existing(&project::FileSystem, path),
        }
    }

    fn create_new(&self, path: &Path) -> io::Result<std::fs::File> {
        self.creates.set(self.creates.get() + 1);
        match self.refused(&self.create_refusals) {
            Some(error) => Err(error),
            None => project::WriteSteps::create_new(&project::FileSystem, path),
        }
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.renames.set(self.renames.get() + 1);
        match self.refused(&self.rename_refusals) {
            Some(error) => Err(error),
            None => project::WriteSteps::rename(&project::FileSystem, from, to),
        }
    }

    fn windows(&self) -> bool {
        self.windows
    }

    fn patience(&self) -> std::time::Duration {
        self.patience
    }
}

fn write_with(path: &Path, data: &[u8], steps: &RefusingSteps) -> io::Result<()> {
    use std::sync::atomic::AtomicU64;
    project::write_atomically_with(path, data, &AtomicU64::new(0), steps)
}

#[test]
fn a_save_on_a_share_waits_while_the_temporary_file_and_the_rename_are_refused() {
    let root = scratch("share-refuses-a-while");
    let path = root.join("design.mitcad");
    std::fs::write(&path, b"old").unwrap();
    // Access denied on the temporary file's create and on the rename over
    // the design, three times each, as a sync client holding them does.
    let steps = RefusingSteps::new(3, 3, 3, 5000);
    project::check_writable_with(&path, &steps).unwrap();
    write_with(&path, b"new", &steps).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!((steps.creates.get(), steps.renames.get()), (4, 4));
    // A sharing violation (os error 32) the same way, and a new file.
    let steps = RefusingSteps {
        error: 32,
        ..RefusingSteps::new(0, 2, 2, 5000)
    };
    let other = root.join("other.mitcad");
    write_with(&other, b"other", &steps).unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), b"other");
    assert_eq!(files(&root), ["design.mitcad", "other.mitcad"]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_refused_save_names_its_step_and_cause_and_leaves_the_file_whole() {
    let root = scratch("share-refuses");
    let path = root.join("design.mitcad");
    std::fs::write(&path, b"old").unwrap();
    let message = |result: io::Result<()>| result.unwrap_err().to_string();

    // The folder refuses the temporary file for good.
    let steps = RefusingSteps::new(0, u32::MAX, 0, 100);
    let text = message(write_with(&path, b"new", &steps));
    assert!(
        text.starts_with(
            "could not create the temporary file beside it: access was denied for more than 1 \
             seconds: the folder may not allow new files in it ("
        ),
        "{text}"
    );
    assert!(steps.creates.get() > 1, "tried again");
    assert_eq!(steps.renames.get(), 0);

    // The rename over the design is refused for good.
    let steps = RefusingSteps::new(0, 0, u32::MAX, 100);
    let text = message(write_with(&path, b"new", &steps));
    assert!(
        text.starts_with(
            "could not replace it with the temporary file written beside it: access was denied \
             for more than 1 seconds: another program, such as a sync client or a virus scanner, \
             may hold the file open, or the folder's permissions may not allow replacing it ("
        ),
        "{text}"
    );
    assert!(steps.renames.get() > 1, "tried again");

    // A new file's rename, held by another program.
    let steps = RefusingSteps {
        error: 32,
        ..RefusingSteps::new(0, 0, u32::MAX, 100)
    };
    let text = message(write_with(&root.join("new.mitcad"), b"new", &steps));
    assert!(
        text.starts_with(
            "could not give the temporary file written beside it its name: another program held \
             the file open for more than 1 seconds ("
        ),
        "{text}"
    );

    // Opening the design for writing is refused for good.
    let steps = RefusingSteps::new(u32::MAX, 0, 0, 100);
    let text = message(project::check_writable_with(&path, &steps));
    assert!(
        text.starts_with(
            "could not open it for writing: access was denied for more than 1 seconds: another \
             program, such as a sync client or a virus scanner, may hold the file open, or its \
             permissions may not allow writing it ("
        ),
        "{text}"
    );

    // Whole or not at all: the design as it was, no temporary file left.
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert_eq!(files(&root), ["design.mitcad"]);

    // Elsewhere than on Windows the same error is the system's, at once.
    let steps = RefusingSteps {
        windows: false,
        ..RefusingSteps::new(0, u32::MAX, 0, 5000)
    };
    let text = message(write_with(&path, b"new", &steps));
    assert_eq!(
        text,
        format!(
            "could not create the temporary file beside it: {}",
            io::Error::from_raw_os_error(5)
        )
    );
    assert_eq!(steps.creates.get(), 1);
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_read_only_design_is_refused_at_once_on_windows() {
    let root = scratch("read-only");
    let path = root.join("design.mitcad");
    std::fs::write(&path, b"old").unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).unwrap();

    let steps = RefusingSteps::new(0, 0, 0, 5000);
    let text = project::check_writable_with(&path, &steps)
        .unwrap_err()
        .to_string();
    assert_eq!(text, "could not open it for writing: the file is read-only");
    let text = write_with(&path, b"new", &steps).unwrap_err().to_string();
    assert_eq!(
        text,
        "could not replace it with the temporary file written beside it: the file is read-only"
    );
    assert_eq!(steps.renames.get(), 0);
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert_eq!(files(&root), ["design.mitcad"]);

    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shown_paths_have_the_systems_separators() {
    // Qt's path of a Windows share (mitcad#4218).
    assert_eq!(
        project::native_separators("//QNAS/QSyncFolder/Work/Cap.mitcad", true),
        r"\\QNAS\QSyncFolder\Work\Cap.mitcad"
    );
    assert_eq!(
        project::native_separators("C:/Users/me/design.mitcad", true),
        r"C:\Users\me\design.mitcad"
    );
    // A verbatim path keeps its '/', and other systems theirs.
    assert_eq!(
        project::native_separators(r"\\?\C:\a/b.mitcad", true),
        r"\\?\C:\a/b.mitcad"
    );
    assert_eq!(
        project::native_separators("/home/me/design.mitcad", false),
        "/home/me/design.mitcad"
    );
}

/// Display States (mitcad#5530) are the design's: in a project they stay in
/// the versioned file while the display itself goes to the user's own file,
/// so another user, who has no such file, opens the design with them and
/// recalls the same display.
#[test]
fn display_states_stay_in_the_design_in_a_project() {
    let dir = scratch("display-states");
    let root = dir.join("project");
    Project::init(&root).unwrap();
    let mut doc = with_bases();
    let path = root.join("bracket.mitcad");
    let isolated = vec![crate::document::Isolated {
        body: Some("F2.b0".parse().unwrap()),
        occurrence: String::new(),
    }];
    doc.set_isolation(isolated.clone()).unwrap();
    doc.add_display_state("Review", false).unwrap();
    // This user's display shows everything again: no file of their own.
    doc.set_isolation(Vec::new()).unwrap();
    let text = doc.save_file(&path, FileFormat::Auto).unwrap();
    assert_eq!(value(&text)["display_states"][0]["name"], "Review");
    assert_eq!(
        value(&text)["display_states"][0]["isolated"],
        json!([{"body": "F2.b0"}])
    );
    assert!(value(&text).get("display").is_none());
    let local = root
        .join(".mitcad")
        .join("local")
        .join("display")
        .join("bracket.mitcad.json");
    assert!(!local.exists());

    // Another user opens it: the state is there and brings the display back.
    let mut other = Document::load_design(&path, MockKernel::default()).unwrap();
    other.recompute();
    assert_eq!(other.display_states().len(), 1);
    assert!(other.display().isolated.is_empty());
    other.apply_display_state("Review").unwrap();
    assert_eq!(other.display().isolated, isolated);
    assert_eq!(other.undo_label(), Some("Apply Display State Review"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save makes the design's text once (mitcad#7379): it was made a second
/// time with the new statistics and preview, and a large assembly's text is
/// most of its save. The file is the text a whole write gives, alone and in
/// a project, and a save that changes nothing leaves its bytes.
#[test]
fn a_save_makes_the_designs_text_once() {
    let written = |save: &mut dyn FnMut()| {
        let before = v2::DEFINITIONS_WRITTEN.get();
        save();
        v2::DEFINITIONS_WRITTEN.get() - before
    };
    let dir = scratch("text-once");
    let root = dir.join("project");
    Project::init(&root).unwrap();
    for path in [dir.join("bracket.mitcad"), root.join("bracket.mitcad")] {
        let mut doc = with_bases();
        let mut stamp = SaveStamp::now();
        let mut text = String::new();
        let mut save = |doc: &Document<MockKernel>, stamp: &SaveStamp| {
            written(&mut || {
                text = doc
                    .save_file_stamped(&path, FileFormat::Auto, stamp)
                    .unwrap();
            })
        };
        assert_eq!(save(&doc, &stamp), 1);
        doc.add_feature(
            &def(json!({"type": "base", "bodies": [{"brep": brep("5 plate")}]})),
            None,
        )
        .unwrap();
        stamp.by = "anna".to_owned();
        assert_eq!(save(&doc, &stamp), 1);
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert_eq!(value(&on_disk)["statistics"]["last_saved_by"], "anna");
        // Nothing changed: the stamp of another user is not written.
        stamp.by = "ben".to_owned();
        assert_eq!(save(&doc, &stamp), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), on_disk);
        assert_eq!(text, on_disk);
        let whole = match Project::find(&path) {
            Some(project) => doc.to_project_json(&project.store()).unwrap(),
            None => doc.to_json(),
        };
        assert_eq!(whole, on_disk);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
