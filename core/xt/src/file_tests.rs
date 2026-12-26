// SPDX-License-Identifier: MIT
//! XT files (mitcad#5979): the text form and neutral binary read to the
//! same nodes, the block of `**`-lines before the data, the text form's
//! token rules as the format reference and real files give them, the
//! refused machine-dependent form, an assembly's structure and the names.

use crate::assembly::{self, structure};
use crate::convert::{Options, bodies, body};
use crate::read::{Form, NULL_REAL, TransmitKind, Value, XtError, XtFile, file_header};
use crate::testdata;

/// The cube and the cylinder written in the text form and in neutral
/// binary read to the same header fields and the same nodes, those of
/// the data `.sldprt` files embed, and convert alike.
#[test]
fn text_and_binary_files_read_the_same_nodes() {
    let cases = [
        (
            testdata::cube_file(0.01, true),
            testdata::cube_file(0.01, false),
            testdata::cube(0.01, false),
        ),
        (
            testdata::cylinder_file(0.005, 0.04, true),
            testdata::cylinder_file(0.005, 0.04, false),
            testdata::cylinder(0.005, 0.04, false),
        ),
    ];
    for (text, binary, embedded) in &cases {
        assert!(text.starts_with(b"**ABCDEFGHIJ"));
        assert!(binary.starts_with(b"**ABCDEFGHIJ"));
        // The text form in records of at most 80 characters, numbers cut
        // between two of them too.
        let body = String::from_utf8_lossy(text);
        assert!(body.lines().count() > 10);
        assert!(body.lines().all(|l| l.len() <= 80), "{body}");
        let t = XtFile::read(text).unwrap();
        let b = XtFile::read(binary).unwrap();
        let e = XtFile::parse(embedded).unwrap();
        assert_eq!(t.header.form, Form::Text);
        assert_eq!(b.header.form, Form::NeutralBinary);
        for other in [&b, &e] {
            assert_eq!(t.header.modeller, other.header.modeller);
            assert_eq!(t.header.schema, other.header.schema);
            assert_eq!(t.header.kind, TransmitKind::Part);
            assert_eq!(t.header.version, Some(2_501_213));
            assert_eq!(t.header.base_schema, other.header.base_schema);
            assert_eq!(t.nodes, other.nodes);
            assert_eq!(t.schemas, other.schemas);
        }
        assert_eq!(file_header(text).unwrap().form, Form::Text);
        assert_eq!(file_header(binary).unwrap().version, Some(2_501_213));
        let (tb, bb) = (
            bodies(&t, &Options::default()),
            bodies(&b, &Options::default()),
        );
        assert_eq!(tb.len(), 1);
        assert_eq!(bb.len(), 1);
        assert!(tb[0].issues.is_empty(), "{:?}", tb[0].issues);
        assert_eq!(tb[0].body.faces.len(), bb[0].body.faces.len());
        assert_eq!(tb[0].face_colours, bb[0].face_colours);
        assert_eq!(tb[0].geometry_box, bb[0].geometry_box);
    }
    // The cube's red face read from the text form.
    let t = XtFile::read(&cases[0].0).unwrap();
    let cube = &bodies(&t, &Options::default())[0];
    assert_eq!(cube.body.faces.len(), 6);
    assert_eq!(
        cube.face_colours.iter().flatten().collect::<Vec<_>>(),
        vec![&[1.0, 0.0, 0.0]]
    );
}

/// The text form of version 13, which embeds no schema, has no user field
/// size in its header (mitcad#6693): the first node follows the schema's
/// name, and read as the size its type left no nodes. It reads to the nodes
/// of the binary form, whose header has the size, without the block of
/// `**`-lines, with one that gives no size, and with one that gives it on a
/// line of its own; the user fields a block's size tells of are passed over.
#[test]
fn a_version_13_text_file_has_no_user_field_size_in_its_header() {
    let binary = XtFile::parse(&testdata::version_13_cube(0.01)).unwrap();
    let text = String::from_utf8(testdata::version_13_cube_file(0.01, 0)).unwrap();
    // (A BODY, index 1; the record ends there, at 80 characters.)
    assert!(text.contains("SCH_1300000_13006 12 1\n "), "{text}");
    assert!(text.contains("**PART2;USFLD_SIZE=0;\n"));
    let with_block = |part: &str| text.replace("**PART2;USFLD_SIZE=0;\n", part);
    let cases = [
        ("the block's size", text.clone(), 0),
        ("no size in the block", with_block("**PART2;\n"), 0),
        ("no second part", with_block(""), 0),
        (
            "a line for each field",
            with_block("**PART2;\r\nSCH=SCH_2300156_20000;\r\nUSFLD_SIZE=0;\r\n"),
            0,
        ),
        ("no block", text[text.find("T51 ").unwrap()..].to_owned(), 0),
        (
            "two user fields",
            String::from_utf8(testdata::version_13_cube_file(0.01, 2)).unwrap(),
            2,
        ),
    ];
    for (case, data, user_field_size) in &cases {
        let file = XtFile::read(data.as_bytes()).unwrap_or_else(|e| panic!("{case}: {e}"));
        assert_eq!(file.header.form, Form::Text, "{case}");
        assert_eq!(file.header.schema, "SCH_1300000_13006", "{case}");
        assert_eq!(file.header.base_schema, None, "{case}");
        assert_eq!(file.header.version, Some(1_300_243), "{case}");
        assert_eq!(file.header.user_field_size, *user_field_size, "{case}");
        assert_eq!(file_header(data.as_bytes()).unwrap(), file.header, "{case}");
        assert!(!file.nodes.is_empty(), "{case}");
        assert_eq!(file.nodes, binary.nodes, "{case}");
        assert_eq!(file.schemas, binary.schemas, "{case}");
        let read = bodies(&file, &Options::default());
        assert_eq!(read.len(), 1, "{case}");
        assert!(read[0].issues.is_empty(), "{case}: {:?}", read[0].issues);
        assert_eq!(read[0].body.faces.len(), 6, "{case}");
    }
    // A size that is no number is damage, not a size of 0.
    let damaged = with_block("**PART2;USFLD_SIZE=two;\n");
    assert!(matches!(
        XtFile::read(damaged.as_bytes()),
        Err(XtError::Invalid(_))
    ));
}

/// The text form as the format reference and real files write it: a
/// number followed by one space, a character field and a logical without
/// one (a region's `S` against the next node's type), `?` for an unset
/// double or vector, a LIST's schema differences with inserted fields
/// (`I`, short strings `9 list_type`, a pointer class without a type),
/// the records cut inside a number, line ends of either kind.
#[test]
fn the_text_form_reads_its_tokens() {
    let data = concat!(
        "**ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz**************************\r\n",
        "**PART1;FORMAT=text;\r\n",
        "**END_OF_HEADER*****************************************************************\r\n",
        "T51 : TRANSMIT FILE created by modeller version 140027923 SCH_1400279_14000_1300\r\n",
        "6185 0 29 255 7 719 0 10 16 0 -.014691540\n",
        "37364162 .001359374544767262 .004191000000000445 19 255 13 34 0 1 0 8 4 S70 11 C",
        "I9 list_type0 0 1 uI10 notransmit0 0 1 lCCCDCCDI12 finger_index0 0 1 dI12 finger_",
        "block1012 0 CZ2 0 4 T1 0 0 3 1 0 0 5 83 255 3 15 1e3 ?762e-6 79 255 15 16 SDL/TYSA_",
        "COLOUR30 255 40 41 0 7 0 0 0 +? 0 0 1 1 0 \n",
    );
    let file = XtFile::read(data.as_bytes()).unwrap();
    assert_eq!(file.header.form, Form::Text);
    assert_eq!(file.header.version, Some(1_400_279));
    assert_eq!(file.header.base_schema, Some(13006));
    assert_eq!(file.header.schema, "SCH_1400279_14000_13006");
    assert_eq!(file.nodes.len(), 6);
    let point = file.node(7).unwrap();
    assert_eq!(point.int("node_id"), Some(719));
    assert_eq!(point.ptr("owner"), Some(10));
    assert_eq!(
        point.vector("pvec"),
        Some([
            -0.01469154037364162,
            0.001359374544767262,
            0.004191000000000445
        ])
    );
    let region = file.node(13).unwrap();
    assert_eq!(region.ptr("body"), Some(1));
    assert_eq!(region.ptr("shell"), Some(4));
    assert_eq!(region.char("type"), Some('S'));
    let list = file.node(2).unwrap();
    assert_eq!(list.type_name(), "LIST");
    assert_eq!(list.int("list_type"), Some(4));
    assert_eq!(list.int("notransmit"), Some(1));
    assert_eq!(list.ptr("owner"), Some(1));
    assert_eq!(list.int("list_length"), Some(3));
    assert_eq!(list.int("block_length"), Some(1));
    assert_eq!(list.ptr("list_block"), Some(5));
    assert_eq!(list.get("size_of_entry"), None);
    let values = file.node(15).unwrap();
    assert_eq!(values.reals("values"), vec![1000.0, NULL_REAL, 762e-6]);
    assert_eq!(
        file.node(16).unwrap().text("string"),
        Some("SDL/TYSA_COLOUR")
    );
    let line = file.node(40).unwrap();
    assert_eq!(line.char("sense"), Some('+'));
    assert_eq!(line.vector("pvec"), None);
    assert_eq!(line.vector("direction"), Some([0.0, 0.0, 1.0]));
    // The same data without its header block reads alike.
    let bare = &data[data.find("T51").unwrap()..];
    assert_eq!(XtFile::read(bare.as_bytes()).unwrap().nodes, file.nodes);
}

/// The machine-dependent binary forms (bare binary, `B`; the typed one,
/// `PS\0\x01`) are refused with their reason in words; so is a file that
/// is no XT data, and a header block without its end.
#[test]
fn machine_dependent_files_are_refused_in_words() {
    let block = "**ABCDEFGHIJKLMNOPQRSTUVWXYZ**\n**END_OF_HEADER*****\n";
    for magic in [&b"PS\0\x01\x08\x00"[..], &b"B\x00\x33: TRANSMIT"[..]] {
        let mut data = block.as_bytes().to_vec();
        data.extend_from_slice(magic);
        let e = XtFile::read(&data).unwrap_err();
        assert!(matches!(e, XtError::NotNeutralBinary(_)), "{e:?}");
        assert!(
            e.to_string().contains("machine-dependent binary form"),
            "{e}"
        );
    }
    assert!(
        XtFile::read(b"solid cube\nfacet normal 0 0 1\n")
            .unwrap_err()
            .to_string()
            .contains("no XT header")
    );
    assert!(matches!(
        XtFile::read(b"**ABCDEF\n**PART1;\nT51 : TRANSMIT"),
        Err(XtError::Invalid(_))
    ));
    // A text form cut short ends early, never hangs or allocates much.
    let text = testdata::cube_file(0.01, true);
    for cut in [text.len() / 2, text.len() - 4] {
        assert!(XtFile::read(&text[..cut]).is_err(), "cut at {cut}");
    }
}

/// An assembly transmit: its root assembly named `Frame`, its part (a
/// cube named `Block`) once, placed by its two instances' transforms; in
/// either form.
#[test]
fn an_assembly_s_structure_and_names_read() {
    for text in [true, false] {
        let file = XtFile::read(&testdata::assembly_file(text)).unwrap();
        let s = structure(&file).expect("an assembly");
        assert!(s.issues.is_empty(), "{:?}", s.issues);
        assert_eq!(s.parts.len(), 2);
        assert!(s.parts[0].assembly);
        assert_eq!(s.parts[0].name.as_deref(), Some("Frame"));
        assert!(!s.parts[1].assembly);
        assert_eq!(s.parts[1].name.as_deref(), Some("Block"));
        let instances = &s.parts[0].instances;
        assert_eq!(instances.len(), 2);
        for (k, instance) in instances.iter().enumerate() {
            assert_eq!(instance.part, 1);
            assert_eq!(instance.rows, testdata::ASSEMBLY_PLACEMENTS[k]);
        }
        let cube = body(&file, s.parts[1].node, &Options::default()).unwrap();
        assert_eq!(cube.body.faces.len(), 6);
        assert!(cube.issues.is_empty(), "{:?}", cube.issues);
        assert!(body(&file, s.parts[0].node, &Options::default()).is_none());
    }
    // A body's transmit has no assembly structure.
    let file = XtFile::read(&testdata::cube_file(0.01, true)).unwrap();
    assert!(structure(&file).is_none());
    assert_eq!(assembly::name_of(file.root().unwrap()), None);
}

/// A transform acts as `x' = (R x + t) * scale`, R row by row; a
/// perspective transform or a zero scale is refused.
#[test]
fn a_transform_s_placement_is_in_column_form() {
    let mut w = crate::write::Writer::part(false);
    let t = |index: u32, scale: f64, perspective: [f64; 3]| {
        crate::write::base_node(
            crate::schema::node::TRANSFORM,
            index,
            &[
                (
                    "rotation_matrix",
                    Value::Reals(vec![0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
                ),
                ("translation_vector", Value::Vector([1.0, 2.0, 3.0])),
                ("scale", Value::Real(scale)),
                ("perspective_vector", Value::Vector(perspective)),
            ],
        )
    };
    w.node(t(2, 2.0, [0.0; 3]));
    w.node(t(3, 0.0, [0.0; 3]));
    w.node(t(4, 1.0, [0.0, 0.0, 0.5]));
    let file = XtFile::parse(&w.finish()).unwrap();
    let rows = assembly::placement(file.node(2).unwrap()).unwrap();
    assert_eq!(
        rows,
        [
            [0.0, -2.0, 0.0, 2.0],
            [2.0, 0.0, 0.0, 4.0],
            [0.0, 0.0, 2.0, 6.0]
        ]
    );
    assert!(assembly::placement(file.node(3).unwrap()).is_err());
    assert!(assembly::placement(file.node(4).unwrap()).is_err());
}

/// A face on foreign geometry, which the converter does not read, is an
/// issue of its body in words, its face left out.
#[test]
fn a_face_on_foreign_geometry_is_an_issue() {
    let file = XtFile::read(&testdata::foreign_face_cube_file(0.01, true)).unwrap();
    let read = bodies(&file, &Options::default());
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].skipped_faces, 1);
    assert!(
        read[0]
            .issues
            .iter()
            .any(|i| i == "a face's surface: foreign geometry"),
        "{:?}",
        read[0].issues
    );
}
