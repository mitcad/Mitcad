// SPDX-License-Identifier: MIT
//! Regions (mitcad#4877) in the layout the reader's `to_dxf/region.rs`
//! reads: the modeler data's text form from DXF's lines (groups 1 and 3,
//! [`crate::solid::from_dxf_lines`]) in the entity, in every version (the
//! text form, version 1, masked in blocks), then no wireframe and the
//! fields after it as the drawings read have them: the second empty bit
//! set, from R2007 a count of 0, from R2013 no revision and its end
//! marker. A region of R2013 on keeps its record in DXF's data section,
//! not among its groups: one without lines is left out.

use crate::Version;
use crate::fixture::ObjectWriter;

use super::Gs;

/// The modeler data's text form of a region's groups, unmasked; None
/// without lines.
pub(super) fn text(g: Gs) -> Option<Vec<u8>> {
    crate::solid::from_dxf_lines(g.0.iter().map(|(code, value)| (*code, value.as_str())))
}

/// Writes a region's own data: its record's text form (`text`, unmasked).
pub(super) fn write(w: &mut ObjectWriter, text: &[u8]) {
    let v = w.v;
    let masked = crate::solid::mask(text);
    let d = &mut w.data;
    // Not empty, the bit after it as text records have it, version 1.
    d.bit(false).bit(true).bs(1);
    for block in masked.chunks(4096) {
        d.bl(block.len() as i32).bytes(block);
    }
    d.bl(0);
    // No wireframe; the second empty bit.
    d.bit(false).bit(true);
    if v >= Version::R2007 {
        d.bl(0);
    }
    if v >= Version::R2013 {
        d.bit(false).bl(0);
    }
}
