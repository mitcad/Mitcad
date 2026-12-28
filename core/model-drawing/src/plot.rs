// SPDX-License-Identifier: MIT
//! A sheet's 2D drafting as plotted (mitcad#4749): its model space
//! viewports and its paper space's entities drawn by the drafting
//! renderer with the sheet's plot settings ([`mitcad_model::drafting::plot`]),
//! for the PDF and SVG writers ([`super::pdf::write_plotted`],
//! [`super::svg::write_plotted`]) to draw over the sheet's own items.
//!
//! Each viewport is drawn at the plot's resolution (a hundredth of a
//! millimeter on paper) with its scale (`$PSLTSCALE`'s dashes, its
//! annotation scale's representations) and the layers it freezes, then
//! placed on the sheet, turned as its view is (mitcad#6837), and clipped to
//! its frame, a detail of one to its circle (mitcad#6960). The sheet's own items
//! (lines, arcs, texts and hatches of its paper space, mitcad#729) are
//! drawn by the sheet and left out here, as are the frames of its views
//! with Show Frame off (mitcad#5813).

use mitcad_model::drafting::plot::{PlotPens, PlotSettings, plot_view, settings_of};
use mitcad_model::drafting::render::{PenGroup, ViewSpec};
use mitcad_model::drafting::{Drafting, Handle, Rect, SpaceId, Turn};

use super::P2;
use super::def::Drawing;
use super::drafting_def::sketch_item_of;

/// The length on paper a plot's curves are drawn within twice of,
/// millimeters.
const PLOT_PIXEL: f64 = 0.01;

/// The paper a sheet is plotted on and where the sheet lies on it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotPage {
    /// The paper's size, millimeters.
    pub width: f64,
    pub height: f64,
    /// The sheet's millimeters to the paper's: `x' = a x + c y + e`,
    /// `y' = b x + d y + f`, as `[a, b, c, d, e, f]`.
    pub transform: [f64; 6],
    /// The scale the sheet is plotted at on its paper (1 at 1:1).
    pub scale: f64,
}

/// One space's drawing of a plot: a model space viewport's or the paper
/// space's.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotLayer {
    /// The viewport's view; None for the paper space.
    pub view: Option<u32>,
    /// The space's coordinates to the sheet's millimeters: times
    /// `scale`, turned by `turn` (mitcad#6837), then moved by `offset`.
    pub scale: f64,
    pub turn: Turn,
    pub offset: P2,
    /// The viewport's frame on the sheet (its corners, min and max), which
    /// its drawing is clipped to; None for the paper space.
    pub clip: Option<[P2; 2]>,
    /// A detail's circle on the sheet, its centre and radius
    /// (mitcad#6960), which its drawing is clipped to in place of `clip`,
    /// the square round it.
    pub circle: Option<(P2, f64)>,
    /// What it draws, in the space's coordinates, each group one pen.
    pub groups: Vec<PenGroup>,
}

impl PlotLayer {
    /// A point of the space on the sheet.
    pub fn place(&self, x: f64, y: f64) -> P2 {
        let [x, y] = self.span([x, y]);
        [x + self.offset[0], y + self.offset[1]]
    }

    /// A length along a direction of the space on the sheet.
    pub fn span(&self, v: P2) -> P2 {
        self.turn.apply([v[0] * self.scale, v[1] * self.scale])
    }
}

/// A sheet's drafting as plotted.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetPlot {
    /// The paper it is plotted on; None for a paper of the sheet's size
    /// at 1:1.
    pub page: Option<PlotPage>,
    /// The paper space first, then the viewports in the sheet's order.
    pub layers: Vec<PlotLayer>,
    /// The settings plotted with.
    pub settings: PlotSettings,
    /// What the plot could not do as its settings ask, in words.
    pub warnings: Vec<String>,
}

/// Where a sheet of `width` by `height` lies on its settings' paper: None
/// for a paper of its own size, unturned.
pub fn plot_page(settings: &PlotSettings, width: f64, height: f64) -> Option<PlotPage> {
    let turn = settings.rotation % 4;
    if settings.paper.is_none() && turn == 0 {
        return None;
    }
    let (rw, rh) = if turn % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    };
    let (pw, ph) = settings
        .paper
        .as_ref()
        .filter(|p| p.width > 0.0 && p.height > 0.0)
        .map_or((rw, rh), |p| (p.width, p.height));
    let scale = if settings.fit && rw > 0.0 && rh > 0.0 {
        (pw / rw).min(ph / rh)
    } else {
        1.0
    };
    // The sheet turned onto the paper's first quadrant.
    let [a, b, c, d, e, f] = match turn {
        1 => [0.0, 1.0, -1.0, 0.0, height, 0.0],
        2 => [-1.0, 0.0, 0.0, -1.0, width, height],
        3 => [0.0, -1.0, 1.0, 0.0, 0.0, width],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    // Scaled and centered on the paper.
    let dx = (pw - rw * scale) / 2.0;
    let dy = (ph - rh * scale) / 2.0;
    Some(PlotPage {
        width: pw,
        height: ph,
        transform: [
            a * scale,
            b * scale,
            c * scale,
            d * scale,
            e * scale + dx,
            f * scale + dy,
        ],
        scale,
    })
}

/// The groups a plot of a window of a space draws.
/// `hidden` the frames left out (mitcad#5813, Show Frame off).
fn groups(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    pens: &PlotPens,
    paper: bool,
    hidden: &[Handle],
) -> Vec<PenGroup> {
    let tables = &drafting.tables;
    let skip = |e: &mitcad_model::drafting::Entity| {
        paper && (sketch_item_of(e, tables).is_some() || hidden.contains(&e.handle))
    };
    plot_view(drafting, space, spec, pens, &skip)
        .map(|tiles| tiles.tiles.into_iter().flat_map(|t| t.groups).collect())
        .unwrap_or_default()
}

/// A sheet's drafting as plotted with its plot settings, the sheet `width`
/// by `height` millimeters; None when the drawing has no drafting or no
/// such sheet.
pub fn sheet_plot(drawing: &Drawing, si: usize, width: f64, height: f64) -> Option<SheetPlot> {
    let sheet = drawing.sheets.get(si)?;
    let drafting = drawing.drafting.get()?;
    let settings = sheet
        .paper
        .as_deref()
        .map(|key| settings_of(drafting, key))
        .unwrap_or_default();
    let page = plot_page(&settings, width, height);
    let plot_scale = page.as_ref().map_or(1.0, |p| p.scale);
    let (pens, missing) = PlotPens::of_settings(drafting, &settings, plot_scale);
    let mut warnings = Vec::new();
    if let Some(name) = missing {
        warnings.push(format!(
            "The plot style table “{name}” is not in the drawing: the sheet is plotted in its \
             objects' own colors and line weights."
        ));
    }
    let mut layers = Vec::new();
    // The paper space's entities but the sheet's own items and the frames
    // hidden (mitcad#5813).
    if let Some(key) = &sheet.paper
        && drafting.papers.contains_key(key)
    {
        let hidden: Vec<Handle> = drawing
            .hidden_frames(si)
            .into_iter()
            .map(|(_, h)| h)
            .collect();
        let spec = ViewSpec {
            window: Rect::new([0.0, 0.0], [width, height]),
            pixel: PLOT_PIXEL,
            viewport_scale: None,
            frozen_layers: Vec::new(),
            view_height: None,
        };
        let space = SpaceId::Paper(key.clone());
        layers.push(PlotLayer {
            view: None,
            scale: 1.0,
            turn: Turn::NONE,
            offset: [0.0, 0.0],
            clip: None,
            circle: None,
            groups: groups(drafting, &space, &spec, &pens, true, &hidden),
        });
    }
    // Each model space viewport shown, at its scale, and each detail of one
    // at its own (mitcad#6960).
    for view in sheet.views.iter().filter(|v| !v.hidden) {
        let Some(seen) = drawing.model_space_shown(si, view.id) else {
            continue;
        };
        let look = seen.look;
        // Sheet millimeters per model unit.
        let k = look.per_unit();
        if !(k.is_finite() && k > 0.0) {
            continue;
        }
        // Where the model space's origin lies.
        let offset = look.to_sheet([0.0, 0.0]);
        let frame = look.frame();
        let spec = ViewSpec {
            window: look.window,
            pixel: PLOT_PIXEL / k,
            viewport_scale: Some(look.scale),
            frozen_layers: seen.frozen_layers,
            view_height: None,
        };
        layers.push(PlotLayer {
            view: Some(view.id),
            scale: k,
            turn: look.turn,
            offset,
            clip: Some([frame.min, frame.max]),
            circle: seen.radius.map(|r| (look.place, r * k)),
            groups: groups(drafting, &SpaceId::Model, &spec, &pens, false, &[]),
        });
    }
    Some(SheetPlot {
        page,
        layers,
        settings,
        warnings,
    })
}

/// A pen group's color as red, green and blue from 0 to 1: its `#rrggbb`,
/// black for the ink.
pub fn group_rgb(group: &PenGroup) -> [f64; 3] {
    color_rgb(group.color.as_deref())
}

/// A `#rrggbb` color from 0 to 1; black for None or anything else.
pub fn color_rgb(color: Option<&str>) -> [f64; 3] {
    let Some(hex) = color.and_then(|c| c.strip_prefix('#')) else {
        return [0.0, 0.0, 0.0];
    };
    let byte = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .map_or(0.0, |v| f64::from(v) / 255.0)
    };
    if hex.len() != 6 {
        return [0.0, 0.0, 0.0];
    }
    [byte(0), byte(2), byte(4)]
}

/// The width a group's lines are drawn with on the sheet, millimeters:
/// its weight, 0 (the thinnest a device draws) when it has none.
pub fn group_width(group: &PenGroup) -> f64 {
    group
        .weight
        .filter(|w| w.is_finite() && *w > 0.0)
        .unwrap_or(0.0)
}

/// The width a point's dot is drawn with, millimeters.
pub fn dot_width(group: &PenGroup) -> f64 {
    group_width(group).max(0.25)
}
