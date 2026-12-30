// SPDX-License-Identifier: MIT
//! A linked design's file renamed outside MitCad (mitcad#7826) with the
//! mock kernel: which links name a file that is not there, and their paths
//! set in place, the component, its features and what uses them staying.
//! With a joint, a pattern and a projection on the geometry kernel:
//! `cli.link_update_pending`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A design of `blocks` blocks 20 mm apart, whose Width is an option.
fn design(blocks: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "10 mm",
               "published": true}),
    )
    .unwrap();
    for i in 0..blocks {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [20.0 * i as f64, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
            .unwrap();
    }
    doc
}

/// A folder with `parts/pin.mitcad` and `asm.mitcad`, which links it twice
/// (`Pin` and, with an option of its own, `Wide`) and has its drawing in
/// the drawing book.
struct Assembly {
    dir: PathBuf,
    doc: Document<MockKernel>,
    pin: ComponentUid,
    wide: ComponentUid,
}

impl Assembly {
    fn new(name: &str) -> Self {
        let dir = mitcad_model::testing::unique_temp_dir(name);
        std::fs::create_dir_all(dir.join("parts")).unwrap();
        design(1)
            .save_file(&dir.join("parts/pin.mitcad"), FileFormat::Auto)
            .unwrap();
        let mut doc = Document::new(MockKernel::default());
        let base = dir.to_string_lossy().into_owned();
        let mut insert = |name: &str, parameters: Value| -> ComponentUid {
            let reply = command(
                &mut doc,
                json!({"cmd": "insert_component", "path": "parts/pin.mitcad", "base": base,
                       "name": name, "parameters": parameters}),
            )
            .unwrap();
            reply["component"].as_str().unwrap().parse().unwrap()
        };
        let pin = insert("Pin", json!({}));
        let wide = insert("Wide", json!({"Width": "30 mm"}));
        command(
            &mut doc,
            json!({"cmd": "set_drawing_book",
                   "drawings": [{"source": "parts/pin.mitcad", "drawing": "D1", "name": "Pin"}]}),
        )
        .unwrap();
        doc.save_file(&dir.join("asm.mitcad"), FileFormat::Auto)
            .unwrap();
        Self {
            dir,
            doc,
            pin,
            wide,
        }
    }

    fn base(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    fn missing(&self) -> Vec<String> {
        missing(&self.doc, &self.dir)
    }

    /// `set_link_path` as the application asks it.
    fn set(&mut self, component: ComponentUid, path: &str, with: Value) -> Result<Value, String> {
        let design = self.dir.join("asm.mitcad").to_string_lossy().into_owned();
        let base = self.base();
        command(
            &mut self.doc,
            json!({"cmd": "set_link_path", "component": component, "path": path, "with": with,
                   "base": base, "design": design, "hold_if_breaking": true}),
        )
    }

    fn path(&self, component: ComponentUid) -> String {
        self.doc
            .assembly()
            .component(component)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.path.clone())
            .unwrap()
    }
}

/// The names of the components whose file is not there.
fn missing(doc: &Document<MockKernel>, dir: &Path) -> Vec<String> {
    let answer = query(
        doc,
        json!({"query": "missing_links", "base": dir.to_string_lossy()}),
    )
    .unwrap();
    answer["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_renamed_files_links_take_their_new_path_in_place() {
    let mut a = Assembly::new("7826-renamed");
    assert!(a.missing().is_empty());
    let (pin, wide) = (a.pin, a.wide);
    let features: Vec<_> = a.doc.features().map(|f| f.uid).collect();
    let bodies = a.doc.component_bodies(pin);

    std::fs::rename(a.dir.join("parts"), a.dir.join("stock")).unwrap();
    std::fs::rename(
        a.dir.join("stock/pin.mitcad"),
        a.dir.join("stock/bolt.mitcad"),
    )
    .unwrap();
    assert_eq!(a.missing(), ["Pin", "Wide"]);
    // Also when the design is saved and opened again.
    let opened = Document::load_design(&a.dir.join("asm.mitcad"), MockKernel::default()).unwrap();
    assert_eq!(missing(&opened, &a.dir), ["Pin", "Wide"]);

    let answer = a.set(pin, "stock/bolt.mitcad", json!([])).unwrap();
    assert_eq!(answer["updated"], json!([]), "{answer}");
    assert_eq!(answer["held"], false, "{answer}");
    assert_eq!(a.path(pin), "stock/bolt.mitcad");
    assert_eq!(a.path(wide), "parts/pin.mitcad");
    assert_eq!(a.missing(), ["Wide"]);
    // The timeline and the bodies are as they were, and one undo takes the
    // path back.
    assert_eq!(
        a.doc.features().map(|f| f.uid).collect::<Vec<_>>(),
        features
    );
    assert_eq!(a.doc.component_bodies(pin), bodies);
    assert_eq!(a.doc.undo().as_deref(), Some("Locate Missing File Pin"));
    assert_eq!(a.path(pin), "parts/pin.mitcad");
    assert_eq!(a.missing(), ["Pin", "Wide"]);

    // Both in one step, an absolute path recorded as an insert records it.
    let file = a
        .dir
        .join("stock/bolt.mitcad")
        .to_string_lossy()
        .into_owned();
    let answer = a
        .set(pin, &file, json!([{"component": wide, "path": file}]))
        .unwrap();
    assert_eq!(answer["links"].as_array().unwrap().len(), 2, "{answer}");
    assert!(a.missing().is_empty());
    assert_eq!(a.path(wide), "stock/bolt.mitcad");
    // What names the file beside the links follows: the drawing book, and
    // the source the component with an option keeps.
    assert_eq!(
        a.doc.drawing_book().drawings[0].source.as_deref(),
        Some("stock/bolt.mitcad")
    );
    let sources: Vec<_> = a
        .doc
        .state()
        .library_sources
        .iter()
        .map(|s| (s.library.path.clone(), s.name.clone()))
        .collect();
    assert_eq!(
        sources,
        [("stock/bolt.mitcad".to_owned(), "bolt".to_owned())]
    );
    assert_eq!(
        a.doc.features().map(|f| f.uid).collect::<Vec<_>>(),
        features
    );
    assert_eq!(a.doc.undo().as_deref(), Some("Resolve Missing Links"));
    assert_eq!(a.missing(), ["Pin", "Wide"]);

    // Another design is read as Update Link reads it.
    design(2)
        .save_file(&a.dir.join("stock/two.mitcad"), FileFormat::Auto)
        .unwrap();
    let answer = a.set(pin, "stock/two.mitcad", json!([])).unwrap();
    assert_eq!(answer["updated"], json!([pin]), "{answer}");
    assert_eq!(a.doc.component_bodies(pin).len(), 2);
    mitcad_model::testing::remove_temp(&a.dir);
}

#[test]
fn a_file_that_the_link_cannot_take_is_refused() {
    let mut a = Assembly::new("7826-refused");
    std::fs::rename(
        a.dir.join("parts/pin.mitcad"),
        a.dir.join("parts/bolt.mitcad"),
    )
    .unwrap();
    std::fs::write(a.dir.join("notes.mitcad"), "no design").unwrap();
    // A design that links the assembly.
    let base = a.base();
    let mut user = Document::new(MockKernel::default());
    command(
        &mut user,
        json!({"cmd": "insert_component", "path": "asm.mitcad", "base": base}),
    )
    .unwrap();
    user.save_file(&a.dir.join("user.mitcad"), FileFormat::Auto)
        .unwrap();
    let outside = mitcad_model::testing::unique_temp_dir("7826-outside");
    design(1)
        .save_file(&outside.join("pin.mitcad"), FileFormat::Auto)
        .unwrap();
    let outside_file = outside.join("pin.mitcad").to_string_lossy().into_owned();
    let pin = a.pin;
    for (path, reason) in [
        ("notes.mitcad", "not a MitCad design"),
        ("asm.mitcad", "is this design"),
        ("user.mitcad", "links this design"),
        ("parts/pin.mitcad", "is not there"),
        (outside_file.as_str(), "outside the project"),
    ] {
        let refused = a.set(pin, path, json!([])).unwrap_err();
        assert!(refused.contains(reason), "{path}: {refused}");
        assert_eq!(a.path(pin), "parts/pin.mitcad", "{path}");
    }
    assert_eq!(a.missing(), ["Pin", "Wide"]);
    // The linked designs that link the missing file too.
    let mut frame = Document::new(MockKernel::default());
    std::fs::copy(
        a.dir.join("parts/bolt.mitcad"),
        a.dir.join("parts/pin.mitcad"),
    )
    .unwrap();
    command(
        &mut frame,
        json!({"cmd": "insert_component", "path": "parts/pin.mitcad", "base": base}),
    )
    .unwrap();
    let frame_file = a.dir.join("frame.mitcad");
    frame.save_file(&frame_file, FileFormat::Auto).unwrap();
    command(
        &mut a.doc,
        json!({"cmd": "insert_component", "path": "frame.mitcad", "base": base}),
    )
    .unwrap();
    std::fs::rename(a.dir.join("parts"), a.dir.join("stock")).unwrap();
    let answer = query(
        &a.doc,
        json!({"query": "missing_links", "base": base, "used_by": true}),
    )
    .unwrap();
    let links = answer["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{answer}");
    for link in links {
        let used_by = link["used_by"].as_array().unwrap();
        assert_eq!(used_by.len(), 1, "{answer}");
        assert!(
            Path::new(used_by[0].as_str().unwrap()).ends_with("frame.mitcad"),
            "{answer}"
        );
    }
    mitcad_model::testing::remove_temp(&a.dir);
    mitcad_model::testing::remove_temp(&outside);
}
