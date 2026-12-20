// SPDX-License-Identifier: MIT
//! A drawing of every version from R2000 on with named views and a
//! viewport configuration (mitcad#4877), written with [`crate::fixture`]
//! as the specification lays the objects out, for the tests of
//! [`crate::to_dxf`]'s and [`crate::from_dxf`]'s views and viewports and
//! of the drafting crate's `.dwg` read and write.
//!
//! What it holds (handles in [`handles`]): layer `0`, the line type
//! `Continuous`, the text style `Standard`, the application `ACAD`, the
//! named UCS `Front` (its plane upright, along the X axis), a line in
//! model space, and
//! - the views `Plan` (of the model space, seen from above), `Title` (of
//!   the paper space, clipped in front and behind) and `Front iso`
//!   (looking from (1, -1, 1) at (10, 0, 0), twisted by 30 degrees, the
//!   UCS `Front` saved with it; from R2007 its own lighting and its
//!   camera plotted);
//! - the model space tiled in two (`*Active` left and right, the right one
//!   in perspective with a 35 mm lens, looking from (1, 1, 1) at (5, 5,
//!   0), twisted, in the UCS `Front`) and the named configuration
//!   `Single`.

use std::collections::BTreeMap;

use crate::Version;
use crate::fixture::{ObjectWriter, container};
use crate::header::HeaderVars;

/// The handles of the drawing's objects.
pub mod handles {
    pub const BLOCK_CONTROL: u64 = 1;
    pub const LAYER_CONTROL: u64 = 2;
    pub const STYLE_CONTROL: u64 = 3;
    pub const LTYPE_CONTROL: u64 = 4;
    pub const APPID_CONTROL: u64 = 5;
    pub const UCS_CONTROL: u64 = 6;
    pub const VIEW_CONTROL: u64 = 7;
    pub const VPORT_CONTROL: u64 = 8;
    pub const LAYER_0: u64 = 0x10;
    pub const STANDARD: u64 = 0x11;
    pub const CONTINUOUS: u64 = 0x12;
    pub const ACAD: u64 = 0x13;
    pub const UCS_FRONT: u64 = 0x14;
    /// The spaces' block records; their BLOCK and ENDBLK follow each.
    pub const MODEL: u64 = 0x18;
    pub const PAPER: u64 = 0x1B;
    pub const LINE: u64 = 0x20;
    pub const VIEW_PLAN: u64 = 0x30;
    pub const VIEW_TITLE: u64 = 0x31;
    pub const VIEW_FRONT: u64 = 0x32;
    /// The tiled configuration's two viewports and the named one's.
    pub const VPORT_LEFT: u64 = 0x38;
    pub const VPORT_RIGHT: u64 = 0x39;
    pub const VPORT_SINGLE: u64 = 0x3A;
    pub const ROOT: u64 = 0x40;
    pub const GROUPS: u64 = 0x41;
}

use handles::*;

/// CMC: a color by its index (from R2004 with no value and no names).
fn cmc(w: &mut ObjectWriter, index: i16) {
    w.data.bs(index);
    if w.v >= Version::R2004 {
        w.data.bl(0).rc(0);
    }
}

fn object_common(w: &mut ObjectWriter, owner: u64) {
    w.data.bl(0);
    if w.v >= Version::R2004 {
        w.data.bit(true);
    }
    if w.v >= Version::R2013 {
        w.data.bit(false);
    }
    w.h(4, owner);
    if w.v < Version::R2004 {
        w.h(3, 0);
    }
}

/// A table entry's name and flags.
fn entry(w: &mut ObjectWriter, name: &str) {
    w.text(name);
    w.data.bit(false);
    if w.v < Version::R2007 {
        w.data.bs(0);
    }
    w.data.bit(false);
}

/// The common data of an entity on layer `0`, by layer: in the model
/// space, or owned by `owner`.
fn entity_common(w: &mut ObjectWriter, owner: Option<u64>) {
    let v = w.v;
    w.data.bb(if owner.is_some() { 0 } else { 2 });
    w.data.bl(0);
    if v >= Version::R2004 {
        w.data.bit(true);
    }
    if v >= Version::R2013 {
        w.data.bit(false);
    }
    if v <= Version::R2000 {
        w.data.bit(true);
    }
    w.data.bs(256).bd(1.0).bb(0).bb(0);
    if v >= Version::R2007 {
        w.data.bb(0).rc(0);
    }
    if v >= Version::R2010 {
        w.data.bit(false).bit(false).bit(false);
    }
    w.data.bs(0).rc(29);
    if let Some(o) = owner {
        w.h(4, o);
    }
    if v < Version::R2004 {
        w.h(3, 0);
    }
    w.h(5, LAYER_0);
}

/// A table control with its entries.
fn control(v: Version, code: u16, handle: u64, entries: &[u64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, false);
    object_common(&mut w, 0);
    w.data.bl(entries.len() as i32);
    for e in entries {
        w.h(2, *e);
    }
    w.finish(false)
}

fn layer(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x33, LAYER_0, false);
    object_common(&mut w, LAYER_CONTROL);
    entry(&mut w, "0");
    // Plotted, line weight by default (index 31).
    w.data.bs(16 | (31 << 5));
    cmc(&mut w, 7);
    w.h(5, 0);
    w.h(5, 0);
    if v >= Version::R2007 {
        w.h(5, 0);
    }
    w.h(5, CONTINUOUS);
    w.finish(false)
}

fn style(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x35, STANDARD, false);
    object_common(&mut w, STYLE_CONTROL);
    entry(&mut w, "Standard");
    w.data
        .bit(false)
        .bit(false)
        .bd(0.0)
        .bd(1.0)
        .bd(0.0)
        .rc(0)
        .bd(2.5);
    w.text("arial.ttf");
    w.text("");
    w.h(5, 0);
    w.finish(false)
}

fn linetype(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x39, CONTINUOUS, false);
    object_common(&mut w, LTYPE_CONTROL);
    entry(&mut w, "Continuous");
    w.text("Solid line");
    w.data.bd(0.0).rc(b'A').rc(0);
    if v < Version::R2007 {
        w.data.bytes(&[0; 256]);
    }
    w.h(5, 0);
    w.finish(false)
}

fn appid(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x43, ACAD, false);
    object_common(&mut w, APPID_CONTROL);
    entry(&mut w, "ACAD");
    w.data.rc(0);
    w.h(5, 0);
    w.finish(false)
}

/// The named UCS `Front`: at (10, 0, 0), its X axis the drawing's, its Y
/// axis the drawing's Z.
fn ucs(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x3F, UCS_FRONT, false);
    object_common(&mut w, UCS_CONTROL);
    entry(&mut w, "Front");
    w.data
        .bd3([10.0, 0.0, 0.0])
        .bd3([1.0, 0.0, 0.0])
        .bd3([0.0, 0.0, 1.0]);
    w.data.bd(0.0).bs(0).bs(0);
    w.h(5, 0);
    w.h(5, 0);
    w.finish(false)
}

/// A block record with its BLOCK (`handle` + 1) and ENDBLK (`handle` + 2)
/// and the entities it owns.
fn block_record(v: Version, handle: u64, name: &str, entities: &[u64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x31, handle, false);
    object_common(&mut w, BLOCK_CONTROL);
    entry(&mut w, name);
    w.data
        .bit(false)
        .bit(false)
        .bit(false)
        .bit(false)
        .bit(false);
    if v >= Version::R2004 {
        w.data.bl(entities.len() as i32);
    }
    w.data.bd3([0.0; 3]);
    w.text("");
    w.data.rc(0);
    w.text("");
    w.data.bl(0);
    if v >= Version::R2007 {
        w.data.bs(4).bit(true).rc(0);
    }
    w.h(5, 0);
    w.h(3, handle + 1);
    if v >= Version::R2004 {
        for e in entities {
            w.h(4, *e);
        }
    } else {
        w.h(4, entities.first().copied().unwrap_or(0));
        w.h(4, entities.last().copied().unwrap_or(0));
    }
    w.h(3, handle + 2);
    w.h(5, 0);
    w.finish(false)
}

/// A block's BLOCK (type 4) or ENDBLK (5).
fn block_end(v: Version, code: u16, handle: u64, record: u64, name: &str) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, true);
    entity_common(&mut w, Some(record));
    if code == 4 {
        w.text(name);
    }
    w.finish(false)
}

/// The line from (0, 0) to (100, 50) in model space.
fn line(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x13, LINE, true);
    entity_common(&mut w, None);
    w.data
        .bit(true)
        .rd(0.0)
        .dd(100.0, 0.0)
        .rd(0.0)
        .dd(50.0, 0.0);
    w.data.bt(0.0).be([0.0, 0.0, 1.0]);
    w.finish(false)
}

fn dictionary(v: Version, handle: u64, owner: u64, entries: &[(&str, u64)]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x2A, handle, false);
    object_common(&mut w, owner);
    w.data.bl(entries.len() as i32);
    w.data.bs(1).rc(0);
    for (name, _) in entries {
        w.text(name);
    }
    for (_, h) in entries {
        w.h(2, *h);
    }
    w.finish(false)
}

/// A named view as the specification lays it out.
struct View {
    handle: u64,
    name: &'static str,
    /// A paper space's view.
    paper: bool,
    /// Its height and width.
    size: [f64; 2],
    center: [f64; 2],
    target: [f64; 3],
    /// The direction it looks from (toward the eye).
    direction: [f64; 3],
    twist: f64,
    /// The front and back clipping planes.
    clips: [f64; 2],
    /// Its mode's bits: perspective, front clip, back clip, front clip at
    /// the eye.
    mode: [bool; 4],
    /// The named UCS saved with it.
    ucs: Option<u64>,
    /// Its own lighting (R2007 on: the default lights off, one distant
    /// light, brightness 10, contrast 20, ambient color 3) and its camera
    /// plotted; else the defaults, not plotted.
    own: bool,
}

fn view(v: Version, x: &View) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x3D, x.handle, false);
    object_common(&mut w, VIEW_CONTROL);
    entry(&mut w, x.name);
    w.data
        .bd(x.size[0])
        .bd(x.size[1])
        .rd(x.center[0])
        .rd(x.center[1])
        .bd3(x.target)
        .bd3(x.direction)
        .bd(x.twist)
        .bd(50.0)
        .bd(x.clips[0])
        .bd(x.clips[1]);
    for b in x.mode {
        w.data.bit(b);
    }
    // The render mode.
    w.data.rc(0);
    if v >= Version::R2007 {
        if x.own {
            w.data.bit(false).rc(0).bd(10.0).bd(20.0);
            cmc(&mut w, 3);
        } else {
            w.data.bit(true).rc(1).bd(0.0).bd(0.0);
            cmc(&mut w, 250);
        }
    }
    w.data.bit(x.paper).bit(x.ucs.is_some());
    if x.ucs.is_some() {
        // The UCS: origin, X and Y axes, elevation, orthographic type.
        w.data
            .bd3([10.0, 0.0, 0.0])
            .bd3([1.0, 0.0, 0.0])
            .bd3([0.0, 0.0, 1.0])
            .bd(2.5)
            .bs(5);
    }
    if v >= Version::R2007 {
        w.data.bit(x.own);
    }
    // The external reference's block; no background, visual style or
    // sun; the base and the named UCS; no live section.
    w.h(5, 0);
    if v >= Version::R2007 {
        w.h(4, 0);
        w.h(5, 0);
        w.h(3, 0);
    }
    if let Some(u) = x.ucs {
        w.h(5, 0);
        w.h(5, u);
    }
    if v >= Version::R2007 {
        w.h(4, 0);
    }
    w.finish(false)
}

/// A viewport table's entry as the specification lays it out.
struct Vport {
    handle: u64,
    name: &'static str,
    /// Its lower left and upper right corners on the screen.
    corners: [[f64; 2]; 2],
    center: [f64; 2],
    height: f64,
    aspect: f64,
    target: [f64; 3],
    direction: [f64; 3],
    twist: f64,
    lens: f64,
    perspective: bool,
    /// The named UCS it shows.
    ucs: Option<u64>,
}

fn vport(v: Version, x: &Vport) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x41, x.handle, false);
    object_common(&mut w, VPORT_CONTROL);
    entry(&mut w, x.name);
    w.data
        .bd(x.height)
        .bd(x.aspect * x.height)
        .rd(x.center[0])
        .rd(x.center[1])
        .bd3(x.target)
        .bd3(x.direction)
        .bd(x.twist)
        .bd(x.lens)
        .bd(0.0)
        .bd(0.0);
    // The mode: perspective or not, no clipping, the front clip at the
    // eye; the render mode.
    w.data.bit(x.perspective).bit(false).bit(false).bit(true);
    w.data.rc(0);
    if v >= Version::R2007 {
        // The default lighting.
        w.data.bit(true).rc(1).bd(0.0).bd(0.0);
        cmc(&mut w, 250);
    }
    for corner in x.corners {
        w.data.rd(corner[0]).rd(corner[1]);
    }
    // UCSFOLLOW off, circle zoom 1000, fast zoom on; the UCS icon on, not
    // at the origin; the grid on, 10 by 10; the snap on, standard, its
    // isometric plane 0, turned 15 degrees, based at (1, 2), 5 by 5.
    w.data.bit(false).bs(1000).bit(true);
    w.data.bit(true).bit(false);
    w.data.bit(true).rd(10.0).rd(10.0);
    w.data.bit(true).bit(false).bs(0).bd(15f64.to_radians());
    w.data.rd(1.0).rd(2.0).rd(5.0).rd(5.0);
    // The unnamed bit, the UCS per viewport, the UCS.
    w.data.bit(false).bit(true);
    w.data
        .bd3([0.0; 3])
        .bd3([1.0, 0.0, 0.0])
        .bd3([0.0, 1.0, 0.0])
        .bd(0.0)
        .bs(0);
    if v >= Version::R2007 {
        // The grid's flags and major lines.
        w.data.bs(7).bs(5);
    }
    w.h(5, 0);
    if v >= Version::R2007 {
        w.h(4, 0);
        w.h(5, 0);
        w.h(3, 0);
    }
    w.h(5, x.ucs.unwrap_or(0));
    w.h(5, 0);
    w.finish(false)
}

/// The views of the drawing.
fn views() -> [View; 3] {
    let plan = View {
        handle: VIEW_PLAN,
        name: "Plan",
        paper: false,
        size: [40.0, 60.0],
        center: [30.0, 20.0],
        target: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
        twist: 0.0,
        clips: [0.0; 2],
        mode: [false, false, false, true],
        ucs: None,
        own: false,
    };
    let title = View {
        handle: VIEW_TITLE,
        name: "Title",
        paper: true,
        size: [50.0, 80.0],
        center: [200.0, 30.0],
        clips: [5.0, -5.0],
        mode: [false, true, true, false],
        ..plan
    };
    let front = View {
        handle: VIEW_FRONT,
        name: "Front iso",
        size: [80.0, 120.0],
        center: [0.0, 0.0],
        target: [10.0, 0.0, 0.0],
        direction: [1.0, -1.0, 1.0],
        twist: 30f64.to_radians(),
        ucs: Some(UCS_FRONT),
        own: true,
        ..plan
    };
    [plan, title, front]
}

/// The viewports of the drawing.
fn vports() -> [Vport; 3] {
    let left = Vport {
        handle: VPORT_LEFT,
        name: "*Active",
        corners: [[0.0, 0.0], [0.5, 1.0]],
        center: [30.0, 20.0],
        height: 40.0,
        aspect: 1.5,
        target: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
        twist: 0.0,
        lens: 50.0,
        perspective: false,
        ucs: None,
    };
    let right = Vport {
        handle: VPORT_RIGHT,
        corners: [[0.5, 0.0], [1.0, 1.0]],
        center: [80.0, 40.0],
        height: 100.0,
        aspect: 0.75,
        target: [5.0, 5.0, 0.0],
        direction: [1.0, 1.0, 1.0],
        twist: 0.2,
        lens: 35.0,
        perspective: true,
        ucs: Some(UCS_FRONT),
        ..left
    };
    let single = Vport {
        handle: VPORT_SINGLE,
        name: "Single",
        corners: [[0.0, 0.0], [1.0, 1.0]],
        center: [50.0, 25.0],
        height: 60.0,
        aspect: 2.0,
        ..left
    };
    [left, right, single]
}

/// The drawing in the version `v` (R2000 on).
pub fn drawing(v: Version) -> Vec<u8> {
    assert!(v >= Version::R2000, "the views' drawing is of R2000 on");
    let mut o: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
    o.insert(
        BLOCK_CONTROL,
        control(v, 0x30, BLOCK_CONTROL, &[MODEL, PAPER]),
    );
    o.insert(LAYER_CONTROL, control(v, 0x32, LAYER_CONTROL, &[LAYER_0]));
    o.insert(STYLE_CONTROL, control(v, 0x34, STYLE_CONTROL, &[STANDARD]));
    o.insert(
        LTYPE_CONTROL,
        control(v, 0x38, LTYPE_CONTROL, &[CONTINUOUS]),
    );
    o.insert(APPID_CONTROL, control(v, 0x42, APPID_CONTROL, &[ACAD]));
    o.insert(UCS_CONTROL, control(v, 0x3E, UCS_CONTROL, &[UCS_FRONT]));
    o.insert(
        VIEW_CONTROL,
        control(v, 0x3C, VIEW_CONTROL, &[VIEW_PLAN, VIEW_TITLE, VIEW_FRONT]),
    );
    o.insert(
        VPORT_CONTROL,
        control(
            v,
            0x40,
            VPORT_CONTROL,
            &[VPORT_LEFT, VPORT_RIGHT, VPORT_SINGLE],
        ),
    );
    o.insert(LAYER_0, layer(v));
    o.insert(STANDARD, style(v));
    o.insert(CONTINUOUS, linetype(v));
    o.insert(ACAD, appid(v));
    o.insert(UCS_FRONT, ucs(v));
    for (record, name, entities) in [
        (MODEL, "*Model_Space", &[LINE][..]),
        (PAPER, "*Paper_Space", &[][..]),
    ] {
        o.insert(record, block_record(v, record, name, entities));
        o.insert(record + 1, block_end(v, 4, record + 1, record, name));
        o.insert(record + 2, block_end(v, 5, record + 2, record, name));
    }
    o.insert(LINE, line(v));
    for x in views() {
        o.insert(x.handle, view(v, &x));
    }
    for x in vports() {
        o.insert(x.handle, vport(v, &x));
    }
    o.insert(ROOT, dictionary(v, ROOT, 0, &[("ACAD_GROUP", GROUPS)]));
    o.insert(GROUPS, dictionary(v, GROUPS, ROOT, &[]));
    let header = HeaderVars {
        insunits: Some(4),
        insbase: Some([0.0; 3]),
        extmin: Some([0.0; 3]),
        extmax: Some([100.0, 50.0, 0.0]),
        handseed: Some(0x100),
        lwdisplay: None,
        xclipframe: None,
        splinesegs: None,
        splinetype: None,
    };
    container(v, &header, &[], &o, &[])
}
