// SPDX-License-Identifier: MIT
//! The DXF writer's multiline texts (mitcad#5222): `MTEXT` with its
//! defined height (46, R2007 on), its line spacing style and factor (73,
//! 44), its background mask (90, 63, 421, 45 and 441; R2004 on, a frame
//! from R2013 on) and its columns, in each version's form: an embedded
//! object after `101 Embedded Object` in R2018, extended data of the
//! application `ACAD` in R2007 to R2013, and a text per column in R2000
//! and R2004, which have no columns.
//!
//! In R2007 to R2013 a text that fills more than one column is written
//! as those versions keep it (mitcad#5249): the text itself holds its
//! first column, each further column is an `MTEXT` of its own after it,
//! and the text's `ACAD_MTEXT_COLUMNS` block lists them (`1070 47`, the
//! count of all the columns, a `1005` handle per further column); the
//! reader reads them back into one text, `\N` between the columns. A
//! `.dwg` of R2018 is written from the R2018 groups: the DWG writer
//! writes the embedded object as the text's own fields (mitcad#5254).

use super::tables::{color_index, true_color};
use super::{W, caret_safe, chunks, g, ga, gi, gp, gr};
use crate::entity::{Entity, EntityKind, MText};
use crate::handle::Handle;
use crate::raw::{Attached, RawGroup, XData};
use crate::text::frame::{ColumnKind, Columns};
use crate::text::lay_out_mtext;
use crate::text::rich::{from_rich, to_rich};

/// R2007's `$ACADVER`: columns and the defined height from it on.
const COLUMNS_FROM: &str = "AC1021";
/// R2004's: background masks from it on.
const MASK_FROM: &str = "AC1018";
/// R2013's: a mask's text frame from it on.
const FRAME_FROM: &str = "AC1027";
/// R2018's: columns as an embedded object.
const EMBEDDED_FROM: &str = "AC1032";

impl W<'_> {
    /// A multiline text's own groups, from `100 AcDbMText`.
    pub(super) fn mtext_groups(&self, m: &MText) -> Vec<RawGroup> {
        let version = self.version.as_str();
        let mut out = vec![g(100, "AcDbMText")];
        gp(&mut out, 10, m.at);
        out.push(gr(40, m.height));
        let column_width = m
            .columns
            .as_deref()
            .map(|c| c.width)
            .filter(|w| w.is_finite() && *w > 0.0);
        out.push(gr(41, column_width.unwrap_or(m.width)));
        if version >= COLUMNS_FROM && m.defined_height > 0.0 {
            out.push(gr(46, m.defined_height));
        }
        out.push(gi(71, i64::from(m.attachment)));
        out.push(gi(72, 5));
        // In the caret notation: a tolerance stack's `^` as `^ `.
        let text = caret_safe(&m.text);
        let pieces = chunks(&text);
        let (last, rest) = pieces.split_last().map_or(("", &[][..]), |(l, r)| (*l, r));
        for piece in rest {
            out.push(g(3, *piece));
        }
        out.push(g(1, last));
        out.push(g(7, self.style_name(m.style)));
        if m.rotation != 0.0 {
            out.push(ga(50, m.rotation));
        }
        if m.line_spacing != 1.0 || m.spacing_style.code() != 1 {
            out.push(gi(73, m.spacing_style.code()));
            out.push(gr(44, m.line_spacing));
        }
        if let Some(mask) = m.mask.as_deref()
            && version >= MASK_FROM
        {
            let mut flags = mask.flags();
            if version < FRAME_FROM {
                flags &= !16;
            }
            out.push(gi(90, flags));
            out.push(gi(63, mask.color.map_or(256, color_index)));
            if let Some(rgb) = mask.color.and_then(true_color) {
                out.push(gi(421, rgb));
            }
            out.push(gr(45, mask.offset));
            if version >= EMBEDDED_FROM {
                out.push(gi(441, 0));
            }
        }
        if let Some(c) = m.columns.as_deref()
            && version >= EMBEDDED_FROM
        {
            self.embedded_columns(m, c, &mut out);
        }
        out
    }

    /// The columns as R2018's embedded object.
    fn embedded_columns(&self, m: &MText, c: &Columns, out: &mut Vec<RawGroup>) {
        let style = self.d.tables.text_style_for(m.style);
        let size = lay_out_mtext(m, &*style.metrics, &style.look).map_or([0.0, 0.0], |l| l.size);
        out.push(g(101, "Embedded Object"));
        out.push(gi(70, 1));
        gp(out, 10, [m.rotation.cos(), m.rotation.sin()]);
        gp(out, 11, m.at);
        out.push(gr(40, c.width));
        out.push(gr(41, m.defined_height));
        out.push(gr(42, size[0]));
        out.push(gr(43, size[1]));
        out.push(gi(71, c.kind.code()));
        let manual = c.kind == ColumnKind::Dynamic && !c.auto_height;
        let count = if c.kind == ColumnKind::Static || manual {
            i64::from(c.count)
        } else {
            0
        };
        out.push(gi(72, count));
        out.push(gr(44, c.width));
        out.push(gr(45, c.gutter));
        out.push(gi(73, i64::from(c.auto_height)));
        out.push(gi(74, i64::from(c.reversed)));
        if manual {
            for h in &c.heights {
                out.push(gr(46, *h));
            }
        }
    }

    /// A multiline text's extended data of the application `ACAD` in
    /// R2007 to R2013: its columns, its linked column texts when it has
    /// them ([`Self::mtext_linked`]: the count of all its columns, then
    /// their handles) and its defined height, added to the application's
    /// other data.
    pub(super) fn mtext_xdata(&self, handle: Handle, m: &MText, xdata: &mut Vec<XData>) {
        let version = self.version.as_str();
        let Some(c) = m.columns.as_deref() else {
            return;
        };
        if !(COLUMNS_FROM..EMBEDDED_FROM).contains(&version) {
            return;
        }
        let mut groups = vec![
            g(1000, "ACAD_MTEXT_COLUMN_INFO_BEGIN"),
            gi(1070, 75),
            gi(1070, c.kind.code()),
            gi(1070, 79),
            gi(1070, i64::from(c.auto_height)),
            gi(1070, 76),
            gi(1070, i64::from(c.count)),
            gi(1070, 78),
            gi(1070, i64::from(c.reversed)),
            gi(1070, 48),
            gr(1040, c.width),
            gi(1070, 49),
            gr(1040, c.gutter),
        ];
        if c.kind == ColumnKind::Dynamic && !c.auto_height && !c.heights.is_empty() {
            groups.push(gi(1070, 50));
            groups.push(gi(1070, c.heights.len() as i64));
            groups.extend(c.heights.iter().map(|h| gr(1040, *h)));
        }
        groups.push(g(1000, "ACAD_MTEXT_COLUMN_INFO_END"));
        if let Some((_, linked)) = self.linking.as_ref().filter(|(main, _)| *main == handle) {
            groups.extend([
                g(1000, "ACAD_MTEXT_COLUMNS_BEGIN"),
                gi(1070, 47),
                gi(1070, linked.len() as i64 + 1),
            ]);
            groups.extend(linked.iter().map(|h| g(1005, h.hex())));
            groups.push(g(1000, "ACAD_MTEXT_COLUMNS_END"));
        }
        if m.defined_height > 0.0 {
            groups.extend([
                g(1000, "ACAD_MTEXT_DEFINED_HEIGHT_BEGIN"),
                gi(1070, 46),
                gr(1040, m.defined_height),
                g(1000, "ACAD_MTEXT_DEFINED_HEIGHT_END"),
            ]);
        }
        match xdata
            .iter_mut()
            .find(|x| x.app.eq_ignore_ascii_case("ACAD"))
        {
            Some(x) => x.groups.extend(groups),
            None => xdata.push(XData {
                app: "ACAD".to_string(),
                groups,
            }),
        }
    }

    /// A multiline text with columns in R2000 and R2004 (which have
    /// none): a text per column ([`Self::column_parts`]); None for any
    /// other text or version.
    pub(super) fn mtext_apart(&mut self, e: &Entity) -> Option<Vec<Entity>> {
        let EntityKind::MText(m) = &e.kind else {
            return None;
        };
        let c = m.columns.as_deref()?;
        if self.version.as_str() >= COLUMNS_FROM {
            return None;
        }
        Some(self.column_parts(e, m, c))
    }

    /// A multiline text with columns in R2007 to R2013 that fills more
    /// than one column (mitcad#5249): the text itself with its first
    /// column's paragraphs, its columns and its place as they are, and a
    /// linked text per further column ([`Self::column_parts`], new
    /// handles), which its extended data lists ([`Self::mtext_xdata`]);
    /// None for any other text or version, and while the text itself is
    /// written.
    pub(super) fn mtext_linked(&mut self, e: &Entity) -> Option<(Entity, Vec<Entity>)> {
        let EntityKind::MText(m) = &e.kind else {
            return None;
        };
        let c = m.columns.as_deref()?;
        if !(COLUMNS_FROM..EMBEDDED_FROM).contains(&self.version.as_str())
            || self
                .linking
                .as_ref()
                .is_some_and(|(main, _)| *main == e.handle)
        {
            return None;
        }
        let mut parts = self.column_parts(e, m, c);
        if parts.len() < 2 {
            return None;
        }
        let linked = parts.split_off(1);
        let EntityKind::MText(first) = &parts[0].kind else {
            return None;
        };
        let mut main = m.clone();
        main.text = first.text.clone();
        let linked = linked
            .into_iter()
            .map(|mut part| {
                if let EntityKind::MText(t) = &mut part.kind {
                    t.defined_height = 0.0;
                }
                part
            })
            .collect();
        Some((
            Entity {
                kind: EntityKind::MText(main),
                ..e.clone()
            },
            linked,
        ))
    }

    /// A multiline text with columns as a text per column, each of the
    /// column's width at the column's top with its paragraphs (one that
    /// goes on into the next column stays whole in the column it starts
    /// in), the first with the text's own handle, the others with new
    /// ones.
    fn column_parts(&mut self, e: &Entity, m: &MText, c: &Columns) -> Vec<Entity> {
        let style = self.d.tables.text_style_for(m.style);
        let laid = lay_out_mtext(m, &*style.metrics, &style.look);
        let paragraphs = to_rich(&m.text);
        let mut alone = m.clone();
        alone.columns = None;
        alone.width = c.width.max(0.0);
        let Some(laid) = laid.filter(|l| l.column_starts.len() > 1) else {
            return vec![Entity {
                kind: EntityKind::MText(alone),
                ..e.clone()
            }];
        };
        // Each column's first paragraph.
        let mut starts: Vec<usize> = Vec::new();
        for (p, first) in &laid.column_starts {
            let start = if *first { *p } else { p + 1 };
            if starts.last().is_none_or(|last| start > *last) && start < paragraphs.len() {
                starts.push(start);
            }
        }
        if starts.first() != Some(&0) {
            starts.insert(0, 0);
        }
        let count = laid.column_starts.len();
        let width = if c.width > 0.0 {
            c.width
        } else {
            (laid.size[0] - c.gutter * (count - 1) as f64) / count as f64
        };
        let across = usize::from(m.attachment.clamp(1, 9) - 1) % 3;
        let top = laid.min[1] + laid.size[1];
        let mut parts = Vec::with_capacity(starts.len());
        for (k, start) in starts.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(paragraphs.len());
            let mut taken = paragraphs[*start..end].to_vec();
            if let Some(first) = taken.first_mut() {
                first.column_break = false;
            }
            let slot = if c.reversed {
                count - 1 - k.min(count - 1)
            } else {
                k
            };
            let x = laid.min[0] + slot as f64 * (width + c.gutter) + width * across as f64 / 2.0;
            let mut text = alone.clone();
            text.text = from_rich(&taken);
            text.at = laid.place([x, top]);
            text.attachment = across as u8 + 1;
            text.width = width;
            let mut part = Entity {
                kind: EntityKind::MText(text),
                ..e.clone()
            };
            if k > 0 {
                part.handle = self.handle();
                part.common.attached = Attached::default();
                part.common.annotative = None;
            }
            parts.push(part);
        }
        parts
    }
}
