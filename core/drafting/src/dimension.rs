// SPDX-License-Identifier: MIT
//! Dimensions and dimension styles (mitcad#4745).
//!
//! A dimension is DXF's `DIMENSION` ([`crate::entity::Dimension`]: linear,
//! aligned, angular by two lines or three points, radius, diameter,
//! ordinate) or `ARC_DIMENSION` ([`crate::kinds::ArcDimension`]), its
//! points DXF's. A file's dimension keeps the block it was drawn with
//! (`*D…`) until it is edited; a dimension MitCad makes or edits has none
//! and is drawn by the sheets' dimension drawing ([`layout`]), so that
//! the drafting and the sheets draw dimensions by one standard.
//!
//! - [`style`]: the dimension variables, a style's with the overrides a
//!   dimension carries (DXF's `ACAD` `DSTYLE` extended data).
//! - [`value`]: what a dimension measures and how its value is written
//!   (decimals, zeros, separator, DIMPOST, tolerances and limits, its own
//!   text with `<>`).
//! - [`layout`]: the hook the sheets' layout is given by, and what a
//!   dimension is drawn with.
//! - [`make`]: the dimensions the commands make.
//! - [`follow`]: associativity: a dimension whose points are tied to
//!   entities ([`crate::entity::DimLink`]) follows them when they change.
//! - [`points`] and [`set_point`]: a dimension's points a grip takes hold
//!   of (its extension lines' origins, its dimension line or arc, its
//!   text) and what moving one does.
//! - [`style_edit`]: a dimension style's own variables changed and its
//!   dimensions drawn again with them (mitcad#5031).

pub mod follow;
pub mod layout;
pub mod make;
pub mod style;
pub mod value;
// A dimension style's own variables changed (mitcad#5031).
pub mod style_edit;

use mitcad_geom2d::geometry::P2;

use crate::entity::{DimKind, Dimension, EntityKind};
use crate::grips::GripKind;
use style::{dimension_of, dimension_of_mut};

/// The text's point among a dimension's points: DXF 11.
pub const TEXT: u8 = 11;

/// A dimension's points a grip takes hold of, in a fixed order per kind:
/// (its DXF group, where it is, what it is).
pub fn points(kind: &EntityKind) -> Vec<(u8, P2, GripKind)> {
    use GripKind::{Center, Definition, End, Text};
    let Some(d) = dimension_of(kind) else {
        return Vec::new();
    };
    let mut out: Vec<(u8, Option<P2>, GripKind)> = match kind {
        EntityKind::ArcDimension(_) => vec![
            (13, d.p13, End),
            (14, d.p14, End),
            (15, d.p15, Center),
            (10, Some(d.definition), Definition),
        ],
        _ => match d.kind {
            DimKind::Linear | DimKind::Aligned => vec![
                (13, d.p13, End),
                (14, d.p14, End),
                (10, Some(d.definition), Definition),
            ],
            DimKind::Angular => vec![
                (13, d.p13, End),
                (14, d.p14, End),
                (15, d.p15, End),
                (10, Some(d.definition), End),
                (16, d.p16, Definition),
            ],
            DimKind::Angular3Point => vec![
                (15, d.p15, Center),
                (13, d.p13, End),
                (14, d.p14, End),
                (10, Some(d.definition), Definition),
            ],
            DimKind::Radius => vec![(10, Some(d.definition), Center), (15, d.p15, End)],
            DimKind::Diameter => vec![(15, d.p15, End), (10, Some(d.definition), End)],
            DimKind::Ordinate => vec![(13, d.p13, End), (14, d.p14, Definition)],
        },
    };
    out.push((TEXT, Some(d.text_at), Text));
    out.into_iter()
        .filter_map(|(code, p, kind)| p.map(|p| (code, p, kind)))
        .collect()
}

/// A dimension's point by its DXF group.
pub fn point(d: &Dimension, code: u8) -> Option<P2> {
    match code {
        10 => Some(d.definition),
        11 => Some(d.text_at),
        13 => d.p13,
        14 => d.p14,
        15 => d.p15,
        16 => d.p16,
        _ => None,
    }
}

/// Sets a dimension's point without anything else.
fn put(d: &mut Dimension, code: u8, to: P2) {
    match code {
        10 => d.definition = to,
        11 => d.text_at = to,
        13 => d.p13 = Some(to),
        14 => d.p14 = Some(to),
        15 => d.p15 = Some(to),
        16 => d.p16 = Some(to),
        _ => {}
    }
}

/// Moves a dimension's point (by its DXF group) to `to`: the text is then
/// where it was put (moved from its own place); its dimension line moved
/// takes a text at its own place along. A point tied to an entity is no
/// longer tied. Its block is dropped and its measurement taken again
/// ([`refresh`]). False when it has no such point.
pub fn set_point(kind: &mut EntityKind, code: u8, to: P2) -> bool {
    let Some(d) = dimension_of_mut(kind) else {
        return false;
    };
    let Some(from) = point(d, code) else {
        return false;
    };
    put(d, code, to);
    if code == TEXT {
        d.text_moved = true;
    } else if !d.text_moved && moves_text(d, code) {
        d.text_at = [
            d.text_at[0] + to[0] - from[0],
            d.text_at[1] + to[1] - from[1],
        ];
    }
    d.links.retain(|l| l.point != code);
    refresh(kind);
    true
}

/// Whether moving a point of a dimension moves the text at its own place
/// with it: its dimension line or arc, its leader's end.
fn moves_text(d: &Dimension, code: u8) -> bool {
    match d.kind {
        DimKind::Linear | DimKind::Aligned => code == 10,
        DimKind::Angular => code == 16,
        DimKind::Angular3Point => code == 10,
        DimKind::Ordinate => code == 14,
        DimKind::Radius | DimKind::Diameter => false,
    }
}

/// A dimension changed: its file's block no longer fits it (it is drawn
/// by the layout) and its measurement is taken again.
pub fn refresh(kind: &mut EntityKind) {
    let measured = match kind {
        EntityKind::Dimension(d) => value::measure(d),
        EntityKind::ArcDimension(a) => value::measure_arc(a),
        _ => return,
    };
    if let Some(d) = dimension_of_mut(kind) {
        d.block = None;
        d.measurement = measured;
    }
}

#[cfg(test)]
mod tests;
