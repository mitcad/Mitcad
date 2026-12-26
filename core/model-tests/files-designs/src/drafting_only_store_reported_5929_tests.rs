// SPDX-License-Identifier: MIT
//! A project's design whose drawings' 2D drafting is its only data in the
//! project's store (mitcad#5929, cloud report #2289): a drawing drawn in
//! its Model tab, put on a sheet as a model space view, saved, the design
//! closed and opened again from its project. The drafting was read only
//! when the design also had B-rep data or library sources in the store, so
//! the drawing opened unread and every edit was refused.
//!
//! Opened with [`Document::load_design`], the model space, the sheet's
//! paper space and the view are back as they were, and a Rectangle and a
//! second view are taken and kept through another save; for a design with
//! drafting in the model space only, the paper space only and both. A
//! chunk file missing or damaged, or the design opened outside its
//! project, says which drawing cannot be changed and what to do, keeps the
//! references and refuses edits; the files put back, the next open edits
//! again. Copies into another project and report packages take the
//! drafting along and name what is missing.
//!
//! The reporter's zip (`MITCAD_MITCAD_REPORTED`/`cloud-2289`, content id
//! `14efea14`, when it is there) has the project's marker and the design,
//! not the chunk files: it opens with the warning, the references kept and
//! edits refused.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::file::{chunk_path, drafting_references};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FileFormat, Project, Sha256};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The entities of D1's model space (without `sheet`) or of a sheet's
/// paper space, in a large window.
fn entities(doc: &Document<MockKernel>, sheet: Option<usize>) -> Vec<Value> {
    let mut q = json!({"query": "drafting_query", "drawing": "D1",
                       "window": [[-1000, -1000], [1000, 1000]]});
    if let Some(si) = sheet {
        q["sheet"] = json!(si);
    }
    query(doc, q)["entities"].as_array().unwrap().clone()
}

/// The model space views of D1's first sheet: their windows and scales.
fn views(doc: &Document<MockKernel>) -> Vec<([[f64; 2]; 2], f64)> {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.sheets[0]
        .views
        .iter()
        .filter_map(|v| {
            let (w, s, _) = v.subject.as_ref()?.model_space()?;
            Some(([w.min, w.max], s))
        })
        .collect()
}

/// Rectangle typed on the command line of D1's model space.
fn rectangle(doc: &mut Document<MockKernel>, from: &str, to: &str) {
    for text in ["rec", from, to] {
        command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
    }
}

/// A new project in a folder of its own, and the path of its design.
fn new_project(name: &str) -> (PathBuf, PathBuf) {
    let dir = unique_temp_dir(name);
    Project::init(&dir).unwrap();
    let design = dir.join("draft.mitcad");
    (dir, design)
}

/// What is drafted in the design made by [`drafted`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spaces {
    Model,
    Paper,
    Both,
}

/// A design with drawing D1 on A3 and nothing else (no features, no
/// library sources): a circle in its model space, a line on its sheet, or
/// the circle put on the sheet as a model space view at 13.85:1 (Plot to
/// Sheet's command), as the reporter's.
fn drafted(spaces: Spaces) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    if spaces != Spaces::Paper {
        command(
            &mut doc,
            json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
                {"type": "CIRCLE", "center": [0, 0], "radius": 5}
            ]}),
        );
    }
    match spaces {
        Spaces::Model => {}
        Spaces::Paper => {
            command(
                &mut doc,
                json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
                    {"type": "LINE", "start": [20, 20], "end": [120, 20]}
                ]}),
            );
        }
        Spaces::Both => {
            command(
                &mut doc,
                json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
                       "window": [[-6.4, -6.0], [6.4, 5.4]], "place": [200, 150],
                       "scale": 13.85}),
            );
        }
    }
    doc
}

/// The design saved in its project: the drafting the file's only data in
/// the store. Returns the chunk files it refers to.
fn save_in_project(doc: &Document<MockKernel>, design: &Path) -> BTreeSet<Sha256> {
    doc.save_file(design, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(design).unwrap();
    assert!(
        mitcad_model::file::brep_references(&text)
            .unwrap()
            .is_empty(),
        "{text}"
    );
    let references = drafting_references(&text).unwrap();
    assert!(!references.is_empty(), "{text}");
    // The file's version is chosen by its B-rep data alone, as before: a
    // version 2 file, as the reporter's.
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], 2, "{text}");
    references
}

fn opened(design: &Path) -> Document<MockKernel> {
    Document::load_design(design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()))
}

fn no_warnings(doc: &Document<MockKernel>) {
    assert!(doc.load_warnings().is_empty(), "{:?}", doc.load_warnings());
}

/// The chunk files of the model space and of the first sheet's paper
/// space that the design file at `design` names.
fn space_chunks(design: &Path) -> (Vec<Sha256>, Vec<Sha256>) {
    let file: Value = serde_json::from_str(&std::fs::read_to_string(design).unwrap()).unwrap();
    let names = |chunks: &Value| -> Vec<Sha256> {
        chunks
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["sha256"].as_str()?.parse().ok())
            .collect()
    };
    let drafting = &file["drawings"][0]["drafting"];
    let paper = drafting["papers"]
        .as_object()
        .and_then(|papers| papers.values().next())
        .map(names)
        .unwrap_or_default();
    (names(&drafting["model"]), paper)
}

#[test]
fn drafting_alone_in_the_store_is_read_when_the_design_opens() {
    for spaces in [Spaces::Model, Spaces::Paper, Spaces::Both] {
        let (dir, design) = new_project("drafting-only-5929");
        let doc = drafted(spaces);
        let model = entities(&doc, None).len();
        let paper = entities(&doc, Some(0)).len();
        let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
        let shown = views(&doc);
        save_in_project(&doc, &design);
        drop(doc);

        // Opened again from the project: both spaces and the view as they
        // were.
        let mut doc = opened(&design);
        no_warnings(&doc);
        assert!(
            !doc.find_drawing("D1").unwrap().drafting.is_unread(),
            "{spaces:?}"
        );
        assert_eq!(entities(&doc, None).len(), model, "{spaces:?}");
        assert_eq!(entities(&doc, Some(0)).len(), paper, "{spaces:?}");
        assert_eq!(views(&doc), shown, "{spaces:?}");
        assert_eq!(
            query(&doc, json!({"query": "drawing", "drawing": "D1"})),
            drawn,
            "{spaces:?}"
        );
        if spaces == Spaces::Both {
            assert_eq!(shown.len(), 1);
            assert_eq!(shown[0].1, 13.85);
        }

        // Rectangle in the model space and a second view on the sheet are
        // taken, and kept through another save and open.
        rectangle(&mut doc, "0,0", "2,1");
        assert_eq!(entities(&doc, None).len(), model + 1, "{spaces:?}");
        command(
            &mut doc,
            json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
                   "window": [[-1, -1], [3, 2]], "place": [80, 80], "scale": 5}),
        );
        let model = entities(&doc, None).len();
        let paper = entities(&doc, Some(0)).len();
        let shown = views(&doc);
        assert_eq!(shown.len(), usize::from(spaces == Spaces::Both) + 1);
        let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
        save_in_project(&doc, &design);
        drop(doc);
        let doc = opened(&design);
        no_warnings(&doc);
        assert_eq!(entities(&doc, None).len(), model, "{spaces:?}");
        assert_eq!(entities(&doc, Some(0)).len(), paper, "{spaces:?}");
        assert_eq!(views(&doc), shown, "{spaces:?}");
        assert_eq!(
            query(&doc, json!({"query": "drawing", "drawing": "D1"})),
            drawn,
            "{spaces:?}"
        );
        remove_temp(&dir);
    }
}

/// The edits an unread drawing refuses, each with the refusal that says
/// what to do.
fn refuses_edits(doc: &mut Document<MockKernel>) {
    for edit in [
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [1, 0]}
        ]}),
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [0, 0], "end": [1, 0]}
        ]}),
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-1, -1], [3, 2]], "place": [80, 80], "scale": 5}),
    ] {
        let error = refusal(doc, edit.clone());
        assert!(
            error.contains("could not be read when the design was opened")
                && error.contains("Version History"),
            "{edit}: {error}"
        );
    }
}

#[test]
fn missing_or_damaged_drafting_files_are_said_and_kept_until_they_are_back() {
    let (dir, design) = new_project("drafting-missing-5929");
    let doc = drafted(Spaces::Both);
    let model = entities(&doc, None).len();
    let shown = views(&doc);
    let references = save_in_project(&doc, &design);
    drop(doc);
    let (model_chunks, paper_chunks) = space_chunks(&design);
    assert!(!model_chunks.is_empty() && !paper_chunks.is_empty());
    let chunk = dir.join(chunk_path(&model_chunks[0]));
    let kept = std::fs::read(&chunk).unwrap();
    let aside = dir.join("chunk-aside.json");

    // Missing: which drawing, what is wrong and what to do; the details
    // (the file's name) are for the log.
    std::fs::rename(&chunk, &aside).unwrap();
    let mut doc = opened(&design);
    let warnings = doc.load_warnings().join("\n");
    assert!(
        warnings.contains("drawing Drawing1:")
            && warnings.contains("missing from the project")
            && warnings.contains("Version History"),
        "{warnings}"
    );
    assert!(
        !warnings.contains(&model_chunks[0].to_string()),
        "{warnings}"
    );
    assert!(doc.find_drawing("D1").unwrap().drafting.is_unread());
    refuses_edits(&mut doc);
    // Saved meanwhile, the file keeps referring to the chunk files.
    doc.save_file(&design, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&design).unwrap();
    assert_eq!(drafting_references(&text).unwrap(), references);
    drop(doc);

    // Damaged: said as damaged.
    std::fs::write(&chunk, b"{\"not\": \"a chunk\"}").unwrap();
    let mut doc = opened(&design);
    let warnings = doc.load_warnings().join("\n");
    assert!(
        warnings.contains("drawing Drawing1:") && warnings.contains("damaged"),
        "{warnings}"
    );
    refuses_edits(&mut doc);
    drop(doc);

    // Put back: opened again, it edits.
    std::fs::write(&chunk, &kept).unwrap();
    let mut doc = opened(&design);
    no_warnings(&doc);
    assert_eq!(entities(&doc, None).len(), model);
    assert_eq!(views(&doc), shown);
    rectangle(&mut doc, "0,0", "2,1");
    assert_eq!(entities(&doc, None).len(), model + 1);

    // Outside its project: an absent project, not missing files.
    let outside = unique_temp_dir("drafting-outside-5929");
    let alone = outside.join("draft.mitcad");
    std::fs::copy(&design, &alone).unwrap();
    let mut doc = opened(&alone);
    let warnings = doc.load_warnings().join("\n");
    assert!(
        warnings.contains("drawing Drawing1:")
            && warnings.contains("outside that project")
            && !warnings.contains("missing"),
        "{warnings}"
    );
    refuses_edits(&mut doc);
    remove_temp(&outside);
    remove_temp(&dir);
}

#[test]
fn copies_and_report_packages_take_the_drafting_along() {
    let (dir, design) = new_project("drafting-copy-5929");
    let doc = drafted(Spaces::Both);
    let model = entities(&doc, None).len();
    let paper = entities(&doc, Some(0)).len();
    save_in_project(&doc, &design);
    drop(doc);

    // Copied into another project (Insert Component's copy of a file it
    // would not follow): a single file with the entities inside.
    let (other, other_design) = new_project("drafting-copy-target-5929");
    let copy = mitcad_model::copy_link_into_project(
        &design.to_string_lossy(),
        other_design.parent().unwrap(),
    )
    .unwrap();
    let text = std::fs::read_to_string(&copy.file).unwrap();
    assert!(drafting_references(&text).unwrap().is_empty(), "{text}");
    let copied = opened(&copy.file);
    no_warnings(&copied);
    assert_eq!(entities(&copied, None).len(), model);
    assert_eq!(entities(&copied, Some(0)).len(), paper);

    // A report package of the design read whole: the design with its
    // entities inside, nothing missing.
    let doc = opened(&design);
    let zip = dir.join("report.zip");
    let package = doc
        .write_design_package(Some(&design), &zip, &[], None)
        .unwrap();
    assert!(package.missing.is_empty(), "{package:?}");
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name == package.design)
        .unwrap();
    let packed = String::from_utf8(archive.read(entry).unwrap()).unwrap();
    assert!(drafting_references(&packed).unwrap().is_empty());
    drop(doc);

    // The model space's chunk file missing: the copy is refused in words,
    // and the package takes the paper space's file and names the missing
    // one.
    let (model_chunks, paper_chunks) = space_chunks(&design);
    let chunk = dir.join(chunk_path(&model_chunks[0]));
    let aside = dir.join("chunk-aside.json");
    std::fs::rename(&chunk, &aside).unwrap();
    let error = mitcad_model::copy_link_into_project(
        &design.to_string_lossy(),
        other_design.parent().unwrap(),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("2D drafting"), "{error}");
    let doc = opened(&design);
    let package = doc
        .write_design_package(Some(&design), &zip, &[], None)
        .unwrap();
    assert_eq!(
        package.missing,
        [chunk_path(&model_chunks[0])],
        "{package:?}"
    );
    for sha256 in &paper_chunks {
        assert!(package.files.contains(&chunk_path(sha256)), "{package:?}");
    }
    std::fs::rename(&aside, &chunk).unwrap();
    remove_temp(&other);
    remove_temp(&dir);
}

/// The report's zip by its content id; None, and a note, when the
/// private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2289");
    let zip = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with("14efea14"))
        });
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

#[test]
fn the_reported_design_without_its_drafting_files_says_so_and_keeps_them() {
    let Some(zip) = report_zip() else {
        return;
    };
    let dir = unique_temp_dir("drafting-reported-5929");
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let mut design = None;
    for entry in archive.entries() {
        let relative = Path::new(&entry.name);
        if entry.name.ends_with('/')
            || relative
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let path = dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, archive.read(entry).unwrap()).unwrap();
        if entry.name.ends_with(".mitcad") && !entry.name.contains('/') {
            design = Some(path);
        }
    }
    let design = design.unwrap_or_else(|| panic!("no design in {}", zip.display()));
    assert!(Project::find(&design).is_some(), "the zip has the marker");
    let text = std::fs::read_to_string(&design).unwrap();
    let references = drafting_references(&text).unwrap();
    assert_eq!(references.len(), 2, "{text}");

    // The chunk files are not in the zip: the drawing is said, kept and
    // not changed.
    let mut doc = opened(&design);
    let warnings = doc.load_warnings().join("\n");
    assert!(
        warnings.contains("drawing Drawing1:") && warnings.contains("missing from the project"),
        "{warnings}"
    );
    assert!(doc.find_drawing("D1").unwrap().drafting.is_unread());
    refuses_edits(&mut doc);
    let (_, scale, _) = doc.find_drawing("D1").unwrap().sheets[0].views[0]
        .subject
        .as_ref()
        .and_then(|s| s.model_space())
        .unwrap();
    assert_eq!(scale, 13.85);
    assert_eq!(drafting_references(&doc.to_json()).unwrap(), references);
    remove_temp(&dir);
}
