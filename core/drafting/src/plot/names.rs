// SPDX-License-Identifier: MIT
//! A drawing's named plot styles and its plot style mode (mitcad#5225).
//!
//! - The names: a layer and an entity name a plot style by the handle of a
//!   placeholder (`ACDBPLACEHOLDER`) that the plot style name dictionary
//!   (`ACAD_PLOTSTYLENAME`, named by the root dictionary) lists by name,
//!   as a file has them ([`super::plot_style_names`]). A name MitCad gives
//!   that the dictionary lacks is added to it as a placeholder of its own
//!   ([`ensure_style`]); a drawing without the dictionary gets one, with
//!   `Normal` its default, and a root dictionary naming it when it has none.
//!   They are raw objects ([`crate::raw`]): the DXF writer writes them as
//!   it writes a file's.
//! - The current plot style new entities take ([`current_style`]): the
//!   header's `$CEPSNTYPE` (0 by layer, 1 by block, 2 the dictionary's
//!   default, 3 a name, by `$CEPSNID`'s handle), what the CPLOTSTYLE
//!   setting names.
//! - The mode ([`convert_to_named`], [`convert_to_color`]): a drawing's
//!   plot styles color-dependent (`$PSTYLEMODE` 1, a new drawing's) or
//!   named (0), converted as the established command converts them: to
//!   named, through a color-dependent table whose colors become named
//!   styles (`Color_1` to `Color_255`, in a named table of the same stem
//!   that the drawing gets), each layer and each entity of a color of its
//!   own given the style of its color; to color-dependent, every name
//!   dropped (layers and entities by layer again). The sheets' tables
//!   follow.

use crate::entity::{Color, Entity, PlotStyleRef};
use crate::handle::Handle;
use crate::header::{Header, HeaderVar};
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;

use super::table::{NORMAL, PlotStyle, PlotStyleTable, TableKind};
use super::{color_dependent, nearest_index};

/// The plot style name dictionary's name in the root dictionary.
const DICTIONARY: &str = "ACAD_PLOTSTYLENAME";

fn is_dictionary(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("DICTIONARY") || kind.eq_ignore_ascii_case("ACDBDICTIONARYWDFLT")
}

/// A dictionary's entries in its order: each DXF 3 with the 350 or 360
/// after it.
fn entries(groups: &[RawGroup]) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for g in groups {
        match g.0 {
            3 => name = Some(g.1.trim()),
            350 | 360 => {
                if let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&g.1)) {
                    out.push((n.to_string(), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// The root dictionary: the dictionary whose owner is 0.
fn root(d: &Drafting) -> Option<&RawObject> {
    d.objects
        .iter()
        .map(|o| &**o)
        .find(|o| is_dictionary(&o.kind) && o.value(330).is_some_and(|v| v.trim() == "0"))
}

/// The plot style name dictionary: the root's entry; without one, a
/// dictionary with a default whose entries are placeholders.
pub fn style_dictionary(d: &Drafting) -> Option<Handle> {
    let named = root(d).and_then(|root| {
        entries(&root.groups)
            .into_iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(DICTIONARY))
            .map(|(_, h)| h)
    });
    if let Some(h) = named {
        return d
            .objects
            .get(h)
            .is_some_and(|o| is_dictionary(&o.kind))
            .then_some(h);
    }
    let placeholder = |h: Handle| {
        d.objects
            .get(h)
            .is_some_and(|o| o.kind.trim().eq_ignore_ascii_case("ACDBPLACEHOLDER"))
    };
    d.objects
        .iter()
        .find(|o| {
            o.kind.trim().eq_ignore_ascii_case("ACDBDICTIONARYWDFLT")
                && entries(&o.groups).iter().any(|(_, h)| placeholder(*h))
        })
        .map(|o| o.handle)
}

/// The drawing's named plot styles in the dictionary's order, each with
/// its placeholder's handle; none without the dictionary.
pub fn style_names(d: &Drafting) -> Vec<(String, Handle)> {
    style_dictionary(d)
        .and_then(|h| d.objects.get(h))
        .map(|o| entries(&o.groups))
        .unwrap_or_default()
}

/// The placeholder of a named plot style (any case).
pub fn find_style(d: &Drafting, name: &str) -> Option<Handle> {
    style_names(d)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
        .map(|(_, h)| h)
}

/// The name of a plot style's placeholder.
pub fn style_name(d: &Drafting, handle: Handle) -> Option<String> {
    style_names(d)
        .into_iter()
        .find(|(_, h)| *h == handle)
        .map(|(n, _)| n)
}

fn g(code: i32, value: impl Into<String>) -> RawGroup {
    RawGroup::new(code, value)
}

/// Where a dictionary's entries end: before its `AcDbDictionaryWithDefault`
/// marker, its default (340) or its extended data, else at its end.
fn entries_end(groups: &[RawGroup]) -> usize {
    groups
        .iter()
        .position(|x| {
            (x.0 == 100 && x.1.trim().eq_ignore_ascii_case("AcDbDictionaryWithDefault"))
                || x.0 == 340
                || x.0 >= 1000
        })
        .unwrap_or(groups.len())
}

/// A placeholder owned by a dictionary.
fn placeholder(handle: Handle, owner: Handle) -> RawObject {
    RawObject {
        kind: "ACDBPLACEHOLDER".to_string(),
        handle,
        groups: vec![
            g(102, "{ACAD_REACTORS"),
            g(330, owner.hex()),
            g(102, "}"),
            g(330, owner.hex()),
        ],
    }
}

/// The plot style name dictionary, made (with `Normal`, its default) when
/// the drawing has none, and a root dictionary naming it when it has no
/// root.
fn ensure_dictionary(d: &mut Drafting) -> Handle {
    if let Some(h) = style_dictionary(d) {
        return h;
    }
    let root = match root(d).map(|o| o.handle) {
        Some(h) => h,
        None => {
            let h = d.next_handle();
            d.objects.push(RawObject {
                kind: "DICTIONARY".to_string(),
                handle: h,
                groups: vec![g(330, "0"), g(100, "AcDbDictionary"), g(281, "1")],
            });
            h
        }
    };
    let dict = d.next_handle();
    let normal = d.next_handle();
    d.objects.push(RawObject {
        kind: "ACDBDICTIONARYWDFLT".to_string(),
        handle: dict,
        groups: vec![
            g(102, "{ACAD_REACTORS"),
            g(330, root.hex()),
            g(102, "}"),
            g(330, root.hex()),
            g(100, "AcDbDictionary"),
            g(281, "1"),
            g(3, NORMAL),
            g(350, normal.hex()),
            g(100, "AcDbDictionaryWithDefault"),
            g(340, normal.hex()),
        ],
    });
    d.objects.push(placeholder(normal, dict));
    d.objects.modify(root, |o| {
        let at = o
            .groups
            .iter()
            .position(|x| x.0 >= 1000)
            .unwrap_or(o.groups.len());
        o.groups.insert(at, g(3, DICTIONARY));
        o.groups.insert(at + 1, g(350, dict.hex()));
    });
    dict
}

/// The placeholder of a named plot style: the drawing's, or one added to
/// its plot style name dictionary (made first when it has none).
pub fn ensure_style(d: &mut Drafting, name: &str) -> Handle {
    if let Some(h) = find_style(d, name) {
        return h;
    }
    let dict = ensure_dictionary(d);
    if let Some(h) = find_style(d, name) {
        return h;
    }
    let h = d.next_handle();
    d.objects.push(placeholder(h, dict));
    let name = name.trim().to_string();
    d.objects.modify(dict, |o| {
        let at = entries_end(&o.groups);
        o.groups.insert(at, g(3, name));
        o.groups.insert(at + 1, g(350, h.hex()));
    });
    h
}

// --- The header ----------------------------------------------------------------------

/// Sets a header variable kept as a file has it, or takes it out (None).
fn set_var(header: &mut Header, name: &str, groups: Option<Vec<RawGroup>>) {
    let at = header
        .others
        .iter()
        .position(|v| v.name.eq_ignore_ascii_case(name));
    match (at, groups) {
        (Some(i), Some(groups)) => header.others[i].groups = groups,
        (Some(i), None) => {
            header.others.remove(i);
        }
        (None, Some(groups)) => header.others.push(HeaderVar {
            name: name.to_string(),
            groups,
        }),
        (None, None) => {}
    }
}

/// Sets the plot style mode, `$PSTYLEMODE`: color-dependent (1) or named
/// (0).
pub fn set_color_dependent(header: &mut Header, color: bool) {
    let value = if color { "1" } else { "0" };
    set_var(header, "$PSTYLEMODE", Some(vec![g(290, value)]));
}

/// The plot style new entities take: `$CEPSNTYPE` and `$CEPSNID`; by
/// layer when the header has neither.
pub fn current_style(header: &Header) -> PlotStyleRef {
    let kind = header
        .other("$CEPSNTYPE")
        .and_then(|v| v.groups.first())
        .and_then(|x| x.1.trim().parse::<i64>().ok())
        .unwrap_or(0);
    match kind {
        1 => PlotStyleRef::ByBlock,
        2 => PlotStyleRef::Default,
        3 => header
            .other("$CEPSNID")
            .and_then(|v| v.groups.first())
            .and_then(|x| Handle::parse_hex(&x.1))
            .filter(|h| !h.is_none())
            .map_or(PlotStyleRef::ByLayer, PlotStyleRef::Handle),
        _ => PlotStyleRef::ByLayer,
    }
}

/// Sets the plot style new entities take; by layer takes the variables
/// out.
pub fn set_current_style(header: &mut Header, style: PlotStyleRef) {
    let (kind, id) = match style {
        PlotStyleRef::ByLayer => {
            set_var(header, "$CEPSNTYPE", None);
            set_var(header, "$CEPSNID", None);
            return;
        }
        PlotStyleRef::ByBlock => (1, None),
        PlotStyleRef::Default => (2, None),
        PlotStyleRef::Handle(h) => (3, Some(h)),
    };
    set_var(header, "$CEPSNTYPE", Some(vec![g(380, kind.to_string())]));
    set_var(header, "$CEPSNID", id.map(|h| vec![g(390, h.hex())]));
}

/// A plot style setting's name: ByLayer, ByBlock, the dictionary's default
/// (Normal) or the name of its placeholder.
pub fn style_ref_name(d: &Drafting, style: PlotStyleRef) -> String {
    match style {
        PlotStyleRef::ByLayer => "ByLayer".to_string(),
        PlotStyleRef::ByBlock => "ByBlock".to_string(),
        PlotStyleRef::Default => NORMAL.to_string(),
        PlotStyleRef::Handle(h) => style_name(d, h).unwrap_or_else(|| NORMAL.to_string()),
    }
}

/// A plot style setting of a name: ByLayer, ByBlock, or a named style (any
/// case; added to the drawing's names when it lacks it).
pub fn style_ref_of(d: &mut Drafting, name: &str) -> PlotStyleRef {
    let name = name.trim();
    if name.eq_ignore_ascii_case("ByLayer") {
        PlotStyleRef::ByLayer
    } else if name.eq_ignore_ascii_case("ByBlock") {
        PlotStyleRef::ByBlock
    } else {
        PlotStyleRef::Handle(ensure_style(d, name))
    }
}

// --- The mode ------------------------------------------------------------------------

/// What a conversion of the plot style mode changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    /// The named table made from the color-dependent one (to named).
    pub table: Option<String>,
    pub layers: usize,
    pub entities: usize,
    pub sheets: usize,
}

/// A color's index for a table: an indexed color's own, a true color's
/// nearest, 7 for by layer and by block.
fn index_of(color: Color) -> u8 {
    match color {
        Color::Index(i) if i > 0 => i,
        Color::Rgb(rgb) => nearest_index(rgb),
        _ => 7,
    }
}

/// The named table a color-dependent one converts to: its name's stem
/// with `.stb`, `Normal` first, then a style of each color named as the
/// color-dependent table names it, with its properties.
pub fn converted_table(ctb: &PlotStyleTable) -> PlotStyleTable {
    let stem = ctb
        .name
        .rsplit_once('.')
        .map_or(ctb.name.as_str(), |(stem, _)| stem);
    let mut styles = vec![PlotStyle::object(NORMAL)];
    for (i, s) in ctb.styles.iter().enumerate() {
        let mut s = s.clone();
        if s.name.trim().is_empty() || s.name.eq_ignore_ascii_case(NORMAL) {
            s.name = format!("Color_{}", i + 1);
        }
        styles.push(s);
    }
    PlotStyleTable {
        name: format!("{stem}.stb"),
        kind: TableKind::Named,
        description: format!("Converted from {}", ctb.name),
        styles,
    }
}

/// Where an entity is: a space (0 the model space, then the paper spaces
/// in their order) or a block, by its handle.
#[derive(Clone, Copy, Debug)]
enum Place {
    Space(usize),
    Block(Handle),
}

/// A color's style name among a converted table's (the color's own, 1 to
/// 255); `Normal` past them.
fn color_style(names: &[String], color: Color) -> String {
    names
        .get(usize::from(index_of(color)) - 1)
        .cloned()
        .unwrap_or_else(|| NORMAL.to_string())
}

/// Every space's and block's entities of a color of their own, each with
/// its color's style name.
fn colored_entities(d: &Drafting, names: &[String]) -> Vec<(Place, Handle, String)> {
    let name_of = |e: &Entity| match e.common.color {
        Color::ByLayer | Color::ByBlock => None,
        c => Some(color_style(names, c)),
    };
    let mut out = Vec::new();
    let spaces = std::iter::once(&d.model).chain(d.papers.values());
    for (k, space) in spaces.enumerate() {
        for e in space.iter() {
            if let Some(n) = name_of(e) {
                out.push((Place::Space(k), e.handle, n));
            }
        }
    }
    for b in d.tables.blocks.iter() {
        for e in b.entities.iter() {
            if let Some(n) = name_of(e) {
                out.push((Place::Block(b.handle), e.handle, n));
            }
        }
    }
    out
}

/// Converts a color-dependent drawing to named plot styles through `ctb`
/// (a color-dependent table): the drawing gets its converted named table
/// ([`converted_table`]), each layer the style of its color, each entity
/// of a color of its own the style of its, and each sheet plotting with a
/// color-dependent table the named one. Refused, in words, for a drawing
/// that is named already or a table that is not color-dependent.
pub fn convert_to_named(d: &mut Drafting, ctb: &PlotStyleTable) -> Result<Converted, String> {
    if !color_dependent(&d.header) {
        return Err("The drawing uses named plot styles already.".to_string());
    }
    if ctb.kind != TableKind::Color {
        return Err(format!(
            "“{}” is no color-dependent plot style table: colors are converted through one.",
            ctb.name
        ));
    }
    let stb = converted_table(ctb);
    // A color's style name: the converted table's style after Normal.
    let names: Vec<String> = stb.styles[1..].iter().map(|s| s.name.clone()).collect();
    let mut done = Converted {
        table: Some(stb.name.clone()),
        ..Converted::default()
    };
    // The layers.
    let layers: Vec<(Handle, String)> = d
        .tables
        .layers
        .iter()
        .map(|l| (l.handle, color_style(&names, l.color)))
        .collect();
    for (layer, name) in layers {
        let h = ensure_style(d, &name);
        if let Some(l) = d.tables_mut().layers.get_mut(layer) {
            l.plot_style = h;
            done.layers += 1;
        }
    }
    // The entities of a color of their own.
    let colored = colored_entities(d, &names);
    let keys: Vec<String> = d.papers.keys().cloned().collect();
    for (place, entity, name) in colored {
        let h = PlotStyleRef::Handle(ensure_style(d, &name));
        let set = |e: &mut Entity| e.common.plot_style = h;
        let changed = match place {
            Place::Space(0) => d.model.modify(entity, set),
            Place::Space(k) => d
                .papers
                .get_mut(&keys[k - 1])
                .is_some_and(|store| store.modify(entity, set)),
            Place::Block(block) => d
                .tables_mut()
                .blocks
                .get_mut(block)
                .is_some_and(|b| b.entities.modify(entity, set)),
        };
        if changed {
            done.entities += 1;
        }
    }
    // The table, and the sheets plotting with a color-dependent one.
    let tables = d.tables_mut();
    tables
        .plot_style_tables
        .retain(|t| !t.name.eq_ignore_ascii_case(&stb.name));
    for s in tables.plot_settings.values_mut() {
        if s.style_table.to_ascii_lowercase().ends_with(".ctb") {
            s.style_table = stb.name.clone();
            done.sheets += 1;
        }
    }
    tables.plot_style_tables.push(stb);
    set_color_dependent(d.header_mut(), false);
    Ok(done)
}

/// Converts a named drawing to color-dependent plot styles: every layer's
/// and entity's plot style name dropped (by layer again), the current
/// plot style by layer, and each sheet plotting with a named table given
/// `ctb` (a color-dependent table's name; none when empty). Refused, in
/// words, for a drawing that is color-dependent already.
pub fn convert_to_color(d: &mut Drafting, ctb: &str) -> Result<Converted, String> {
    if color_dependent(&d.header) {
        return Err("The drawing uses color-dependent plot styles already.".to_string());
    }
    let ctb = ctb.trim();
    if !ctb.is_empty() && !ctb.to_ascii_lowercase().ends_with(".ctb") {
        return Err(format!(
            "“{ctb}” is no color-dependent plot style table (a .ctb file)."
        ));
    }
    let mut done = Converted::default();
    let named = |e: &Entity| {
        matches!(
            e.common.plot_style,
            PlotStyleRef::Handle(_) | PlotStyleRef::Default
        )
    };
    let by_layer = |e: &mut Entity| e.common.plot_style = PlotStyleRef::ByLayer;
    let spaces = std::iter::once(&mut d.model).chain(d.papers.values_mut());
    for space in spaces {
        let handles: Vec<Handle> = space
            .iter()
            .filter(|e| named(e))
            .map(|e| e.handle)
            .collect();
        done.entities += space.modify_many(&handles, by_layer);
    }
    let tables = d.tables_mut();
    let blocks: Vec<Handle> = tables.blocks.handles().collect();
    for b in blocks {
        if let Some(b) = tables.blocks.get_mut(b) {
            let handles: Vec<Handle> = b
                .entities
                .iter()
                .filter(|e| named(e))
                .map(|e| e.handle)
                .collect();
            done.entities += b.entities.modify_many(&handles, by_layer);
        }
    }
    let layers: Vec<Handle> = tables.layers.handles().collect();
    for h in layers {
        if let Some(l) = tables.layers.get_mut(h)
            && !l.plot_style.is_none()
        {
            l.plot_style = Handle::NONE;
            done.layers += 1;
        }
    }
    for s in tables.plot_settings.values_mut() {
        if s.style_table.to_ascii_lowercase().ends_with(".stb") {
            s.style_table = ctb.to_string();
            done.sheets += 1;
        }
    }
    let header = d.header_mut();
    set_current_style(header, PlotStyleRef::ByLayer);
    set_color_dependent(header, true);
    Ok(done)
}
