// SPDX-License-Identifier: MIT
//! What every object is written with: its texts, colors, the common data
//! of an entity (20.4.1) or an object (20.1) with their handles, and its
//! extended data; the inverse of [`crate::to_dxf::frame`].

use crate::Version;
use crate::fixture::ObjectWriter;
use crate::to_dxf::frame::lineweight_dxf;

use super::{Cx, Gs, Place, Rec, hex_handle, unhex};

/// TV: code page 1252 before R2007 (other characters as `\U+XXXX`, which
/// the drafting reader turns back), UTF-16 in the string stream after.
pub(crate) fn tv(w: &mut ObjectWriter, s: &str) {
    if w.v >= Version::R2007 {
        let units: Vec<u16> = s.encode_utf16().take(i16::MAX as usize).collect();
        w.strings.bs(units.len() as i16);
        for u in units {
            w.strings.rs(u);
        }
    } else {
        let mut b = cp1252(s);
        b.truncate(i16::MAX as usize);
        w.data.bs(b.len() as i16).bytes(&b);
    }
}

/// A text's bytes in code page 1252: other characters as `\U+XXXX`.
pub(crate) fn cp1252(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        let u = c as u32;
        if u < 0x80 || (0xA0..=0xFF).contains(&u) {
            out.push(u as u8);
        } else if let Some(i) = crate::write::CP1252_HIGH
            .iter()
            .position(|&h| h != 0 && u32::from(h) == u)
        {
            out.push(0x80 + i as u8);
        } else if u <= 0xFFFF {
            out.extend_from_slice(format!("\\U+{u:04X}").as_bytes());
        } else {
            out.push(b'?');
        }
    }
    out
}

/// CMC: a color index up to R2000; from R2004 on the index 0, as every
/// drawing of the format has it there, then the color as a value (0xC2 and
/// RGB, 0xC3 and the index, 0xC0 by layer, 0xC1 by block) and no names.
pub(crate) fn cmc(w: &mut ObjectWriter, index: i16, rgb: Option<u32>) {
    if w.v < Version::R2004 {
        w.data.bs(index);
    } else {
        w.data.bs(0);
        let value = match (rgb, index) {
            (Some(rgb), _) => 0xC200_0000 | (rgb & 0xff_ffff),
            (None, 256) => 0xC000_0000,
            (None, 0) => 0xC100_0000,
            (None, i) => 0xC300_0000 | (i.unsigned_abs() as u32 & 0xff),
        };
        w.data.bl(value as i32).rc(0);
    }
}

/// A color's groups: the index (`code`, `default` when absent) and its RGB
/// value (`code + 358`: 420 for 62, 421 for 63).
pub(crate) fn color_of(g: Gs, code: i32, default: i64) -> (i16, Option<u32>) {
    let index = g.id(code, default).clamp(-256, 257) as i16;
    let rgb = g.i(code + 358).map(|c| c as u32 & 0xff_ffff);
    (index, rgb)
}

/// A line weight in hundredths of a millimetre (DXF 370) as its index:
/// 29 by layer, 30 by block, 31 the default.
pub(crate) fn lineweight_index(dxf: i64) -> u8 {
    match dxf {
        -2 => 30,
        -3 => 31,
        w if w >= 0 => (0..=23u8)
            .rev()
            .find(|k| lineweight_dxf(*k) <= w)
            .unwrap_or(0),
        _ => 29,
    }
}

/// The common data of an entity and its handles: its space or owner,
/// reactors, extension dictionary, (R2000) links, layer, line type,
/// color, line type scale, plot style, material, visibility and line
/// weight, from its `AcDbEntity` groups.
pub(crate) fn entity_common(w: &mut ObjectWriter, rec: &Rec, place: Place, cx: &mut Cx) {
    use Version::*;
    let v = w.v;
    let e = rec.g().sub("AcDbEntity");
    let layer = match cx.name("LAYER", e.s(8).unwrap_or("0")) {
        0 => cx.name("LAYER", "0"),
        h => h,
    };
    // Line type: 0 by layer, 1 by block, 2 continuous, 3 its handle.
    let (lt_flags, lt) = match e.s(6).map(|s| s.trim().to_ascii_uppercase()) {
        None => (0u8, 0u64),
        Some(n) if n == "BYLAYER" => (0, 0),
        Some(n) if n == "BYBLOCK" => (1, 0),
        Some(n) => match cx.name("LTYPE", &n) {
            0 if n == "CONTINUOUS" => (2, 0),
            0 => (0, 0),
            h => (3, h),
        },
    };
    let (index, rgb) = color_of(e, 62, 256);
    let index = if (0..=256).contains(&index) {
        index
    } else {
        256
    };
    let transparency = e.i(440).filter(|t| *t != 0).map(|t| t as u32);
    let plot_style = e.h(390);
    let ps_flags = match e.i(380) {
        Some(f) if (0..=3).contains(&f) && (f != 3 || plot_style != 0) => f as u8,
        _ if plot_style != 0 => 3,
        _ => 0,
    };
    let material = e.h(347);
    let d = &mut w.data;
    d.bb(place.mode);
    d.bl(rec.reactors.len() as i32);
    if v >= R2004 {
        d.bit(rec.xdic == 0);
    }
    if v >= R2013 {
        // Whether the entity's body is in the data storage.
        d.bit(rec.kind == "REGION" && super::region::stored(cx, w.handle));
    }
    if v <= R2000 {
        // The links are stored.
        d.bit(false);
    }
    if v >= R2004 {
        let mut raw = index as u16 & 0x1ff;
        if rgb.is_some() {
            raw |= 0x8000;
        }
        if transparency.is_some() {
            raw |= 0x2000;
        }
        d.bs(raw as i16);
        if let Some(rgb) = rgb {
            d.bl((0xC200_0000 | rgb) as i32);
        }
        if let Some(t) = transparency {
            d.bl(t as i32);
        }
    } else {
        d.bs(index);
    }
    d.bd(e.fd(48, 1.0));
    d.bb(lt_flags);
    d.bb(ps_flags);
    if v >= R2007 {
        d.bb(if material != 0 { 3 } else { 0 });
        d.rc(0);
    }
    if v >= R2010 {
        d.bit(false).bit(false).bit(false);
    }
    d.bs(i16::from(e.id(60, 0) != 0));
    d.rc(lineweight_index(e.id(370, -1)));
    if place.mode == 0 {
        w.h(4, place.owner);
    }
    for r in &rec.reactors {
        w.h(4, *r);
    }
    if v < R2004 || rec.xdic != 0 {
        w.h(3, rec.xdic);
    }
    if v <= R2000 {
        w.h(4, place.prev);
        w.h(4, place.next);
    }
    w.h(5, layer);
    if lt_flags == 3 {
        w.h(5, lt);
    }
    if v >= R2007 && material != 0 {
        w.h(5, material);
    }
    if ps_flags == 3 {
        w.h(5, plot_style);
    }
}

/// The common data of an object: its reactors, extension dictionary and
/// owner.
pub(crate) fn object_common(w: &mut ObjectWriter, rec: &Rec, owner: u64) {
    let v = w.v;
    w.data.bl(rec.reactors.len() as i32);
    if v >= Version::R2004 {
        w.data.bit(rec.xdic == 0);
    }
    if v >= Version::R2013 {
        w.data.bit(false);
    }
    w.h(4, owner);
    for r in &rec.reactors {
        w.h(4, *r);
    }
    if v < Version::R2004 || rec.xdic != 0 {
        w.h(3, rec.xdic);
    }
}

/// A record's extended data: each application's run (by the handle of
/// its `APPID`) as the format stores its items. A run of an application
/// the drawing has no entry for is left out.
pub(crate) fn xdata(w: &mut ObjectWriter, rec: &Rec, cx: &mut Cx) {
    let v = w.v;
    let mut runs: Vec<(u64, Vec<u8>)> = Vec::new();
    let groups = &rec.xdata;
    let mut i = 0;
    let mut skip = false;
    while i < groups.len() {
        let (code, value) = (&groups[i].0, &groups[i].1);
        i += 1;
        if *code == 1001 {
            let app = cx.name("APPID", value);
            skip = app == 0;
            if skip {
                cx.leave(
                    "extended data",
                    "extended data of an application the drawing does not name",
                );
            } else {
                runs.push((app, Vec::new()));
            }
            continue;
        }
        if skip {
            continue;
        }
        let Some((_, bytes)) = runs.last_mut() else {
            continue;
        };
        let x = || value.trim().parse::<f64>().unwrap_or(0.0);
        match *code {
            1000 => {
                bytes.push(0);
                if v >= Version::R2007 {
                    let units: Vec<u16> = value.encode_utf16().take(u16::MAX as usize).collect();
                    bytes.extend((units.len() as u16).to_le_bytes());
                    for u in units {
                        bytes.extend(u.to_le_bytes());
                    }
                } else {
                    let mut b = cp1252(value);
                    b.truncate(255);
                    bytes.push(b.len() as u8);
                    bytes.extend(30u16.to_le_bytes());
                    bytes.extend(b);
                }
            }
            1002 => {
                bytes.push(2);
                bytes.push(u8::from(value.trim() == "}"));
            }
            1003 => {
                bytes.push(3);
                bytes.extend(cx.name("LAYER", value).to_le_bytes());
            }
            1004 => {
                let mut b = unhex(value);
                b.truncate(255);
                bytes.push(4);
                bytes.push(b.len() as u8);
                bytes.extend(b);
            }
            1005 => {
                // Most significant byte first, as the reader reads it.
                bytes.push(5);
                bytes.extend(hex_handle(value).to_be_bytes());
            }
            1010..=1013 => {
                let mut p = [x(), 0.0, 0.0];
                for (k, slot) in p.iter_mut().enumerate().skip(1) {
                    if let Some((c, val)) = groups.get(i)
                        && *c == code + 10 * k as i32
                    {
                        *slot = val.trim().parse::<f64>().unwrap_or(0.0);
                        i += 1;
                    }
                }
                bytes.push((code - 1000) as u8);
                for c in p {
                    bytes.extend(c.to_le_bytes());
                }
            }
            1040..=1042 => {
                bytes.push((code - 1000) as u8);
                bytes.extend(x().to_le_bytes());
            }
            1070 => {
                bytes.push(70);
                bytes.extend((x() as i16).to_le_bytes());
            }
            1071 => {
                bytes.push(71);
                bytes.extend((x() as i32).to_le_bytes());
            }
            _ => {}
        }
    }
    for (app, bytes) in runs {
        if !bytes.is_empty() && bytes.len() <= i16::MAX as usize {
            w.eed.push((app, bytes));
        }
    }
}
