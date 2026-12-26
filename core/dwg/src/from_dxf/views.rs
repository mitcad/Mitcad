// SPDX-License-Identifier: MIT
//! The view table's entries (named views of the model space and of a
//! paper space) and the viewport table's (the active viewport, each tile
//! of a tiled configuration, every named configuration) from the groups
//! of DXF's `VIEW` and `VPORT` records (mitcad#4877), each field where
//! [`crate::to_dxf`]'s `views` reads it, a group that is not there taken
//! as a new drawing has it.

use std::collections::HashSet;

use crate::Version;
use crate::bits::BitWriter;
use crate::fixture::ObjectWriter;

use super::Gs;
use super::common::{cmc, color_of};
use super::tables::head;

/// A view's mode (DXF's 71) as its four bits: perspective, front clip,
/// back clip, and the front clip at the eye (the opposite of bit 16).
fn view_mode(d: &mut BitWriter, mode: i64) {
    d.bit(mode & 1 != 0)
        .bit(mode & 2 != 0)
        .bit(mode & 4 != 0)
        .bit(mode & 16 == 0);
}

/// The handle of an object a view names (its background, visual style,
/// sun or live section) when it is among those a view may name, else none.
fn named(g: Gs, code: i32, objects: &HashSet<u64>) -> u64 {
    Some(g.h(code)).filter(|h| objects.contains(h)).unwrap_or(0)
}

/// The lighting of R2007 on: the default lights on, their type, the
/// brightness, the contrast and the ambient color.
fn lighting(w: &mut ObjectWriter, g: Gs) {
    w.data
        .bit(g.id(292, 1) != 0)
        .rc(g.id(282, 1) as u8)
        .bd(g.fd(141, 0.0))
        .bd(g.fd(142, 0.0));
    let (index, rgb) = color_of(g, 63, 250);
    cmc(w, index, rgb);
}

/// A named view: its size and center, target, direction, twist, lens,
/// clipping and mode, whether it is a paper space's (70's bit 1), its
/// render mode, lighting (R2007 on), coordinate system (72) and whether
/// its camera plots (73, R2007 on).
pub(super) fn view(w: &mut ObjectWriter, all: Gs, name: &str, objects: &HashSet<u64>) {
    let v = w.v;
    let g = all.sub("AcDbViewTableRecord");
    let g = if g.0.is_empty() { all } else { g };
    let flags = g.id(70, 0);
    head(w, name, flags);
    let d = &mut w.data;
    d.bd(g.fd(40, 1.0)).bd(g.fd(41, 1.0));
    d.rd(g.fd(10, 0.0)).rd(g.fd(20, 0.0));
    d.bd3(g.p3(12)).bd3(g.p3_or(11, [0.0, 0.0, 1.0]));
    d.bd(g.deg(50))
        .bd(g.fd(42, 50.0))
        .bd(g.fd(43, 0.0))
        .bd(g.fd(44, 0.0));
    view_mode(d, g.id(71, 0));
    d.rc(g.id(281, 0) as u8);
    if v >= Version::R2007 {
        lighting(w, g);
    }
    let associated = g.id(72, 0) != 0;
    let d = &mut w.data;
    d.bit(flags & 1 != 0).bit(associated);
    if associated {
        d.bd3(g.p3(110))
            .bd3(g.p3_or(111, [1.0, 0.0, 0.0]))
            .bd3(g.p3_or(112, [0.0, 1.0, 0.0]))
            .bd(g.fd(146, 0.0))
            .bs(g.id(79, 0) as i16);
    }
    if v >= Version::R2007 {
        w.data.bit(g.id(73, 0) != 0);
    }
    // The external reference's block; the background, visual style and
    // sun; the base and the named UCS; the live section.
    w.h(5, 0);
    if v >= Version::R2007 {
        w.h(4, named(g, 332, objects));
        w.h(5, named(g, 348, objects));
        w.h(3, named(g, 361, objects));
    }
    if associated {
        w.h(5, g.h(346));
        w.h(5, g.h(345));
    }
    if v >= Version::R2007 {
        w.h(4, named(g, 334, objects));
    }
}

/// A viewport table's entry, its view as the groups give it (with the
/// fields of R2007 on): the active viewport, a tile of a tiled
/// configuration or a named configuration's.
pub(super) fn vport(w: &mut ObjectWriter, all: Gs, name: &str, objects: &HashSet<u64>) {
    let g = all.sub("AcDbViewportTableRecord");
    let g = if g.0.is_empty() { all } else { g };
    head(w, name, g.id(70, 0));
    let height = g.fd(40, 1.0);
    let d = &mut w.data;
    d.bd(height).bd(g.fd(41, 1.0) * height);
    d.rd(g.fd(12, 0.0)).rd(g.fd(22, 0.0));
    d.bd3(g.p3(17)).bd3(g.p3_or(16, [0.0, 0.0, 1.0]));
    d.bd(g.deg(51))
        .bd(g.fd(42, 50.0))
        .bd(g.fd(43, 0.0))
        .bd(g.fd(44, 0.0));
    let mode = g.id(71, 0);
    view_mode(d, mode);
    d.rc(g.id(281, 0) as u8);
    if w.v >= Version::R2007 {
        lighting(w, g);
    }
    let d = &mut w.data;
    d.rd(g.fd(10, 0.0))
        .rd(g.fd(20, 0.0))
        .rd(g.fd(11, 1.0))
        .rd(g.fd(21, 1.0));
    d.bit(mode & 8 != 0)
        .bs(g.id(72, 1000) as i16)
        .bit(g.id(73, 1) != 0);
    let icon = g.id(74, 3);
    d.bit(icon & 1 != 0).bit(icon & 2 != 0);
    d.bit(g.id(76, 0) != 0)
        .rd(g.fd(15, 10.0))
        .rd(g.fd(25, 10.0));
    d.bit(g.id(75, 0) != 0)
        .bit(g.id(77, 0) != 0)
        .bs(g.id(78, 0) as i16)
        .bd(g.deg(50));
    d.rd(g.fd(13, 0.0))
        .rd(g.fd(23, 0.0))
        .rd(g.fd(14, 10.0))
        .rd(g.fd(24, 10.0));
    d.bit(false).bit(g.id(65, 1) != 0);
    d.bd3(g.p3(110))
        .bd3(g.p3_or(111, [1.0, 0.0, 0.0]))
        .bd3(g.p3_or(112, [0.0, 1.0, 0.0]));
    d.bd(g.fd(146, 0.0)).bs(g.id(79, 0) as i16);
    if w.v >= Version::R2007 {
        // The grid's flags and major lines.
        w.data.bs(g.id(60, 7) as i16).bs(g.id(61, 5) as i16);
    }
    // The external reference's block; the background, visual style and
    // sun; the named and the base UCS.
    w.h(5, 0);
    if w.v >= Version::R2007 {
        w.h(4, named(g, 332, objects));
        w.h(5, named(g, 348, objects));
        w.h(3, named(g, 361, objects));
    }
    w.h(5, g.h(345));
    w.h(5, g.h(346));
}
