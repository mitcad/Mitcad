// SPDX-License-Identifier: MIT
//! Write Block (mitcad#5223): a block, objects and the entire drawing
//! written as drawings of their own with only what their entities use
//! (nested blocks too), a hatch's sources and the external references'
//! paths as the new file has them, read back; and the command line's
//! steps: each source, Retain, Convert to block and Delete from drawing,
//! a file there replaced only after a Yes, the version chosen. With
//! `MITCAD_DXF_PROBE_DIR` set, each source's file in R2000 and R2018 is
//! kept under `5223/` for the strict reader's probe (mitcad#5312).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::write_tests::hatch;
use super::{DxfVersion, WblockPaths, WblockSource, read, version, wblock_drawing, write_wblock};
use crate::blocks::{InsertSpec, Originals};
use crate::command::{CommandLine, Input, Response};
use crate::entity::{Boundary, Common, EntityKind, HatchEdge, Line};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::BlockDef;
use crate::xref::XrefFiles;

const PAPER: &str = "P1";

/// The plan's entities and entries by name.
struct Plan {
    d: Drafting,
    wall: Handle,
    loose: Handle,
    fill: Handle,
    door_ref: Handle,
    door: Handle,
    site: Handle,
}

fn add_layer(d: &mut Drafting, name: &str) -> Handle {
    Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, name)
        .unwrap()
}

fn line_on(
    d: &mut Drafting,
    space: &SpaceId,
    layer: Handle,
    start: [f64; 2],
    end: [f64; 2],
) -> Handle {
    d.add(
        space,
        Common::on(layer),
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

/// A block of its own handle, name and external reference path (empty
/// for none), made straight in the tables.
fn add_block(d: &mut Drafting, name: &str, xref_path: &str) -> Handle {
    let h = d.next_handle();
    let mut block = BlockDef::new(h, name, [0.0, 0.0]);
    block.xref_path = xref_path.to_string();
    d.tables_mut().blocks.insert(block);
    h
}

/// A plan: a wall on Walls; a loose line on Loose; a hatch of the wall and
/// the loose line; a door block (a line on Walls and a bolt block on
/// Inner, nested) placed at 5,5; an external reference `site` placed, and
/// `old` not; a frame block and a line on Titles only in a paper space;
/// a layer Unused nothing uses.
fn plan() -> Plan {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let walls = add_layer(&mut d, "Walls");
    let loose_layer = add_layer(&mut d, "Loose");
    let inner = add_layer(&mut d, "Inner");
    let titles = add_layer(&mut d, "Titles");
    add_layer(&mut d, "Unused");
    let wall = line_on(&mut d, &model, walls, [0.0, 0.0], [10.0, 0.0]);
    let loose = line_on(&mut d, &model, loose_layer, [20.0, 0.0], [30.0, 0.0]);
    let mut kind = hatch(vec![
        HatchEdge::Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        },
        HatchEdge::Line {
            start: [10.0, 0.0],
            end: [0.0, 0.0],
        },
    ]);
    if let EntityKind::Hatch(h) = &mut kind {
        h.associative = true;
        h.loops[0].sources = vec![wall, loose];
    }
    let fill = d.add(&model, Common::on(walls), kind).unwrap();
    // The bolt, nested in the door.
    let bolt_line = line_on(&mut d, &model, inner, [0.0, 0.0], [1.0, 0.0]);
    let (bolt, _) = d
        .define_block(&model, "Bolt", [0.0, 0.0], &[bolt_line], Originals::Convert)
        .unwrap();
    let bolt_ref = d
        .model
        .iter()
        .find(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == bolt))
        .unwrap()
        .handle;
    let leaf = line_on(&mut d, &model, walls, [5.0, 5.0], [5.0, 8.0]);
    let (door, door_ref) = d
        .define_block(
            &model,
            "Door",
            [5.0, 5.0],
            &[leaf, bolt_ref],
            Originals::Convert,
        )
        .unwrap();
    let site = add_block(&mut d, "site", "plans/site.dxf");
    add_block(&mut d, "old", "plans/old.dxf");
    let common = d.new_common();
    d.insert_block(&model, common, &InsertSpec::at(site, [0.0, 0.0]))
        .unwrap();
    // A paper space with a frame block and a line on Titles.
    let paper = SpaceId::Paper(PAPER.to_string());
    d.papers.insert(PAPER.to_string(), Store::new());
    let frame_line = line_on(&mut d, &paper, titles, [0.0, 0.0], [420.0, 0.0]);
    d.define_block(
        &paper,
        "Frame",
        [0.0, 0.0],
        &[frame_line],
        Originals::Convert,
    )
    .unwrap();
    Plan {
        d,
        wall,
        loose,
        fill,
        door_ref: door_ref.unwrap(),
        door,
        site,
    }
}

fn has_layer(d: &Drafting, name: &str) -> bool {
    d.tables.layers.by_name(name).is_some()
}

fn has_block(d: &Drafting, name: &str) -> bool {
    d.tables.blocks.by_name(name).is_some()
}

fn line_of(d: &Drafting, h: Handle) -> ([f64; 2], [f64; 2]) {
    match &d.model.get(h).expect("in the model").kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {}", other.dxf_type()),
    }
}

fn sources(d: &Drafting, h: Handle) -> (Vec<Handle>, bool) {
    match &d.model.get(h).expect("in the model").kind {
        EntityKind::Hatch(hatch) => (
            hatch.loops.iter().flat_map(|l| l.sources.clone()).collect(),
            hatch.associative,
        ),
        other => panic!("not a hatch: {}", other.dxf_type()),
    }
}

/// Written and read back.
fn back(d: &Drafting, source: &WblockSource, version: Option<DxfVersion>) -> Drafting {
    let (bytes, _) = write_wblock(d, source, &WblockPaths::default(), version).unwrap();
    read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting
}

#[test]
fn a_block_is_written_with_its_nested_blocks_and_only_what_it_uses() {
    let p = plan();
    let out = wblock_drawing(&p.d, &WblockSource::Block(p.door), &WblockPaths::default()).unwrap();
    let mut kinds: Vec<&str> = out.model.iter().map(|e| e.kind.dxf_type()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["INSERT", "LINE"]);
    // Its base point is the new drawing's origin.
    let leaf = out
        .model
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Line(_)))
        .unwrap()
        .handle;
    assert_eq!(line_of(&out, leaf), ([0.0, 0.0], [0.0, 3.0]));
    for (name, kept) in [
        ("0", true),
        ("Walls", true),
        ("Inner", true),
        ("Loose", false),
        ("Titles", false),
        ("Unused", false),
    ] {
        assert_eq!(has_layer(&out, name), kept, "{name}");
    }
    for (name, kept) in [
        ("Bolt", true),
        ("Door", false),
        ("Frame", false),
        ("site", false),
        ("old", false),
    ] {
        assert_eq!(has_block(&out, name), kept, "{name}");
    }
    assert!(out.tables.linetypes.by_name("Continuous").is_some());
    assert!(out.tables.text_styles.by_name("Standard").is_some());
    // Read back the same, in each version: nothing left out, and its
    // entities' handles once, not also a block's of the new drawing
    // (mitcad#5033).
    let door = WblockSource::Block(p.door);
    for v in DxfVersion::ALL {
        let (bytes, left) = write_wblock(&p.d, &door, &WblockPaths::default(), Some(v)).unwrap();
        assert!(left.is_empty(), "{v:?}: {left:?}");
        let written = read(&bytes).unwrap();
        assert_eq!(written.handle_clashes, 0, "{v:?}");
        let read = written.drafting;
        assert_eq!(version(&read), v.code());
        assert!(has_block(&read, "Bolt") && !has_block(&read, "Door"));
        assert!(has_layer(&read, "Inner") && !has_layer(&read, "Unused"));
        assert_eq!(read.model.len(), 2, "{v:?}");
    }
    // Without a version, the drawing's own.
    assert_eq!(version(&back(&p.d, &door, None)), version(&p.d));
    // An external reference's drawing is a file already; a block that is
    // not there is refused.
    let paths = WblockPaths::default();
    assert!(wblock_drawing(&p.d, &WblockSource::Block(p.site), &paths).is_err());
    assert!(wblock_drawing(&p.d, &WblockSource::Block(Handle(0x7777)), &paths).is_err());
}

#[test]
fn objects_are_written_from_their_base_point_with_their_hatch_s_sources() {
    let p = plan();
    let source = WblockSource::Objects {
        space: SpaceId::Model,
        handles: vec![p.fill, p.wall, p.door_ref],
        base: [10.0, 0.0],
    };
    let out = wblock_drawing(&p.d, &source, &WblockPaths::default()).unwrap();
    assert_eq!(out.model.len(), 3);
    // In their draw order, moved by the base point.
    let order: Vec<Handle> = out.model.iter().map(|e| e.handle).collect();
    assert_eq!(order, [p.wall, p.fill, p.door_ref]);
    assert_eq!(line_of(&out, p.wall), ([-10.0, 0.0], [0.0, 0.0]));
    // The hatch keeps the source written; the loose line is not.
    assert_eq!(sources(&out, p.fill), (vec![p.wall], true));
    assert!(has_block(&out, "Door") && has_block(&out, "Bolt"));
    assert!(!has_block(&out, "site") && !has_layer(&out, "Loose"));
    // Read back the same, in the drawing's own version, the oldest and the
    // newest.
    for v in [None, Some(DxfVersion::R2000), Some(DxfVersion::R2018)] {
        let read = back(&p.d, &source, v);
        let code = v.map_or_else(|| version(&p.d), |v| v.code().to_string());
        assert_eq!(version(&read), code, "{v:?}");
        assert_eq!(read.model.len(), 3, "{v:?}");
        assert!(has_block(&read, "Door") && has_block(&read, "Bolt"));
        assert_eq!(sources(&read, p.fill), (vec![p.wall], true), "{v:?}");
        assert_eq!(line_of(&read, p.wall), ([-10.0, 0.0], [0.0, 0.0]), "{v:?}");
    }

    // A hatch alone: none of its sources is written, so it follows none.
    let alone = WblockSource::Objects {
        space: SpaceId::Model,
        handles: vec![p.fill],
        base: [0.0, 0.0],
    };
    let out = wblock_drawing(&p.d, &alone, &WblockPaths::default()).unwrap();
    assert_eq!(sources(&out, p.fill), (Vec::new(), false));
    assert!(!has_layer(&out, "Inner") && !has_block(&out, "Door"));

    // Objects of a paper space; none, or one of another space, refused.
    let frame = WblockSource::Objects {
        space: SpaceId::Paper(PAPER.to_string()),
        handles: p.d.papers[PAPER].handles(),
        base: [0.0, 0.0],
    };
    let out = wblock_drawing(&p.d, &frame, &WblockPaths::default()).unwrap();
    assert!(has_block(&out, "Frame") && has_layer(&out, "Titles"));
    for handles in [Vec::new(), vec![p.loose, Handle(0x7777)]] {
        let source = WblockSource::Objects {
            space: SpaceId::Model,
            handles,
            base: [0.0, 0.0],
        };
        assert!(wblock_drawing(&p.d, &source, &WblockPaths::default()).is_err());
    }
}

#[test]
fn the_entire_drawing_is_its_model_space_with_what_it_uses() {
    let p = plan();
    let out = wblock_drawing(&p.d, &WblockSource::Entire, &WblockPaths::default()).unwrap();
    assert_eq!(out.model.len(), p.d.model.len());
    assert!(out.papers.is_empty());
    assert!(has_layer(&out, "Loose") && has_block(&out, "site"));
    assert!(!has_layer(&out, "Titles") && !has_block(&out, "Frame"));
    assert!(!has_layer(&out, "Unused") && !has_block(&out, "old"));
    // Not moved: the origin is the drawing's.
    assert_eq!(line_of(&out, p.loose), ([20.0, 0.0], [30.0, 0.0]));
    assert_eq!(sources(&out, p.fill), (vec![p.wall, p.loose], true));
    // Read back the same, in the drawing's own version, the oldest and the
    // newest.
    for v in [None, Some(DxfVersion::R2000), Some(DxfVersion::R2018)] {
        let read = back(&p.d, &WblockSource::Entire, v);
        let code = v.map_or_else(|| version(&p.d), |v| v.code().to_string());
        assert_eq!(version(&read), code, "{v:?}");
        assert_eq!(read.model.len(), p.d.model.len(), "{v:?}");
        assert!(!has_layer(&read, "Unused") && !has_block(&read, "Frame"));
        assert!(has_block(&read, "Bolt"), "{v:?}");
        let both = vec![p.wall, p.loose];
        assert_eq!(sources(&read, p.fill), (both, true), "{v:?}");
    }
}

#[test]
fn an_external_reference_s_path_is_written_relative_to_the_new_file() {
    let p = plan();
    let design = std::env::temp_dir().join("mitcad-wblock-5223-design");
    let source = WblockSource::Objects {
        space: SpaceId::Model,
        handles: p.d.model.handles(),
        base: [0.0, 0.0],
    };
    let path_in = |folder: Option<PathBuf>| {
        let paths = WblockPaths {
            design: Some(design.clone()),
            folder,
        };
        let out = wblock_drawing(&p.d, &source, &paths).unwrap();
        out.tables.blocks.get(p.site).unwrap().xref_path.clone()
    };
    // In a folder of the design's: up from it.
    assert_eq!(path_in(Some(design.join("out"))), "../plans/site.dxf");
    // Beside the file: as it was.
    assert_eq!(path_in(Some(design.clone())), "plans/site.dxf");
    // In the folder the file is in.
    assert_eq!(path_in(Some(design.join("plans"))), "site.dxf");
    // Without the new file's folder: as the drawing stores it.
    assert_eq!(path_in(None), "plans/site.dxf");
    // Written and read back as a reference.
    let paths = WblockPaths {
        design: Some(design.clone()),
        folder: Some(design.join("out")),
    };
    let (bytes, _) = write_wblock(&p.d, &source, &paths, None).unwrap();
    let read = read(&bytes).unwrap().drafting;
    let site = read.tables.blocks.by_name("site").unwrap();
    assert_eq!(site.xref_path, "../plans/site.dxf");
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

/// Types each input, none refused; the last response.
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
    last.unwrap()
}

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

/// A fresh folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("mitcad-wblock-5223-{name}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn read_file(file: &Path) -> Drafting {
    read(&std::fs::read(file).unwrap()).unwrap().drafting
}

#[test]
fn the_command_line_writes_each_source_and_does_with_the_originals_as_chosen() {
    let dir = folder("line");
    let mut p = plan();
    let d = &mut p.d;
    let mut line = CommandLine::default();

    // Without the caller's leave no file is written.
    let r = type_all(&mut line, d, &["w", "block", "Door"]);
    assert_eq!(prompt(&r), "File name and path");
    let r = typed(&mut line, d, "door");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("cannot do here")),
        "{:?}",
        r.message
    );
    line.input(d, &SpaceId::Model, Input::Cancel);
    line.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));

    // Block: the drawing's blocks offered; `.dxf` added; the drawing's own
    // version.
    let r = typed(&mut line, d, "wblock");
    assert_eq!(prompt(&r), "Source");
    let r = typed(&mut line, d, "block");
    let offered: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(offered, ["Bolt", "Door", "Frame"]);
    let r = type_all(&mut line, d, &["Door", "door"]);
    assert_eq!(prompt(&r), "DXF version");
    type_all(&mut line, d, &[""]);
    let door = read_file(&dir.join("door.dxf"));
    assert!(has_block(&door, "Bolt") && !has_block(&door, "Door"));
    assert_eq!(version(&door), version(d));

    // The file is there: No asks for another name; that one in R2000.
    let r = type_all(&mut line, d, &["w", "block", "Door", "door.dxf"]);
    assert_eq!(prompt(&r), "A file of that name is there. Replace it");
    let r = type_all(&mut line, d, &[""]);
    assert_eq!(prompt(&r), "File name and path");
    let r = typed(&mut line, d, "door.dwg");
    assert!(r.message.is_some(), "a .dwg is refused");
    type_all(&mut line, d, &["door2", "r2000"]);
    assert_eq!(version(&read_file(&dir.join("door2.dxf"))), "AC1015");
    // And Yes replaces it.
    type_all(&mut line, d, &["w", "block", "Bolt", "door2", "yes", ""]);
    assert!(!has_block(&read_file(&dir.join("door2.dxf")), "Bolt"));

    // Objects selected before the command, Convert to block: the file's
    // name is the block's, placed where they were.
    line.selection_mut().set([p.wall, p.fill]);
    let r = typed(&mut line, d, "wblock");
    assert_eq!(prompt(&r), "Source");
    let r = type_all(&mut line, d, &["", "10,0"]);
    assert_eq!(prompt(&r), "Originals", "the selection taken");
    let r = type_all(&mut line, d, &["convert", "piece", ""]);
    assert!(r.message.is_some_and(|m| m.contains("piece.dxf")));
    let piece = d.tables.blocks.by_name("piece").expect("the block made");
    assert_eq!(piece.base, [10.0, 0.0]);
    assert_eq!(piece.entities.len(), 2);
    let piece = piece.handle;
    assert!(!d.model.contains(p.wall) && !d.model.contains(p.fill));
    assert!(d.model.iter().any(|e| matches!(
        &e.kind,
        EntityKind::Insert(i) if i.block == piece && i.at == [10.0, 0.0]
    )));
    let written = read_file(&dir.join("piece.dxf"));
    assert_eq!(written.model.len(), 2);
    // A block of the file's name is there: Convert to block refuses it.
    type_all(&mut line, d, &["w", "objects", "0,0"]);
    line.input(
        d,
        &SpaceId::Model,
        Input::Selection {
            handles: vec![p.loose],
        },
    );
    typed(&mut line, d, "convert");
    let r = typed(&mut line, d, "piece");
    assert!(r.message.is_some(), "a block of that name is there");
    line.input(d, &SpaceId::Model, Input::Cancel);

    // Objects selected at the step, Delete from drawing.
    type_all(&mut line, d, &["w", "objects", "0,0"]);
    line.input(
        d,
        &SpaceId::Model,
        Input::Selection {
            handles: vec![p.loose],
        },
    );
    type_all(&mut line, d, &["delete", "gone", ""]);
    assert!(!d.model.contains(p.loose));
    assert_eq!(read_file(&dir.join("gone.dxf")).model.len(), 1);

    // Retain (the default): the door reference stays.
    type_all(&mut line, d, &["w", "objects", "0,0"]);
    line.input(
        d,
        &SpaceId::Model,
        Input::Selection {
            handles: vec![p.door_ref],
        },
    );
    type_all(&mut line, d, &["", "kept", ""]);
    assert!(d.model.contains(p.door_ref));
    assert!(has_block(&read_file(&dir.join("kept.dxf")), "Door"));

    // Entire drawing: the model space as it is now.
    type_all(&mut line, d, &["w", "entire", "all", ""]);
    let all = read_file(&dir.join("all.dxf"));
    assert_eq!(all.model.len(), d.model.len());
    assert!(!has_block(&all, "Frame"));
    std::fs::remove_dir_all(&dir).unwrap();
}

// --- The strict reader's probe (mitcad#5312) ------------------------------------

/// Keeps a Write Block file for a strict reader's probe when
/// `MITCAD_DXF_PROBE_DIR` is set: `5223/<version>/<name>.dxf`, named in
/// `5223/manifest-<name>-<version>.tsv` (file, version and what it holds,
/// mitcad#5193's form).
fn probe(bytes: &[u8], name: &str, v: DxfVersion, holds: &str) {
    let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
        return;
    };
    let root = PathBuf::from(dir).join("5223");
    let version = v.name();
    std::fs::create_dir_all(root.join(version)).unwrap();
    std::fs::write(root.join(version).join(format!("{name}.dxf")), bytes).unwrap();
    std::fs::write(
        root.join(format!("manifest-{name}-{version}.tsv")),
        format!("file\tversion\tholds\n{version}/{name}.dxf\t{version}\t{holds}\n"),
    )
    .unwrap();
}

/// The plan for the probe: its hatch filling a closed rectangle whose
/// first side is the wall (its source), and no reference of an external
/// drawing that is not there (a reader would say so on opening).
fn probe_plan() -> Plan {
    let mut p = plan();
    let wall = p.wall;
    p.d.model.modify(p.fill, |e| {
        if let EntityKind::Hatch(h) = &mut e.kind {
            let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, -5.0], [0.0, -5.0]];
            h.loops[0].boundary = Boundary::Edges {
                edges: (0..4)
                    .map(|i| HatchEdge::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    })
                    .collect(),
            };
            h.loops[0].sources = vec![wall];
        }
    });
    let site_ref =
        p.d.model
            .iter()
            .find(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == p.site))
            .unwrap()
            .handle;
    assert!(p.d.model.remove(site_ref).is_some());
    p
}

/// Write Block's three sources written in R2000 and R2018 and read back:
/// a block with its nested block, a selection of a nested block's
/// reference, a line and the hatch of it, and the entire drawing; with
/// `MITCAD_DXF_PROBE_DIR` kept for the strict reader's probe.
#[test]
fn write_block_s_files_are_kept_for_the_strict_reader() {
    let p = probe_plan();
    let exports = [
        (
            "block",
            WblockSource::Block(p.door),
            "the block Door written by Write Block: a line and the nested block Bolt",
        ),
        (
            "objects",
            WblockSource::Objects {
                space: SpaceId::Model,
                handles: vec![p.fill, p.wall, p.door_ref],
                base: [10.0, 0.0],
            },
            "objects written by Write Block from a base point: a line, an associative \
             solid hatch of it and a reference of a block with a nested block",
        ),
        (
            "entire",
            WblockSource::Entire,
            "the entire drawing written by Write Block: its model space with the layers \
             and blocks it uses, a hatch and nested blocks",
        ),
    ];
    for v in [DxfVersion::R2000, DxfVersion::R2018] {
        for (name, source, holds) in &exports {
            let (bytes, _) = write_wblock(&p.d, source, &WblockPaths::default(), Some(v))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            probe(&bytes, name, v, holds);
            let read = read(&bytes)
                .unwrap_or_else(|e| panic!("{name} {}: {e}", v.name()))
                .drafting;
            assert_eq!(version(&read), v.code(), "{name}");
            assert!(has_block(&read, "Bolt"), "{name} {}", v.name());
            match *name {
                "block" => {
                    assert_eq!(read.model.len(), 2, "{}", v.name());
                    assert!(!has_block(&read, "Door"));
                }
                "objects" => {
                    assert_eq!(read.model.len(), 3, "{}", v.name());
                    assert!(has_block(&read, "Door"));
                    assert_eq!(sources(&read, p.fill), (vec![p.wall], true));
                    assert_eq!(line_of(&read, p.wall), ([-10.0, 0.0], [0.0, 0.0]));
                }
                _ => {
                    assert_eq!(read.model.len(), p.d.model.len(), "{}", v.name());
                    assert!(!has_block(&read, "site") && !has_block(&read, "Frame"));
                    assert_eq!(sources(&read, p.fill), (vec![p.wall], true));
                }
            }
        }
    }
}
