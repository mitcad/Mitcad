// SPDX-License-Identifier: MIT
//! Regions (the specification's 20.4.41, mitcad#4877) as DXF's groups.
//! A body in the text form (version 1, in the entity) is DXF's lines
//! (`AcDbModelerGeometry`, 70, the lines in groups 1, a long string's rest in 3,
//! [`crate::solid::dxf_lines`]). A body in the binary form, in the entity
//! or from R2013 on in the data storage ([`crate::datastore`]), goes as
//! DXF keeps one: a record of the data section (`ACDSDATA`) with the
//! region's handle, the region's groups naming the body's revision (290,
//! 2). A region without a body, and one of the binary form whose
//! wireframe leaves the drawing's plane, are left to the 3D import (its
//! body in the data storage stays there for [`super::carried`]).
//!
//! After the body: the wireframe (a point, the isolines' count, the
//! wires), the silhouettes per viewport, a second empty bit, a count
//! (R2007 on) and the body's revision (R2013 on). The wires tell whether
//! the region lies in a plane parallel to the drawing's.

use crate::objects::BrepData;
use crate::{DwgError, Version};

use super::entities::count;
use super::frame::Obj;
use super::{Cx, Item};

/// How far apart the heights of a flat region's wires may be (the
/// modeller's own noise).
const FLAT: f64 = 1e-6;

/// Decodes a region into its item: true when its body reads as 2D
/// content's, false (the reader where it was) otherwise.
pub(super) fn region(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<bool, DwgError> {
    let at = o.data.position();
    let stored = item.common.as_ref().is_some_and(|c| c.stored_body);
    let body = if stored {
        // No empty bit: the wireframe follows the common data.
        match cx.stored.remove(&item.handle) {
            Some(body) => BrepData::Binary(body),
            None => BrepData::Empty,
        }
    } else {
        crate::objects::brep_body(&mut o.data)?
    };
    let g = &mut item.body;
    match body {
        BrepData::Text(text) => {
            g.s(100, "AcDbModelerGeometry");
            g.i(70, 1);
            for (code, line) in crate::solid::dxf_lines(&crate::solid::unmask(&text)) {
                g.s(code, line);
            }
            Ok(true)
        }
        BrepData::Binary(body) => {
            // What follows only tells the plane and the revision: where it
            // does not read, the region goes with its body alone.
            let end = trailer(o).unwrap_or_default();
            let first = end.heights.first().copied().unwrap_or(0.0);
            if end.heights.iter().any(|z| (z - first).abs() > FLAT) {
                o.data.set_position(at);
                if stored {
                    cx.stored.insert(item.handle, body);
                }
                return Ok(false);
            }
            g.s(100, "AcDbModelerGeometry");
            g.i(290, 0);
            g.s(
                2,
                end.revision
                    .unwrap_or_else(|| "{00000000-0000-0000-0000-000000000000}".to_string()),
            );
            cx.bodies.insert(item.handle, body);
            Ok(true)
        }
        BrepData::Empty | BrepData::Unreadable(_) => {
            o.data.set_position(at);
            Ok(false)
        }
    }
}

/// What follows a region's body.
#[derive(Default)]
struct Trailer {
    /// The heights of its wires' points.
    heights: Vec<f64>,
    /// Its body's revision (R2013 on), as DXF has it.
    revision: Option<String>,
}

fn trailer(o: &mut Obj) -> Result<Trailer, DwgError> {
    let mut out = Trailer::default();
    if o.data.bit()? {
        if o.data.bit()? {
            o.data.bd3()?;
        }
        o.data.bl()?;
        if o.data.bit()? {
            wires(o, &mut out.heights)?;
        }
        let silhouettes = o.data.bl()?;
        for _ in 0..count(o, silhouettes, 8)? {
            // The viewport, its target, direction and up, its projection.
            o.data.bl()?;
            for _ in 0..3 {
                o.data.bd3()?;
            }
            o.data.bit()?;
            wires(o, &mut Vec::new())?;
        }
    }
    o.data.bit()?;
    if o.v >= Version::R2007 {
        o.data.bl()?;
    }
    if o.v >= Version::R2013 && o.data.bit()? {
        let a = o.data.bl()? as u32;
        let (b, c) = (o.data.bs()? as u16, o.data.bs()? as u16);
        let mut rest = 0u64;
        for _ in 0..8 {
            rest = rest << 8 | u64::from(o.data.rc()?);
        }
        out.revision = Some(format!(
            "{{{a:08X}-{b:04X}-{c:04X}-{:04X}-{:012X}}}",
            rest >> 48,
            rest & 0xffff_ffff_ffff
        ));
    }
    Ok(out)
}

/// A list of wires: each its type, selection marker, color, isoline and
/// points, and a placement (its axes, origin and scale, and three flags)
/// or none. The points' heights go to `heights`.
fn wires(o: &mut Obj, heights: &mut Vec<f64>) -> Result<(), DwgError> {
    let n = o.data.bl()?;
    for _ in 0..count(o, n, 8)? {
        o.data.rc()?;
        o.data.bl()?;
        o.data.bs()?;
        o.data.bl()?;
        let n = o.data.bl()?;
        let mut points = Vec::new();
        for _ in 0..count(o, n, 6)? {
            points.push(o.data.bd3()?);
        }
        if !o.data.bit()? {
            heights.extend(points.iter().map(|p| p[2]));
            continue;
        }
        let axes = [o.data.bd3()?, o.data.bd3()?, o.data.bd3()?];
        let origin = o.data.bd3()?;
        let scale = o.data.bd()?;
        for _ in 0..3 {
            o.data.bit()?;
        }
        heights.extend(points.iter().map(|p| {
            let turned = p[0] * axes[0][2] + p[1] * axes[1][2] + p[2] * axes[2][2];
            turned * scale + origin[2]
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::ObjectWriter;

    /// What follows a region's body, with one wire of two points: their
    /// heights (a wire's placement applied) and the body's revision.
    #[test]
    fn the_wires_heights_tell_a_region_s_plane() {
        // The wire as it is, turned about X by a quarter (its Y up), and
        // moved up by 7.
        let turned = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
        let level = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for (placement, want) in [
            (None, [2.0, 2.0]),
            (Some((turned, 0.0)), [0.0, 5.0]),
            (Some((level, 7.0)), [9.0, 9.0]),
        ] {
            let mut w = ObjectWriter::new(Version::R2018, 0x2A, 0x32, false);
            let d = &mut w.data;
            // A wireframe without a point, one wire.
            d.bit(true).bit(false).bl(-1).bit(true).bl(1);
            d.rc(0).bl(0).bs(256).bl(0).bl(2);
            d.bd3([1.0, 0.0, 2.0]).bd3([1.0, 5.0, 2.0]);
            d.bit(placement.is_some());
            if let Some((axes, up)) = placement {
                for axis in axes {
                    d.bd3(axis);
                }
                d.bd3([0.0, 0.0, up]).bd(1.0);
                d.bit(false).bit(false).bit(false);
            }
            // No silhouettes, the second empty bit, the count, the revision.
            d.bl(0).bit(true).bl(0);
            d.bit(true).bl(0x0123_4567).bs(0x89).bs(0x0a);
            d.bytes(&[1, 2, 3, 4, 5, 6, 7, 8]);
            let bytes = w.finish(false);
            let mut o = super::super::frame::read(&bytes, 0, Version::R2018, &[]).unwrap();
            let end = trailer(&mut o).unwrap();
            assert_eq!(end.heights, want);
            assert_eq!(
                end.revision.as_deref(),
                Some("{01234567-0089-000A-0102-030405060708}")
            );
        }
    }
}
