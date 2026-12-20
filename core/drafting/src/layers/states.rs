// SPDX-License-Identifier: MIT
//! Layer states (mitcad#5224): the layers' settings saved under a name and
//! restored later, whole or by property, kept in DXF's own form so that a
//! file's states are read and written as they are.
//!
//! The LAYER table's extension dictionary holds an `ACAD_LAYERSTATES`
//! dictionary of one `XRECORD` per state: `280 1`, the properties a
//! restore sets (91, [`StateProperty::bit`]), the description (301),
//! `290 0` and the current layer's name (302), then for each layer its
//! LAYER handle (330), flags (90: 1 off, 2 frozen, 4 locked, 8 plotted,
//! 16 frozen in a viewport), color index (62), line weight (370), 93 for a
//! layer an external reference brings, LTYPE handle (331), plot style (the
//! name `Color_N` in group 1 by color, or the handle of a named one in
//! 390), transparency (440: 0 opaque, else `0x02000000 | alpha`) and for a
//! true color 92 (`0xC2RRGGBB`). The states stay those objects of
//! [`Drafting::objects`]: the drafting reads them there, edits them there,
//! and the DXF writer writes them as it writes any object of the file.
//!
//! MitCad has no layer setting "frozen in new viewports": a state's flag
//! 16 holds the layers frozen in the viewport it was saved in, and a
//! restore of **VP Freeze** gives them to the viewport it is restored in
//! ([`Restored::vp_frozen`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::entity::{Color, Lineweight};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;
use crate::tables::Tables;

/// The key of the states' dictionary in the LAYER table's extension
/// dictionary.
pub const STATES_KEY: &str = "ACAD_LAYERSTATES";

/// The prefix of a true color in group 92.
const TRUE_COLOR: u32 = 0xC200_0000;

/// The mask of every property, as established drafting saves a state
/// (bit 512 set too).
pub const ALL_PROPERTIES: u32 = 2047;

/// A property a restore sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateProperty {
    On,
    Frozen,
    Locked,
    Plot,
    VpFreeze,
    Color,
    Linetype,
    Lineweight,
    Transparency,
    PlotStyle,
}

impl StateProperty {
    /// Every one, in the order the Layer command offers them.
    pub const ALL: [StateProperty; 10] = [
        StateProperty::On,
        StateProperty::Frozen,
        StateProperty::Locked,
        StateProperty::Plot,
        StateProperty::VpFreeze,
        StateProperty::Color,
        StateProperty::Linetype,
        StateProperty::Lineweight,
        StateProperty::Transparency,
        StateProperty::PlotStyle,
    ];

    /// Its bit in the mask (group 91).
    pub fn bit(self) -> u32 {
        match self {
            StateProperty::On => 1,
            StateProperty::Frozen => 2,
            StateProperty::Locked => 4,
            StateProperty::Plot => 8,
            StateProperty::VpFreeze => 16,
            StateProperty::Color => 32,
            StateProperty::Linetype => 64,
            StateProperty::Lineweight => 128,
            StateProperty::PlotStyle => 256,
            StateProperty::Transparency => 1024,
        }
    }

    /// What JSON names it.
    pub fn id(self) -> &'static str {
        match self {
            StateProperty::On => "on",
            StateProperty::Frozen => "frozen",
            StateProperty::Locked => "locked",
            StateProperty::Plot => "plot",
            StateProperty::VpFreeze => "vp_freeze",
            StateProperty::Color => "color",
            StateProperty::Linetype => "linetype",
            StateProperty::Lineweight => "lineweight",
            StateProperty::Transparency => "transparency",
            StateProperty::PlotStyle => "plot_style",
        }
    }

    /// Its name as the command line offers it.
    pub fn name(self) -> &'static str {
        match self {
            StateProperty::On => "On",
            StateProperty::Frozen => "Frozen",
            StateProperty::Locked => "Locked",
            StateProperty::Plot => "Plot",
            StateProperty::VpFreeze => "VP Freeze",
            StateProperty::Color => "Color",
            StateProperty::Linetype => "Line Type",
            StateProperty::Lineweight => "Line Weight",
            StateProperty::Transparency => "Transparency",
            StateProperty::PlotStyle => "Plot Style",
        }
    }

    /// The one of this id.
    pub fn from_id(id: &str) -> Option<StateProperty> {
        StateProperty::ALL.into_iter().find(|p| p.id() == id)
    }

    /// The mask of these properties.
    pub fn mask(properties: &[StateProperty]) -> u32 {
        properties.iter().fold(0, |m, p| m | p.bit())
    }

    /// The properties of a mask.
    pub fn of_mask(mask: u32) -> Vec<StateProperty> {
        StateProperty::ALL
            .into_iter()
            .filter(|p| mask & p.bit() != 0)
            .collect()
    }
}

/// A layer as a state keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct StateLayer {
    /// The layer, by handle.
    pub layer: Handle,
    pub off: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    /// Frozen in the viewport the state was saved in.
    pub vp_frozen: bool,
    pub color: Color,
    pub lineweight: Lineweight,
    /// The line type, when the state names one.
    pub linetype: Option<Handle>,
    /// A named plot style, when the state names one.
    pub plot_style: Option<Handle>,
    /// Its alpha; None opaque.
    pub alpha: Option<u8>,
}

/// A saved layer state.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedState {
    /// Its `XRECORD`.
    pub handle: Handle,
    pub name: String,
    pub description: String,
    /// The current layer's name when it was saved.
    pub current: String,
    /// The properties a restore sets unless told otherwise.
    pub mask: u32,
    pub layers: Vec<StateLayer>,
}

impl SavedState {
    /// The properties a restore sets unless told otherwise.
    pub fn properties(&self) -> Vec<StateProperty> {
        StateProperty::of_mask(self.mask)
    }
}

fn g(code: i32, value: impl Into<String>) -> RawGroup {
    RawGroup::new(code, value)
}

fn int(group: &RawGroup) -> Option<i64> {
    group.value().trim().parse::<i64>().ok()
}

fn handle_of(group: &RawGroup) -> Option<Handle> {
    Handle::parse_hex(group.value().trim())
}

// --- Where the states are ------------------------------------------------------

/// The LAYER table's head, kept as the file had it.
fn layer_head(d: &Drafting) -> Option<Handle> {
    d.objects
        .iter()
        .find(|o| {
            o.kind == "TABLE"
                && o.groups
                    .first()
                    .is_some_and(|g| g.0 == 2 && g.1.trim().eq_ignore_ascii_case("LAYER"))
        })
        .map(|o| o.handle)
}

/// The extension dictionary an object's groups name.
fn xdictionary(groups: &[RawGroup]) -> Option<Handle> {
    let at = groups
        .iter()
        .position(|g| g.0 == 102 && g.1.trim().eq_ignore_ascii_case("{ACAD_XDICTIONARY"))?;
    groups
        .get(at + 1..)?
        .iter()
        .take_while(|g| g.0 != 102)
        .find(|g| g.0 == 360)
        .and_then(handle_of)
}

/// A dictionary's entries: (name, handle).
fn entries(groups: &[RawGroup]) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for gr in groups {
        match gr.0 {
            3 => name = Some(gr.value()),
            350 | 360 => {
                if let (Some(n), Some(h)) = (name.take(), handle_of(gr)) {
                    out.push((n.to_string(), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// Adds an entry to a dictionary's groups, before its extended data.
fn add_entry(groups: &mut Vec<RawGroup>, name: &str, code: i32, h: Handle) {
    let at = groups
        .iter()
        .position(|g| g.0 >= 1000)
        .unwrap_or(groups.len());
    groups.insert(at, g(code, h.hex()));
    groups.insert(at, g(3, name));
}

/// Removes an entry of a dictionary's groups, by its handle.
fn remove_entry(groups: &mut Vec<RawGroup>, h: Handle) {
    let mut at = 0;
    while at + 1 < groups.len() {
        if groups[at].0 == 3
            && matches!(groups[at + 1].0, 350 | 360)
            && handle_of(&groups[at + 1]) == Some(h)
        {
            groups.remove(at);
            groups.remove(at);
        } else {
            at += 1;
        }
    }
}

/// Names an object's extension dictionary: its group set, or the groups
/// added after its name and other application groups.
fn set_xdictionary(groups: &mut Vec<RawGroup>, x: Handle) {
    if let Some(at) = groups
        .iter()
        .position(|g| g.0 == 102 && g.1.trim().eq_ignore_ascii_case("{ACAD_XDICTIONARY"))
    {
        let end = groups[at + 1..]
            .iter()
            .position(|g| g.0 == 102)
            .map_or(groups.len(), |n| at + 1 + n);
        let tail = groups.split_off(end);
        groups.truncate(at + 1);
        groups.push(g(360, x.hex()));
        groups.extend(tail);
        return;
    }
    let mut at = usize::from(groups.first().is_some_and(|g| g.0 == 2));
    while groups
        .get(at)
        .is_some_and(|g| g.0 == 102 && g.1.trim().starts_with('{'))
    {
        at += 1;
        while groups
            .get(at)
            .is_some_and(|g| !(g.0 == 102 && g.1.trim() == "}"))
        {
            at += 1;
        }
        at += 1;
    }
    let at = at.min(groups.len());
    let tail = groups.split_off(at);
    groups.push(g(102, "{ACAD_XDICTIONARY"));
    groups.push(g(360, x.hex()));
    groups.push(g(102, "}"));
    groups.extend(tail);
}

/// The states' dictionary, if the drawing has one.
fn states_dictionary(d: &Drafting) -> Option<Handle> {
    let head = d.objects.get(layer_head(d)?)?;
    let x = d.objects.get(xdictionary(&head.groups)?)?;
    entries(&x.groups)
        .into_iter()
        .find(|(n, _)| n.trim().eq_ignore_ascii_case(STATES_KEY))
        .map(|(_, h)| h)
        .filter(|h| d.objects.contains(*h))
}

/// The states' dictionary, made (with the LAYER table's head and its
/// extension dictionary) when the drawing has none.
fn states_dictionary_made(d: &mut Drafting) -> Handle {
    if let Some(h) = states_dictionary(d) {
        return h;
    }
    let head = match layer_head(d) {
        Some(h) => h,
        None => {
            let h = d.seed.next_handle();
            d.objects.push(RawObject {
                kind: "TABLE".to_string(),
                handle: h,
                groups: vec![
                    g(2, "LAYER"),
                    g(330, "0"),
                    g(100, "AcDbSymbolTable"),
                    g(70, "0"),
                ],
            });
            h
        }
    };
    let found = d
        .objects
        .get(head)
        .and_then(|o| xdictionary(&o.groups))
        .filter(|x| d.objects.contains(*x));
    let xdict = match found {
        Some(x) => x,
        None => {
            let x = d.seed.next_handle();
            d.objects
                .modify(head, |o| set_xdictionary(&mut o.groups, x));
            d.objects.push(RawObject {
                kind: "DICTIONARY".to_string(),
                handle: x,
                groups: vec![
                    g(330, head.hex()),
                    g(100, "AcDbDictionary"),
                    g(280, "1"),
                    g(281, "1"),
                ],
            });
            x
        }
    };
    let dict = d.seed.next_handle();
    d.objects
        .modify(xdict, |o| add_entry(&mut o.groups, STATES_KEY, 360, dict));
    d.objects.push(RawObject {
        kind: "DICTIONARY".to_string(),
        handle: dict,
        groups: vec![
            g(102, "{ACAD_REACTORS"),
            g(330, xdict.hex()),
            g(102, "}"),
            g(330, xdict.hex()),
            g(100, "AcDbDictionary"),
            g(281, "1"),
        ],
    });
    dict
}

// --- Reading and writing a state ----------------------------------------------

/// Where an `XRECORD`'s data starts: after its subclass marker.
fn body_start(groups: &[RawGroup]) -> usize {
    groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case("AcDbXrecord"))
        .map_or(groups.len(), |i| i + 1)
}

/// A state's layer from its groups (after its 330).
fn state_layer(layer: Handle, groups: &[RawGroup]) -> StateLayer {
    let mut out = StateLayer {
        layer,
        off: false,
        frozen: false,
        locked: false,
        plot: true,
        vp_frozen: false,
        color: Color::Index(7),
        lineweight: Lineweight::Default,
        linetype: None,
        plot_style: None,
        alpha: None,
    };
    let mut true_color: Option<[u8; 3]> = None;
    for gr in groups {
        match gr.0 {
            90 => {
                let flags = int(gr).unwrap_or(0);
                out.off = flags & 1 != 0;
                out.frozen = flags & 2 != 0;
                out.locked = flags & 4 != 0;
                out.plot = flags & 8 != 0;
                out.vp_frozen = flags & 16 != 0;
            }
            62 => {
                let index = int(gr).unwrap_or(7).unsigned_abs();
                out.color = match u8::try_from(index) {
                    Ok(i) if i >= 1 => Color::Index(i),
                    _ => Color::Index(7),
                };
            }
            92 => {
                if let Some(v) = int(gr) {
                    let v = v as u32;
                    if v & 0xFF00_0000 == TRUE_COLOR {
                        true_color = Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
                    }
                }
            }
            370 => {
                out.lineweight = int(gr)
                    .and_then(Lineweight::from_dxf)
                    .filter(|w| !matches!(w, Lineweight::ByLayer | Lineweight::ByBlock))
                    .unwrap_or(Lineweight::Default);
            }
            331 => out.linetype = handle_of(gr),
            390 => out.plot_style = handle_of(gr),
            440 => {
                let v = int(gr).unwrap_or(0);
                out.alpha = (v & 0x0200_0000 != 0).then_some((v & 0xFF) as u8);
            }
            _ => {}
        }
    }
    if let Some(rgb) = true_color {
        out.color = Color::Rgb(rgb);
    }
    out
}

/// A state read from its `XRECORD`'s groups: a layer named twice is in
/// it once, the later entry's.
fn read_state(name: &str, handle: Handle, groups: &[RawGroup]) -> SavedState {
    let mut out = SavedState {
        handle,
        name: name.to_string(),
        description: String::new(),
        current: String::new(),
        mask: ALL_PROPERTIES,
        layers: Vec::new(),
    };
    let body = &groups[body_start(groups)..];
    let first = body.iter().position(|g| g.0 == 330).unwrap_or(body.len());
    for gr in &body[..first] {
        match gr.0 {
            91 => {
                out.mask = int(gr)
                    .and_then(|m| u32::try_from(m).ok())
                    .unwrap_or(ALL_PROPERTIES);
            }
            301 => out.description = gr.value().to_string(),
            302 => out.current = gr.value().to_string(),
            _ => {}
        }
    }
    for (head, rest) in segments(&body[first..]) {
        let Some(layer) = handle_of(head) else {
            continue;
        };
        let entry = state_layer(layer, rest);
        match out.layers.iter_mut().find(|l| l.layer == layer) {
            Some(slot) => *slot = entry,
            None => out.layers.push(entry),
        }
    }
    out
}

/// The layers' entries of a state's data: each its 330 and the groups up
/// to the next.
fn segments(groups: &[RawGroup]) -> Vec<(&RawGroup, &[RawGroup])> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(head) = groups.get(at) {
        let len = groups[at + 1..]
            .iter()
            .position(|g| g.0 == 330)
            .unwrap_or(groups.len() - at - 1);
        out.push((head, &groups[at + 1..at + 1 + len]));
        at += 1 + len;
    }
    out
}

/// A layer's color index for a state (a true color's nearest).
fn color_index(color: Color) -> u8 {
    match color {
        Color::Index(i) if i >= 1 => i,
        Color::Rgb(rgb) => crate::plot::nearest_index(rgb),
        _ => 7,
    }
}

/// A state's `XRECORD` groups, owned by the states' dictionary.
fn xrecord_groups(tables: &Tables, dict: Handle, state: &SavedState) -> Vec<RawGroup> {
    let mut out = vec![
        g(102, "{ACAD_REACTORS"),
        g(330, dict.hex()),
        g(102, "}"),
        g(330, dict.hex()),
        g(100, "AcDbXrecord"),
        g(280, "1"),
        g(91, state.mask.to_string()),
        g(301, state.description.clone()),
        g(290, "0"),
        g(302, state.current.clone()),
    ];
    for l in &state.layers {
        let flags = u32::from(l.off)
            | (u32::from(l.frozen) << 1)
            | (u32::from(l.locked) << 2)
            | (u32::from(l.plot) << 3)
            | (u32::from(l.vp_frozen) << 4);
        let index = color_index(l.color);
        out.push(g(330, l.layer.hex()));
        out.push(g(90, flags.to_string()));
        out.push(g(62, index.to_string()));
        out.push(g(370, i16::from(l.lineweight).to_string()));
        if tables
            .layers
            .get(l.layer)
            .is_some_and(|layer| layer.name.contains('|'))
        {
            out.push(g(93, "0"));
        }
        if let Some(lt) = l.linetype {
            out.push(g(331, lt.hex()));
        }
        match l.plot_style {
            Some(ps) => out.push(g(390, ps.hex())),
            None => out.push(g(1, format!("Color_{index}"))),
        }
        let alpha = l.alpha.map_or(0, |a| 0x0200_0000 | i64::from(a));
        out.push(g(440, alpha.to_string()));
        if let Color::Rgb([r, gr, b]) = l.color {
            let v = TRUE_COLOR | (u32::from(r) << 16) | (u32::from(gr) << 8) | u32::from(b);
            out.push(g(92, (v as i32).to_string()));
        }
    }
    out
}

/// Every saved layer state of a drawing, by name in the dictionary's
/// order; a name met again (without case) is the first's.
pub fn layer_states(d: &Drafting) -> Vec<SavedState> {
    let Some(dict) = states_dictionary(d).and_then(|h| d.objects.get(h)) else {
        return Vec::new();
    };
    let mut out: Vec<SavedState> = Vec::new();
    for (name, h) in entries(&dict.groups) {
        let Some(o) = d.objects.get(h).filter(|o| o.kind == "XRECORD") else {
            continue;
        };
        if out.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        out.push(read_state(&name, h, &o.groups));
    }
    out
}

/// A saved layer state by name (without case).
pub fn layer_state(d: &Drafting, name: &str) -> Option<SavedState> {
    layer_states(d)
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
}

/// Why a state's name cannot be given, if it cannot.
fn check_state_name(d: &Drafting, name: &str, own: Option<Handle>) -> Result<(), String> {
    if name.trim().is_empty() || name.trim() != name {
        return Err(
            "A layer state's name is not empty and has no space at either end.".to_string(),
        );
    }
    if name.chars().count() > 255 {
        return Err("A layer state's name has at most 255 letters.".to_string());
    }
    if name.starts_with('*') {
        return Err("A layer state's name does not start with *.".to_string());
    }
    if let Some(other) = layer_state(d, name).filter(|s| Some(s.handle) != own) {
        return Err(format!(
            "The drawing has a layer state “{}” already.",
            other.name
        ));
    }
    Ok(())
}

/// Writes a state into the drawing: a new `XRECORD` in the states'
/// dictionary.
fn add_state(d: &mut Drafting, state: &mut SavedState) -> Handle {
    let dict = states_dictionary_made(d);
    let h = d.seed.next_handle();
    state.handle = h;
    let groups = xrecord_groups(&d.tables, dict, state);
    d.objects.push(RawObject {
        kind: "XRECORD".to_string(),
        handle: h,
        groups,
    });
    let name = state.name.clone();
    d.objects
        .modify(dict, |o| add_entry(&mut o.groups, &name, 350, h));
    h
}

/// The layers' settings now as a state: `vp_frozen` the layers frozen in
/// the viewport it is saved in.
pub fn state_of(
    tables: &Tables,
    name: &str,
    description: &str,
    vp_frozen: &[Handle],
) -> SavedState {
    let continuous = super::continuous(tables);
    let layers = tables
        .layers
        .iter()
        .map(|l| StateLayer {
            layer: l.handle,
            off: l.off,
            frozen: l.frozen,
            locked: l.locked,
            plot: l.plot,
            vp_frozen: vp_frozen.contains(&l.handle),
            color: l.color,
            lineweight: match l.lineweight {
                Lineweight::ByLayer | Lineweight::ByBlock => Lineweight::Default,
                w => w,
            },
            linetype: Some(if l.linetype.is_none() {
                continuous
            } else {
                l.linetype
            })
            .filter(|h| !h.is_none()),
            plot_style: Some(l.plot_style).filter(|h| !h.is_none()),
            alpha: l.alpha,
        })
        .collect();
    SavedState {
        handle: Handle::NONE,
        name: name.to_string(),
        description: description.to_string(),
        current: tables
            .layers
            .get(tables.current_layer)
            .map_or_else(String::new, |l| l.name.clone()),
        mask: ALL_PROPERTIES,
        layers,
    }
}

/// Saves the layers' settings as a new state named `name` (refused when
/// the drawing has one of that name): every property, `vp_frozen` the
/// layers frozen in the viewport it is saved in. Its `XRECORD`.
pub fn save_layer_state(
    d: &mut Drafting,
    name: &str,
    description: &str,
    vp_frozen: &[Handle],
) -> Result<Handle, String> {
    check_state_name(d, name, None)?;
    let mut state = state_of(&d.tables, name, description, vp_frozen);
    Ok(add_state(d, &mut state))
}

/// What a restore did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// The state's layers the drawing has.
    pub layers: usize,
    /// The layers not in the state turned off.
    pub turned_off: usize,
    /// With VP Freeze: the layers to freeze in the viewport it is
    /// restored in, and those to thaw there.
    pub vp_frozen: Vec<Handle>,
    pub vp_thawed: Vec<Handle>,
}

impl Restored {
    /// What it did, in words.
    pub fn note(&self, name: &str) -> String {
        let mut note = format!(
            "Restored layer state “{name}” on {}.",
            super::manage::count_of(self.layers, "layer", "layers")
        );
        if self.turned_off > 0 {
            note.push_str(&format!(
                " Turned off {} not in it.",
                super::manage::count_of(self.turned_off, "layer", "layers")
            ));
        }
        note
    }
}

/// Restores a state: the properties of `mask` (None: the state's own) on
/// each of its layers the drawing has, the current layer of the state
/// when it is there; with `off_missing` the layers not in it turned off.
/// The current layer stays thawed. One change Layer Previous gives back.
pub fn restore_layer_state(
    d: &mut Drafting,
    name: &str,
    mask: Option<u32>,
    off_missing: bool,
) -> Result<Restored, String> {
    let Some(state) = layer_state(d, name) else {
        return Err(format!("The drawing has no layer state “{}”.", name.trim()));
    };
    let mask = mask.unwrap_or(state.mask);
    let has = |p: StateProperty| mask & p.bit() != 0;
    let t = d.tables_mut();
    let current = t
        .layers
        .by_name(&state.current)
        .map(|l| l.handle)
        .unwrap_or(t.current_layer);
    t.remember_layers();
    let mut out = Restored::default();
    let mut seen: BTreeSet<Handle> = BTreeSet::new();
    for s in &state.layers {
        let linetype_known = s.linetype.filter(|h| t.linetypes.contains(*h));
        let Some(l) = t.layers.get_mut(s.layer) else {
            continue;
        };
        seen.insert(s.layer);
        out.layers += 1;
        if has(StateProperty::On) {
            l.off = s.off;
        }
        if has(StateProperty::Frozen) {
            l.frozen = s.frozen && s.layer != current;
        }
        if has(StateProperty::Locked) {
            l.locked = s.locked;
        }
        if has(StateProperty::Plot) {
            l.plot = s.plot;
        }
        if has(StateProperty::Color) {
            l.color = s.color;
        }
        if has(StateProperty::Linetype)
            && let Some(lt) = linetype_known
        {
            l.linetype = lt;
        }
        if has(StateProperty::Lineweight) {
            l.lineweight = s.lineweight;
        }
        if has(StateProperty::Transparency) {
            l.alpha = s.alpha;
        }
        if has(StateProperty::PlotStyle)
            && let Some(ps) = s.plot_style
        {
            l.plot_style = ps;
        }
        if has(StateProperty::VpFreeze) {
            if s.vp_frozen {
                out.vp_frozen.push(s.layer);
            } else {
                out.vp_thawed.push(s.layer);
            }
        }
    }
    if off_missing {
        let missing: Vec<Handle> = t.layers.handles().filter(|h| !seen.contains(h)).collect();
        for h in missing {
            if let Some(l) = t.layers.get_mut(h)
                && !l.off
            {
                l.off = true;
                out.turned_off += 1;
            }
        }
    }
    if t.layers.get(current).is_some_and(|l| !l.frozen) {
        t.current_layer = current;
    }
    Ok(out)
}

/// Renames a state (refused for a name another state has).
pub fn rename_layer_state(d: &mut Drafting, name: &str, new_name: &str) -> Result<(), String> {
    let Some(state) = layer_state(d, name) else {
        return Err(format!("The drawing has no layer state “{}”.", name.trim()));
    };
    check_state_name(d, new_name, Some(state.handle))?;
    let Some(dict) = states_dictionary(d) else {
        return Err(format!("The drawing has no layer state “{}”.", name.trim()));
    };
    let h = state.handle;
    let new_name = new_name.to_string();
    d.objects.modify(dict, |o| {
        let mut at = 0;
        while at + 1 < o.groups.len() {
            if o.groups[at].0 == 3 && handle_of(&o.groups[at + 1]) == Some(h) {
                o.groups[at].1 = new_name.clone();
            }
            at += 1;
        }
    });
    Ok(())
}

/// Deletes a state.
pub fn delete_layer_state(d: &mut Drafting, name: &str) -> Result<(), String> {
    let Some(state) = layer_state(d, name) else {
        return Err(format!("The drawing has no layer state “{}”.", name.trim()));
    };
    if let Some(dict) = states_dictionary(d) {
        d.objects
            .modify(dict, |o| remove_entry(&mut o.groups, state.handle));
    }
    d.objects.remove(state.handle);
    Ok(())
}

/// Changes a state's description.
pub fn describe_layer_state(d: &mut Drafting, name: &str, description: &str) -> Result<(), String> {
    let Some(state) = layer_state(d, name) else {
        return Err(format!("The drawing has no layer state “{}”.", name.trim()));
    };
    let description = description.to_string();
    d.objects.modify(state.handle, |o| {
        let start = body_start(&o.groups);
        match o.groups[start..].iter().position(|g| g.0 == 301) {
            Some(n) => o.groups[start + n].1 = description,
            None => {
                let at = o.groups[start..]
                    .iter()
                    .position(|g| g.0 == 330)
                    .map_or(o.groups.len(), |n| start + n);
                o.groups.insert(at, g(301, description));
            }
        }
    });
    Ok(())
}

/// What an import brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// The states' names, as the other drawing has them.
    pub states: Vec<String>,
    /// The states that replaced one of the same name.
    pub replaced: usize,
    /// The layers of its states this drawing lacks, left out.
    pub layers_left_out: usize,
}

impl Imported {
    /// What it did, in words.
    pub fn note(&self) -> String {
        if self.states.is_empty() {
            return "The drawing file has no layer states.".to_string();
        }
        let mut note = format!(
            "Imported {}.",
            super::manage::count_of(self.states.len(), "layer state", "layer states")
        );
        if self.replaced > 0 {
            note.push_str(&format!(
                " {} of the same name replaced.",
                super::manage::count_of(self.replaced, "state", "states")
            ));
        }
        if self.layers_left_out > 0 {
            note.push_str(&format!(
                " {} this drawing does not have left out.",
                super::manage::count_of(self.layers_left_out, "layer", "layers")
            ));
        }
        note
    }
}

/// Imports the layer states of another drawing (`names`: those, else
/// all): its layers and line types matched by name, the layers this
/// drawing lacks left out; a state of a name this drawing has replaces
/// it.
pub fn import_layer_states(
    d: &mut Drafting,
    source: &Drafting,
    names: &[String],
) -> Result<Imported, String> {
    let mut out = Imported::default();
    let wanted: Vec<SavedState> = layer_states(source)
        .into_iter()
        .filter(|s| {
            names.is_empty() || names.iter().any(|n| n.trim().eq_ignore_ascii_case(&s.name))
        })
        .collect();
    if let Some(missing) = names
        .iter()
        .find(|n| !wanted.iter().any(|s| s.name.eq_ignore_ascii_case(n.trim())))
    {
        return Err(format!(
            "The drawing file has no layer state “{}”.",
            missing.trim()
        ));
    }
    for s in wanted {
        let mut layers = Vec::with_capacity(s.layers.len());
        for l in &s.layers {
            let ours = source
                .tables
                .layers
                .get(l.layer)
                .and_then(|theirs| d.tables.layers.by_name(&theirs.name))
                .map(|ours| ours.handle);
            let Some(layer) = ours else {
                out.layers_left_out += 1;
                continue;
            };
            let linetype = l
                .linetype
                .and_then(|h| source.tables.linetypes.get(h))
                .and_then(|lt| d.tables.linetypes.by_name(&lt.name))
                .map(|lt| lt.handle);
            layers.push(StateLayer {
                layer,
                linetype,
                plot_style: None,
                ..l.clone()
            });
        }
        if layer_state(d, &s.name).is_some() {
            delete_layer_state(d, &s.name)?;
            out.replaced += 1;
        }
        let mut state = SavedState { layers, ..s };
        add_state(d, &mut state);
        out.states.push(state.name);
    }
    Ok(out)
}

/// Forgets deleted layers in every state: their entries removed.
pub(super) fn forget_layers(d: &mut Drafting, gone: &BTreeSet<Handle>) {
    let states: Vec<Handle> = layer_states(d)
        .iter()
        .filter(|s| s.layers.iter().any(|l| gone.contains(&l.layer)))
        .map(|s| s.handle)
        .collect();
    for h in states {
        d.objects.modify(h, |o| {
            let start = body_start(&o.groups);
            let first = o.groups[start..]
                .iter()
                .position(|g| g.0 == 330)
                .map_or(o.groups.len(), |n| start + n);
            let rest = o.groups.split_off(first);
            for (head, groups) in segments(&rest) {
                if handle_of(head).is_some_and(|h| gone.contains(&h)) {
                    continue;
                }
                o.groups.push(head.clone());
                o.groups.extend(groups.iter().cloned());
            }
        });
    }
}
