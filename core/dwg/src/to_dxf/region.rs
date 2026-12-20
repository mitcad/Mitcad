// SPDX-License-Identifier: MIT
//! Regions (the specification's 20.4.41, mitcad#4877) as DXF's groups:
//! the modeler data's text form (a drawing's B-rep record of version 1,
//! in the entity) as DXF's lines (`AcDbModelerGeometry`, 70, the lines
//! in groups 1 and 3, [`crate::solid::dxf_lines`]). A region whose record
//! is in the binary form (in the entity, or from R2013 on in the data
//! storage) has no place in DXF's groups here: it is left to the 3D
//! import as before.

use crate::DwgError;

use super::Item;
use super::entities::count;
use super::frame::Obj;

/// Decodes a region into its item: true when its record is in the text
/// form, false (the reader where it was) otherwise. Its wireframe and
/// silhouettes after the record are not read: DXF has no place for them.
pub(super) fn region(o: &mut Obj, item: &mut Item) -> Result<bool, DwgError> {
    let at = o.data.position();
    let empty = o.data.bit()?;
    if empty {
        o.data.set_position(at);
        return Ok(false);
    }
    o.data.bit()?;
    if o.data.bs()? != 1 {
        o.data.set_position(at);
        return Ok(false);
    }
    let mut text = Vec::new();
    loop {
        let n = o.data.bl()?;
        if n <= 0 {
            break;
        }
        let n = count(o, n, 8)?;
        text.extend(o.data.bytes(n)?);
    }
    let text = crate::solid::unmask(&text);
    let g = &mut item.body;
    g.s(100, "AcDbModelerGeometry");
    g.i(70, 1);
    for (code, line) in crate::solid::dxf_lines(&text) {
        g.s(code, line);
    }
    Ok(true)
}
