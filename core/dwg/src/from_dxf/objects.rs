// SPDX-License-Identifier: MIT
//! The objects of DXF's `OBJECTS` section, each in the layout
//! [`crate::to_dxf`]'s `objects` reads: dictionaries (with a default
//! too), placeholders, dictionary variables, layouts with their plot
//! settings, groups, multiline styles, image definitions, scales and
//! extended records; table styles ([`super::table`]), fields and the
//! field list from R2004 ([`super::field`]); from R2007 on multileader
//! styles and a multileader's context data ([`super::mleader`]); image
//! definition reactors and the annotative context data of other kinds
//! ([`super::context`]); a block's draw order, the raster variables and
//! named page setups (mitcad#6406); an object kept as stored written back as it was,
//! from R2007 or R2010 into R2013 as a proxy ([`super::proxy`]). The other
//! objects without a layout here are left out, and so are the kinds the
//! version has no place for or whose layout in it is not checked
//! ([`super::refused`]).

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::{cmc, color_of, cp1252, object_common, tv, xdata};
use super::{Cx, Gs, Rec, hex_handle, unhex};

/// Writes an object.
pub(super) fn write(cx: &mut Cx, rec: &Rec) {
    let handle = match rec.handle {
        0 => cx.handle(),
        h => h,
    };
    if let Some(stored) = &rec.stored {
        // The viewport entity headers' control, as groups made before
        // mitcad#6406 keep it: the tables' writer has made the file's.
        if stored.type_code == crate::objects::VP_ENT_HDR_CONTROL {
            return;
        }
        cx.stored(rec, handle);
        return;
    }
    let kind = rec.kind.as_str();
    if super::mleader::needs_r2007(kind) && !super::mleader::written_in(cx.v) {
        cx.leave(kind, super::mleader::BEFORE_R2007);
        return;
    }
    if super::table::needs_r2004(kind) && !super::table::written_in(cx.v) {
        cx.leave(kind, super::table::BEFORE_R2004);
        return;
    }
    if super::refused(kind, cx.v) && !cx.refused_too {
        cx.leave(kind, super::REFUSED);
        return;
    }
    let known = matches!(
        kind,
        "DICTIONARY"
            | "ACDBDICTIONARYWDFLT"
            | "ACDBPLACEHOLDER"
            | "DICTIONARYVAR"
            | "LAYOUT"
            | "GROUP"
            | "MLINESTYLE"
            | "IMAGEDEF"
            | "SCALE"
            | "XRECORD"
            | "SPATIAL_FILTER"
            | "TABLESTYLE"
            | "FIELD"
            | "FIELDLIST"
            | "MLEADERSTYLE"
            | "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS"
            | "IMAGEDEF_REACTOR"
            | "SORTENTSTABLE"
            | "RASTERVARIABLES"
            | "PLOTSETTINGS"
    );
    let known = known || super::context::writes(kind);
    let Some(code) = cx.type_code(kind).filter(|_| known) else {
        let why = match kind {
            "ACAD_PROXY_OBJECT" => "a proxy object without its stored bytes",
            _ => "the writer has no layout for it",
        };
        cx.leave(kind, why);
        return;
    };
    if matches!(kind, "FIELD" | "FIELDLIST") && !super::field::in_version(cx) {
        cx.leave(kind, "R2000 drawings have no fields");
        return;
    }
    let mut w = ObjectWriter::new(cx.v, code, handle, false);
    object_common(&mut w, rec, rec.owner);
    xdata(&mut w, rec, cx);
    let all = rec.g();
    match kind {
        "DICTIONARY" | "ACDBDICTIONARYWDFLT" => dictionary(&mut w, all, kind != "DICTIONARY"),
        "ACDBPLACEHOLDER" => {}
        "DICTIONARYVAR" => {
            let g = sub(all, "DictionaryVariables");
            w.data.rc(g.id(280, 0) as u8);
            tv(&mut w, &g.text(1));
        }
        "LAYOUT" => layout(cx, &mut w, all),
        "GROUP" => {
            let g = sub(all, "AcDbGroup");
            tv(&mut w, &g.text(300));
            let members: Vec<u64> = g.all(340).into_iter().map(hex_handle).collect();
            w.data
                .bs(g.id(70, 0) as i16)
                .bs(g.id(71, 1) as i16)
                .bl(members.len() as i32);
            for h in members {
                w.h(5, h);
            }
        }
        "MLINESTYLE" => mline_style(cx, &mut w, sub(all, "AcDbMlineStyle")),
        "IMAGEDEF" => {
            let g = sub(all, "AcDbRasterImageDef");
            w.data
                .bl(g.id(90, 0) as i32)
                .rd(g.fd(10, 0.0))
                .rd(g.fd(20, 0.0));
            tv(&mut w, &g.text(1));
            w.data
                .bit(g.id(280, 1) != 0)
                .rc(g.id(281, 0) as u8)
                .rd(g.fd(11, 1.0))
                .rd(g.fd(21, 1.0));
        }
        "SCALE" => {
            let g = sub(all, "AcDbScale");
            let paper = g.fd(140, 1.0);
            let drawing = g.fd(141, 1.0);
            if !(paper > 0.0 && drawing > 0.0) {
                cx.leave("SCALE", "a scale of no size");
                return;
            }
            w.data.bs(g.id(70, 0) as i16);
            tv(&mut w, &g.text(300));
            w.data.bd(paper).bd(drawing).bit(g.id(290, 0) != 0);
        }
        "SPATIAL_FILTER" => {
            if !spatial_filter(&mut w, all.after("AcDbSpatialFilter")) {
                cx.leave("SPATIAL_FILTER", "a clip boundary without its points");
                return;
            }
        }
        "XRECORD" => {
            let g = sub(all, "AcDbXrecord");
            let (cloning, groups) = match g.0.first() {
                Some((280, value)) => (value.trim().parse::<i16>().unwrap_or(1), &g.0[1..]),
                _ => (1, g.0),
            };
            match xrecord_block(groups, cx.v >= Version::R2007) {
                Ok(block) => {
                    w.data.bl(block.len() as i32).bytes(&block);
                    w.data.bs(cloning);
                }
                Err(code) => {
                    let why = format!("an extended record's group code {code}");
                    cx.leave("XRECORD", &why);
                    return;
                }
            }
        }
        "TABLESTYLE" => super::table::style(cx, &mut w, all),
        "FIELD" => {
            if let Err(why) = super::field::field(&mut w, all) {
                cx.leave(kind, &why);
                return;
            }
        }
        "FIELDLIST" => super::field::list(&mut w, all),
        "MLEADERSTYLE" => super::mleader::style(cx, &mut w, all),
        "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => super::mleader::context_data(cx, &mut w, all),
        // mitcad#4877.
        "IMAGEDEF_REACTOR" => {
            let g = sub(all, "AcDbRasterImageDefReactor");
            w.data.bl(g.id(90, 2) as i32);
        }
        // mitcad#6406.
        "SORTENTSTABLE" => {
            if let Err(why) = sort_table(cx, &mut w, all) {
                cx.leave(kind, why);
                return;
            }
        }
        "RASTERVARIABLES" => {
            let g = sub(all, "AcDbRasterVariables");
            w.data
                .bl(g.id(90, 0) as i32)
                .bs(g.id(70, 1) as i16)
                .bs(g.id(71, 1) as i16)
                .bs(g.id(72, 0) as i16);
        }
        "PLOTSETTINGS" => page_setup(cx, &mut w, sub(all, "AcDbPlotSettings")),
        k if super::context::writes(k) => {
            if let Err(why) = super::context::write(cx, &mut w, rec) {
                cx.leave(kind, &why);
                return;
            }
        }
        _ => return,
    }
    cx.put(w);
}

/// A spatial filter's data (mitcad#5215) from its DXF groups after its
/// `AcDbSpatialFilter` marker, in the layout [`crate::to_dxf`] reads:
/// false when its boundary has fewer than two points.
fn spatial_filter(w: &mut ObjectWriter, g: Gs) -> bool {
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut x: Option<f64> = None;
    let mut extrusion = [0.0, 0.0, 1.0];
    let mut origin = [0.0; 3];
    let (mut display, mut front_flag, mut back_flag) = (1i16, 0i16, 0i16);
    let (mut front, mut back) = (0.0, 0.0);
    let mut matrices: Vec<f64> = Vec::new();
    // Where the groups are: before the back plane's flag a 40 is the front
    // plane's distance, after it the matrices'.
    let mut after_back = false;
    let real = |v: &str| v.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let int = |v: &str| v.trim().parse::<i16>().unwrap_or(0);
    for (code, value) in g.0 {
        match code {
            10 => x = real(value),
            20 => {
                if let (Some(px), Some(py)) = (x.take(), real(value)) {
                    points.push([px, py]);
                }
            }
            210 => extrusion[0] = real(value).unwrap_or(0.0),
            220 => extrusion[1] = real(value).unwrap_or(0.0),
            230 => extrusion[2] = real(value).unwrap_or(1.0),
            11 => origin[0] = real(value).unwrap_or(0.0),
            21 => origin[1] = real(value).unwrap_or(0.0),
            31 => origin[2] = real(value).unwrap_or(0.0),
            71 => display = int(value),
            72 => front_flag = int(value),
            73 => {
                back_flag = int(value);
                after_back = true;
            }
            40 if !after_back => front = real(value).unwrap_or(0.0),
            40 => matrices.push(real(value).unwrap_or(0.0)),
            41 => back = real(value).unwrap_or(0.0),
            _ => {}
        }
    }
    if points.len() < 2 {
        return false;
    }
    // The identity where the file gives fewer.
    let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    while matrices.len() < 24 {
        let at = matrices.len() % 12;
        matrices.push(identity[at]);
    }
    w.data.bs(points.len() as i16);
    for p in &points {
        w.data.rd(p[0]).rd(p[1]);
    }
    w.data
        .bd(extrusion[0])
        .bd(extrusion[1])
        .bd(extrusion[2])
        .bd(origin[0])
        .bd(origin[1])
        .bd(origin[2])
        .bs(display)
        .bs(i16::from(front_flag != 0));
    if front_flag != 0 {
        w.data.bd(front);
    }
    w.data.bs(i16::from(back_flag != 0));
    if back_flag != 0 {
        w.data.bd(back);
    }
    for m in matrices.iter().take(24) {
        w.data.bd(*m);
    }
    true
}

/// A subclass's groups, or all when the record has no such marker.
fn sub<'a>(all: Gs<'a>, marker: &str) -> Gs<'a> {
    let g = all.sub(marker);
    if g.0.is_empty() { all } else { g }
}

fn dictionary(w: &mut ObjectWriter, all: Gs, with_default: bool) {
    let g = all.sub("AcDbDictionary");
    let g = if g.0.is_empty() { all } else { g };
    let hard_owner = g.id(280, 0);
    let mut entries: Vec<(String, u64)> = Vec::new();
    let mut name: Option<String> = None;
    for (code, value) in g.0 {
        match code {
            3 => name = Some(value.clone()),
            350 | 360 => {
                if let Some(n) = name.take() {
                    entries.push((n, hex_handle(value)));
                }
            }
            _ => {}
        }
    }
    w.data.bl(entries.len() as i32);
    w.data.bs(g.id(281, 1) as i16).rc(hard_owner as u8);
    for (n, _) in &entries {
        tv(w, n);
    }
    let code = if hard_owner != 0 { 3 } else { 2 };
    for (_, h) in &entries {
        w.h(code, *h);
    }
    if with_default {
        w.h(5, all.sub("AcDbDictionaryWithDefault").h(340));
    }
}

/// A block's draw order (mitcad#6406), as [`crate::to_dxf`] reads it: its
/// entities written, each with its sort handle; an entity erased or left
/// out has no place in it. The entities are written before the objects,
/// and this after the other objects ([`Cx::write_all`]).
fn sort_table(cx: &Cx, w: &mut ObjectWriter, all: Gs) -> Result<(), &'static str> {
    let g = sub(all, "AcDbSortentsTable");
    let block = g.h(330);
    if !cx.block_of.contains_key(&block) {
        return Err("the draw order of a block the drawing does not have");
    }
    let mut entries: Vec<(u64, u64)> = Vec::new();
    let mut entity = None;
    for (code, value) in g.0 {
        match code {
            331 => entity = Some(hex_handle(value)),
            5 => {
                if let Some(e) = entity.take().filter(|e| cx.out.contains_key(e)) {
                    entries.push((e, hex_handle(value)));
                }
            }
            _ => {}
        }
    }
    w.data.bl(entries.len() as i32);
    for (_, sort) in &entries {
        w.data.handle(0, *sort);
    }
    w.h(4, block);
    for (e, _) in &entries {
        w.h(4, *e);
    }
    Ok(())
}

/// A named page setup (mitcad#6406): its plot settings, then the view it
/// plots and its shade plot's visual style, when the file has it.
fn page_setup(cx: &Cx, w: &mut ObjectWriter, p: Gs) {
    plot_settings(w, p);
    plot_view(cx, w, p);
    if w.v >= Version::R2007 {
        let style = p.h(333);
        w.h(
            4,
            if cx.out.contains_key(&style) {
                style
            } else {
                0
            },
        );
    }
}

/// The view plot settings name: from R2004 on its handle by its name
/// (before, the name is in the data).
fn plot_view(cx: &Cx, w: &mut ObjectWriter, p: Gs) {
    if w.v >= Version::R2004 {
        let view = match p.s(6).map_or("", str::trim) {
            "" => 0,
            name => cx.name("VIEW", name),
        };
        w.h(5, view);
    }
}

/// The data of plot settings: a layout's, or a named page setup's.
fn plot_settings(w: &mut ObjectWriter, p: Gs) {
    use Version::*;
    let v = w.v;
    tv(w, &p.text(1));
    tv(w, &p.text(2));
    w.data.bs(p.id(70, 688) as i16);
    for code in 40..44 {
        w.data.bd(p.fd(code, 0.0));
    }
    w.data.bd(p.fd(44, 0.0)).bd(p.fd(45, 0.0));
    tv(w, &p.text(4));
    w.data
        .bd(p.fd(46, 0.0))
        .bd(p.fd(47, 0.0))
        .bs(p.id(72, 1) as i16)
        .bs(p.id(73, 0) as i16)
        .bs(p.id(74, 5) as i16)
        .bd(p.fd(48, 0.0))
        .bd(p.fd(49, 0.0))
        .bd(p.fd(140, 0.0))
        .bd(p.fd(141, 0.0));
    if v <= R2000 {
        tv(w, &p.text(6));
    }
    w.data.bd(p.fd(142, 1.0)).bd(p.fd(143, 1.0));
    tv(w, &p.text(7));
    w.data
        .bs(p.id(75, 16) as i16)
        .bd(p.fd(147, 1.0))
        .bd(p.fd(148, 0.0))
        .bd(p.fd(149, 0.0));
    if v >= R2004 {
        w.data
            .bs(p.id(76, 0) as i16)
            .bs(p.id(77, 2) as i16)
            .bs(p.id(78, 300) as i16);
    }
}

fn layout(cx: &mut Cx, w: &mut ObjectWriter, all: Gs) {
    use Version::*;
    let v = w.v;
    let p = sub(all, "AcDbPlotSettings");
    let l = sub(all, "AcDbLayout");
    plot_settings(w, p);
    tv(w, &l.text(1));
    w.data
        .bs(l.id(71, 0) as i16)
        .bs(l.id(70, 1) as i16)
        .bd3(l.p3(13));
    let lo = l.p2(10);
    let hi = l.p2(11);
    w.data.rd(lo[0]).rd(lo[1]).rd(hi[0]).rd(hi[1]);
    w.data
        .bd3(l.p3(12))
        .bd3(l.p3_or(16, [1.0, 0.0, 0.0]))
        .bd3(l.p3_or(17, [0.0, 1.0, 0.0]))
        .bd(l.fd(146, 0.0))
        .bs(l.id(76, 0) as i16)
        .bd3(l.p3(14))
        .bd3(l.p3(15));
    // The model's layout without its active viewport: the active
    // viewport table entry, as files of the format name it.
    let block = l.h(330);
    let active = match l.h(331) {
        0 if block != 0 && block == cx.model => cx.name("VPORT", "*Active"),
        h => h,
    };
    // From R2004 on its viewports: the entities of its block, the active
    // one (the paper's own) first; the model's layout has none.
    let mut viewports: Vec<u64> = Vec::new();
    if v >= R2004 && block != cx.model {
        viewports = cx.viewports.get(&block).cloned().unwrap_or_default();
        viewports.sort_by_key(|h| *h != active);
        w.data.bl(viewports.len() as i32);
    } else if v >= R2004 {
        w.data.bl(0);
    }
    plot_view(cx, w, p);
    if v >= R2007 {
        // Its visual style: none.
        w.h(4, 0);
    }
    w.h(4, block);
    w.h(4, active);
    w.h(5, l.h(346));
    w.h(5, l.h(345));
    for h in viewports {
        w.h(4, h);
    }
}

/// The file's bits of a multiline style's flags: DXF's 1, 2, 16, 32, 64,
/// 256, 512 and 1024 in turn.
fn mline_bits(dxf: i64) -> i16 {
    const DXF: [i64; 8] = [1, 2, 16, 32, 64, 256, 512, 1024];
    DXF.iter()
        .enumerate()
        .filter(|(_, f)| dxf & **f != 0)
        .map(|(k, _)| 1i16 << k)
        .sum()
}

fn mline_style(cx: &mut Cx, w: &mut ObjectWriter, g: Gs) {
    let v = w.v;
    tv(w, &g.text(2));
    tv(w, &g.text(3));
    w.data.bs(mline_bits(g.id(70, 0)));
    // The fill color (the first 62), then the lines: each from its 49.
    let at = g.0.iter().position(|x| x.0 == 49).unwrap_or(g.0.len());
    let head = Gs(&g.0[..at]);
    let (index, rgb) = color_of(head, 62, 256);
    cmc(w, index, rgb);
    w.data.bd(head.deg(51)).bd(head.deg(52));
    let mut lines: Vec<(f64, (i16, Option<u32>), String)> = Vec::new();
    let mut k = at;
    while k < g.0.len() {
        let end = g.0[k + 1..]
            .iter()
            .position(|x| x.0 == 49)
            .map_or(g.0.len(), |p| k + 1 + p);
        let line = Gs(&g.0[k..end]);
        lines.push((line.fd(49, 0.0), color_of(line, 62, 256), line.text(6)));
        k = end;
    }
    lines.truncate(255);
    w.data.rc(lines.len() as u8);
    for (offset, (index, rgb), linetype) in &lines {
        w.data.bd(*offset);
        cmc(w, *index, *rgb);
        let upper = linetype.trim().to_ascii_uppercase();
        if v < Version::R2018 {
            let i = match upper.as_str() {
                "BYLAYER" | "" => 32767,
                "BYBLOCK" => 32766,
                _ => {
                    let h = cx.name("LTYPE", &upper);
                    match cx.linetype_order.iter().position(|x| *x == h) {
                        Some(i) if h != 0 => i as i16,
                        _ => 32767,
                    }
                }
            };
            w.data.bs(i);
        } else {
            let name = if upper.is_empty() {
                "BYLAYER"
            } else {
                upper.as_str()
            };
            w.h(5, cx.name("LTYPE", name));
        }
    }
}

/// An extended record's groups as its data block (the inverse of the
/// reader's `xrecord_groups`); the code of a group it has no type for.
pub(crate) fn xrecord_block(groups: &[(i32, String)], wide: bool) -> Result<Vec<u8>, i32> {
    let mut out: Vec<u8> = Vec::new();
    let mut k = 0;
    while k < groups.len() {
        let (code, value) = (groups[k].0, &groups[k].1);
        k += 1;
        let x = || value.trim().parse::<f64>().unwrap_or(0.0);
        let int = || {
            let s = value.trim();
            s.parse::<i64>()
                .ok()
                .or_else(|| s.parse::<f64>().ok().map(|x| x as i64))
                .unwrap_or(0)
        };
        let code16 = i16::try_from(code).map_err(|_| code)?;
        match code {
            0..=9 | 100..=105 | 300..=309 | 410..=419 | 430..=439 | 470..=479 | 999..=1009 => {
                out.extend(code16.to_le_bytes());
                if wide {
                    let units: Vec<u16> = value.encode_utf16().take(u16::MAX as usize).collect();
                    out.extend((units.len() as u16).to_le_bytes());
                    for u in units {
                        out.extend(u.to_le_bytes());
                    }
                } else {
                    let mut b = cp1252(value);
                    b.truncate(u16::MAX as usize);
                    out.extend((b.len() as u16).to_le_bytes());
                    // The code page (ANSI 1252).
                    out.push(30);
                    out.extend(b);
                }
            }
            10..=19 | 110..=112 | 210 | 1010..=1013 => {
                out.extend(code16.to_le_bytes());
                out.extend(x().to_le_bytes());
                for d in [10, 20] {
                    let y = match groups.get(k) {
                        Some((c, s)) if *c == code + d => {
                            k += 1;
                            s.trim().parse::<f64>().unwrap_or(0.0)
                        }
                        _ => 0.0,
                    };
                    out.extend(y.to_le_bytes());
                }
            }
            40..=59 | 140..=149 | 460..=469 | 1014..=1059 => {
                out.extend(code16.to_le_bytes());
                out.extend(x().to_le_bytes());
            }
            60..=79 | 170..=179 | 270..=279 | 370..=389 | 400..=409 | 1060..=1070 => {
                out.extend(code16.to_le_bytes());
                out.extend((int() as i16).to_le_bytes());
            }
            90..=99 | 420..=429 | 440..=459 | 1071 => {
                out.extend(code16.to_le_bytes());
                out.extend((int() as i32).to_le_bytes());
            }
            160..=169 => {
                out.extend(code16.to_le_bytes());
                out.extend(int().to_le_bytes());
            }
            280..=299 => {
                out.extend(code16.to_le_bytes());
                out.push(int() as u8);
            }
            310..=319 => {
                let mut b = unhex(value);
                b.truncate(255);
                out.extend(code16.to_le_bytes());
                out.push(b.len() as u8);
                out.extend(b);
            }
            320..=369 | 390..=399 | 480..=481 => {
                out.extend(code16.to_le_bytes());
                out.extend(hex_handle(value).to_le_bytes());
            }
            _ => return Err(code),
        }
    }
    Ok(out)
}
