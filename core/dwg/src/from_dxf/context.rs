// SPDX-License-Identifier: MIT
//! Annotative context data (mitcad#4877) in the layouts the reader's
//! `to_dxf/context.rs` reads: a text's, a multiline text's (without
//! columns), an aligned or radial dimension's, a block reference's and a
//! hatch's representation at a scale, from the groups the reader gives or
//! the fewer the drafting crate writes for a representation of its own
//! (no subclass markers of the kind, a dimension's block and text place
//! only): what a group does not give is written as the drawings read have
//! it (flags off, a dimension's point at its text, scale factors of 1).

use crate::fixture::ObjectWriter;
use crate::to_dxf::context::{ALDIM, BLKREF, HATCH, HATCH_TAIL, KINDS, MTEXT, RADIM, TEXT};

use super::{Cx, Gs, Rec};

/// Whether an object's kind is written here.
pub(super) fn writes(kind: &str) -> bool {
    KINDS.iter().any(|(k, _)| *k == kind)
}

/// The kind's own groups: after its scale's subclass marker, else after
/// its scale (340).
fn own(all: Gs) -> Gs {
    let after = all.after("AcDbAnnotScaleObjectContextData");
    if !after.0.is_empty() {
        return after;
    }
    match all.0.iter().position(|g| g.0 == 340) {
        Some(p) => Gs(&all.0[p + 1..]),
        None => Gs(&[]),
    }
}

/// Writes a context data object's own data and handles (its common data
/// written); why not, when it cannot be.
pub(super) fn write(cx: &Cx, w: &mut ObjectWriter, rec: &Rec) -> Result<(), String> {
    let all = rec.g();
    let head = all.sub("AcDbObjectContextData");
    let head = if head.0.is_empty() { all } else { head };
    let g = own(all);
    let kind = rec.kind.as_str();
    if !writes(kind) {
        return Err("the writer has no layout for it".to_string());
    }
    if kind == MTEXT && g.id(71, 0) != 0 {
        return Err("multiline text context data with columns".to_string());
    }
    w.data.bs(head.id(70, 4) as i16).bit(head.id(290, 0) != 0);
    w.h(5, all.h(340));
    match kind {
        TEXT => {
            let at = g.p2(10);
            let align = if g.has(11) { g.p2(11) } else { at };
            w.data
                .bs(g.id(70, 0) as i16)
                .bd(g.fd(50, 0.0))
                .rd(at[0])
                .rd(at[1])
                .rd(align[0])
                .rd(align[1]);
        }
        MTEXT => {
            w.data
                .bl(g.id(70, 1) as i32)
                .bd3(g.p3_or(10, [1.0, 0.0, 0.0]))
                .bd3(g.p3(11));
            for code in 40..44 {
                w.data.bd(g.fd(code, 0.0));
            }
            w.data.bl(0);
        }
        ALDIM | RADIM => {
            let at = g.p2(10);
            let flag = |code: i32| g.id(code, 0) != 0;
            w.data.rd(at[0]).rd(at[1]);
            w.data.bit(flag(294)).bd(g.fd(140, 0.0));
            for code in [293, 298, 291, 70, 292, 71] {
                w.data.bit(flag(code));
            }
            w.data.rc(g.id(280, 0) as u8);
            for code in [295, 296, 297] {
                w.data.bit(flag(code));
            }
            w.data.bd3(g.p3_or(11, [at[0], at[1], 0.0]));
            let block = g.s(2).map_or(0, |name| cx.name("BLOCK_RECORD", name));
            w.h(5, block);
        }
        BLKREF => {
            w.data.bd(g.fd(50, 0.0)).bd3(g.p3(10)).bd3([
                g.fd(41, 1.0),
                g.fd(42, 1.0),
                g.fd(43, 1.0),
            ]);
        }
        HATCH => hatch(w, g),
        _ => return Err("the writer has no layout for it".to_string()),
    }
    Ok(())
}

/// A hatch's pattern lines (each from its angle, 53, in degrees), then
/// the bits that end them.
fn hatch(w: &mut ObjectWriter, g: Gs) {
    let mut lines: Vec<(f64, [f64; 4], Vec<f64>)> = Vec::new();
    for (code, value) in g.0 {
        let x = value.trim().parse::<f64>().unwrap_or(0.0);
        match *code {
            53 => lines.push((x.to_radians(), [0.0; 4], Vec::new())),
            43..=46 => {
                if let Some(line) = lines.last_mut() {
                    line.1[(*code - 43) as usize] = x;
                }
            }
            49 => {
                if let Some(line) = lines.last_mut() {
                    line.2.push(x);
                }
            }
            _ => {}
        }
    }
    w.data.bl(lines.len() as i32);
    for (angle, p, dashes) in &lines {
        w.data
            .bd(*angle)
            .bd(p[0])
            .bd(p[1])
            .bd(p[2])
            .bd(p[3])
            .bs(dashes.len() as i16);
        for dash in dashes {
            w.data.bd(*dash);
        }
    }
    for bit in HATCH_TAIL {
        w.data.bit(bit);
    }
}
