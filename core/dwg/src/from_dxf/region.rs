// SPDX-License-Identifier: MIT
//! Regions (mitcad#4877) in the layout the reader's `to_dxf/region.rs`
//! reads. Up to R2010 the entity holds the body's text form, from DXF's
//! lines (groups 1 and 3, [`crate::solid::from_dxf_lines`]), version 1,
//! masked in blocks, its spaces and its lines' ends (a carriage return and
//! a line feed) as the specification's example has them
//! ([`crate::solid::stored_text`]; mitcad#6601). From R2013 on the body is
//! the binary form in the file's data storage ([`crate::datastore`]), from DXF's data section,
//! named there by the region's handle: the entity's common data says so
//! ([`stored`]) and its own has no body, only the revision the body has
//! (the id of DXF's group 2). Both end alike, as the regions and solids
//! of the format's own drawings do: a wireframe of no lines (a reader
//! makes its own from the body), no silhouettes, the second empty bit
//! set, and from R2007 on a count of 0. A region without a body of the
//! version's form is left out.

use crate::Version;
use crate::fixture::ObjectWriter;

use super::{Cx, Gs};

/// Why a region is left out.
pub(super) const WITHOUT_BODY: &str = "a region without its body in the form of this version";

/// Whether the region of a handle has its body in the data storage of
/// the file.
pub(super) fn stored(cx: &Cx, handle: u64) -> bool {
    cx.v >= Version::R2013 && cx.bodies.contains_key(&handle)
}

/// Whether a region has a body to write.
pub(super) fn has_body(cx: &Cx, handle: u64, g: Gs) -> bool {
    if cx.v >= Version::R2013 {
        stored(cx, handle)
    } else {
        g.has(1)
    }
}

/// The body's text form of a region's groups, unmasked; None without
/// lines.
fn text(g: Gs) -> Option<Vec<u8>> {
    crate::solid::from_dxf_lines(g.0.iter().map(|(code, value)| (*code, value.as_str())))
}

/// The parts of a revision's id as DXF has it (`{8-4-4-4-12}` hexadecimal
/// digits): a long, two shorts and eight bytes; zeros when it does not
/// read.
fn revision(id: &str) -> (u32, u16, u16, [u8; 8]) {
    let digits: String = id.chars().filter(char::is_ascii_hexdigit).collect();
    let Ok(n) = u128::from_str_radix(&digits, 16) else {
        return (0, 0, 0, [0; 8]);
    };
    (
        (n >> 96) as u32,
        (n >> 80) as u16,
        (n >> 64) as u16,
        (n as u64).to_be_bytes(),
    )
}

/// Writes a region's own data, and its body into the data storage from
/// R2013 on: false, with nothing written, without a body of the
/// version's form.
pub(super) fn write(cx: &mut Cx, w: &mut ObjectWriter, g: Gs) -> bool {
    let v = w.v;
    if v >= Version::R2013 {
        let Some(body) = cx.bodies.remove(&w.handle) else {
            return false;
        };
        cx.bodies_out.insert(w.handle, body);
    } else {
        let Some(text) = text(g) else {
            return false;
        };
        let masked = crate::solid::stored_text(&text);
        // Not empty, the bit after it as text records have it, version 1.
        w.data.bit(false).bit(true).bs(1);
        for block in masked.chunks(4096) {
            w.data.bl(block.len() as i32).bytes(block);
        }
        w.data.bl(0);
    }
    // The wireframe: no point, no count of isolines, no lines; no
    // silhouettes; the second empty bit.
    let d = &mut w.data;
    d.bit(true).bit(false).bl(-1).bit(false).bl(0).bit(true);
    if v >= Version::R2007 {
        d.bl(0);
    }
    if v >= Version::R2013 {
        let (a, b, c, rest) = revision(&g.text(2));
        d.bit(true).bl(a as i32).bs(b as i16).bs(c as i16);
        d.bytes(&rest).bl(0);
    }
    true
}
