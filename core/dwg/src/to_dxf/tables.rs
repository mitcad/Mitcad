// SPDX-License-Identifier: MIT
//! The table entries (the specification's 20.4.53 to 20.4.67) as the
//! records of DXF's `TABLES` section: block records (with their blocks'
//! own data), layers, text styles, line types, named UCSs, applications
//! and dimension styles; views and viewports in [`super::views`]. The
//! viewport entity headers' records (DXF has no such table) give only
//! their names.

use crate::{DwgError, Version};

use super::entities::count;
use super::frame::{Obj, cmc, color_groups, lineweight_dxf};
use super::{BlockInfo, Cx, G, Item, Role};

/// The data every entry starts with: its name and the flags DXF's 70
/// keeps (16 dependent on an external reference, 64 referenced).
fn entry(o: &mut Obj) -> Result<(String, i64), DwgError> {
    let name = o.text()?;
    let d = &mut o.data;
    let referenced = d.bit()?;
    if o.v < Version::R2007 {
        d.bs()?;
    }
    let dependent = d.bit()?;
    let mut flags = 0;
    if referenced {
        flags |= 64;
    }
    if dependent {
        flags |= 16;
    }
    Ok((name, flags))
}

/// Decodes a table entry; false for an object that is none.
pub(super) fn convert(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<bool, DwgError> {
    let table = match o.type_code {
        0x31 => "BLOCK_RECORD",
        0x33 => "LAYER",
        0x35 => "STYLE",
        0x39 => "LTYPE",
        0x3D => "VIEW",
        0x3F => "UCS",
        0x41 => "VPORT",
        0x43 => "APPID",
        0x45 => "DIMSTYLE",
        0x47 => "VP_ENT_HDR",
        _ => return Ok(false),
    };
    let (name, flags) = entry(o)?;
    cx.names.insert(o.handle, name.clone());
    item.kind = table.to_string();
    if table == "VP_ENT_HDR" {
        item.role = Role::Skip;
        return Ok(true);
    }
    if matches!(table, "VIEW" | "VPORT") {
        // A view or viewport that does not read is left out, as they all
        // were before mitcad#4877, and said once.
        let mut g = G::default();
        let read = if table == "VIEW" {
            super::views::view(o, name, flags, &mut g)
        } else {
            super::views::vport(o, name, flags, &mut g)
        };
        match read {
            Ok(()) => {
                item.role = Role::Record(table);
                item.body = g;
            }
            Err(e) => {
                item.role = Role::Skip;
                let note = format!("a {table} table entry could not be read ({e}): left out");
                if !cx.warnings.contains(&note) {
                    cx.warnings.push(note);
                }
            }
        }
        return Ok(true);
    }
    item.role = Role::Record(table);
    let mut g = G::default();
    match table {
        "BLOCK_RECORD" => block_record(o, item, name, flags, &mut g)?,
        "LAYER" => layer(o, name, flags, &mut g)?,
        "STYLE" => style(o, name, flags, &mut g)?,
        "LTYPE" => linetype(o, name, flags, &mut g)?,
        "UCS" => ucs(o, name, flags, &mut g)?,
        "APPID" => {
            g.s(100, "AcDbRegAppTableRecord");
            g.s(2, name);
            g.i(70, flags);
        }
        _ => dimstyle(o, name, flags, &mut g)?,
    }
    item.body = g;
    Ok(true)
}

fn block_record(
    o: &mut Obj,
    item: &mut Item,
    name: String,
    flags: i64,
    g: &mut G,
) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let anonymous = d.bit()?;
    let attributes = d.bit()?;
    let xref = d.bit()?;
    let overlaid = d.bit()?;
    if v >= R2000 {
        d.bit()?;
    }
    let owned = if v >= R2004 { d.bl()? } else { 0 };
    let base = d.bd3()?;
    let xref_path = o.text()?;
    let mut inserts = 0usize;
    let mut description = String::new();
    let mut units = None;
    let mut explodable = None;
    let mut scaling = None;
    if v >= R2000 {
        while o.data.rc()? != 0 {
            inserts += 1;
        }
        description = o.text()?;
        let preview = o.data.bl()?;
        let preview = count(o, preview, 8)?;
        o.data.bytes(preview)?;
        if v >= R2007 {
            units = Some(o.data.bs()?);
            explodable = Some(o.data.bit()?);
            scaling = Some(o.data.rc()?);
        }
    }
    let mut block_flags = flags & 16;
    for (bit, value) in [(anonymous, 1), (attributes, 2), (xref, 4), (overlaid, 8)] {
        if bit {
            block_flags |= value;
        }
    }
    // The handles: the external reference's block, the BLOCK, its
    // entities, the ENDBLK, the references and the layout.
    o.h()?;
    let begin = o.h()?;
    if v >= R2004 {
        let n = count(o, owned, 8)?;
        let mut list = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            list.push(o.h()?);
        }
        item.owned = Some(list);
    } else if !xref && !overlaid {
        let first = o.h()?;
        let last = o.h()?;
        item.first_last = Some((first, last));
    }
    let end = o.h()?;
    let mut layout = 0;
    if v >= R2000 {
        for _ in 0..inserts {
            o.h()?;
        }
        layout = o.h_or_none();
    }
    g.s(100, "AcDbBlockTableRecord");
    g.s(2, name.clone());
    if layout != 0 {
        g.h(340, layout);
    }
    if let Some(u) = units {
        g.i(70, i64::from(u));
    }
    if let Some(e) = explodable {
        g.i(280, i64::from(e));
    }
    if let Some(s) = scaling {
        g.i(281, i64::from(s));
    }
    item.block = Some(BlockInfo {
        name,
        flags: block_flags,
        base,
        xref_path,
        description,
        begin,
        end,
    });
    Ok(())
}

fn layer(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let mut off = false;
    let (frozen, frozen_new, locked, plot, lineweight) = if v <= R14 {
        let frozen = d.bit()?;
        d.bit()?;
        let frozen_new = d.bit()?;
        let locked = d.bit()?;
        (frozen, frozen_new, locked, true, None)
    } else {
        let f = d.bs()?;
        off = f & 2 != 0;
        (
            f & 1 != 0,
            f & 4 != 0,
            f & 8 != 0,
            f & 16 != 0,
            Some(((f & 0x3e0) >> 5) as u8),
        )
    };
    let (index, rgb) = cmc(o)?;
    o.h()?;
    let plot_style = if v >= R2000 { o.h()? } else { 0 };
    let material = if v >= R2007 { o.h()? } else { 0 };
    let linetype = o.h()?;
    let mut layer_flags = flags;
    for (bit, value) in [(frozen, 1), (frozen_new, 2), (locked, 4)] {
        if bit {
            layer_flags |= value;
        }
    }
    g.s(100, "AcDbLayerTableRecord");
    g.s(2, name);
    g.i(70, layer_flags);
    // A layer that is off has its colour index negated: the file's own
    // index up to R2000, from R2004 on (its index 0) by its flag.
    let index = if off { -index.saturating_abs() } else { index };
    color_groups(g, 62, (index, rgb));
    g.n(6, linetype);
    if !plot {
        g.i(290, 0);
    }
    if let Some(lw) = lineweight {
        g.i(370, lineweight_dxf(lw));
    }
    if plot_style != 0 {
        g.h(390, plot_style);
    }
    if material != 0 {
        g.h(347, material);
    }
    Ok(())
}

fn style(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    let d = &mut o.data;
    // The shape file's bit comes first, then the vertical one (the
    // samples' style of `ltypeshp.shx`, nameless, read the other way round
    // as a vertical text style, which DWG TrueView refuses: "Invalid
    // symbol table record name").
    let shape_file = d.bit()?;
    let vertical = d.bit()?;
    let height = d.bd()?;
    let width = d.bd()?;
    let oblique = d.bd()?;
    let generation = d.rc()?;
    let last_height = d.bd()?;
    let font = o.text()?;
    let bigfont = o.text()?;
    let mut style_flags = flags;
    if shape_file {
        style_flags |= 1;
    }
    if vertical {
        style_flags |= 4;
    }
    g.s(100, "AcDbTextStyleTableRecord");
    g.s(2, name);
    g.i(70, style_flags);
    g.r(40, height);
    g.r(41, width);
    g.deg(50, oblique);
    g.i(71, i64::from(generation));
    g.r(42, last_height);
    g.s(3, font);
    g.s(4, bigfont);
    Ok(())
}

/// A text of a line type's strings area at `offset`: bytes up to a zero
/// before R2007, UTF-16 after.
fn area_text(area: &[u8], offset: usize, wide: bool) -> String {
    let Some(rest) = area.get(offset..) else {
        return String::new();
    };
    if wide {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|u| *u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        rest.iter()
            .take_while(|b| **b != 0)
            .map(|b| char::from(*b))
            .collect()
    }
}

fn linetype(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    let v = o.v;
    let description = o.text()?;
    let d = &mut o.data;
    let length = d.bd()?;
    let alignment = d.rc()?;
    let n = usize::from(d.rc()?);
    struct Dash {
        length: f64,
        shape: i16,
        offset: [f64; 2],
        scale: f64,
        rotation: f64,
        flags: i16,
    }
    let mut dashes = Vec::with_capacity(n);
    for _ in 0..n {
        let d = &mut o.data;
        dashes.push(Dash {
            length: d.bd()?,
            shape: d.bs()?,
            offset: [d.rd()?, d.rd()?],
            scale: d.bd()?,
            rotation: d.bd()?,
            flags: d.bs()?,
        });
    }
    let texts = dashes.iter().any(|dash| dash.flags & 2 != 0);
    let area = if v < Version::R2007 {
        o.data.bytes(256)?
    } else if texts {
        o.data.bytes(512)?
    } else {
        Vec::new()
    };
    o.h()?;
    let mut shape_files = Vec::with_capacity(n);
    for _ in 0..n {
        shape_files.push(o.h_or_none());
    }
    g.s(100, "AcDbLinetypeTableRecord");
    g.s(2, name);
    g.i(70, flags);
    g.s(3, description);
    g.i(72, i64::from(alignment));
    g.i(73, n as i64);
    g.r(40, length);
    for (dash, file) in dashes.iter().zip(shape_files) {
        g.r(49, dash.length);
        g.i(74, i64::from(dash.flags));
        if dash.flags & 6 == 0 {
            continue;
        }
        let text = dash.flags & 2 != 0;
        g.i(75, if text { 0 } else { i64::from(dash.shape) });
        if file != 0 {
            g.h(340, file);
        }
        g.r(46, dash.scale);
        g.deg(50, dash.rotation);
        g.r(44, dash.offset[0]);
        g.r(45, dash.offset[1]);
        if text {
            let at = usize::try_from(dash.shape).unwrap_or(0);
            g.s(9, area_text(&area, at, v >= Version::R2007));
        }
    }
    Ok(())
}

fn ucs(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let origin = d.bd3()?;
    let x = d.bd3()?;
    let y = d.bd3()?;
    let mut extra = G::default();
    if v >= Version::R2000 {
        let elevation = d.bd()?;
        let view = d.bs()?;
        d.bs()?;
        extra.i(79, i64::from(view));
        extra.r(146, elevation);
    }
    o.h()?;
    if v >= Version::R2000 {
        let base = o.h_or_none();
        if base != 0 {
            extra.h(346, base);
        }
    }
    g.s(100, "AcDbUCSTableRecord");
    g.s(2, name);
    g.i(70, flags);
    g.p3(10, origin);
    g.p3(11, x);
    g.p3(12, y);
    g.extend(extra);
    Ok(())
}

/// A dimension style's variables, in the order the file stores them for
/// its version, with their DXF groups.
fn dimstyle(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    g.s(100, "AcDbDimStyleTableRecord");
    g.s(2, name);
    g.i(70, flags);
    // Each field: its kind and its group.
    #[derive(Clone, Copy)]
    enum F {
        B(i32),
        Rc(i32),
        Bs(i32),
        Bd(i32),
        T(i32),
        C(i32),
    }
    use F::*;
    const OLD: &[F] = &[
        B(71),
        B(72),
        B(73),
        B(74),
        B(75),
        B(76),
        B(170),
        B(172),
        B(173),
        B(174),
        B(175),
        Rc(171),
        Rc(78),
        B(281),
        B(282),
        Rc(283),
        Rc(280),
        Rc(287),
        B(288),
        Rc(284),
        Rc(285),
        Rc(286),
        Rc(77),
        Bs(270),
        Bs(275),
        Bs(271),
        Bs(272),
        Bs(273),
        Bs(274),
        Bd(40),
        Bd(41),
        Bd(42),
        Bd(43),
        Bd(44),
        Bd(45),
        Bd(46),
        Bd(47),
        Bd(48),
        Bd(140),
        Bd(141),
        Bd(142),
        Bd(143),
        Bd(144),
        Bd(145),
        Bd(146),
        Bd(147),
        T(3),
        T(4),
        T(5),
        T(6),
        T(7),
        C(176),
        C(177),
        C(178),
    ];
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
    // DIMTXTDIRECTION, then the sub-unit factors and suffixes (no DXF
    // group of their own here).
    const R2010_C: &[F] = &[B(295), Bd(0), T(0), Bd(0), T(0)];
    const R2000_D: &[F] = &[Bs(371), Bs(372)];
    let mut parts: Vec<&[F]> = Vec::new();
    if v <= R14 {
        parts.push(OLD);
    } else {
        parts.push(R2000_A);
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
    }
    for part in parts {
        for f in part {
            match *f {
                B(c) => {
                    let x = o.data.bit()?;
                    if c != 0 {
                        g.i(c, i64::from(x));
                    }
                }
                Rc(c) => {
                    let x = o.data.rc()?;
                    g.i(c, i64::from(x));
                }
                Bs(c) => {
                    let x = o.data.bs()?;
                    g.i(c, i64::from(x));
                }
                Bd(c) => {
                    let x = o.data.bd()?;
                    if c == 50 {
                        g.deg(c, x);
                    } else if c != 0 {
                        g.r(c, x);
                    }
                }
                T(c) => {
                    let x = o.text()?;
                    if c != 0 && !x.is_empty() {
                        g.s(c, x);
                    }
                }
                C(c) => {
                    let x = cmc(o)?;
                    color_groups(g, c, x);
                }
            }
        }
    }
    o.h()?;
    let codes: &[i32] = if v >= R2007 {
        &[340, 341, 342, 343, 344, 345, 346, 347]
    } else {
        &[340, 341, 342, 343, 344]
    };
    for &code in codes {
        let h = o.h_or_none();
        if h != 0 {
            g.h(code, h);
        }
    }
    Ok(())
}
