// SPDX-License-Identifier: MIT
//! Leaders, multileaders and tables written (mitcad#4744, mitcad#4748).
//! A multileader's and a table's groups are the file's (`extra`), each
//! value MitCad holds set where it changed; one whose parts no longer
//! match the file's (another number of leaders, lines, points, rows,
//! columns or cells, or another content) and one made in MitCad are
//! written anew from MitCad's fields. A leader's own groups are
//! written from its fields, the file's others (`extra`) among them.

use super::annotative::set_real;
use super::{W, chunks, g, gh, gi, gp, gr, real};
use crate::entity::Leader;
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderContent, TableEntity};
use crate::raw::RawGroup;

fn real_of(g: &RawGroup) -> f64 {
    g.1.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn int_of(g: &RawGroup) -> i64 {
    let t = g.1.trim();
    t.parse::<i64>()
        .ok()
        .or_else(|| {
            t.parse::<f64>()
                .ok()
                .filter(|v| v.fract() == 0.0)
                .map(|v| v as i64)
        })
        .unwrap_or(0)
}

fn set_int(group: &mut RawGroup, value: i64) {
    if int_of(group) != value {
        group.1 = value.to_string();
    }
}

fn set_handle(group: &mut RawGroup, h: Handle) {
    if Handle::parse_hex(&group.1) != Some(h) {
        group.1 = h.hex();
    }
}

/// Where a multileader's groups are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    Top,
    Context,
    Leader,
    Line,
}

/// The depth each group of a multileader's is at (markers at the depth
/// they open or close).
fn depths(groups: &[RawGroup]) -> Vec<Depth> {
    let mut depth = Depth::Top;
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let marker = g.1.trim();
        let here = depth;
        match (g.0, marker) {
            (300, "CONTEXT_DATA{") => depth = Depth::Context,
            (302, "LEADER{") if depth == Depth::Context => depth = Depth::Leader,
            (304, "LEADER_LINE{") if depth == Depth::Leader => depth = Depth::Line,
            (305, "}") if depth == Depth::Line => depth = Depth::Leader,
            (303, "}") if depth == Depth::Leader => depth = Depth::Context,
            (301, "}") if depth == Depth::Context => depth = Depth::Top,
            _ => {}
        }
        // A marker belongs to neither side: Top stands for it.
        let is_marker = here != depth;
        out.push(if is_marker { Depth::Top } else { here });
    }
    out
}

/// A multileader's parts as its groups have them: the points of each
/// leader's lines, whether it has a text or a block.
fn shape(groups: &[RawGroup]) -> (Vec<Vec<usize>>, bool, bool) {
    let mut leaders: Vec<Vec<usize>> = Vec::new();
    let mut depth = Depth::Top;
    let (mut has_text, mut text_empty, mut has_block) = (false, true, false);
    for g in groups {
        match (g.0, g.1.trim()) {
            (300, "CONTEXT_DATA{") => {
                depth = Depth::Context;
                continue;
            }
            (302, "LEADER{") if depth == Depth::Context => {
                depth = Depth::Leader;
                leaders.push(Vec::new());
                continue;
            }
            (304, "LEADER_LINE{") if depth == Depth::Leader => {
                depth = Depth::Line;
                if let Some(l) = leaders.last_mut() {
                    l.push(0);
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
        match (depth, g.0) {
            (Depth::Context, 290) => has_text = int_of(g) != 0,
            (Depth::Context, 304) => text_empty &= g.1.is_empty(),
            (Depth::Context, 296) => has_block = int_of(g) != 0,
            (Depth::Line, 10) => {
                if let Some(n) = leaders.last_mut().and_then(|l| l.last_mut()) {
                    *n += 1;
                }
            }
            _ => {}
        }
    }
    (leaders, has_text && !text_empty, has_block)
}

impl W<'_> {
    pub(super) fn leader_groups(&self, l: &Leader) -> Vec<RawGroup> {
        let early = |code: i32| matches!(code, 73 | 74 | 40 | 41);
        let mut out = vec![
            g(100, "AcDbLeader"),
            g(3, self.dim_style_name(l.style)),
            gi(71, i64::from(l.arrow)),
            gi(72, i64::from(l.spline)),
        ];
        out.extend(l.extra.iter().filter(|x| early(x.0)).cloned());
        out.push(gi(75, i64::from(l.hookline)));
        out.push(gi(76, l.vertices.len() as i64));
        for v in &l.vertices {
            gp(&mut out, 10, *v);
        }
        out.extend(l.extra.iter().filter(|x| !early(x.0) && x.0 < 200).cloned());
        if let Some(a) = l.annotation {
            out.push(gh(340, a));
        }
        out.extend(l.extra.iter().filter(|x| x.0 >= 200).cloned());
        out
    }

    pub(super) fn mleader_groups(&self, m: &MLeader) -> Vec<RawGroup> {
        let (leaders, has_text, has_block) = shape(&m.extra);
        let same_shape = !m.extra.is_empty()
            && leaders.len() == m.leaders.len()
            && leaders.iter().zip(&m.leaders).all(|(counts, branch)| {
                counts.len() == branch.lines.len()
                    && counts
                        .iter()
                        .zip(&branch.lines)
                        .all(|(n, line)| *n == line.len())
            })
            && match &m.content {
                MLeaderContent::Text { .. } => has_text,
                MLeaderContent::Block { .. } => has_block && !has_text,
                MLeaderContent::Nothing => !has_text && !has_block,
            };
        if same_shape {
            self.mleader_patched(m)
        } else {
            self.mleader_new(m)
        }
    }

    /// A multileader's file groups with MitCad's values set.
    fn mleader_patched(&self, m: &MLeader) -> Vec<RawGroup> {
        let mut out = m.extra.clone();
        // The text first: its pieces may change in number.
        if let MLeaderContent::Text { text, .. } = &m.content {
            let at = depths(&out);
            if let Some(i) = (0..out.len()).find(|&i| at[i] == Depth::Context && out[i].0 == 304) {
                let mut end = i;
                while end < out.len() && out[end].0 == 304 && at[end] == Depth::Context {
                    end += 1;
                }
                let current: String = out[i..end].iter().map(|x| x.1.as_str()).collect();
                if mitcad_dxf::unicode_escapes(&current) != *text {
                    let pieces: Vec<RawGroup> =
                        chunks(text).into_iter().map(|c| g(304, c)).collect();
                    out.splice(i..end, pieces);
                }
            }
        }
        let at = depths(&out);
        let (mut leader, mut line, mut point) = (0usize, 0usize, 0usize);
        let mut has_140 = false;
        for i in 0..out.len() {
            let code = out[i].0;
            if at[i] == Depth::Top {
                match (code, out[i].1.trim()) {
                    (302, "LEADER{") => line = 0,
                    (303, "}") => leader += 1,
                    (304, "LEADER_LINE{") => point = 0,
                    (305, "}") => line += 1,
                    _ => {}
                }
            }
            match at[i] {
                Depth::Top => match code {
                    340 => set_handle(&mut out[i], m.style),
                    170 => set_int(&mut out[i], i64::from(m.leader_type)),
                    290 => set_int(&mut out[i], i64::from(m.landing)),
                    291 => set_int(&mut out[i], i64::from(m.dogleg)),
                    342 => {
                        if let Some(a) = m.arrow {
                            set_handle(&mut out[i], a);
                        }
                    }
                    _ => {}
                },
                Depth::Context => match code {
                    40 => set_real(&mut out[i], m.scale),
                    140 => {
                        has_140 = true;
                        set_real(&mut out[i], m.arrow_size);
                    }
                    145 => set_real(&mut out[i], m.landing_gap),
                    _ => patch_content(&mut out, i, &m.content),
                },
                Depth::Leader => {
                    if let Some(b) = m.leaders.get(leader) {
                        match code {
                            10 => set_real(&mut out[i], b.landing[0]),
                            20 => set_real(&mut out[i], b.landing[1]),
                            11 => set_real(&mut out[i], b.direction[0]),
                            21 => set_real(&mut out[i], b.direction[1]),
                            40 => set_real(&mut out[i], b.dogleg_length),
                            _ => {}
                        }
                    }
                }
                Depth::Line => {
                    let p = m
                        .leaders
                        .get(leader)
                        .and_then(|b| b.lines.get(line))
                        .and_then(|l| l.get(point))
                        .copied();
                    match (code, p) {
                        (10, Some(p)) => set_real(&mut out[i], p[0]),
                        (20, Some(p)) => {
                            set_real(&mut out[i], p[1]);
                            point += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        if !has_140 && let Some(i) = (0..out.len()).find(|&i| at[i] == Depth::Top && out[i].0 == 42)
        {
            // The arrows' size of the multileader's own groups.
            set_real(&mut out[i], m.arrow_size);
        }
        out
    }

    /// A multileader's groups made from MitCad's fields.
    fn mleader_new(&self, m: &MLeader) -> Vec<RawGroup> {
        let mut out = vec![
            g(100, "AcDbMLeader"),
            gi(270, 2),
            g(300, "CONTEXT_DATA{"),
            gr(40, m.scale),
        ];
        let base = match &m.content {
            MLeaderContent::Text { at, .. } | MLeaderContent::Block { at, .. } => *at,
            MLeaderContent::Nothing => m.leaders.first().map_or([0.0, 0.0], |b| b.landing),
        };
        gp(&mut out, 10, base);
        let (height, has_text) = match &m.content {
            MLeaderContent::Text { height, .. } => (*height, true),
            _ => (0.0, false),
        };
        out.extend([
            gr(41, height),
            gr(140, m.arrow_size),
            gr(145, m.landing_gap),
            gi(174, 1),
            gi(175, 1),
            gi(176, 0),
            gi(177, 0),
            gi(290, i64::from(has_text)),
        ]);
        if let MLeaderContent::Text {
            text,
            at,
            style,
            width,
            attachment,
            rotation,
            ..
        } = &m.content
        {
            for piece in chunks(text) {
                out.push(g(304, piece));
            }
            out.extend([gr(11, 0.0), gr(21, 0.0), gr(31, 1.0), gh(340, *style)]);
            gp(&mut out, 12, *at);
            gp(&mut out, 13, [rotation.cos(), rotation.sin()]);
            out.extend([
                gr(42, *rotation),
                gr(43, *width),
                gr(44, 0.0),
                gr(45, 1.0),
                gi(170, 1),
                // The text's color: by block (a color value, its method in
                // the high byte).
                gi(90, -1_056_964_608),
                gi(171, i64::from(*attachment)),
                gi(172, 5),
                gr(141, 0.0),
                gi(92, 0),
                gi(291, 0),
                gi(292, 0),
                gi(173, 0),
                gi(293, 0),
                gr(142, 0.0),
                gr(143, 0.0),
                gi(294, 0),
                gi(295, 0),
            ]);
        }
        let has_block = matches!(m.content, MLeaderContent::Block { .. });
        out.push(gi(296, i64::from(has_block)));
        if let MLeaderContent::Block {
            block,
            at,
            scale,
            rotation,
        } = &m.content
        {
            out.push(gh(341, *block));
            // The block's normal.
            out.extend([gr(14, 0.0), gr(24, 0.0), gr(34, 1.0)]);
            gp(&mut out, 15, *at);
            out.extend([gr(16, scale[0]), gr(26, scale[1]), gr(36, 1.0)]);
            out.push(gr(46, *rotation));
            out.push(gi(93, 0));
        }
        gp(&mut out, 110, [0.0, 0.0]);
        gp(&mut out, 111, [1.0, 0.0]);
        gp(&mut out, 112, [0.0, 1.0]);
        out.push(gi(297, 0));
        for (i, b) in m.leaders.iter().enumerate() {
            out.extend([g(302, "LEADER{"), gi(290, 1), gi(291, 1)]);
            gp(&mut out, 10, b.landing);
            gp(&mut out, 11, b.direction);
            out.push(gi(90, i as i64));
            out.push(gr(40, b.dogleg_length));
            for (j, line) in b.lines.iter().enumerate() {
                out.push(g(304, "LEADER_LINE{"));
                for p in line {
                    gp(&mut out, 10, *p);
                }
                out.push(gi(91, j as i64));
                out.push(g(305, "}"));
            }
            out.extend([gi(271, 0), g(303, "}")]);
        }
        out.extend([gi(272, 9), gi(273, 9), g(301, "}")]);
        out.extend([
            gh(340, m.style),
            gi(90, 0),
            gi(170, i64::from(m.leader_type)),
            gi(91, -1_056_964_608),
            gi(171, -2),
            gi(290, i64::from(m.landing)),
            gi(291, i64::from(m.dogleg)),
            gr(41, m.leaders.first().map_or(0.0, |b| b.dogleg_length)),
        ]);
        if let Some(a) = m.arrow {
            out.push(gh(342, a));
        }
        out.push(gr(42, m.arrow_size));
        out.push(gi(
            172,
            match m.content {
                MLeaderContent::Text { .. } => 2,
                MLeaderContent::Block { .. } => 1,
                MLeaderContent::Nothing => 0,
            },
        ));
        out
    }

    /// A multileader's context data, without its `CONTEXT_DATA{` markers:
    /// what its annotative context data object holds after its scale
    /// (mitcad#4877).
    pub(super) fn mleader_context(&self, m: &MLeader) -> Vec<RawGroup> {
        let groups = self.mleader_groups(m);
        let Some(start) = groups
            .iter()
            .position(|x| x.0 == 300 && x.1.trim() == "CONTEXT_DATA{")
        else {
            return Vec::new();
        };
        let end = groups[start + 1..]
            .iter()
            .position(|x| x.0 == 301 && x.1.trim() == "}")
            .map_or(groups.len(), |p| start + 1 + p);
        groups[start + 1..end].to_vec()
    }

    pub(super) fn table_groups(&self, t: &TableEntity) -> Vec<RawGroup> {
        let rows = t.extra.iter().filter(|x| x.0 == 141).count();
        let columns = t.extra.iter().filter(|x| x.0 == 142).count();
        let cells = t.extra.iter().filter(|x| x.0 == 171).count();
        if !t.extra.is_empty()
            && rows == t.row_heights.len()
            && columns == t.column_widths.len()
            && cells == t.cells.len()
        {
            self.table_patched(t)
        } else {
            self.table_new(t)
        }
    }

    fn table_patched(&self, t: &TableEntity) -> Vec<RawGroup> {
        let mut out = t.extra.clone();
        // The reference's block and place: its first 2 and 10, 20.
        if let Some(b) = t.block
            && let Some(x) = out.iter_mut().find(|x| x.0 == 2)
        {
            let name = self.block_name(b);
            if x.1.trim() != name {
                x.1 = name;
            }
        }
        if let Some(x) = out.iter_mut().find(|x| x.0 == 10) {
            set_real(x, t.at[0]);
        }
        if let Some(x) = out.iter_mut().find(|x| x.0 == 20) {
            set_real(x, t.at[1]);
        }
        let mut in_table = false;
        let (mut row, mut column) = (0usize, 0usize);
        let mut cell: Option<usize> = None;
        // Where the current cell's text pieces start.
        let mut pieces_from: Option<usize> = None;
        let mut i = 0;
        while i < out.len() {
            let code = out[i].0;
            if code == 100 {
                in_table = out[i].1.trim() == "AcDbTable";
                i += 1;
                continue;
            }
            if !in_table {
                i += 1;
                continue;
            }
            if code == 171 {
                cell = Some(cell.map_or(0, |c| c + 1));
                pieces_from = None;
                i += 1;
                continue;
            }
            match cell.and_then(|c| t.cells.get(c)) {
                None => match code {
                    342 => set_handle(&mut out[i], t.style),
                    11 => set_real(&mut out[i], t.direction[0]),
                    21 => set_real(&mut out[i], t.direction[1]),
                    141 => {
                        if let Some(h) = t.row_heights.get(row) {
                            set_real(&mut out[i], *h);
                        }
                        row += 1;
                    }
                    142 => {
                        if let Some(w) = t.column_widths.get(column) {
                            set_real(&mut out[i], *w);
                        }
                        column += 1;
                    }
                    _ => {}
                },
                Some(c) => match code {
                    173 => set_int(&mut out[i], i64::from(c.merged)),
                    175 => set_int(&mut out[i], i64::from(c.span[0])),
                    176 => set_int(&mut out[i], i64::from(c.span[1])),
                    145 => set_real(&mut out[i], c.rotation),
                    340 => {
                        if let Some(b) = c.block {
                            set_handle(&mut out[i], b);
                        }
                    }
                    2 => {
                        if pieces_from.is_none() {
                            pieces_from = Some(i);
                        }
                    }
                    1 => {
                        let from = pieces_from.take().unwrap_or(i);
                        let current: String = out[from..=i].iter().map(|x| x.1.as_str()).collect();
                        if mitcad_dxf::unicode_escapes(&current) != c.text {
                            let pieces = chunks(&c.text);
                            let (last, rest) =
                                pieces.split_last().map_or(("", &[][..]), |(l, r)| (*l, r));
                            let mut new: Vec<RawGroup> = rest.iter().map(|p| g(2, *p)).collect();
                            new.push(g(1, last));
                            let n = new.len();
                            out.splice(from..=i, new);
                            i = from + n;
                            continue;
                        }
                    }
                    _ => {}
                },
            }
            i += 1;
        }
        out
    }

    fn table_new(&self, t: &TableEntity) -> Vec<RawGroup> {
        let mut out = vec![g(100, "AcDbBlockReference")];
        if let Some(b) = t.block {
            out.push(g(2, self.block_name(b)));
        }
        gp(&mut out, 10, t.at);
        out.extend([g(100, "AcDbTable"), gi(280, 0), gh(342, t.style)]);
        if let Some(b) = t.block {
            out.push(gh(343, b));
        }
        gp(&mut out, 11, t.direction);
        out.extend([
            gi(90, 22),
            gi(91, t.row_heights.len() as i64),
            gi(92, t.column_widths.len() as i64),
            gi(93, 0),
            gi(94, 0),
            gi(95, 0),
            gi(96, 0),
        ]);
        out.extend(t.row_heights.iter().map(|h| gr(141, *h)));
        out.extend(t.column_widths.iter().map(|w| gr(142, *w)));
        for c in &t.cells {
            out.extend([
                gi(171, i64::from(c.kind)),
                gi(172, 0),
                gi(173, i64::from(c.merged)),
                gi(174, 0),
                gi(175, i64::from(c.span[0])),
                gi(176, i64::from(c.span[1])),
                gi(91, 0),
                gi(178, 0),
                gr(145, c.rotation),
            ]);
            match c.block {
                Some(b) => out.push(gh(340, b)),
                None => {
                    let pieces = chunks(&c.text);
                    let (last, rest) = pieces.split_last().map_or(("", &[][..]), |(l, r)| (*l, r));
                    out.extend(rest.iter().map(|p| g(2, *p)));
                    out.push(g(1, last));
                }
            }
        }
        out
    }
}

/// Sets a context data group of a multileader's content.
fn patch_content(out: &mut [RawGroup], i: usize, content: &MLeaderContent) {
    let code = out[i].0;
    match content {
        MLeaderContent::Text {
            at,
            height,
            style,
            width,
            attachment,
            rotation,
            ..
        } => match code {
            41 => set_real(&mut out[i], *height),
            340 => set_handle(&mut out[i], *style),
            12 => set_real(&mut out[i], at[0]),
            22 => set_real(&mut out[i], at[1]),
            13 => {
                let current = out
                    .get(i + 1)
                    .filter(|y| y.0 == 23)
                    .map(|y| real_of(y).atan2(real_of(&out[i])));
                if current != Some(*rotation) {
                    out[i].1 = real(rotation.cos());
                    if let Some(y) = out.get_mut(i + 1).filter(|y| y.0 == 23) {
                        y.1 = real(rotation.sin());
                    }
                }
            }
            42 => set_real(&mut out[i], *rotation),
            43 => set_real(&mut out[i], *width),
            171 => set_int(&mut out[i], i64::from(*attachment)),
            _ => {}
        },
        MLeaderContent::Block {
            block,
            at,
            scale,
            rotation,
        } => match code {
            341 => set_handle(&mut out[i], *block),
            15 => set_real(&mut out[i], at[0]),
            25 => set_real(&mut out[i], at[1]),
            16 => set_real(&mut out[i], scale[0]),
            26 => set_real(&mut out[i], scale[1]),
            46 => set_real(&mut out[i], *rotation),
            _ => {}
        },
        MLeaderContent::Nothing => {}
    }
}
