// SPDX-License-Identifier: MIT
//! Texts and annotations as DXF's groups: single-line texts, attributes
//! and their definitions, multiline texts, leaders, tolerances and the
//! dimensions of every kind (the specification's 20.4.3 to 20.4.5, 20.4.14
//! to 20.4.20, 20.4.44 to 20.4.46).

use crate::bits::BitReader;
use crate::{DwgError, Version};

use super::frame::{Obj, cmc, color_groups};
use super::{Cx, G, Item};

/// A single-line text's own data (`TEXT`, and the start of `ATTRIB` and
/// `ATTDEF`).
struct TextData {
    at: [f64; 3],
    align: Option<[f64; 2]>,
    extrusion: [f64; 3],
    thickness: f64,
    oblique: f64,
    rotation: f64,
    height: f64,
    width: f64,
    value: String,
    generation: i16,
    halign: i16,
    valign: i16,
}

fn text_data(o: &mut Obj) -> Result<TextData, DwgError> {
    let d = &mut o.data;
    if o.v < Version::R2000 {
        let elevation = d.bd()?;
        let [x, y] = d.rd2()?;
        let align = d.rd2()?;
        let extrusion = d.bd3()?;
        let thickness = d.bd()?;
        let oblique = d.bd()?;
        let rotation = d.bd()?;
        let height = d.bd()?;
        let width = d.bd()?;
        let value = o.text()?;
        let d = &mut o.data;
        let generation = d.bs()?;
        let halign = d.bs()?;
        let valign = d.bs()?;
        return Ok(TextData {
            at: [x, y, elevation],
            align: Some(align),
            extrusion,
            thickness,
            oblique,
            rotation,
            height,
            width,
            value,
            generation,
            halign,
            valign,
        });
    }
    let flags = d.rc()?;
    let elevation = if flags & 0x01 == 0 { d.rd()? } else { 0.0 };
    let [x, y] = d.rd2()?;
    let align = if flags & 0x02 == 0 {
        Some([d.dd(x)?, d.dd(y)?])
    } else {
        None
    };
    let extrusion = d.be()?;
    let thickness = d.bt()?;
    let oblique = if flags & 0x04 == 0 { d.rd()? } else { 0.0 };
    let rotation = if flags & 0x08 == 0 { d.rd()? } else { 0.0 };
    let height = d.rd()?;
    let width = if flags & 0x10 == 0 { d.rd()? } else { 1.0 };
    let value = o.text()?;
    let d = &mut o.data;
    let generation = if flags & 0x20 == 0 { d.bs()? } else { 0 };
    let halign = if flags & 0x40 == 0 { d.bs()? } else { 0 };
    let valign = if flags & 0x80 == 0 { d.bs()? } else { 0 };
    Ok(TextData {
        at: [x, y, elevation],
        align,
        extrusion,
        thickness,
        oblique,
        rotation,
        height,
        width,
        value,
        generation,
        halign,
        valign,
    })
}

/// `AcDbText`'s groups but the vertical alignment.
fn text_groups(g: &mut G, t: &TextData, style: u64) {
    g.s(100, "AcDbText");
    if t.thickness != 0.0 {
        g.r(39, t.thickness);
    }
    g.p3(10, t.at);
    g.r(40, t.height);
    g.s(1, t.value.clone());
    if t.rotation != 0.0 {
        g.deg(50, t.rotation);
    }
    if t.width != 1.0 {
        g.r(41, t.width);
    }
    if t.oblique != 0.0 {
        g.deg(51, t.oblique);
    }
    g.n(7, style);
    if t.generation != 0 {
        g.i(71, i64::from(t.generation));
    }
    if t.halign != 0 {
        g.i(72, i64::from(t.halign));
    }
    if (t.halign != 0 || t.valign != 0)
        && let Some(a) = t.align
    {
        g.p3(11, [a[0], a[1], t.at[2]]);
    }
    g.extrusion(t.extrusion);
}

pub(super) fn text(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let t = text_data(o)?;
    let style = o.h()?;
    cx.lifted(&[t.at[2]]);
    let g = &mut item.body;
    text_groups(g, &t, style);
    g.s(100, "AcDbText");
    if t.valign != 0 {
        g.i(73, i64::from(t.valign));
    }
    Ok(())
}

/// An attribute (`ATTRIB`) or its definition (`ATTDEF`).
pub(super) fn attrib(
    o: &mut Obj,
    item: &mut Item,
    cx: &mut Cx,
    definition: bool,
) -> Result<(), DwgError> {
    let t = text_data(o)?;
    let mut version = 0;
    if o.v >= Version::R2010 {
        version = o.data.rc()?;
    }
    if o.v >= Version::R2018 {
        let kind = o.data.rc()?;
        if kind > 1 {
            return Err(DwgError::Unsupported("a multiline attribute".to_string()));
        }
    }
    let tag = o.text()?;
    let field_length = o.data.bs()?;
    let flags = o.data.rc()?;
    let lock = o.v >= Version::R2007 && o.data.bit()?;
    let mut prompt = String::new();
    if definition {
        if o.v >= Version::R2010 {
            o.data.rc()?;
        }
        prompt = o.text()?;
    }
    let style = o.h()?;
    cx.lifted(&[t.at[2]]);
    let g = &mut item.body;
    text_groups(g, &t, style);
    g.s(
        100,
        if definition {
            "AcDbAttributeDefinition"
        } else {
            "AcDbAttribute"
        },
    );
    g.i(280, i64::from(version));
    if definition {
        g.s(3, prompt);
    }
    g.s(2, tag);
    g.i(70, i64::from(flags));
    g.i(73, i64::from(field_length));
    if t.valign != 0 {
        g.i(74, i64::from(t.valign));
    }
    g.i(280, i64::from(lock));
    Ok(())
}

pub(super) fn mtext(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let at = d.bd3()?;
    let extrusion = d.bd3()?;
    let x_axis = d.bd3()?;
    let rect_height = if v >= Version::R2007 {
        Some(d.bd()?)
    } else {
        None
    };
    let width = d.bd()?;
    let height = d.bd()?;
    let attachment = d.bs()?;
    let direction = d.bs()?;
    let extents_height = d.bd()?;
    let extents_width = d.bd()?;
    let value = o.text()?;
    let mut spacing = None;
    if v >= Version::R2000 {
        let d = &mut o.data;
        let style = d.bs()?;
        let factor = d.bd()?;
        d.bit()?;
        spacing = Some((style, factor));
    }
    let mut background = G::default();
    if v >= Version::R2004 {
        let flags = o.data.bl()?;
        background.i(90, i64::from(flags));
        if flags & 0x11 != 0 {
            let scale = o.data.bd()?;
            background.r(45, scale);
            let color = cmc(o)?;
            color_groups(&mut background, 63, color);
            let transparency = o.data.bl()?;
            background.i(441, i64::from(transparency));
        }
    }
    // R2018's columns (mitcad#5254): the bit, then when it is set the
    // object's own fields, written back as the DXF's embedded object.
    let embedded = if v >= Version::R2018 && o.data.remaining() > 0 && o.data.bit()? {
        mtext_columns(o)?
    } else {
        G::default()
    };
    let style = o.h()?;
    cx.lifted(&[at[2]]);
    let g = &mut item.body;
    g.s(100, "AcDbMText");
    g.p3(10, at);
    g.r(40, height);
    g.r(41, width);
    if let Some(h) = rect_height {
        g.r(46, h);
    }
    g.i(71, i64::from(attachment));
    g.i(72, i64::from(direction));
    g.s(1, value);
    g.n(7, style);
    g.extrusion(extrusion);
    g.p3(11, x_axis);
    g.r(42, extents_width);
    g.r(43, extents_height);
    if let Some((style, factor)) = spacing {
        g.i(73, i64::from(style));
        g.r(44, factor);
    }
    g.extend(background);
    g.extend(embedded);
    Ok(())
}

/// An R2018 multiline text's own fields after its background, when its
/// bit says they follow (mitcad#5254): the class version, the default
/// flag, the application's handle (in the handle stream before the
/// style's), the attachment, the direction, the insertion point, the
/// box's width and height and its extents', then the column type and,
/// when there are columns, their count, width, gutter, auto height, flow
/// reversed and each column's height (dynamic columns of manual height).
/// The groups of the DXF's embedded object (`101 Embedded Object`) when
/// the text has columns, none when it has not.
fn mtext_columns(o: &mut Obj) -> Result<G, DwgError> {
    let d = &mut o.data;
    d.bs()?;
    let default_flag = d.bit()?;
    o.h()?;
    let d = &mut o.data;
    d.bl()?;
    let direction = d.bd3()?;
    let insertion = d.bd3()?;
    let width = d.bd()?;
    let height = d.bd()?;
    let extents_width = d.bd()?;
    let extents_height = d.bd()?;
    let kind = d.bs()?;
    let mut g = G::default();
    if kind == 0 {
        return Ok(g);
    }
    let count = d.bl()?;
    let column_width = d.bd()?;
    let gutter = d.bd()?;
    let auto_height = d.bit()?;
    let reversed = d.bit()?;
    let mut heights = Vec::new();
    if kind == 2 && !auto_height {
        let n = super::entities::count(o, count, 2)?;
        heights.reserve(n.min(1024));
        for _ in 0..n {
            heights.push(o.data.bd()?);
        }
    }
    g.s(101, "Embedded Object");
    g.i(70, i64::from(default_flag));
    g.p3(10, direction);
    g.p3(11, insertion);
    g.r(40, width);
    g.r(41, height);
    g.r(42, extents_width);
    g.r(43, extents_height);
    g.i(71, i64::from(kind));
    g.i(72, i64::from(count));
    g.r(44, column_width);
    g.r(45, gutter);
    g.i(73, i64::from(auto_height));
    g.i(74, i64::from(reversed));
    for h in heights {
        g.r(46, h);
    }
    Ok(g)
}

/// A leader's data after its points: its plane, offsets, the text box
/// and its hook and arrow.
fn leader_tail(o: &mut Obj) -> Result<G, DwgError> {
    let v = o.v;
    let d = &mut o.data;
    d.bd3()?;
    let extrusion = d.bd3()?;
    let x_direction = d.bd3()?;
    let block_offset = d.bd3()?;
    let annotation_offset = if v >= Version::R14 {
        Some(d.bd3()?)
    } else {
        None
    };
    if v <= Version::R14 {
        d.bd()?;
    }
    let box_height = d.bd()?;
    let box_width = d.bd()?;
    let hook = d.bit()?;
    let arrow = d.bit()?;
    // Read past where it reads: the groups read so far stay whatever
    // follows.
    let _ = leader_trailing(d, v);
    let mut tail = G::default();
    tail.i(71, i64::from(arrow));
    tail.i(74, i64::from(hook));
    tail.r(40, box_height);
    tail.r(41, box_width);
    tail.extrusion(extrusion);
    tail.p3(211, x_direction);
    tail.p3(212, block_offset);
    if let Some(a) = annotation_offset {
        tail.p3(213, a);
    }
    Ok(tail)
}

/// What the specification gives after a leader's hook line and arrowhead
/// (mitcad#4877): up to R14 the arrow's type and size, two bits, two
/// shorts and two bits; from R2000 a short and two bits it names unknown.
fn leader_trailing(d: &mut BitReader<'_>, v: Version) -> Result<(), DwgError> {
    if v <= Version::R14 {
        d.bs()?;
        d.bd()?;
        d.bit()?;
        d.bit()?;
        d.bs()?;
        d.bs()?;
        d.bit()?;
        d.bit()?;
    } else {
        d.bs()?;
        d.bit()?;
        d.bit()?;
    }
    Ok(())
}

pub(super) fn leader(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    d.bit()?;
    let annotation_type = d.bs()?;
    let path = d.bs()?;
    let n = d.bl()?;
    let n = super::entities::count(o, n, 6)?;
    let mut points = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        points.push(o.data.bd3()?);
    }
    // What follows the points: kept where it reads.
    let tail = leader_tail(o).unwrap_or_default();
    let annotation = o.h()?;
    let style = o.h()?;
    let g = &mut item.body;
    g.s(100, "AcDbLeader");
    g.n(3, style);
    g.i(72, i64::from(path));
    g.i(73, i64::from(annotation_type));
    // A hook line (75) where the leader ends at its text.
    g.i(75, i64::from(annotation_type == 0 && annotation != 0));
    g.i(76, points.len() as i64);
    for p in points {
        g.p3(10, p);
    }
    g.extend(tail);
    if annotation != 0 {
        g.h(340, annotation);
    }
    Ok(())
}

pub(super) fn tolerance(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    if o.v <= Version::R14 {
        d.bs()?;
        d.bd()?;
        d.bd()?;
    }
    let at = d.bd3()?;
    let x_direction = d.bd3()?;
    let extrusion = d.bd3()?;
    let text = o.text()?;
    let style = o.h()?;
    let g = &mut item.body;
    g.s(100, "AcDbFcf");
    g.n(3, style);
    g.p3(10, at);
    g.s(1, text);
    g.extrusion(extrusion);
    g.p3(11, x_direction);
    Ok(())
}

/// The data every dimension starts with (the common dimension data).
struct DimCommon {
    version: Option<u8>,
    extrusion: [f64; 3],
    text_mid: [f64; 2],
    elevation: f64,
    flags1: u8,
    user_text: String,
    text_rotation: f64,
    horizontal: f64,
    /// Its groups of R2000 on (71, 72, 41, 42) and R2007 on (74, 75).
    groups: G,
    insertion: [f64; 2],
}

fn dim_common(o: &mut Obj) -> Result<DimCommon, DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let version = if v >= Version::R2010 {
        Some(d.rc()?)
    } else {
        None
    };
    let extrusion = d.bd3()?;
    let text_mid = d.rd2()?;
    let elevation = d.bd()?;
    let flags1 = d.rc()?;
    let user_text = o.text()?;
    let d = &mut o.data;
    let text_rotation = d.bd()?;
    let horizontal = d.bd()?;
    d.bd3()?;
    d.bd()?;
    let mut groups = G::default();
    if v >= Version::R2000 {
        let attachment = d.bs()?;
        let spacing_style = d.bs()?;
        let spacing = d.bd()?;
        let measurement = d.bd()?;
        groups.i(71, i64::from(attachment));
        groups.i(72, i64::from(spacing_style));
        groups.r(41, spacing);
        groups.r(42, measurement);
    }
    if v >= Version::R2007 {
        d.bit()?;
        let flip1 = d.bit()?;
        let flip2 = d.bit()?;
        groups.i(74, i64::from(flip1));
        groups.i(75, i64::from(flip2));
    }
    let insertion = d.rd2()?;
    Ok(DimCommon {
        version,
        extrusion,
        text_mid,
        elevation,
        flags1,
        user_text,
        text_rotation,
        horizontal,
        groups,
        insertion,
    })
}

impl DimCommon {
    /// DXF 70: the kind with the flags of the common data (128 the text
    /// where the user put it, 32 the block the dimension's own).
    fn flags(&self, kind: i64) -> i64 {
        let mut flags = kind;
        if self.flags1 & 1 == 0 {
            flags |= 128;
        }
        if self.flags1 & 2 != 0 {
            flags |= 32;
        }
        flags
    }

    /// The `AcDbDimension` part.
    fn groups(self, g: &mut G, block: u64, def: [f64; 3], flags: i64, style: u64) {
        g.s(100, "AcDbDimension");
        if let Some(version) = self.version {
            g.i(280, i64::from(version));
        }
        g.n(2, block);
        g.p3(10, def);
        g.p3(11, [self.text_mid[0], self.text_mid[1], self.elevation]);
        g.i(70, flags);
        g.extend(self.groups);
        if !self.user_text.is_empty() {
            g.s(1, self.user_text);
        }
        if self.text_rotation != 0.0 {
            g.deg(53, self.text_rotation);
        }
        if self.horizontal != 0.0 {
            g.deg(51, self.horizontal);
        }
        g.extrusion(self.extrusion);
        g.n(3, style);
    }
}

/// A dimension of any kind (the types 0x14 to 0x1A): the common data,
/// then its own points.
pub(super) fn dimension(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let code = o.type_code;
    let common = dim_common(o)?;
    let insertion = common.insertion;
    let d = &mut o.data;
    // The kind's own points, DXF's type and its subclass's groups.
    let mut own = G::default();
    let def: [f64; 3];
    let mut ordinate_x = false;
    let kind = match code {
        0x14 => {
            def = d.bd3()?;
            let feature = d.bd3()?;
            let leader = d.bd3()?;
            ordinate_x = d.rc()? & 1 != 0;
            own.s(100, "AcDbOrdinateDimension");
            own.p3(13, feature);
            own.p3(14, leader);
            6
        }
        0x15 | 0x16 => {
            let first = d.bd3()?;
            let second = d.bd3()?;
            def = d.bd3()?;
            let oblique = d.bd()?;
            let rotation = if code == 0x15 { Some(d.bd()?) } else { None };
            own.s(100, "AcDbAlignedDimension");
            own.p3(12, [insertion[0], insertion[1], 0.0]);
            own.p3(13, first);
            own.p3(14, second);
            if let Some(r) = rotation {
                own.deg(50, r);
            }
            if oblique != 0.0 {
                own.deg(52, oblique);
            }
            if rotation.is_some() {
                own.s(100, "AcDbRotatedDimension");
                0
            } else {
                1
            }
        }
        0x17 => {
            def = d.bd3()?;
            let first = d.bd3()?;
            let second = d.bd3()?;
            let vertex = d.bd3()?;
            own.s(100, "AcDb3PointAngularDimension");
            own.p3(13, first);
            own.p3(14, second);
            own.p3(15, vertex);
            5
        }
        0x18 => {
            let arc = d.rd2()?;
            let first = d.bd3()?;
            let second = d.bd3()?;
            let third = d.bd3()?;
            def = d.bd3()?;
            own.s(100, "AcDb2LineAngularDimension");
            own.p3(13, first);
            own.p3(14, second);
            own.p3(15, third);
            own.p3(16, [arc[0], arc[1], 0.0]);
            2
        }
        _ => {
            def = d.bd3()?;
            let chord = d.bd3()?;
            let leader = d.bd()?;
            own.s(
                100,
                if code == 0x19 {
                    "AcDbRadialDimension"
                } else {
                    "AcDbDiametricDimension"
                },
            );
            own.p3(15, chord);
            own.r(40, leader);
            if code == 0x19 { 4 } else { 3 }
        }
    };
    let style = o.h()?;
    let block = o.h()?;
    let mut flags = common.flags(kind);
    if ordinate_x {
        flags |= 64;
    }
    cx.lifted(&[common.elevation]);
    item.kind = "DIMENSION".to_string();
    let g = &mut item.body;
    common.groups(g, block, def, flags, style);
    g.extend(own);
    Ok(())
}

/// An arc length dimension (`ARC_DIMENSION`, a class entity): the common
/// dimension data, its definition point, the arc's ends and center,
/// whether it measures part of the arc and the part's ends (as
/// parameters), and its leader's points. Its kind in DXF 70 is 5, as DXF
/// files write it. Refused when its data has fields past these.
pub(super) fn arc_dimension(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let common = dim_common(o)?;
    let d = &mut o.data;
    let def = d.bd3()?;
    let first = d.bd3()?;
    let second = d.bd3()?;
    let center = d.bd3()?;
    let partial = d.bit()?;
    let start = d.bd()?;
    let end = d.bd()?;
    let has_leader = d.bit()?;
    let leader1 = d.bd3()?;
    let leader2 = d.bd3()?;
    o.at_data_end()?;
    let style = o.h()?;
    let block = o.h()?;
    let flags = common.flags(5);
    cx.lifted(&[common.elevation]);
    item.kind = "ARC_DIMENSION".to_string();
    let g = &mut item.body;
    common.groups(g, block, def, flags, style);
    g.s(100, "AcDbArcDimension");
    g.p3(13, first);
    g.p3(14, second);
    g.p3(15, center);
    g.i(70, i64::from(partial));
    g.r(40, start);
    g.r(41, end);
    g.i(71, i64::from(has_leader));
    g.p3(16, leader1);
    g.p3(17, leader2);
    Ok(())
}
