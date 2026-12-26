// SPDX-License-Identifier: MIT
//! Layers and the properties they drive (mitcad#4743): an entity's color,
//! line type, line weight and transparency resolved by layer and by block,
//! the layer table's edits (a new layer, a rename, on and off, freeze,
//! lock, color, line type, line weight, plot, the current layer) and the
//! layer tools: isolate and unisolate, layer previous, and a selection's
//! layer made current or matched to another's.
//!
//! The established drafting meanings:
//!
//! - **On/Off**: an off layer's entities are not drawn, but stay in the
//!   drawing's regeneration; **Freeze**: a frozen layer's entities are not
//!   drawn and not regenerated; a viewport freezes layers of its own
//!   ([`Resolved::shown_in`]). The current layer cannot be frozen, a frozen
//!   layer cannot be made current.
//! - **Locked**: its entities are drawn (faded by the renderer), can be
//!   snapped to, but are not edited.
//! - **By layer**: the entity takes its layer's property; **by block**:
//!   the property of the block reference it is drawn through (white, the
//!   continuous line and the default weight where it is drawn alone). An
//!   entity of a block on layer `0` takes the reference's layer.
//! - **Isolate** turns every layer but the given ones off (keeping the
//!   states it had, which **Unisolate** gives back); **Layer Previous**
//!   gives the layers back the states they had before the last change of
//!   their states (not their names: a rename, a new layer stays).
//! - Delete, merge, the tools of every layer and of picked entities'
//!   layers: [`manage`]; layer states saved by name: [`states`]
//!   (mitcad#5224).
//!
//! Nothing here walks a space: resolution is per entity, as the renderer
//! and the Properties palette meet them.

use serde::{Deserialize, Serialize};

use crate::entity::{
    Color, Common, Entity, LinetypeRef, Lineweight, PlotStyleRef, Transparency, is_default,
    is_true, yes,
};
use crate::handle::{Handle, HandleSeed};
use crate::raw::{Attached, no_handle};
use crate::tables::{Layer, Tables};

/// The color index of white (black on a light background): a color by
/// block drawn alone, a new layer's.
pub const WHITE: u8 = 7;

/// How many layer states Layer Previous keeps.
pub const LAYER_HISTORY: usize = 32;

/// The letters a layer's name cannot have, as established drafting
/// refuses them.
pub const NAME_REFUSED: &str = "<>/\\\":;?*|,=`";

/// The color red, green and blue of an indexed or true color; None by
/// layer or by block.
pub fn color_rgb(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Index(i) => Some(mitcad_dwg::objects::aci_rgb(i)),
        Color::Rgb(rgb) => Some(rgb),
        Color::ByLayer | Color::ByBlock => None,
    }
}

/// A color as `#rrggbb`; empty by layer or by block.
pub fn color_hex(color: Color) -> String {
    match color_rgb(color) {
        Some([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        None => String::new(),
    }
}

/// An entity's properties as drawn: its layer's where by layer, its block
/// reference's where by block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    /// The layer it is drawn on (a block's layer `0` entity: the
    /// reference's).
    pub layer: Handle,
    /// An indexed or a true color.
    pub color: Color,
    /// The line type's entry; none for the continuous line.
    pub linetype: Handle,
    /// One of its own or the drawing's default.
    pub lineweight: Lineweight,
    /// Its alpha (255 opaque); None for opaque.
    pub alpha: Option<u8>,
    /// Its `visible` and its reference's.
    pub visible: bool,
    /// Its layer is off.
    pub off: bool,
    /// Its layer (or its reference's) is frozen.
    pub frozen: bool,
    /// Its layer is locked: drawn faded, snapped to, not edited.
    pub locked: bool,
    /// Its layer is plotted.
    pub plot: bool,
}

impl Resolved {
    /// What an entity drawn alone takes by block: white, the continuous
    /// line, the default weight, opaque, on layer `layer`.
    pub fn top(layer: Handle) -> Resolved {
        Resolved {
            layer,
            color: Color::Index(WHITE),
            linetype: Handle::NONE,
            lineweight: Lineweight::Default,
            alpha: None,
            visible: true,
            off: false,
            frozen: false,
            locked: false,
            plot: true,
        }
    }

    /// Whether it is drawn: visible, its layer on and thawed.
    pub fn shown(&self) -> bool {
        self.visible && !self.off && !self.frozen
    }

    /// Whether a viewport that freezes `frozen_in_viewport` draws it.
    pub fn shown_in(&self, frozen_in_viewport: &[Handle]) -> bool {
        self.shown() && !frozen_in_viewport.contains(&self.layer)
    }

    /// Its color's red, green and blue.
    pub fn rgb(&self) -> [u8; 3] {
        color_rgb(self.color).unwrap_or([255, 255, 255])
    }
}

/// Whether a line type entry is DXF's `ByLayer` or `ByBlock` record (a
/// file may name one by handle).
fn special_linetype(tables: &Tables, h: Handle) -> Option<LinetypeRef> {
    let name = tables.linetypes.get(h)?.name.to_lowercase();
    match name.as_str() {
        "bylayer" => Some(LinetypeRef::ByLayer),
        "byblock" => Some(LinetypeRef::ByBlock),
        _ => None,
    }
}

/// The handle of the continuous line among the tables' line types; none
/// when it has none (the continuous line all the same).
pub fn continuous(tables: &Tables) -> Handle {
    tables
        .linetypes
        .by_name("Continuous")
        .map_or(Handle::NONE, |l| l.handle)
}

/// An entity's properties resolved: by layer from its layer's entry, by
/// block from `block` (the reference it is drawn through; None for an
/// entity drawn alone).
pub fn resolve(common: &Common, tables: &Tables, block: Option<&Resolved>) -> Resolved {
    let layer_0 = tables
        .layers
        .get(common.layer)
        .is_some_and(|l| l.name == "0");
    let layer = match block {
        Some(b) if layer_0 => b.layer,
        _ => common.layer,
    };
    let entry = tables.layers.get(layer);
    let parent = block.copied().unwrap_or_else(|| Resolved::top(layer));
    let color = match common.color {
        Color::ByLayer => match entry.map(|l| l.color) {
            Some(c @ (Color::Index(_) | Color::Rgb(_))) => c,
            _ => Color::Index(WHITE),
        },
        Color::ByBlock => parent.color,
        own => own,
    };
    let reference = match common.linetype {
        LinetypeRef::Handle(h) => special_linetype(tables, h).unwrap_or(LinetypeRef::Handle(h)),
        other => other,
    };
    let linetype = match reference {
        LinetypeRef::ByLayer => entry.map_or(Handle::NONE, |l| l.linetype),
        LinetypeRef::ByBlock => parent.linetype,
        LinetypeRef::Handle(h) => h,
    };
    // The continuous line is none: one form for the renderer.
    let linetype = if linetype == continuous(tables) {
        Handle::NONE
    } else {
        linetype
    };
    let lineweight = match common.lineweight {
        Lineweight::ByLayer => match entry.map(|l| l.lineweight) {
            Some(w @ (Lineweight::Hundredths(_) | Lineweight::Default)) => w,
            _ => Lineweight::Default,
        },
        Lineweight::ByBlock => parent.lineweight,
        own => own,
    };
    let alpha = match common.transparency {
        Transparency::ByLayer => entry.and_then(|l| l.alpha),
        Transparency::ByBlock => parent.alpha,
        Transparency::Alpha(a) => Some(a),
    };
    Resolved {
        layer,
        color,
        linetype,
        lineweight,
        alpha,
        visible: common.visible && block.is_none_or(|b| b.visible),
        off: entry.is_some_and(|l| l.off),
        frozen: entry.is_some_and(|l| l.frozen) || block.is_some_and(|b| b.frozen),
        locked: entry.is_some_and(|l| l.locked),
        plot: entry.is_none_or(|l| l.plot) && block.is_none_or(|b| b.plot),
    }
}

/// The layer an entity draws on when it is drawn, by what [`resolve`] and
/// [`Resolved::shown_in`] say, without its pen: None when it is invisible
/// or its layer is off, frozen, or frozen in the viewport looked through
/// (`frozen_in_viewport`). `reference` is the layer of the reference it is
/// drawn through, itself drawn; None for an entity drawn alone.
pub fn shown_layer(
    common: &Common,
    tables: &Tables,
    reference: Option<Handle>,
    frozen_in_viewport: &[Handle],
) -> Option<Handle> {
    let of = |h: Handle| tables.layers.get(h);
    let layer = match reference {
        Some(outer) if of(common.layer).is_some_and(|l| l.name == "0") => outer,
        _ => common.layer,
    };
    let hidden = !common.visible
        || of(layer).is_some_and(|l| l.off || l.frozen)
        || frozen_in_viewport.contains(&layer);
    (!hidden).then_some(layer)
}

// --- The layer table's edits -------------------------------------------------

/// What an edit of a layer changes: the fields given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerEdit {
    pub name: Option<String>,
    /// An indexed or a true color (by layer or by block is refused).
    pub color: Option<Color>,
    /// A line type entry of the tables.
    pub linetype: Option<Handle>,
    /// One of its own or the default (by layer or by block is refused).
    pub lineweight: Option<Lineweight>,
    /// Its alpha, or opaque (None).
    pub alpha: Option<Option<u8>>,
    pub on: Option<bool>,
    pub frozen: Option<bool>,
    pub locked: Option<bool>,
    pub plot: Option<bool>,
    pub description: Option<String>,
    /// Make it the current layer.
    pub current: bool,
}

impl LayerEdit {
    /// Whether it changes a layer's state (what Layer Previous gives
    /// back), not only its name or description.
    fn changes_state(&self) -> bool {
        self.color.is_some()
            || self.linetype.is_some()
            || self.lineweight.is_some()
            || self.alpha.is_some()
            || self.on.is_some()
            || self.frozen.is_some()
            || self.locked.is_some()
            || self.plot.is_some()
            || self.current
    }
}

/// A layer's state: what Layer Previous and Unisolate give back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerState {
    pub handle: Handle,
    #[serde(default, skip_serializing_if = "is_default")]
    pub off: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub frozen: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub plot: bool,
    pub color: Color,
    pub linetype: Handle,
    pub lineweight: Lineweight,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
}

impl LayerState {
    fn of(layer: &Layer) -> LayerState {
        LayerState {
            handle: layer.handle,
            off: layer.off,
            frozen: layer.frozen,
            locked: layer.locked,
            plot: layer.plot,
            color: layer.color,
            linetype: layer.linetype,
            lineweight: layer.lineweight,
            alpha: layer.alpha,
        }
    }

    fn give(&self, layer: &mut Layer) {
        layer.off = self.off;
        layer.frozen = self.frozen;
        layer.locked = self.locked;
        layer.plot = self.plot;
        layer.color = self.color;
        layer.linetype = self.linetype;
        layer.lineweight = self.lineweight;
        layer.alpha = self.alpha;
    }
}

/// Every layer's state and the current layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerSnapshot {
    #[serde(default, skip_serializing_if = "no_handle")]
    pub current: Handle,
    pub layers: Vec<LayerState>,
}

/// Why a layer's name cannot be given, if it cannot: empty, too long, a
/// letter established drafting refuses, or another layer's (without
/// case).
pub fn check_layer_name(tables: &Tables, name: &str, own: Option<Handle>) -> Result<(), String> {
    if name.trim().is_empty() || name.trim() != name {
        return Err("A layer's name is not empty and has no space at either end.".to_string());
    }
    if name.chars().count() > 255 {
        return Err("A layer's name has at most 255 letters.".to_string());
    }
    if let Some(bad) = name.chars().find(|c| NAME_REFUSED.contains(*c)) {
        return Err(format!(
            "A layer's name cannot have “{bad}”: none of {NAME_REFUSED}"
        ));
    }
    if let Some(other) = tables
        .layers
        .by_name(name)
        .filter(|l| Some(l.handle) != own)
    {
        return Err(format!("The drawing has a layer “{}” already.", other.name));
    }
    Ok(())
}

/// The first free name `Layer1`, `Layer2`, … of the tables.
pub fn free_layer_name(tables: &Tables) -> String {
    (1..)
        .map(|n| format!("Layer{n}"))
        .find(|name| tables.layers.by_name(name).is_none())
        .unwrap_or_else(|| "Layer".to_string())
}

impl Tables {
    /// A layer named by its name (without case) or its handle.
    pub fn layer_named(&self, text: &str) -> Option<Handle> {
        if let Some(layer) = self.layers.by_name(text) {
            return Some(layer.handle);
        }
        Handle::parse_hex(text).filter(|h| self.layers.contains(*h))
    }

    /// A line type named by its name (without case) or its handle.
    pub fn linetype_named(&self, text: &str) -> Option<Handle> {
        if let Some(linetype) = self.linetypes.by_name(text) {
            return Some(linetype.handle);
        }
        Handle::parse_hex(text).filter(|h| self.linetypes.contains(*h))
    }

    /// Adds a layer named `name` with a new handle from `seed`, as layer
    /// `0` of a new drawing is: white, continuous, the default weight,
    /// on, thawed, unlocked, plotted.
    pub fn add_layer(&mut self, seed: &mut HandleSeed, name: &str) -> Result<Handle, String> {
        check_layer_name(self, name, None)?;
        let handle = seed.next_handle();
        let linetype = continuous(self);
        self.layers.insert(Layer {
            handle,
            name: name.to_string(),
            color: Color::Index(WHITE),
            linetype,
            lineweight: Lineweight::Default,
            alpha: None,
            off: false,
            frozen: false,
            locked: false,
            plot: true,
            description: String::new(),
            plot_style: Handle::NONE,
            attached: Attached::default(),
        });
        Ok(handle)
    }

    /// Every layer's state and the current layer.
    pub fn layer_snapshot(&self) -> LayerSnapshot {
        LayerSnapshot {
            current: self.current_layer,
            layers: self.layers.iter().map(LayerState::of).collect(),
        }
    }

    /// Keeps the layers' states for Layer Previous (at most
    /// [`LAYER_HISTORY`]).
    fn remember_layers(&mut self) {
        let snapshot = self.layer_snapshot();
        self.layer_history.push(snapshot);
        if self.layer_history.len() > LAYER_HISTORY {
            self.layer_history.remove(0);
        }
    }

    /// Gives the layers that are still there their states of a snapshot,
    /// and the current layer when it is there and thawed.
    fn give_back(&mut self, snapshot: &LayerSnapshot) {
        for state in &snapshot.layers {
            if let Some(layer) = self.layers.get_mut(state.handle) {
                state.give(layer);
            }
        }
        if self.layers.get(snapshot.current).is_some_and(|l| !l.frozen) {
            self.current_layer = snapshot.current;
        }
    }

    /// Edits a layer: the fields given, checked all first; refused with
    /// nothing changed. Layer `0` keeps its name; the current layer is not
    /// frozen and a frozen layer not made current. A change of its state is
    /// kept for Layer Previous.
    pub fn edit_layer(&mut self, handle: Handle, edit: &LayerEdit) -> Result<(), String> {
        let Some(layer) = self.layers.get(handle) else {
            return Err("The drawing has no such layer.".to_string());
        };
        if let Some(name) = &edit.name
            && *name != layer.name
        {
            if layer.name == "0" {
                return Err("Layer 0 keeps its name.".to_string());
            }
            check_layer_name(self, name, Some(handle))?;
        }
        if let Some(Color::ByLayer | Color::ByBlock) = edit.color {
            return Err("A layer's color is an indexed or a true color.".to_string());
        }
        if let Some(Color::Index(0)) = edit.color {
            return Err("A color index is 1 to 255.".to_string());
        }
        if let Some(Lineweight::ByLayer | Lineweight::ByBlock) = edit.lineweight {
            return Err("A layer's line weight is a weight or the default.".to_string());
        }
        if let Some(linetype) = edit.linetype
            && !self.linetypes.contains(linetype)
        {
            return Err("The drawing has no such line type.".to_string());
        }
        let frozen = edit.frozen.unwrap_or(layer.frozen);
        let current = edit.current || self.current_layer == handle;
        if frozen && current {
            return Err(if edit.current {
                "A frozen layer cannot be made current: thaw it first.".to_string()
            } else {
                "The current layer cannot be frozen: make another layer current first.".to_string()
            });
        }
        if edit.changes_state() {
            self.remember_layers();
        }
        let Some(layer) = self.layers.get_mut(handle) else {
            return Err("The drawing has no such layer.".to_string());
        };
        if let Some(name) = &edit.name {
            layer.name = name.clone();
        }
        if let Some(color) = edit.color {
            layer.color = color;
        }
        if let Some(linetype) = edit.linetype {
            layer.linetype = linetype;
        }
        if let Some(weight) = edit.lineweight {
            layer.lineweight = weight;
        }
        if let Some(alpha) = edit.alpha {
            layer.alpha = alpha;
        }
        if let Some(on) = edit.on {
            layer.off = !on;
        }
        if let Some(frozen) = edit.frozen {
            layer.frozen = frozen;
        }
        if let Some(locked) = edit.locked {
            layer.locked = locked;
        }
        if let Some(plot) = edit.plot {
            layer.plot = plot;
        }
        if let Some(description) = &edit.description {
            layer.description = description.clone();
        }
        if edit.current {
            self.current_layer = handle;
        }
        Ok(())
    }

    /// Makes a layer current (refused for a frozen one).
    pub fn set_current_layer(&mut self, handle: Handle) -> Result<(), String> {
        if self.current_layer == handle {
            return Ok(());
        }
        let edit = LayerEdit {
            current: true,
            ..LayerEdit::default()
        };
        self.edit_layer(handle, &edit)
    }

    /// Whether layers are isolated (Unisolate has states to give back).
    pub fn is_isolated(&self) -> bool {
        self.isolation.is_some()
    }

    /// Isolates layers: each of them on and thawed, every other layer off;
    /// the current layer the first of them unless it is one. The states
    /// before the first isolation are kept for Unisolate.
    pub fn isolate_layers(&mut self, layers: &[Handle]) -> Result<(), String> {
        if layers.is_empty() {
            return Err("Isolate needs at least one layer.".to_string());
        }
        if layers.iter().any(|h| !self.layers.contains(*h)) {
            return Err("The drawing has no such layer.".to_string());
        }
        self.remember_layers();
        if self.isolation.is_none() {
            self.isolation = Some(self.layer_snapshot());
        }
        let handles: Vec<Handle> = self.layers.handles().collect();
        for h in handles {
            if let Some(layer) = self.layers.get_mut(h) {
                if layers.contains(&h) {
                    layer.off = false;
                    layer.frozen = false;
                } else {
                    layer.off = true;
                }
            }
        }
        if !layers.contains(&self.current_layer) {
            self.current_layer = layers[0];
        }
        Ok(())
    }

    /// Gives the layers back the states they had before Isolate.
    pub fn unisolate_layers(&mut self) -> Result<(), String> {
        let Some(snapshot) = self.isolation.clone() else {
            return Err("No layers are isolated.".to_string());
        };
        self.remember_layers();
        self.give_back(&snapshot);
        self.isolation = None;
        Ok(())
    }

    /// Layer Previous: gives the layers back the states they had before
    /// the last change of their states (their names stay; a new layer
    /// stays as it is).
    pub fn layer_previous(&mut self) -> Result<(), String> {
        let Some(snapshot) = self.layer_history.pop() else {
            return Err("There is no earlier layer state to go back to.".to_string());
        };
        self.give_back(&snapshot);
        Ok(())
    }

    /// How many layer states Layer Previous can go back.
    pub fn layer_history_len(&self) -> usize {
        self.layer_history.len()
    }
}

// --- An entity's properties ---------------------------------------------------

/// The common properties of a selection, each None where its entities
/// differ.
#[derive(Clone, Debug, PartialEq)]
pub struct CommonProperties {
    pub layer: Option<Handle>,
    pub color: Option<Color>,
    pub linetype: Option<LinetypeRef>,
    pub lineweight: Option<Lineweight>,
    pub linetype_scale: Option<f64>,
    pub transparency: Option<Transparency>,
    pub plot_style: Option<PlotStyleRef>,
}

fn same<T: PartialEq + Copy>(acc: Option<T>, value: T) -> Option<T> {
    acc.filter(|a| *a == value)
}

/// The properties a selection's entities share; None for no entity.
pub fn common_properties<'a>(
    entities: impl IntoIterator<Item = &'a Entity>,
) -> Option<CommonProperties> {
    let mut it = entities.into_iter();
    let first = &it.next()?.common;
    let mut out = CommonProperties {
        layer: Some(first.layer),
        color: Some(first.color),
        linetype: Some(first.linetype),
        lineweight: Some(first.lineweight),
        linetype_scale: Some(first.linetype_scale),
        transparency: Some(first.transparency),
        plot_style: Some(first.plot_style),
    };
    for e in it {
        let c = &e.common;
        out.layer = same(out.layer, c.layer);
        out.color = same(out.color, c.color);
        out.linetype = same(out.linetype, c.linetype);
        out.lineweight = same(out.lineweight, c.lineweight);
        out.linetype_scale = same(out.linetype_scale, c.linetype_scale);
        out.transparency = same(out.transparency, c.transparency);
        out.plot_style = same(out.plot_style, c.plot_style);
    }
    Some(out)
}

/// What a change of a selection's properties sets: the fields given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertyChange {
    pub layer: Option<Handle>,
    pub color: Option<Color>,
    pub linetype: Option<LinetypeRef>,
    pub lineweight: Option<Lineweight>,
    pub linetype_scale: Option<f64>,
    pub transparency: Option<Transparency>,
    /// A plot style name, in a drawing of named plot styles (mitcad#5217).
    pub plot_style: Option<PlotStyleRef>,
}

impl PropertyChange {
    /// Whether it sets nothing.
    pub fn is_empty(&self) -> bool {
        *self == PropertyChange::default()
    }

    /// Why it cannot be set in these tables, if it cannot.
    pub fn check(&self, tables: &Tables) -> Result<(), String> {
        if let Some(layer) = self.layer
            && !tables.layers.contains(layer)
        {
            return Err("The drawing has no such layer.".to_string());
        }
        if let Some(LinetypeRef::Handle(h)) = self.linetype
            && !tables.linetypes.contains(h)
        {
            return Err("The drawing has no such line type.".to_string());
        }
        if let Some(Color::Index(0)) = self.color {
            return Err("A color index is 1 to 255.".to_string());
        }
        if let Some(scale) = self.linetype_scale
            && !(scale.is_finite() && scale > 0.0)
        {
            return Err("A line type scale is a number more than 0.".to_string());
        }
        Ok(())
    }

    /// Sets it on an entity's properties.
    pub fn apply(&self, common: &mut Common) {
        if let Some(layer) = self.layer {
            common.layer = layer;
        }
        if let Some(color) = self.color {
            common.color = color;
        }
        if let Some(linetype) = self.linetype {
            common.linetype = linetype;
        }
        if let Some(weight) = self.lineweight {
            common.lineweight = weight;
        }
        if let Some(scale) = self.linetype_scale {
            common.linetype_scale = scale;
        }
        if let Some(transparency) = self.transparency {
            common.transparency = transparency;
        }
        if let Some(style) = self.plot_style {
            common.plot_style = style;
        }
    }
}

/// A property Match Properties copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchProperty {
    Layer,
    Color,
    Linetype,
    Lineweight,
    LinetypeScale,
    Transparency,
    PlotStyle,
    // The special properties of the established command's settings
    // (mitcad#5228, [`crate::matching`]): copied between entities of the
    // kinds that have them.
    /// A text's style, height, width factor and oblique angle.
    Text,
    /// A dimension's style and overrides.
    Dimension,
    /// A hatch's pattern, its angle and scale, or its fill.
    Hatch,
    /// A polyline's width.
    Polyline,
    /// A viewport's scale and the layers it freezes.
    Viewport,
    /// A table's style.
    Table,
    /// A multileader's style, arrow and landing.
    Multileader,
}

impl MatchProperty {
    /// The general properties, as the Properties palette's Match
    /// Properties From and `drafting_match_properties` copy them unless
    /// told otherwise.
    pub const ALL: [MatchProperty; 7] = [
        MatchProperty::Layer,
        MatchProperty::Color,
        MatchProperty::Linetype,
        MatchProperty::Lineweight,
        MatchProperty::LinetypeScale,
        MatchProperty::Transparency,
        MatchProperty::PlotStyle,
    ];

    /// Every property of the established command's settings, the general
    /// ones and the special ones (mitcad#5228): what the command line's
    /// Match Properties copies unless its Settings turn some off.
    pub const EVERY: [MatchProperty; 14] = [
        MatchProperty::Layer,
        MatchProperty::Color,
        MatchProperty::Linetype,
        MatchProperty::Lineweight,
        MatchProperty::LinetypeScale,
        MatchProperty::Transparency,
        MatchProperty::PlotStyle,
        MatchProperty::Text,
        MatchProperty::Dimension,
        MatchProperty::Hatch,
        MatchProperty::Polyline,
        MatchProperty::Viewport,
        MatchProperty::Table,
        MatchProperty::Multileader,
    ];

    /// Its id, as the JSON writes it (`linetype_scale`).
    pub fn id(self) -> &'static str {
        match self {
            MatchProperty::Layer => "layer",
            MatchProperty::Color => "color",
            MatchProperty::Linetype => "linetype",
            MatchProperty::Lineweight => "lineweight",
            MatchProperty::LinetypeScale => "linetype_scale",
            MatchProperty::Transparency => "transparency",
            MatchProperty::PlotStyle => "plot_style",
            MatchProperty::Text => "text",
            MatchProperty::Dimension => "dimension",
            MatchProperty::Hatch => "hatch",
            MatchProperty::Polyline => "polyline",
            MatchProperty::Viewport => "viewport",
            MatchProperty::Table => "table",
            MatchProperty::Multileader => "multileader",
        }
    }

    /// Its name as the UI shows it (`Line Type Scale`).
    pub fn name(self) -> &'static str {
        match self {
            MatchProperty::Layer => "Layer",
            MatchProperty::Color => "Color",
            MatchProperty::Linetype => "Line Type",
            MatchProperty::Lineweight => "Line Weight",
            MatchProperty::LinetypeScale => "Line Type Scale",
            MatchProperty::Transparency => "Transparency",
            MatchProperty::PlotStyle => "Plot Style",
            MatchProperty::Text => "Text",
            MatchProperty::Dimension => "Dimension",
            MatchProperty::Hatch => "Hatch",
            MatchProperty::Polyline => "Polyline",
            MatchProperty::Viewport => "Viewport",
            MatchProperty::Table => "Table",
            MatchProperty::Multileader => "Multileader",
        }
    }
}

/// Match Properties: copies the source's properties of `which` onto a
/// target's.
pub fn match_properties(source: &Common, target: &mut Common, which: &[MatchProperty]) {
    for property in which {
        match property {
            MatchProperty::Layer => target.layer = source.layer,
            MatchProperty::Color => target.color = source.color,
            MatchProperty::Linetype => target.linetype = source.linetype,
            MatchProperty::Lineweight => target.lineweight = source.lineweight,
            MatchProperty::LinetypeScale => target.linetype_scale = source.linetype_scale,
            MatchProperty::Transparency => target.transparency = source.transparency,
            MatchProperty::PlotStyle => target.plot_style = source.plot_style,
            // An entity's own (mitcad#5228): `crate::matching`'s.
            MatchProperty::Text
            | MatchProperty::Dimension
            | MatchProperty::Hatch
            | MatchProperty::Polyline
            | MatchProperty::Viewport
            | MatchProperty::Table
            | MatchProperty::Multileader => {}
        }
    }
}

/// The layers of a selection's entities, each once, in the order met.
pub fn layers_of<'a>(entities: impl IntoIterator<Item = &'a Entity>) -> Vec<Handle> {
    let mut out: Vec<Handle> = Vec::new();
    for e in entities {
        if !out.contains(&e.common.layer) {
            out.push(e.common.layer);
        }
    }
    out
}

/// A color as the UI and the JSON name it: `ByLayer`, `ByBlock`, a
/// standard color's name (`Red`, … `White`), the index (`Color 30`) or
/// `#rrggbb`.
pub fn color_name(color: Color) -> String {
    match color {
        Color::ByLayer => "ByLayer".to_string(),
        Color::ByBlock => "ByBlock".to_string(),
        Color::Index(i) => match i {
            1 => "Red".to_string(),
            2 => "Yellow".to_string(),
            3 => "Green".to_string(),
            4 => "Cyan".to_string(),
            5 => "Blue".to_string(),
            6 => "Magenta".to_string(),
            7 => "White".to_string(),
            8 => "Gray".to_string(),
            _ => format!("Color {i}"),
        },
        Color::Rgb(_) => color_hex(color),
    }
}

/// A line type as the UI names it: `ByLayer`, `ByBlock` or its entry's
/// name (`Continuous` for none).
pub fn linetype_name(tables: &Tables, linetype: LinetypeRef) -> String {
    match linetype {
        LinetypeRef::ByLayer => "ByLayer".to_string(),
        LinetypeRef::ByBlock => "ByBlock".to_string(),
        LinetypeRef::Handle(h) => tables
            .linetypes
            .get(h)
            .map_or_else(|| "Continuous".to_string(), |l| l.name.clone()),
    }
}

/// A line weight as the UI names it: `ByLayer`, `ByBlock`, `Default` or
/// millimetres (`0.35 mm`).
pub fn lineweight_name(weight: Lineweight) -> String {
    match weight {
        Lineweight::ByLayer => "ByLayer".to_string(),
        Lineweight::ByBlock => "ByBlock".to_string(),
        Lineweight::Default => "Default".to_string(),
        Lineweight::Hundredths(h) => format!("{:.2} mm", f64::from(h) / 100.0),
    }
}

// Layer Delete, Layer Merge and the layer tools of every layer and of
// picked entities' layers (mitcad#5224).
#[path = "layers/manage.rs"]
pub mod manage;
pub use manage::{
    AllLayers, LayerEntities, LayersChanged, LayersRemoved, MAX_TRANSPARENCY, PickedLayers,
    alpha_of_percent, change_to_current, check_removable, delete_layers, entities_on, merge_layers,
    percent_of_alpha,
};

// Layer states in DXF's own form (mitcad#5224).
#[path = "layers/states.rs"]
pub mod states;
pub use states::{
    Imported, Restored, SavedState, StateLayer, StateProperty, delete_layer_state,
    describe_layer_state, import_layer_states, layer_state, layer_states, rename_layer_state,
    restore_layer_state, save_layer_state,
};

#[cfg(test)]
#[path = "layers/tests.rs"]
mod tests;
