// SPDX-License-Identifier: MIT
//! Small documents of our own in the containers the reader takes, for
//! tests: a component of given kernel streams, its list of bodies and
//! styles, and an assembly of linked files.

use mitcad_cfb::{Writer, guid_bytes};
use mitcad_xt::convert::Attribute;

use crate::document::{
    ASSEMBLY_CLASS, ASSEMBLY_FAMILY_CLASS, COMPONENT_CLASS, SHEET_METAL_CLASS, TESTED_RELEASE,
};

/// The storage the tests keep the kernel streams in.
pub const KERNEL: &str = "KERNEL";

/// A document's kind and release, its class id when it is none of ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Component,
    SheetMetal,
    Assembly,
    AssemblyFamily,
    Other,
}

/// A document with its kind and release, nothing in it yet.
pub fn document(kind: Kind, release: u16) -> Writer {
    let class = match kind {
        Kind::Component => COMPONENT_CLASS,
        Kind::SheetMetal => SHEET_METAL_CLASS,
        Kind::Assembly => ASSEMBLY_CLASS,
        Kind::AssemblyFamily => ASSEMBLY_FAMILY_CLASS,
        Kind::Other => "00000001-0002-0003-0405-060708090a0b",
    };
    let mut w = Writer::new();
    w.clsid("", guid_bytes(class).expect("a class id"));
    let mut version = 3u16.to_le_bytes().to_vec();
    version.extend(release.to_le_bytes());
    w.stream("DocVersion2", &version);
    w
}

/// A document of the tested release.
pub fn tested(kind: Kind) -> Writer {
    document(kind, TESTED_RELEASE)
}

/// The attributes of a body: its number and role, and its style.
pub fn body_attributes(number: u32, role: u32, style: Option<u32>) -> Vec<Attribute> {
    let mut out = vec![Attribute {
        name: "OWN/BODY_ID_ATTRIB".into(),
        reals: vec![f64::from(number), 1.0],
        text: format!("SE 219.0.0.91 Type{role}"),
        ..Attribute::default()
    }];
    out.extend(style.map(style_attribute));
    out
}

/// The attribute that names a style, of a body or a face.
pub fn style_attribute(key: u32) -> Attribute {
    Attribute {
        name: "OWN/Styles".into(),
        ints: vec![2, i64::from(key.cast_signed()), 0, 0, 0],
        ..Attribute::default()
    }
}

/// An entry of the document's list of bodies.
#[derive(Clone, Copy, Debug)]
pub struct ListedBody<'a> {
    pub number: u32,
    pub name: &'a str,
    pub shown: bool,
    pub construction: bool,
}

fn put(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend(v.to_le_bytes());
    }
}

fn size(n: usize) -> u32 {
    u32::try_from(n).expect("a small test document")
}

/// Text as UTF-16, its units counted before it when `counted`, a zero after
/// it when `ended`.
fn put_text(out: &mut Vec<u8>, text: &str, counted: bool, ended: bool) {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if ended {
        units.push(0);
    }
    if counted {
        put(out, &[size(units.len())]);
    }
    out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
}

/// The list of bodies (`PartsLiteData`).
pub fn body_list(bodies: &[ListedBody<'_>]) -> Vec<u8> {
    let mut out = vec![0; 12];
    for (i, b) in bodies.iter().enumerate() {
        out.extend(b"QQQQ");
        let shown = if b.shown { 0x0800 } else { 0 };
        put(
            &mut out,
            &[
                8,
                0x0010_103b | shown,
                0x14,
                if b.construction { 2 } else { 1 },
                b.number,
                size(i + 1),
            ],
        );
        put_text(&mut out, "Feature", true, true);
        out.extend([0; 76]);
        put_text(&mut out, b.name, true, false);
        out.extend([0; 8]);
    }
    out
}

/// A style: its key, name, colour and how much shines through.
pub type StyleRow<'a> = (u32, &'a str, [f32; 3], f32);

/// Adds a style library to a document, with the keys of the styles of the
/// bodies that name none (the component's own, construction bodies).
pub fn styles(w: &mut Writer, rows: &[StyleRow<'_>], model: u32, construction: u32) {
    let mut library = Vec::new();
    for (key, name, colour, transparency) in rows {
        library.extend([7, 0, 1, 2, 5, 0, 0, 0]);
        put(&mut library, &[5, *key]);
        put_text(&mut library, name, true, false);
        library.extend([0; 16]);
        let [r, g, b] = *colour;
        let mut values = Vec::new();
        for c in [[0.1, 0.1, 0.1], [r, g, b], [1.0; 3], [0.2; 3], [0.0; 3]] {
            values.extend(c);
            values.push(1.0);
        }
        values.extend([0.8, *transparency, 0.0, 0.0]);
        library.extend(values.iter().flat_map(|v: &f32| v.to_le_bytes()));
        // What the reader leaves: textures and blocks of the view.
        library.extend([0; 40]);
        library.push(0xED);
    }
    let mut packed = Vec::new();
    for block in library.chunks(0x1_0000) {
        let zlib = miniz_oxide::deflate::compress_to_vec_zlib(block, 6);
        put(&mut packed, &[size(block.len()), size(zlib.len())]);
        packed.extend(zlib);
    }
    put(&mut packed, &[0, 0]);
    packed.extend([0xED; 4]);
    w.stream("Display/Styles/Library0", &packed);
    let mut defaults = Vec::new();
    put(&mut defaults, &[1, model, construction]);
    w.stream("Display/Styles/DefaultStyles", &defaults);
}

/// Adds a component's material to a document.
pub fn material(w: &mut Writer, name: &str) {
    let mut set = vec![0xFE, 0xFF, 0, 0, 0, 0, 0, 0];
    set.extend([0; 16]);
    put(&mut set, &[1]);
    set.extend(guid_bytes("cc024fca-6eb5-11ce-8aa2-08003601e988").expect("a format id"));
    put(&mut set, &[48]);
    // The section: its size, one property, its number and place.
    let mut value = Vec::new();
    put(&mut value, &[31]);
    put_text(&mut value, name, true, true);
    put(&mut set, &[size(16 + value.len()), 1, 3, 16]);
    set.extend(value);
    w.stream("\u{5}Material", &set);
}

/// An occurrence of a linked file in a test assembly.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    /// The file: its place among the assembly's files.
    pub file: usize,
    pub name: Option<&'a str>,
    /// The placement (metres), rows of `[m0, m1, m2, t]`.
    pub rows: [[f64; 4]; 3],
    pub hidden: bool,
    pub suppressed: bool,
    /// The box of the file's bodies (metres).
    pub bounds: [f64; 6],
}

/// The folder the test assemblies say they were saved in.
pub const SAVED_IN: &str = "Q:\\Old\\Rig";

/// The numbers the test assemblies give their objects.
const COLLECTION: u32 = 1;
const RELATIONSHIPS: u32 = 2;
const FIRST_SITE: u32 = 100;
const FIRST_REFERENCE: u32 = 500;

/// The ones that close the placements of a test assembly, in turn: exact,
/// and rounded as the reported assembly has them (0.9999999999999997,
/// 1.0000000000000002).
pub const ONES: [f64; 3] = [1.0, 1.0 - 1.5 * f64::EPSILON, 1.0 + f64::EPSILON];

/// A test assembly of `files` (paths from its folder, with `\`), its
/// occurrences, and how many relationships it says it has. With
/// `takes_part` it keeps the list that leaves the suppressed ones out.
pub fn assembly(
    files: &[&str],
    placed: &[Placed<'_>],
    relationships: u32,
    takes_part: bool,
) -> Writer {
    let mut w = tested(Kind::Assembly);
    let number = |first: u32, i: usize| first + size(i);
    // The objects: class (its place in the type table), number, bytes
    // after the frame.
    let mut objects: Vec<(u16, u32, Vec<u8>)> = Vec::new();
    let mut list = vec![0; 7];
    list.push(3);
    put(&mut list, &[size(placed.len())]);
    let mut bits = vec![0u8; placed.len().div_ceil(8)];
    let mut entries = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        put(&mut entries, &[number(FIRST_REFERENCE, i)]);
        match p.name {
            None => bits[i / 8] |= 1 << (i % 8),
            Some(name) => {
                entries.push(u8::try_from(4 * (name.len() + 1)).expect("a short name"));
                entries.extend(name.as_bytes());
                entries.push(0);
            }
        }
    }
    list.extend(bits);
    list.extend(entries);
    objects.push((0, COLLECTION, list));
    let mut relations = vec![0; 8];
    put(&mut relations, &[relationships]);
    objects.push((1, RELATIONSHIPS, relations));
    for (i, path) in files.iter().enumerate() {
        objects.push((2, number(FIRST_SITE, i), vec![0; 12]));
        w.stream(
            &format!("JSite{}/\u{1}Ole", number(FIRST_SITE, i)),
            &link(path),
        );
    }
    for (i, p) in placed.iter().enumerate() {
        // From the object's start: its frame of eight bytes, the box at 46,
        // the site at 113, the rotation at 125, the translation at 197, a
        // one at 221.
        let mut b = vec![0u8; 229 - 8];
        let mut at = |offset: usize, bytes: &[u8]| {
            b[offset - 8..offset - 8 + bytes.len()].copy_from_slice(bytes);
        };
        at(16, &1u32.to_le_bytes());
        for (k, v) in p.bounds.iter().enumerate() {
            at(46 + 8 * k, &v.to_le_bytes());
        }
        at(113, &number(FIRST_SITE, p.file).to_le_bytes());
        for (row, values) in p.rows.iter().enumerate() {
            for (column, v) in values[..3].iter().enumerate() {
                at(125 + 8 * (3 * column + row), &v.to_le_bytes());
            }
            at(197 + 8 * row, &values[3].to_le_bytes());
        }
        at(221, &ONES[i % ONES.len()].to_le_bytes());
        objects.push((3, number(FIRST_REFERENCE, i), b));
    }
    store(
        &mut w,
        &[
            "References Collection Object",
            "Constraints Collection Object",
            "CLSID_JSite",
            "CLSID_JAsmReference",
        ],
        &objects,
    );
    // The display list: a root node of one property, then the references.
    let mut shown = Vec::new();
    put(&mut shown, &[2, 0x9000_0000, 0, 0, 1, 0x24, 4, 0]);
    put(&mut shown, &[size(placed.len())]);
    let is_assembly = |p: &Placed<'_>| files[p.file].to_ascii_lowercase().ends_with(".asm");
    for (i, p) in placed.iter().enumerate() {
        let hidden = if p.hidden { 2 } else { 0 };
        let number = number(FIRST_REFERENCE, i);
        if is_assembly(p) {
            // A node without properties, with one member of the other
            // assembly's own, hidden in it.
            put(&mut shown, &[0x8000_0000 | hidden, 0, number, 0, 1]);
            put(&mut shown, &[0x4000_0002, 0, 501]);
        } else {
            put(
                &mut shown,
                &[0x4000_0000 | hidden, 0x1_0000, number, 2, 1, 0, 2, 0],
            );
        }
    }
    w.stream("IOT/Default", &shown);
    if takes_part {
        let active: Vec<usize> = (0..placed.len())
            .filter(|&i| !placed[i].suppressed)
            .collect();
        let mut part = Vec::new();
        put(&mut part, &[0, 0, 0, 0, size(active.len())]);
        for i in active {
            let number = number(FIRST_REFERENCE, i);
            if is_assembly(&placed[i]) {
                // A node, with one member of the other assembly's own.
                put(&mut part, &[0x8000_0000, 0, number, 1]);
                put(&mut part, &[0x4000_0001, 0, 501]);
            } else {
                put(&mut part, &[0x4000_0001, 0x40_0000, number, 0x8000_0027, 0]);
            }
        }
        w.stream("Preview/Structure/IOT", &part);
    }
    w
}

/// Adds the object store of `objects` to a document: their classes are
/// their places in `classes`.
fn store(w: &mut Writer, classes: &[&str], objects: &[(u16, u32, Vec<u8>)]) {
    let short = |n: usize| u16::try_from(n).expect("a small store").to_le_bytes();
    let section = |out: &mut Vec<u8>, records: usize| {
        out.extend(b"ePyT");
        out.extend([0; 6]);
        out.extend(short(records));
        out.extend([0; 2]);
        out.extend(short(records));
        out.extend([0; 4]);
    };
    let mut types = Vec::new();
    section(&mut types, classes.len());
    for (i, class) in classes.iter().enumerate() {
        types.extend([0; 16]);
        put(&mut types, &[size(i)]);
        types.extend([1, 0, 0xFF, 0xFF, 0, 0, 0, 0]);
        types.extend(short(class.len() + 1));
        types.extend(class.as_bytes());
        types.push(0);
        types.extend([0; 2]);
    }
    section(&mut types, 0);
    w.stream("PSMtypetable", &types);

    let mut table = b"clst".to_vec();
    put(&mut table, &[1, 16]);
    let mut name = Vec::new();
    put_text(&mut name, "PSMcluster0", false, true);
    put(&mut table, &[size(name.len())]);
    table.extend([1, 0, 0]);
    put(&mut table, &[1, 0]);
    table.extend(name);
    w.stream("PSMclustertable", &table);

    let mut cluster = Vec::new();
    put(&mut cluster, &[0x6C90_F544, size(objects.len())]);
    let mut map = b"sseg".to_vec();
    map.extend(short(objects.len()));
    // One number free: the reader passes the list of them over.
    map.extend([0, 0, 0, 0, 1, 0, 9, 0]);
    for (form, number, bytes) in objects {
        map.extend(short(16));
        put(&mut map, &[size(cluster.len()), *number]);
        map.extend((form << 6).to_le_bytes());
        map.extend([0; 6]);
        cluster.extend([0x51, 0x51]);
        cluster.extend(form.to_le_bytes());
        put(&mut cluster, &[*number]);
        cluster.extend(bytes);
    }
    w.stream("PSMcluster0", &cluster);
    w.stream("PSMspacemap/0x00000000", &map);
}

/// A site's link to `path`, from the assembly's folder.
fn link(path: &str) -> Vec<u8> {
    let moniker = |up: u16, path: &str| {
        let mut b = guid_bytes("00000303-0000-0000-c000-000000000046")
            .expect("a class id")
            .to_vec();
        b.extend(up.to_le_bytes());
        // The short form, then the path itself.
        let short = "SHORT~1.PAR";
        put(&mut b, &[size(short.len() + 1)]);
        b.extend(short.as_bytes());
        b.extend([0, 0xFF, 0xFF, 0xAD, 0xDE]);
        b.extend([0; 20]);
        let mut units = Vec::new();
        put_text(&mut units, path, false, false);
        put(&mut b, &[size(units.len() + 6), size(units.len())]);
        b.extend([3, 0]);
        b.extend(units);
        b
    };
    let mut b = vec![0; 12];
    b.extend(moniker(0, &format!("{SAVED_IN}\\{path}")));
    put(&mut b, &[1]);
    b.extend(moniker(1, &format!("\\{path}")));
    b
}
