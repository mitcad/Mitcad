// SPDX-License-Identifier: MIT
//! Annotative context data (mitcad#4877) as DXF's groups: the
//! representation of a text, a multiline text, an aligned or radial
//! dimension, a block reference and a hatch at one annotation scale
//! (`AcDbObjectContextData`, `AcDbAnnotScaleObjectContextData` and the
//! kind's own part). The layouts are those of the R2018 drawings among the
//! test files (every object of these kinds there read to its data's end);
//! the block reference's (none there) is the format's as documented. The
//! groups are those the drafting crate writes for a representation
//! (its `dxf/write/annotative.rs`: angles of texts and block references
//! in radians, a hatch's pattern angles in degrees), with the
//! dimension's flags and point besides. Multileaders' context data are
//! [`super::mleader`]'s; other kinds are kept as stored.

use crate::DwgError;

use super::G;
use super::entities::count;
use super::frame::Obj;

pub(crate) const TEXT: &str = "ACDB_TEXTOBJECTCONTEXTDATA_CLASS";
pub(crate) const MTEXT: &str = "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS";
pub(crate) const ALDIM: &str = "ACDB_ALDIMOBJECTCONTEXTDATA_CLASS";
pub(crate) const RADIM: &str = "ACDB_RADIMOBJECTCONTEXTDATA_CLASS";
pub(crate) const BLKREF: &str = "ACDB_BLKREFOBJECTCONTEXTDATA_CLASS";
pub(crate) const HATCH: &str = "ACDB_HATCHSCALECONTEXTDATA_CLASS";

/// The kinds decoded (and written by [`crate::from_dxf`]) with their
/// classes' C++ names.
pub(crate) const KINDS: [(&str, &str); 6] = [
    (TEXT, "AcDbTextObjectContextData"),
    (MTEXT, "AcDbMTextObjectContextData"),
    (ALDIM, "AcDbAlignedDimensionObjectContextData"),
    (RADIM, "AcDbRadialDimensionObjectContextData"),
    (BLKREF, "AcDbBlkRefObjectContextData"),
    (HATCH, "AcDbHatchScaleContextData"),
];

/// The bits after a hatch's pattern lines: the same in every hatch's
/// context data of the drawings read; one with others is kept as stored.
pub(crate) const HATCH_TAIL: [bool; 10] = [
    false, true, false, true, true, false, true, false, true, false,
];

/// The dimension's subclass after `AcDbDimensionObjectContextData`.
pub(crate) fn dimension_subclass(kind: &str) -> &'static str {
    if kind == RADIM {
        "AcDbRadialDimensionObjectContextData"
    } else {
        "AcDbAlignedDimensionObjectContextData"
    }
}

/// Whether an object's kind is decoded here.
pub(super) fn decodes(kind: &str) -> bool {
    KINDS.iter().any(|(k, _)| *k == kind)
}

/// Decodes a context data object, to its data's end (else it is kept as
/// stored).
pub(super) fn convert(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let kind = o.type_name.clone();
    let version = o.data.bs()?;
    let default = o.data.bit()?;
    let scale = o.h()?;
    g.s(100, "AcDbObjectContextData");
    g.i(70, i64::from(version));
    g.i(290, i64::from(default));
    g.s(100, "AcDbAnnotScaleObjectContextData");
    g.h(340, scale);
    match kind.as_str() {
        TEXT => {
            let d = &mut o.data;
            let halign = d.bs()?;
            let rotation = d.bd()?;
            let at = d.rd2()?;
            let align = d.rd2()?;
            g.s(100, "AcDbTextObjectContextData");
            g.i(70, i64::from(halign));
            g.r(50, rotation);
            g.p2(10, at);
            g.p2(11, align);
        }
        MTEXT => {
            let d = &mut o.data;
            let attachment = d.bl()?;
            let direction = d.bd3()?;
            let at = d.bd3()?;
            let sizes = [d.bd()?, d.bd()?, d.bd()?, d.bd()?];
            let columns = d.bl()?;
            if columns != 0 {
                return Err(DwgError::Unsupported(format!(
                    "multiline text context data with columns of type {columns}"
                )));
            }
            g.s(100, "AcDbMTextObjectContextData");
            g.i(70, i64::from(attachment));
            g.p3(10, direction);
            // Its place twice, as the drafting crate writes it (a strict
            // reader wants the 12).
            g.p3(11, at);
            g.p3(12, at);
            for (code, size) in (40..).zip(sizes) {
                g.r(code, size);
            }
            g.i(71, 0);
        }
        ALDIM | RADIM => {
            let d = &mut o.data;
            let text_at = d.rd2()?;
            let default_place = d.bit()?;
            let rotation = d.bd()?;
            let mut flags = [false; 6];
            for f in &mut flags {
                *f = d.bit()?;
            }
            let override_code = d.rc()?;
            let arrows = [d.bit()?, d.bit()?, d.bit()?];
            let point = d.bd3()?;
            let block = o.h()?;
            g.s(100, "AcDbDimensionObjectContextData");
            g.n(2, block);
            g.p2(10, text_at);
            g.i(293, i64::from(flags[0]));
            g.i(294, i64::from(default_place));
            g.r(140, rotation);
            for (code, f) in [298, 291, 70, 292, 71].into_iter().zip(&flags[1..]) {
                g.i(code, i64::from(*f));
            }
            g.i(280, i64::from(override_code));
            for (code, a) in (295..).zip(arrows) {
                g.i(code, i64::from(a));
            }
            g.s(100, dimension_subclass(&kind));
            g.p3(11, point);
        }
        BLKREF => {
            let d = &mut o.data;
            let rotation = d.bd()?;
            let at = d.bd3()?;
            let scale = d.bd3()?;
            g.s(100, "AcDbBlkrefObjectContextData");
            g.r(50, rotation);
            g.p3(10, at);
            for (code, s) in (41..).zip(scale) {
                g.r(code, s);
            }
        }
        HATCH => {
            let n = o.data.bl()?;
            let n = count(o, n, 8)?;
            g.s(100, "AcDbHatchObjectContextData");
            g.i(78, n as i64);
            for _ in 0..n {
                let d = &mut o.data;
                let angle = d.bd()?;
                let base = d.bd2()?;
                let offset = d.bd2()?;
                let dashes = d.bs()?;
                let dashes = count(o, i32::from(dashes), 2)?;
                g.deg(53, angle);
                g.r(43, base[0]);
                g.r(44, base[1]);
                g.r(45, offset[0]);
                g.r(46, offset[1]);
                g.i(79, dashes as i64);
                for _ in 0..dashes {
                    let x = o.data.bd()?;
                    g.r(49, x);
                }
            }
            for want in HATCH_TAIL {
                if o.data.bit()? != want {
                    return Err(DwgError::Unsupported(
                        "a hatch's context data of a layout not known".to_string(),
                    ));
                }
            }
        }
        _ => {
            return Err(DwgError::Unsupported(format!("the object {kind}")));
        }
    }
    o.at_data_end()
}
