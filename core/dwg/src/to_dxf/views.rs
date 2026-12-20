// SPDX-License-Identifier: MIT
//! The view table's entries (the specification's VIEW, type 0x3D: named
//! views of the model space and of a paper space) and the viewport
//! table's (VPORT, type 0x41: the active viewport, each tile of the model
//! space's tiled configuration, every named configuration) as the groups
//! of DXF's `VIEW` and `VPORT` records (mitcad#4877), each field to the
//! group DXF gives it. MitCad models neither: the drafting crate keeps
//! them as the file has them, and its writers write them back.

use crate::{DwgError, Version};

use super::G;
use super::frame::{Obj, cmc, color_groups};

/// A view's mode (four bits: perspective, front clip, back clip, and the
/// front clip at the eye as the opposite of DXF's bit 16) as DXF's 71.
fn view_mode(o: &mut Obj) -> Result<i64, DwgError> {
    let d = &mut o.data;
    let mut mode = 0;
    if d.bit()? {
        mode |= 1;
    }
    if d.bit()? {
        mode |= 2;
    }
    if d.bit()? {
        mode |= 4;
    }
    if !d.bit()? {
        mode |= 16;
    }
    Ok(mode)
}

/// The lighting of R2007 on: the default lights on, their type, the
/// brightness, the contrast and the ambient color.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lighting {
    on: bool,
    kind: u8,
    brightness: f64,
    contrast: f64,
    ambient: (i16, Option<u32>),
}

impl Lighting {
    fn read(o: &mut Obj) -> Result<Lighting, DwgError> {
        let d = &mut o.data;
        let on = d.bit()?;
        let kind = d.rc()?;
        let brightness = d.bd()?;
        let contrast = d.bd()?;
        let ambient = cmc(o)?;
        Ok(Lighting {
            on,
            kind,
            brightness,
            contrast,
            ambient,
        })
    }

    /// The defaults the writer takes for groups that are not there.
    fn is_default(&self) -> bool {
        self.on
            && self.kind == 1
            && self.brightness == 0.0
            && self.contrast == 0.0
            && self.ambient == (250, None)
    }

    fn groups(&self, g: &mut G) {
        g.i(292, i64::from(self.on));
        g.i(282, i64::from(self.kind));
        g.r(141, self.brightness);
        g.r(142, self.contrast);
        color_groups(g, 63, self.ambient);
    }
}

/// A handle's group, when there is one.
fn handle(g: &mut G, code: i32, h: u64) {
    if h != 0 {
        g.h(code, h);
    }
}

/// A named view: its size and center, the target and the direction it
/// looks from, its twist, lens and clipping, whether it is a paper
/// space's (DXF 70's bit 1), its render mode (R2000 on), its lighting and
/// whether its camera plots (R2007 on), and the coordinate system saved
/// with it (R2000 on, when it has one).
pub(super) fn view(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let height = d.bd()?;
    let width = d.bd()?;
    let center = d.rd2()?;
    let target = d.bd3()?;
    let direction = d.bd3()?;
    let twist = d.bd()?;
    let lens = d.bd()?;
    let front = d.bd()?;
    let back = d.bd()?;
    let mode = view_mode(o)?;
    let render = if v >= R2000 { Some(o.data.rc()?) } else { None };
    let lighting = if v >= R2007 {
        Some(Lighting::read(o)?)
    } else {
        None
    };
    let d = &mut o.data;
    let paper = d.bit()?;
    let mut associated = None;
    let mut ucs = None;
    if v >= R2000 {
        let with = d.bit()?;
        associated = Some(with);
        if with {
            ucs = Some((d.bd3()?, d.bd3()?, d.bd3()?, d.bd()?, d.bs()?));
        }
    }
    let plottable = if v >= R2007 {
        Some(o.data.bit()?)
    } else {
        None
    };
    // The handles: the external reference's block, then (R2007 on) the
    // background, visual style and sun, (with a coordinate system) the
    // base and the named UCS, (R2007 on) the live section.
    o.h()?;
    let (background, visual_style, sun) = if v >= R2007 {
        (o.h_or_none(), o.h_or_none(), o.h_or_none())
    } else {
        (0, 0, 0)
    };
    let (base, named) = if ucs.is_some() {
        (o.h_or_none(), o.h_or_none())
    } else {
        (0, 0)
    };
    let live_section = if v >= R2007 { o.h_or_none() } else { 0 };
    g.s(100, "AcDbViewTableRecord");
    g.s(2, name);
    g.i(70, if paper { flags | 1 } else { flags });
    g.r(40, height);
    g.p2(10, center);
    g.r(41, width);
    g.p3(11, direction);
    g.p3(12, target);
    g.r(42, lens);
    g.r(43, front);
    g.r(44, back);
    g.deg(50, twist);
    g.i(71, mode);
    if let Some(r) = render {
        g.i(281, i64::from(r));
    }
    if let Some(a) = associated {
        g.i(72, i64::from(a));
    }
    if let Some(p) = plottable {
        g.i(73, i64::from(p));
    }
    // DXF's view records carry no lighting groups of their own: the
    // viewport's are written only when they are not the defaults.
    if let Some(l) = lighting.filter(|l| !l.is_default()) {
        l.groups(g);
    }
    handle(g, 332, background);
    handle(g, 334, live_section);
    handle(g, 348, visual_style);
    handle(g, 361, sun);
    if let Some((origin, x, y, elevation, ortho)) = ucs {
        g.p3(110, origin);
        g.p3(111, x);
        g.p3(112, y);
        g.i(79, i64::from(ortho));
        g.r(146, elevation);
        handle(g, 345, named);
        handle(g, 346, base);
    }
    Ok(())
}

/// A viewport table's entry: the window it takes of the screen (lower
/// left and upper right), its view (center, height and aspect ratio,
/// target, direction, twist, lens, clipping, mode), its grid and snap,
/// the coordinate system icon, its render mode and coordinate system
/// (R2000 on), its lighting and the grid's flags and major lines (R2007
/// on).
pub(super) fn vport(o: &mut Obj, name: String, flags: i64, g: &mut G) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let height = d.bd()?;
    // The width: the aspect ratio times the height.
    let width = d.bd()?;
    let center = d.rd2()?;
    let target = d.bd3()?;
    let direction = d.bd3()?;
    let twist = d.bd()?;
    let lens = d.bd()?;
    let front = d.bd()?;
    let back = d.bd()?;
    let mut mode = view_mode(o)?;
    let render = if v >= R2000 { Some(o.data.rc()?) } else { None };
    let lighting = if v >= R2007 {
        Some(Lighting::read(o)?)
    } else {
        None
    };
    let d = &mut o.data;
    let lower = d.rd2()?;
    let upper = d.rd2()?;
    if d.bit()? {
        // UCSFOLLOW.
        mode |= 8;
    }
    let circle_zoom = d.bs()?;
    let fast_zoom = d.bit()?;
    let mut icon = 0;
    if d.bit()? {
        icon |= 1;
    }
    if d.bit()? {
        icon |= 2;
    }
    let grid_on = d.bit()?;
    let grid = d.rd2()?;
    let snap_on = d.bit()?;
    let snap_style = d.bit()?;
    let isopair = d.bs()?;
    let snap_angle = d.bd()?;
    let snap_base = d.rd2()?;
    let snap_spacing = d.rd2()?;
    let mut ucs = None;
    if v >= R2000 {
        // A bit the specification leaves unnamed, then whether the
        // viewport keeps its own coordinate system, and that system.
        d.bit()?;
        let per_viewport = d.bit()?;
        ucs = Some((per_viewport, d.bd3()?, d.bd3()?, d.bd3()?, d.bd()?, d.bs()?));
    }
    let grid_flags = if v >= R2007 {
        Some((o.data.bs()?, o.data.bs()?))
    } else {
        None
    };
    // The handles: the external reference's block, then (R2007 on) the
    // background, visual style and sun, (R2000 on) the named and the
    // base UCS.
    o.h()?;
    let (background, visual_style, sun) = if v >= R2007 {
        (o.h_or_none(), o.h_or_none(), o.h_or_none())
    } else {
        (0, 0, 0)
    };
    let (named, base) = if v >= R2000 {
        (o.h_or_none(), o.h_or_none())
    } else {
        (0, 0)
    };
    g.s(100, "AcDbViewportTableRecord");
    g.s(2, name);
    g.i(70, flags);
    g.p2(10, lower);
    g.p2(11, upper);
    g.p2(12, center);
    g.p2(13, snap_base);
    g.p2(14, snap_spacing);
    g.p2(15, grid);
    g.p3(16, direction);
    g.p3(17, target);
    g.r(40, height);
    g.r(41, if height != 0.0 { width / height } else { 1.0 });
    g.r(42, lens);
    g.r(43, front);
    g.r(44, back);
    g.deg(50, snap_angle);
    g.deg(51, twist);
    g.i(71, mode);
    g.i(72, i64::from(circle_zoom));
    g.i(73, i64::from(fast_zoom));
    g.i(74, icon);
    g.i(75, i64::from(snap_on));
    g.i(76, i64::from(grid_on));
    g.i(77, i64::from(snap_style));
    g.i(78, i64::from(isopair));
    if let Some(r) = render {
        g.i(281, i64::from(r));
    }
    if let Some((per_viewport, origin, x, y, elevation, ortho)) = ucs {
        g.i(65, i64::from(per_viewport));
        g.p3(110, origin);
        g.p3(111, x);
        g.p3(112, y);
        g.i(79, i64::from(ortho));
        g.r(146, elevation);
        handle(g, 345, named);
        handle(g, 346, base);
    }
    if let Some((flags, major)) = grid_flags {
        g.i(60, i64::from(flags));
        g.i(61, i64::from(major));
    }
    if let Some(l) = lighting {
        l.groups(g);
    }
    handle(g, 332, background);
    handle(g, 348, visual_style);
    handle(g, 361, sun);
    Ok(())
}
