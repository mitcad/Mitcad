// SPDX-License-Identifier: MIT
//! Text styles (mitcad#4744): the text style table's edits (a new style,
//! its font, height, width factor, oblique angle and mirroring, the
//! current style) and a style resolved for the layout, the renderer and
//! the commands that write texts (a dimension's text too, mitcad#4745:
//! [`Tables::text_style_for`] and [`TextStyleUse::text`]).
//!
//! The established drafting meanings: a style's **height** 0 lets each
//! text give its own height (a command asks for it), any other height is
//! every new text's; its **width factor** and **oblique angle** are copied
//! into a single-line text as it is written (the text keeps them when the
//! style changes later), while a multiline text takes them from its style
//! when it is drawn. The style `Standard` keeps its name.

use std::collections::HashMap;
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use crate::entity::{Entity, EntityKind, Text, TextFace};
use crate::handle::{Handle, HandleSeed};
use crate::kinds::MLeaderContent;
use crate::raw::Attached;
use crate::shx::{BigEncoding, FontLibrary, StyleFonts};
use crate::space::Drafting;
use crate::tables::{Tables, TextStyle};

use super::fonts::{FontKind, FontMetrics, shape_metrics, sheet_metrics};
use super::layout::Look;

/// The drawn face of each text, by handle.
type Faces = HashMap<Handle, Option<Box<TextFace>>>;

/// The letters a style's name cannot have, as a layer's cannot.
pub use crate::layers::NAME_REFUSED;

/// The steepest oblique angle a style takes, radians (85°).
pub const MAX_OBLIQUE: f64 = 85.0 * std::f64::consts::PI / 180.0;

/// What a text style edit changes; None keeps a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyleEdit {
    pub name: Option<String>,
    /// A font file or family; empty for the sheets' font.
    pub font: Option<String>,
    pub big_font: Option<String>,
    /// 0 lets each text give its own.
    pub height: Option<f64>,
    pub width_factor: Option<f64>,
    /// Radians.
    pub oblique: Option<f64>,
    pub backwards: Option<bool>,
    pub upside_down: Option<bool>,
    /// Makes it the current style.
    pub current: bool,
}

/// A style as a text is written and drawn with it.
#[derive(Clone)]
pub struct TextStyleUse {
    /// Its entry (none when the drawing has no style at all).
    pub handle: Handle,
    pub name: String,
    /// Its font as the style names it, and the font's kind.
    pub font: String,
    pub kind: FontKind,
    /// Its fixed height; 0 when each text gives its own.
    pub height: f64,
    pub look: Look,
    /// 2 backwards, 4 upside down.
    pub flags: u8,
    /// The widths the layout measures its letters with.
    pub metrics: Arc<dyn FontMetrics>,
    /// Its shape fonts (mitcad#4903) when its font is one: the renderer
    /// draws its texts' strokes with them.
    pub shapes: Option<StyleFonts>,
}

impl std::fmt::Debug for TextStyleUse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextStyleUse")
            .field("handle", &self.handle)
            .field("name", &self.name)
            .field("font", &self.font)
            .field("height", &self.height)
            .field("look", &self.look)
            .field("shapes", &self.shapes.is_some())
            .finish()
    }
}

impl TextStyleUse {
    /// The style a text without one is drawn with: the sheets' font.
    pub fn plain() -> TextStyleUse {
        TextStyleUse::of(&TextStyle {
            handle: Handle::NONE,
            name: "Standard".to_string(),
            font: String::new(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            flags: 0,
            attached: Attached::default(),
        })
    }

    /// A style entry as it is used, its shape fonts from the shared font
    /// library.
    pub fn of(style: &TextStyle) -> TextStyleUse {
        TextStyleUse::of_in(style, FontLibrary::shared(), None)
    }

    /// A style entry as it is used, its shape fonts from `library`, a big
    /// font's codes in `encoding` (the drawing's Asian code page, if any).
    pub fn of_in(
        style: &TextStyle,
        library: &FontLibrary,
        encoding: Option<BigEncoding>,
    ) -> TextStyleUse {
        let width_factor = if style.width_factor.is_finite() && style.width_factor > 0.0 {
            style.width_factor
        } else {
            1.0
        };
        let oblique = if style.oblique.is_finite() {
            style.oblique
        } else {
            0.0
        };
        let shaped = shape_metrics(library, &style.font, &style.big_font, encoding);
        let shapes = shaped.as_ref().map(|m| m.fonts().clone());
        let metrics: Arc<dyn FontMetrics> = match shaped {
            Some(metrics) => metrics as Arc<dyn FontMetrics>,
            None => sheet_metrics(),
        };
        TextStyleUse {
            handle: style.handle,
            name: style.name.clone(),
            font: style.font.clone(),
            kind: FontKind::of(&style.font),
            height: if style.height.is_finite() {
                style.height.max(0.0)
            } else {
                0.0
            },
            look: Look {
                width_factor,
                oblique,
            },
            flags: style.flags & 6,
            metrics,
            shapes,
        }
    }

    /// The height a new text takes: the style's fixed one, else `asked`.
    pub fn height_or(&self, asked: f64) -> f64 {
        if self.height > 0.0 {
            self.height
        } else {
            asked
        }
    }

    /// A single-line text in this style at `at`, its baseline turned by
    /// `rotation`, left aligned: the style's width factor, oblique angle
    /// and mirroring copied into it, its height the style's fixed one or
    /// `height`.
    pub fn text(&self, at: P2, height: f64, rotation: f64, text: &str) -> Text {
        Text {
            at,
            align_at: None,
            height: self.height_or(height),
            text: text.to_string(),
            rotation,
            width_factor: self.look.width_factor,
            oblique: self.look.oblique,
            style: self.handle,
            halign: 0,
            valign: 0,
            flags: self.flags,
        }
    }
}

/// Refuses a style name that is empty, has a refused letter or is taken
/// by another style.
fn check_style_name(tables: &Tables, name: &str, own: Option<Handle>) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A text style needs a name.".to_string());
    }
    if name.trim() != name {
        return Err("A text style's name cannot start or end with a space.".to_string());
    }
    if let Some(bad) = name.chars().find(|c| NAME_REFUSED.contains(*c)) {
        return Err(format!(
            "A text style's name cannot have “{bad}”: none of {NAME_REFUSED}"
        ));
    }
    if let Some(other) = tables
        .text_styles
        .by_name(name)
        .filter(|s| Some(s.handle) != own)
    {
        return Err(format!(
            "The drawing has a text style “{}” already.",
            other.name
        ));
    }
    Ok(())
}

/// The first free name `Style1`, `Style2`, … of the tables.
pub fn free_text_style_name(tables: &Tables) -> String {
    (1..)
        .map(|n| format!("Style{n}"))
        .find(|name| tables.text_styles.by_name(name).is_none())
        .unwrap_or_else(|| "Style".to_string())
}

impl Tables {
    /// A text style named by its name (without case) or its handle.
    pub fn text_style_named(&self, text: &str) -> Option<Handle> {
        if let Some(style) = self.text_styles.by_name(text) {
            return Some(style.handle);
        }
        Handle::parse_hex(text).filter(|h| self.text_styles.contains(*h))
    }

    /// The style a text of style `handle` is written and drawn with: its
    /// own, else the current one, else `Standard`, else the sheets' font.
    pub fn text_style_for(&self, handle: Handle) -> TextStyleUse {
        self.text_style_in(handle, None)
    }

    /// [`Tables::text_style_for`] with a big font's codes in `encoding`
    /// (the drawing's Asian code page, `$DWGCODEPAGE`), as the renderer
    /// draws it.
    pub fn text_style_in(&self, handle: Handle, encoding: Option<BigEncoding>) -> TextStyleUse {
        self.text_styles
            .get(handle)
            .or_else(|| self.text_styles.get(self.current_text_style))
            .or_else(|| self.text_styles.by_name("Standard"))
            .or_else(|| self.text_styles.iter().next())
            .map_or_else(TextStyleUse::plain, |style| {
                TextStyleUse::of_in(style, FontLibrary::shared(), encoding)
            })
    }

    /// What a text's box takes from its style ([`TextFace`], mitcad#5015)
    /// for a text, multiline text, attribute definition or multileader
    /// text: its style's font and big font when they are shape fonts, and
    /// a multiline text's style's width factor and oblique angle; None
    /// when the sheets' font measures it upright at width factor 1, and
    /// for another kind.
    pub fn text_face(&self, kind: &EntityKind) -> Option<Box<TextFace>> {
        let (style, multiline) = text_style_of(kind)?;
        let used = self.text_style_for(style);
        let look = if multiline {
            used.look
        } else {
            Look::default()
        };
        if used.shapes.is_none() && look == Look::default() {
            return None;
        }
        let big_font = self
            .text_styles
            .get(used.handle)
            .map(|s| s.big_font.clone())
            .unwrap_or_default();
        Some(Box::new(TextFace {
            font: used.font,
            big_font,
            width_factor: look.width_factor,
            oblique: look.oblique,
        }))
    }

    /// The current text style, as a new text is written with it.
    pub fn current_text_style_use(&self) -> TextStyleUse {
        self.text_style_for(self.current_text_style)
    }

    /// Adds a text style named `name` with a new handle from `seed`, as
    /// `Standard` is: the sheets' font, each text's own height, width
    /// factor 1, upright.
    pub fn add_text_style(&mut self, seed: &mut HandleSeed, name: &str) -> Result<Handle, String> {
        check_style_name(self, name, None)?;
        let handle = seed.next_handle();
        self.text_styles.insert(TextStyle {
            handle,
            name: name.to_string(),
            font: String::new(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            flags: 0,
            attached: Attached::default(),
        });
        Ok(handle)
    }

    /// Changes a text style; nothing changes when the edit is refused.
    pub fn edit_text_style(&mut self, handle: Handle, edit: &TextStyleEdit) -> Result<(), String> {
        let Some(style) = self.text_styles.get(handle) else {
            return Err("The drawing has no such text style.".to_string());
        };
        if let Some(name) = &edit.name
            && *name != style.name
        {
            if style.name.eq_ignore_ascii_case("Standard") {
                return Err("The Standard text style keeps its name.".to_string());
            }
            check_style_name(self, name, Some(handle))?;
        }
        if let Some(h) = edit.height
            && !(h.is_finite() && h >= 0.0)
        {
            return Err("A text style's height is 0 (each text's own) or more.".to_string());
        }
        if let Some(w) = edit.width_factor
            && !(w.is_finite() && w > 0.0 && w <= 100.0)
        {
            return Err("A width factor is more than 0 and at most 100.".to_string());
        }
        if let Some(o) = edit.oblique
            && !(o.is_finite() && o.abs() <= MAX_OBLIQUE + 1e-12)
        {
            return Err("An oblique angle is at most 85° either way.".to_string());
        }
        if let Some(font) = &edit.font
            && font.trim() != font
        {
            return Err("A font's name cannot start or end with a space.".to_string());
        }
        let Some(style) = self.text_styles.get_mut(handle) else {
            return Err("The drawing has no such text style.".to_string());
        };
        if let Some(name) = &edit.name {
            style.name = name.clone();
        }
        if let Some(font) = &edit.font {
            style.font = font.clone();
        }
        if let Some(big) = &edit.big_font {
            style.big_font = big.trim().to_string();
        }
        if let Some(h) = edit.height {
            style.height = h;
        }
        if let Some(w) = edit.width_factor {
            style.width_factor = w;
        }
        if let Some(o) = edit.oblique {
            style.oblique = o;
        }
        let flag = |flags: &mut u8, bit: u8, on: Option<bool>| match on {
            Some(true) => *flags |= bit,
            Some(false) => *flags &= !bit,
            None => {}
        };
        flag(&mut style.flags, 2, edit.backwards);
        flag(&mut style.flags, 4, edit.upside_down);
        if edit.current {
            self.current_text_style = handle;
        }
        Ok(())
    }

    /// Makes a text style the current one.
    pub fn set_current_text_style(&mut self, handle: Handle) -> Result<(), String> {
        if !self.text_styles.contains(handle) {
            return Err("The drawing has no such text style.".to_string());
        }
        self.current_text_style = handle;
        Ok(())
    }
}

/// The text style of a kind whose box is a text's (mitcad#5015), and
/// whether it is laid out as a multiline text: a text's, an attribute
/// definition's, a multiline text's, a multileader text's.
pub fn text_style_of(kind: &EntityKind) -> Option<(Handle, bool)> {
    match kind {
        EntityKind::Text(t) => Some((t.style, false)),
        EntityKind::AttDef(a) => Some((a.text.style, false)),
        EntityKind::MText(m) => Some((m.style, true)),
        EntityKind::MLeader(m) => match &m.content {
            MLeaderContent::Text { style, .. } => Some((*style, true)),
            _ => None,
        },
        _ => None,
    }
}

impl Drafting {
    /// Changes a text style ([`Tables::edit_text_style`]) and what the
    /// boxes of its texts take from it (mitcad#5015).
    pub fn edit_text_style(&mut self, handle: Handle, edit: &TextStyleEdit) -> Result<(), String> {
        self.tables_mut().edit_text_style(handle, edit)?;
        self.text_style_changed(handle);
        Ok(())
    }

    /// Makes the texts of a changed text style follow it (mitcad#5015):
    /// the [`TextFace`] of each text, multiline text, attribute definition
    /// and multileader text written in it (or in a style the drawing no
    /// longer has) in the spaces and the blocks, and the extents of the
    /// references of a block that has one. Looks at every entity once, as
    /// a block's change does.
    pub fn text_style_changed(&mut self, handle: Handle) {
        let tables = Arc::clone(&self.tables);
        let affected = |e: &Entity| {
            text_style_of(&e.kind)
                .is_some_and(|(s, _)| s == handle || !tables.text_styles.contains(s))
        };
        let changed = |e: &Entity| {
            let face = tables.text_face(&e.kind);
            (face != e.text_face).then_some((e.handle, face))
        };
        for store in std::iter::once(&mut self.model).chain(self.papers.values_mut()) {
            let faces: Faces = store
                .iter()
                .filter(|e| affected(e))
                .filter_map(|e| changed(e))
                .collect();
            if faces.is_empty() {
                continue;
            }
            let handles: Vec<Handle> = faces.keys().copied().collect();
            store.modify_many(&handles, |e| {
                if let Some(face) = faces.get(&e.handle) {
                    e.text_face = face.clone();
                }
            });
        }
        let mut blocks: Vec<(Handle, Faces)> = Vec::new();
        for b in tables.blocks.iter() {
            let faces: Faces = b
                .entities
                .iter()
                .filter(|e| affected(e))
                .filter_map(|e| changed(e))
                .collect();
            if !faces.is_empty() {
                blocks.push((b.handle, faces));
            }
        }
        // The tables changed below without a copy of them.
        drop(tables);
        if blocks.is_empty() {
            return;
        }
        for (block, faces) in &blocks {
            if let Some(def) = self.tables_mut().blocks.get_mut(*block) {
                let handles: Vec<Handle> = faces.keys().copied().collect();
                def.entities.modify_many(&handles, |e| {
                    if let Some(face) = faces.get(&e.handle) {
                        e.text_face = face.clone();
                    }
                });
            }
        }
        for (block, _) in blocks {
            self.block_changed(block);
        }
    }
}
