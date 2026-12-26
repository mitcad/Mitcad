// SPDX-License-Identifier: MIT
//! Quick Select and Select Similar (mitcad#5216): the entities of a space
//! selected by their properties.
//!
//! - **Quick Select** ([`quick_select`], [`Filter`]): what it applies to
//!   (the space the command runs in, or the current selection, [`Scope`]),
//!   an object type (every type, or one DXF type), a property of it (the
//!   common ones: layer, color, line type, line weight, line type scale,
//!   transparency; a block reference's, a hatch's or an image's name; a
//!   text's, a dimension's or a leader's style; and the type's own values
//!   as the Properties palette gives them, [`crate::properties::own_values`]),
//!   an [`Operator`] and a value typed as the command line reads it (in the
//!   drawing's units and formats), and how the result is applied
//!   ([`Apply`]: a new selection of what meets the condition, of what does
//!   not, or what meets it added to the selection).
//! - **Select Similar** ([`similar`]): every entity of the space like the
//!   ones given: of their type and alike in the properties compared.
//! - What a click and a window leave out, these leave out too: an entity
//!   that is not drawn (invisible, its layer off or frozen) or is on a
//!   locked layer ([`crate::select::selectable`]).
//! - **Scale**: each chunk of the space is summarized once by its content
//!   token (the kinds and layers it holds, `summary.rs`); a chunk without
//!   the type, without the layers asked for or with only layers that
//!   cannot be selected is passed over unwalked, and the others are
//!   walked once, each entity tested once.
//! - A property is compared as the entity has it, not as it is drawn: a
//!   color `ByLayer` is the value `ByLayer`. Names and texts are compared
//!   in any case; numbers within a millionth of their size; angles in the
//!   drawing's angle direction from its base angle.

pub mod similar;
mod summary;
// The values Quick Select's dialog offers (mitcad#5453).
pub mod choices;

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::blocks::BlockEdit;
use crate::entity::{
    Color, Entity, EntityKind, LinetypeRef, Lineweight, STANDARD_LINEWEIGHTS, Transparency,
};
use crate::handle::Handle;
use crate::properties::{GeometryValue, ValueKind, own_values};
use crate::purge::wildcard;
use crate::space::{Drafting, SpaceId};
use crate::tables::{TableEntry, Tables};
use crate::units::{DrawingUnits, parse_number};

use summary::{TYPES, UNKNOWN, kind_bit, summary, type_bit};

/// What Quick Select applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Every entity of the space it runs in (the established "entire
    /// drawing").
    #[default]
    Space,
    /// The entities selected when it started.
    Selection,
}

/// How a property is compared with the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    #[default]
    Equals,
    NotEqual,
    GreaterThan,
    LessThan,
    /// A name or a text matched by a pattern: `*` any characters, `?` one;
    /// several patterns separated by commas.
    Wildcard,
    /// Every entity of the type, whatever its value.
    SelectAll,
}

impl Operator {
    /// Every operator, in the order the command line offers them.
    pub const ALL: [Operator; 6] = [
        Operator::Equals,
        Operator::NotEqual,
        Operator::GreaterThan,
        Operator::LessThan,
        Operator::Wildcard,
        Operator::SelectAll,
    ];

    /// What the JSON and the command line know it by.
    pub fn id(self) -> &'static str {
        match self {
            Operator::Equals => "equals",
            Operator::NotEqual => "not_equal",
            Operator::GreaterThan => "greater_than",
            Operator::LessThan => "less_than",
            Operator::Wildcard => "wildcard",
            Operator::SelectAll => "select_all",
        }
    }

    /// Its name as the UI shows it.
    pub fn label(self) -> &'static str {
        match self {
            Operator::Equals => "Equals",
            Operator::NotEqual => "Not Equal",
            Operator::GreaterThan => "Greater Than",
            Operator::LessThan => "Less Than",
            Operator::Wildcard => "Wildcard Match",
            Operator::SelectAll => "Select All",
        }
    }

    /// By its id.
    pub fn of_id(id: &str) -> Option<Operator> {
        Operator::ALL.into_iter().find(|o| o.id() == id)
    }

    /// Typed as the established sign (`=`, `<>` or `!=`, `>`, `<`, `*`),
    /// or as a beginning of its name or id that only one of `among` has,
    /// in any case.
    pub fn typed(text: &str, among: &[Operator]) -> Option<Operator> {
        let sign = match text.trim() {
            "=" | "==" => Some(Operator::Equals),
            "<>" | "!=" => Some(Operator::NotEqual),
            ">" => Some(Operator::GreaterThan),
            "<" => Some(Operator::LessThan),
            "*" => Some(Operator::Wildcard),
            _ => None,
        };
        if sign.is_some() {
            return sign;
        }
        let lower = text.trim().to_lowercase();
        if lower.is_empty() {
            return None;
        }
        let mut found = among
            .iter()
            .copied()
            .filter(|o| o.id().starts_with(&lower) || o.label().to_lowercase().starts_with(&lower));
        match (found.next(), found.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        }
    }
}

/// How Quick Select's result is applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Apply {
    /// What meets the condition, as a new selection.
    #[default]
    Include,
    /// What of the type does not meet it, as a new selection.
    Exclude,
    /// What meets it, added to the selection there is.
    Append,
}

/// Quick Select's choices (`drafting_select`'s `filter`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    #[serde(default)]
    pub scope: Scope,
    /// The DXF type (`CIRCLE`, `INSERT`), in any case; None (or
    /// `multiple`) for every type.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The property's id (`layer`, `color`, `radius`); None for every
    /// entity of the type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property: Option<String>,
    #[serde(default)]
    pub operator: Operator,
    /// The value, as the command line reads it.
    #[serde(default, deserialize_with = "text_or_number")]
    pub value: String,
    #[serde(default)]
    pub apply: Apply,
    /// What is found (with `apply` `include` or `exclude`) is added to the
    /// selection instead of replacing it (mitcad#5453: the dialog's Append
    /// to current selection); `apply` `append` is `include` with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub append: bool,
}

/// A value given as a text or as a number.
fn text_or_number<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        serde_json::Value::Null => Ok(String::new()),
        _ => Err(D::Error::custom("a value is a text or a number")),
    }
}

impl Filter {
    /// The type asked for; None for every type.
    pub fn wanted_type(&self) -> Option<&str> {
        self.kind
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("multiple"))
    }
}

/// The properties every entity has, as Quick Select offers them: `(id,
/// label)`.
pub const COMMON_PROPERTIES: [(&str, &str); 6] = [
    ("layer", "Layer"),
    ("color", "Color"),
    ("linetype", "Line Type"),
    ("lineweight", "Line Weight"),
    ("linetype_scale", "Line Type Scale"),
    ("transparency", "Transparency"),
];

/// The names the UI gives the DXF types MitCad reads, in [`TYPES`]' order.
const TYPE_NAMES: [&str; 28] = [
    "Line",
    "Polyline",
    "Circle",
    "Arc",
    "Ellipse",
    "Spline",
    "Point",
    "Construction Line",
    "Ray",
    "Text",
    "Multiline Text",
    "Hatch",
    "Dimension",
    "Leader",
    "Block Reference",
    "Wipeout",
    "Attribute Definition",
    "Solid",
    "Trace",
    "Image",
    "Multiline",
    "Region",
    "Tolerance",
    "Arc Length Dimension",
    "Multileader",
    "Table",
    "Viewport",
    "PDF Underlay",
];

/// A DXF type as the UI names it (`INSERT`: `Block Reference`); a type
/// MitCad does not read as the file names it.
pub fn type_name(dxf_type: &str) -> String {
    TYPES
        .iter()
        .position(|t| t.eq_ignore_ascii_case(dxf_type))
        .map_or_else(|| dxf_type.to_string(), |i| TYPE_NAMES[i].to_string())
}

/// The types whose entities have a name: a block reference's block, a
/// hatch's pattern, an image's definition.
const NAMED: [&str; 3] = ["INSERT", "HATCH", "IMAGE"];

/// The types whose entities have a style.
const STYLED: [&str; 10] = [
    "TEXT",
    "MTEXT",
    "ATTDEF",
    "DIMENSION",
    "ARC_DIMENSION",
    "LEADER",
    "TOLERANCE",
    "MULTILEADER",
    "ACAD_TABLE",
    "MLINE",
];

/// An entity's name: its block's (a block reference), its pattern's (a
/// hatch), its definition's (an image); None for another kind.
pub fn name_of<'a>(kind: &'a EntityKind, tables: &'a Tables) -> Option<&'a str> {
    match kind {
        EntityKind::Insert(i) => tables.blocks.get(i.block).map(TableEntry::name),
        EntityKind::Hatch(h) => Some(h.pattern.as_str()),
        EntityKind::Image(i) => tables.image_defs.get(i.definition).map(TableEntry::name),
        _ => None,
    }
}

/// An entity's style: its text style (a text, a multiline text, an
/// attribute definition), dimension style (a dimension, a leader, a
/// tolerance), multileader, table or multiline style; None for another
/// kind.
pub fn style_of(kind: &EntityKind) -> Option<Handle> {
    match kind {
        EntityKind::Text(t) => Some(t.style),
        EntityKind::MText(t) => Some(t.style),
        EntityKind::AttDef(a) => Some(a.text.style),
        EntityKind::Dimension(d) => Some(d.style),
        EntityKind::ArcDimension(a) => Some(a.dimension.style),
        EntityKind::Leader(l) => Some(l.style),
        EntityKind::Tolerance(t) => Some(t.style),
        EntityKind::MLeader(m) => Some(m.style),
        EntityKind::Table(t) => Some(t.style),
        EntityKind::MLine(m) => Some(m.style),
        _ => None,
    }
}

/// A style's name, of whichever style table holds it.
fn style_name(tables: &Tables, h: Handle) -> Option<&str> {
    tables
        .text_styles
        .get(h)
        .map(TableEntry::name)
        .or_else(|| tables.dim_styles.get(h).map(TableEntry::name))
        .or_else(|| tables.mleader_styles.get(h).map(TableEntry::name))
        .or_else(|| tables.table_styles.get(h).map(TableEntry::name))
        .or_else(|| tables.mline_styles.get(h).map(TableEntry::name))
}

/// The layers whose entities cannot be selected: off, frozen or locked.
pub(crate) fn blocked_layers(tables: &Tables) -> HashSet<Handle> {
    tables
        .layers
        .iter()
        .filter(|l| l.off || l.frozen || l.locked)
        .map(|l| l.handle)
        .collect()
}

/// Whether an entity drawn alone can be selected, its layers that cannot
/// and the block edited in place given: [`crate::select::selectable`]
/// without resolving its other properties.
pub(crate) fn selectable_on(
    e: &Entity,
    blocked: &HashSet<Handle>,
    edit: Option<&BlockEdit>,
) -> bool {
    e.common.visible
        && !blocked.contains(&e.common.layer)
        && !edit.is_some_and(|edit| edit.locks(e.handle))
}

/// The units a space's values are typed and shown in: the drawing's in
/// the model space, millimeters on a sheet's paper space (as the
/// Properties palette has them).
pub(crate) fn space_units(drafting: &Drafting, space: &SpaceId) -> DrawingUnits {
    match space {
        SpaceId::Model => *drafting.units(),
        SpaceId::Paper(_) => DrawingUnits::default(),
    }
}

/// The DXF types of the entities of a space (`within`: of these entities
/// only), those MitCad reads in their order, then the others by name.
pub fn types_present(
    drafting: &Drafting,
    space: &SpaceId,
    within: Option<&[Handle]>,
) -> Vec<String> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    let mut bits = 0;
    let mut others: BTreeSet<String> = BTreeSet::new();
    match within {
        Some(handles) => {
            for e in handles.iter().filter_map(|h| store.get(*h)) {
                bits |= kind_bit(&e.kind);
                if let EntityKind::Unknown(raw) = &e.kind {
                    others.insert(raw.dxf_type.clone());
                }
            }
        }
        None => {
            for chunk in store.chunks() {
                let s = summary(&chunk);
                bits |= s.kinds();
                if s.has_kind(UNKNOWN) {
                    for e in chunk.items() {
                        if let EntityKind::Unknown(raw) = &e.kind {
                            others.insert(raw.dxf_type.clone());
                        }
                    }
                }
            }
        }
    }
    TYPES
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, t)| t.to_string())
        .chain(others)
        .collect()
}

/// The first entity of a type in a space (to learn the type's own
/// values), through the chunks' summaries.
fn sample<'a>(drafting: &'a Drafting, space: &SpaceId, dxf_type: &str) -> Option<&'a Entity> {
    let store = drafting.space(space)?;
    let bit = type_bit(dxf_type);
    for chunk in store.chunks() {
        if !summary(&chunk).has_kind(bit) {
            continue;
        }
        if let Some(e) = chunk
            .items()
            .iter()
            .find(|e| e.kind.dxf_name().eq_ignore_ascii_case(dxf_type))
        {
            return Some(&**e);
        }
    }
    None
}

/// The properties Quick Select offers for a type (None: every type, the
/// common ones only) in a space: `(id, label)`, the common ones first,
/// then the name or style, then the type's own values.
pub fn properties(
    drafting: &Drafting,
    space: &SpaceId,
    kind: Option<&str>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = COMMON_PROPERTIES
        .iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect();
    let Some(kind) = kind else {
        return out;
    };
    let upper = kind.to_uppercase();
    if NAMED.contains(&upper.as_str()) {
        out.push(("name".to_string(), "Name".to_string()));
    }
    if STYLED.contains(&upper.as_str()) {
        out.push(("style".to_string(), "Style".to_string()));
    }
    if let Some(e) = sample(drafting, space, kind) {
        for (key, label, _, _) in own_values(e) {
            if !out.iter().any(|(id, _)| id == key) {
                out.push((key.to_string(), label.to_string()));
            }
        }
    }
    out
}

/// What a property's values are, for the operators that compare them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Values {
    Names,
    Color,
    Weight,
    Transparency,
    Number(ValueKind),
    Text,
    Point,
}

impl Values {
    fn operators(self) -> Vec<Operator> {
        use Operator::*;
        match self {
            Values::Names | Values::Text => vec![Equals, NotEqual, Wildcard, SelectAll],
            Values::Color | Values::Point => vec![Equals, NotEqual, SelectAll],
            Values::Weight | Values::Transparency | Values::Number(_) => {
                vec![Equals, NotEqual, GreaterThan, LessThan, SelectAll]
            }
        }
    }
}

/// A property of a filter: what it is and its label.
struct Property {
    id: String,
    label: String,
    values: Values,
}

/// The property a filter names, checked against its type.
fn property_of(
    drafting: &Drafting,
    space: &SpaceId,
    filter: &Filter,
    id: &str,
) -> Result<Property, String> {
    let id = id.trim().to_lowercase();
    let kind = filter.wanted_type();
    let label = properties(drafting, space, kind)
        .into_iter()
        .find(|(p, _)| *p == id)
        .map(|(_, label)| label);
    let values = match id.as_str() {
        "layer" | "linetype" | "name" | "style" => Some(Values::Names),
        "color" => Some(Values::Color),
        "lineweight" => Some(Values::Weight),
        "transparency" => Some(Values::Transparency),
        "linetype_scale" => Some(Values::Number(ValueKind::Number)),
        _ => kind
            .and_then(|k| sample(drafting, space, k))
            .and_then(|e| own_values(e).into_iter().find(|(key, ..)| *key == id))
            .map(|(_, _, kind, _)| match kind {
                ValueKind::Text => Values::Text,
                ValueKind::Point => Values::Point,
                other => Values::Number(other),
            }),
    };
    match (label, values) {
        (Some(label), Some(values)) => Ok(Property { id, label, values }),
        // A name or a style of a type that has none, or of every type:
        // no entity without one meets it.
        (None, Some(values)) if matches!(id.as_str(), "name" | "style") => Ok(Property {
            label: if id == "name" { "Name" } else { "Style" }.to_string(),
            id,
            values,
        }),
        _ => Err(match kind {
            Some(k) => format!("A {} has no property “{id}”.", type_name(k)),
            None => format!(
                "“{id}” is no property of every type: choose an object type to compare its own values."
            ),
        }),
    }
}

/// The operators a property of a type is compared by, in the order the
/// command line offers them; every operator for a property unknown.
pub fn operators(
    drafting: &Drafting,
    space: &SpaceId,
    kind: Option<&str>,
    property: &str,
) -> Vec<Operator> {
    let filter = Filter {
        kind: kind.map(str::to_string),
        ..Filter::default()
    };
    property_of(drafting, space, &filter, property)
        .map_or_else(|_| Operator::ALL.to_vec(), |p| p.values.operators())
}

// --- The values compared -------------------------------------------------------------

/// A color as typed: `ByLayer`, `ByBlock`, a standard color's name (`Red`
/// … `White`, `Gray`), `Color 30`, an index 1 to 255, `#rrggbb` or
/// `r,g,b`.
pub fn parse_color(text: &str) -> Option<Color> {
    let lower = text.trim().to_lowercase();
    let named = match lower.as_str() {
        "bylayer" => Some(Color::ByLayer),
        "byblock" => Some(Color::ByBlock),
        "red" => Some(Color::Index(1)),
        "yellow" => Some(Color::Index(2)),
        "green" => Some(Color::Index(3)),
        "cyan" => Some(Color::Index(4)),
        "blue" => Some(Color::Index(5)),
        "magenta" => Some(Color::Index(6)),
        "white" => Some(Color::Index(7)),
        "gray" | "grey" => Some(Color::Index(8)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let index = lower
        .strip_prefix("color")
        .map_or(lower.as_str(), str::trim);
    if let Ok(i) = index.parse::<u8>() {
        return (i > 0).then_some(Color::Index(i));
    }
    if let Some(hex) = lower.strip_prefix('#')
        && hex.len() == 6
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        return Some(Color::Rgb([byte(0)?, byte(2)?, byte(4)?]));
    }
    let parts: Vec<&str> = lower.split(',').map(str::trim).collect();
    if let [r, g, b] = parts.as_slice() {
        return Some(Color::Rgb([
            r.parse().ok()?,
            g.parse().ok()?,
            b.parse().ok()?,
        ]));
    }
    None
}

/// A line weight as typed: `ByLayer`, `ByBlock`, `Default` or one of the
/// standard weights in millimeters (`0.35`, `0.35 mm`).
pub fn parse_lineweight(text: &str) -> Option<Lineweight> {
    let lower = text.trim().to_lowercase();
    match lower.as_str() {
        "bylayer" => return Some(Lineweight::ByLayer),
        "byblock" => return Some(Lineweight::ByBlock),
        "default" => return Some(Lineweight::Default),
        _ => {}
    }
    let mm = parse_number(lower.strip_suffix("mm").unwrap_or(&lower).trim())?;
    let hundredths = (mm * 100.0).round();
    STANDARD_LINEWEIGHTS
        .iter()
        .copied()
        .find(|w| f64::from(*w) == hundredths)
        .map(Lineweight::Hundredths)
}

/// A transparency as typed: by layer, by block, or a percentage 0 to 90.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clear {
    ByLayer,
    ByBlock,
    Percent(f64),
}

fn parse_transparency(text: &str) -> Option<Clear> {
    let lower = text.trim().to_lowercase();
    match lower.as_str() {
        "bylayer" => Some(Clear::ByLayer),
        "byblock" => Some(Clear::ByBlock),
        _ => parse_number(lower.strip_suffix('%').unwrap_or(&lower).trim())
            .filter(|p| (0.0..=90.0).contains(p))
            .map(Clear::Percent),
    }
}

/// An entity's transparency as typed: an alpha (255 opaque) as the
/// percentage it is clear, whole.
fn clear_of(t: Transparency) -> Clear {
    match t {
        Transparency::ByLayer => Clear::ByLayer,
        Transparency::ByBlock => Clear::ByBlock,
        Transparency::Alpha(a) => Clear::Percent((f64::from(255 - a) * 100.0 / 255.0).round()),
    }
}

/// Whether two numbers are the same within a millionth of their size.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// Whether a number meets a comparison with `b`.
fn number_meets(op: Operator, a: f64, b: f64) -> bool {
    match op {
        Operator::Equals => close(a, b),
        Operator::NotEqual => !close(a, b),
        Operator::GreaterThan => a > b && !close(a, b),
        Operator::LessThan => a < b && !close(a, b),
        Operator::SelectAll => true,
        Operator::Wildcard => false,
    }
}

/// A comparison of names or texts, in any case.
struct Names {
    op: Operator,
    lower: String,
    patterns: Vec<String>,
}

impl Names {
    fn new(op: Operator, value: &str) -> Names {
        Names {
            op,
            lower: value.trim().to_lowercase(),
            patterns: value
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect(),
        }
    }

    fn meets(&self, name: &str) -> bool {
        match self.op {
            Operator::Equals => name.to_lowercase() == self.lower,
            Operator::NotEqual => name.to_lowercase() != self.lower,
            Operator::Wildcard => self.patterns.iter().any(|p| wildcard(p, name)),
            Operator::SelectAll => true,
            Operator::GreaterThan | Operator::LessThan => false,
        }
    }
}

/// The value an entity's own value is compared with.
enum Target {
    Number(f64),
    Text(Names),
    Point(P2),
}

/// A condition compiled for a space: each entity tested without parsing.
enum Test {
    Every,
    /// The layers whose names meet it.
    Layers(HashSet<Handle>),
    /// Whether each line type entry's name meets it; `by_layer`,
    /// `by_block` and an entry the table lacks (the continuous line).
    Linetypes {
        entries: HashMap<Handle, bool>,
        by_layer: bool,
        by_block: bool,
        missing: bool,
    },
    Names(Names),
    Styles(Names),
    Color {
        op: Operator,
        color: Color,
    },
    Weight {
        op: Operator,
        weight: Lineweight,
    },
    Transparency {
        op: Operator,
        value: Clear,
    },
    Scale {
        op: Operator,
        value: f64,
    },
    Own {
        key: String,
        kind: ValueKind,
        op: Operator,
        target: Target,
    },
}

impl Test {
    /// The filter's condition for a space; refused, in words, for a
    /// property the type has not, an operator that does not compare it, or
    /// a value that is no such value.
    fn compile(drafting: &Drafting, space: &SpaceId, filter: &Filter) -> Result<Test, String> {
        let Some(id) = filter.property.as_deref().filter(|p| !p.trim().is_empty()) else {
            return Ok(Test::Every);
        };
        let property = property_of(drafting, space, filter, id)?;
        let op = filter.operator;
        let allowed = property.values.operators();
        if !allowed.contains(&op) {
            let names: Vec<&str> = allowed.iter().map(|o| o.label()).collect();
            return Err(format!(
                "{} does not compare the {}: choose {}.",
                op.label(),
                property.label,
                names.join(", ")
            ));
        }
        if op == Operator::SelectAll {
            return Ok(Test::Every);
        }
        let value = filter.value.trim();
        if value.is_empty() {
            return Err("Type the value to compare with.".to_string());
        }
        let tables = &drafting.tables;
        let units = space_units(drafting, space);
        let names = || Names::new(op, value);
        Ok(match property.id.as_str() {
            "layer" => {
                let test = names();
                Test::Layers(
                    tables
                        .layers
                        .iter()
                        .filter(|l| test.meets(&l.name))
                        .map(|l| l.handle)
                        .collect(),
                )
            }
            "linetype" => {
                let test = names();
                Test::Linetypes {
                    entries: tables
                        .linetypes
                        .iter()
                        .map(|l| (l.handle, test.meets(&l.name)))
                        .collect(),
                    by_layer: test.meets("ByLayer"),
                    by_block: test.meets("ByBlock"),
                    missing: test.meets("Continuous"),
                }
            }
            "name" => Test::Names(names()),
            "style" => Test::Styles(names()),
            "color" => Test::Color {
                op,
                color: parse_color(value).ok_or_else(|| {
                    format!(
                        "“{value}” is no color: type ByLayer, ByBlock, a color's name, 1 to 255 or #rrggbb."
                    )
                })?,
            },
            "lineweight" => Test::Weight {
                op,
                weight: parse_lineweight(value).ok_or_else(|| {
                    format!(
                        "“{value}” is no line weight: type ByLayer, ByBlock, Default or a standard weight in millimeters."
                    )
                })?,
            },
            "transparency" => Test::Transparency {
                op,
                value: parse_transparency(value).ok_or_else(|| {
                    format!("“{value}” is no transparency: type ByLayer, ByBlock or 0 to 90.")
                })?,
            },
            "linetype_scale" => Test::Scale {
                op,
                value: parse_number(value).ok_or_else(|| format!("“{value}” is no number."))?,
            },
            key => {
                let Values::Number(kind) = property.values else {
                    let kind = if property.values == Values::Point {
                        ValueKind::Point
                    } else {
                        ValueKind::Text
                    };
                    let target = match kind {
                        ValueKind::Point => Target::Point(parse_point(&units, value)?),
                        _ => Target::Text(names()),
                    };
                    return Ok(Test::Own {
                        key: key.to_string(),
                        kind,
                        op,
                        target,
                    });
                };
                let number = match kind {
                    ValueKind::Length => units.parse_length(value).filter(|v| v.is_finite()),
                    ValueKind::Angle | ValueKind::Sweep => units
                        .parse_angle(value)
                        .filter(|v| v.is_finite())
                        .map(|a| units.to_user_angle(a)),
                    _ => parse_number(value),
                };
                let number = number.ok_or_else(|| match kind {
                    ValueKind::Length => format!("“{value}” is no length."),
                    ValueKind::Angle | ValueKind::Sweep => format!("“{value}” is no angle."),
                    _ => format!("“{value}” is no number."),
                })?;
                Test::Own {
                    key: key.to_string(),
                    kind,
                    op,
                    target: Target::Number(number),
                }
            }
        })
    }

    /// The layers an entity must be on to meet it, when it says.
    fn layers(&self) -> Option<&HashSet<Handle>> {
        match self {
            Test::Layers(layers) => Some(layers),
            _ => None,
        }
    }

    /// Whether an entity meets it.
    fn meets(&self, e: &Entity, tables: &Tables, units: &DrawingUnits) -> bool {
        match self {
            Test::Every => true,
            Test::Layers(layers) => layers.contains(&e.common.layer),
            Test::Linetypes {
                entries,
                by_layer,
                by_block,
                missing,
            } => match e.common.linetype {
                LinetypeRef::ByLayer => *by_layer,
                LinetypeRef::ByBlock => *by_block,
                LinetypeRef::Handle(h) => entries.get(&h).copied().unwrap_or(*missing),
            },
            Test::Names(test) => name_of(&e.kind, tables).is_some_and(|n| test.meets(n)),
            Test::Styles(test) => style_of(&e.kind)
                .and_then(|h| style_name(tables, h))
                .is_some_and(|n| test.meets(n)),
            Test::Color { op, color } => match op {
                Operator::Equals => e.common.color == *color,
                Operator::NotEqual => e.common.color != *color,
                _ => false,
            },
            Test::Weight { op, weight } => match op {
                Operator::Equals => e.common.lineweight == *weight,
                Operator::NotEqual => e.common.lineweight != *weight,
                _ => match (e.common.lineweight.mm(), weight.mm()) {
                    (Some(a), Some(b)) => number_meets(*op, a, b),
                    _ => false,
                },
            },
            Test::Transparency { op, value } => {
                let own = clear_of(e.common.transparency);
                match (op, own, *value) {
                    (Operator::Equals, Clear::Percent(a), Clear::Percent(b)) => close(a, b),
                    (Operator::NotEqual, Clear::Percent(a), Clear::Percent(b)) => !close(a, b),
                    (Operator::Equals, a, b) => a == b,
                    (Operator::NotEqual, a, b) => a != b,
                    (_, Clear::Percent(a), Clear::Percent(b)) => number_meets(*op, a, b),
                    _ => false,
                }
            }
            Test::Scale { op, value } => number_meets(*op, e.common.linetype_scale, *value),
            Test::Own {
                key,
                kind,
                op,
                target,
            } => {
                let Some((_, _, _, value)) =
                    own_values(e).into_iter().find(|(k, ..)| *k == key.as_str())
                else {
                    return false;
                };
                match (target, value) {
                    (Target::Number(b), GeometryValue::Number(a)) => {
                        let a = match kind {
                            ValueKind::Angle => units.to_user_angle(a),
                            _ => a,
                        };
                        number_meets(*op, a, *b)
                    }
                    (Target::Text(test), GeometryValue::Text(t)) => test.meets(&t),
                    (Target::Point(b), GeometryValue::Point(a)) => {
                        let same = close(a[0], b[0]) && close(a[1], b[1]);
                        match op {
                            Operator::Equals => same,
                            Operator::NotEqual => !same,
                            _ => false,
                        }
                    }
                    _ => false,
                }
            }
        }
    }
}

/// A point as typed: `x,y`, lengths in the drawing's units.
fn parse_point(units: &DrawingUnits, text: &str) -> Result<P2, String> {
    let refused = || format!("“{text}” is no point: type x,y.");
    let (x, y) = text.split_once(',').ok_or_else(refused)?;
    match (units.parse_length(x), units.parse_length(y)) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok([x, y]),
        _ => Err(refused()),
    }
}

/// Whether a filter can be applied in a space: its property, operator and
/// value checked; why not, in words.
pub fn check(drafting: &Drafting, space: &SpaceId, filter: &Filter) -> Result<(), String> {
    if drafting.space(space).is_none() {
        return Err("The drawing has no such space.".to_string());
    }
    Test::compile(drafting, space, filter).map(|_| ())
}

/// Quick Select: the entities a filter finds in a space, in draw order (in
/// the selection's order where it applies to `current`, the selection):
/// those of its type that meet its condition (that do not, for
/// [`Apply::Exclude`]), never one that cannot be selected. How they are
/// applied to the selection is the caller's
/// ([`crate::select::Selection::found`]).
pub fn quick_select(
    drafting: &Drafting,
    space: &SpaceId,
    filter: &Filter,
    current: &[Handle],
) -> Result<Vec<Handle>, String> {
    let store = drafting
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let test = Test::compile(drafting, space, filter)?;
    let tables = &drafting.tables;
    let units = space_units(drafting, space);
    let blocked = blocked_layers(tables);
    let exclude = filter.apply == Apply::Exclude;
    let kind = filter.wanted_type();
    let bit = kind.map_or(u32::MAX, type_bit);
    let wanted = |e: &Entity| -> bool {
        selectable_on(e, &blocked, tables.block_edit.as_ref())
            && kind.is_none_or(|k| e.kind.dxf_name().eq_ignore_ascii_case(k))
            && test.meets(e, tables, &units) != exclude
    };
    let mut out = Vec::new();
    match filter.scope {
        Scope::Selection => {
            let mut seen = HashSet::new();
            for e in current.iter().filter_map(|h| store.get(*h)) {
                if seen.insert(e.handle) && wanted(e) {
                    out.push(e.handle);
                }
            }
        }
        Scope::Space => {
            // Where the condition names layers, a chunk without them holds
            // nothing that meets it (but may hold what does not).
            let layers = test.layers().filter(|_| !exclude);
            for chunk in store.chunks() {
                let s = summary(&chunk);
                if !s.has_kind(bit)
                    || s.all_layers_in(&blocked)
                    || layers.is_some_and(|l| !s.has_layer_in(l))
                {
                    continue;
                }
                out.extend(chunk.items().iter().filter(|e| wanted(e)).map(|e| e.handle));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
