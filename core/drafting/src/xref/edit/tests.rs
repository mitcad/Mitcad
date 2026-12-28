// SPDX-License-Identifier: MIT
//! External references edited in place and written back (mitcad#5215), on
//! synthetic drawings written to a temporary folder: opened, a line added,
//! Save written (dependent names mapped back, a layer of this drawing
//! added to the file, the handles of the entities not changed kept, the
//! `.bak`) and every reference of the file loaded again; a changed and an
//! erased entity; Discard writing nothing; a nested reference saved to its
//! own file; the drawing round it locked; each refusal (not found,
//! read-only, changed on disk, open with changes not saved, Edit Block on
//! a reference); Open Reference's file. A `.dwg` saved back keeps its 3D
//! bodies as they were stored, or Save asks (mitcad#6601).

use std::path::{Path, PathBuf};

use super::*;
use crate::blocks::InsertSpec;
use crate::dxf::{DxfVersion, WriteOptions, read_file, write_bytes};
use crate::entity::Line;
use crate::xref::{attach, detach};

/// A folder of its own for a test.
fn folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mitcad-xref-5215-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn line(d: &mut Drafting, layer: Option<Handle>, start: P2, end: P2) -> Handle {
    let mut common = d.new_common();
    if let Some(layer) = layer {
        common.layer = layer;
    }
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

/// The site: two lines on layer Walls (0,0 to 100,0 and 0,0 to 0,20), in
/// millimetres, written as R2000.
fn site() -> Drafting {
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let walls = d.tables_mut().add_layer(&mut seed, "Walls").unwrap();
    d.seed = seed;
    line(&mut d, Some(walls), [0.0, 0.0], [100.0, 0.0]);
    line(&mut d, Some(walls), [0.0, 0.0], [0.0, 20.0]);
    d
}

fn write_drawing(d: &Drafting, file: &Path) {
    let options = WriteOptions {
        version: Some(DxfVersion::R2000),
        ..WriteOptions::default()
    };
    std::fs::write(file, write_bytes(d, &options)).unwrap();
}

/// A drawing with `file` attached as `site` (its stamp kept, as the
/// command line and the JSON commands keep it) and placed at 1000,0; the
/// reference's handle and the files the edit may write.
fn host(dir: &Path, file: &Path) -> (Drafting, Handle, XrefFiles) {
    let mut d = Drafting::new();
    let read = read_reference(file).unwrap();
    let name = file.file_stem().unwrap().to_string_lossy().into_owned();
    let path = file.file_name().unwrap().to_string_lossy().into_owned();
    let loaded = attach(&mut d, &name, &path, &read.drafting, false).unwrap();
    set_stamp(&mut d, loaded.block, &read.stamp);
    let common = d.new_common();
    let reference = d
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(loaded.block, [1000.0, 0.0]),
        )
        .unwrap();
    let files = XrefFiles {
        folder: Some(dir.to_path_buf()),
        ..XrefFiles::default()
    };
    (d, reference, files)
}

/// The lines of a drawing's model space with their layers' names.
fn model_lines(d: &Drafting) -> Vec<([P2; 2], String, Handle)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((
                [l.start, l.end],
                d.tables
                    .layers
                    .get(e.common.layer)
                    .map(|l| l.name.clone())
                    .unwrap_or_default(),
                e.handle,
            )),
            _ => None,
        })
        .collect()
}

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn a_line_drawn_in_the_edit_is_saved_into_the_file_and_every_reference_reloaded() {
    let dir = folder("save");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let before = std::fs::read(&file).unwrap();
    let original: Vec<Handle> = model_lines(&read_file(&file).unwrap().drafting)
        .into_iter()
        .map(|(_, _, h)| h)
        .collect();
    let (mut d, reference, files) = host(&dir, &file);
    // A second reference of the same file follows the save.
    let block = d.tables.blocks.by_name("site").unwrap().handle;
    let common = d.new_common();
    d.insert_block(
        &SpaceId::Model,
        common,
        &InsertSpec::at(block, [0.0, 500.0]),
    )
    .unwrap();

    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    let edit = d.block_edit().unwrap().clone();
    let xref = edit.xref.clone().expect("a reference edit");
    assert_eq!(xref.name, "site");
    assert_eq!(xref.origins.len(), 2, "the file's handles paired");
    assert_eq!(edit.working.len(), 2);
    // A line on the reference's layer and one on a layer of this drawing.
    let walls = d.tables.layers.by_name("site|Walls").unwrap().handle;
    line(&mut d, Some(walls), [1000.0, 50.0], [1100.0, 50.0]);
    let mut seed = d.seed;
    let notes = d.tables_mut().add_layer(&mut seed, "Notes").unwrap();
    d.seed = seed;
    line(&mut d, Some(notes), [1000.0, 60.0], [1010.0, 60.0]);

    let saved = close_edit(&mut d, true, Some(&files)).unwrap().unwrap();
    assert_eq!((saved.changed, saved.added, saved.erased), (0, 2, 0));
    assert_eq!(saved.reloaded, 1);
    assert!(d.block_edit().is_none());
    // The previous content kept beside it.
    assert_eq!(saved.backup, dir.join("site.bak"));
    assert_eq!(std::fs::read(&saved.backup).unwrap(), before);

    let back = read_file(&file).unwrap().drafting;
    // Its own version, its own names, in its own coordinates.
    assert_eq!(crate::dxf::version(&back), "AC1015");
    let lines = model_lines(&back);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(
        lines.iter().any(|(l, layer, _)| near(l[0], [0.0, 50.0])
            && near(l[1], [100.0, 50.0])
            && layer == "Walls"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|(l, layer, _)| near(l[0], [0.0, 60.0]) && layer == "Notes"),
        "{lines:?}"
    );
    assert!(back.tables.layers.by_name("site|Walls").is_none());
    // The entities not changed keep their handles.
    for h in &original {
        assert!(back.model.contains(*h), "{h:?}");
    }
    // The reference shows the file as written now, its stamp the file's.
    let def = d.tables.blocks.by_name("site").unwrap();
    assert_eq!(def.entities.len(), 4);
    assert_eq!(def.xref_stamp, file_stamp(&file));
}

#[test]
fn a_changed_entity_keeps_its_handle_and_an_erased_one_goes() {
    let dir = folder("change");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let (mut d, reference, files) = host(&dir, &file);
    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    let edit = d.block_edit().unwrap().clone();
    let origins = edit.xref.as_ref().unwrap().origins.clone();
    // The first working copy moved up by 5, the second erased.
    let first = edit.working[0];
    let moved = d
        .model
        .get(first)
        .map(|e| {
            let mut e: Entity = (**e).clone();
            if let EntityKind::Line(l) = &mut e.kind {
                l.start[1] += 5.0;
                l.end[1] += 5.0;
            }
            e
        })
        .unwrap();
    d.model.replace(moved);
    d.model.remove(edit.working[1]);

    let saved = close_edit(&mut d, true, Some(&files)).unwrap().unwrap();
    assert_eq!((saved.changed, saved.added, saved.erased), (1, 0, 1));
    let back = read_file(&file).unwrap().drafting;
    let lines = model_lines(&back);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (l, _, h) = &lines[0];
    assert_eq!(*h, origins[0], "the changed line keeps its handle");
    assert!(near(l[0], [0.0, 5.0]) && near(l[1], [100.0, 5.0]), "{l:?}");
}

#[test]
fn discard_writes_nothing() {
    let dir = folder("discard");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let before = std::fs::read(&file).unwrap();
    let (mut d, reference, files) = host(&dir, &file);
    let start = d.clone();
    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    line(&mut d, None, [1000.0, 50.0], [1100.0, 50.0]);
    assert!(close_edit(&mut d, false, Some(&files)).unwrap().is_none());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(!dir.join("site.bak").exists());
    assert!(d.block_edit().is_none());
    assert_eq!(d.model.len(), start.model.len());
    // Save needs the caller's leave to write files.
    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    let refused = close_edit(&mut d, true, None).unwrap_err();
    assert!(refused.contains("cannot be opened or written") || refused.contains("writes"));
    assert!(d.block_edit().is_some(), "the edit stays open");
}

#[test]
fn the_drawing_round_the_reference_is_locked_while_it_is_edited() {
    let dir = folder("lock");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let (mut d, reference, files) = host(&dir, &file);
    let own = line(&mut d, None, [0.0, 0.0], [10.0, 0.0]);
    // Edit Block does not take an external reference.
    let refused = d
        .open_block_edit(&SpaceId::Model, Some(reference), None)
        .unwrap_err();
    assert!(refused.contains("Edit Reference"), "{refused}");

    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    let working = d.block_edit().unwrap().working[0];
    let tables = d.tables.clone();
    assert!(!crate::select::selectable(
        d.model.get(own).unwrap(),
        &tables
    ));
    assert!(crate::select::selectable(
        d.model.get(working).unwrap(),
        &tables
    ));
    // A selection of the drawing's entities alone is refused in words.
    assert_eq!(unlocked(&d, &[own]).unwrap_err(), LOCKED);
    assert_eq!(unlocked(&d, &[own, working]).unwrap(), vec![working]);
    // Erasing or changing one is a change of the locked drawing.
    let before = d.clone();
    d.model.remove(own);
    assert!(locked_changed(&before, &d));
    let mut d = before.clone();
    d.model.remove(working);
    assert!(!locked_changed(&before, &d));
    // The commands that change the references or the blocks wait.
    let mut d = before;
    let block = d.tables.blocks.by_name("site").unwrap().handle;
    assert_eq!(detach(&mut d, block).unwrap_err(), CLOSE_FIRST);
    assert!(
        d.close_block_edit(true)
            .unwrap_err()
            .contains("Close Reference")
    );
    // The command line refuses erasing it.
    let mut line_ = crate::command::CommandLine::default();
    line_.input(
        &mut d,
        &SpaceId::Model,
        crate::command::Input::Text {
            text: "erase".to_string(),
            cursor: None,
        },
    );
    let r = line_.input(
        &mut d,
        &SpaceId::Model,
        crate::command::Input::Selection { handles: vec![own] },
    );
    assert_eq!(r.message.as_deref(), Some(LOCKED));
    assert!(d.model.contains(own));
}

#[test]
fn each_refusal_is_said_before_anything_opens() {
    let dir = folder("refuse");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let (d, reference, files) = host(&dir, &file);

    // Open with changes not saved in a tab of the app.
    let mut busy = d.clone();
    let unsaved = XrefFiles {
        unsaved: vec![file.clone()],
        ..files.clone()
    };
    let why = open_edit(&mut busy, &SpaceId::Model, &[reference], &unsaved).unwrap_err();
    assert!(why.contains("site") && why.contains("another tab"), "{why}");
    assert!(busy.block_edit().is_none());

    // Read-only.
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions.clone()).unwrap();
    let mut locked = d.clone();
    let why = open_edit(&mut locked, &SpaceId::Model, &[reference], &files).unwrap_err();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&file, permissions).unwrap();
    assert!(
        why.contains("read-only") && why.contains("site.dxf"),
        "{why}"
    );
    assert!(locked.block_edit().is_none());

    // Changed on disk since it was loaded.
    let mut other = site();
    line(&mut other, None, [0.0, 0.0], [5.0, 5.0]);
    write_drawing(&other, &file);
    let mut stale = d.clone();
    let why = open_edit(&mut stale, &SpaceId::Model, &[reference], &files).unwrap_err();
    assert!(
        why.contains("changed since") && why.contains("Reload"),
        "{why}"
    );

    // Not found.
    std::fs::rename(&file, dir.join("moved.dxf")).unwrap();
    let mut gone = d.clone();
    let why = open_edit(&mut gone, &SpaceId::Model, &[reference], &files).unwrap_err();
    assert!(
        why.contains("not found") && why.contains("site.dxf"),
        "{why}"
    );
    assert!(gone.block_edit().is_none());
    let why = reference_file(&d, &SpaceId::Model, &[reference], &files).unwrap_err();
    assert!(why.contains("not found"), "{why}");
}

#[test]
fn open_reference_gives_the_reference_s_file() {
    let dir = folder("open");
    let file = dir.join("site.dxf");
    write_drawing(&site(), &file);
    let (d, reference, files) = host(&dir, &file);
    let opened = reference_file(&d, &SpaceId::Model, &[reference], &files).unwrap();
    assert_eq!(file_key(&opened), file_key(&file));
    // Picked at a point of it.
    let chains = references_at(&d, &SpaceId::Model, [1050.0, 10.0]);
    assert_eq!(chains, vec![vec![reference]]);
    assert!(references_at(&d, &SpaceId::Model, [-500.0, -500.0]).is_empty());
}

#[test]
fn a_nested_reference_is_saved_into_its_own_file() {
    let dir = folder("nested");
    let inner_file = dir.join("inner.dxf");
    write_drawing(&site(), &inner_file);
    // The outer drawing holds inner.dxf at 0,100 and a line of its own.
    let mut outer = Drafting::new();
    line(&mut outer, None, [0.0, 0.0], [300.0, 300.0]);
    let read = read_reference(&inner_file).unwrap();
    let loaded = attach(&mut outer, "inner", "inner.dxf", &read.drafting, false).unwrap();
    let common = outer.new_common();
    outer
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(loaded.block, [0.0, 100.0]),
        )
        .unwrap();
    let outer_file = dir.join("outer.dxf");
    write_drawing(&outer, &outer_file);
    let outer_before = std::fs::read(&outer_file).unwrap();
    let (mut d, reference, files) = host(&dir, &outer_file);

    // At a point of the inner drawing: the outer reference, or the inner
    // one under it.
    let chains = references_at(&d, &SpaceId::Model, [1010.0, 110.0]);
    assert_eq!(chains.len(), 2, "{chains:?}");
    assert_eq!(chains[0], vec![reference]);
    assert_eq!(
        chain_name(&d, &SpaceId::Model, &chains[1]).as_deref(),
        Some("inner")
    );
    open_edit(&mut d, &SpaceId::Model, &chains[1], &files).unwrap();
    let edit = d.block_edit().unwrap().clone();
    assert_eq!(edit.xref.as_ref().unwrap().name, "inner");
    assert_eq!(edit.working.len(), 2);
    // Placed through both references: the inner wall at 1000,100.
    let placed: Vec<P2> = edit
        .working
        .iter()
        .filter_map(|h| match &d.model.get(*h)?.kind {
            EntityKind::Line(l) => Some(l.start),
            _ => None,
        })
        .collect();
    assert!(
        placed.iter().all(|p| near(*p, [1000.0, 100.0])),
        "{placed:?}"
    );
    line(&mut d, None, [1000.0, 130.0], [1050.0, 130.0]);
    let saved = close_edit(&mut d, true, Some(&files)).unwrap().unwrap();
    assert_eq!(saved.added, 1);
    let back = read_file(&inner_file).unwrap().drafting;
    let lines = model_lines(&back);
    assert!(
        lines
            .iter()
            .any(|(l, _, _)| near(l[0], [0.0, 30.0]) && near(l[1], [50.0, 30.0])),
        "{lines:?}"
    );
    // The outer file is not written.
    assert_eq!(std::fs::read(&outer_file).unwrap(), outer_before);
    assert!(!dir.join("outer.bak").exists());
}

// --- DWG references saved back (mitcad#5313) -------------------------------------

/// The site written as a `.dwg` of version `v`, whole.
fn write_dwg(d: &Drafting, file: &Path, v: mitcad_dwg::Version) {
    let written = crate::dwg::write_file(d, &WriteOptions::default(), Some(v), file).unwrap();
    assert!(written.left_out.is_empty(), "{v}: {:?}", written.left_out);
}

/// A drawing read from a `.dwg` file.
fn read_dwg(file: &Path) -> Drafting {
    crate::dwg::read_file(file).unwrap().dxf.drafting
}

/// An R2000 and an R2018 `.dwg` reference edited in place, a line added
/// and saved: the file read back has the line in its own coordinates and
/// on its own layer, keeps its version and the handles of the entities not
/// changed, its previous content is beside it as `.bak`, and the
/// reference shows the file as written.
#[test]
fn a_dwg_reference_is_saved_back_in_its_own_version() {
    for v in [mitcad_dwg::Version::R2000, mitcad_dwg::Version::R2018] {
        let dir = folder(&format!("dwg-{}", v.name()));
        let file = dir.join("site.dwg");
        write_dwg(&site(), &file, v);
        let before = std::fs::read(&file).unwrap();
        let original: Vec<Handle> = model_lines(&read_dwg(&file))
            .into_iter()
            .map(|(_, _, h)| h)
            .collect();
        assert_eq!(original.len(), 2, "{v}");
        let (mut d, reference, files) = host(&dir, &file);

        open_edit(&mut d, &SpaceId::Model, &[reference], &files)
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        let edit = d.block_edit().unwrap().clone();
        assert_eq!(edit.xref.as_ref().unwrap().origins.len(), 2, "{v}");
        let walls = d.tables.layers.by_name("site|Walls").unwrap().handle;
        line(&mut d, Some(walls), [1000.0, 50.0], [1100.0, 50.0]);

        let saved = close_edit(&mut d, true, Some(&files))
            .unwrap_or_else(|e| panic!("{v}: {e}"))
            .unwrap();
        assert_eq!((saved.changed, saved.added, saved.erased), (0, 1, 0), "{v}");
        assert_eq!(saved.reloaded, 1, "{v}");
        assert!(d.block_edit().is_none(), "{v}");
        assert_eq!(saved.backup, dir.join("site.bak"), "{v}");
        assert_eq!(std::fs::read(&saved.backup).unwrap(), before, "{v}");

        let back = crate::dwg::read_file(&file).unwrap();
        assert_eq!(back.version, v);
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        let back = back.dxf.drafting;
        assert_eq!(crate::dwg::own_version(&back), Some(v));
        let lines = model_lines(&back);
        assert_eq!(lines.len(), 3, "{v}: {lines:?}");
        assert!(
            lines.iter().any(|(l, layer, _)| near(l[0], [0.0, 50.0])
                && near(l[1], [100.0, 50.0])
                && layer == "Walls"),
            "{v}: {lines:?}"
        );
        assert!(back.tables.layers.by_name("site|Walls").is_none(), "{v}");
        for h in &original {
            assert!(back.model.contains(*h), "{v}: {h:?}");
        }
        let def = d.tables.blocks.by_name("site").unwrap();
        assert_eq!(def.entities.len(), 3, "{v}");
        assert_eq!(def.xref_stamp, file_stamp(&file), "{v}");
    }
}

/// A region run clockwise: a hole of nothing, so no body can be made of it
/// and no writer has a form for it.
fn region_without_a_shape() -> EntityKind {
    let p = [[10.0, 0.0], [10.0, 5.0], [15.0, 5.0], [15.0, 0.0]];
    EntityKind::Region(crate::kinds::Region::of_loops(vec![
        crate::kinds::RegionLoop {
            edges: (0..4)
                .map(|k| crate::entity::HatchEdge::Line {
                    start: p[k],
                    end: p[(k + 1) % 4],
                })
                .collect(),
        },
    ]))
}

/// A `.dwg` reference holding 2D content its writer leaves out is refused
/// in words before the edit opens, naming the reference, its file and what
/// would be lost; its 3D bodies refuse nothing (mitcad#6601).
#[test]
fn a_dwg_reference_the_writer_would_not_write_whole_is_refused_in_words() {
    let mut drawing = site();
    let common = drawing.new_common();
    drawing
        .add(&SpaceId::Model, common, region_without_a_shape())
        .unwrap();
    let mut writable = Writable {
        format: Format::Dwg,
        drawing,
        bodies: Bodies::default(),
    };
    let why = check_dwg_whole("notes", "notes.dwg", &writable).unwrap_err();
    assert!(why.contains("“notes” cannot be edited in place"), "{why}");
    assert!(why.contains("notes.dwg holds 1 region"), "{why}");
    assert!(why.contains("would lose"), "{why}");
    // In words: no type names.
    assert!(!why.contains("REGION"), "{why}");

    writable.drawing = site();
    let lost = ("3DSOLID".to_string(), 1);
    writable.bodies.unreadable.extend([lost]);
    check_dwg_whole("notes", "notes.dwg", &writable).unwrap();
}

/// The mixed test drawing (3D entities among the 2D ones, a multileader
/// among these) of a version as `mixed.dwg` in a folder of its own;
/// `lost`: a solid's body missing in the data storage (R2013 on).
fn mixed(test: &str, v: mitcad_dwg::Version, lost: bool) -> (PathBuf, PathBuf) {
    let dir = folder(&format!("{test}-{}", v.name()));
    let file = dir.join("mixed.dwg");
    let bytes = mitcad_dwg::sample2d::drawing_with_bodies(v, lost);
    std::fs::write(&file, bytes).unwrap();
    (dir, file)
}

/// A `.dwg` reference with 3D bodies among its 2D content is edited in
/// place and saved (mitcad#6601): every 3D entity is back in the file byte
/// for byte, its body in the data storage too, and the line drawn and the
/// multileader are there.
#[test]
fn a_mixed_dwg_reference_keeps_its_3d_bodies_unchanged() {
    use mitcad_dwg::Version;
    use mitcad_dwg::sample2d::handles;
    for v in [
        Version::R2007,
        Version::R2010,
        Version::R2013,
        Version::R2018,
    ] {
        let (dir, file) = mixed("bodies", v, false);
        let stored = |file: &Path| {
            let bytes = std::fs::read(file).unwrap();
            crate::dwg::read_with_bodies(&bytes).unwrap()
        };
        let (first, before) = stored(&file);
        assert_eq!(before.entities.len(), 7, "{v}");
        let (mut d, reference, files) = host(&dir, &file);
        open_edit(&mut d, &SpaceId::Model, &[reference], &files)
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        line(&mut d, None, [1000.0, 50.0], [1100.0, 50.0]);
        let saved = close_edit(&mut d, true, Some(&files))
            .unwrap_or_else(|e| panic!("{v}: {e}"))
            .unwrap();
        assert_eq!((saved.added, saved.erased), (1, 0), "{v}");
        assert_eq!(saved.bodies_left_out, 0, "{v}");

        let (back, after) = stored(&file);
        assert_eq!((back.version, back.failed), (v, 0), "{v}");
        assert_eq!(after.entities.len(), before.entities.len(), "{v}");
        for (h, body) in &before.entities {
            let now = &after.entities[h];
            assert_eq!(now.kind, body.kind, "{v}: {h:X}");
            assert!(now.bytes == body.bytes, "{v}: {h:X} is not as it was");
            assert_eq!(now.handle_bits, body.handle_bits, "{v}: {h:X}");
            assert!(now.storage == body.storage, "{v}: {h:X}: its body");
        }
        // At its place: the solid after the line it was after.
        assert_eq!(after.entities[&handles::SOLID].after, handles::LINE, "{v}");
        let (first, back) = (first.dxf.drafting, back.dxf.drafting);
        assert_eq!(back.model.len(), first.model.len() + 1, "{v}");
        assert!(back.model.contains(Handle(handles::MLEADER)), "{v}");
    }
}

/// A `.dwg` reference with a table is not edited in place, though the file
/// would be written whole: the table is drawn by a block of its file, which
/// cannot be placed out of the reference. Refused in words, the file as it
/// was.
#[test]
fn a_dwg_reference_with_a_table_is_refused_in_words() {
    let dir = folder("table");
    let file = dir.join("parts.dwg");
    let bytes = mitcad_dwg::sample2d::drawing(mitcad_dwg::Version::R2018);
    std::fs::write(&file, &bytes).unwrap();
    let (mut d, reference, files) = host(&dir, &file);
    let why = open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap_err();
    assert_eq!(why, "A block's table cannot be placed out of its block.");
    assert!(d.block_edit().is_none());
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
}

/// A 3D body that cannot go back unchanged is asked about (mitcad#6601):
/// the edit opens, Save writes nothing and says which 3D content it is, the
/// edit left open; told to, it saves without that body, the others back.
#[test]
fn save_asks_before_it_leaves_a_3d_body_out() {
    use mitcad_dwg::sample2d::handles;
    for v in [mitcad_dwg::Version::R2013, mitcad_dwg::Version::R2018] {
        let (dir, file) = mixed("asks", v, true);
        let before = std::fs::read(&file).unwrap();
        let (mut d, reference, files) = host(&dir, &file);
        open_edit(&mut d, &SpaceId::Model, &[reference], &files)
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        line(&mut d, None, [1000.0, 50.0], [1100.0, 50.0]);

        let asked = close_edit_or_ask(&mut d, true, Some(&files), false).unwrap_err();
        let NotSaved::AsksAboutBodies(why) = &asked else {
            panic!("{v}: {asked:?}");
        };
        assert_eq!(
            why,
            "mixed was not saved: its drawing file mixed.dwg holds 3D content that cannot be \
             put back unchanged (1 3D solid). Nothing was written.",
            "{v}"
        );
        // Who cannot be asked is refused in the same words.
        let refused = close_edit(&mut d, true, Some(&files)).unwrap_err();
        assert_eq!(&refused, why, "{v}");
        assert_eq!(std::fs::read(&file).unwrap(), before, "{v}");
        assert!(!dir.join("mixed.bak").exists(), "{v}");
        assert!(d.block_edit().is_some(), "{v}: the edit stays open");

        let saved = close_edit_or_ask(&mut d, true, Some(&files), true)
            .unwrap_or_else(|e| panic!("{v}: {e:?}"))
            .unwrap();
        assert_eq!((saved.added, saved.bodies_left_out), (1, 1), "{v}");
        assert_eq!(std::fs::read(&saved.backup).unwrap(), before, "{v}");
        let now = std::fs::read(&file).unwrap();
        let (_, now) = crate::dwg::read_with_bodies(&now).unwrap();
        assert!(!now.entities.contains_key(&handles::SOLID), "{v}");
        assert_eq!(now.entities.len(), 6, "{v}");
    }
}

/// A `.dxf` reference of R2018 holding a region whose shape is kept as an
/// older file's text, which MitCad cannot read (mitcad#6171): the writer
/// would leave it out, so the edit is refused in words before it opens and
/// the file stays; the same region in an R2010 file is written back as it
/// is, so that edit opens.
#[test]
fn a_dxf_reference_with_a_region_the_writer_leaves_out_is_refused_before_the_edit_opens() {
    let dir = folder("dxf-region");
    let mut held = site();
    let common = held.new_common();
    held.add(
        &SpaceId::Model,
        common,
        EntityKind::Region(crate::kinds::Region::of_file(
            vec![
                crate::raw::RawGroup::new(100, "AcDbModelerGeometry"),
                crate::raw::RawGroup::new(70, "1"),
                crate::raw::RawGroup::new(1, "body line"),
            ],
            None,
        )),
    )
    .unwrap();
    let options = WriteOptions {
        version: Some(DxfVersion::R2010),
        ..WriteOptions::default()
    };
    let older = String::from_utf8(write_bytes(&held, &options)).unwrap();
    assert!(older.contains("\nbody line\n"));
    // The same file as one that says it is of R2018.
    assert_eq!(older.matches("\nAC1024\n").count(), 1);
    let newer = older.replace("\nAC1024\n", "\nAC1032\n");
    let file = dir.join("newer.dxf");
    std::fs::write(&file, &newer).unwrap();
    let (mut d, reference, files) = host(&dir, &file);
    let why = open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap_err();
    assert_eq!(
        why,
        "“newer” cannot be edited in place: its drawing file newer.dxf holds 1 region that could \
         not be read, which saving it back would lose."
    );
    assert!(d.block_edit().is_none());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    assert!(!dir.join("newer.bak").exists());

    let file = dir.join("older.dxf");
    std::fs::write(&file, &older).unwrap();
    let (mut d, reference, files) = host(&dir, &file);
    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    assert!(d.block_edit().is_some());
}

/// A region without a shape drawn in the edit of a `.dwg` reference has no
/// form in the file: Save is refused in words, the file and its `.bak` are
/// not written, and the edit stays open.
#[test]
fn a_save_the_dwg_writer_would_not_write_whole_is_refused_and_writes_nothing() {
    let dir = folder("dwg-after-all");
    let file = dir.join("site.dwg");
    write_dwg(&site(), &file, mitcad_dwg::Version::R2018);
    let before = std::fs::read(&file).unwrap();
    let (mut d, reference, files) = host(&dir, &file);
    open_edit(&mut d, &SpaceId::Model, &[reference], &files).unwrap();
    let common = d.new_common();
    d.add(&SpaceId::Model, common, region_without_a_shape())
        .unwrap();

    // Leaving 3D bodies out allows no other loss.
    for leave_out_bodies in [false, true] {
        let not = close_edit_or_ask(&mut d, true, Some(&files), leave_out_bodies).unwrap_err();
        let NotSaved::Refused(why) = &not else {
            panic!("{not:?}");
        };
        assert!(why.contains("site was not saved"), "{why}");
        assert!(why.contains("site.dwg"), "{why}");
        assert!(why.contains("1 region"), "{why}");
        assert!(why.contains("Nothing was written"), "{why}");
        assert!(!why.contains("REGION"), "{why}");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert!(!dir.join("site.bak").exists());
        assert!(d.block_edit().is_some(), "the edit stays open");
    }
}

/// What the DWG writer left out, in words: the kinds by count, those not
/// named counted together.
#[test]
fn what_the_dwg_writer_leaves_out_is_said_in_words() {
    let left: std::collections::BTreeMap<String, usize> = [
        ("MULTILEADER", 2),
        ("MLEADERSTYLE", 1),
        ("ACAD_TABLE", 1),
        ("SOMETHING_ELSE", 3),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_string(), n))
    .collect();
    assert_eq!(
        left_out_in_words(&left),
        "2 multileaders, 1 multileader style, 1 table, 3 items of other kinds"
    );
    let one: std::collections::BTreeMap<String, usize> =
        [("OTHER".to_string(), 1)].into_iter().collect();
    assert_eq!(left_out_in_words(&one), "1 item of another kind");
    // The 3D kinds; those of one name counted together (mitcad#6601).
    let bodies: std::collections::BTreeMap<String, usize> = [
        ("3DSOLID", 2),
        ("MESH", 1),
        (mitcad_dwg::bodies::MESH, 1),
        ("PLANESURFACE", 1),
        (mitcad_dwg::bodies::UNREADABLE, 1),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_string(), n))
    .collect();
    assert_eq!(
        left_out_in_words(&bodies),
        "2 3D solids, 2 meshes, 1 object that could not be read, 1 surface"
    );
}
