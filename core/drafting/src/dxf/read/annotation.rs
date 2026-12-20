// SPDX-License-Identifier: MIT
//! The DXF reader's leaders, multileaders, tables and their styles
//! (mitcad#4744): `LEADER`, `MULTILEADER` (its context data, leaders and
//! leader lines), `ACAD_TABLE` (its rows, columns and cells) and the
//! `MLEADERSTYLE` and `TABLESTYLE` objects. What a multileader or a table
//! has besides what MitCad draws is kept with it as the file has it
//! (`extra`), the annotative scaling's data (mitcad#4901) among it.

use std::collections::HashMap;

use mitcad_dxf::Record;
use mitcad_geom2d::geometry::P2;

use super::{
    Reader, Skip, color_index, entity_groups, first, handle_of, int_of, key, ocs, real_of,
    split_attached,
};
use crate::entity::{EntityKind, Leader};
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderBranch, MLeaderContent, TableCell, TableEntity};
use crate::raw::{RawGroup, dxf_value};
use crate::styles::{MLeaderStyle, TableCellStyle, TableStyle};

/// A handle a group names; None for none or handle 0.
fn handle_in(g: &RawGroup) -> Option<Handle> {
    Handle::parse_hex(&g.1).filter(|h| !h.is_none())
}

/// Where a multileader's groups are: its own, its context data, a leader
/// of it, or a leader's line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    Top,
    Context,
    Leader,
    Line,
}

/// What a multileader's context data says of its content.
#[derive(Default)]
struct Context {
    scale: Option<f64>,
    text_height: f64,
    arrow_size: Option<f64>,
    landing_gap: f64,
    has_text: bool,
    text: String,
    text_style: Option<Handle>,
    text_at: P2,
    text_direction: Option<P2>,
    text_rotation: f64,
    text_width: f64,
    attachment: u8,
    has_block: bool,
    block: Option<Handle>,
    block_at: P2,
    block_scale: [f64; 2],
    block_rotation: f64,
}

impl Reader {
    /// A `LEADER`: its vertices, arrow, spline, hookline and annotation.
    pub(super) fn leader(
        &mut self,
        record: &Record<'_>,
        rest: &[RawGroup],
    ) -> Result<EntityKind, Skip> {
        ocs(record, "LEADER")?;
        let mut vertices: Vec<P2> = Vec::new();
        for pair in record.pairs {
            match pair.code {
                10 => vertices.push([pair.f64()?, 0.0]),
                20 => {
                    if let Some(last) = vertices.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                _ => {}
            }
        }
        if vertices.len() < 2 {
            return Err(Skip::Defect("fewer than two vertices".to_string()));
        }
        const TAKEN: [i32; 10] = [100, 3, 71, 72, 75, 76, 10, 20, 30, 340];
        Ok(EntityKind::Leader(Leader {
            vertices,
            arrow: record.int_or(71, 1)? != 0,
            spline: record.int_or(72, 0)? == 1,
            style: self.dim_style_named(record.string(3)),
            annotation: first(rest, 340)
                .and_then(Handle::parse_hex)
                .filter(|h| !h.is_none()),
            hookline: record.int_or(75, 0)? != 0,
            extra: entity_groups(rest)
                .into_iter()
                .filter(|g| !TAKEN.contains(&g.0))
                .collect(),
        }))
    }

    /// A text style a multileader or table names by handle: its own when
    /// the drawing has it, else `Standard`.
    fn text_style_by_handle(&mut self, handle: Option<Handle>) -> Handle {
        match handle {
            Some(h) if self.drafting.tables.text_styles.contains(h) => h,
            _ => self.style(None),
        }
    }

    /// A `MULTILEADER`: its style, leader type, landing and dogleg, arrow,
    /// its context data's content (a multiline text or a block) and its
    /// leaders with their lines. Its groups are kept in `extra` as the
    /// file has them.
    pub(super) fn mleader(&mut self, rest: &[RawGroup]) -> Result<EntityKind, Skip> {
        let groups = entity_groups(rest);
        let mut depth = Depth::Top;
        let mut cx = Context {
            attachment: 1,
            block_scale: [1.0, 1.0],
            ..Context::default()
        };
        let mut leaders: Vec<MLeaderBranch> = Vec::new();
        let mut style = Handle::NONE;
        let mut leader_type = 1u8;
        let mut landing = true;
        let mut dogleg = true;
        let mut arrow: Option<Handle> = None;
        let mut top_arrow_size: Option<f64> = None;
        for g in &groups {
            let marker = g.1.trim();
            match (g.0, marker) {
                (300, "CONTEXT_DATA{") => {
                    depth = Depth::Context;
                    continue;
                }
                (302, "LEADER{") if depth == Depth::Context => {
                    depth = Depth::Leader;
                    leaders.push(MLeaderBranch {
                        landing: [0.0, 0.0],
                        direction: [1.0, 0.0],
                        dogleg_length: 0.0,
                        lines: Vec::new(),
                    });
                    continue;
                }
                (304, "LEADER_LINE{") if depth == Depth::Leader => {
                    depth = Depth::Line;
                    if let Some(leader) = leaders.last_mut() {
                        leader.lines.push(Vec::new());
                    }
                    continue;
                }
                (305, "}") if depth == Depth::Line => {
                    depth = Depth::Leader;
                    continue;
                }
                (303, "}") if depth == Depth::Leader => {
                    depth = Depth::Context;
                    continue;
                }
                (301, "}") if depth == Depth::Context => {
                    depth = Depth::Top;
                    continue;
                }
                _ => {}
            }
            match depth {
                Depth::Top => match g.0 {
                    340 => style = handle_in(g).unwrap_or(Handle::NONE),
                    170 => leader_type = u8::try_from(int_of(g)).unwrap_or(1),
                    290 => landing = int_of(g) != 0,
                    291 => dogleg = int_of(g) != 0,
                    342 => arrow = handle_in(g),
                    42 => top_arrow_size = Some(real_of(g)),
                    _ => {}
                },
                Depth::Context => match g.0 {
                    40 => cx.scale = Some(real_of(g)),
                    41 => cx.text_height = real_of(g),
                    140 => cx.arrow_size = Some(real_of(g)),
                    145 => cx.landing_gap = real_of(g),
                    290 => cx.has_text = int_of(g) != 0,
                    304 => cx.text.push_str(&g.1),
                    340 => cx.text_style = handle_in(g),
                    12 => cx.text_at[0] = real_of(g),
                    22 => cx.text_at[1] = real_of(g),
                    13 => cx.text_direction = Some([real_of(g), 0.0]),
                    23 => {
                        if let Some(d) = cx.text_direction.as_mut() {
                            d[1] = real_of(g);
                        }
                    }
                    42 => cx.text_rotation = real_of(g),
                    43 => cx.text_width = real_of(g),
                    171 => cx.attachment = u8::try_from(int_of(g)).unwrap_or(1),
                    296 => cx.has_block = int_of(g) != 0,
                    341 => cx.block = handle_in(g),
                    15 => cx.block_at[0] = real_of(g),
                    25 => cx.block_at[1] = real_of(g),
                    16 => cx.block_scale[0] = real_of(g),
                    26 => cx.block_scale[1] = real_of(g),
                    46 => cx.block_rotation = real_of(g),
                    _ => {}
                },
                Depth::Leader => {
                    if let Some(leader) = leaders.last_mut() {
                        match g.0 {
                            10 => leader.landing[0] = real_of(g),
                            20 => leader.landing[1] = real_of(g),
                            11 => leader.direction[0] = real_of(g),
                            21 => leader.direction[1] = real_of(g),
                            40 => leader.dogleg_length = real_of(g),
                            _ => {}
                        }
                    }
                }
                Depth::Line => {
                    let line = leaders.last_mut().and_then(|l| l.lines.last_mut());
                    if let Some(line) = line {
                        match g.0 {
                            10 => line.push([real_of(g), 0.0]),
                            20 => {
                                if let Some(last) = line.last_mut() {
                                    last[1] = real_of(g);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        let content = if cx.has_text && !cx.text.is_empty() {
            let rotation = match cx.text_direction {
                Some(d) if d != [0.0, 0.0] => d[1].atan2(d[0]),
                _ => cx.text_rotation,
            };
            MLeaderContent::Text {
                text: mitcad_dxf::unicode_escapes(&cx.text),
                at: cx.text_at,
                height: if cx.text_height > 0.0 {
                    cx.text_height
                } else {
                    2.5
                },
                style: self.text_style_by_handle(cx.text_style),
                width: cx.text_width.max(0.0),
                attachment: if (1..=9).contains(&cx.attachment) {
                    cx.attachment
                } else {
                    1
                },
                rotation,
            }
        } else if cx.has_block
            && let Some(block) = cx
                .block
                .filter(|b| self.drafting.tables.blocks.contains(*b))
        {
            MLeaderContent::Block {
                block,
                at: cx.block_at,
                scale: cx.block_scale,
                rotation: cx.block_rotation,
            }
        } else {
            MLeaderContent::Nothing
        };
        Ok(EntityKind::MLeader(Box::new(MLeader {
            style,
            leader_type,
            landing,
            dogleg,
            arrow,
            arrow_size: cx.arrow_size.or(top_arrow_size).unwrap_or(0.0).max(0.0),
            landing_gap: cx.landing_gap,
            scale: cx.scale.filter(|s| *s > 0.0).unwrap_or(1.0),
            content,
            leaders,
            extra: groups,
        })))
    }

    /// An `ACAD_TABLE`: its block, top left corner, direction, style, rows,
    /// columns and cells. Its groups are kept in `extra` as the file has
    /// them.
    pub(super) fn acad_table(
        &mut self,
        record: &Record<'_>,
        rest: &[RawGroup],
    ) -> Result<EntityKind, Skip> {
        ocs(record, "ACAD_TABLE")?;
        let groups = entity_groups(rest);
        let block = record
            .string(2)
            .and_then(|name| self.blocks.get(&key(name)).copied());
        let mut in_table = false;
        let mut style = Handle::NONE;
        let mut direction: P2 = [1.0, 0.0];
        let mut row_heights: Vec<f64> = Vec::new();
        let mut column_widths: Vec<f64> = Vec::new();
        let mut cells: Vec<TableCell> = Vec::new();
        // A cell's text: its 2 groups, then its 1.
        let mut pieces = String::new();
        for g in &groups {
            if g.0 == 100 {
                in_table = g.1.trim() == "AcDbTable";
                continue;
            }
            if !in_table {
                continue;
            }
            if g.0 == 171 {
                cells.push(TableCell {
                    kind: u8::try_from(int_of(g)).unwrap_or(1),
                    text: String::new(),
                    span: [1, 1],
                    merged: false,
                    block: None,
                    rotation: 0.0,
                });
                pieces.clear();
                continue;
            }
            let Some(cell) = cells.last_mut() else {
                match g.0 {
                    342 => style = handle_in(g).unwrap_or(Handle::NONE),
                    11 => direction[0] = real_of(g),
                    21 => direction[1] = real_of(g),
                    141 => row_heights.push(real_of(g)),
                    142 => column_widths.push(real_of(g)),
                    _ => {}
                }
                continue;
            };
            let span = |g: &RawGroup| {
                u32::try_from(int_of(g))
                    .ok()
                    .filter(|n| *n > 0)
                    .unwrap_or(1)
            };
            match g.0 {
                173 => cell.merged = int_of(g) != 0,
                175 => cell.span[0] = span(g),
                176 => cell.span[1] = span(g),
                145 => cell.rotation = real_of(g),
                340 => cell.block = handle_in(g),
                2 => pieces.push_str(&g.1),
                1 => {
                    pieces.push_str(&g.1);
                    cell.text = mitcad_dxf::unicode_escapes(&pieces);
                    pieces.clear();
                }
                _ => {}
            }
        }
        if row_heights.is_empty() || column_widths.is_empty() {
            return Err(Skip::Defect("no rows or no columns".to_string()));
        }
        if direction == [0.0, 0.0] {
            direction = [1.0, 0.0];
        }
        Ok(EntityKind::Table(Box::new(TableEntity {
            block,
            at: self.wcs(record, 10)?,
            direction,
            style,
            row_heights,
            column_widths,
            cells,
            extra: groups,
        })))
    }

    /// A `MLEADERSTYLE` object, named as its dictionary names it.
    pub(super) fn mleader_style(
        &mut self,
        record: &Record<'_>,
        names: &HashMap<Handle, String>,
    ) -> bool {
        let file = handle_of(record, 5);
        let Some(name) = file.and_then(|h| names.get(&h).cloned()) else {
            return false;
        };
        let (attached, rest) = split_attached(record.pairs, 5);
        let mut style = MLeaderStyle {
            handle: Handle::NONE,
            name,
            description: String::new(),
            content_type: 2,
            leader_type: 1,
            landing: true,
            landing_gap: 0.0,
            dogleg: true,
            dogleg_length: 0.0,
            arrow: None,
            arrow_size: 0.0,
            text_style: None,
            text_height: 0.0,
            block: None,
            scale: 1.0,
            extra: Default::default(),
            attached,
        };
        let byte = |g: &RawGroup, default: u8| u8::try_from(int_of(g)).unwrap_or(default);
        for g in &rest {
            match g.0 {
                100 => {}
                3 => style.description = g.1.clone(),
                170 => style.content_type = byte(g, 2),
                173 => style.leader_type = byte(g, 1),
                290 => style.landing = int_of(g) != 0,
                42 => style.landing_gap = real_of(g),
                291 => style.dogleg = int_of(g) != 0,
                43 => style.dogleg_length = real_of(g),
                341 => style.arrow = handle_in(g),
                44 => style.arrow_size = real_of(g),
                342 => style.text_style = handle_in(g),
                45 => style.text_height = real_of(g),
                343 => style.block = handle_in(g),
                142 => style.scale = real_of(g),
                code => {
                    if let Ok(code) = u16::try_from(code) {
                        style.extra.insert(code, dxf_value(g.0, &g.1));
                    }
                }
            }
        }
        style.handle = self.claim(file);
        self.drafting.tables_mut().mleader_styles.insert(style);
        true
    }

    /// A `TABLESTYLE` object, named as its dictionary names it: its
    /// margins and the cell styles of its data, header and title rows.
    pub(super) fn table_style(
        &mut self,
        record: &Record<'_>,
        names: &HashMap<Handle, String>,
    ) -> bool {
        let file = handle_of(record, 5);
        let Some(name) = file.and_then(|h| names.get(&h).cloned()) else {
            return false;
        };
        let (attached, rest) = split_attached(record.pairs, 5);
        let mut style = TableStyle {
            handle: Handle::NONE,
            name,
            description: String::new(),
            flow: 0,
            flags: 0,
            horizontal_margin: 0.0,
            vertical_margin: 0.0,
            no_title: false,
            no_header: false,
            cells: Vec::new(),
            extra: Default::default(),
            attached,
        };
        for g in &rest {
            if g.0 == 7 {
                let text_style = self.style(Some(g.1.as_str()));
                style.cells.push(TableCellStyle {
                    text_style,
                    text_height: 0.0,
                    alignment: 1,
                    text_color: Default::default(),
                    fill_color: Default::default(),
                    filled: false,
                });
                continue;
            }
            match (g.0, style.cells.last_mut()) {
                (140, Some(cell)) => cell.text_height = real_of(g),
                (170, Some(cell)) => {
                    cell.alignment = u8::try_from(int_of(g))
                        .ok()
                        .filter(|a| (1..=9).contains(a))
                        .unwrap_or(1);
                }
                (62, Some(cell)) => cell.text_color = color_index(int_of(g)),
                (63, Some(cell)) => cell.fill_color = color_index(int_of(g)),
                (283, Some(cell)) => cell.filled = int_of(g) != 0,
                (100, _) => {}
                (3, None) => style.description = g.1.clone(),
                (70, None) => style.flow = u8::try_from(int_of(g)).unwrap_or(0),
                (71, None) => style.flags = u16::try_from(int_of(g)).unwrap_or(0),
                (40, None) => style.horizontal_margin = real_of(g),
                (41, None) => style.vertical_margin = real_of(g),
                (280, None) => style.no_title = int_of(g) != 0,
                (281, None) => style.no_header = int_of(g) != 0,
                (code, _) => {
                    if let Ok(code) = u16::try_from(code) {
                        style
                            .extra
                            .entry(code)
                            .or_insert_with(|| dxf_value(g.0, &g.1));
                    }
                }
            }
        }
        style.handle = self.claim(file);
        self.drafting.tables_mut().table_styles.insert(style);
        true
    }
}
