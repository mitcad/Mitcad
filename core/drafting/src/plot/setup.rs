// SPDX-License-Identifier: MIT
//! A sheet's plot settings and a file's page setups (mitcad#4749).
//!
//! A sheet keeps its [`PlotSettings`] in the drawing's tables by its paper
//! space's key: the plot style table, whether plot styles and line weights
//! are plotted, and the paper it is plotted on. A DXF file's page setups
//! are its `PLOTSETTINGS` objects and its layouts' (`LAYOUT`, whose
//! `AcDbPlotSettings` groups come before its `AcDbLayout` ones), kept raw
//! by the reader and read here into [`PageSetup`]s, which a sheet's
//! settings can be taken from.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::entity::{is_default, is_true, yes};
use crate::handle::Handle;
use crate::header::Header;
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;

/// A paper a sheet is plotted on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlotPaper {
    /// Its name as a list of papers gives it (`ISO A3`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Millimeters, as it lies before any turn.
    pub width: f64,
    pub height: f64,
}

/// How a sheet is plotted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlotSettings {
    /// The plot style table by file name (`monochrome.ctb`); empty for
    /// none: every object in its own color and line weight.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style_table: String,
    /// Plot with the plot styles (the table's colors and weights).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub plot_styles: bool,
    /// Plot the objects' line weights; off: every line the thinnest.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub lineweights: bool,
    /// Line weights scaled with the plot when it is scaled to its paper.
    #[serde(default, skip_serializing_if = "is_default")]
    pub scale_lineweights: bool,
    /// The paper it is plotted on; none for a paper of the sheet's size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PlotPaper>,
    /// Scaled to fit the paper; off: at 1:1, centered.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fit: bool,
    /// Quarter turns counterclockwise on the paper, 0 to 3.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: u8,
    /// The page setup it was taken from, by name; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub page_setup: String,
    /// The sheet shown as it plots: its plot style table's colors and line
    /// weights on the screen too (mitcad#5225; a layout's DXF 70 bit 2).
    #[serde(default, skip_serializing_if = "is_default")]
    pub display_plot_styles: bool,
}

impl Default for PlotSettings {
    fn default() -> Self {
        PlotSettings {
            style_table: String::new(),
            plot_styles: true,
            lineweights: true,
            scale_lineweights: false,
            paper: None,
            fit: false,
            rotation: 0,
            page_setup: String::new(),
            display_plot_styles: false,
        }
    }
}

/// Where a page setup comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupSource {
    /// A named page setup (`PLOTSETTINGS`).
    Named,
    /// A layout's own settings (`LAYOUT`).
    Layout,
}

/// A page setup of a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageSetup {
    /// The page setup's name; a layout's name for a layout's own settings.
    pub name: String,
    pub source: SetupSource,
    /// The raw object it is read from.
    pub handle: Handle,
    /// The output device the file names (DXF 2).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device: String,
    /// The paper (DXF 4, 44 and 45); none when the file gives no size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PlotPaper>,
    /// The paper's margins, left, bottom, right and top, millimeters (DXF
    /// 40 to 43).
    pub margins: [f64; 4],
    /// The plot style table (DXF 7).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style_table: String,
    /// Plot with plot styles (DXF 70 bit 32).
    pub plot_styles: bool,
    /// Plot line weights (DXF 70 bit 128).
    pub lineweights: bool,
    /// Scale line weights (DXF 70 bit 64).
    pub scale_lineweights: bool,
    /// Scaled to fit (DXF 75 = 0 with 70 bit 16).
    pub fit: bool,
    /// Quarter turns counterclockwise (DXF 73).
    pub rotation: u8,
    /// Shown with its plot styles (DXF 70 bit 2, mitcad#5225).
    pub display_plot_styles: bool,
}

impl PageSetup {
    /// A sheet's settings taken from this page setup.
    pub fn settings(&self) -> PlotSettings {
        PlotSettings {
            style_table: self.style_table.clone(),
            plot_styles: self.plot_styles,
            lineweights: self.lineweights,
            scale_lineweights: self.scale_lineweights,
            paper: self.paper.clone(),
            fit: self.fit,
            rotation: self.rotation,
            page_setup: self.name.clone(),
            display_plot_styles: self.display_plot_styles,
        }
    }
}

/// The `AcDbPlotSettings` groups of an object: a layout's up to its
/// `AcDbLayout` marker, a `PLOTSETTINGS` object's all.
fn plot_groups(o: &RawObject) -> &[RawGroup] {
    let end = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case("AcDbLayout"))
        .unwrap_or(o.groups.len());
    let start = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case("AcDbPlotSettings"))
        .map_or(0, |i| i + 1);
    &o.groups[start.min(end)..end]
}

/// A layout's `AcDbLayout` groups.
fn layout_groups(o: &RawObject) -> &[RawGroup] {
    let start = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case("AcDbLayout"))
        .map_or(o.groups.len(), |i| i + 1);
    &o.groups[start..]
}

fn text(groups: &[RawGroup], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.trim())
}

fn number(groups: &[RawGroup], code: i32) -> Option<f64> {
    text(groups, code)?
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
}

fn integer(groups: &[RawGroup], code: i32) -> Option<i64> {
    text(groups, code)?.parse().ok()
}

/// A page setup from a `PLOTSETTINGS` or `LAYOUT` object; None for another
/// object, or a page setup without a name.
pub fn page_setup(o: &RawObject) -> Option<PageSetup> {
    let source = match o.kind.trim().to_ascii_uppercase().as_str() {
        "PLOTSETTINGS" => SetupSource::Named,
        "LAYOUT" => SetupSource::Layout,
        _ => return None,
    };
    let g = plot_groups(o);
    let name = match source {
        SetupSource::Named => text(g, 1)?.to_string(),
        SetupSource::Layout => text(layout_groups(o), 1)?.to_string(),
    };
    if name.is_empty() {
        return None;
    }
    let flags = integer(g, 70).unwrap_or(0);
    // DXF 72: the paper's units, 0 inches, 1 millimeters, 2 pixels; the
    // sizes are millimeters in every case.
    let paper = match (number(g, 44), number(g, 45)) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some(PlotPaper {
            name: text(g, 4).unwrap_or_default().to_string(),
            width: w,
            height: h,
        }),
        _ => None,
    };
    let margin = |code| number(g, code).unwrap_or(0.0);
    Some(PageSetup {
        name,
        source,
        handle: o.handle,
        device: text(g, 2).unwrap_or_default().to_string(),
        paper,
        margins: [margin(40), margin(41), margin(42), margin(43)],
        style_table: text(g, 7).unwrap_or_default().to_string(),
        plot_styles: flags & 32 != 0,
        lineweights: flags & 128 != 0,
        scale_lineweights: flags & 64 != 0,
        fit: flags & 16 != 0 && integer(g, 75).unwrap_or(0) == 0,
        rotation: integer(g, 73).map_or(0, |r| r.rem_euclid(4) as u8),
        display_plot_styles: flags & 2 != 0,
    })
}

/// A drawing's page setups from its file: the named ones, then the
/// layouts' (the model space's layout, `Model`, too), each in the file's
/// order.
pub fn page_setups(drafting: &Drafting) -> Vec<PageSetup> {
    let all: Vec<PageSetup> = drafting
        .objects
        .iter()
        .filter_map(|o| page_setup(o))
        .collect();
    let (mut named, layouts): (Vec<PageSetup>, Vec<PageSetup>) = all
        .into_iter()
        .partition(|p| p.source == SetupSource::Named);
    named.extend(layouts);
    named
}

/// The page setup of a name (any case), the named ones first.
pub fn find_page_setup(drafting: &Drafting, name: &str) -> Option<PageSetup> {
    page_setups(drafting)
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

/// Whether a drawing plots with color-dependent plot styles (`.ctb`,
/// `$PSTYLEMODE` 1, a new drawing's) or named ones (`.stb`, 0).
pub fn color_dependent(header: &Header) -> bool {
    header
        .other("$PSTYLEMODE")
        .and_then(|v| v.groups.first())
        .and_then(|g| g.1.trim().parse::<i64>().ok())
        .is_none_or(|v| v != 0)
}

/// The names of a drawing's named plot styles by the handles of their
/// placeholders (the `ACAD_PLOTSTYLENAME` dictionary's entries, DXF 3
/// with its 350 or 360, pointing at `ACDBPLACEHOLDER` objects): what an
/// entity's or a layer's plot style handle (DXF 390) names.
pub fn plot_style_names(drafting: &Drafting) -> HashMap<Handle, String> {
    let mut out = HashMap::new();
    for o in drafting.objects.iter() {
        let kind = o.kind.trim().to_ascii_uppercase();
        if kind != "DICTIONARY" && kind != "ACDBDICTIONARYWDFLT" {
            continue;
        }
        let mut name: Option<&str> = None;
        for g in &o.groups {
            match g.0 {
                3 => name = Some(g.1.trim()),
                350 | 360 => {
                    let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&g.1)) else {
                        continue;
                    };
                    let placeholder = drafting
                        .objects
                        .get(h)
                        .is_some_and(|t| t.kind.trim().eq_ignore_ascii_case("ACDBPLACEHOLDER"));
                    if placeholder {
                        out.insert(h, n.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    out
}
