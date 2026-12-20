// SPDX-License-Identifier: MIT
//! An object kept as stored, in a file of another version than the one
//! its bytes are of (mitcad#4877): its bytes do not fit the file, so it
//! goes as a proxy object (`ACAD_PROXY_OBJECT`, type 499) of its class
//! with its common data (handle, owner, reactors, extension dictionary,
//! extended data) and no data or handles of its own, as the drafting
//! crate writes such an object in DXF (`dxf/write/kept_objects.rs`, which
//! a strict reader takes): the object keeps its place among the objects
//! that name it. Its class (DXF 91) is the proxy's own when it is one
//! of the file's classes, else its kind's class now; an object of
//! neither (a fixed type's) is left out.

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::{object_common, xdata};
use super::{Cx, Rec};

/// The proxy object's type.
const PROXY_OBJECT: u16 = 0x1F3;

/// The class number of a kept object's proxy: a class of the file (from
/// 500); none for an object of a fixed type.
fn class_of(cx: &Cx, rec: &Rec) -> Option<u16> {
    let listed = |n: i64| -> Option<u16> {
        let n = u16::try_from(n).ok()?;
        cx.classes.iter().any(|c| c.number == n).then_some(n)
    };
    if let Some(n) = rec.g().sub("AcDbProxyObject").i(91).and_then(listed) {
        return Some(n);
    }
    if rec.kind.starts_with("ACAD_PROXY_") {
        return None;
    }
    cx.type_code(&rec.kind).filter(|n| *n >= 500)
}

/// Writes a kept object of another version as a proxy object: true when
/// written (its class known).
pub(super) fn object(cx: &mut Cx, rec: &Rec, handle: u64) -> bool {
    let Some(class) = class_of(cx, rec) else {
        return false;
    };
    let v = cx.v;
    let mut w = ObjectWriter::new(v, PROXY_OBJECT, handle, false);
    object_common(&mut w, rec, rec.owner);
    xdata(&mut w, rec, cx);
    w.data.bl(i32::from(class));
    // The drawing format of its data: none (it has none), as in DXF.
    if v >= Version::R2018 {
        w.data.bl(0).bl(0);
    } else {
        w.data.bl(0);
    }
    // Its data is not of DXF's form.
    w.data.bit(false);
    cx.put(w);
    true
}
