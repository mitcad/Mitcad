// SPDX-License-Identifier: MIT
//! The values Quick Select's dialog offers for a property (mitcad#5453):
//! where a property has a set of values in the drawing, its value is
//! chosen from them; otherwise it is typed.
//!
//! - **Layer**: the drawing's layers by name.
//! - **Line type**: `ByLayer`, `ByBlock`, then the drawing's line types.
//! - **Line weight**: `ByLayer`, `ByBlock`, `Default`, then the standard
//!   weights in millimeters.
//! - **Color**: `ByLayer`, `ByBlock`, the standard colors by name, then the
//!   other colors the entities looked at have (`Color 30`, `#rrggbb`).
//! - **Transparency**: `ByLayer` and `ByBlock` (a percentage is typed).
//! - **Name**: a block reference's blocks (not the program's own, whose
//!   names start with `*`), a hatch's patterns the hatches looked at have,
//!   an image's files.
//! - **Style**: the styles of the type's style table (text, dimension,
//!   multileader, table or multiline styles).
//! - Every other property (numbers, texts, points) is typed: none.
//!
//! Each value is written as Quick Select reads it back
//! ([`super::parse_color`], [`super::parse_lineweight`]). The entities
//! looked at are those of the type (every type when none is given) in the
//! space, or among `within` (the selection Quick Select applies to).

use std::collections::BTreeSet;

use crate::entity::{Color, Entity, EntityKind, STANDARD_LINEWEIGHTS};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::tables::TableEntry;

/// The most values a list offers; a property with more is typed.
pub const MOST_VALUES: usize = 1000;

/// The standard colors by the names Quick Select reads (index 1 to 7).
const STANDARD_COLORS: [&str; 7] = ["Red", "Yellow", "Green", "Cyan", "Blue", "Magenta", "White"];

/// A color as Quick Select reads it back.
pub fn color_text(color: Color) -> String {
    match color {
        Color::ByLayer => "ByLayer".to_string(),
        Color::ByBlock => "ByBlock".to_string(),
        Color::Index(i @ 1..=7) => STANDARD_COLORS[usize::from(i - 1)].to_string(),
        Color::Index(i) => format!("Color {i}"),
        Color::Rgb([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

/// Calls `f` with each entity of the type (None: of every type) in the
/// space, or among `within`.
fn each_entity<'a>(
    drafting: &'a Drafting,
    space: &SpaceId,
    kind: Option<&str>,
    within: Option<&[Handle]>,
    mut f: impl FnMut(&'a Entity),
) {
    let Some(store) = drafting.space(space) else {
        return;
    };
    let of_kind = |e: &Entity| kind.is_none_or(|k| e.kind.dxf_name().eq_ignore_ascii_case(k));
    match within {
        Some(handles) => {
            for e in handles.iter().filter_map(|h| store.get(*h)) {
                let e: &'a Entity = e;
                if of_kind(e) {
                    f(e);
                }
            }
        }
        None => {
            for chunk in store.chunks() {
                for e in chunk.items() {
                    let e: &'a Entity = e;
                    if of_kind(e) {
                        f(e);
                    }
                }
            }
        }
    }
}

/// Names sorted as a list shows them (in any case), each once.
fn sorted_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !name.is_empty() && !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out.sort_by_key(|n| n.to_lowercase());
    out
}

/// `first`, then `rest` without those `first` has already (in any case).
fn after(first: &[&str], rest: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = first.iter().map(|s| s.to_string()).collect();
    out.extend(
        rest.into_iter()
            .filter(|r| !first.iter().any(|f| f.eq_ignore_ascii_case(r))),
    );
    out
}

/// The values Quick Select's dialog offers for `property` of the entities
/// of `kind` (None: every type) in a space or among `within`; empty where
/// the value is typed.
pub fn values(
    drafting: &Drafting,
    space: &SpaceId,
    kind: Option<&str>,
    property: &str,
    within: Option<&[Handle]>,
) -> Vec<String> {
    let tables = &drafting.tables;
    let upper = kind.map(str::to_uppercase);
    let mut out = match property.trim().to_lowercase().as_str() {
        "layer" => sorted_names(tables.layers.iter().map(TableEntry::name)),
        "linetype" => after(
            &["ByLayer", "ByBlock"],
            sorted_names(tables.linetypes.iter().map(TableEntry::name)),
        ),
        "lineweight" => {
            let mut out: Vec<String> = ["ByLayer", "ByBlock", "Default"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            out.extend(
                STANDARD_LINEWEIGHTS
                    .iter()
                    .map(|w| format!("{:.2} mm", f64::from(*w) / 100.0)),
            );
            out
        }
        "transparency" => vec!["ByLayer".to_string(), "ByBlock".to_string()],
        "color" => {
            let mut out: Vec<String> = [Color::ByLayer, Color::ByBlock]
                .into_iter()
                .chain((1..=7).map(Color::Index))
                .map(color_text)
                .collect();
            // The other colors the entities have: indexes in order, then
            // true colors.
            let mut indexes = BTreeSet::new();
            let mut rgbs = BTreeSet::new();
            each_entity(drafting, space, kind, within, |e| match e.common.color {
                Color::Index(i) if i > 7 => {
                    indexes.insert(i);
                }
                Color::Rgb(rgb) => {
                    rgbs.insert(rgb);
                }
                _ => {}
            });
            out.extend(indexes.into_iter().map(|i| color_text(Color::Index(i))));
            out.extend(rgbs.into_iter().map(|rgb| color_text(Color::Rgb(rgb))));
            out
        }
        "name" => match upper.as_deref() {
            Some("INSERT") => sorted_names(
                tables
                    .blocks
                    .iter()
                    .filter(|b| !b.anonymous && !b.name.starts_with('*'))
                    .map(TableEntry::name),
            ),
            Some("IMAGE") => sorted_names(tables.image_defs.iter().map(TableEntry::name)),
            Some("HATCH") => {
                let mut patterns: Vec<&str> = Vec::new();
                each_entity(drafting, space, kind, within, |e| {
                    if let EntityKind::Hatch(h) = &e.kind {
                        patterns.push(h.pattern.as_str());
                    }
                });
                sorted_names(patterns)
            }
            _ => Vec::new(),
        },
        "style" => match upper.as_deref() {
            Some("TEXT" | "MTEXT" | "ATTDEF") => {
                sorted_names(tables.text_styles.iter().map(TableEntry::name))
            }
            Some("DIMENSION" | "ARC_DIMENSION" | "LEADER" | "TOLERANCE") => {
                sorted_names(tables.dim_styles.iter().map(TableEntry::name))
            }
            Some("MULTILEADER") => sorted_names(tables.mleader_styles.iter().map(TableEntry::name)),
            Some("ACAD_TABLE") => sorted_names(tables.table_styles.iter().map(TableEntry::name)),
            Some("MLINE") => sorted_names(tables.mline_styles.iter().map(TableEntry::name)),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if out.len() > MOST_VALUES {
        out.clear();
    }
    out
}

#[cfg(test)]
#[path = "choices_tests.rs"]
mod tests;
