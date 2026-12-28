// SPDX-License-Identifier: MIT
//! An object kept as stored, in a file of another version than the one
//! its bytes are of (mitcad#4877): the frame around its data differs, so
//! it goes as the format's own programs keep the data of a class they do
//! not have, as a proxy (`ACAD_PROXY_OBJECT`, type 499, or
//! `ACAD_PROXY_ENTITY`, 498) of its class. A proxy has the object's
//! common data and extended data (an entity's proxy graphics too), then
//! its class's number, the drawing version its data is of, a bit for data
//! of DXF's form, and that data as it was: its bits, its strings (after
//! one that names its class, `cn:` and the C++ name) and its handles.
//!
//! The layout is that of the proxy objects a strict writer stored in a
//! drawing of R2013, their data of R2010, checked against the same
//! classes' own objects in another drawing. A strict reader opened the
//! files with the proxies laid out so, of objects and of entities, in
//! every pair of versions tried but one (mitcad#6601): R2004's data in a
//! file of R2000 ([`has_proxies`]). The data before R2007
//! has its texts among its bits and goes as it is into a later file, whose
//! string stream then has the class's name only (mitcad#6406): the data's
//! version says how it is read. Data of R2007 and later has its texts in a
//! stream of their own, and a proxy of R2000 or R2004 has no known place
//! for one: such data does not go there. Nor does an object with data in
//! the file's data storage (R2013 on), which its proxy would lack.

use crate::bits::{BitReader, BitWriter};
use crate::classes::Class;
use crate::fixture::ObjectWriter;
use crate::to_dxf::frame;
use crate::{DwgError, Version};

use super::common::{entity_common, object_common, tv, xdata};
use super::{Cx, Place, Rec, Stored, stored_object};

/// The proxies' types.
const PROXY_ENTITY: u16 = 0x1F2;
const PROXY_OBJECT: u16 = 0x1F3;

/// Why an object kept as stored is left out of a file of another version.
pub(super) const NOT_WRITTEN: &str = "what is kept as stored goes back into a file of the \
     version it was stored in and into R2004 and later ones, from an R2007 or later drawing \
     into R2007 and later ones";

/// Whether a file of `v` takes proxies of data of `from`: R2004 and later
/// ones, those before R2007 only of data before it (its texts among its
/// bits). A strict reader refused R2004's in a file of R2000, so R2000
/// takes none; nor does any file of data before R2000, whose version has
/// no number here ([`format_of`]).
fn has_proxies(from: Version, v: Version) -> bool {
    from >= Version::R2000 && v >= Version::R2004 && (v >= Version::R2007 || from < Version::R2007)
}

/// The drawing version of a proxy's data: its number and its maintenance
/// release.
fn format_of(v: Version) -> Option<(i32, i32)> {
    let number = match v {
        Version::R13 | Version::R14 => return None,
        Version::R2000 => 23,
        Version::R2004 => 25,
        Version::R2007 => 27,
        Version::R2010 => 29,
        Version::R2013 => 31,
        Version::R2018 => 33,
    };
    Some((number, i32::from(crate::header::maintenance_of(v))))
}

/// An object's own data, taken from its stored bytes.
struct Data {
    class: u16,
    format: (i32, i32),
    dxf: bool,
    bits: BitWriter,
    /// From R2007 on; None without texts.
    strings: Option<BitWriter>,
    /// Whether the data was a proxy's already (its class's name among its
    /// strings).
    proxy: bool,
    handles: BitWriter,
    graphics: Option<Vec<u8>>,
}

/// The next `n` bits of a reader.
pub(super) fn copy(r: &mut BitReader, n: usize, v: Version) -> Result<BitWriter, DwgError> {
    let mut w = BitWriter::new(v);
    for _ in 0..n {
        w.bit(r.bit()?);
    }
    Ok(w)
}

/// The class of a kept object in the file: the one its groups name (91),
/// else its kind's, else the one its bytes name (`stored`); none for an
/// object of a fixed type.
fn class_of(cx: &Cx, rec: &Rec, stored: u16) -> Option<u16> {
    let listed = |n: &u16| *n >= 500 && cx.classes.iter().any(|c| c.number == *n);
    if !rec.kind.starts_with("ACAD_PROXY_") {
        return cx.type_code(&rec.kind).filter(listed);
    }
    rec.g()
        .i(91)
        .and_then(|n| u16::try_from(n).ok())
        .filter(listed)
        .or_else(|| Some(stored).filter(listed))
}

/// Takes an object's own data from its stored bytes of `from`; `v` is the
/// version written. None when the data has no version's number, or is
/// partly in the data storage.
fn data(
    st: &Stored,
    from: Version,
    v: Version,
    handle: u64,
    entity: bool,
) -> Result<Option<Data>, DwgError> {
    let bytes = stored_object(st, from, handle, None)?;
    let classes = [Class {
        number: st.type_code,
        flags: 0,
        app_name: String::new(),
        cpp_name: String::new(),
        dxf_name: String::new(),
        entity,
    }];
    let mut o = frame::read(&bytes, 0, from, &classes)?;
    let in_storage = if entity {
        frame::entity_common(&mut o)?.stored_body
    } else {
        frame::object_common(&mut o)?.stored_data
    };
    if in_storage {
        return Ok(None);
    }
    let proxy = matches!(o.type_code, PROXY_ENTITY | PROXY_OBJECT);
    let (class, format, dxf) = if proxy {
        let class = u16::try_from(o.data.bl()?).unwrap_or(0);
        let number = o.data.bl()?;
        let format = if from >= Version::R2018 {
            (number, o.data.bl()?)
        } else {
            (number & 0xffff, number >> 16)
        };
        (class, format, o.data.bit()?)
    } else {
        let Some(format) = format_of(from) else {
            return Ok(None);
        };
        (o.type_code, format, false)
    };
    let n = o
        .data_end
        .checked_sub(o.data.position())
        .ok_or_else(|| DwgError::Corrupt("its data ends before its own fields".to_string()))?;
    let bits = copy(&mut o.data, n, v)?;
    let strings = match &mut o.strings {
        Some(s) => {
            let n = s.remaining();
            Some(copy(s, n, v)?)
        }
        None => None,
    };
    // Its handles, up to the last whole one (the padding after it is less
    // than a byte).
    let start = o.handles.position();
    let mut end = start;
    let mut probe = o.handles.clone();
    while probe.remaining() >= 8 && probe.handle(handle).is_ok() {
        end = probe.position();
    }
    let handles = copy(&mut o.handles, end - start, v)?;
    Ok(Some(Data {
        class,
        format,
        dxf,
        bits,
        strings,
        proxy,
        handles,
        graphics: o.graphics,
    }))
}

/// A kept object's data for a proxy of it in the file; None when it has
/// none there.
fn proxy_data(cx: &Cx, rec: &Rec, handle: u64, entity: bool) -> Option<Data> {
    let st = rec.stored.as_ref()?;
    let from = cx.stored_in(st);
    if !cx.beyond.kept && !has_proxies(from, cx.v) {
        return None;
    }
    // Its texts' stream has no place in a proxy before R2007.
    if from >= Version::R2007 && cx.v < Version::R2007 {
        return None;
    }
    let mut d = data(st, from, cx.v, handle, entity).ok().flatten()?;
    d.class = class_of(cx, rec, d.class)?;
    Some(d)
}

/// Whether an entity kept as stored of another version is written.
pub(super) fn writes_entity(cx: &Cx, rec: &Rec, handle: u64) -> bool {
    proxy_data(cx, rec, handle, true).is_some()
}

/// Writes a kept object, or a kept entity at its place, as a proxy: true
/// when written.
pub(super) fn write(cx: &mut Cx, rec: &Rec, handle: u64, place: Option<Place>) -> bool {
    let Some(d) = proxy_data(cx, rec, handle, place.is_some()) else {
        return false;
    };
    let v = cx.v;
    let mut w = match place {
        Some(place) => {
            let mut w = ObjectWriter::new(v, PROXY_ENTITY, handle, true);
            entity_common(&mut w, rec, place, cx);
            w.graphics = d.graphics;
            w
        }
        None => {
            let mut w = ObjectWriter::new(v, PROXY_OBJECT, handle, false);
            object_common(&mut w, rec, rec.owner);
            w
        }
    };
    xdata(&mut w, rec, cx);
    w.data.bl(i32::from(d.class));
    let (number, maintenance) = d.format;
    if v >= Version::R2018 {
        w.data.bl(number).bl(maintenance);
    } else {
        w.data.bl(number | (maintenance << 16));
    }
    w.data.bit(d.dxf).append(&d.bits);
    if v >= Version::R2007 {
        if !d.proxy {
            let name = cx
                .classes
                .iter()
                .find(|c| c.number == d.class)
                .map_or(String::new(), |c| format!("cn:{}", c.cpp_name));
            tv(&mut w, &name);
        }
        if let Some(s) = &d.strings {
            w.strings.append(s);
        }
    }
    w.handles.append(&d.handles);
    cx.put(w);
    true
}
