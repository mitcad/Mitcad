// SPDX-License-Identifier: MIT
//! External references (mitcad#4755): attached with their entries named
//! as the reference's and scaled to the drawing's unit, reloaded,
//! detached with their references, bound both ways; the path stored
//! relative to the design's folder; the reference's block and flags going
//! round through DXF without its entities. Since mitcad#5192: an opened
//! file's references loaded from their files, the drawing's base point,
//! nested references, a loop refused, the further styles named as the
//! reference's.

use std::path::Path;

use super::*;
use crate::blocks::InsertSpec;
use crate::dxf::{WriteOptions, read, write};
use crate::entity::{Insert, Line};
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::units::{DrawingUnits, Units};

/// A plan in inches: a wall line on layer Walls, a door block of one line
/// on layer Doors and a reference of it.
fn plan() -> Drafting {
    let mut d = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    let mut seed = d.seed;
    let walls = d.tables_mut().add_layer(&mut seed, "Walls").unwrap();
    let doors = d.tables_mut().add_layer(&mut seed, "Doors").unwrap();
    d.seed = seed;
    let mut wall = d.new_common();
    wall.layer = walls;
    d.add(
        &SpaceId::Model,
        wall,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [100.0, 0.0],
        }),
    )
    .unwrap();
    let mut leaf = d.new_common();
    leaf.layer = doors;
    let door = d
        .add(
            &SpaceId::Model,
            leaf,
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [0.0, 36.0],
            }),
        )
        .unwrap();
    d.define_block(
        &SpaceId::Model,
        "Door",
        [0.0, 0.0],
        &[door],
        crate::blocks::Originals::Convert,
    )
    .unwrap();
    d
}

/// A millimeter drawing with a reference of the plan attached as `Site`.
fn host() -> (Drafting, Loaded) {
    let mut d = Drafting::new();
    let loaded = attach(&mut d, "Site", "plans/site.dxf", &plan(), false).unwrap();
    (d, loaded)
}

fn names<T: TableEntry>(table: &Table<T>) -> Vec<String> {
    let mut out: Vec<String> = table.iter().map(|e| e.name().to_string()).collect();
    out.sort();
    out
}

fn lines(block: &BlockDef) -> Vec<[[f64; 2]; 2]> {
    block
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some([l.start, l.end]),
            _ => None,
        })
        .collect()
}

#[test]
fn an_attached_drawing_is_a_block_of_its_model_space_with_its_entries_named_as_its() {
    let (d, loaded) = host();
    assert_eq!((loaded.entities, loaded.left_out), (2, 0));
    let block = d.tables.blocks.get(loaded.block).unwrap();
    assert_eq!(block.name, "Site");
    assert_eq!(block.xref_path, "plans/site.dxf");
    assert!(is_xref(block) && !block.overlay);
    // Inches to millimeters.
    assert_eq!(lines(block), vec![[[0.0, 0.0], [2540.0, 0.0]]]);
    let layers = names(&d.tables.layers);
    assert!(layers.contains(&"Site|Walls".to_string()), "{layers:?}");
    assert!(layers.contains(&"Site|Doors".to_string()), "{layers:?}");
    // Layer 0 and Continuous are the drawing's own.
    assert!(!layers.iter().any(|n| n.eq_ignore_ascii_case("Site|0")));
    assert!(
        !names(&d.tables.linetypes)
            .iter()
            .any(|n| n.eq_ignore_ascii_case("Site|Continuous"))
    );
    // The door block came as the reference's, its reference in the
    // content pointing at it.
    let door = d
        .tables
        .blocks
        .by_name("Site|Door")
        .expect("the door block");
    assert!(block.entities.iter().any(|e| matches!(
        &e.kind,
        EntityKind::Insert(Insert { block: b, .. }) if *b == door.handle
    )));
    // Its definition as drawn; its reference scaled to millimeters.
    assert_eq!(lines(door), vec![[[0.0, 0.0], [0.0, 36.0]]]);
    let scaled = block.entities.iter().any(|e| match &e.kind {
        EntityKind::Insert(i) => (i.scale[0] - 25.4).abs() < 1e-9,
        _ => false,
    });
    assert!(scaled);
    // A second reference of the same name is refused in words.
    let mut d = d;
    assert!(attach(&mut d, "Site", "plans/site.dxf", &plan(), false).is_err());
    assert!(attach(&mut d, "Other", " ", &plan(), false).is_err());
}

#[test]
fn reloading_takes_the_new_content_and_drops_what_the_drawing_no_longer_has() {
    let (mut d, loaded) = host();
    let common = d.new_common();
    let reference = d
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(loaded.block, [0.0, 0.0]),
        )
        .unwrap();
    // The plan without its door: one line on Walls.
    let mut changed = plan();
    let gone: Vec<Handle> = changed
        .model
        .iter()
        .filter(|e| !matches!(e.kind, EntityKind::Line(_)))
        .map(|e| e.handle)
        .collect();
    changed.model.remove_many(&gone);
    let again = reload(&mut d, loaded.block, &changed).unwrap();
    assert_eq!(again.entities, 1);
    let layers = names(&d.tables.layers);
    assert!(layers.contains(&"Site|Walls".to_string()));
    assert!(!layers.contains(&"Site|Doors".to_string()), "{layers:?}");
    assert!(d.tables.blocks.by_name("Site|Door").is_none());
    // The reference stays, its extent the new content's.
    let r = d.model.get(reference).unwrap();
    let EntityKind::Insert(i) = &r.kind else {
        panic!("a reference");
    };
    assert_eq!(i.block, loaded.block);
    // A block that is no reference is refused.
    let plain = d.next_handle();
    d.tables_mut()
        .blocks
        .insert(BlockDef::new(plain, "Plain", [0.0, 0.0]));
    assert!(reload(&mut d, plain, &changed).is_err());
}

#[test]
fn detaching_takes_the_block_its_entries_and_every_reference_out() {
    let (mut d, loaded) = host();
    let common = d.new_common();
    d.insert_block(
        &SpaceId::Model,
        common.clone(),
        &InsertSpec::at(loaded.block, [0.0, 0.0]),
    )
    .unwrap();
    // A block of the drawing holding a reference of it.
    let inner = d
        .insert_block(
            &SpaceId::Model,
            common.clone(),
            &InsertSpec::at(loaded.block, [10.0, 0.0]),
        )
        .unwrap();
    let (holder, _) = d
        .define_block(
            &SpaceId::Model,
            "Holder",
            [0.0, 0.0],
            &[inner],
            crate::blocks::Originals::Delete,
        )
        .unwrap();
    // A wall of the drawing drawn on the reference's layer keeps it.
    let walls = d.tables.layers.by_name("Site|Walls").unwrap().handle;
    let mut on_walls = common;
    on_walls.layer = walls;
    d.add(
        &SpaceId::Model,
        on_walls,
        EntityKind::Line(Line {
            start: [0.0, 5.0],
            end: [1.0, 5.0],
        }),
    )
    .unwrap();
    let gone = detach(&mut d, loaded.block).unwrap();
    assert_eq!(gone, 2);
    assert!(d.tables.blocks.get(loaded.block).is_none());
    assert!(d.tables.blocks.get(holder).unwrap().entities.is_empty());
    assert!(d.tables.blocks.by_name("Site|Door").is_none());
    let layers = names(&d.tables.layers);
    assert!(layers.contains(&"Site|Walls".to_string()));
    assert!(!layers.contains(&"Site|Doors".to_string()));
    assert!(
        d.model
            .iter()
            .all(|e| !matches!(&e.kind, EntityKind::Insert(i) if i.block == loaded.block))
    );
}

#[test]
fn binding_renames_the_entries_apart_or_merges_them_by_name() {
    // Bind: Site$0$Walls, and Site$1$Doors past an entry the drawing has.
    let (mut d, loaded) = host();
    let mut seed = d.seed;
    d.tables_mut().add_layer(&mut seed, "Site$0$Doors").unwrap();
    d.seed = seed;
    bind(&mut d, loaded.block, BindMode::Bind, None).unwrap();
    let block = d.tables.blocks.get(loaded.block).unwrap();
    assert!(!is_xref(block));
    assert_eq!(block.name, "Site");
    let layers = names(&d.tables.layers);
    assert!(layers.contains(&"Site$0$Walls".to_string()), "{layers:?}");
    assert!(layers.contains(&"Site$1$Doors".to_string()), "{layers:?}");
    assert!(!layers.iter().any(|n| n.contains('|')), "{layers:?}");
    assert!(d.tables.blocks.by_name("Site$0$Door").is_some());
    assert!(bind(&mut d, loaded.block, BindMode::Bind, None).is_err());

    // Insert: the entries by their own names, the drawing's Walls kept.
    let (mut d, loaded) = host();
    let mut seed = d.seed;
    let walls = d.tables_mut().add_layer(&mut seed, "Walls").unwrap();
    d.seed = seed;
    assert!(bind(&mut d, loaded.block, BindMode::Insert, None).is_err());
    bind(&mut d, loaded.block, BindMode::Insert, Some(&plan())).unwrap();
    let block = d.tables.blocks.get(loaded.block).unwrap();
    assert!(!is_xref(block));
    let layers = names(&d.tables.layers);
    assert!(!layers.iter().any(|n| n.contains('|')), "{layers:?}");
    assert!(layers.contains(&"Doors".to_string()));
    assert!(
        block
            .entities
            .iter()
            .any(|e| matches!(e.kind, EntityKind::Line(_)) && e.common.layer == walls)
    );
    assert!(d.tables.blocks.by_name("Door").is_some());
    assert!(d.tables.blocks.by_name("Site|Door").is_none());
}

#[test]
fn the_path_is_stored_relative_to_the_designs_folder_where_it_can_be() {
    let root = if cfg!(windows) { "C:\\" } else { "/" };
    let root = Path::new(root);
    let base = root.join("projects").join("house");
    let beside = base.join("plans").join("site.dxf");
    assert_eq!(stored_path(&beside, Some(&base)), "plans/site.dxf");
    let up = root.join("projects").join("shared").join("grid.dwg");
    assert_eq!(stored_path(&up, Some(&base)), "../shared/grid.dwg");
    assert_eq!(resolved("plans/site.dxf", Some(&base)), beside);
    assert_eq!(resolved(&slashed(&up), Some(&base)), up);
    // Without a folder, or with a relative file, as given.
    assert_eq!(stored_path(Path::new("a/b.dxf"), Some(&base)), "a/b.dxf");
    assert_eq!(stored_path(&up, None), slashed(&up));
    if cfg!(windows) {
        let other = Path::new("D:\\plans\\site.dxf");
        assert_eq!(stored_path(other, Some(&base)), "D:/plans/site.dxf");
    }
    let d = Drafting::new();
    assert_eq!(free_name(&d, &beside).as_deref(), Some("site"));
    assert_eq!(free_name(&d, Path::new("a=b.dxf")).as_deref(), None);
}

#[test]
fn a_reference_goes_round_through_dxf_as_a_block_with_its_path_and_flags() {
    let (mut d, loaded) = host();
    d.tables_mut().blocks.get_mut(loaded.block).unwrap().overlay = true;
    let text = write(&d, &WriteOptions::default());
    let back = read(text.as_bytes()).unwrap().drafting;
    let block = back.tables.blocks.by_name("Site").unwrap();
    assert_eq!(block.xref_path, "plans/site.dxf");
    assert!(block.overlay);
    // A file holds none of its entities; its drawing's entries stay.
    assert!(block.entities.is_empty());
    assert!(back.tables.layers.by_name("Site|Walls").is_some());
    // The dependent entries are marked so (DXF 70, 16 and 32).
    assert!(text.contains("Site|Walls\n 70\n48\n"), "{text}");
    // So is the block its drawing brought, written without its entities.
    let door = back.tables.blocks.by_name("Site|Door").unwrap();
    assert!(door.entities.is_empty());
}

// --- The command line ---------------------------------------------------------

/// One typed input; its refusal, if any.
fn typed(
    line: &mut crate::command::CommandLine,
    d: &mut Drafting,
    text: &str,
) -> crate::command::Response {
    let input = if text.is_empty() {
        crate::command::Input::Enter
    } else {
        crate::command::Input::Text {
            text: text.to_string(),
            cursor: None,
        }
    };
    line.input(d, &SpaceId::Model, input)
}

/// Types each input, none refused.
fn type_all(line: &mut crate::command::CommandLine, d: &mut Drafting, inputs: &[&str]) {
    for text in inputs {
        let r = typed(line, d, text);
        // A command that ended says what it did; a refusal keeps it running.
        assert!(
            r.message.is_none() || r.ended.is_some(),
            "“{text}”: {:?}",
            r.message
        );
    }
}

#[test]
fn the_command_line_attaches_reloads_binds_and_detaches() {
    let dir = std::env::temp_dir().join(format!("mitcad-xref-4755-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("plans")).unwrap();
    let file = dir.join("plans").join("site.dxf");
    std::fs::write(&file, write(&plan(), &WriteOptions::default())).unwrap();
    let mut d = Drafting::new();
    let mut line = crate::command::CommandLine::default();

    // Without the caller's leave no file is read.
    let r = typed(&mut line, &mut d, "xattach");
    assert_eq!(r.prompt.unwrap().prompt, "Drawing file to attach");
    let r = typed(&mut line, &mut d, "plans/site.dxf");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("cannot open here")),
        "{:?}",
        r.message
    );
    typed(&mut line, &mut d, "");
    line.input(&mut d, &SpaceId::Model, crate::command::Input::Cancel);

    // XA: the file in the design's folder, an overlay, at 10,10, scale 2.
    line.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));
    type_all(&mut line, &mut d, &["xa"]);
    let r = typed(&mut line, &mut d, "plans/none.dxf");
    assert!(r.message.is_some(), "a file that is not there is refused");
    type_all(
        &mut line,
        &mut d,
        &["plans/site.dxf", "overlay", "10,10", "2", ""],
    );
    let site = d.tables.blocks.by_name("site").expect("the reference site");
    assert!(is_xref(site));
    assert!(site.overlay);
    assert_eq!(site.xref_path, "plans/site.dxf");
    assert_eq!(site.entities.len(), 2);
    let block = site.handle;
    let reference = d
        .model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Insert(Insert {
                block: b,
                at,
                scale,
                ..
            }) if *b == block => Some((*at, *scale)),
            _ => None,
        })
        .expect("its reference");
    assert_eq!(reference.0, [10.0, 10.0]);
    assert_eq!(reference.1[0], 2.0);

    // XREF Reload: the only reference offered; the file changed.
    let mut changed = plan();
    let doors: Vec<Handle> = changed
        .model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Insert(_)))
        .map(|e| e.handle)
        .collect();
    changed.model.remove_many(&doors);
    std::fs::write(&file, write(&changed, &WriteOptions::default())).unwrap();
    let r = typed(&mut line, &mut d, "xref");
    assert_eq!(r.prompt.unwrap().prompt, "External references");
    let r = typed(&mut line, &mut d, "reload");
    assert_eq!(r.prompt.unwrap().default.as_deref(), Some("site"));
    type_all(&mut line, &mut d, &[""]);
    assert_eq!(d.tables.blocks.get(block).unwrap().entities.len(), 1);

    // XR Bind, Bind: a block of the drawing, its layer kept apart.
    type_all(&mut line, &mut d, &["xr", "bind", "site", ""]);
    assert!(!is_xref(d.tables.blocks.get(block).unwrap()));
    assert!(d.tables.layers.by_name("site$0$Walls").is_some());
    let r = typed(&mut line, &mut d, "xref");
    assert!(r.message.is_none());
    type_all(&mut line, &mut d, &["detach"]);
    let r = typed(&mut line, &mut d, "site");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("no external reference")),
        "{:?}",
        r.message
    );
    line.input(&mut d, &SpaceId::Model, crate::command::Input::Cancel);

    // Attached again and detached: the block and its reference go.
    type_all(
        &mut line,
        &mut d,
        &["xattach", "plans/site.dxf", "", "", "", ""],
    );
    let again = d
        .tables
        .blocks
        .by_name("site (2)")
        .expect("a free name")
        .handle;
    type_all(&mut line, &mut d, &["xref", "detach", "site (2)"]);
    assert!(d.tables.blocks.get(again).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

// --- Opened files, base points, nested references (mitcad#5192) ---------------

/// A fresh folder of the test's own.
fn temp_folder(name: &str) -> std::path::PathBuf {
    let name = format!("mitcad-xref-5192-{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a drawing as a DXF file, its folder made.
fn write_file(file: &Path, d: &Drafting) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, write(d, &WriteOptions::default())).unwrap();
}

/// A DXF text read back.
fn read_written(text: &str) -> Drafting {
    read(text.as_bytes()).unwrap().drafting
}

/// Attaches `source` to `d` as `name` with its path `path` and places one
/// reference of it at the origin.
fn attach_placed(d: &mut Drafting, name: &str, path: &str, source: &Drafting, overlay: bool) {
    let loaded = attach(d, name, path, source, overlay).unwrap();
    let common = d.new_common();
    d.insert_block(
        &SpaceId::Model,
        common,
        &InsertSpec::at(loaded.block, [0.0, 0.0]),
    )
    .unwrap();
}

/// A millimeter drawing of one line on a layer of this name.
fn one_line(layer: &str, length: f64) -> Drafting {
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let layer = d.tables_mut().add_layer(&mut seed, layer).unwrap();
    d.seed = seed;
    let mut common = d.new_common();
    common.layer = layer;
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [length, 0.0],
        }),
    )
    .unwrap();
    d
}

/// Sets a drawing's base point (`$INSBASE`), in place of the one it had
/// (`read_var` adds a variable it keeps as read; `other` finds the first).
fn set_base_point(d: &mut Drafting, at: P2) {
    let groups = [
        RawGroup::new(10, at[0].to_string()),
        RawGroup::new(20, at[1].to_string()),
        RawGroup::new(30, "0"),
    ];
    let header = d.header_mut();
    header
        .others
        .retain(|v| !v.name.eq_ignore_ascii_case("$INSBASE"));
    header.read_var("$INSBASE", &groups);
}

/// The references loaded, not found and in a loop.
fn counts(loading: &Loading) -> (usize, usize, usize) {
    (loading.loaded, loading.missing, loading.loops)
}

/// The block of a name.
fn block_of<'a>(d: &'a Drafting, name: &str) -> &'a BlockDef {
    d.tables.blocks.by_name(name).unwrap()
}

/// The number of entities of the block of a name; 0 when there is none.
fn entities_of(d: &Drafting, name: &str) -> usize {
    let block = d.tables.blocks.by_name(name);
    block.map_or(0, |b| b.entities.len())
}

/// Whether a table has an entry of this name.
fn has<T: TableEntry>(table: &Table<T>, name: &str) -> bool {
    table.iter().any(|e| e.name() == name)
}

#[test]
fn an_opened_file_loads_its_references_from_their_files_and_counts_those_not_found() {
    let dir = temp_folder("open");
    let plans = dir.join("plans");
    let road = one_line("Road", 50.0);
    write_file(&plans.join("site.dxf"), &plan());
    write_file(&plans.join("road.dxf"), &road);
    let mut host = Drafting::new();
    attach_placed(&mut host, "Site", "plans/site.dxf", &plan(), false);
    attach_placed(&mut host, "Road", "plans/road.dxf", &road, false);
    let file = dir.join("host.dxf");
    write_file(&file, &host);

    // Both files there: both loaded, with the blocks their drawings
    // brought.
    let mut opened = crate::dxf::read_file(&file).unwrap().drafting;
    assert_eq!(entities_of(&opened, "Site"), 0);
    let loading = load_opened_files(&mut opened, &file);
    assert_eq!(counts(&loading), (2, 0, 0));
    assert!(loading.notes(false).is_empty());
    let site = block_of(&opened, "Site");
    assert_eq!(lines(site), vec![[[0.0, 0.0], [2540.0, 0.0]]]);
    let door = block_of(&opened, "Site|Door");
    assert_eq!(lines(door), vec![[[0.0, 0.0], [0.0, 36.0]]]);
    let road = block_of(&opened, "Road");
    assert_eq!(lines(road), vec![[[0.0, 0.0], [50.0, 0.0]]]);
    assert!(has(&opened.tables.layers, "Road|Road"));

    // One file gone: the other loaded, the missing one empty and counted
    // in words.
    std::fs::remove_file(plans.join("road.dxf")).unwrap();
    let mut opened = crate::dxf::read_file(&file).unwrap().drafting;
    let loading = load_opened_files(&mut opened, &file);
    assert_eq!(counts(&loading), (1, 1, 0));
    let one = "1 external reference of the drawing was not found: it shows nothing until its \
               file is there and it is reloaded.";
    assert_eq!(loading.notes(false), vec![one.to_string()]);
    assert_eq!(entities_of(&opened, "Site"), 2);
    assert_eq!(entities_of(&opened, "Road"), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_base_point_of_the_drawing_places_it_on_attach_and_reload() {
    assert_eq!(base_point(&Drafting::new()), [0.0, 0.0]);
    let mut source = plan();
    set_base_point(&mut source, [10.0, 5.0]);
    assert_eq!(base_point(&source), [10.0, 5.0]);
    let mut d = Drafting::new();
    let loaded = attach(&mut d, "Site", "plans/site.dxf", &source, false).unwrap();
    // Inches to millimeters.
    assert_eq!(block_of(&d, "Site").base, [254.0, 127.0]);
    // A reload takes the drawing's new base point.
    set_base_point(&mut source, [0.0, 2.0]);
    reload(&mut d, loaded.block, &source).unwrap();
    assert_eq!(block_of(&d, "Site").base, [0.0, 50.8]);
    // The block's base point goes round through DXF.
    let back = read_written(&write(&d, &WriteOptions::default()));
    assert_eq!(block_of(&back, "Site").base, [0.0, 50.8]);
    // A drawing's base point goes round through DWG too.
    let written = crate::dwg::write(&source, &WriteOptions::default(), None).unwrap();
    let back = crate::dwg::read(&written.bytes).unwrap().dxf.drafting;
    assert_eq!(base_point(&back), [0.0, 2.0]);
}

#[test]
fn an_attached_drawing_brings_its_attachments_as_nested_references_and_not_its_overlays() {
    let dir = temp_folder("nested");
    let door = one_line("Leaf", 900.0);
    let tree = one_line("Crown", 3000.0);
    write_file(&dir.join("parts").join("door.dxf"), &door);
    write_file(&dir.join("parts").join("tree.dxf"), &tree);
    // The site drawing attaches the door and overlays the tree, both
    // relative to its own folder.
    let mut site = one_line("Walls", 10000.0);
    attach_placed(&mut site, "door", "../parts/door.dxf", &door, false);
    attach_placed(&mut site, "tree", "../parts/tree.dxf", &tree, true);
    let site_file = dir.join("plans").join("site.dxf");
    write_file(&site_file, &site);

    let source = read_reference(&site_file).unwrap();
    assert_eq!(counts(&source.nested), (1, 0, 0));
    assert_eq!(source.nested.overlays, 1);
    let mut d = Drafting::new();
    let loaded = attach(&mut d, "site", "plans/site.dxf", &source.drafting, false).unwrap();
    // The door: a reference of its own, its path as this drawing stores
    // it, its entries named as its.
    let door = block_of(&d, "door");
    assert!(is_xref(door));
    assert_eq!(door.xref_path, "parts/door.dxf");
    assert_eq!(lines(door), vec![[[0.0, 0.0], [900.0, 0.0]]]);
    let layers = names(&d.tables.layers);
    assert!(layers.contains(&"door|Leaf".to_string()), "{layers:?}");
    assert!(layers.contains(&"site|Walls".to_string()), "{layers:?}");
    assert!(!layers.iter().any(|n| n.contains("Crown")), "{layers:?}");
    // The tree overlay is not nested.
    assert!(d.tables.blocks.by_name("tree").is_none());
    assert_eq!(entities_of(&d, "site"), 2);

    // Written, the nested reference's block and entries stay as files
    // have them: no entities, the path, the dependent flags.
    let text = write(&d, &WriteOptions::default());
    let back = read_written(&text);
    let door = block_of(&back, "door");
    assert!(is_xref(door) && door.entities.is_empty());
    assert_eq!(door.xref_path, "parts/door.dxf");
    assert!(text.contains("door|Leaf\n 70\n48\n"), "{text}");
    // With MITCAD_DXF_PROBE_DIR set, kept in R2000 and R2018 for a strict
    // reader's check (under `5192/`).
    if let Some(probe) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let probe = std::path::PathBuf::from(probe).join("5192");
        std::fs::create_dir_all(&probe).unwrap();
        for (name, code) in [("r2000", "AC1015"), ("r2018", "AC1032")] {
            let options = WriteOptions {
                version: crate::dxf::DxfVersion::of_code(code),
                ..WriteOptions::default()
            };
            let file = probe.join(format!("nested-{name}.dxf"));
            std::fs::write(file, write(&d, &options)).unwrap();
        }
    }

    // Detached, the site takes its nested reference and their entries.
    detach(&mut d, loaded.block).unwrap();
    assert!(d.tables.blocks.by_name("door").is_none());
    let layers = names(&d.tables.layers);
    assert!(!layers.iter().any(|n| n.contains('|')), "{layers:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_loop_of_references_is_refused_in_words() {
    let dir = temp_folder("loop");
    // a.dxf attaches b.dxf, which attaches a.dxf.
    let mut a = one_line("A", 10.0);
    attach_placed(&mut a, "b", "b.dxf", &one_line("B", 20.0), false);
    let mut b = one_line("B", 20.0);
    attach_placed(&mut b, "a", "a.dxf", &one_line("A", 10.0), false);
    write_file(&dir.join("a.dxf"), &a);
    write_file(&dir.join("b.dxf"), &b);
    let why = read_reference(&dir.join("a.dxf")).unwrap_err();
    assert!(why.contains("loop"), "{why}");
    // A drawing that attaches itself, too.
    let mut own = one_line("Own", 5.0);
    attach_placed(&mut own, "own", "own.dxf", &one_line("Own", 5.0), false);
    write_file(&dir.join("own.dxf"), &own);
    assert!(read_reference(&dir.join("own.dxf")).is_err());

    // Opened, a reference in a loop stays empty and is counted.
    let mut host = Drafting::new();
    attach_placed(&mut host, "a", "a.dxf", &one_line("A", 10.0), false);
    let file = dir.join("host.dxf");
    write_file(&file, &host);
    let mut opened = crate::dxf::read_file(&file).unwrap().drafting;
    let loading = load_opened_files(&mut opened, &file);
    assert_eq!(counts(&loading), (0, 0, 1));
    let notes = loading.notes(false);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("refers back"), "{notes:?}");
    assert_eq!(entities_of(&opened, "a"), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reference_s_files_are_read_through_the_reader_given() {
    // b.dxf holds c.dxf; both read through the caller's reader.
    let mut a = one_line("A", 10.0);
    attach_placed(&mut a, "b", "b.dxf", &one_line("B", 20.0), false);
    let mut b = one_line("B", 20.0);
    attach_placed(&mut b, "c", "c.dxf", &one_line("C", 30.0), false);
    let b_text = write(&b, &WriteOptions::default());
    let mut read_file = |file: &Path| -> Result<Drafting, String> {
        match file.file_name().and_then(|n| n.to_str()) {
            Some("b.dxf") => Ok(read_written(&b_text)),
            Some("c.dxf") => Ok(one_line("C", 30.0)),
            _ => Err("not there".to_string()),
        }
    };
    let mut opened = read_written(&write(&a, &WriteOptions::default()));
    let loading = load_opened(&mut opened, Path::new("plans/a.dxf"), &mut read_file);
    // b and the c it holds.
    assert_eq!(counts(&loading), (2, 0, 0));
    let c = block_of(&opened, "c");
    assert_eq!(c.xref_path, "c.dxf");
    assert_eq!(lines(c), vec![[[0.0, 0.0], [30.0, 0.0]]]);
}

#[test]
fn a_nested_path_is_rebased_on_its_parent_s_folder() {
    assert_eq!(rebased("p/s.dxf", "../q/d.dxf"), "q/d.dxf");
    assert_eq!(rebased("p/s.dxf", "d.dxf"), "p/d.dxf");
    assert_eq!(rebased("s.dxf", "./q/d.dxf"), "q/d.dxf");
    assert_eq!(rebased("s.dxf", "../d.dxf"), "../d.dxf");
    assert_eq!(rebased("a/b/s.dxf", "../../q/d.dxf"), "q/d.dxf");
    let root = if cfg!(windows) { "C:/d" } else { "/d" };
    assert_eq!(rebased("p/s.dxf", root), root);
}

/// A DXF file from `code|value|code|value…` (newlines between groups
/// ignored).
fn groups_text(text: &str) -> String {
    let flat: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    let (pairs, rest) = parts.as_chunks::<2>();
    assert!(rest.is_empty(), "groups come in pairs");
    let mut out = String::new();
    for [code, value] in pairs {
        out.extend([*code, "\n", *value, "\n"]);
    }
    out
}

/// A drawing with a multiline, a multileader, a table and an image, each
/// with its style or definition.
const STYLED: &str = "
0|SECTION|2|TABLES
0|TABLE|2|LTYPE
0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
0|ENDTAB
0|TABLE|2|LAYER
0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
0|ENDTAB
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|STYLE|5|12|2|Notes|70|0|40|0|41|0.8|50|0|71|0|3|arial.ttf
0|ENDTAB
0|TABLE|2|DIMSTYLE
0|DIMSTYLE|105|13|2|Standard|70|0|41|3
0|ENDTAB
0|ENDSEC
0|SECTION|2|ENTITIES
0|IMAGE|5|E1|8|0|100|AcDbRasterImage|90|0|10|0|20|0|30|0|11|0.1|21|0|31|0|12|0|22|0.1|32|0
13|640|23|480|340|E2|70|7|280|1|281|60|282|50|283|0|360|E3|71|1|91|2
14|-0.5|24|-0.5|14|639.5|24|479.5
0|MLINE|5|E6|8|0|100|AcDbMline|2|STANDARD|340|F0|40|1|70|0|71|1|72|2|73|2
10|0|20|0|30|0|210|0|220|0|230|1
11|0|21|0|31|0|12|1|22|0|32|0|13|0|23|1|33|0|74|1|41|0.5|75|0|74|1|41|-0.5|75|0
11|100|21|0|31|0|12|1|22|0|32|0|13|0|23|1|33|0|74|1|41|0.5|75|0|74|1|41|-0.5|75|0
0|MULTILEADER|5|A2|8|0|100|AcDbMLeader|270|2
300|CONTEXT_DATA{|40|1|10|12|20|6|30|0|41|2.5|140|3|145|1|174|1|175|1|176|0|177|0
290|1|304|Weld|11|0|21|0|31|1|340|12|12|12|22|7|32|0|13|1|23|0|33|0|42|0
43|0|44|0|45|1|170|1|90|-1056964608|171|1|172|5|91|-939524096|141|1.5|92|0|291|0|292|0
173|0|142|0|143|0|294|0|295|0|296|0|110|0|120|0|130|0|111|1|121|0|131|0|112|0|122|1|132|0
297|0
302|LEADER{|290|1|291|1|10|10|20|6|30|0|11|1|21|0|31|0|90|0|40|2
304|LEADER_LINE{|10|0|20|0|30|0|10|4|20|3|30|0|91|0|170|1|92|-1056964608|171|-2|40|0
341|0|93|0|305|}
271|0
303|}
272|9|273|9
301|}
340|B1|90|0|170|1|91|-1056964608|341|0|171|-2|290|1|291|1|41|2|42|3|172|2|343|12
0|ACAD_TABLE|5|A3|8|0|100|AcDbBlockReference|2|*T9|10|50|20|80|30|0
100|AcDbTable|280|0|342|B2|343|0|11|1|21|0|31|0|90|22|91|2|92|2|93|0|94|0|95|0|96|0
141|10|141|8|142|30|142|20
171|1|172|0|173|0|174|0|175|2|176|1|91|0|178|0|145|0|92|0|301|CELL_VALUE|1|Parts
171|1|172|0|173|1|174|0|175|1|176|1|91|0|178|0|145|0|92|0
171|1|172|0|173|0|174|0|175|1|176|1|91|0|178|0|145|0|92|0|1|bolt
171|1|172|0|173|0|174|0|175|1|176|1|91|0|178|0|145|0|92|0|1|4
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|100|AcDbDictionary|3|ACAD_MLEADERSTYLE|350|D|3|ACAD_TABLESTYLE|350|E
0|DICTIONARY|5|D|100|AcDbDictionary|3|Callouts|350|B1
0|DICTIONARY|5|E|100|AcDbDictionary|3|Parts list|350|B2
0|DICTIONARY|5|E4|100|AcDbDictionary|281|1|3|site|350|E2
0|IMAGEDEF|5|E2|330|E4|100|AcDbRasterImageDef|90|0|1|pictures/site.png|10|640|20|480
11|0.1|21|0.1|280|1|281|0
0|IMAGEDEF_REACTOR|5|E3|330|E1|100|AcDbRasterImageDefReactor|90|2|330|E1
0|MLINESTYLE|5|F0|100|AcDbMlineStyle|2|STANDARD|70|0|3||62|256|51|90|52|90|71|2
49|0.5|62|256|6|BYLAYER|49|-0.5|62|1|6|BYLAYER
0|MLEADERSTYLE|5|B1|100|AcDbMLeaderStyle|179|2|170|2|171|1|172|0|90|2|40|0|41|0
173|1|91|-1056964608|92|-2|290|1|42|1|291|1|43|2|3|Our callouts|341|0|44|3|300|
342|12|174|1|178|1|175|1|176|0|93|-1056964608|45|2.5|292|0|297|0|46|4|142|1|295|0
296|0|143|3.75|271|0|272|9|273|9
0|TABLESTYLE|5|B2|100|AcDbTableStyle|280|0|3|Our parts|70|0|71|0|40|1.5|41|1|280|0|281|0
7|Standard|140|2.5|170|1|62|0|63|7|283|0
7|Notes|140|3|170|5|62|0|63|7|283|0
7|Standard|140|4|170|2|62|1|63|7|283|1
0|ENDSEC
0|EOF";

#[test]
fn styles_and_image_definitions_of_a_reference_are_named_as_its_and_leave_with_it() {
    let file = read(groups_text(STYLED).as_bytes()).unwrap();
    assert!(file.not_read.is_empty(), "{:?}", file.not_read);
    let source = file.drafting;
    assert_eq!(source.model.len(), 4);
    let mut d = Drafting::new();
    let loaded = attach(&mut d, "Site", "site.dxf", &source, false).unwrap();
    let t = &d.tables;
    assert!(has(&t.mline_styles, "Site|STANDARD"));
    assert!(has(&t.mleader_styles, "Site|Callouts"));
    assert!(has(&t.table_styles, "Site|Parts list"));
    assert!(has(&t.image_defs, "Site|site"));
    // The content points at them.
    let block = t.blocks.get(loaded.block).unwrap();
    let style = t.mline_styles.by_name("Site|STANDARD").unwrap().handle;
    assert!(block.entities.iter().any(|e| matches!(
        &e.kind,
        EntityKind::MLine(m) if m.style == style
    )));

    // Bound, they take the bound names.
    let mut bound = d.clone();
    bind(&mut bound, loaded.block, BindMode::Bind, None).unwrap();
    let t = &bound.tables;
    assert!(has(&t.mline_styles, "Site$0$STANDARD"));
    assert!(has(&t.mleader_styles, "Site$0$Callouts"));
    assert!(has(&t.table_styles, "Site$0$Parts list"));
    assert!(has(&t.image_defs, "Site$0$site"));

    // Detached, they go with it.
    detach(&mut d, loaded.block).unwrap();
    let t = &d.tables;
    assert!(t.mline_styles.iter().all(|s| !s.name.contains('|')));
    assert!(t.mleader_styles.iter().all(|s| !s.name.contains('|')));
    assert!(t.table_styles.iter().all(|s| !s.name.contains('|')));
    assert!(t.image_defs.iter().all(|s| !s.name.contains('|')));
    assert_eq!(t.image_defs.len(), 0);
}
