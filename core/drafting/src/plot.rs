// SPDX-License-Identifier: MIT
//! Plotting (mitcad#4749): what a sheet's plot draws of a space, through
//! the renderer ([`crate::render`]), so that line types and their scales
//! (`$PSLTSCALE` in a viewport), points (`$PDMODE`, `$PDSIZE`), annotative
//! objects at each viewport's scale, hatches, texts and shape fonts are
//! plotted as a view shows them. A plot differs from the screen in its
//! pens ([`PlotPens`]): the plot style table's colors and line weights
//! (a color-dependent table by the object's color index, a named one by
//! its plot style name), line weights plotted whatever `$LWDISPLAY`
//! says, layers whose Plot is off left out and locked layers not faded.
//!
//! [`table`] reads plot style tables (`.ctb`, `.stb`); [`setup`] is a
//! sheet's plot settings and a file's page setups. The writers of the
//! sheets (PDF, SVG) are `mitcad-model-drawing`'s.
//!
//! mitcad#5225: [`edit`] makes and edits tables, [`write`] writes them as
//! `.ctb` and `.stb` files, [`names`] keeps a drawing's named plot styles,
//! its current plot style and its plot style mode (converted both ways);
//! a sheet shown with its plot styles is drawn with [`PlotPens::display`].

pub mod edit;
pub mod names;
pub mod setup;
pub mod table;
pub mod write;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_5225;

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

pub use edit::{StyleEdit, StyleKey, TableEdit};
pub use setup::{
    PageSetup, PlotPaper, PlotSettings, SetupSource, color_dependent, find_page_setup, page_setup,
    page_setups, plot_style_names,
};
pub use table::{
    BUILTIN_TABLES, DEFAULT_LINEWEIGHTS, NORMAL, PlotStyle, PlotStyleTable, TableKind, read_table,
};
pub use table::{FillStyle, LineEnd, LineJoin};
pub use write::write_table;

use crate::entity::Entity;
use crate::handle::Handle;
use crate::render::{ViewSpec, ViewTiles, indexed_rgb, render_display, render_plot};
use crate::space::{Drafting, SpaceId};
use crate::store::ChunkToken;

/// The pens of a plot: the plot style table applied to each object's
/// color, plot style and line weight.
#[derive(Clone, Debug)]
pub struct PlotPens {
    table: Option<PlotStyleTable>,
    lineweights: bool,
    weight_scale: f64,
    /// The drawing's plot style names by their placeholders' handles.
    names: HashMap<Handle, String>,
}

impl PlotPens {
    /// The pens of a drawing plotted with `table` (None: the objects' own
    /// colors and weights), with line weights or every line the thinnest,
    /// the weights times `weight_scale`.
    pub fn new(
        drafting: &Drafting,
        table: Option<PlotStyleTable>,
        lineweights: bool,
        weight_scale: f64,
    ) -> PlotPens {
        let names = match &table {
            Some(t) if t.kind == TableKind::Named => plot_style_names(drafting),
            _ => HashMap::new(),
        };
        PlotPens {
            table,
            lineweights,
            weight_scale: if weight_scale.is_finite() && weight_scale > 0.0 {
                weight_scale
            } else {
                1.0
            },
            names,
        }
    }

    /// The pens of a sheet's settings: its table found by name ([`find_table`])
    /// when it plots with plot styles. The second value is the table's name
    /// when it was not found (the plot then takes the objects' own colors).
    /// `plot_scale` is what the whole sheet is scaled by on its paper (1 at
    /// 1:1), which a writer's transform scales the weights by too: unless
    /// the settings scale line weights, they are divided by it, so that
    /// they come out at their own size on paper.
    pub fn of_settings(
        drafting: &Drafting,
        settings: &PlotSettings,
        plot_scale: f64,
    ) -> (PlotPens, Option<String>) {
        let wanted = settings.plot_styles && !settings.style_table.trim().is_empty();
        let table = wanted
            .then(|| find_table(drafting, &settings.style_table))
            .flatten();
        let missing = (wanted && table.is_none()).then(|| settings.style_table.clone());
        let keep = settings.scale_lineweights || !(plot_scale.is_finite() && plot_scale > 0.0);
        let scale = if keep { 1.0 } else { 1.0 / plot_scale };
        (
            PlotPens::new(drafting, table, settings.lineweights, scale),
            missing,
        )
    }

    /// The table plotted with.
    pub fn table(&self) -> Option<&PlotStyleTable> {
        self.table.as_ref()
    }

    /// The pens a sheet of these settings is shown with when it shows its
    /// plot styles (mitcad#5225): its table's, at 1:1; None when it does
    /// not show them, or plots with no table (or one the drawing lacks).
    pub fn display(drafting: &Drafting, settings: &PlotSettings) -> Option<PlotPens> {
        if !settings.display_plot_styles {
            return None;
        }
        let (pens, _) = PlotPens::of_settings(drafting, settings, 1.0);
        pens.table.is_some().then_some(pens)
    }

    /// A number that changes when what the pens draw does: the table's
    /// name and styles, line weights on or off, their scale.
    pub fn key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.lineweights.hash(&mut h);
        self.weight_scale.to_bits().hash(&mut h);
        if let Some(t) = &self.table {
            t.name.hash(&mut h);
            for s in &t.styles {
                (&s.name, s.color, s.grayscale, s.screening, s.linetype).hash(&mut h);
                s.lineweight.map(f64::to_bits).hash(&mut h);
            }
        }
        h.finish()
    }

    /// The plot style an object of this color index (0 a true color) and
    /// plot style name is plotted with; None for its own pen.
    fn style(&self, color: Option<[u8; 3]>, index: u8, name: Option<Handle>) -> Option<&PlotStyle> {
        let table = self.table.as_ref()?;
        match table.kind {
            TableKind::Color => {
                let index = if index == 0 {
                    nearest_index(color.unwrap_or([0, 0, 0]))
                } else {
                    index
                };
                table.by_index(index)
            }
            TableKind::Named => {
                let name = name
                    .and_then(|h| self.names.get(&h))
                    .map_or(NORMAL, String::as_str);
                table.by_name(name)
            }
        }
    }

    /// The fixed line type's dash pattern (in line widths,
    /// [`table::fixed_linetype`]) an object's pen plots with; None when
    /// it plots with its own line type.
    pub(crate) fn fixed_linetype(
        &self,
        color: Option<[u8; 3]>,
        index: u8,
        name: Option<Handle>,
    ) -> Option<&'static [f64]> {
        let n = self.style(color, index, name)?.linetype?;
        table::fixed_linetype(n)
    }

    /// The color (None: the ink, black on paper) a color of an object
    /// plots in: by the style of the color's index (0 a true color) or of
    /// the object's plot style name. A gradient's colors plot so, each as
    /// a solid fill of it would (mitcad#5034).
    pub(crate) fn color(
        &self,
        color: Option<[u8; 3]>,
        index: u8,
        name: Option<Handle>,
    ) -> Option<[u8; 3]> {
        self.style(color, index, name)
            .map_or(color, |s| s.color_of(color))
    }

    /// The color (None: the ink, black on paper) and line weight (None:
    /// the thinnest line) an object's pen plots with.
    pub(crate) fn pen(
        &self,
        color: Option<[u8; 3]>,
        index: u8,
        name: Option<Handle>,
        weight: f64,
    ) -> (Option<[u8; 3]>, Option<f64>) {
        let style = self.style(color, index, name);
        let color = style.map_or(color, |s| s.color_of(color));
        let weight = style.and_then(|s| s.lineweight).unwrap_or(weight);
        let weight = (self.lineweights && weight.is_finite() && weight > 0.0)
            .then_some(weight * self.weight_scale);
        (color, weight)
    }
}

/// The indexed color nearest a true color (7, the ink, as black): what a
/// color-dependent table chooses a true color's style by.
pub fn nearest_index(rgb: [u8; 3]) -> u8 {
    let distance = |c: [u8; 3]| {
        (0..3)
            .map(|k| {
                let d = i32::from(c[k]) - i32::from(rgb[k]);
                d * d
            })
            .sum::<i32>()
    };
    (1..=255u8)
        .min_by_key(|i| distance(indexed_rgb(*i).unwrap_or([0, 0, 0])))
        .unwrap_or(7)
}

/// A plot style table by file name (any case): the drawing's own, loaded
/// into it, before MitCad's ([`BUILTIN_TABLES`]).
pub fn find_table(drafting: &Drafting, name: &str) -> Option<PlotStyleTable> {
    let name = name.trim();
    drafting
        .tables
        .plot_style_tables
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(name))
        .cloned()
        .or_else(|| PlotStyleTable::builtin(name))
}

/// A sheet's plot settings by its paper space's key; the defaults when it
/// has none.
pub fn settings_of(drafting: &Drafting, paper: &str) -> PlotSettings {
    drafting
        .tables
        .plot_settings
        .get(paper)
        .cloned()
        .unwrap_or_default()
}

/// What a view shows of a sheet's paper space or a model space viewport
/// of it when the sheet shows its plot styles (mitcad#5225): the screen's
/// tiles ([`crate::render::render_view_holding`]) drawn with `pens`
/// ([`PlotPens::display`]), their style key with the pens' own
/// ([`PlotPens::key`]), so that a view holding the tiles drawn without
/// them asks for them again. `sheet` is the paper space a viewport lies in,
/// as [`crate::render::render_view_holding`] takes it.
#[allow(clippy::too_many_arguments)]
pub fn display_view(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    known: &HashSet<ChunkToken>,
    held: &[String],
    skip: &dyn Fn(&Entity) -> bool,
    sheet: Option<&str>,
    pens: &PlotPens,
) -> Option<ViewTiles> {
    let mut tiles = render_display(drafting, space, spec, known, held, skip, sheet, pens)?;
    tiles.style = format!("{}-{:x}", tiles.style, pens.key());
    Some(tiles)
}

/// What a plot draws of a window of a space: [`crate::render_view`]'s
/// tiles, every one, drawn with `pens`. A model space viewport's
/// `spec` carries its scale (for `$PSLTSCALE` and its annotation scale)
/// and the layers it freezes. Entities `skip` takes are left out. None
/// when the drawing has no such space.
pub fn plot_view(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    pens: &PlotPens,
    skip: &dyn Fn(&Entity) -> bool,
) -> Option<ViewTiles> {
    render_plot(drafting, space, spec, skip, pens)
}
