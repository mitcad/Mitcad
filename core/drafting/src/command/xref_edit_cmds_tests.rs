// SPDX-License-Identifier: MIT
//! The command line's Clip External Reference, Clip Frame, Open Reference,
//! Edit Reference and Close Reference (mitcad#5215), on a synthetic
//! drawing file in a temporary folder; Close Reference asking about a 3D
//! body it cannot put back (mitcad#6601).

use std::path::{Path, PathBuf};

use super::*;
use crate::blocks::InsertSpec;
use crate::command::{CommandLine, Input, Response};
use crate::dxf::{WriteOptions, read_file, write_bytes};
use crate::entity::Line;
use crate::xref::{attach, read_reference};

fn folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mitcad-xref-5215-line-{test}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A site of two lines (0,0 to 100,0 and 0,0 to 0,20) written to
/// `site.dxf` in `dir`, attached as `site` and placed at the origin; the
/// reference.
fn host(dir: &Path) -> (Drafting, Handle) {
    let mut site = Drafting::new();
    for (start, end) in [([0.0, 0.0], [100.0, 0.0]), ([0.0, 0.0], [0.0, 20.0])] {
        let common = site.new_common();
        site.add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line { start, end }),
        )
        .unwrap();
    }
    let file = dir.join("site.dxf");
    std::fs::write(&file, write_bytes(&site, &WriteOptions::default())).unwrap();
    let mut d = Drafting::new();
    let read = read_reference(&file).unwrap();
    let loaded = attach(&mut d, "site", "site.dxf", &read.drafting, false).unwrap();
    crate::xref::edit::set_stamp(&mut d, loaded.block, &read.stamp);
    let common = d.new_common();
    let reference = d
        .insert_block(
            &SpaceId::Model,
            common,
            &InsertSpec::at(loaded.block, [0.0, 0.0]),
        )
        .unwrap();
    (d, reference)
}

fn files(dir: &Path) -> XrefFiles {
    XrefFiles {
        folder: Some(dir.to_path_buf()),
        ..XrefFiles::default()
    }
}

fn give(line: &mut CommandLine, d: &mut Drafting, input: Input) -> Response {
    line.input(d, &SpaceId::Model, input)
}

fn text(line: &mut CommandLine, d: &mut Drafting, typed: &str) -> Response {
    let input = if typed.is_empty() {
        Input::Enter
    } else {
        Input::Text {
            text: typed.to_string(),
            cursor: None,
        }
    };
    give(line, d, input)
}

fn clip_of(d: &Drafting, h: Handle) -> Option<crate::xref::clip::XClip> {
    d.model
        .get(h)
        .and_then(|e| e.common.xclip.as_deref().cloned())
}

#[test]
fn clip_external_reference_takes_a_rectangle_then_off_invert_and_delete() {
    let dir = folder("clip");
    let (mut d, reference) = host(&dir);
    let mut line = CommandLine::default();
    let r = text(&mut line, &mut d, "xc");
    assert_eq!(r.command.as_deref(), Some("xclip"));
    give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![reference],
        },
    );
    // New boundary and Rectangular are the defaults.
    text(&mut line, &mut d, "");
    text(&mut line, &mut d, "");
    text(&mut line, &mut d, "10,-5");
    let r = text(&mut line, &mut d, "60,30");
    assert_eq!(r.ended, Some(crate::command::Ending::Finished), "{r:?}");
    let clip = clip_of(&d, reference).expect("clipped");
    assert!(clip.on && !clip.inverted && clip.is_rectangle());
    // The corners typed: the reference is at the origin, not scaled.
    for (corner, typed) in clip.boundary.iter().zip([[10.0, -5.0], [60.0, 30.0]]) {
        assert!(
            (corner[0] - typed[0]).abs() < 1e-6 && (corner[1] - typed[1]).abs() < 1e-6,
            "{:?}",
            clip.boundary
        );
    }

    // A new boundary asks whether to delete the old one; inverted, by a
    // polygon closed by Enter.
    text(&mut line, &mut d, "xclip");
    give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![reference],
        },
    );
    text(&mut line, &mut d, "");
    let r = text(&mut line, &mut d, "");
    assert_eq!(r.prompt.unwrap().prompt, "Boundary");
    let r = give(
        &mut line,
        &mut d,
        Input::Option {
            id: "invert".into(),
        },
    );
    assert_eq!(
        r.prompt.unwrap().prompt,
        "Boundary to keep what lies outside"
    );
    give(
        &mut line,
        &mut d,
        Input::Option {
            id: "polygonal".into(),
        },
    );
    for p in ["0,0", "50,0", "25,30"] {
        text(&mut line, &mut d, p);
    }
    text(&mut line, &mut d, "");
    let clip = clip_of(&d, reference).expect("clipped again");
    assert!(clip.inverted && clip.boundary.len() == 3);

    // Off keeps the boundary; Delete takes it out.
    text(&mut line, &mut d, "xclip");
    give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![reference],
        },
    );
    give(&mut line, &mut d, Input::Option { id: "off".into() });
    assert!(!clip_of(&d, reference).unwrap().on);
    text(&mut line, &mut d, "xclip");
    give(
        &mut line,
        &mut d,
        Input::Selection {
            handles: vec![reference],
        },
    );
    give(
        &mut line,
        &mut d,
        Input::Option {
            id: "delete".into(),
        },
    );
    assert!(clip_of(&d, reference).is_none());
}

#[test]
fn clip_frame_sets_the_drawing_s_setting() {
    let mut d = Drafting::new();
    let mut line = CommandLine::default();
    assert_eq!(clip::clip_frame(&d.header), ClipFrame::Shown);
    text(&mut line, &mut d, "xclipframe");
    let r = text(&mut line, &mut d, "3");
    assert!(r.message.is_some(), "3 is refused");
    text(&mut line, &mut d, "1");
    assert_eq!(clip::clip_frame(&d.header), ClipFrame::Plotted);
}

#[test]
fn open_reference_asks_the_app_to_open_the_file() {
    let dir = folder("open");
    let (mut d, _) = host(&dir);
    let mut line = CommandLine::default();
    // Without the caller's leave no file is opened.
    text(&mut line, &mut d, "xopen");
    let r = give(&mut line, &mut d, Input::Point { at: [50.0, 10.0] });
    assert!(r.message.is_some() && r.open.is_none());
    give(&mut line, &mut d, Input::Cancel);

    line.set_files(Some(files(&dir)));
    text(&mut line, &mut d, "xopen");
    let r = give(&mut line, &mut d, Input::Point { at: [50.0, 10.0] });
    let opened = PathBuf::from(r.open.expect("a file to open"));
    assert_eq!(opened.file_name().unwrap(), "site.dxf");
    // By name, through External References.
    text(&mut line, &mut d, "xr");
    give(&mut line, &mut d, Input::Option { id: "open".into() });
    let r = text(&mut line, &mut d, "site");
    assert!(r.open.is_some_and(|f| f.ends_with("site.dxf")));
    // Nothing there.
    text(&mut line, &mut d, "xopen");
    let r = give(&mut line, &mut d, Input::Point { at: [500.0, 500.0] });
    assert!(r.message.is_some());
}

#[test]
fn edit_reference_and_close_reference_save_a_line_into_the_file() {
    let dir = folder("edit");
    let (mut d, _) = host(&dir);
    let mut line = CommandLine::default();
    line.set_files(Some(files(&dir)));
    text(&mut line, &mut d, "refedit");
    let r = give(&mut line, &mut d, Input::Point { at: [50.0, 10.0] });
    assert_eq!(r.ended, Some(crate::command::Ending::Finished), "{r:?}");
    assert!(d.block_edit().is_some_and(|e| e.xref.is_some()));
    for typed in ["line", "0,40", "80,40", ""] {
        text(&mut line, &mut d, typed);
    }
    text(&mut line, &mut d, "refclose");
    let r = text(&mut line, &mut d, "");
    assert!(
        r.message.as_deref().is_some_and(|m| m.contains("site.bak")),
        "{r:?}"
    );
    assert!(d.block_edit().is_none());
    let back = read_file(dir.join("site.dxf")).unwrap().drafting;
    assert_eq!(back.model.len(), 3);
    assert_eq!(
        d.tables.blocks.by_name("site").unwrap().entities.len(),
        3,
        "the reference loaded again"
    );
}

/// Close Reference of a `.dwg` with a 3D solid whose body is not in the
/// file (mitcad#6601): Save asks, naming it; No, the default, writes
/// nothing and leaves the edit open; Yes saves without the solid and says
/// so.
#[test]
fn close_reference_asks_before_it_leaves_a_3d_body_out() {
    let dir = folder("bodies");
    let file = dir.join("mixed.dwg");
    let bytes = mitcad_dwg::sample2d::drawing_with_bodies(mitcad_dwg::Version::R2018, true);
    std::fs::write(&file, &bytes).unwrap();
    let mut d = Drafting::new();
    let read = read_reference(&file).unwrap();
    let loaded = attach(&mut d, "mixed", "mixed.dwg", &read.drafting, false).unwrap();
    crate::xref::edit::set_stamp(&mut d, loaded.block, &read.stamp);
    let common = d.new_common();
    let at = InsertSpec::at(loaded.block, [0.0, 0.0]);
    let reference = d.insert_block(&SpaceId::Model, common, &at).unwrap();
    crate::xref::edit::open_edit(&mut d, &SpaceId::Model, &[reference], &files(&dir)).unwrap();

    let mut line = CommandLine::default();
    line.set_files(Some(files(&dir)));
    text(&mut line, &mut d, "refclose");
    let r = text(&mut line, &mut d, "");
    assert_eq!(r.ended, None, "{r:?}");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("1 3D solid")),
        "{r:?}"
    );
    assert_eq!(r.prompt.unwrap().prompt, "Save without this 3D content");
    let r = text(&mut line, &mut d, "");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("nothing was written")),
        "{r:?}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(!dir.join("mixed.bak").exists());
    assert!(d.block_edit().is_some(), "the edit stays open");

    text(&mut line, &mut d, "refclose");
    text(&mut line, &mut d, "");
    let r = give(&mut line, &mut d, Input::Option { id: "yes".into() });
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("3D items left out") && m.contains("mixed.bak")),
        "{r:?}"
    );
    assert!(d.block_edit().is_none());
    assert_eq!(std::fs::read(dir.join("mixed.bak")).unwrap(), bytes);
}

/// While a reference is edited in place, Quick Select and Select Similar
/// find its entities alone, as a click and a window do (mitcad#6468): the
/// drawing round it is locked.
#[test]
fn quick_select_leaves_the_locked_drawing_out_of_a_reference_edit() {
    use crate::quick_select::{Filter, quick_select, similar::select_similar};

    let dir = folder("quick");
    let (mut d, _) = host(&dir);
    let common = d.new_common();
    let outside = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line {
                start: [0.0, 300.0],
                end: [100.0, 300.0],
            }),
        )
        .unwrap();
    let every_line = Filter {
        kind: Some("LINE".to_string()),
        ..Filter::default()
    };
    let found = |d: &Drafting| quick_select(d, &SpaceId::Model, &every_line, &[]).unwrap();
    assert_eq!(found(&d), [outside]);

    let mut line = CommandLine::default();
    line.set_files(Some(files(&dir)));
    text(&mut line, &mut d, "refedit");
    give(&mut line, &mut d, Input::Point { at: [50.0, 10.0] });
    assert!(d.block_edit().is_some_and(|e| e.xref.is_some()));
    let working = found(&d);
    assert_eq!(working.len(), 2, "the site's two lines");
    assert!(!working.contains(&outside));
    // By type alone, whatever the lines' layers.
    let similar = select_similar(&d, &SpaceId::Model, &working[..1], &[]).unwrap();
    assert_eq!(similar, working);
}
