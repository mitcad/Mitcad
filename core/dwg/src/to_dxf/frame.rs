// SPDX-License-Identifier: MIT
//! One object's frame, read in full for the 2D content (mitcad#4752): its
//! streams (data, strings from R2007, handles), its extended data decoded
//! into DXF's 1000 groups, an entity's graphics (a proxy's proxy
//! graphics), and the common data of an entity or an object with every
//! handle it holds (owner, reactors, extension dictionary, layer, line
//! type, plot style, material). The specification's chapter 20 (20.1,
//! 20.4.1); the import's reader ([`crate::objects`]) reads the same frame
//! for what it uses.

use crate::bits::{BitReader, modular_char, modular_short};
use crate::classes::Class;
use crate::objects::type_info;
use crate::{DwgError, Version};

use super::G;

/// An object's frame and its readers, positioned after its common data's
/// start.
pub(crate) struct Obj<'a> {
    pub v: Version,
    pub handle: u64,
    pub type_code: u16,
    /// The DXF name of its type.
    pub type_name: String,
    pub entity: bool,
    pub data: BitReader<'a>,
    pub strings: Option<BitReader<'a>>,
    pub handles: BitReader<'a>,
    /// Extended data: the application's handle and its bytes, per run.
    pub eed: Vec<(u64, Vec<u8>)>,
    /// An entity's graphics (proxy graphics), as stored.
    pub graphics: Option<Vec<u8>>,
    /// The object's bytes as stored (its data, from the type on), for an
    /// object kept raw.
    pub raw: &'a [u8],
    /// The size of its handle stream in bits (R2010 on).
    pub handle_bits: Option<usize>,
    /// Where its handle stream starts, in bits of the objects' bytes.
    pub endbit: usize,
    /// Where its own data ends: its handle stream's start, from R2007 its
    /// string stream's start (or the flag bit that says it has none).
    pub data_end: usize,
}

impl<'a> Obj<'a> {
    /// TV: from the data before R2007, from the string stream after.
    pub fn text(&mut self) -> Result<String, DwgError> {
        if self.v >= Version::R2007 {
            match &mut self.strings {
                Some(s) => s.text16(),
                None => Ok(String::new()),
            }
        } else {
            self.data.text8()
        }
    }

    /// The next handle of the handle stream, absolute.
    pub fn h(&mut self) -> Result<u64, DwgError> {
        Ok(self.handles.handle(self.handle)?.handle)
    }

    /// The handle stream's next handle, or 0 where it has ended (an
    /// optional trailing handle).
    pub fn h_or_none(&mut self) -> u64 {
        let mut probe = self.handles.clone();
        match probe.handle(self.handle) {
            Ok(h) => {
                self.handles = probe;
                h.handle
            }
            Err(_) => 0,
        }
    }

    /// The data bits from the reader's position to the end of the data,
    /// as bytes (the last one padded), and how many bits they are.
    pub fn rest_bits(&self) -> (Vec<u8>, usize) {
        let mut r = self.data.clone();
        let n = self.endbit.saturating_sub(r.position());
        let mut out = Vec::with_capacity(n.div_ceil(8));
        let mut left = n;
        while left > 0 {
            let take = left.min(8);
            let b = r.bits(take).unwrap_or(0) as u8;
            out.push(b << (8 - take));
            left -= take;
        }
        (out, n)
    }

    /// Refuses an object whose data has fields left after the decoder's
    /// last one (more than the padding of its last byte): a layout the
    /// decoder does not know, kept as stored rather than decoded wrong.
    pub fn at_data_end(&self) -> Result<(), DwgError> {
        let at = self.data.position();
        let left = self.data_end.saturating_sub(at);
        if at > self.data_end || left >= 8 {
            return Err(DwgError::Unsupported(format!(
                "{left} bits of its data left after the fields of the layout read"
            )));
        }
        Ok(())
    }

    /// The handles left in the handle stream, with their codes.
    pub fn rest_handles(&self) -> Vec<(u8, u64)> {
        let mut r = self.handles.clone();
        let mut out = Vec::new();
        while r.remaining() >= 8 {
            match r.handle(self.handle) {
                Ok(h) => out.push((h.code, h.handle)),
                Err(_) => break,
            }
        }
        out
    }
}

/// Reads the frame of the object at `offset`.
pub(crate) fn read<'a>(
    objects: &'a [u8],
    offset: usize,
    v: Version,
    classes: &[Class],
) -> Result<Obj<'a>, DwgError> {
    let mut p = offset;
    let size = modular_short(objects, &mut p)? as usize;
    let handle_bits = if v >= Version::R2010 {
        Some(modular_char(objects, &mut p, false)? as usize)
    } else {
        None
    };
    let start = p * 8;
    let end = p
        .checked_add(size)
        .filter(|e| *e <= objects.len())
        .ok_or_else(|| {
            DwgError::Corrupt(format!("the object at {offset} ends past its section"))
        })?
        * 8;
    let raw = &objects[p..end / 8];
    let mut data = BitReader::at(objects, v, start, end);
    let type_code = data.ot()?;
    let (type_name, entity) = type_info(type_code, classes);
    let mut endbit = match handle_bits {
        Some(h) => Some(end.checked_sub(h).ok_or_else(|| {
            DwgError::Corrupt(format!(
                "the object at {offset} has a handle stream larger than itself"
            ))
        })?),
        None if v >= Version::R2000 => Some(start + data.rl()? as usize),
        None => None,
    };
    let own = data.handle(0)?;
    if own.code != 0 {
        return Err(DwgError::Corrupt(format!(
            "the object at {offset} does not start with its handle"
        )));
    }
    let handle = own.handle;
    let mut eed = Vec::new();
    loop {
        let n = data.bs()? as u16 as usize;
        if n == 0 {
            break;
        }
        let app = data.handle(0)?.handle;
        eed.push((app, data.bytes(n)?));
    }
    let mut graphics = None;
    if entity && data.bit()? {
        let n = if v >= Version::R2010 {
            data.bll()? as usize
        } else {
            data.rl()? as usize
        };
        graphics = Some(data.bytes(n)?);
    }
    if v <= Version::R14 {
        endbit = Some(start + data.rl()? as usize);
    }
    let endbit = endbit.unwrap_or(end).min(end);
    let strings = if v >= Version::R2007 {
        data.string_stream(endbit)?
    } else {
        None
    };
    let data_end = match &strings {
        Some(s) => s.position(),
        None if v >= Version::R2007 => endbit.saturating_sub(1),
        None => endbit,
    };
    // The data ends where the handles start (and, from R2007, before the
    // string stream; reads past the data's fields fail either way).
    data.set_end(endbit);
    let handles = BitReader::at(objects, v, endbit, end);
    Ok(Obj {
        v,
        handle,
        type_code,
        type_name,
        entity,
        data,
        strings,
        handles,
        eed,
        graphics,
        raw,
        handle_bits,
        endbit,
        data_end,
    })
}

/// An entity's line type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Lt {
    ByLayer,
    ByBlock,
    Continuous,
    Handle(u64),
}

/// The common data of an entity (20.4.1).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EntCommon {
    /// 0: owned by `owner`; 1: paper space; 2: model space.
    pub entmode: u8,
    pub owner: u64,
    pub reactors: Vec<u64>,
    pub xdic: Option<u64>,
    pub layer: u64,
    pub linetype: Lt,
    /// The colour index (0 by block, 256 by layer).
    pub color: i16,
    pub rgb: Option<u32>,
    pub transparency: Option<u32>,
    pub linetype_scale: f64,
    /// Plot style: 0 by layer, 1 by block, 2 the dictionary's default, 3
    /// its handle.
    pub plot_style: (u8, u64),
    pub material: Option<u64>,
    pub invisible: bool,
    /// The line weight's index (29 by layer, 30 by block, 31 default).
    pub lineweight: u8,
    /// The next entity of its block (R13 to R2000), stored or implied.
    pub next: Option<u64>,
    /// Whether its body is in the data storage (R2013 on).
    pub stored_body: bool,
}

/// The line weights of the indices 0 to 23 (hundredths of a mm).
const LINEWEIGHTS: [i64; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];

/// A line weight's index as DXF 370 (-1 by layer, -2 by block, -3 the
/// default).
pub(crate) fn lineweight_dxf(index: u8) -> i64 {
    match index {
        0..=23 => LINEWEIGHTS[usize::from(index)],
        30 => -2,
        31 => -3,
        _ => -1,
    }
}

/// Reads the common entity data and its handles.
pub(crate) fn entity_common(o: &mut Obj) -> Result<EntCommon, DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let entmode = d.bb()?;
    let reactors = d.bl()?;
    let xdic_missing = v >= R2004 && d.bit()?;
    let stored_body = v >= R2013 && d.bit()?;
    let bylayer_lt = v <= R14 && d.bit()?;
    // No links bit from R2004 (see the crate's README).
    let nolinks = v >= R2004 || d.bit()?;
    let raw = d.bs()?;
    let (mut color, mut rgb, mut transparency, mut book) = (raw, None, None, false);
    if v >= R2004 {
        let flags = raw as u16 & 0xff00;
        color = (raw as u16 & 0x1ff) as i16;
        if flags & 0x8000 != 0 {
            rgb = Some(d.bl()? as u32);
        }
        if flags & 0x2000 != 0 {
            transparency = Some(d.bl()? as u32);
        }
        book = flags & 0x4000 != 0;
    }
    let linetype_scale = d.bd()?;
    let (mut lt_flags, mut ps_flags, mut mat_flags) = (0, 0, 0);
    let (mut full_vs, mut face_vs, mut edge_vs) = (false, false, false);
    if v >= R2000 {
        lt_flags = d.bb()?;
        ps_flags = d.bb()?;
    }
    if v >= R2007 {
        mat_flags = d.bb()?;
        d.rc()?;
    }
    if v >= R2010 {
        full_vs = d.bit()?;
        face_vs = d.bit()?;
        edge_vs = d.bit()?;
    }
    let invisible = d.bs()? & 1 != 0;
    let lineweight = if v >= R2000 { d.rc()? } else { 29 };
    let mut c = EntCommon {
        entmode,
        owner: 0,
        reactors: Vec::new(),
        xdic: None,
        layer: 0,
        linetype: Lt::ByLayer,
        color,
        rgb,
        transparency,
        linetype_scale,
        plot_style: (ps_flags, 0),
        material: None,
        invisible,
        lineweight,
        next: None,
        stored_body,
    };
    if entmode == 0 {
        c.owner = o.h()?;
    }
    for _ in 0..reactors.max(0) {
        let r = o.h()?;
        c.reactors.push(r);
    }
    if !xdic_missing {
        let x = o.h()?;
        c.xdic = Some(x).filter(|x| *x != 0);
    }
    if v <= R14 {
        c.layer = o.h()?;
        if !bylayer_lt {
            c.linetype = Lt::Handle(o.h()?);
        }
    }
    if v <= R2000 {
        if nolinks {
            c.next = Some(o.handle + 1);
        } else {
            o.h()?;
            c.next = Some(o.h()?);
        }
    }
    if v >= R2004 && book {
        o.h()?;
    }
    if v >= R2000 {
        c.layer = o.h()?;
        c.linetype = match lt_flags {
            0 => Lt::ByLayer,
            1 => Lt::ByBlock,
            2 => Lt::Continuous,
            _ => Lt::Handle(o.h()?),
        };
    }
    if v >= R2007 && mat_flags == 3 {
        c.material = Some(o.h()?);
    }
    if v >= R2000 && ps_flags == 3 {
        c.plot_style.1 = o.h()?;
    }
    if v >= R2010 {
        for present in [full_vs, face_vs, edge_vs] {
            if present {
                o.h()?;
            }
        }
    }
    Ok(c)
}

/// The common data of a non-entity object: owner, reactors, extension
/// dictionary.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ObjCommon {
    pub owner: u64,
    pub reactors: Vec<u64>,
    pub xdic: Option<u64>,
    /// Whether it has data in the data storage (R2013 on).
    pub stored_data: bool,
}

pub(crate) fn object_common(o: &mut Obj) -> Result<ObjCommon, DwgError> {
    let v = o.v;
    let reactors = o.data.bl()?;
    let xdic_missing = v >= Version::R2004 && o.data.bit()?;
    let stored_data = v >= Version::R2013 && o.data.bit()?;
    let mut c = ObjCommon {
        owner: o.h()?,
        stored_data,
        ..ObjCommon::default()
    };
    for _ in 0..reactors.max(0) {
        let r = o.h()?;
        c.reactors.push(r);
    }
    if !xdic_missing {
        let x = o.h()?;
        c.xdic = Some(x).filter(|x| *x != 0);
    }
    Ok(c)
}

/// Extended data as DXF's groups: each run's application (1001, by the
/// name of its `APPID`) and its items (1000 to 1071).
pub(crate) fn xdata(o: &Obj) -> G {
    let mut g = G::default();
    for (app, bytes) in &o.eed {
        g.n(1001, *app);
        // An item that does not read ends the run: what came before it
        // stays.
        let _ = eed_items(bytes, o.v, &mut g);
    }
    g
}

fn eed_items(bytes: &[u8], v: Version, g: &mut G) -> Result<(), DwgError> {
    let mut r = BitReader::new(bytes, v);
    while r.remaining() >= 8 {
        let code = r.rc()?;
        match code {
            0 => {
                let s = if v >= Version::R2007 {
                    let n = usize::from(r.rs()?);
                    let mut units = Vec::with_capacity(n.min(1024));
                    for _ in 0..n {
                        units.push(r.rs()?);
                    }
                    String::from_utf16_lossy(&units)
                } else {
                    let n = usize::from(r.rc()?);
                    r.rs()?;
                    crate::bits::latin1(&r.bytes(n)?)
                };
                g.s(1000, s);
            }
            2 => {
                let close = r.rc()? != 0;
                g.s(1002, if close { "}" } else { "{" });
            }
            3 | 5 => {
                let b = r.bytes(8)?;
                let b = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
                if code == 3 {
                    g.n(1003, u64::from_le_bytes(b));
                } else {
                    // An entity handle is stored with its most significant
                    // byte first: a dynamic block's representation names
                    // its block (`AcDbBlockRepBTag`) as 00 .. 01 27 for
                    // the handle 127 (mitcad#4755).
                    g.h(1005, u64::from_be_bytes(b));
                }
            }
            4 => {
                let n = usize::from(r.rc()?);
                g.s(1004, hex(&r.bytes(n)?));
            }
            10..=13 => {
                let p = r.rd3()?;
                g.p3(1000 + i32::from(code), p);
            }
            40..=42 => {
                let x = r.rd()?;
                g.r(1000 + i32::from(code), x);
            }
            70 => {
                let x = r.rs()? as i16;
                g.i(1070, i64::from(x));
            }
            71 => {
                let x = r.rl()? as i32;
                g.i(1071, i64::from(x));
            }
            _ => {
                return Err(DwgError::Corrupt(format!(
                    "extended data of the code {code}"
                )));
            }
        }
    }
    Ok(())
}

/// Bytes as upper-case hexadecimal (DXF's binary groups).
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(DIGITS[usize::from(b >> 4)]));
        s.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    s
}

/// Binary data as DXF's chunks (`code`, at most 127 bytes each).
pub(crate) fn binary(g: &mut G, code: i32, bytes: &[u8]) {
    for chunk in bytes.chunks(127) {
        g.s(code, hex(chunk));
    }
}

/// An object kept as it is stored (mitcad#4752: proxies and objects the
/// converter does not decode), so that a writer can put it back: an
/// application group `{MITCAD_DWG` with its type (70), its handle
/// stream's size in bits (90, R2010 on) and its bytes from its type on
/// (310 chunks).
pub(crate) fn raw_group(o: &Obj, g: &mut G) {
    g.s(102, "{MITCAD_DWG");
    g.i(70, i64::from(o.type_code));
    if let Some(bits) = o.handle_bits {
        g.i(90, bits as i64);
    }
    binary(g, 310, o.raw);
    g.s(102, "}");
}

/// CMC: a colour index, and from R2004 on the colour's value with its
/// method in the high byte, its flags and the names they announce.
pub(crate) fn cmc(o: &mut Obj) -> Result<(i16, Option<u32>), DwgError> {
    let index = o.data.bs()?;
    if o.v < Version::R2004 {
        return Ok((index, None));
    }
    let value = o.data.bl()? as u32;
    let flags = o.data.rc()?;
    if flags & 1 != 0 {
        o.text()?;
    }
    if flags & 2 != 0 {
        o.text()?;
    }
    Ok(color_of_value(index, value))
}

/// A colour of R2004 on from its index and its value: drawings leave the
/// index 0 and give the colour in the value alone (mitcad#4877), its
/// method in the high byte: 0xC0 by layer, 0xC1 by block, 0xC2 a true
/// colour (its index, when the file gives none, the nearest one, as DXF
/// has it beside the true colour), 0xC3 an index. A value of another
/// method leaves the index as it is.
pub(crate) fn color_of_value(index: i16, value: u32) -> (i16, Option<u32>) {
    match value >> 24 {
        0xC0 => (256, None),
        0xC1 => (0, None),
        0xC2 if index == 0 => (crate::objects::nearest_aci(value), Some(value)),
        0xC2 => (index, Some(value)),
        0xC3 => ((value & 0xff) as i16, None),
        _ => (index, None),
    }
}

/// A colour as DXF's groups: the index (`code`) and, for 62 and 63, the
/// RGB value (420, 421).
pub(crate) fn color_groups(g: &mut G, code: i32, color: (i16, Option<u32>)) {
    g.i(code, i64::from(color.0));
    if let Some(rgb) = color.1.filter(|_| matches!(code, 62 | 63)) {
        g.i(code + 358, i64::from(rgb & 0xff_ffff));
    }
}
