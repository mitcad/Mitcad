// SPDX-License-Identifier: MIT
//! A writer of small drawings for the tests (here, in the import's tests
//! and `mitcad-cli import-dwg --write-test`): the structures the reader
//! reads, written as the specification describes them, for every
//! version. The bodies' B-rep records come from Mitcad's own ASM writer
//! (`mitcad_asm::testdata`).
//!
//! [`test_drawing`] is a small truss: a block `Brace` (a cube solid), a
//! block `Segment` (a cylinder chord and two inserts of `Brace`), two
//! inserts of `Segment` in model space, an array insert of `Brace`, an
//! insert of `Brace` scaled by 2, two 3D faces, a polyface mesh (a
//! tetrahedron), a subdivision mesh (a cube) and a line.

use std::collections::BTreeMap;

use crate::Version;
use crate::classes::Class;
use crate::fixture::ObjectWriter;
use crate::header::HeaderVars;
use crate::objects::{Color, nearest_aci, types};

/// The maintenance release the test files claim.
pub use crate::header::MAINTENANCE;
/// The objects one after another (in the object map's module).
pub use crate::objmap::object_stream;

/// What an entity of the test drawing is.
#[derive(Clone, Debug)]
pub enum TestEntity {
    /// A B-rep entity with an ASM binary file; `text` keeps it in the text
    /// form up to R2010.
    Solid {
        asm: Vec<u8>,
        text: bool,
    },
    Face3d([[f64; 3]; 4]),
    /// A polyface mesh: vertices, faces (1-based indices).
    Pface {
        vertices: Vec<[f64; 3]>,
        faces: Vec<[i16; 4]>,
    },
    Insert {
        block: u64,
        point: [f64; 3],
        scale: [f64; 3],
        rotation: f64,
        array: Option<(i16, i16, f64, f64)>,
    },
    Mesh {
        vertices: Vec<[f64; 3]>,
        faces: Vec<Vec<u32>>,
    },
    Line([f64; 3], [f64; 3]),
}

/// An entity with its handle, owner (a block header, or None for model
/// space), layer and colour index.
#[derive(Clone, Debug)]
pub struct Placed {
    pub handle: u64,
    pub owner: Option<u64>,
    pub layer: u64,
    pub color: i16,
    pub invisible: bool,
    pub entity: TestEntity,
}

/// A layer: an index or a true colour (before R2004 the nearest index),
/// on or off, thawed or frozen.
#[derive(Clone, Debug)]
pub struct TestLayer {
    pub handle: u64,
    pub name: String,
    pub color: Color,
    pub off: bool,
    pub frozen: bool,
}

/// A test drawing.
#[derive(Clone, Debug)]
pub struct TestDrawing {
    pub header: HeaderVars,
    pub layers: Vec<TestLayer>,
    /// Block header handle, name, base point.
    pub blocks: Vec<(u64, String, [f64; 3])>,
    pub entities: Vec<Placed>,
}

pub const MODEL_SPACE: u64 = 0x1f;
pub const BRACE: u64 = 0x20;
pub const SEGMENT: u64 = 0x21;
/// The blocks of the test case `hidden`.
pub const PLATE: u64 = 0x22;
pub const FRAME: u64 = 0x23;
pub const CELL: u64 = 0x24;
pub const LAYER_0: u64 = 0x10;
pub const LAYER_TUBES: u64 = 0x11;

fn layer(handle: u64, name: &str, color: Color, off: bool) -> TestLayer {
    TestLayer {
        handle,
        name: name.into(),
        color,
        off,
        frozen: false,
    }
}

/// A test body: a cube or a cylinder, in the binary form.
fn solid(asm: Vec<u8>) -> TestEntity {
    TestEntity::Solid { asm, text: false }
}

/// The test drawing described in the module docs.
pub fn test_drawing() -> TestDrawing {
    let cube = mitcad_asm::testdata::cube_blob();
    let cylinder = mitcad_asm::testdata::cylinder_blob();
    let rigid = |block, point, rotation| TestEntity::Insert {
        block,
        point,
        scale: [1.0; 3],
        rotation,
        array: None,
    };
    let e = |handle, owner, layer, color, entity| Placed {
        handle,
        owner,
        layer,
        color,
        invisible: false,
        entity,
    };
    let s = 1.0 / 3f64.sqrt();
    TestDrawing {
        header: HeaderVars {
            insunits: Some(4),
            insbase: None,
            // The box of the content: the chords' radius at the origin, the
            // subdivision mesh's far side, the array's last row, the 3D
            // faces' height.
            extmin: Some([-1.0, -1.0, 0.0]),
            extmax: Some([81.732, 45.0, 31.0]),
            handseed: Some(0x100),
            lwdisplay: None,
            xclipframe: None,
            splinesegs: None,
            splinetype: None,
        },
        layers: vec![
            layer(LAYER_0, "0", Color::Index(7), false),
            layer(LAYER_TUBES, "Tubes", Color::Index(1), false),
        ],
        blocks: vec![
            (MODEL_SPACE, "*Model_Space".into(), [0.0; 3]),
            (BRACE, "Brace".into(), [0.0; 3]),
            (SEGMENT, "Segment".into(), [0.0; 3]),
        ],
        entities: vec![
            e(
                0x30,
                Some(BRACE),
                LAYER_TUBES,
                256,
                TestEntity::Solid {
                    asm: cube,
                    text: true,
                },
            ),
            e(
                0x31,
                Some(SEGMENT),
                LAYER_TUBES,
                3,
                TestEntity::Solid {
                    asm: cylinder,
                    text: false,
                },
            ),
            e(
                0x32,
                Some(SEGMENT),
                LAYER_0,
                256,
                rigid(BRACE, [5.0, 0.0, 0.0], 0.0),
            ),
            e(
                0x33,
                Some(SEGMENT),
                LAYER_0,
                256,
                rigid(BRACE, [10.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2),
            ),
            e(
                0x40,
                None,
                LAYER_0,
                256,
                rigid(SEGMENT, [0.0, 0.0, 0.0], 0.0),
            ),
            e(
                0x41,
                None,
                LAYER_0,
                256,
                rigid(SEGMENT, [0.0, 20.0, 0.0], std::f64::consts::FRAC_PI_2),
            ),
            e(
                0x42,
                None,
                LAYER_0,
                5,
                TestEntity::Face3d([
                    [0.0, 0.0, 30.0],
                    [1.0, 0.0, 30.0],
                    [1.0, 1.0, 30.0],
                    [0.0, 1.0, 30.0],
                ]),
            ),
            e(
                0x43,
                None,
                LAYER_0,
                5,
                TestEntity::Face3d([
                    [0.0, 0.0, 31.0],
                    [1.0, 0.0, 31.0],
                    [1.0, 1.0, 31.0],
                    [1.0, 1.0, 31.0],
                ]),
            ),
            e(
                0x44,
                None,
                LAYER_TUBES,
                256,
                TestEntity::Pface {
                    vertices: vec![
                        [50.0, 0.0, 0.0],
                        [51.0, 0.0, 0.0],
                        [50.0, 1.0, 0.0],
                        [50.0, 0.0, 1.0],
                    ],
                    faces: vec![[1, 3, 2, 0], [1, 2, 4, 0], [2, 3, 4, 0], [3, 1, 4, 0]],
                },
            ),
            e(
                0x60,
                None,
                LAYER_0,
                256,
                TestEntity::Insert {
                    block: BRACE,
                    point: [0.0, 40.0, 0.0],
                    scale: [1.0; 3],
                    rotation: 0.0,
                    array: Some((3, 2, 2.0, 4.0)),
                },
            ),
            e(
                0x61,
                None,
                LAYER_0,
                256,
                TestEntity::Insert {
                    block: BRACE,
                    point: [70.0, 0.0, 0.0],
                    scale: [2.0; 3],
                    rotation: 0.0,
                    array: None,
                },
            ),
            e(
                0x62,
                None,
                LAYER_0,
                256,
                TestEntity::Mesh {
                    vertices: (0..8)
                        .map(|i| {
                            [
                                80.0 + f64::from(i & 1) * s * 3.0,
                                f64::from(i >> 1 & 1),
                                f64::from(i >> 2 & 1),
                            ]
                        })
                        .collect(),
                    faces: vec![
                        vec![0, 2, 3, 1],
                        vec![4, 5, 7, 6],
                        vec![0, 1, 5, 4],
                        vec![2, 6, 7, 3],
                        vec![0, 4, 6, 2],
                        vec![1, 3, 7, 5],
                    ],
                },
            ),
            e(
                0x63,
                None,
                LAYER_0,
                256,
                TestEntity::Line([0.0; 3], [1.0, 1.0, 1.0]),
            ),
        ],
    }
}

/// The test drawing with a case of an import test added (`mitcad-cli
/// import-dwg --write-test --case`), or `None` for an unknown case:
///
/// - `empty-solid`: a solid in model space (handle 64) whose B-rep record
///   has faces but no point positions, so that none of its faces can be
///   built (mitcad#589: such a body ended the whole import);
/// - `layers`: a cube in model space on each of three more layers, all
///   coloured by layer: `Indexed` (the colour index 3), `True` (a true
///   colour) and `Off` (the index 5, off) (mitcad#6291);
/// - `hidden`: the ways a drawing hides its content (mitcad#6300), on the
///   layers `Frozen` (index 3), `Off` (index 5) and `Shown` (index 4):
///   solids on `Frozen` and, invisible, on `Tubes`; an invisible 3D face;
///   the block `Plate` (a cube on layer `0`) inserted on `Shown`, `Off` and
///   `Frozen` and, invisible, on `Shown`; the block `Frame` (a cube on layer
///   `0`, a cylinder on `Tubes`) inserted on the three layers and scaled on
///   `Off` and `Frozen`; the block `Cell` (a `Plate` on layer `0`) inserted
///   on `Shown` and `Off`;
/// - `inward-corners`: meshes with faces a fan from the first corner does
///   not cover (mitcad#6466): a subdivision mesh, an L-shaped prism of
///   volume 3 and area 14 (handle 64), and a polyface mesh of an arrowhead
///   of area 4 and a rectangle of area 8 (handle 65; its parts follow, to
///   6e), and a 3D face of the same arrowhead in the color index 6
///   (handle 6f).
pub fn test_case(name: &str) -> Option<TestDrawing> {
    let mut d = test_drawing();
    match name {
        "" => {}
        "empty-solid" => d.entities.push(Placed {
            handle: 0x64,
            owner: None,
            layer: LAYER_0,
            color: 256,
            invisible: false,
            entity: solid(mitcad_asm::testdata::cube_without_points_blob()),
        }),
        "layers" => {
            for (handle, name, color, off) in [
                (0x12, "Indexed", Color::Index(3), false),
                (0x13, "True", Color::Rgb([200, 100, 50]), false),
                (0x14, "Off", Color::Index(5), true),
            ] {
                d.layers.push(layer(handle, name, color, off));
                d.entities.push(Placed {
                    handle: handle + 0x60,
                    owner: None,
                    layer: handle,
                    color: 256,
                    invisible: false,
                    entity: solid(mitcad_asm::testdata::cube_blob()),
                });
            }
        }
        "hidden" => add_hidden_case(&mut d),
        "inward-corners" => add_inward_corners_case(&mut d),
        _ => return None,
    }
    Some(d)
}

/// The test case `hidden` ([`test_case`]).
fn add_hidden_case(d: &mut TestDrawing) {
    const FROZEN: u64 = 0x12;
    const OFF: u64 = 0x13;
    const SHOWN: u64 = 0x14;
    d.layers.extend([
        TestLayer {
            frozen: true,
            ..layer(FROZEN, "Frozen", Color::Index(3), false)
        },
        layer(OFF, "Off", Color::Index(5), true),
        layer(SHOWN, "Shown", Color::Index(4), false),
    ]);
    for (block, name) in [(PLATE, "Plate"), (FRAME, "Frame"), (CELL, "Cell")] {
        d.blocks.push((block, name.into(), [0.0; 3]));
    }
    let cube = || solid(mitcad_asm::testdata::cube_blob());
    let cylinder = || solid(mitcad_asm::testdata::cylinder_blob());
    let insert = |block, x: f64, scale: f64| TestEntity::Insert {
        block,
        point: [x, 10.0, 0.0],
        scale: [scale; 3],
        rotation: 0.0,
        array: None,
    };
    let mut add = |handle, owner, layer, color, invisible, entity| {
        d.entities.push(Placed {
            handle,
            owner,
            layer,
            color,
            invisible,
            entity,
        });
    };
    add(0x34, Some(PLATE), LAYER_0, 256, false, cube());
    add(0x35, Some(FRAME), LAYER_0, 256, false, cube());
    add(0x36, Some(FRAME), LAYER_TUBES, 256, false, cylinder());
    add(
        0x37,
        Some(CELL),
        LAYER_0,
        256,
        false,
        insert(PLATE, 0.0, 1.0),
    );
    add(0x70, None, FROZEN, 256, false, cube());
    add(0x71, None, LAYER_TUBES, 256, true, cube());
    add(0x72, None, SHOWN, 256, false, insert(PLATE, 20.0, 1.0));
    add(0x73, None, OFF, 256, false, insert(PLATE, 22.0, 1.0));
    add(0x74, None, FROZEN, 256, false, insert(PLATE, 24.0, 1.0));
    add(0x75, None, SHOWN, 256, true, insert(PLATE, 26.0, 1.0));
    add(0x76, None, SHOWN, 256, false, insert(FRAME, 40.0, 1.0));
    add(0x77, None, OFF, 256, false, insert(FRAME, 44.0, 1.0));
    add(0x78, None, FROZEN, 256, false, insert(FRAME, 48.0, 1.0));
    add(0x79, None, OFF, 256, false, insert(FRAME, 52.0, 2.0));
    add(0x7a, None, FROZEN, 256, false, insert(FRAME, 56.0, 2.0));
    add(0x7b, None, SHOWN, 256, false, insert(CELL, 30.0, 1.0));
    add(0x7c, None, OFF, 256, false, insert(CELL, 34.0, 1.0));
    let face = [
        [2.0, 0.0, 30.0],
        [3.0, 0.0, 30.0],
        [3.0, 1.0, 30.0],
        [2.0, 1.0, 30.0],
    ];
    add(0x7d, None, LAYER_0, 5, true, TestEntity::Face3d(face));
}

/// The test case `inward-corners` ([`test_case`]).
fn add_inward_corners_case(d: &mut TestDrawing) {
    // The L from a corner that does not see all of it.
    let l = [
        [2.0, 0.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 2.0],
        [0.0, 2.0],
        [0.0, 0.0],
    ];
    let vertices = [0.0, 1.0]
        .iter()
        .flat_map(|&z| l.map(|[x, y]| [90.0 + x, y, z]))
        .collect();
    let mut faces: Vec<Vec<u32>> = vec![vec![0, 5, 4, 3, 2, 1], (6..12).collect()];
    faces.extend((0..6).map(|i| {
        let j = (i + 1) % 6;
        vec![i, j, j + 6, i + 6]
    }));
    // Its second corner is the inward one.
    let arrowhead = [
        [100.0, 4.0, 0.0],
        [100.0, 1.0, 1.0],
        [100.0, 0.0, 4.0],
        [100.0, 0.0, 0.0],
    ];
    let mut corners = arrowhead.to_vec();
    corners.extend([[102.0, 0.0, 0.0], [102.0, 4.0, 0.0]]);
    let polyface = TestEntity::Pface {
        vertices: corners,
        faces: vec![[1, 2, -3, 4], [1, 4, 5, 6]],
    };
    for (handle, color, entity) in [
        (0x64, 256, TestEntity::Mesh { vertices, faces }),
        (0x65, 256, polyface),
        (0x6f, 6, TestEntity::Face3d(arrowhead)),
    ] {
        d.entities.push(Placed {
            handle,
            owner: None,
            layer: LAYER_0,
            color,
            invisible: false,
            entity,
        });
    }
}

/// The classes of the test drawing.
pub fn test_classes() -> Vec<Class> {
    vec![Class {
        number: 500,
        flags: 0,
        app_name: "ObjectDBX Classes".into(),
        cpp_name: "AcDbSubDMesh".into(),
        dxf_name: "MESH".into(),
        entity: true,
    }]
}

/// A table entry's flags: the 64-flag (set: referenced), before R2007 the
/// xref index plus one, the xref dependency.
fn table_entry_flags(w: &mut ObjectWriter) {
    w.data.bit(true);
    if w.v < Version::R2007 {
        w.data.bs(0);
    }
    w.data.bit(false);
}

/// The common data of a non-entity object.
fn object_common(w: &mut ObjectWriter, owner: u64) {
    w.data.bl(0);
    if w.v >= Version::R2004 {
        w.data.bit(true);
    }
    if w.v >= Version::R2013 {
        w.data.bit(false);
    }
    w.h(4, owner);
    if w.v < Version::R2004 {
        w.h(3, 0);
    }
}

/// The common data of an entity, with the layer, the colour and whether it
/// is invisible.
fn entity_common(
    w: &mut ObjectWriter,
    owner: Option<u64>,
    layer: u64,
    color: i16,
    invisible: bool,
    has_ds: bool,
) {
    let v = w.v;
    w.data.bb(if owner.is_some() { 0 } else { 2 });
    w.data.bl(0);
    if v >= Version::R2004 {
        w.data.bit(true);
    }
    if v >= Version::R2013 {
        w.data.bit(has_ds);
    }
    if v <= Version::R14 {
        w.data.bit(true);
    }
    // No links (up to R2000; later versions have no bit for them).
    if v <= Version::R2000 {
        w.data.bit(true);
    }
    w.data.bs(color);
    w.data.bd(1.0);
    if v >= Version::R2000 {
        w.data.bb(0).bb(0);
    }
    if v >= Version::R2007 {
        w.data.bb(0).rc(0);
    }
    if v >= Version::R2010 {
        w.data.bit(false).bit(false).bit(false);
    }
    w.data.bs(i16::from(invisible));
    if v >= Version::R2000 {
        w.data.rc(0x1d);
    }
    if let Some(o) = owner {
        w.h(4, o);
    }
    if v < Version::R2004 {
        w.h(3, 0);
    }
    if v <= Version::R14 {
        w.h(5, layer);
    }
    if v >= Version::R2000 {
        w.h(5, layer);
    }
}

/// The objects of a drawing: handle to bytes.
/// The objects by handle, and the B-rep records for the data storage.
type Written = (BTreeMap<u64, Vec<u8>>, Vec<(u64, Vec<u8>)>);

fn objects(d: &TestDrawing, v: Version) -> Written {
    let mut out = BTreeMap::new();
    let mut stored = Vec::new();
    // Block control and layer control.
    let mut w = ObjectWriter::new(v, types::BLOCK_CONTROL, 1, false);
    object_common(&mut w, 0);
    w.data.bl(d.blocks.len() as i32 - 1);
    out.insert(1, w.finish(false));
    let mut w = ObjectWriter::new(v, types::LAYER_CONTROL, 2, false);
    object_common(&mut w, 0);
    w.data.bl(d.layers.len() as i32);
    out.insert(2, w.finish(false));
    for l in &d.layers {
        let mut w = ObjectWriter::new(v, types::LAYER, l.handle, false);
        object_common(&mut w, 2);
        w.text(&l.name);
        table_entry_flags(&mut w);
        if v <= Version::R14 {
            w.data.bit(l.frozen).bit(!l.off).bit(false).bit(false);
        } else {
            // Plotted, the default line weight; the 1 bit: frozen, the 2
            // bit: off.
            w.data
                .bs(0x3f0 | i16::from(l.frozen) | (i16::from(l.off) << 1));
        }
        // The index (negated for a layer that is off), and the value that
        // R2004 on has in its place, the index 0.
        let (index, value) = match l.color {
            Color::ByLayer => (256, 0xc000_0000),
            Color::ByBlock => (0, 0xc100_0000),
            Color::Index(i) => (i16::from(i), 0xc300_0000 | u32::from(i)),
            Color::Rgb([r, g, b]) => {
                let rgb = u32::from_be_bytes([0, r, g, b]);
                (nearest_aci(rgb), 0xc200_0000 | rgb)
            }
        };
        if v >= Version::R2004 {
            w.data.bs(0).bl(value as i32).rc(0);
        } else {
            w.data.bs(if l.off { -index } else { index });
        }
        out.insert(l.handle, w.finish(false));
    }
    for (handle, name, base) in &d.blocks {
        let mut w = ObjectWriter::new(v, types::BLOCK_HEADER, *handle, false);
        object_common(&mut w, 1);
        w.text(name);
        table_entry_flags(&mut w);
        w.data
            .bit(name.starts_with('*'))
            .bit(false)
            .bit(false)
            .bit(false);
        if v >= Version::R2000 {
            w.data.bit(false);
        }
        if v >= Version::R2004 {
            w.data.bl(0);
        }
        w.data.bd3(*base);
        w.text("");
        if v >= Version::R2000 {
            w.data.rc(0);
            w.text("");
            w.data.bl(0);
        }
        if v >= Version::R2007 {
            w.data.bs(0).bit(true).rc(0);
        }
        out.insert(*handle, w.finish(false));
    }
    for p in &d.entities {
        let (code, has_ds) = match &p.entity {
            TestEntity::Solid { .. } => (types::SOLID3D, v >= Version::R2013),
            TestEntity::Face3d(_) => (types::FACE3D, false),
            TestEntity::Pface { .. } => (types::POLYLINE_PFACE, false),
            TestEntity::Insert { array: None, .. } => (types::INSERT, false),
            TestEntity::Insert { .. } => (types::MINSERT, false),
            TestEntity::Mesh { .. } => (500, false),
            TestEntity::Line(..) => (types::LINE, false),
        };
        let mut w = ObjectWriter::new(v, code, p.handle, true);
        entity_common(&mut w, p.owner, p.layer, p.color, p.invisible, has_ds);
        match &p.entity {
            TestEntity::Solid { asm, text } => {
                if has_ds {
                    w.data.bit(true);
                    stored.push((p.handle, asm.clone()));
                } else if *text {
                    let file = mitcad_asm::asm::AsmFile::parse(asm).expect("a test body");
                    let sat = mitcad_asm::asm::text::from_binary(&file);
                    let masked = crate::solid::mask(sat.as_bytes());
                    w.data.bit(false).bit(false).bs(1);
                    for chunk in masked.chunks(4096) {
                        w.data.bl(chunk.len() as i32).bytes(chunk);
                    }
                    w.data.bl(0);
                } else {
                    w.data.bit(false).bit(false).bs(2).bytes(asm);
                }
                // No wireframe or silhouettes.
                w.data.bit(false).bl(0);
                if v >= Version::R2007 {
                    w.data.bl(0);
                    w.h(5, 0);
                }
            }
            TestEntity::Face3d(c) => {
                if v < Version::R2000 {
                    for p in c {
                        w.data.bd3(*p);
                    }
                    w.data.bs(0);
                } else {
                    w.data.bit(true).bit(c[0][2] == 0.0);
                    w.data.rd(c[0][0]).rd(c[0][1]);
                    if c[0][2] != 0.0 {
                        w.data.rd(c[0][2]);
                    }
                    for i in 1..4 {
                        for (v, d) in c[i].iter().zip(c[i - 1]) {
                            w.data.dd(*v, d);
                        }
                    }
                }
            }
            TestEntity::Pface { vertices, faces } => {
                w.data.bs(vertices.len() as i16).bs(faces.len() as i16);
                let first = p.handle + 1;
                let count = vertices.len() + faces.len();
                let seqend = first + count as u64;
                if v >= Version::R2004 {
                    w.data.bl(count as i32);
                    for k in 0..count as u64 {
                        w.h(3, first + k);
                    }
                } else {
                    w.h(4, first);
                    w.h(4, seqend - 1);
                }
                w.h(3, seqend);
                // The vertices, the faces and the end.
                let mut k = first;
                for point in vertices {
                    let mut vw = ObjectWriter::new(v, types::VERTEX_PFACE, k, true);
                    entity_common(&mut vw, Some(p.handle), p.layer, 256, false, false);
                    vw.data.rc(192).bd3(*point);
                    out.insert(k, vw.finish(false));
                    k += 1;
                }
                for f in faces {
                    let mut fw = ObjectWriter::new(v, types::VERTEX_PFACE_FACE, k, true);
                    entity_common(&mut fw, Some(p.handle), p.layer, 256, false, false);
                    for i in f {
                        fw.data.bs(*i);
                    }
                    out.insert(k, fw.finish(false));
                    k += 1;
                }
                let mut sw = ObjectWriter::new(v, types::SEQEND, k, true);
                entity_common(&mut sw, Some(p.handle), p.layer, 256, false, false);
                out.insert(k, sw.finish(false));
            }
            TestEntity::Insert {
                block,
                point,
                scale,
                rotation,
                array,
            } => {
                w.data.bd3(*point);
                if v < Version::R2000 {
                    w.data.bd3(*scale);
                } else if *scale == [1.0; 3] {
                    w.data.bb(3);
                } else if scale[1] == scale[0] && scale[2] == scale[0] {
                    w.data.bb(2).rd(scale[0]);
                } else {
                    w.data
                        .bb(0)
                        .rd(scale[0])
                        .dd(scale[1], scale[0])
                        .dd(scale[2], scale[0]);
                }
                w.data.bd(*rotation).bd3([0.0, 0.0, 1.0]).bit(false);
                if let Some((cols, rows, cs, rs)) = array {
                    w.data.bs(*cols).bs(*rows).bd(*cs).bd(*rs);
                }
                w.h(5, *block);
            }
            TestEntity::Mesh { vertices, faces } => {
                w.data.bs(2).bit(false).bl(0).bl(vertices.len() as i32);
                for p in vertices {
                    w.data.bd3(*p);
                }
                let list: usize = faces.iter().map(|f| f.len() + 1).sum();
                w.data.bl(list as i32);
                for f in faces {
                    w.data.bl(f.len() as i32);
                    for &i in f {
                        w.data.bl(i as i32);
                    }
                }
                w.data.bl(0).bl(0);
            }
            TestEntity::Line(a, b) => {
                // R2000 on: the z's zero bit, x, y and z each as RD and
                // DD (the specification's 20.4.21); then the thickness
                // and the extrusion.
                if v < Version::R2000 {
                    w.data.bd3(*a).bd3(*b);
                } else {
                    let flat = a[2] == 0.0 && b[2] == 0.0;
                    w.data.bit(flat);
                    w.data.rd(a[0]).dd(b[0], a[0]).rd(a[1]).dd(b[1], a[1]);
                    if !flat {
                        w.data.rd(a[2]).dd(b[2], a[2]);
                    }
                }
                w.data.bt(0.0).be([0.0, 0.0, 1.0]);
            }
        }
        out.insert(p.handle, w.finish(has_ds));
    }
    (out, stored)
}

/// Writes the test drawing in a version.
pub fn write(d: &TestDrawing, v: Version) -> Vec<u8> {
    let classes = test_classes();
    let (objects, stored) = objects(d, v);
    crate::fixture::container(v, &d.header, &classes, &objects, &stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An R2004 3D solid as drawings store it, field by field (not with
    /// the writer's helpers): the common entity data has no links bit,
    /// and the B-rep data follows the line weight.
    #[test]
    fn an_r2004_solid_without_the_links_bit() {
        let v = Version::R2004;
        let mut w = ObjectWriter::new(v, types::SOLID3D, 0x7f, true);
        w.data.bb(2).bl(0).bit(true); // model space, no reactors, no xdictionary
        w.data.bs(256).bd(1.0).bb(0).bb(0).bs(0).rc(0x1d); // colour .. line weight
        let asm = mitcad_asm::testdata::cube_blob();
        w.data.bit(false).bit(false).bs(2).bytes(&asm);
        w.h(5, LAYER_0);
        let bytes = w.finish(false);
        let o = crate::objects::read(&bytes, 0, v, &[]).unwrap();
        let crate::objects::Kind::Entity(common, data) = o.kind else {
            panic!("not an entity");
        };
        assert_eq!(common.entmode, 2);
        assert_eq!(common.layer, Some(LAYER_0));
        assert_eq!(
            data,
            crate::objects::EntityData::Brep(crate::objects::BrepData::Binary(asm))
        );
    }

    /// An R2018 layer as drawings store it: after its 64-flag the xref
    /// dependency, no xref index; the colour as index, RGB and flags.
    #[test]
    fn an_r2018_layer_without_the_xref_index() {
        let v = Version::R2018;
        let mut w = ObjectWriter::new(v, types::LAYER, 0x46, false);
        w.data.bl(0).bit(false).bit(false); // reactors, xdictionary, data storage
        w.text("Tubes");
        w.data.bit(true).bit(false); // 64-flag, xref dependency
        w.data.bs(0x3f0); // plotting, line weight
        w.data.bs(0).bl(0xc300_0003u32 as i32).rc(0);
        w.h(4, 2);
        w.h(3, 0);
        let bytes = w.finish(false);
        let o = crate::objects::read(&bytes, 0, v, &[]).unwrap();
        let crate::objects::Kind::Layer(layer) = o.kind else {
            panic!("not a layer");
        };
        assert_eq!(layer.name, "Tubes");
        assert!(!layer.frozen && !layer.off);
        // The value's index, not the index 0 before it (mitcad#6291).
        assert_eq!(layer.color, Color::Index(3));
    }

    #[test]
    fn extents_never_computed_are_none() {
        let mut d = test_drawing();
        d.header.extmin = Some([1e20; 3]);
        d.header.extmax = Some([-1e20; 3]);
        let file = crate::read(&write(&d, Version::R2018)).unwrap();
        let scene = crate::scene::Scene::of(&file);
        assert_eq!(scene.extents, None);
        assert!(scene.account.warnings.iter().any(|w| w.contains("not set")));
    }

    #[test]
    fn a_block_inserted_nowhere_is_named() {
        let mut d = test_drawing();
        d.blocks.push((0x22, "Spare".into(), [0.0; 3]));
        d.entities.push(Placed {
            handle: 0x70,
            owner: Some(0x22),
            layer: LAYER_0,
            color: 256,
            invisible: false,
            entity: solid(mitcad_asm::testdata::cube_blob()),
        });
        let file = crate::read(&write(&d, Version::R2000)).unwrap();
        let plan = crate::scene::Scene::of(&file).plan();
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains("Spare") && w.contains("inserted nowhere")),
            "{:?}",
            plan.warnings
        );
    }

    #[test]
    fn the_test_drawing_reads_back_in_every_version() {
        let d = test_drawing();
        for v in Version::ALL {
            let bytes = write(&d, v);
            let file = match crate::read(&bytes) {
                Ok(f) => f,
                Err(e) => panic!("{v}: {e}"),
            };
            assert_eq!(file.version, v);
            assert!(file.failed.is_empty(), "{v}: {:?}", file.failed);
            assert!(file.warnings.is_empty(), "{v}: {:?}", file.warnings);
            let h = file.header.as_ref().unwrap();
            assert_eq!(h.extmax, Some([81.732, 45.0, 31.0]), "{v}");
            assert_eq!(h.extmin, Some([-1.0, -1.0, 0.0]), "{v}");
            if v >= Version::R2000 {
                assert_eq!(h.insunits, Some(4), "{v}");
            }
            assert_eq!(file.classes, test_classes(), "{v}");
            let counts = file.type_counts();
            assert_eq!(counts["3DSOLID"], 2, "{v}");
            assert_eq!(counts["INSERT"], 5, "{v}");
            assert_eq!(counts["MINSERT"], 1, "{v}");
            assert_eq!(counts["3DFACE"], 2, "{v}");
            assert_eq!(counts["VERTEX"], 8, "{v}");
            assert_eq!(counts["MESH"], 1, "{v}");
            assert_eq!(counts["BLOCK_RECORD"], 3, "{v}");
            assert_eq!(counts["LAYER"], 2, "{v}");
            if v >= Version::R2013 {
                assert_eq!(file.stored_breps.len(), 2, "{v}");
            }
            // The line, read as a 2D entity (mitcad#728).
            let line = &file.objects[&0x63].kind;
            assert!(
                matches!(line, crate::objects::Kind::Entity(_, crate::objects::EntityData::Line { start, end })
                    if *start == [0.0; 3] && *end == [1.0; 3]),
                "{v}: {line:?}"
            );
        }
    }
}
