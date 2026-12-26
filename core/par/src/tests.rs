// SPDX-License-Identifier: MIT
//! The reader on documents of its writer (mitcad#6766).

use std::path::Path;

use mitcad_xt::BodyKind;
use mitcad_xt::testdata::{cube, cube_with_attributes, square_with_attributes};
use mitcad_xt::write::Writer as XtWriter;

use crate::assembly::{Linked, read_assembly};
use crate::bodies::{Component, read_component};
use crate::document::{DocKind, Document, TESTED_RELEASE};
use crate::write::{
    KERNEL, Kind, ListedBody, ONES, Placed, SAVED_IN, assembly, body_attributes, body_list,
    document, material, style_attribute, styles, tested,
};

fn stream(name: &str) -> String {
    format!("{KERNEL}/{name}")
}

fn component(data: Vec<u8>) -> Component {
    let document = Document::parse(data).expect("a document");
    read_component(&document).expect("a component")
}

/// Why a document's bodies are not read.
fn refused(data: Vec<u8>) -> String {
    match Document::parse(data) {
        Err(why) => why,
        Ok(document) => read_component(&document).expect_err("no bodies to read"),
    }
}

/// A 10 mm cube of the given number, role and style as a transmit.
fn block(number: u32, role: u32, style: Option<u32>) -> Vec<u8> {
    cube_with_attributes(0.01, false, &body_attributes(number, role, style), &[])
}

#[test]
fn a_component_of_one_body_reads_with_its_name_colours_and_material() {
    const GREEN: u32 = 0x8000_0009;
    const RED: u32 = 0x8000_000A;
    let mut w = tested(Kind::Component);
    let data = cube_with_attributes(
        0.01,
        false,
        &body_attributes(6, 86, Some(GREEN)),
        &[style_attribute(RED)],
    );
    w.stream(&stream("STREAM0.X_B"), &data);
    w.stream(
        "PartsLiteData",
        &body_list(&[ListedBody {
            number: 6,
            name: "Bracket",
            shown: true,
            construction: false,
        }]),
    );
    styles(
        &mut w,
        &[
            (GREEN, "Green", [0.0, 0.75, 0.25], 0.0),
            (RED, "Red", [1.0, 0.0, 0.0], 0.0),
        ],
        RED,
        RED,
    );
    material(&mut w, "Steel");
    let read = component(w.finish());
    assert_eq!(read.notes, Vec::<String>::new());
    assert_eq!(read.material.as_deref(), Some("Steel"));
    assert_eq!(read.modeller_version, Some(2_501_213));
    assert!(!read.flat_pattern);
    let [body] = read.bodies.as_slice() else {
        panic!("{} bodies", read.bodies.len());
    };
    assert_eq!(body.name.as_deref(), Some("Bracket"));
    assert!(body.shown && !body.construction);
    assert_eq!(body.body.kind, BodyKind::Solid);
    assert_eq!(body.body.colour, Some([0.0, 0.75, 0.25]));
    // The +x face's own style; the cube's red +z face is the kernel's own
    // colour attribute.
    assert_eq!(body.body.face_colours[1], Some([1.0, 0.0, 0.0]));
    assert_eq!(body.body.face_colours[0], None);
    let (lo, hi) = body.body.geometry_box.expect("a box");
    assert!((0..3).all(|k| lo[k].abs() < 1e-9 && (hi[k] - 10.0).abs() < 1e-9));
}

/// A body that names no style has the document's: its own bodies one,
/// construction bodies another; a see-through one is said to be opaque.
#[test]
fn bodies_without_a_style_have_the_document_s() {
    let mut w = tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &block(1, 86, None));
    w.stream(
        &stream("CNSTRCT0.P_B"),
        &square_with_attributes(0.02, &body_attributes(2, 96, None)),
    );
    w.stream(
        "PartsLiteData",
        &body_list(&[
            ListedBody {
                number: 1,
                name: "Block",
                shown: true,
                construction: false,
            },
            ListedBody {
                number: 2,
                name: "Helper",
                shown: false,
                construction: true,
            },
        ]),
    );
    styles(
        &mut w,
        &[
            (40, "Plain", [0.5, 0.25, 0.75], 0.0),
            (41, "Construction", [0.25, 0.5, 0.0], 0.5),
        ],
        40,
        41,
    );
    let read = component(w.finish());
    let [block, helper] = read.bodies.as_slice() else {
        panic!("{} bodies", read.bodies.len());
    };
    assert_eq!(block.body.colour, Some([0.5, 0.25, 0.75]));
    assert_eq!(helper.name.as_deref(), Some("Helper"));
    assert!(helper.construction && !helper.shown);
    assert_eq!(helper.body.kind, BodyKind::Sheet);
    assert_eq!(helper.body.colour, Some([0.25, 0.5, 0.0]));
    assert_eq!(
        read.notes,
        ["Helper: see-through in the file, came in opaque"]
    );
}

/// Folded sheet metal: the flat pattern beside the folded state, in a
/// stream of its own or as a body of its own role, is not a second body.
#[test]
fn a_flat_pattern_is_not_a_second_body() {
    let mut w = tested(Kind::SheetMetal);
    w.stream(&stream("STREAM0.X_B"), &block(1, 86, None));
    w.stream(&stream("STREAM0FLAT1.P_B"), &block(2, 87, None));
    w.stream(&stream("STREAM0S1.P_B"), &block(3, 93, None));
    w.stream(&stream("STREAM1.X_B"), &block(4, 87, None));
    let data = w.finish();
    assert_eq!(
        Document::parse(data.clone()).expect("a document").kind,
        DocKind::SheetMetal
    );
    let read = component(data);
    assert_eq!(read.bodies.len(), 1);
    assert!(read.flat_pattern);
    assert!(read.notes.is_empty(), "{:?}", read.notes);
}

/// A base and a change: the partition is the present state where the
/// changes lead back from it, and is not taken for it where they do not.
#[test]
fn a_base_with_changes_is_the_last_state_or_is_refused() {
    let of = |changes: Option<Vec<u8>>| {
        let mut w = tested(Kind::Component);
        let base = cube_with_attributes(0.02, true, &body_attributes(1, 86, None), &[]);
        w.stream(&stream("STREAM0.P_B"), &base);
        // An older transmit of the same number is passed over.
        w.stream(&stream("STREAM0.X_B"), &block(1, 86, None));
        if let Some(changes) = changes {
            w.stream(&stream("STREAM0.D_B"), &changes);
        }
        w.finish()
    };
    for changes in [Some(XtWriter::deltas(true)), None] {
        let read = component(of(changes));
        assert_eq!(read.bodies.len(), 1);
        let (_, hi) = read.bodies[0].body.geometry_box.expect("a box");
        assert!((hi[0] - 20.0).abs() < 1e-9);
        assert!(read.notes.is_empty(), "{:?}", read.notes);
    }
    let why = refused(of(Some(XtWriter::deltas(false))));
    assert!(why.contains("keeps the last changes"), "{why}");
    // Its helper surface does not come in alone, as if it were all.
    let mut w = tested(Kind::Component);
    let base = cube_with_attributes(0.02, true, &body_attributes(1, 86, None), &[]);
    w.stream(&stream("STREAM0.P_B"), &base);
    w.stream(&stream("STREAM0.D_B"), &XtWriter::deltas(false));
    w.stream(
        &stream("CNSTRCT0.P_B"),
        &square_with_attributes(0.02, &body_attributes(2, 96, None)),
    );
    let why = refused(w.finish());
    assert!(why.starts_with("the file keeps the last changes"), "{why}");
    // Changes that do not read: the bodies, and a word about it.
    let read = component(of(Some(b"no changes".to_vec())));
    assert_eq!(read.bodies.len(), 1);
    assert_eq!(read.notes.len(), 1);
}

#[test]
fn damaged_and_other_files_say_so_in_words() {
    // Not a compound file (an assembler source is an `.asm` too).
    let why = refused(b"section .text\n".repeat(80));
    assert!(why.contains("another kind of file"), "{why}");
    // Cut short: the directory is at the file's end.
    let mut w = tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &block(1, 86, None));
    let whole = w.finish();
    let why = refused(whole[..whole.len() / 2].to_vec());
    assert_eq!(why, "the file is damaged or cut short");
    // The bodies' stream cut: the document opens, its bodies do not.
    let mut w = tested(Kind::Component);
    let body = block(1, 86, None);
    w.stream(&stream("STREAM0.X_B"), &body[..body.len() / 2]);
    let why = refused(w.finish());
    assert_eq!(why, "the stored bodies are damaged or cut short");
    // One stream of two damaged: the other's body, and a word.
    let mut w = tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &body[..body.len() / 2]);
    w.stream(&stream("STREAM1.X_B"), &body);
    let read = component(w.finish());
    assert_eq!(read.bodies.len(), 1);
    assert_eq!(
        read.notes,
        ["some of its bodies were not read: the stored bodies are damaged or cut short"]
    );
    // Documents this import does not read.
    let why = refused(tested(Kind::AssemblyFamily).finish());
    assert!(why.contains("family of assemblies"), "{why}");
    let why = refused(tested(Kind::Other).finish());
    assert!(why.contains("another kind of document"), "{why}");
}

/// Another release is read when its data allows, and named when not.
#[test]
fn a_document_of_another_release_reads_or_names_it() {
    let release = TESTED_RELEASE + 6;
    let mut w = document(Kind::Component, release);
    w.stream(&stream("STREAM0.X_B"), &cube(0.01, false));
    let data = w.finish();
    assert_eq!(
        Document::parse(data.clone()).expect("a document").release,
        Some(release)
    );
    let read = component(data);
    assert_eq!(read.bodies.len(), 1);
    assert!(read.notes.is_empty(), "{:?}", read.notes);
    let mut w = document(Kind::Component, release);
    w.stream(&stream("STREAM0.X_B"), b"a form of its own");
    let why = refused(w.finish());
    assert!(
        why.contains(&format!("version {release};"))
            && why.contains(&format!("version {TESTED_RELEASE})")),
        "{why}"
    );
}

/// Rows of a quarter turn about z and a move (metres).
const TURNED: [[f64; 4]; 3] = [
    [0.0, -1.0, 0.0, 0.1],
    [1.0, 0.0, 0.0, 0.2],
    [0.0, 0.0, 1.0, 0.3],
];
const UNMOVED: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

fn placed(file: usize, rows: [[f64; 4]; 3]) -> Placed<'static> {
    Placed {
        file,
        name: None,
        rows,
        hidden: false,
        suppressed: false,
        bounds: [0.0, 0.0, 0.0, 0.01, 0.01, 0.01],
    }
}

#[test]
fn an_assembly_s_references_read() {
    let occurrences = [
        placed(0, UNMOVED),
        Placed {
            name: Some("Second"),
            hidden: true,
            ..placed(0, TURNED)
        },
        placed(1, TURNED),
        Placed {
            suppressed: true,
            ..placed(0, UNMOVED)
        },
    ];
    let data = assembly(&["Block.par", "Units\\Unit.asm"], &occurrences, 3, true).finish();
    let document = Document::parse(data).expect("a document");
    assert_eq!(document.kind, DocKind::Assembly);
    let read = read_assembly(&document).expect("an assembly");
    assert_eq!(read.notes, Vec::<String>::new());
    assert_eq!((read.unread, read.relationships), (0, 3));
    assert!(!read.own_features);
    assert_eq!(
        read.files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        [
            format!("{SAVED_IN}\\Block.par"),
            format!("{SAVED_IN}\\Units\\Unit.asm")
        ]
    );
    for f in &read.files {
        assert_eq!(f.assembly_path(), Some(format!("{SAVED_IN}\\?")));
    }
    assert_eq!(read.references.len(), 4);
    for (r, p) in read.references.iter().zip(&occurrences) {
        assert_eq!(r.file, Some(p.file));
        assert_eq!(r.name.as_deref(), p.name);
        assert_eq!(r.rows, p.rows);
        assert_eq!((r.hidden, r.suppressed), (p.hidden, p.suppressed));
        assert_eq!(r.bounds, Some(([0.0; 3], [0.01; 3])));
    }
}

/// The one that closes a placement comes rounded in some files (the
/// occurrences above read with [`ONES`]); another number there is no
/// placement this import knows, and the reference counts as not read.
#[test]
fn a_placement_closed_by_another_number_is_not_read() {
    let occurrences = [placed(0, UNMOVED), placed(0, TURNED)];
    let mut data = assembly(&["Block.par"], &occurrences, 0, true).finish();
    let rounded = ONES[1].to_le_bytes();
    let at = data
        .windows(rounded.len())
        .position(|b| b == rounded)
        .expect("the second placement's one");
    data[at..at + rounded.len()].copy_from_slice(&1.001f64.to_le_bytes());
    let document = Document::parse(data).expect("a document");
    let read = read_assembly(&document).expect("an assembly");
    assert_eq!((read.unread, read.references.len()), (1, 1));
    assert_eq!(read.references[0].rows, UNMOVED);
}

/// Without the list of the references that take part, none is taken for
/// suppressed; a list that does not read is said.
#[test]
fn an_assembly_without_its_lists_shows_all() {
    let hidden = Placed {
        hidden: true,
        suppressed: true,
        ..placed(0, UNMOVED)
    };
    let read = |more: &dyn Fn(&mut mitcad_cfb::Writer)| {
        let mut w = assembly(&["Block.par"], &[hidden, placed(0, TURNED)], 0, false);
        more(&mut w);
        let document = Document::parse(w.finish()).expect("a document");
        read_assembly(&document).expect("an assembly")
    };
    let plain = read(&|_| {});
    assert!(plain.notes.is_empty(), "{:?}", plain.notes);
    assert!(plain.references[0].hidden);
    assert!(plain.references.iter().all(|r| !r.suppressed));
    let cut = read(&|w| {
        w.stream("Preview/Structure/IOT", &[0; 30]);
    });
    assert_eq!(cut.notes.len(), 1);
    assert!(cut.references.iter().all(|r| !r.suppressed));
}

#[test]
fn an_assembly_whose_list_is_missing_is_refused() {
    let document = Document::parse(tested(Kind::Assembly).finish()).expect("a document");
    let why = read_assembly(&document).expect_err("no list");
    assert!(why.contains("the assembly's components"), "{why}");
}

/// Where the assembly was saved, from a link's two paths.
#[test]
fn a_link_tells_where_the_assembly_was() {
    let of = |path: &str, up: u16, down: &str| {
        Linked {
            path: path.into(),
            relative: Some((up, down.into())),
        }
        .assembly_path()
    };
    assert_eq!(
        of("Q:\\a\\b\\c.par", 1, "\\b\\C.PAR").as_deref(),
        Some("Q:\\a\\?")
    );
    assert_eq!(
        of("Q:\\a\\b\\c.par", 2, "\\b\\c.par").as_deref(),
        Some("Q:\\a\\?\\?")
    );
    // The way down is not the path's end, or not whole names of it.
    assert_eq!(of("Q:\\a\\b\\c.par", 1, "\\d.par"), None);
    assert_eq!(of("Q:\\a\\bc.par", 1, "c.par"), None);
}

#[test]
fn the_file_endings_name_the_kinds() {
    assert!(crate::is_component_path(Path::new("a.PAR")));
    assert!(crate::is_component_path(Path::new("a.psm")));
    assert!(!crate::is_component_path(Path::new("a.asm")));
    assert!(crate::is_assembly_path(Path::new("dir.par/a.Asm")));
}
