// SPDX-License-Identifier: MIT
//! The table controls and entries (the specification's 20.4.53 to
//! 20.4.67) from the records of DXF's `TABLES` section: block records
//! (with their blocks' own data and entities), layers, text styles, line
//! types, named UCSs, applications and dimension styles, each as
//! [`crate::to_dxf`]'s `tables` reads it; views and viewports in
//! [`super::views`].

use std::collections::HashSet;
use std::f64::consts::FRAC_PI_4;

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::{cmc, color_of, lineweight_index, object_common, tv, xdata};
use super::{Cx, Doc, Gs, Rec, TABLES};

/// Writes the controls and the entries.
pub(super) fn write(cx: &mut Cx, doc: &Doc) {
    let objects = nameable(cx, doc);
    for (t, (name, control_code, entry_code)) in TABLES.iter().enumerate() {
        let control = cx.controls.get(name).copied().unwrap_or(0);
        let entries: Vec<&Rec> = doc
            .table(name)
            .map_or(Vec::new(), |t| t.entries.iter().collect());
        let mut handles: Vec<(u64, String)> = Vec::new();
        for (k, e) in entries.iter().enumerate() {
            let h = cx.handle_of(e, (0, t, k));
            handles.push((h, e.g().text(2).trim().to_ascii_uppercase()));
        }
        // The control: its entries, the spaces' block records and the
        // line types by block and by layer after them (in that order: a
        // strict reader finds both names wrong otherwise), uncounted.
        let last: &[&str] = match *name {
            "BLOCK_RECORD" => &["*MODEL_SPACE", "*PAPER_SPACE"],
            "LTYPE" => &["BYBLOCK", "BYLAYER"],
            _ => &[],
        };
        let mut w = ObjectWriter::new(cx.v, *control_code, control, false);
        // Its reactors and extension dictionary as the head names them
        // (mitcad#5323).
        let head = doc.table(name).map_or_else(Rec::default, |t| Rec {
            reactors: t.reactors.clone(),
            xdic: t.xdic,
            ..Rec::default()
        });
        object_common(&mut w, &head, 0);
        let mut counted: Vec<u64> = Vec::new();
        let written: Vec<(u64, String)> = handles
            .iter()
            .filter(|_| writes(name))
            .cloned()
            .chain(
                cx.made_linetypes
                    .iter()
                    .filter(|_| *name == "LTYPE")
                    .map(|(n, h)| (*h, n.to_ascii_uppercase())),
            )
            .chain(
                cx.made_appids
                    .iter()
                    .filter(|_| *name == "APPID")
                    .map(|(n, h)| (*h, n.to_ascii_uppercase())),
            )
            .collect();
        for (h, n) in &written {
            if !last.contains(&n.as_str()) {
                counted.push(*h);
            }
        }
        if *name == "LTYPE" {
            cx.linetype_order = counted.clone();
        }
        w.data.bl(counted.len() as i32);
        if *name == "DIMSTYLE" {
            // R2000 on: the count of further handles (none).
            w.data.rc(0);
        }
        for h in &counted {
            w.h(2, *h);
        }
        for n in last {
            if let Some((h, _)) = written.iter().find(|(_, x)| x == n) {
                w.h(3, *h);
            }
        }
        cx.put(w);
        for (k, e) in entries.iter().enumerate() {
            let h = handles[k].0;
            if !writes(name) {
                cx.leave(
                    name,
                    "the viewport entity headers' table has no DXF records",
                );
                continue;
            }
            entry(cx, doc, &objects, (*name, *entry_code), e, h, control);
        }
    }
    for (name, h) in cx.made_linetypes.clone() {
        let rec = Rec {
            kind: "LTYPE".to_string(),
            body: vec![(2, name.clone()), (70, "0".to_string())],
            ..Rec::default()
        };
        let control = cx.controls.get("LTYPE").copied().unwrap_or(0);
        entry(cx, doc, &objects, ("LTYPE", 0x39), &rec, h, control);
    }
    for (name, h) in cx.made_appids.clone() {
        let rec = Rec {
            kind: "APPID".to_string(),
            body: vec![(2, name.clone()), (70, "0".to_string())],
            ..Rec::default()
        };
        let control = cx.controls.get("APPID").copied().unwrap_or(0);
        entry(cx, doc, &objects, ("APPID", 0x43), &rec, h, control);
    }
}

/// The objects a view or viewport may name (its background, visual style,
/// sun, live section): not one kept as stored of another version, which
/// the file has as a proxy at most. One left out for another reason is
/// known after the objects are written ([`super::belongings`]).
fn nameable(cx: &Cx, doc: &Doc) -> HashSet<u64> {
    doc.objects
        .iter()
        .filter(|o| o.stored.is_none() || cx.kept_version == cx.v)
        .map(|o| o.handle)
        .collect()
}

/// Whether a table's entry is written: every one (views and viewports
/// too, mitcad#4877) but the viewport entity headers', which DXF has no
/// records of.
fn writes(table: &str) -> bool {
    table != "VP_ENT_HDR"
}

/// An entry's name and flags (16 dependent on an external reference, 64
/// referenced).
pub(super) fn head(w: &mut ObjectWriter, name: &str, flags: i64) {
    tv(w, name);
    w.data.bit(flags & 64 != 0);
    if w.v < Version::R2007 {
        w.data.bs(0);
    }
    w.data.bit(flags & 16 != 0);
}

/// Writes an entry of the table at `at` of [`TABLES`] again from the groups
/// `rec` ([`super::belongings`]: those of its drawing without what the file
/// does not have, mitcad#6535, mitcad#6548).
pub(super) fn again(cx: &mut Cx, doc: &Doc, at: usize, rec: &Rec, handle: u64) {
    let (name, _, code) = TABLES[at];
    let control = cx.controls.get(name).copied().unwrap_or(0);
    let objects = if matches!(name, "VIEW" | "VPORT") {
        nameable(cx, doc)
    } else {
        HashSet::new()
    };
    entry(cx, doc, &objects, (name, code), rec, handle, control);
}

/// Writes a table's entry (`table`: its table and object type).
fn entry(
    cx: &mut Cx,
    doc: &Doc,
    objects: &HashSet<u64>,
    (table, code): (&str, u16),
    rec: &Rec,
    handle: u64,
    control: u64,
) {
    let v = cx.v;
    let mut w = ObjectWriter::new(v, code, handle, false);
    object_common(&mut w, rec, control);
    xdata(&mut w, rec, cx);
    let all = rec.g();
    let name = all.text(2);
    match table {
        "BLOCK_RECORD" => block_record(cx, doc, &mut w, rec, &name),
        "LAYER" => {
            let g = all.sub("AcDbLayerTableRecord");
            let g = if g.0.is_empty() { all } else { g };
            let flags = g.id(70, 0);
            head(&mut w, &name, flags);
            let (index, rgb) = color_of(g, 62, 7);
            let mut f: i16 = 0;
            if flags & 1 != 0 {
                f |= 1;
            }
            if index < 0 {
                // Off: the 2 bit, as drawings have it, and the color
                // negated.
                f |= 2;
            }
            if flags & 2 != 0 {
                f |= 4;
            }
            if flags & 4 != 0 {
                f |= 8;
            }
            if g.id(290, 1) != 0 {
                f |= 16;
            }
            f |= i16::from(lineweight_index(g.id(370, -3))) << 5;
            w.data.bs(f);
            cmc(&mut w, index, rgb);
            w.h(5, 0);
            w.h(5, g.h(390));
            if v >= Version::R2007 {
                w.h(5, g.h(347));
            }
            let lt = match cx.name("LTYPE", g.s(6).unwrap_or("Continuous")) {
                0 => cx.name("LTYPE", "Continuous"),
                h => h,
            };
            w.h(5, lt);
        }
        "STYLE" => {
            let g = all.sub("AcDbTextStyleTableRecord");
            let g = if g.0.is_empty() { all } else { g };
            let flags = g.id(70, 0);
            head(&mut w, &name, flags);
            w.data.bit(flags & 1 != 0).bit(flags & 4 != 0);
            w.data.bd(g.fd(40, 0.0)).bd(g.fd(41, 1.0)).bd(g.deg(50));
            w.data.rc(g.id(71, 0) as u8).bd(g.fd(42, 2.5));
            tv(&mut w, &g.text(3));
            tv(&mut w, &g.text(4));
            w.h(5, 0);
        }
        "LTYPE" => linetype(&mut w, all, &name),
        "UCS" => {
            let g = all.sub("AcDbUCSTableRecord");
            let g = if g.0.is_empty() { all } else { g };
            head(&mut w, &name, g.id(70, 0));
            w.data
                .bd3(g.p3(10))
                .bd3(g.p3_or(11, [1.0, 0.0, 0.0]))
                .bd3(g.p3_or(12, [0.0, 1.0, 0.0]));
            w.data.bd(g.fd(146, 0.0)).bs(g.id(79, 0) as i16).bs(0);
            w.h(5, 0);
            w.h(5, g.h(346));
        }
        "APPID" => {
            head(&mut w, &name, all.id(70, 0));
            w.data.rc(0);
            w.h(5, 0);
        }
        "DIMSTYLE" => dimstyle(cx, &mut w, all, &name),
        "VPORT" => super::views::vport(&mut w, all, &name, objects),
        "VIEW" => super::views::view(&mut w, all, &name, objects),
        _ => return,
    }
    cx.put(w);
}

fn block_record(cx: &mut Cx, doc: &Doc, w: &mut ObjectWriter, rec: &Rec, name: &str) {
    let v = cx.v;
    let g = rec.g().sub("AcDbBlockTableRecord");
    let g = if g.0.is_empty() { rec.g() } else { g };
    let handle = w.handle;
    let block = cx
        .block_of
        .get(&handle)
        .and_then(|k| doc.blocks.get(*k).map(|b| (*k, b)));
    let (flags, base, path, description) = match block {
        Some((_, b)) => {
            let bg = b.begin.g();
            let bb = bg.sub("AcDbBlockBegin");
            let bb = if bb.0.is_empty() { bg } else { bb };
            (bb.id(70, 0), bb.p3(10), bb.text(1), bb.text(4))
        }
        None => (0, [0.0; 3], String::new(), String::new()),
    };
    let owned = cx.owned.get(&handle).cloned().unwrap_or_default();
    head(w, name, flags & 16);
    let xref = flags & 4 != 0;
    let overlaid = flags & 8 != 0;
    w.data
        .bit(flags & 1 != 0)
        .bit(flags & 2 != 0)
        .bit(xref)
        .bit(overlaid);
    w.data.bit(false);
    if v >= Version::R2004 {
        w.data.bl(owned.len() as i32);
    }
    w.data.bd3(base);
    tv(w, &path);
    // No references listed; the description; no preview.
    w.data.rc(0);
    tv(w, &description);
    w.data.bl(0);
    if v >= Version::R2007 {
        w.data
            .bs(g.id(70, 0) as i16)
            .bit(g.id(280, 1) != 0)
            .rc(g.id(281, 0) as u8);
    }
    let (begin, end) = match block {
        Some((k, b)) => (
            cx.handle_of(&b.begin, (3, k, 0)),
            cx.handle_of(&b.end, (3, k, 1)),
        ),
        None => (0, 0),
    };
    w.h(5, 0);
    w.h(3, begin);
    if v >= Version::R2004 {
        // Owned: hard owner references.
        for h in &owned {
            w.h(3, *h);
        }
    } else if !xref && !overlaid {
        w.h(4, owned.first().copied().unwrap_or(0));
        w.h(4, owned.last().copied().unwrap_or(0));
    }
    w.h(3, end);
    w.h(5, g.h(340));
}

fn linetype(w: &mut ObjectWriter, all: Gs, name: &str) {
    let v = w.v;
    let g = all.sub("AcDbLinetypeTableRecord");
    let g = if g.0.is_empty() { all } else { g };
    head(w, name, g.id(70, 0));
    tv(w, &g.text(3));
    // The dashes: each starts at its 49.
    #[derive(Default)]
    struct Dash {
        length: f64,
        flags: i16,
        shape: i16,
        file: u64,
        scale: f64,
        rotation: f64,
        offset: [f64; 2],
        text: String,
    }
    let mut dashes: Vec<Dash> = Vec::new();
    for (code, value) in g.0 {
        let x = || value.trim().parse::<f64>().unwrap_or(0.0);
        if *code == 49 {
            dashes.push(Dash {
                length: x(),
                scale: 1.0,
                ..Dash::default()
            });
            continue;
        }
        let Some(d) = dashes.last_mut() else {
            continue;
        };
        match code {
            74 => d.flags = x() as i16,
            75 => d.shape = x() as i16,
            340 => d.file = super::hex_handle(value),
            46 => d.scale = x(),
            50 => d.rotation = x().to_radians(),
            44 => d.offset[0] = x(),
            45 => d.offset[1] = x(),
            9 => d.text = value.clone(),
            _ => {}
        }
    }
    dashes.truncate(255);
    // The texts' area: each text at its offset, ended by a zero.
    let wide = v >= Version::R2007;
    let mut area: Vec<u8> = Vec::new();
    for d in &mut dashes {
        if d.flags & 2 == 0 {
            continue;
        }
        let at = area.len();
        let bytes: Vec<u8> = if wide {
            d.text
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .chain([0, 0])
                .collect()
        } else {
            super::common::cp1252(&d.text)
                .into_iter()
                .chain([0])
                .collect()
        };
        let size = if wide { 512 } else { 256 };
        if at + bytes.len() <= size {
            d.shape = at as i16;
            area.extend(bytes);
        } else {
            d.shape = 0;
        }
    }
    let total = g
        .f(40)
        .unwrap_or_else(|| dashes.iter().map(|d| d.length.abs()).sum());
    w.data
        .bd(total)
        .rc(g.id(72, 65) as u8)
        .rc(dashes.len() as u8);
    for d in &dashes {
        w.data
            .bd(d.length)
            .bs(d.shape)
            .rd(d.offset[0])
            .rd(d.offset[1])
            .bd(d.scale)
            .bd(d.rotation)
            .bs(d.flags);
    }
    let texts = dashes.iter().any(|d| d.flags & 2 != 0);
    if !wide || texts {
        area.resize(if wide { 512 } else { 256 }, 0);
        w.data.bytes(&area);
    }
    w.h(5, 0);
    for d in &dashes {
        w.h(5, d.file);
    }
}

/// A dimension style's variables in the order the file stores them for
/// its version (as the reader reads them), each from its DXF group or its
/// default (a metric drawing's).
fn dimstyle(cx: &mut Cx, w: &mut ObjectWriter, all: Gs, name: &str) {
    use Version::*;
    let v = w.v;
    let g = all.sub("AcDbDimStyleTableRecord");
    let g = if g.0.is_empty() { all } else { g };
    head(w, name, g.id(70, 0));
    #[derive(Clone, Copy)]
    enum F {
        B(i32),
        Bs(i32),
        Bd(i32),
        T(i32),
        C(i32),
    }
    use F::*;
    const R2000_A: &[F] = &[
        T(3),
        T(4),
        Bd(40),
        Bd(41),
        Bd(42),
        Bd(43),
        Bd(44),
        Bd(45),
        Bd(46),
        Bd(47),
        Bd(48),
    ];
    const R2007_A: &[F] = &[Bd(49), Bd(50), Bs(69), C(70)];
    const R2000_B: &[F] = &[
        B(71),
        B(72),
        B(73),
        B(74),
        B(75),
        B(76),
        Bs(77),
        Bs(78),
        Bs(79),
    ];
    const R2007_B: &[F] = &[Bs(90)];
    const R2000_C: &[F] = &[
        Bd(140),
        Bd(141),
        Bd(142),
        Bd(143),
        Bd(144),
        Bd(145),
        Bd(146),
        Bd(147),
        Bd(148),
        B(170),
        Bs(171),
        B(172),
        B(173),
        B(174),
        B(175),
        C(176),
        C(177),
        C(178),
        Bs(179),
        Bs(271),
        Bs(272),
        Bs(273),
        Bs(274),
        Bs(275),
        Bs(276),
        Bs(277),
        Bs(278),
        Bs(279),
        Bs(280),
        B(281),
        B(282),
        Bs(283),
        Bs(284),
        Bs(285),
        Bs(286),
        B(288),
        Bs(289),
    ];
    const R2007_C: &[F] = &[B(290)];
    // DIMTXTDIRECTION, then the sub-unit factors and suffixes.
    const R2010_C: &[F] = &[B(295), Bd(-1), T(0), Bd(-1), T(0)];
    const R2000_D: &[F] = &[Bs(371), Bs(372)];
    let mut parts: Vec<&[F]> = vec![R2000_A];
    if v >= R2007 {
        parts.push(R2007_A);
    }
    parts.push(R2000_B);
    if v >= R2007 {
        parts.push(R2007_B);
    }
    parts.push(R2000_C);
    if v >= R2007 {
        parts.push(R2007_C);
    }
    if v >= R2010 {
        parts.push(R2010_C);
    }
    parts.push(R2000_D);
    for part in parts {
        for f in part {
            match *f {
                B(c) => {
                    w.data.bit(g.id(c, default_int(c)) != 0);
                }
                Bs(c) => {
                    w.data.bs(g.id(c, default_int(c)) as i16);
                }
                Bd(c) => {
                    let x = match c {
                        -1 => 100.0,
                        50 => g.f(50).map_or(FRAC_PI_4, f64::to_radians),
                        _ => g.fd(c, default_real(c)),
                    };
                    w.data.bd(x);
                }
                T(c) => {
                    let s = if c == 0 { String::new() } else { g.text(c) };
                    tv(w, &s);
                }
                C(c) => {
                    let (index, rgb) = color_of(g, c, 0);
                    cmc(w, index, rgb);
                }
            }
        }
    }
    // The entry's last bit (its flags' first bit), which a strict reader reads
    // before the handles: without it the style is read improperly.
    w.data.bit(g.id(70, 0) & 1 != 0);
    w.h(5, 0);
    let codes: &[i32] = if v >= R2007 {
        &[340, 341, 342, 343, 344, 345, 346, 347]
    } else {
        &[340, 341, 342, 343, 344]
    };
    for &code in codes {
        let h = match g.h(code) {
            0 if code == 340 => cx.name("STYLE", "Standard"),
            h => h,
        };
        w.h(5, h);
    }
}

/// The defaults of a dimension style's whole-number variables.
fn default_int(code: i32) -> i64 {
    match code {
        77 => 1,
        78 | 284 => 8,
        171 | 274 => 3,
        172 => 1,
        271 | 272 | 273 | 277 => 2,
        278 => 46,
        289 => 3,
        371 | 372 => -2,
        _ => 0,
    }
}

/// The defaults of a dimension style's real variables (ISO values).
fn default_real(code: i32) -> f64 {
    match code {
        40 | 144 | 146 | 49 => 1.0,
        41 | 140 | 141 => 2.5,
        42 | 147 => 0.625,
        43 => 3.75,
        44 => 1.25,
        143 => 25.4,
        _ => 0.0,
    }
}
