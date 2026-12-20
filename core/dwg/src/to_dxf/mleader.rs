// SPDX-License-Identifier: MIT
//! Multileaders (`MULTILEADER`, a class entity) and their styles
//! (`MLEADERSTYLE`, a class object) as DXF's groups (mitcad#4752): the
//! fields in the order the specification lists them, each to the group
//! DXF gives it. The multileader's context data goes between
//! `300 CONTEXT_DATA{` and `301 }`, each leader between `302 LEADER{` and
//! `303 }`, each leader line between `304 LEADER_LINE{` and `305 }`, as
//! a DXF file has them. A multileader or style whose data has fields left
//! past the layout read is refused, and so kept as stored, rather than
//! decoded wrong ([`Obj::at_data_end`]).
//!
//! A multileader's annotative context data object
//! (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`, mitcad#4877): its
//! `AcDbObjectContextData` part (its version, 70, a bit that it is in the
//! file, its default flag, 290), its `AcDbAnnotScaleObjectContextData`
//! part (its scale, 340) and then the multileader's context data at that
//! scale: the same fields with the same groups, without the outer
//! `CONTEXT_DATA{` markers.

use crate::{DwgError, Version};

use super::entities::count;
use super::frame::Obj;
use super::{G, Item};

/// CMC as a multileader's colors need it: from R2004 on the method byte
/// of the color value decides (by layer, by block, an index, a true
/// color), since a file may leave the index before it 0 (mitcad#4877).
fn cmc(o: &mut Obj) -> Result<(i16, Option<u32>), DwgError> {
    let index = o.data.bs()?;
    if o.v < Version::R2004 {
        return Ok((index, None));
    }
    let value = o.data.bl()? as u32;
    let flags = o.data.rc()?;
    if flags & 1 != 0 {
        o.text()?;
    }
    if flags & 2 != 0 {
        o.text()?;
    }
    Ok(match value >> 24 {
        0xC0 => (256, None),
        0xC1 => (0, None),
        0xC2 => (index, Some(value)),
        0xC3 => ((value & 0xff) as i16, None),
        _ => (index, None),
    })
}

/// A color as a whole number group (DXF writes a multileader's colors
/// as one 32-bit value: the method in the high byte, then the color).
fn color_value(g: &mut G, code: i32, color: (i16, Option<u32>)) {
    let value = match color.1 {
        Some(rgb) => i64::from(rgb as i32),
        None if color.0 == 256 => 0xC000_0000u32 as i32 as i64,
        None if color.0 == 0 => 0xC100_0000u32 as i32 as i64,
        None => i64::from((0xC300_0000u32 | (color.0 as u16 as u32)) as i32),
    };
    g.i(code, value);
}

/// One leader line of a leader: its points, breaks and index, and from
/// R2010 its own line type, color, weight and arrow.
fn leader_line(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    g.s(304, "LEADER_LINE{");
    let n = o.data.bl()?;
    let n = count(o, n, 6)?;
    for _ in 0..n {
        let p = o.data.bd3()?;
        g.p3(10, p);
    }
    let breaks = o.data.bl()?;
    let breaks = count(o, breaks, 2)?;
    for _ in 0..breaks {
        let segment = o.data.bl()?;
        g.i(90, i64::from(segment));
        let pairs = o.data.bl()?;
        let pairs = count(o, pairs, 12)?;
        for _ in 0..pairs {
            let start = o.data.bd3()?;
            let end = o.data.bd3()?;
            g.p3(11, start);
            g.p3(12, end);
        }
    }
    let index = o.data.bl()?;
    g.i(91, i64::from(index));
    if o.v >= Version::R2010 {
        let kind = o.data.bs()?;
        let color = cmc(o)?;
        let linetype = o.h()?;
        let weight = o.data.bl()?;
        let arrow_size = o.data.bd()?;
        let arrow = o.h()?;
        let flags = o.data.bl()?;
        g.i(170, i64::from(kind));
        color_value(g, 92, color);
        g.h(340, linetype);
        g.i(171, i64::from(weight));
        g.r(40, arrow_size);
        g.h(341, arrow);
        g.i(93, i64::from(flags));
    }
    g.s(305, "}");
    Ok(())
}

/// One leader (a leader root) of the context data.
fn leader(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    g.s(302, "LEADER{");
    let d = &mut o.data;
    let valid = d.bit()?;
    let unknown = d.bit()?;
    let connection = d.bd3()?;
    let direction = d.bd3()?;
    g.i(290, i64::from(valid));
    g.i(291, i64::from(unknown));
    g.p3(10, connection);
    g.p3(11, direction);
    let breaks = o.data.bl()?;
    let breaks = count(o, breaks, 12)?;
    for _ in 0..breaks {
        let start = o.data.bd3()?;
        let end = o.data.bd3()?;
        g.p3(12, start);
        g.p3(13, end);
    }
    let index = o.data.bl()?;
    let landing = o.data.bd()?;
    g.i(90, i64::from(index));
    g.r(40, landing);
    let lines = o.data.bl()?;
    let lines = count(o, lines, 8)?;
    for _ in 0..lines {
        leader_line(o, g)?;
    }
    if o.v >= Version::R2010 {
        let attachment = o.data.bs()?;
        g.i(271, i64::from(attachment));
    }
    g.s(303, "}");
    Ok(())
}

/// The multileader's context data between its markers.
fn context(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    g.s(300, "CONTEXT_DATA{");
    context_fields(o, g)?;
    g.s(301, "}");
    Ok(())
}

/// The fields of a multileader's context data: its leaders, scale, content
/// base, text or block content, its plane.
fn context_fields(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let roots = o.data.bl()?;
    let roots = count(o, roots, 8)?;
    let mut leaders = G::default();
    for _ in 0..roots {
        leader(o, &mut leaders)?;
    }
    let d = &mut o.data;
    let scale = d.bd()?;
    let base = d.bd3()?;
    let text_height = d.bd()?;
    let arrow_size = d.bd()?;
    let landing_gap = d.bd()?;
    let left = d.bs()?;
    let right = d.bs()?;
    let align = d.bs()?;
    let attach = d.bs()?;
    g.r(40, scale);
    g.p3(10, base);
    g.r(41, text_height);
    g.r(140, arrow_size);
    g.r(145, landing_gap);
    g.i(174, i64::from(left));
    g.i(175, i64::from(right));
    g.i(176, i64::from(align));
    g.i(177, i64::from(attach));
    let has_text = o.data.bit()?;
    g.i(290, i64::from(has_text));
    if has_text {
        let text = o.text()?;
        g.s(304, text);
        let normal = o.data.bd3()?;
        g.p3(11, normal);
        let style = o.h()?;
        g.h(340, style);
        let d = &mut o.data;
        let location = d.bd3()?;
        let direction = d.bd3()?;
        let rotation = d.bd()?;
        let width = d.bd()?;
        let height = d.bd()?;
        let spacing = d.bd()?;
        let spacing_style = d.bs()?;
        g.p3(12, location);
        g.p3(13, direction);
        g.r(42, rotation);
        g.r(43, width);
        g.r(44, height);
        g.r(45, spacing);
        g.i(170, i64::from(spacing_style));
        let color = cmc(o)?;
        color_value(g, 90, color);
        let alignment = o.data.bs()?;
        let flow = o.data.bs()?;
        g.i(171, i64::from(alignment));
        g.i(172, i64::from(flow));
        let background = cmc(o)?;
        color_value(g, 91, background);
        let d = &mut o.data;
        let background_scale = d.bd()?;
        let transparency = d.bl()?;
        let fill = d.bit()?;
        let mask = d.bit()?;
        let column_type = d.bs()?;
        let auto_height = d.bit()?;
        let column_width = d.bd()?;
        let gutter = d.bd()?;
        let reversed = d.bit()?;
        g.r(141, background_scale);
        g.i(92, i64::from(transparency));
        g.i(291, i64::from(fill));
        g.i(292, i64::from(mask));
        g.i(173, i64::from(column_type));
        g.i(293, i64::from(auto_height));
        g.r(142, column_width);
        g.r(143, gutter);
        g.i(294, i64::from(reversed));
        let sizes = o.data.bl()?;
        let sizes = count(o, sizes, 2)?;
        for _ in 0..sizes {
            let size = o.data.bd()?;
            g.r(144, size);
        }
        let word_break = o.data.bit()?;
        g.i(295, i64::from(word_break));
    }
    let has_block = o.data.bit()?;
    g.i(296, i64::from(has_block));
    if has_block {
        let block = o.h()?;
        g.h(341, block);
        let d = &mut o.data;
        let normal = d.bd3()?;
        let location = d.bd3()?;
        let scale = d.bd3()?;
        let rotation = d.bd()?;
        g.p3(14, normal);
        g.p3(15, location);
        g.p3(16, scale);
        g.r(46, rotation);
        let color = cmc(o)?;
        color_value(g, 93, color);
        for _ in 0..16 {
            let m = o.data.bd()?;
            g.r(47, m);
        }
    }
    let d = &mut o.data;
    let base_point = d.bd3()?;
    let base_direction = d.bd3()?;
    let base_vertical = d.bd3()?;
    let reversed = d.bit()?;
    g.p3(110, base_point);
    g.p3(111, base_direction);
    g.p3(112, base_vertical);
    g.i(297, i64::from(reversed));
    g.extend(leaders);
    if o.v >= Version::R2010 {
        let top = o.data.bs()?;
        let bottom = o.data.bs()?;
        g.i(273, i64::from(top));
        g.i(272, i64::from(bottom));
    }
    Ok(())
}

/// A `MULTILEADER`: its class version (R2010 on), its context data, then
/// its own properties and overrides.
pub(super) fn mleader(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let v = o.v;
    let mut g = G::default();
    g.s(100, "AcDbMLeader");
    if v >= Version::R2010 {
        let version = o.data.bs()?;
        g.i(270, i64::from(version));
    }
    context(o, &mut g)?;
    let style = o.h()?;
    g.h(340, style);
    let d = &mut o.data;
    let overrides = d.bl()?;
    let kind = d.bs()?;
    g.i(90, i64::from(overrides));
    g.i(170, i64::from(kind));
    let color = cmc(o)?;
    color_value(&mut g, 91, color);
    let linetype = o.h()?;
    g.h(341, linetype);
    let d = &mut o.data;
    let weight = d.bl()?;
    let landing = d.bit()?;
    let dogleg = d.bit()?;
    let landing_distance = d.bd()?;
    g.i(171, i64::from(weight));
    g.i(290, i64::from(landing));
    g.i(291, i64::from(dogleg));
    g.r(41, landing_distance);
    let arrow = o.h()?;
    g.h(342, arrow);
    let arrow_size = o.data.bd()?;
    let content = o.data.bs()?;
    g.r(42, arrow_size);
    g.i(172, i64::from(content));
    let text_style = o.h()?;
    g.h(343, text_style);
    let d = &mut o.data;
    let left = d.bs()?;
    let right = d.bs()?;
    let angle = d.bs()?;
    let attachment = d.bs()?;
    g.i(173, i64::from(left));
    g.i(95, i64::from(right));
    g.i(174, i64::from(angle));
    g.i(175, i64::from(attachment));
    let text_color = cmc(o)?;
    color_value(&mut g, 92, text_color);
    let frame = o.data.bit()?;
    g.i(292, i64::from(frame));
    let block = o.h()?;
    g.h(344, block);
    let block_color = cmc(o)?;
    color_value(&mut g, 93, block_color);
    let d = &mut o.data;
    let block_scale = d.bd3()?;
    let block_rotation = d.bd()?;
    let connection = d.bs()?;
    let annotative = d.bit()?;
    g.p3(10, block_scale);
    g.r(43, block_rotation);
    g.i(176, i64::from(connection));
    g.i(293, i64::from(annotative));
    let arrows = o.data.bl()?;
    let arrows = count(o, arrows, 1)?;
    for _ in 0..arrows {
        let default = o.data.bit()?;
        let head = o.h()?;
        g.i(94, i64::from(default));
        g.h(345, head);
    }
    let labels = o.data.bl()?;
    let labels = count(o, labels, 4)?;
    for _ in 0..labels {
        let definition = o.h()?;
        let text = o.text()?;
        let index = o.data.bs()?;
        let width = o.data.bd()?;
        g.h(330, definition);
        g.s(302, text);
        g.i(177, i64::from(index));
        g.r(44, width);
    }
    let d = &mut o.data;
    let negative = d.bit()?;
    let ipe = d.bs()?;
    let justification = d.bs()?;
    let scale = d.bd()?;
    g.i(294, i64::from(negative));
    g.i(178, i64::from(ipe));
    g.i(179, i64::from(justification));
    g.r(45, scale);
    if v >= Version::R2010 {
        let direction = d.bs()?;
        let top = d.bs()?;
        let bottom = d.bs()?;
        g.i(271, i64::from(direction));
        g.i(273, i64::from(top));
        g.i(272, i64::from(bottom));
    }
    if v >= Version::R2013 {
        let extended = o.data.bit()?;
        g.i(295, i64::from(extended));
    }
    o.at_data_end()?;
    item.kind = "MULTILEADER".to_string();
    item.body = g;
    Ok(())
}

/// A `MLEADERSTYLE` object: its contents, leader, landing, arrow, text
/// and block, scale and attachments (named by its dictionary).
pub(super) fn style(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let v = o.v;
    g.s(100, "AcDbMLeaderStyle");
    if v >= Version::R2010 {
        let version = o.data.bs()?;
        g.i(179, i64::from(version));
    }
    let d = &mut o.data;
    let content = d.bs()?;
    let mleader_order = d.bs()?;
    let leader_order = d.bs()?;
    let max_points = d.bl()?;
    let first_angle = d.bd()?;
    let second_angle = d.bd()?;
    let leader_type = d.bs()?;
    g.i(170, i64::from(content));
    g.i(171, i64::from(mleader_order));
    g.i(172, i64::from(leader_order));
    g.i(90, i64::from(max_points));
    g.r(40, first_angle);
    g.r(41, second_angle);
    g.i(173, i64::from(leader_type));
    let color = cmc(o)?;
    color_value(g, 91, color);
    let linetype = o.h()?;
    g.h(340, linetype);
    let d = &mut o.data;
    let weight = d.bl()?;
    let landing = d.bit()?;
    let gap = d.bd()?;
    let dogleg = d.bit()?;
    let dogleg_length = d.bd()?;
    g.i(92, i64::from(weight));
    g.i(290, i64::from(landing));
    g.r(42, gap);
    g.i(291, i64::from(dogleg));
    g.r(43, dogleg_length);
    let description = o.text()?;
    g.s(3, description);
    let arrow = o.h()?;
    g.h(341, arrow);
    let arrow_size = o.data.bd()?;
    g.r(44, arrow_size);
    let default_text = o.text()?;
    g.s(300, default_text);
    let text_style = o.h()?;
    g.h(342, text_style);
    let d = &mut o.data;
    let left = d.bs()?;
    let right = d.bs()?;
    g.i(174, i64::from(left));
    g.i(178, i64::from(right));
    // From R2007, as R2007's drawings store them (mitcad#4752).
    if v >= Version::R2007 {
        let angle = d.bs()?;
        g.i(175, i64::from(angle));
    }
    let alignment = d.bs()?;
    g.i(176, i64::from(alignment));
    let text_color = cmc(o)?;
    color_value(g, 93, text_color);
    let d = &mut o.data;
    let text_height = d.bd()?;
    let frame = d.bit()?;
    g.r(45, text_height);
    g.i(292, i64::from(frame));
    if v >= Version::R2007 {
        let left_align = d.bit()?;
        g.i(297, i64::from(left_align));
    }
    let align_space = d.bd()?;
    g.r(46, align_space);
    let block = o.h()?;
    g.h(343, block);
    let block_color = cmc(o)?;
    color_value(g, 94, block_color);
    let d = &mut o.data;
    let scale = d.bd3()?;
    let scale_on = d.bit()?;
    let rotation = d.bd()?;
    let rotation_on = d.bit()?;
    let connection = d.bs()?;
    let factor = d.bd()?;
    let changed = d.bit()?;
    let annotative = d.bit()?;
    let break_gap = d.bd()?;
    g.r(47, scale[0]);
    g.r(49, scale[1]);
    g.r(140, scale[2]);
    g.i(293, i64::from(scale_on));
    g.r(141, rotation);
    g.i(294, i64::from(rotation_on));
    g.i(177, i64::from(connection));
    g.r(142, factor);
    g.i(295, i64::from(changed));
    g.i(296, i64::from(annotative));
    g.r(143, break_gap);
    if v >= Version::R2010 {
        // The top attachment before the bottom one, as the specification
        // orders them (mitcad#4877).
        let direction = d.bs()?;
        let top = d.bs()?;
        let bottom = d.bs()?;
        g.i(271, i64::from(direction));
        g.i(272, i64::from(bottom));
        g.i(273, i64::from(top));
    }
    if v >= Version::R2013 {
        let unknown = o.data.bit()?;
        g.i(298, i64::from(unknown));
    }
    o.at_data_end()?;
    Ok(())
}

/// A multileader's annotative context data object
/// (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`): its version, default flag and
/// scale, then the context data's fields (mitcad#4877). One whose bit of
/// being in the file is clear is refused (kept as stored: the writer
/// writes the bit set), as is one with fields left past the layout read.
pub(super) fn context_data(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let d = &mut o.data;
    let version = d.bs()?;
    let in_file = d.bit()?;
    let default = d.bit()?;
    if !in_file {
        return Err(DwgError::Unsupported(
            "a multileader's context data not in the file".to_string(),
        ));
    }
    g.s(100, "AcDbObjectContextData");
    g.i(70, i64::from(version));
    g.i(290, i64::from(default));
    g.s(100, "AcDbAnnotScaleObjectContextData");
    let scale = o.h()?;
    g.h(340, scale);
    context_fields(o, g)?;
    o.at_data_end()
}
