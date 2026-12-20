// SPDX-License-Identifier: MIT
//! A multileader in a version without multileaders (R2000 and R2004,
//! mitcad#4877): the format's older equivalent. Each of its leader lines
//! becomes a `LEADER` (its arrowhead, its straight lines or spline, the
//! dogleg as the leader's hook line) and its content a multiline text or
//! a block reference, associated as the format associates a leader with
//! its annotation: the leader names the content (340, with its creation
//! kind, 73) and the content lists its leaders among its reactors. The
//! arrowhead's block and size and the multileader's scale go as the
//! leader's overrides of its dimension style (`ACAD` `DSTYLE`: DIMLDRBLK
//! 341, DIMASZ 41, DIMSCALE 40). The entities are no longer annotative:
//! the older form is the multileader as it is drawn now.

use crate::dimension::style::set_override;
use crate::entity::{Entity, EntityKind, Insert, Leader, MText};
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderContent};
use crate::raw::{Attached, RawGroup};
use crate::tables::DxfValue;

/// A leader line: its vertices (from its arrow on) and its hook line's
/// direction when it has one.
type LeaderLine = (Vec<[f64; 2]>, Option<[f64; 2]>);

/// The entities that stand for the multileader `e` (`m` its multileader):
/// its content first, then its leaders, each with a new handle from
/// `next`; the leaders take the dimension style `dim_style`.
pub(super) fn older_form(
    e: &Entity,
    m: &MLeader,
    dim_style: Handle,
    next: &mut impl FnMut() -> Handle,
) -> Vec<Entity> {
    let made = |handle: Handle, kind: EntityKind, attached: Attached| {
        let mut common = e.common.clone();
        common.annotative = None;
        common.attached = attached;
        Entity {
            handle,
            common,
            kind,
            text_face: None,
            constrained_by: Vec::new(),
            clip_area: None,
        }
    };
    let mut lines: Vec<LeaderLine> = Vec::new();
    if m.leader_type != 0 {
        for branch in &m.leaders {
            let [dx, dy] = branch.direction;
            let length = dx.hypot(dy);
            let hook = if m.dogleg && branch.dogleg_length > 0.0 && length > 0.0 {
                Some([dx / length, dy / length])
            } else {
                None
            };
            for line in &branch.lines {
                let mut vertices = line.clone();
                if vertices.last() != Some(&branch.landing) {
                    vertices.push(branch.landing);
                }
                if let Some([ux, uy]) = hook {
                    let [x, y] = branch.landing;
                    let d = branch.dogleg_length;
                    vertices.push([x + ux * d, y + uy * d]);
                }
                if vertices.len() >= 2 {
                    lines.push((vertices, hook));
                }
            }
        }
    }
    let content = match &m.content {
        MLeaderContent::Nothing => None,
        _ => Some(next()),
    };
    let handles: Vec<Handle> = lines.iter().map(|_| next()).collect();
    let mut out = Vec::with_capacity(lines.len() + 1);
    // What a leader's annotation is (73): a text 0, a block reference 2,
    // none 3; a text's size (40, 41).
    let mut annotation = "3";
    let mut size = Vec::new();
    match (&m.content, content) {
        (
            MLeaderContent::Text {
                text,
                at,
                height,
                style,
                width,
                attachment,
                rotation,
            },
            Some(h),
        ) => {
            annotation = "0";
            size.extend([
                RawGroup::new(40, format!("{height}")),
                RawGroup::new(41, format!("{width}")),
            ]);
            let text = MText {
                at: *at,
                height: *height,
                width: *width,
                attachment: *attachment,
                rotation: *rotation,
                style: *style,
                text: text.clone(),
                line_spacing: 1.0,
                ..MText::default()
            };
            let attached = Attached {
                reactors: handles.clone(),
                ..Attached::default()
            };
            out.push(made(h, EntityKind::MText(text), attached));
        }
        (
            MLeaderContent::Block {
                block,
                at,
                scale,
                rotation,
            },
            Some(h),
        ) => {
            annotation = "2";
            let insert = Insert {
                block: *block,
                at: *at,
                scale: *scale,
                rotation: *rotation,
                columns: 1,
                rows: 1,
                column_spacing: 0.0,
                row_spacing: 0.0,
                attributes: Vec::new(),
                extent: None,
            };
            let attached = Attached {
                reactors: handles.clone(),
                ..Attached::default()
            };
            out.push(made(h, EntityKind::Insert(insert), attached));
        }
        _ => {}
    }
    for ((vertices, hook), h) in lines.into_iter().zip(handles) {
        let [ux, uy] = hook.unwrap_or([1.0, 0.0]);
        // In the order of the format's own leaders: 73, 74, 40, 41, then
        // the hook line's direction.
        let mut extra = vec![RawGroup::new(73, annotation), RawGroup::new(74, "1")];
        extra.extend(size.iter().cloned());
        extra.extend([
            RawGroup::new(211, format!("{ux}")),
            RawGroup::new(221, format!("{uy}")),
            RawGroup::new(231, "0"),
        ]);
        let leader = Leader {
            vertices,
            arrow: true,
            spline: m.leader_type == 2,
            style: dim_style,
            annotation: content,
            hookline: hook.is_some(),
            extra,
        };
        let mut attached = Attached::default();
        set_override(&mut attached, 40, Some(&DxfValue::Real(m.scale)));
        set_override(&mut attached, 41, Some(&DxfValue::Real(m.arrow_size)));
        if let Some(arrow) = m.arrow {
            set_override(&mut attached, 341, Some(&DxfValue::Text(arrow.hex())));
        }
        out.push(made(h, EntityKind::Leader(leader), attached));
    }
    out
}
