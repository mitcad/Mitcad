// SPDX-License-Identifier: MIT
//! Multileaders (`MULTILEADER`), their styles (`MLEADERSTYLE`) and the
//! annotative context data of a multileader
//! (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`) from their DXF groups
//! (mitcad#4877), each field where [`crate::to_dxf`]'s `mleader` reads it
//! back: the inverse of that reader.
//!
//! A multileader's groups have its context data between `300
//! CONTEXT_DATA{` and `301 }`, each leader of it between `302 LEADER{`
//! and `303 }`, each leader line between `304 LEADER_LINE{` and `305 }`;
//! the groups of each part are found by their codes within it, so that
//! their order does not matter and a group missing (a multileader made in
//! MitCad has fewer than a file's) takes the format's default. A context
//! data object holds its scale (340) and then the same context data,
//! without the outer markers.
//!
//! A multileader, its style and its context data are the format's from
//! R2007 on: a file of R2000 or R2004 has no place for them and leaves
//! them out, each counted ([`BEFORE_R2007`]). The drafting crate's writer
//! gives no multileader in those versions: it writes each as the older
//! equivalent, leaders with a multiline text or a block reference.
//!
//! The style's layout (R2007 on) and the multileader's of R2007 are those
//! of the format's own drawings, checked field by field to their data's
//! end. No drawing read holds a multileader of R2010 or later, nor a
//! multileader's context data object; a strict reader opened the files
//! with both as laid out here in R2007 and later (mitcad#6601).

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::{cmc, tv};
use super::{Cx, Gs, hex_handle};

/// Why a multileader, its style or its context data is left out of a file
/// of R2000 or R2004.
pub(super) const BEFORE_R2007: &str =
    "a file of R2000 or R2004 has no multileaders or multileader styles";

/// The kinds a file of R2000 or R2004 has no place for: a multileader, its
/// style and its context data.
pub(super) fn needs_r2007(kind: &str) -> bool {
    matches!(
        kind,
        "MULTILEADER" | "MLEADERSTYLE" | "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS"
    )
}

/// Whether a file of `v` has them.
pub(super) fn written_in(v: Version) -> bool {
    v >= Version::R2007
}

/// The application whose extended data (1070: 2) marks a multileader or
/// its style laid out in the new format: the specification reads a style's
/// text angle type (175) and its always-left alignment (297) only from
/// R2010 on or with this application's data, so a style of R2007, written
/// with them as the format's own R2007 drawings have them, carries it, and
/// so does every multileader of those drawings.
pub(super) const NEW_FORMAT_APP: &str = "ACAD_MLEADERVER";

/// Whether a multileader or a style of a file of `v` needs
/// [`NEW_FORMAT_APP`]'s data.
pub(super) fn needs_new_format_app(v: Version) -> bool {
    v == Version::R2007
}

/// A record's [`NEW_FORMAT_APP`] data (1070: 2) when its own extended data
/// lacks it.
fn mark_new_format(cx: &Cx, w: &mut ObjectWriter) {
    let app = cx.name("APPID", NEW_FORMAT_APP);
    if needs_new_format_app(w.v) && app != 0 && !w.eed.iter().any(|(a, _)| *a == app) {
        let mut bytes = vec![70];
        bytes.extend(2i16.to_le_bytes());
        w.eed.push((app, bytes));
    }
}

/// The color value DXF gives a multileader's colors by block.
const BY_BLOCK: i64 = 0xC100_0000u32 as i32 as i64;

type Groups = Vec<(i32, String)>;

/// Splits groups at the parts that open with `open` (its code and text)
/// and close at the next `close` group of `}`: the groups outside them,
/// and each part's groups without its markers, in order.
fn split<'a>(
    groups: &'a [(i32, String)],
    open: (i32, &str),
    close: i32,
) -> (Groups, Vec<&'a [(i32, String)]>) {
    let mut rest = Vec::new();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < groups.len() {
        let (code, value) = &groups[i];
        if *code == open.0 && value.trim() == open.1 {
            let start = i + 1;
            let end = groups[start..]
                .iter()
                .position(|g| g.0 == close && g.1.trim() == "}")
                .map_or(groups.len(), |p| start + p);
            parts.push(&groups[start..end]);
            i = end + 1;
            continue;
        }
        rest.push((*code, value.clone()));
        i += 1;
    }
    (rest, parts)
}

/// A color group (`code`) as CMC's index and RGB value: DXF writes a
/// multileader's colors as one 32-bit value, the method in its high byte
/// (0xC0 by layer, 0xC1 by block, 0xC2 a true color, 0xC3 an index).
fn color(g: Gs, code: i32, default: i64) -> (i16, Option<u32>) {
    let value = g.id(code, default) as u32;
    match value >> 24 {
        0xC2 => {
            let rgb = value & 0xff_ffff;
            (crate::objects::nearest_aci(rgb), Some(rgb))
        }
        0xC3 => ((value & 0xffff) as u16 as i16, None),
        0xC0 => (256, None),
        _ => (0, None),
    }
}

fn put_color(w: &mut ObjectWriter, g: Gs, code: i32) {
    let (index, rgb) = color(g, code, BY_BLOCK);
    cmc(w, index, rgb);
}

fn bs(g: Gs, code: i32, default: i64) -> i16 {
    g.id(code, default) as i16
}

fn bl(g: Gs, code: i32, default: i64) -> i32 {
    g.id(code, default) as i32
}

fn bit(g: Gs, code: i32, default: i64) -> bool {
    g.id(code, default) != 0
}

/// A handle group, `default` when the groups lack it (a handle given as 0
/// stays 0).
fn handle_or(g: Gs, code: i32, default: impl FnOnce() -> u64) -> u64 {
    if g.has(code) { g.h(code) } else { default() }
}

/// A leader line's break: its segment's index, its starts and ends.
type Break = (i32, Vec<[f64; 3]>, Vec<[f64; 3]>);

/// The breaks of a leader line: each segment's index (90) with its start
/// (11) and end (12) points, in order.
fn line_breaks(groups: &[(i32, String)]) -> Vec<Break> {
    let mut out: Vec<Break> = Vec::new();
    for (code, value) in groups {
        let x = value.trim().parse::<f64>().unwrap_or(0.0);
        if *code == 90 {
            let index = value.trim().parse::<i64>().unwrap_or(x as i64);
            out.push((index as i32, Vec::new(), Vec::new()));
            continue;
        }
        // Which points (the starts or the ends), which coordinate.
        let (ends, k) = match *code {
            11 => (false, 0),
            21 => (false, 1),
            31 => (false, 2),
            12 => (true, 0),
            22 => (true, 1),
            32 => (true, 2),
            _ => continue,
        };
        if let Some(last) = out.last_mut() {
            let points = if ends { &mut last.2 } else { &mut last.1 };
            if k == 0 {
                points.push([x, 0.0, 0.0]);
            } else if let Some(p) = points.last_mut() {
                p[k] = x;
            }
        }
    }
    out
}

/// One leader line: its points, breaks and index, and from R2010 its own
/// kind, color, line type, weight, arrow and override flags.
fn leader_line(w: &mut ObjectWriter, groups: &[(i32, String)]) {
    let g = Gs(groups);
    let points = g.points(10, true);
    w.data.bl(points.len() as i32);
    for p in &points {
        w.data.bd3(*p);
    }
    let breaks = line_breaks(groups);
    w.data.bl(breaks.len() as i32);
    for (segment, starts, ends) in &breaks {
        let n = starts.len().min(ends.len());
        w.data.bl(*segment).bl(n as i32);
        for (start, end) in starts.iter().zip(ends) {
            w.data.bd3(*start).bd3(*end);
        }
    }
    w.data.bl(bl(g, 91, 0));
    if w.v >= Version::R2010 {
        w.data.bs(bs(g, 170, 1));
        put_color(w, g, 92);
        w.h(5, g.h(340));
        w.data.bl(bl(g, 171, -2)).bd(g.fd(40, 0.0));
        w.h(5, g.h(341));
        w.data.bl(bl(g, 93, 0));
    }
}

/// One leader (a leader root) of the context data: its connection and
/// direction, breaks, index, landing distance, lines and (R2010) its
/// attachment direction.
fn leader(w: &mut ObjectWriter, groups: &[(i32, String)]) {
    let (rest, lines) = split(groups, (304, "LEADER_LINE{"), 305);
    let g = Gs(&rest);
    w.data
        .bit(bit(g, 290, 1))
        .bit(bit(g, 291, 1))
        .bd3(g.p3(10))
        .bd3(g.p3_or(11, [1.0, 0.0, 0.0]));
    let starts = g.points(12, true);
    let ends = g.points(13, true);
    let n = starts.len().min(ends.len());
    w.data.bl(n as i32);
    for (start, end) in starts.iter().zip(&ends) {
        w.data.bd3(*start).bd3(*end);
    }
    w.data.bl(bl(g, 90, 0)).bd(g.fd(40, 0.0));
    w.data.bl(lines.len() as i32);
    for line in lines {
        leader_line(w, line);
    }
    if w.v >= Version::R2010 {
        w.data.bs(bs(g, 271, 0));
    }
}

/// The block content's transform (DXF's 16 values of 47): the file's, else
/// made from the block's place, scale and rotation.
fn block_matrix(g: Gs) -> Vec<f64> {
    let given = g.allf(47);
    if given.len() == 16 {
        return given;
    }
    let at = g.p3(15);
    let scale = g.p3_or(16, [1.0; 3]);
    let (sin, cos) = g.fd(46, 0.0).sin_cos();
    vec![
        scale[0] * cos,
        -scale[1] * sin,
        0.0,
        at[0],
        scale[0] * sin,
        scale[1] * cos,
        0.0,
        at[1],
        0.0,
        0.0,
        scale[2],
        at[2],
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// The context data (its groups without the `CONTEXT_DATA{` markers): its
/// leaders, scale, content base, sizes, attachments, text or block
/// content and its plane, in the order the reader reads them.
fn context(cx: &Cx, w: &mut ObjectWriter, groups: &[(i32, String)]) {
    let v = w.v;
    let (rest, leaders) = split(groups, (302, "LEADER{"), 303);
    let g = Gs(&rest);
    w.data.bl(leaders.len() as i32);
    for l in &leaders {
        leader(w, l);
    }
    w.data
        .bd(g.fd(40, 1.0))
        .bd3(g.p3(10))
        .bd(g.fd(41, 0.0))
        .bd(g.fd(140, 0.0))
        .bd(g.fd(145, 0.0))
        .bs(bs(g, 174, 1))
        .bs(bs(g, 175, 1))
        .bs(bs(g, 176, 0))
        .bs(bs(g, 177, 0));
    let has_text = bit(g, 290, 0);
    w.data.bit(has_text);
    if has_text {
        // A long text comes in several pieces.
        let text: String = g.all(304).concat();
        tv(w, &text);
        w.data.bd3(g.p3_or(11, [0.0, 0.0, 1.0]));
        let style = handle_or(g, 340, || cx.name("STYLE", "Standard"));
        w.h(5, style);
        w.data
            .bd3(g.p3(12))
            .bd3(g.p3_or(13, [1.0, 0.0, 0.0]))
            .bd(g.fd(42, 0.0))
            .bd(g.fd(43, 0.0))
            .bd(g.fd(44, 0.0))
            .bd(g.fd(45, 1.0))
            .bs(bs(g, 170, 1));
        put_color(w, g, 90);
        w.data.bs(bs(g, 171, 1)).bs(bs(g, 172, 5));
        put_color(w, g, 91);
        w.data
            .bd(g.fd(141, 1.5))
            .bl(bl(g, 92, 0))
            .bit(bit(g, 291, 0))
            .bit(bit(g, 292, 0))
            .bs(bs(g, 173, 0))
            .bit(bit(g, 293, 0))
            .bd(g.fd(142, 0.0))
            .bd(g.fd(143, 0.0))
            .bit(bit(g, 294, 0));
        let sizes = g.allf(144);
        w.data.bl(sizes.len() as i32);
        for s in sizes {
            w.data.bd(s);
        }
        w.data.bit(bit(g, 295, 0));
    }
    let has_block = bit(g, 296, 0);
    w.data.bit(has_block);
    if has_block {
        w.h(4, g.h(341));
        w.data
            .bd3(g.p3_or(14, [0.0, 0.0, 1.0]))
            .bd3(g.p3(15))
            .bd3(g.p3_or(16, [1.0; 3]))
            .bd(g.fd(46, 0.0));
        put_color(w, g, 93);
        for m in block_matrix(g) {
            w.data.bd(m);
        }
    }
    w.data
        .bd3(g.p3(110))
        .bd3(g.p3_or(111, [1.0, 0.0, 0.0]))
        .bd3(g.p3_or(112, [0.0, 1.0, 0.0]))
        .bit(bit(g, 297, 0));
    if v >= Version::R2010 {
        w.data.bs(bs(g, 273, 9)).bs(bs(g, 272, 9));
    }
}

/// A subclass's groups, or all when the record has no such marker.
fn sub<'a>(all: Gs<'a>, marker: &str) -> Gs<'a> {
    let g = all.sub(marker);
    if g.0.is_empty() { all } else { g }
}

/// A `MULTILEADER`'s own data (`all`: its groups from `AcDbMLeader` on):
/// its class version (R2010 on), its context data, then its own
/// properties and overrides.
pub(super) fn mleader(cx: &Cx, w: &mut ObjectWriter, all: Gs) {
    let v = w.v;
    mark_new_format(cx, w);
    // Its own groups: from its subclass's marker, else after the entity's.
    let own = match (all.sub("AcDbMLeader"), all.after("AcDbEntity")) {
        (g, _) if !g.0.is_empty() => g,
        (_, g) if !g.0.is_empty() => g,
        _ => all,
    };
    let (top, contexts) = split(own.0, (300, "CONTEXT_DATA{"), 301);
    let g = Gs(&top);
    if v >= Version::R2010 {
        w.data.bs(bs(g, 270, 2));
    }
    let inner = contexts.first().copied().unwrap_or(&[]);
    context(cx, w, inner);
    w.h(5, g.h(340));
    w.data.bl(bl(g, 90, 0)).bs(bs(g, 170, 1));
    put_color(w, g, 91);
    let linetype = handle_or(g, 341, || cx.name("LTYPE", "ByBlock"));
    w.h(5, linetype);
    w.data
        .bl(bl(g, 171, -2))
        .bit(bit(g, 290, 1))
        .bit(bit(g, 291, 1))
        .bd(g.fd(41, 0.0));
    w.h(5, g.h(342));
    w.data.bd(g.fd(42, 4.0)).bs(bs(g, 172, 2));
    // Its text style: the context's when it names none.
    let text_style = handle_or(g, 343, || {
        handle_or(Gs(inner), 340, || cx.name("STYLE", "Standard"))
    });
    w.h(5, text_style);
    w.data
        .bs(bs(g, 173, 1))
        .bs(bs(g, 95, 1))
        .bs(bs(g, 174, 1))
        .bs(bs(g, 175, 2));
    put_color(w, g, 92);
    w.data.bit(bit(g, 292, 0));
    w.h(5, g.h(344));
    put_color(w, g, 93);
    w.data
        .bd3(g.p3_or(10, [1.0; 3]))
        .bd(g.fd(43, 0.0))
        .bs(bs(g, 176, 0))
        .bit(bit(g, 293, 0));
    // The list of arrow heads, up to R2007 (from R2010 on each leader line
    // has its own).
    if v < Version::R2010 {
        let defaults = g.all(94);
        let heads = g.all(345);
        let n = defaults.len().min(heads.len());
        w.data.bl(n as i32);
        for (default, head) in defaults.iter().zip(&heads) {
            w.data.bit(default.trim() != "0");
            w.h(5, hex_handle(head));
        }
    }
    let definitions = g.all(330);
    let texts = g.all(302);
    let indexes = g.all(177);
    let widths = g.allf(44);
    let n = definitions
        .len()
        .min(texts.len())
        .min(indexes.len())
        .min(widths.len());
    w.data.bl(n as i32);
    let labels = definitions.iter().zip(&texts).zip(&indexes).zip(&widths);
    for (((definition, text), index), width) in labels {
        w.h(4, hex_handle(definition));
        tv(w, text);
        let index = index.trim().parse::<i16>().unwrap_or(0);
        w.data.bs(index).bd(*width);
    }
    w.data
        .bit(bit(g, 294, 0))
        .bs(bs(g, 178, 0))
        .bs(bs(g, 179, 1))
        .bd(g.fd(45, 1.0));
    if v >= Version::R2010 {
        w.data.bs(bs(g, 271, 0));
        w.data.bs(bs(g, 273, 9)).bs(bs(g, 272, 9));
    }
    if v >= Version::R2013 {
        w.data.bit(bit(g, 295, 0));
    }
}

/// A `MLEADERSTYLE` (`all`: its groups): its contents, leader, landing,
/// arrow, text and block, scale and attachments.
pub(super) fn style(cx: &Cx, w: &mut ObjectWriter, all: Gs) {
    let v = w.v;
    mark_new_format(cx, w);
    let g = sub(all, "AcDbMLeaderStyle");
    if v >= Version::R2010 {
        w.data.bs(bs(g, 179, 2));
    }
    w.data
        .bs(bs(g, 170, 2))
        .bs(bs(g, 171, 1))
        .bs(bs(g, 172, 0))
        .bl(bl(g, 90, 2))
        .bd(g.fd(40, 0.0))
        .bd(g.fd(41, 0.0))
        .bs(bs(g, 173, 1));
    put_color(w, g, 91);
    let linetype = handle_or(g, 340, || cx.name("LTYPE", "ByBlock"));
    w.h(5, linetype);
    w.data
        .bl(bl(g, 92, -2))
        .bit(bit(g, 290, 1))
        .bd(g.fd(42, 2.0))
        .bit(bit(g, 291, 1))
        .bd(g.fd(43, 8.0));
    tv(w, &g.text(3));
    w.h(5, g.h(341));
    w.data.bd(g.fd(44, 4.0));
    tv(w, &g.text(300));
    let text_style = handle_or(g, 342, || cx.name("STYLE", "Standard"));
    w.h(5, text_style);
    w.data.bs(bs(g, 174, 1)).bs(bs(g, 178, 1));
    if v >= Version::R2007 {
        w.data.bs(bs(g, 175, 1));
    }
    w.data.bs(bs(g, 176, 0));
    put_color(w, g, 93);
    w.data.bd(g.fd(45, 4.0)).bit(bit(g, 292, 0));
    if v >= Version::R2007 {
        w.data.bit(bit(g, 297, 0));
    }
    w.data.bd(g.fd(46, 4.0));
    w.h(5, g.h(343));
    put_color(w, g, 94);
    w.data
        .bd3([g.fd(47, 1.0), g.fd(49, 1.0), g.fd(140, 1.0)])
        .bit(bit(g, 293, 1))
        .bd(g.fd(141, 0.0))
        .bit(bit(g, 294, 1))
        .bs(bs(g, 177, 0))
        .bd(g.fd(142, 1.0))
        .bit(bit(g, 295, 0))
        .bit(bit(g, 296, 0))
        .bd(g.fd(143, 3.75));
    if v >= Version::R2010 {
        // The top attachment (273) before the bottom one (272), as the
        // specification orders them.
        w.data.bs(bs(g, 271, 0));
        w.data.bs(bs(g, 273, 9)).bs(bs(g, 272, 9));
    }
    if v >= Version::R2013 {
        w.data.bit(bit(g, 298, 0));
    }
}

/// A multileader's annotative context data object
/// (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`, `all`: its groups): its
/// version (70), its default flag (290), its scale (340) and
/// then its multileader's context data at that scale. An object with no
/// context data (a DXF file's that lacks it) gets the context data's
/// defaults: no leaders and no content.
pub(super) fn context_data(cx: &Cx, w: &mut ObjectWriter, all: Gs) {
    let head = all.sub("AcDbObjectContextData");
    w.data.bs(bs(head, 70, 3)).bit(bit(head, 290, 0));
    let scaled = all.sub("AcDbAnnotScaleObjectContextData");
    let at = scaled.0.iter().position(|x| x.0 == 340);
    w.h(5, at.map_or(0, |k| hex_handle(&scaled.0[k].1)));
    let rest = at.map_or(scaled.0, |k| &scaled.0[k + 1..]);
    // With the markers a multileader's own context data has, when given.
    let inner = match split(rest, (300, "CONTEXT_DATA{"), 301).1.first() {
        Some(inner) => *inner,
        None => rest,
    };
    context(cx, w, inner);
}
