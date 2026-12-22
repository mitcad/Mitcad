// SPDX-License-Identifier: MIT
//! Blocks of another drawing file (mitcad#5810): the blocks offered, a
//! file's block copied in with the blocks it holds and the layers and line
//! types they use, the drawing's own block of a name kept, a block holding
//! an external reference refused, the unit's scale; and Insert on the
//! command line taking a block typed by name (as the drawing has it, in
//! another case, with spaces around it) or from a `.dxf`, `.dwg` or
//! `.mitcad` file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::blocks::Originals;
use crate::command::{CommandLine, Input, Response};
use crate::entity::{Circle, EntityKind, Line, LinetypeRef};
use crate::header::Measurement;
use crate::units::{DrawingUnits, Units};
use crate::xref::{DesignReader, XrefFiles};

/// Adds an entity to the model space.
fn add(d: &mut Drafting, layer: Option<Handle>, linetype: LinetypeRef, kind: EntityKind) -> Handle {
    let mut common = d.new_common();
    if let Some(layer) = layer {
        common.layer = layer;
    }
    common.linetype = linetype;
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn line(start: [f64; 2], end: [f64; 2]) -> EntityKind {
    EntityKind::Line(Line { start, end })
}

/// A drawing in `units` with the blocks `Inner` (a line on layer Hinges
/// in the line type ACAD_ISO02W100), `A` (a line on layer Parts, whose
/// line type is HIDDEN, and a reference of Inner), `B` (a circle on
/// Parts), an anonymous block, an external reference `site`, a block
/// `site|Door` it brought and `Ref` (a reference of `site`); its model
/// space empty.
fn source_in(units: DrawingUnits) -> Drafting {
    let mut d = Drafting::new_in(units, Handle(1));
    let mut seed = d.seed;
    let tables = d.tables_mut();
    let hidden = tables
        .load_linetype(&mut seed, "HIDDEN", Measurement::Metric)
        .unwrap();
    let iso = tables
        .load_linetype(&mut seed, "ACAD_ISO02W100", Measurement::Metric)
        .unwrap();
    let parts = tables.add_layer(&mut seed, "Parts").unwrap();
    let hinges = tables.add_layer(&mut seed, "Hinges").unwrap();
    tables.layers.get_mut(parts).unwrap().linetype = hidden;
    d.seed = seed;

    let hinge = add(
        &mut d,
        Some(hinges),
        LinetypeRef::Handle(iso),
        line([0.0, 0.0], [0.0, 5.0]),
    );
    let (inner, _) = d
        .define_block(
            &SpaceId::Model,
            "Inner",
            [0.0, 0.0],
            &[hinge],
            Originals::Delete,
        )
        .unwrap();
    let leaf = add(
        &mut d,
        Some(parts),
        LinetypeRef::ByLayer,
        line([0.0, 0.0], [10.0, 0.0]),
    );
    let common = d.new_common();
    let held = d
        .insert_block(&SpaceId::Model, common, &InsertSpec::at(inner, [10.0, 0.0]))
        .unwrap();
    d.define_block(
        &SpaceId::Model,
        "A",
        [0.0, 0.0],
        &[leaf, held],
        Originals::Delete,
    )
    .unwrap();
    let round = add(
        &mut d,
        Some(parts),
        LinetypeRef::ByLayer,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 4.0,
        }),
    );
    d.define_block(
        &SpaceId::Model,
        "B",
        [0.0, 0.0],
        &[round],
        Originals::Delete,
    )
    .unwrap();

    let anonymous = d.next_handle();
    let mut def = BlockDef::new(anonymous, "*U1", [0.0, 0.0]);
    def.anonymous = true;
    d.tables_mut().blocks.insert(def);
    let site = d.next_handle();
    let mut def = BlockDef::new(site, "site", [0.0, 0.0]);
    def.xref_path = "plans/site.dxf".to_string();
    d.tables_mut().blocks.insert(def);
    let brought = d.next_handle();
    d.tables_mut()
        .blocks
        .insert(BlockDef::new(brought, "site|Door", [0.0, 0.0]));
    let common = d.new_common();
    let reference = d
        .insert_block(&SpaceId::Model, common, &InsertSpec::at(site, [0.0, 0.0]))
        .unwrap();
    d.define_block(
        &SpaceId::Model,
        "Ref",
        [0.0, 0.0],
        &[reference],
        Originals::Delete,
    )
    .unwrap();
    d
}

fn source() -> Drafting {
    source_in(DrawingUnits::default())
}

fn names(blocks: &[&BlockDef]) -> Vec<String> {
    blocks.iter().map(|b| b.name.clone()).collect()
}

fn block_names(d: &Drafting) -> Vec<String> {
    let mut out: Vec<String> = d.tables.blocks.iter().map(|b| b.name.clone()).collect();
    out.sort();
    out
}

fn references(d: &Drafting) -> usize {
    d.model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Insert(_)))
        .count()
}

#[test]
fn the_blocks_offered_leave_out_anonymous_ones_and_external_references() {
    let d = source();
    assert_eq!(
        names(&insertable_blocks(&d)),
        ["A", "B", "Inner", "Ref"],
        "neither *U1 nor site nor site|Door"
    );
    assert!(insertable_named(&d, "  inner ").is_some());
    assert!(insertable_named(&d, "site").is_none());
    assert!(insertable_named(&d, "site|Door").is_none());
}

#[test]
fn a_files_block_comes_with_the_block_it_holds_its_layers_and_line_types() {
    let source = source();
    let before = block_names(&source);
    let mut d = Drafting::new();
    let imported = import_block(&mut d, &SpaceId::Model, &source, "a").unwrap();
    assert!(!imported.kept);
    assert_eq!(imported.scale, 1.0);
    let a = d.tables.blocks.get(imported.block).unwrap();
    assert_eq!(a.name, "A");
    assert_eq!(a.entities.len(), 2);
    let inner = d.tables.blocks.by_name("Inner").expect("the block A holds");
    assert_eq!(inner.entities.len(), 1);
    assert!(d.tables.blocks.by_name("B").is_none(), "only what A needs");
    // The layers and line types they use, merged by name.
    let parts = d.tables.layers.by_name("Parts").expect("layer Parts");
    let hidden = d
        .tables
        .linetypes
        .by_name("HIDDEN")
        .expect("line type HIDDEN");
    assert_eq!(parts.linetype, hidden.handle);
    assert!(d.tables.layers.by_name("Hinges").is_some());
    let iso = d.tables.linetypes.by_name("ACAD_ISO02W100").unwrap().handle;
    let hinge = inner.entities.iter().next().unwrap();
    assert_eq!(hinge.common.linetype, LinetypeRef::Handle(iso));
    // Nothing placed, no space of the copy's left, nothing linked.
    assert!(d.model.is_empty());
    assert!(d.papers.keys().all(|k| !k.starts_with("*INSERT")));
    assert!(d.tables.blocks.iter().all(|b| !is_xref(b)));
    // The file's drawing is as it was.
    assert_eq!(block_names(&source), before);
    assert!(source.papers.keys().all(|k| !k.starts_with("*INSERT")));
}

#[test]
fn a_name_the_drawing_has_keeps_the_drawings_own_block() {
    let source = source();
    let mut d = Drafting::new();
    let own = add(
        &mut d,
        None,
        LinetypeRef::ByLayer,
        line([0.0, 0.0], [1.0, 1.0]),
    );
    let (b, _) = d
        .define_block(&SpaceId::Model, "b", [0.0, 0.0], &[own], Originals::Delete)
        .unwrap();
    let imported = import_block(&mut d, &SpaceId::Model, &source, "B").unwrap();
    assert!(imported.kept);
    assert_eq!(imported.block, b);
    assert_eq!(imported.scale, 1.0);
    assert_eq!(d.tables.blocks.get(b).unwrap().entities.len(), 1);
    assert!(d.tables.layers.by_name("Parts").is_none(), "nothing copied");
}

#[test]
fn a_block_holding_an_external_reference_or_none_of_the_name_is_refused() {
    let source = source();
    let mut d = Drafting::new();
    let why = import_block(&mut d, &SpaceId::Model, &source, "Ref").unwrap_err();
    assert!(why.contains("external reference"), "{why}");
    let why = import_block(&mut d, &SpaceId::Model, &source, "site").unwrap_err();
    assert!(why.contains("no block of that name"), "{why}");
    assert_eq!(block_names(&d), block_names(&Drafting::new()));
}

#[test]
fn a_block_of_an_inch_file_keeps_its_size_in_a_millimetre_drawing() {
    let source = source_in(DrawingUnits::of(Units::Inches));
    let mut d = Drafting::new();
    let imported = import_block(&mut d, &SpaceId::Model, &source, "B").unwrap();
    assert!((imported.scale - 25.4).abs() < 1e-12);
    assert!((unit_scale(&source, &d, &SpaceId::Paper("A".into())) - 25.4).abs() < 1e-12);
}

// --- The command line ---------------------------------------------------------

fn typed(line: &mut CommandLine, d: &mut Drafting, text: &str) -> Response {
    let input = if text.is_empty() {
        Input::Enter
    } else {
        Input::Text {
            text: text.to_string(),
            cursor: None,
        }
    };
    line.input(d, &SpaceId::Model, input)
}

/// Types each input; none refused.
fn type_all(line: &mut CommandLine, d: &mut Drafting, inputs: &[&str]) -> Response {
    let mut last = None;
    for text in inputs {
        let r = typed(line, d, text);
        assert!(
            r.message.is_none() || r.ended.is_some(),
            "“{text}”: {:?}",
            r.message
        );
        last = Some(r);
    }
    last.expect("an input")
}

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

/// The reported case: a block made with Block (`B`), then Insert with its
/// name typed as the drawing has it, in another case and with spaces
/// around it; each places a reference.
#[test]
fn a_block_name_typed_at_insert_is_found_in_any_case_and_with_spaces() {
    let mut d = Drafting::new();
    add(
        &mut d,
        None,
        LinetypeRef::ByLayer,
        line([0.0, 0.0], [10.0, 0.0]),
    );
    let mut line = CommandLine::default();
    type_all(
        &mut line,
        &mut d,
        &["b", "Door", "0,0", "window", "-1,-1", "20,5", "", ""],
    );
    assert!(d.tables.blocks.by_name("Door").is_some());
    assert_eq!(references(&d), 1, "the line converted into a reference");
    for (i, name) in ["Door", "door", "  Door  ", "DOOR"].into_iter().enumerate() {
        let r = typed(&mut line, &mut d, "i");
        assert_eq!(prompt(&r), "Block name");
        let r = typed(&mut line, &mut d, name);
        assert!(r.message.is_none(), "“{name}”: {:?}", r.message);
        assert_eq!(prompt(&r), "Insertion point", "“{name}”");
        let r = type_all(&mut line, &mut d, &["50,50", "", ""]);
        assert!(r.ended.is_some(), "“{name}”");
        assert_eq!(references(&d), i + 2, "“{name}”");
    }
    // A name the drawing lacks is refused in words, the step kept.
    typed(&mut line, &mut d, "i");
    let r = typed(&mut line, &mut d, "Window");
    assert_eq!(
        r.message.as_deref(),
        Some("The drawing has no block of that name.")
    );
    assert_eq!(prompt(&r), "Block name");
    line.input(&mut d, &SpaceId::Model, Input::Cancel);
}

/// A fresh folder of the test's own.
fn temp_folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("mitcad-blocks-5810-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    dir
}

fn write_dxf(file: &Path, d: &Drafting) {
    std::fs::write(
        file,
        crate::dxf::write(d, &crate::dxf::WriteOptions::default()),
    )
    .unwrap();
}

/// A second drawing with the one block `C` (a line on layer 0).
fn other() -> Drafting {
    let mut d = Drafting::new();
    let l = add(
        &mut d,
        None,
        LinetypeRef::ByLayer,
        line([0.0, 0.0], [3.0, 0.0]),
    );
    d.define_block(&SpaceId::Model, "C", [0.0, 0.0], &[l], Originals::Delete)
        .unwrap();
    d
}

/// A reader of designs that gives two drawings for any file: Drawing1
/// (the blocks of [`source`]) and Drawing2 (`C`).
fn designs() -> DesignReader {
    DesignReader(Arc::new(|_: &Path| {
        Ok(vec![
            SourceDrawing {
                id: "D1".to_string(),
                name: "Drawing1".to_string(),
                drafting: Some(Arc::new(source())),
            },
            SourceDrawing {
                id: "D2".to_string(),
                name: "Drawing2".to_string(),
                drafting: Some(Arc::new(other())),
            },
        ])
    }))
}

#[test]
fn insert_takes_a_block_of_a_dxf_dwg_or_design_file_typed_at_block_name() {
    let dir = temp_folder("line");
    let dxf = dir.join("parts").join("parts.dxf");
    write_dxf(&dxf, &source());
    let dwg = dir.join("parts").join("parts.dwg");
    crate::dwg::write_file(&source(), &crate::dxf::WriteOptions::default(), None, &dwg).unwrap();
    let design = dir.join("parts").join("library.mitcad");
    std::fs::write(&design, "{}").unwrap();
    let dxf_bytes = std::fs::read(&dxf).unwrap();
    let mut d = Drafting::new();
    let mut line = CommandLine::default();

    // Without the caller's leave no file is read: a path is no block name.
    typed(&mut line, &mut d, "i");
    let r = typed(&mut line, &mut d, "parts/parts.dxf");
    assert_eq!(
        r.message.as_deref(),
        Some("The drawing has no block of that name.")
    );
    line.input(&mut d, &SpaceId::Model, Input::Cancel);

    line.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        designs: Some(designs()),
        ..XrefFiles::default()
    }));
    // A file that is not there is refused in words.
    typed(&mut line, &mut d, "i");
    let r = typed(&mut line, &mut d, "parts/none.dxf");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("no .dxf, .dwg or .mitcad file")),
        "{:?}",
        r.message
    );

    // The DXF file's B, by its name in the file in another case.
    let r = typed(&mut line, &mut d, "parts/parts.dxf");
    assert_eq!(prompt(&r), "Block name in the file");
    let r = typed(&mut line, &mut d, "x");
    assert_eq!(
        r.message.as_deref(),
        Some("The file has no block of that name.")
    );
    let r = typed(&mut line, &mut d, "b");
    assert_eq!(prompt(&r), "Insertion point");
    let r = type_all(&mut line, &mut d, &["10,10", "", ""]);
    assert!(r.ended.is_some());
    assert!(r.message.is_none(), "{:?}", r.message);
    assert!(d.tables.blocks.by_name("B").is_some());
    assert!(d.tables.layers.by_name("Parts").is_some());
    assert_eq!(references(&d), 1);
    assert!(
        d.tables.blocks.iter().all(|b| !is_xref(b)),
        "nothing linked"
    );
    assert_eq!(
        std::fs::read(&dxf).unwrap(),
        dxf_bytes,
        "the file unchanged"
    );

    // The DWG file's A with the block it holds.
    type_all(
        &mut line,
        &mut d,
        &["i", "parts/parts.dwg", "A", "30,30", "", ""],
    );
    assert_eq!(d.tables.blocks.by_name("A").unwrap().entities.len(), 2);
    assert!(d.tables.blocks.by_name("Inner").is_some());
    assert_eq!(references(&d), 2);

    // A design: its drawing asked (two have blocks), then its only block
    // offered as the default.
    typed(&mut line, &mut d, "i");
    let r = typed(&mut line, &mut d, "parts/library.mitcad");
    assert_eq!(prompt(&r), "Drawing of the design");
    let r = typed(&mut line, &mut d, "Drawing3");
    assert!(r.message.is_some());
    let r = typed(&mut line, &mut d, "drawing2");
    assert_eq!(prompt(&r), "Block name in the file");
    assert_eq!(r.prompt.as_ref().unwrap().default.as_deref(), Some("C"));
    let r = type_all(&mut line, &mut d, &["", "60,60", "", ""]);
    assert!(r.ended.is_some());
    assert!(d.tables.blocks.by_name("C").is_some());
    assert_eq!(references(&d), 3);

    // A file block whose name the drawing has: its own is placed, said so.
    let own = d.tables.blocks.by_name("B").unwrap().handle;
    let blocks = d.tables.blocks.iter().count();
    let r = type_all(
        &mut line,
        &mut d,
        &["i", "parts/library.mitcad", "D1", "B", "80,80", "", ""],
    );
    assert!(r.ended.is_some());
    assert_eq!(r.message.as_deref(), Some(KEPT));
    assert_eq!(d.tables.blocks.iter().count(), blocks);
    let placed = d
        .model
        .iter()
        .filter(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == own))
        .count();
    assert_eq!(placed, 2);
}
