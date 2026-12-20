// SPDX-License-Identifier: MIT
//! Plot style tables made and edited (mitcad#5225): a new color-dependent
//! table (a style for each of the 255 indexed colors, `Color_1` to
//! `Color_255`, each keeping the object as it is) or a named one (`Normal`
//! alone); a table's description; a named table's styles added, renamed
//! and deleted (`Normal` stays, first); each style's established
//! properties set ([`StyleEdit`]). What is wrong is said in words, and
//! nothing is changed then.

use serde::Deserialize;

use super::table::{
    FillStyle, LineEnd, LineJoin, NORMAL, PlotStyle, PlotStyleTable, TableKind, fixed_linetype,
};

/// The word `"object"`: a style keeps the object's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectWord {
    Object,
}

/// A setting that is the object's own (`"object"`) or a value of its own.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum OrObject<T> {
    Object(ObjectWord),
    Value(T),
}

/// A style of a table: a named table's by name, a color-dependent table's
/// by its color index (1 to 255) or its name (`Color_7`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum StyleKey {
    Index(u32),
    Name(String),
}

/// What an edit sets of one style; what is left out stays.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleEdit {
    /// The style.
    pub style: StyleKey,
    #[serde(default)]
    pub description: Option<String>,
    /// `"object"` or `"#rrggbb"`.
    #[serde(default)]
    pub color: Option<OrObject<String>>,
    #[serde(default)]
    pub dither: Option<bool>,
    #[serde(default)]
    pub grayscale: Option<bool>,
    /// 0 (automatic) to 32.
    #[serde(default)]
    pub pen: Option<u8>,
    /// 0 (automatic) to 255.
    #[serde(default)]
    pub virtual_pen: Option<u8>,
    /// Percent, 0 to 100.
    #[serde(default)]
    pub screening: Option<u8>,
    /// `"object"` or a fixed line type, 0 to 30.
    #[serde(default)]
    pub linetype: Option<OrObject<u8>>,
    #[serde(default)]
    pub adaptive: Option<bool>,
    /// `"object"` or millimeters.
    #[serde(default)]
    pub lineweight: Option<OrObject<f64>>,
    #[serde(default)]
    pub line_end: Option<LineEnd>,
    #[serde(default)]
    pub line_join: Option<LineJoin>,
    #[serde(default)]
    pub fill: Option<FillStyle>,
}

/// A named style renamed.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

/// What an edit of a table changes, in this order: its description, the
/// styles deleted, renamed, added, then each style's properties.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableEdit {
    #[serde(default)]
    pub description: Option<String>,
    /// Named styles deleted, by name.
    #[serde(default)]
    pub delete: Vec<String>,
    #[serde(default)]
    pub rename: Vec<Rename>,
    /// Named styles added, by name, each keeping the object as it is.
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub styles: Vec<StyleEdit>,
}

/// A table's file name with its kind's extension: `.ctb` added to a
/// color-dependent table's name without it, `.stb` to a named one's; or
/// why the name cannot be one.
pub fn table_file_name(name: &str, kind: TableKind) -> Result<String, String> {
    let name = name.trim();
    let ext = match kind {
        TableKind::Color => ".ctb",
        TableKind::Named => ".stb",
    };
    let other = match kind {
        TableKind::Color => ".stb",
        TableKind::Named => ".ctb",
    };
    if name.is_empty() || name.contains(['/', '\\', ':', '"']) {
        return Err("A plot style table's name is a file name, without folders.".to_string());
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(other) {
        return Err(format!(
            "A {} table's file name ends in {ext}.",
            kind_words(kind)
        ));
    }
    if lower.ends_with(ext) {
        return Ok(name.to_string());
    }
    Ok(format!("{name}{ext}"))
}

fn kind_words(kind: TableKind) -> &'static str {
    match kind {
        TableKind::Color => "color-dependent",
        TableKind::Named => "named",
    }
}

impl PlotStyleTable {
    /// A new table: a color-dependent one's 255 colors, a named one's
    /// `Normal`, each keeping the object as it is.
    pub fn new_table(name: &str, kind: TableKind, description: &str) -> Result<Self, String> {
        let name = table_file_name(name, kind)?;
        let styles = match kind {
            TableKind::Color => (1..=255)
                .map(|i| PlotStyle::object(format!("Color_{i}")))
                .collect(),
            TableKind::Named => vec![PlotStyle::object(NORMAL)],
        };
        Ok(PlotStyleTable {
            name,
            kind,
            description: description.to_string(),
            styles,
        })
    }

    /// Where a style is in the table, by its key; None when it has none.
    pub fn style_position(&self, key: &StyleKey) -> Option<usize> {
        match key {
            StyleKey::Index(i) if self.kind == TableKind::Color => usize::try_from(*i)
                .ok()
                .filter(|i| (1..=255).contains(i))
                .map(|i| i - 1),
            StyleKey::Index(_) => None,
            StyleKey::Name(name) => {
                let name = name.trim();
                if self.kind == TableKind::Color
                    && let Ok(i) = name.parse::<usize>()
                {
                    return Some(i).filter(|i| (1..=255).contains(i)).map(|i| i - 1);
                }
                self.styles
                    .iter()
                    .position(|s| s.name.eq_ignore_ascii_case(name))
            }
        }
    }

    /// Edits the table as `edit` says, all of it or, with a reason in
    /// words, nothing.
    pub fn edit(&mut self, edit: &TableEdit) -> Result<(), String> {
        let mut t = self.clone();
        if let Some(d) = &edit.description {
            t.description = d.clone();
        }
        let named = t.kind == TableKind::Named;
        if !named && !(edit.delete.is_empty() && edit.rename.is_empty() && edit.add.is_empty()) {
            return Err(
                "A color-dependent table has a style for each color: none is added, renamed \
                 or deleted."
                    .to_string(),
            );
        }
        for name in &edit.delete {
            let at = t.named_position(name)?;
            if at == 0 {
                return Err(format!(
                    "{NORMAL} is every named table's first style: it stays."
                ));
            }
            t.styles.remove(at);
        }
        for r in &edit.rename {
            let at = t.named_position(&r.from)?;
            if at == 0 {
                return Err(format!("{NORMAL} keeps its name."));
            }
            let to = new_style_name(&r.to)?;
            if t.styles
                .iter()
                .enumerate()
                .any(|(i, s)| i != at && s.name.eq_ignore_ascii_case(&to))
            {
                return Err(format!("The table has a style “{to}” already."));
            }
            t.styles[at].name = to;
        }
        for name in &edit.add {
            let name = new_style_name(name)?;
            if t.styles.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
                return Err(format!("The table has a style “{name}” already."));
            }
            t.styles.push(PlotStyle::object(name));
        }
        for e in &edit.styles {
            let Some(at) = t.style_position(&e.style) else {
                return Err(match &e.style {
                    StyleKey::Index(i) => format!("The table has no style {i}."),
                    StyleKey::Name(n) => format!("The table has no style “{}”.", n.trim()),
                });
            };
            set_style(&mut t.styles[at], e)?;
        }
        *self = t;
        Ok(())
    }

    /// A named style's place by name, or why there is none.
    fn named_position(&self, name: &str) -> Result<usize, String> {
        self.styles
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("The table has no style “{}”.", name.trim()))
    }
}

/// A new style name, trimmed, or why it cannot be one.
pub fn new_style_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A plot style's name has a letter or more.".to_string());
    }
    if name.contains(['"', '\n', '\r', '{', '}', '=']) {
        return Err("A plot style's name has no quote, brace or equals sign.".to_string());
    }
    Ok(name.to_string())
}

/// A color written `#rrggbb`.
fn hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Sets what an edit gives of one style.
fn set_style(s: &mut PlotStyle, e: &StyleEdit) -> Result<(), String> {
    if let Some(d) = &e.description {
        if d.contains(['\n', '\r']) {
            return Err("A plot style's description is one line.".to_string());
        }
        s.description = d.clone();
    }
    match &e.color {
        None => {}
        Some(OrObject::Object(_)) => s.color = None,
        Some(OrObject::Value(text)) => match hex_color(text) {
            Some(rgb) => s.color = Some(rgb),
            None => {
                return Err(format!(
                    "A plot style's color is \"object\" or #rrggbb, not {}.",
                    text.trim()
                ));
            }
        },
    }
    if let Some(v) = e.dither {
        s.dither = v;
    }
    if let Some(v) = e.grayscale {
        s.grayscale = v;
    }
    if let Some(p) = e.pen {
        if p > 32 {
            return Err("A pen number is 0 (automatic) to 32.".to_string());
        }
        s.pen = p;
    }
    if let Some(p) = e.virtual_pen {
        s.virtual_pen = p;
    }
    if let Some(v) = e.screening {
        if v > 100 {
            return Err("Screening is 0 to 100 percent.".to_string());
        }
        s.screening = v;
    }
    match e.linetype {
        None => {}
        Some(OrObject::Object(_)) => s.linetype = None,
        Some(OrObject::Value(n)) => {
            if fixed_linetype(n).is_none() {
                return Err("A plot style's line type is \"object\" or 0 to 30.".to_string());
            }
            s.linetype = Some(n);
        }
    }
    if let Some(v) = e.adaptive {
        s.adaptive = v;
    }
    match e.lineweight {
        None => {}
        Some(OrObject::Object(_)) => s.lineweight = None,
        Some(OrObject::Value(w)) => {
            if !(w.is_finite() && w > 0.0 && w <= 10.0) {
                return Err(
                    "A plot style's line weight is \"object\" or more than 0 and at most 10 mm."
                        .to_string(),
                );
            }
            s.lineweight = Some(w);
        }
    }
    if let Some(v) = e.line_end {
        s.line_end = v;
    }
    if let Some(v) = e.line_join {
        s.line_join = v;
    }
    if let Some(v) = e.fill {
        s.fill = v;
    }
    Ok(())
}
