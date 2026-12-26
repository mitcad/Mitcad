// SPDX-License-Identifier: MIT
//! Select Similar (mitcad#5216): every entity of a space like the ones
//! given, as the established command has it: of their type (DXF's) and
//! alike in the properties compared ([`Compare`]; by default the layer
//! and the name: a block reference's block, a hatch's pattern, an image's
//! definition). An entity is like the given ones when it is like one of
//! them. Through the chunks' summaries, as Quick Select.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::summary::{kind_bit, summary};
use super::{blocked_layers, name_of, selectable_on, style_of};
use crate::entity::{Color, Entity, LinetypeRef, Lineweight, PlotStyleRef};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::tables::Tables;

/// A property Select Similar compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compare {
    Color,
    Layer,
    Linetype,
    LinetypeScale,
    Lineweight,
    PlotStyle,
    /// A text's, a dimension's, a leader's, a multileader's, a table's or
    /// a multiline's style.
    ObjectStyle,
    /// A block reference's block, a hatch's pattern, an image's
    /// definition.
    Name,
}

impl Compare {
    /// Every one, in the order its settings show them.
    pub const ALL: [Compare; 8] = [
        Compare::Color,
        Compare::Layer,
        Compare::Linetype,
        Compare::LinetypeScale,
        Compare::Lineweight,
        Compare::PlotStyle,
        Compare::ObjectStyle,
        Compare::Name,
    ];

    /// What it compares unless told otherwise: the layer and the name.
    pub const DEFAULT: [Compare; 2] = [Compare::Layer, Compare::Name];

    /// What the JSON and the command line know it by.
    pub fn id(self) -> &'static str {
        match self {
            Compare::Color => "color",
            Compare::Layer => "layer",
            Compare::Linetype => "linetype",
            Compare::LinetypeScale => "linetype_scale",
            Compare::Lineweight => "lineweight",
            Compare::PlotStyle => "plot_style",
            Compare::ObjectStyle => "object_style",
            Compare::Name => "name",
        }
    }

    /// Its name as the UI shows it.
    pub fn label(self) -> &'static str {
        match self {
            Compare::Color => "Color",
            Compare::Layer => "Layer",
            Compare::Linetype => "Line Type",
            Compare::LinetypeScale => "Line Type Scale",
            Compare::Lineweight => "Line Weight",
            Compare::PlotStyle => "Plot Style",
            Compare::ObjectStyle => "Object Style",
            Compare::Name => "Name",
        }
    }

    /// By its id.
    pub fn of_id(id: &str) -> Option<Compare> {
        Compare::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// What two entities share when they are alike: their type and each
/// property compared (None where it is not).
#[derive(PartialEq, Eq, Hash)]
struct Key<'a> {
    kind: &'a str,
    color: Option<Color>,
    layer: Option<Handle>,
    linetype: Option<LinetypeRef>,
    scale: Option<u64>,
    weight: Option<Lineweight>,
    plot: Option<PlotStyleRef>,
    style: Option<Option<Handle>>,
    name: Option<Option<&'a str>>,
}

fn key<'a>(e: &'a Entity, tables: &'a Tables, compare: &[Compare]) -> Key<'a> {
    let has = |c: Compare| compare.contains(&c);
    let c = &e.common;
    Key {
        kind: e.kind.dxf_name(),
        color: has(Compare::Color).then_some(c.color),
        layer: has(Compare::Layer).then_some(c.layer),
        linetype: has(Compare::Linetype).then_some(c.linetype),
        // The same scale typed twice is the same number.
        scale: has(Compare::LinetypeScale).then_some(c.linetype_scale.to_bits()),
        weight: has(Compare::Lineweight).then_some(c.lineweight),
        plot: has(Compare::PlotStyle).then_some(c.plot_style),
        style: has(Compare::ObjectStyle).then(|| style_of(&e.kind)),
        name: has(Compare::Name).then(|| name_of(&e.kind, tables)),
    }
}

/// Select Similar: the entities of a space like `sources` (of their type
/// and alike in `compare`), the sources among them, in draw order; never
/// one that cannot be selected. Refused, in words, for no source or one
/// the space does not have.
pub fn select_similar(
    drafting: &Drafting,
    space: &SpaceId,
    sources: &[Handle],
    compare: &[Compare],
) -> Result<Vec<Handle>, String> {
    let store = drafting
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    if sources.is_empty() {
        return Err("Select an entity at least.".to_string());
    }
    let tables = &drafting.tables;
    let blocked = blocked_layers(tables);
    let mut keys = HashSet::new();
    let mut bits = 0;
    let mut layers = HashSet::new();
    for h in sources {
        let e = store
            .get(*h)
            .ok_or_else(|| "Something selected is not in this space: select again.".to_string())?;
        keys.insert(key(e, tables, compare));
        bits |= kind_bit(&e.kind);
        layers.insert(e.common.layer);
    }
    let by_layer = compare.contains(&Compare::Layer);
    let mut out = Vec::new();
    for chunk in store.chunks() {
        let s = summary(&chunk);
        if !s.has_kind(bits) || s.all_layers_in(&blocked) || (by_layer && !s.has_layer_in(&layers))
        {
            continue;
        }
        out.extend(
            chunk
                .items()
                .iter()
                .filter(|e| {
                    kind_bit(&e.kind) & bits != 0
                        && selectable_on(e, &blocked, tables.block_edit.as_ref())
                        && keys.contains(&key(e, tables, compare))
                })
                .map(|e| e.handle),
        );
    }
    Ok(out)
}
