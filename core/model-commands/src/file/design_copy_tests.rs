// SPDX-License-Identifier: MIT
//! Copies of a design as another file (mitcad#6254) with the mock kernel:
//! an assembly with a linked component duplicated into another folder of
//! its project and into another project, and a loaded design saved as a
//! copy, as Version History's Save Copy As does; and into another project
//! with its linked designs brought along (mitcad#6383).

#[allow(unused_imports)]
use crate::ops::*;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::document::InsertOptions;
use crate::features::Brep;
use crate::test_support::{block, def};
use crate::testing::{MockKernel, unique_temp_dir};

/// A project `Shop` with `parts/part.mitcad` (a block and a base feature,
/// whose B-rep data is in the project's store) and
/// `assemblies/assembly.mitcad`, which links it.
struct Shop {
    dir: PathBuf,
    root: PathBuf,
    part: PathBuf,
    assembly: PathBuf,
}

impl Shop {
    fn new(name: &str) -> Self {
        let dir = unique_temp_dir(name);
        let root = dir.join("Shop");
        Project::init(&root).unwrap();
        let part = root.join("parts").join("part.mitcad");
        let assembly = root.join("assemblies").join("assembly.mitcad");
        for file in [&part, &assembly] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        part_design().save_file(&part, FileFormat::Auto).unwrap();
        let mut design = Document::new(MockKernel::default());
        let options = InsertOptions {
            link: true,
            base: assembly.parent().map(Path::to_path_buf),
            ..Default::default()
        };
        design
            .insert_component("../parts/part.mitcad", &options)
            .unwrap();
        design.save_file(&assembly, FileFormat::Auto).unwrap();
        Self {
            dir,
            root,
            part,
            assembly,
        }
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A block and a base feature.
fn part_design() -> Document<MockKernel> {
    let mut design = block().doc;
    let brep = serde_json::to_value(Brep::new(b"6 bolt".to_vec())).unwrap();
    design
        .add_feature(
            &def(json!({"type": "base", "bodies": [{"brep": brep}]})),
            None,
        )
        .unwrap();
    design
}

fn open(path: &Path) -> Document<MockKernel> {
    let design = Document::load_design(path, MockKernel::default()).unwrap();
    assert!(
        design.load_warnings().is_empty(),
        "{:?}",
        design.load_warnings()
    );
    design
}

/// The names of the bodies a design shows once computed.
fn bodies(design: &mut Document<MockKernel>) -> Vec<String> {
    design.recompute();
    design.bodies().into_iter().map(|b| b.name).collect()
}

#[test]
fn a_duplicate_in_another_folder_follows_its_linked_component() {
    let shop = Shop::new("copy-folder");
    let expected = bodies(&mut open(&shop.assembly));
    let original = std::fs::read_to_string(&shop.assembly).unwrap();
    let copy = shop
        .root
        .join("variants")
        .join("wide")
        .join("assembly 2.mitcad");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();

    let copied = Document::duplicate_file(
        &shop.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Keep,
    )
    .unwrap();
    assert_eq!(copied.links_not_followed, 0);
    let written = std::fs::read_to_string(&copy).unwrap();
    assert_eq!(copied.json, written);
    assert_eq!(std::fs::read_to_string(&shop.assembly).unwrap(), original);

    let mut opened = open(&copy);
    let links = opened.link_states(None);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].path, "../../parts/part.mitcad");
    assert_eq!(links[0].file.as_ref(), Some(&shop.part));
    assert_eq!(links[0].problem, None);
    assert_eq!(bodies(&mut opened), expected);

    // Later changes of the original do not reach the copy; those of the
    // linked component do.
    let mut edited = open(&shop.assembly);
    let component = edited.link_states(None)[0].component;
    edited.rename_component(component, "Renamed").unwrap();
    edited.save_file(&shop.assembly, FileFormat::Auto).unwrap();
    assert_ne!(std::fs::read_to_string(&shop.assembly).unwrap(), original);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), written);
    assert_ne!(open(&copy).link_states(None)[0].name, "Renamed");
    block().doc.save_file(&shop.part, FileFormat::Auto).unwrap();
    assert!(open(&copy).link_states(None)[0].changed);
}

#[test]
fn a_duplicate_in_the_same_folder_keeps_the_text() {
    let shop = Shop::new("copy-same-folder");
    let copy = shop.assembly.with_file_name("assembly 2.mitcad");
    Document::duplicate_file(
        &shop.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Keep,
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        std::fs::read_to_string(&shop.assembly).unwrap()
    );
}

#[test]
fn a_duplicate_in_another_project_keeps_its_linked_component() {
    let shop = Shop::new("copy-project");
    let expected = bodies(&mut open(&shop.assembly));
    let yard = shop.dir.join("Yard");
    Project::init(&yard).unwrap();

    // The link names the original's file; a file outside the project is
    // not followed, and the component keeps its bodies.
    let copy = yard.join("assembly.mitcad");
    let copied = Document::duplicate_file(
        &shop.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Keep,
    )
    .unwrap();
    assert_eq!(copied.links_not_followed, 1);
    let mut opened = open(&copy);
    assert_eq!(Path::new(&opened.link_states(None)[0].path), shop.part);
    assert_eq!(bodies(&mut opened), expected);

    // A design with stored data of its own takes it along.
    let part = yard.join("part.mitcad");
    let expected = bodies(&mut open(&shop.part));
    let copied = Document::duplicate_file(
        &shop.part,
        &part,
        MockKernel::default(),
        LinkedDesigns::Keep,
    )
    .unwrap();
    assert_eq!(copied.links_not_followed, 0);
    assert_eq!(bodies(&mut open(&part)), expected);
}

#[test]
fn a_duplicate_that_would_lack_something_is_refused() {
    let shop = Shop::new("copy-refused");
    let copy = shop.root.join("copy.mitcad");
    let refused = |source: &Path| {
        let error =
            Document::duplicate_file(source, &copy, MockKernel::default(), LinkedDesigns::Keep)
                .unwrap_err()
                .to_string();
        assert!(!copy.exists(), "{error}");
        error
    };

    let mut newer: Value =
        serde_json::from_str(&std::fs::read_to_string(&shop.assembly).unwrap()).unwrap();
    newer["future_feature"] = json!(1);
    let file = shop.root.join("newer.mitcad");
    std::fs::write(&file, newer.to_string()).unwrap();
    let error = refused(&file);
    assert!(error.contains("newer MitCad"), "{error}");

    // A project's design carried out of it without its stored data.
    let loose = shop.dir.join("loose.mitcad");
    std::fs::copy(&shop.part, &loose).unwrap();
    let error = refused(&loose);
    assert!(error.contains("cannot be read"), "{error}");
}

#[test]
fn a_loaded_design_saved_as_a_copy_keeps_its_links() {
    let shop = Shop::new("copy-version");
    let copy = shop.root.join("assembly v1.mitcad");
    // As a version is read: from its text and store, in no folder.
    let text = std::fs::read_to_string(&shop.assembly).unwrap();
    let store = Project::find(&shop.assembly).unwrap().store();
    let mut version = Document::from_json_in(&text, &store, MockKernel::default()).unwrap();
    let copied = version
        .save_copy(&shop.assembly, &copy, FileFormat::Auto, LinkedDesigns::Keep)
        .unwrap();
    assert_eq!(copied.links_not_followed, 0);
    let links = open(&copy).link_states(None);
    assert_eq!(links[0].path, "parts/part.mitcad");
    assert_eq!(links[0].file.as_ref(), Some(&shop.part));
}

/// An assembly in `Shop` that links `parts/frame.mitcad` and the part, the
/// frame linking the part too and the assembly back; and an empty project
/// `Yard` with a part of its own that is called part.mitcad.
struct Nested {
    shop: Shop,
    frame: PathBuf,
    assembly: PathBuf,
    yard: PathBuf,
}

impl Nested {
    fn new(name: &str) -> Self {
        let shop = Shop::new(name);
        let frame = shop.root.join("parts").join("frame.mitcad");
        let link = |design: &mut Document<MockKernel>, path: &str, from: &Path| {
            let options = InsertOptions {
                link: true,
                base: from.parent().map(Path::to_path_buf),
                ..Default::default()
            };
            design.insert_component(path, &options).unwrap();
        };
        let mut design = Document::new(MockKernel::default());
        link(&mut design, "part.mitcad", &frame);
        link(&mut design, "../assemblies/assembly.mitcad", &frame);
        design.save_file(&frame, FileFormat::Auto).unwrap();
        let assembly = shop.root.join("assemblies").join("top.mitcad");
        let mut design = Document::new(MockKernel::default());
        link(&mut design, "../parts/frame.mitcad", &assembly);
        link(&mut design, "../parts/part.mitcad", &assembly);
        design.save_file(&assembly, FileFormat::Auto).unwrap();
        let yard = shop.dir.join("Yard");
        Project::init(&yard).unwrap();
        std::fs::create_dir_all(yard.join("parts")).unwrap();
        block()
            .doc
            .save_file(&yard.join("parts").join("part.mitcad"), FileFormat::Auto)
            .unwrap();
        Self {
            shop,
            frame,
            assembly,
            yard,
        }
    }

    /// The texts of every design of `Shop`.
    fn originals(&self) -> Vec<String> {
        [
            &self.shop.part,
            &self.shop.assembly,
            &self.frame,
            &self.assembly,
        ]
        .map(|file| std::fs::read_to_string(file).unwrap())
        .to_vec()
    }
}

/// The files a design's links are followed to, none with a problem or
/// changed since the design took its bodies.
fn followed(design: &Document<MockKernel>) -> Vec<PathBuf> {
    design
        .link_states(None)
        .into_iter()
        .map(|link| {
            assert_eq!(link.problem, None, "{}", link.path);
            assert!(!link.changed, "{} is not up to date", link.path);
            assert!(Path::new(&link.path).is_relative(), "{}", link.path);
            link.file.unwrap()
        })
        .collect()
}

#[test]
fn a_duplicate_in_another_project_brings_its_linked_designs() {
    let nested = Nested::new("copy-bring");
    let (shop, yard) = (&nested.shop, &nested.yard);
    let expected = bodies(&mut open(&nested.assembly));
    let originals = nested.originals();
    let own = std::fs::read_to_string(yard.join("parts/part.mitcad")).unwrap();
    let copy = yard.join("sets").join("top.mitcad");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();

    // What the question names, nothing written.
    let listed = crate::designs_to_bring(&nested.assembly, &copy).unwrap();
    assert_eq!(
        listed,
        [
            nested.frame.clone(),
            shop.part.clone(),
            shop.assembly.clone()
        ]
    );
    assert!(!copy.exists());
    assert_eq!(std::fs::read_dir(yard.join("parts")).unwrap().count(), 1);

    let copied = Document::duplicate_file(
        &nested.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Bring,
    )
    .unwrap();
    // The project's own part.mitcad is not written over.
    let frame = yard.join("parts").join("frame.mitcad");
    let part = yard.join("parts").join("part_2.mitcad");
    let assembly = yard.join("parts").join("assembly.mitcad");
    assert_eq!(copied.links_not_followed, 0);
    assert_eq!(
        copied.brought,
        [
            (nested.frame.clone(), frame.clone()),
            (shop.part.clone(), part.clone()),
            (shop.assembly.clone(), assembly.clone()),
        ]
    );
    assert_eq!(
        std::fs::read_to_string(yard.join("parts/part.mitcad")).unwrap(),
        own
    );

    // Every link is followed, also those of the designs brought along.
    let mut opened = open(&copy);
    assert_eq!(followed(&opened), [frame.clone(), part.clone()]);
    assert_eq!(bodies(&mut opened), expected);
    assert_eq!(followed(&open(&frame)), [part.clone(), assembly.clone()]);
    assert_eq!(followed(&open(&assembly)), std::slice::from_ref(&part));
    assert_eq!(
        bodies(&mut open(&part)),
        bodies(&mut open(&shop.part)),
        "the part's stored data came along"
    );

    // The originals are as they were; a change of theirs stays there, and
    // one of the copied part reaches the copy.
    assert_eq!(nested.originals(), originals);
    block().doc.save_file(&shop.part, FileFormat::Auto).unwrap();
    assert!(!open(&copy).link_states(None)[1].changed);
    block().doc.save_file(&part, FileFormat::Auto).unwrap();
    assert!(open(&copy).link_states(None)[1].changed);
}

#[test]
fn the_designs_of_the_project_that_link_a_design_are_listed() {
    let nested = Nested::new("copy-linking");
    let shop = &nested.shop;
    // The part: linked by three designs of its project; Yard's own part of
    // the same name by none.
    assert_eq!(
        crate::designs_linking(&shop.part).unwrap(),
        [
            shop.assembly.clone(),
            nested.assembly.clone(),
            nested.frame.clone()
        ]
    );
    assert_eq!(
        crate::designs_linking(&nested.frame).unwrap(),
        std::slice::from_ref(&nested.assembly)
    );
    assert!(crate::designs_linking(&nested.assembly).unwrap().is_empty());
    let own = nested.yard.join("parts").join("part.mitcad");
    assert!(crate::designs_linking(&own).unwrap().is_empty());
}

#[test]
fn a_linked_design_that_links_the_original_links_the_copy() {
    let nested = Nested::new("copy-loop");
    let (shop, yard) = (&nested.shop, &nested.yard);
    // The assembly copied is the one the frame links back.
    let mut design = open(&shop.assembly);
    let options = InsertOptions {
        link: true,
        base: shop.assembly.parent().map(Path::to_path_buf),
        ..Default::default()
    };
    design
        .insert_component("../parts/frame.mitcad", &options)
        .unwrap();
    design.save_file(&shop.assembly, FileFormat::Auto).unwrap();
    let copy = yard.join("assembly.mitcad");
    let copied = Document::duplicate_file(
        &shop.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Bring,
    )
    .unwrap();
    // The part and the frame: the assembly itself is not copied twice.
    assert_eq!(copied.brought.len(), 2);
    let frame = open(&yard.join("parts").join("frame.mitcad"));
    let files: Vec<_> = frame
        .link_states(None)
        .into_iter()
        .map(|link| link.file.unwrap())
        .collect();
    assert_eq!(files, [yard.join("parts").join("part_2.mitcad"), copy]);
}

#[test]
fn a_loaded_design_saved_into_another_project_brings_its_linked_designs() {
    let nested = Nested::new("copy-version-bring");
    let originals = nested.originals();
    let text = std::fs::read_to_string(&nested.assembly).unwrap();
    let store = Project::find(&nested.assembly).unwrap().store();
    let mut version = Document::from_json_in(&text, &store, MockKernel::default()).unwrap();
    let copy = nested.yard.join("top v1.mitcad");
    assert_eq!(
        version
            .designs_to_bring(&nested.assembly, &copy)
            .unwrap()
            .len(),
        3
    );
    let copied = version
        .save_copy(
            &nested.assembly,
            &copy,
            FileFormat::Auto,
            LinkedDesigns::Bring,
        )
        .unwrap();
    assert_eq!(copied.links_not_followed, 0);
    let parts = nested.yard.join("parts");
    assert_eq!(
        followed(&open(&copy)),
        [parts.join("frame.mitcad"), parts.join("part_2.mitcad")]
    );
    assert_eq!(nested.originals(), originals);
    // In the project the design is in there is nothing to bring.
    let near = nested.shop.root.join("near.mitcad");
    assert!(
        crate::designs_to_bring(&nested.assembly, &near)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn nothing_is_written_when_a_linked_design_cannot_be_brought() {
    let nested = Nested::new("copy-bring-refused");
    let yard = &nested.yard;
    let copy = yard.join("top.mitcad");
    let refused = |copy: &Path| {
        let error = Document::duplicate_file(
            &nested.assembly,
            copy,
            MockKernel::default(),
            LinkedDesigns::Bring,
        )
        .unwrap_err()
        .to_string();
        assert!(!copy.is_file(), "{error}");
        let left = std::fs::read_dir(yard.join("parts")).unwrap().count();
        assert_eq!(left, 1, "{error}");
        error
    };
    // The design itself cannot be written: its place is a folder.
    let taken = yard.join("taken.mitcad");
    std::fs::create_dir_all(&taken).unwrap();
    refused(&taken);
    // The part holds what only a newer MitCad reads.
    let mut newer: Value =
        serde_json::from_str(&std::fs::read_to_string(&nested.shop.part).unwrap()).unwrap();
    newer["future_feature"] = json!(1);
    std::fs::write(&nested.shop.part, newer.to_string()).unwrap();
    let error = refused(&copy);
    assert!(error.contains("part.mitcad cannot be copied"), "{error}");
    // Kept where they are, the linked designs are not read.
    let copied = Document::duplicate_file(
        &nested.assembly,
        &copy,
        MockKernel::default(),
        LinkedDesigns::Keep,
    )
    .unwrap();
    assert_eq!(copied.links_not_followed, 2);
    assert!(copied.brought.is_empty());
}
