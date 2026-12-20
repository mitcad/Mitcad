// SPDX-License-Identifier: MIT
//! Named views of 2D drafting (mitcad#5226): a saved window of the model
//! space or of a sheet's paper space ([`NamedView`], DXF's `VIEW` table,
//! [`crate::Tables::views`]), and the model space's active view (the
//! window the Model tab opens on, DXF's `*ACTIVE` viewport,
//! [`crate::Tables::active_view`]).
//!
//! A view keeps its window as its middle, height and width in its space's
//! coordinates ([`ViewWindow`]: the drawing's unit in the model space,
//! paper millimetres in a paper space), its twist, the UCS saved with it,
//! and its category, description and layer state. The command `view`
//! ([`crate::command`]) saves, restores, lists and deletes them; restoring
//! is the view's (a [`crate::command::ViewChange::Restore`]), no change of
//! the drawing.
//!
//! DXF: a `VIEW` record's middle (10, 20) is in its display coordinates,
//! whose origin is its target (12, 22) and whose axes are turned by its
//! twist (50); its height and width are 40 and 41, DXF 70's bit 1 marks a
//! paper space's view, 72 a UCS saved with it (origin 110, x axis 111, y
//! axis 112). A paper space view is written in the drawing's unit, as a
//! file has its paper space. A view that looks at the drawing from
//! another direction than straight down (DXF 11 to 31), a perspective
//! one, and one whose UCS leaves the plane are 3D views: kept as the file
//! has them. The record's other groups are kept and written back in their
//! order. Which sheet a paper space view is of, its category, description
//! and layer state are MitCad's extended data ([`VIEW_APP`]): `SHEET`,
//! `CATEGORY`, `DESCRIPTION` and `LAYER_STATE`, each a 1000 group with
//! its name and one with its value; a paper space view without it is the
//! active layout's.

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::command::Ucs;
use crate::handle::Handle;
use crate::raw::{Attached, RawGroup, XData};
use crate::space::{Drafting, SpaceId};
use crate::tables::TableEntry;
use crate::ucs::{normal_angle, planar_ucs};

/// The application of MitCad's extended data on a view.
pub const VIEW_APP: &str = "MITCAD_VIEW";

/// The longest category, description or layer state name: what a DXF
/// 1000 group holds.
pub const DETAIL_LETTERS: usize = 255;

/// How near to straight down a file's view must look to be a 2D one: the
/// direction's x and y over its z.
const PLAN: f64 = 1e-9;

/// The groups of a `VIEW` record MitCad writes from its own fields.
const UCS_CODES: [i32; 9] = [110, 120, 130, 111, 121, 131, 112, 122, 132];

/// A window of a space: its middle, height and width in the space's
/// coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewWindow {
    pub center: P2,
    pub height: f64,
    pub width: f64,
}

impl ViewWindow {
    /// A window of this middle and size; None unless its numbers are
    /// finite and its sides longer than nothing.
    pub fn new(center: P2, height: f64, width: f64) -> Option<ViewWindow> {
        let finite = center[0].is_finite()
            && center[1].is_finite()
            && height.is_finite()
            && width.is_finite();
        (finite && height > 0.0 && width > 0.0).then_some(ViewWindow {
            center,
            height,
            width,
        })
    }

    /// The window between two corners; None when they are not apart both
    /// ways.
    pub fn of_corners(a: P2, b: P2) -> Option<ViewWindow> {
        ViewWindow::new(
            [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            (b[1] - a[1]).abs(),
            (b[0] - a[0]).abs(),
        )
    }

    /// Its lower left corner.
    pub fn min(&self) -> P2 {
        [
            self.center[0] - self.width / 2.0,
            self.center[1] - self.height / 2.0,
        ]
    }

    /// Its upper right corner.
    pub fn max(&self) -> P2 {
        [
            self.center[0] + self.width / 2.0,
            self.center[1] + self.height / 2.0,
        ]
    }

    /// Whether two windows are the same within rounding.
    pub fn same_as(&self, other: &ViewWindow) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        near(self.center[0], other.center[0])
            && near(self.center[1], other.center[1])
            && near(self.height, other.height)
            && near(self.width, other.width)
    }

    /// It in other units: each number times `scale`.
    pub fn scaled(&self, scale: f64) -> ViewWindow {
        ViewWindow {
            center: [self.center[0] * scale, self.center[1] * scale],
            height: self.height * scale,
            width: self.width * scale,
        }
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A named view: an entry of DXF's `VIEW` table, saved with the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedView {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// The sheet's paper space it is of, by its key; none for the model
    /// space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// What it shows, in its space's coordinates.
    pub window: ViewWindow,
    /// How far the view is turned, radians counter-clockwise (DXF 50).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub twist: f64,
    /// The UCS saved with it (DXF 72 and 110 to 132); none when it has
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ucs: Option<Ucs>,
    /// The layer state restored with it, by name (mitcad#5224's states);
    /// empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub layer_state: String,
    /// Its category, as views are grouped by; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The record's groups as the file has them, in its order (those of
    /// its own fields among them, written from the fields), for the
    /// writer; empty for a view MitCad made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RawGroup>,
    #[serde(flatten)]
    pub attached: Attached,
}

impl TableEntry for NamedView {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A number of a DXF group as written: as Rust writes it, which reads back
/// to the same value, with a decimal point.
fn real(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".to_string();
    }
    let text = v.to_string();
    if text.contains('.') || text.contains('e') || text.contains("inf") {
        text
    } else {
        text + ".0"
    }
}

/// `p` turned about the origin by `angle` (radians counter-clockwise).
fn turned(p: P2, angle: f64) -> P2 {
    if angle == 0.0 {
        return p;
    }
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// The first value of a group as a number.
fn number(groups: &[RawGroup], code: i32) -> Option<f64> {
    groups
        .iter()
        .find(|g| g.0 == code)
        .and_then(|g| g.1.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// The first value of a group as an integer.
fn integer(groups: &[RawGroup], code: i32) -> Option<i64> {
    groups
        .iter()
        .find(|g| g.0 == code)
        .and_then(|g| g.1.trim().parse::<i64>().ok())
}

/// MitCad's own fields of a view in its extended data: (key, value) of
/// each pair of 1000 groups.
fn own_fields(x: &XData) -> Vec<(String, String)> {
    let texts: Vec<&str> = x
        .groups
        .iter()
        .filter(|g| g.0 == 1000)
        .map(|g| g.1.as_str())
        .collect();
    texts
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (key.trim().to_ascii_uppercase(), value.to_string()))
        .collect()
}

/// A view read from a file: the view and, for a paper space view, the
/// name of the layout MitCad's extended data gives it (empty when none).
#[derive(Clone, Debug, PartialEq)]
pub struct ViewRead {
    pub view: NamedView,
    pub layout: String,
}

impl NamedView {
    /// A view MitCad makes: in the model space (`paper` none) or a sheet's
    /// paper space, its window, twist and UCS.
    pub fn new(
        handle: Handle,
        name: String,
        paper: Option<String>,
        window: ViewWindow,
        twist: f64,
        ucs: Option<Ucs>,
    ) -> NamedView {
        NamedView {
            handle,
            name,
            paper,
            window,
            twist: normal_angle(twist),
            ucs,
            layer_state: String::new(),
            category: String::new(),
            description: String::new(),
            groups: Vec::new(),
            attached: Attached::default(),
        }
    }

    /// The space it is of.
    pub fn space(&self) -> SpaceId {
        match &self.paper {
            Some(key) => SpaceId::Paper(key.clone()),
            None => SpaceId::Model,
        }
    }

    /// A view read from a `VIEW` record's groups (without its handle and
    /// what it carries for other applications, `attached`); `unit` is the
    /// millimetres of the drawing's unit, which a paper space view's
    /// numbers are written in. None for a 3D view (kept raw): one that
    /// does not look straight down, a perspective one, one whose UCS
    /// leaves the plane, one without a name or a size.
    pub fn from_dxf(
        handle: Handle,
        mut attached: Attached,
        rest: &[RawGroup],
        unit: f64,
    ) -> Option<ViewRead> {
        let name = rest
            .iter()
            .find(|g| g.0 == 2)
            .map(|g| g.1.trim().to_string())
            .filter(|n| !n.is_empty())?;
        let flags = integer(rest, 70).unwrap_or(0);
        let paper = flags & 1 != 0;
        // A perspective view (DXF 71's bit 1).
        if integer(rest, 71).unwrap_or(0) & 1 != 0 {
            return None;
        }
        // Straight down the z axis.
        if let Some(z) = number(rest, 31) {
            let x = number(rest, 11).unwrap_or(0.0);
            let y = number(rest, 21).unwrap_or(0.0);
            if z <= 0.0 || x.abs() > PLAN * z || y.abs() > PLAN * z {
                return None;
            }
        } else if number(rest, 11).is_some_and(|x| x != 0.0)
            || number(rest, 21).is_some_and(|y| y != 0.0)
        {
            return None;
        }
        let k = if paper && unit.is_finite() && unit > 0.0 {
            unit
        } else {
            1.0
        };
        let twist = normal_angle(number(rest, 50).unwrap_or(0.0).to_radians());
        let target = [
            number(rest, 12).unwrap_or(0.0),
            number(rest, 22).unwrap_or(0.0),
        ];
        let center = turned(
            [
                number(rest, 10).unwrap_or(0.0),
                number(rest, 20).unwrap_or(0.0),
            ],
            -twist,
        );
        let middle = [(center[0] + target[0]) * k, (center[1] + target[1]) * k];
        let window = ViewWindow::new(middle, number(rest, 40)? * k, number(rest, 41)? * k)?;
        let ucs = if integer(rest, 72).unwrap_or(0) != 0 {
            if number(rest, 130).is_some_and(|z| z != 0.0) {
                return None;
            }
            let origin = [
                number(rest, 110).unwrap_or(0.0) * k,
                number(rest, 120).unwrap_or(0.0) * k,
            ];
            let x = [
                number(rest, 111).unwrap_or(1.0),
                number(rest, 121).unwrap_or(0.0),
                number(rest, 131).unwrap_or(0.0),
            ];
            let y = [
                number(rest, 112).unwrap_or(-x[1]),
                number(rest, 122).unwrap_or(x[0]),
                number(rest, 132).unwrap_or(0.0),
            ];
            let ucs = planar_ucs(origin, x, y)?;
            Some(ucs)
        } else {
            None
        };
        // MitCad's own fields, out of the extended data written back as
        // read (the writer writes them from the fields).
        let mut fields = Vec::new();
        if let Some(at) = attached
            .xdata
            .iter()
            .position(|x| x.app.trim().eq_ignore_ascii_case(VIEW_APP))
        {
            fields = own_fields(&attached.xdata.remove(at));
        }
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let view = NamedView {
            handle,
            name,
            // The sheet is known once the layouts are read: the reader
            // puts it in by the layout's name.
            paper: paper.then(String::new),
            window,
            twist,
            ucs,
            layer_state: field("LAYER_STATE"),
            category: field("CATEGORY"),
            description: field("DESCRIPTION"),
            groups: rest.to_vec(),
            attached,
        };
        let layout = if paper { field("SHEET") } else { String::new() };
        Some(ViewRead { view, layout })
    }

    /// The record's groups as DXF writes them, after its handle and owner:
    /// the groups it was read with in their order, those of its own fields
    /// written from them (a new view's in DXF's order). `scale` takes its
    /// space's numbers to the file's (a paper space view's from paper
    /// millimetres to the drawing's unit).
    pub fn dxf_groups(&self, scale: f64) -> Vec<RawGroup> {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let target = [
            number(&self.groups, 12).unwrap_or(0.0),
            number(&self.groups, 22).unwrap_or(0.0),
        ];
        let w = self.window.scaled(scale);
        let center = turned(
            [w.center[0] - target[0], w.center[1] - target[1]],
            self.twist,
        );
        let flags = {
            let read = integer(&self.groups, 70).unwrap_or(0);
            if self.paper.is_some() {
                read | 1
            } else {
                read & !1
            }
        };
        let ucs_value = |code: i32| -> Option<String> {
            let u = self.ucs?;
            let (x, y) = (u.x_axis(), u.y_axis());
            let v = match code {
                110 => u.origin[0] * scale,
                120 => u.origin[1] * scale,
                111 => x[0],
                121 => x[1],
                112 => y[0],
                122 => y[1],
                _ => 0.0,
            };
            Some(real(v))
        };
        let own = |code: i32| -> Option<String> {
            match code {
                2 => Some(self.name.clone()),
                70 => Some(flags.to_string()),
                40 => Some(real(w.height)),
                41 => Some(real(w.width)),
                10 => Some(real(center[0])),
                20 => Some(real(center[1])),
                50 => Some(real(self.twist.to_degrees())),
                72 => Some(i64::from(self.ucs.is_some()).to_string()),
                _ => None,
            }
        };
        let marked = self
            .groups
            .iter()
            .any(|g| g.0 == 100 && g.1.trim() == "AcDbViewTableRecord");
        if !marked {
            return self.new_groups(&own, &ucs_value);
        }
        let mut out: Vec<RawGroup> = Vec::with_capacity(self.groups.len() + 16);
        let mut seen: Vec<i32> = Vec::new();
        for g in &self.groups {
            if seen.contains(&g.0) && (own(g.0).is_some() || UCS_CODES.contains(&g.0)) {
                // A field's group the record has twice: written once.
                continue;
            }
            if UCS_CODES.contains(&g.0) {
                if let Some(v) = ucs_value(g.0) {
                    out.push(RawGroup::new(g.0, v));
                }
            } else if matches!(g.0, 79 | 146 | 345 | 346) {
                if self.ucs.is_some() {
                    out.push(g.clone());
                }
            } else if let Some(v) = own(g.0) {
                out.push(RawGroup::new(g.0, v));
            } else {
                out.push(g.clone());
            }
            seen.push(g.0);
        }
        // The fields the record lacked, after it.
        for code in [2, 70, 40, 10, 20, 41, 50] {
            if !seen.contains(&code)
                && let Some(v) = own(code)
            {
                out.push(RawGroup::new(code, v));
            }
        }
        if self.ucs.is_some() {
            if !seen.contains(&72) {
                out.push(RawGroup::new(72, "1"));
            }
            if !seen.contains(&110) {
                for code in UCS_CODES {
                    if let Some(v) = ucs_value(code) {
                        out.push(RawGroup::new(code, v));
                    }
                }
                out.push(RawGroup::new(79, "0"));
                out.push(RawGroup::new(146, "0.0"));
            }
        }
        out
    }

    /// The groups of a view without the record's subclass markers (one
    /// MitCad made, or an old file's): DXF's order, the file's values of
    /// the groups MitCad does not model where it has them, then its other
    /// groups.
    fn new_groups(
        &self,
        own: &dyn Fn(i32) -> Option<String>,
        ucs_value: &dyn Fn(i32) -> Option<String>,
    ) -> Vec<RawGroup> {
        let kept = |code: i32, default: &str| -> RawGroup {
            let v = self
                .groups
                .iter()
                .find(|g| g.0 == code)
                .map_or_else(|| default.to_string(), |g| g.1.clone());
            RawGroup::new(code, v)
        };
        let mut out = vec![
            RawGroup::new(100, "AcDbSymbolTableRecord"),
            RawGroup::new(100, "AcDbViewTableRecord"),
        ];
        for code in [2, 70, 40, 10, 20, 41] {
            out.push(RawGroup::new(code, own(code).unwrap_or_default()));
        }
        out.extend([
            kept(11, "0.0"),
            kept(21, "0.0"),
            kept(31, "1.0"),
            kept(12, "0.0"),
            kept(22, "0.0"),
            kept(32, "0.0"),
            kept(42, "50.0"),
            kept(43, "0.0"),
            kept(44, "0.0"),
        ]);
        out.push(RawGroup::new(50, own(50).unwrap_or_default()));
        out.extend([kept(71, "0"), kept(281, "0")]);
        out.push(RawGroup::new(72, own(72).unwrap_or_default()));
        let written = [
            100, 2, 70, 40, 10, 20, 41, 11, 21, 31, 12, 22, 32, 42, 43, 44, 50, 71, 281, 72,
        ];
        if self.ucs.is_some() {
            for code in UCS_CODES {
                if let Some(v) = ucs_value(code) {
                    out.push(RawGroup::new(code, v));
                }
            }
            out.extend([kept(79, "0"), kept(146, "0.0")]);
            for code in [345, 346] {
                if let Some(g) = self.groups.iter().find(|g| g.0 == code) {
                    out.push(g.clone());
                }
            }
        }
        out.extend(
            self.groups
                .iter()
                .filter(|g| {
                    !written.contains(&g.0)
                        && !UCS_CODES.contains(&g.0)
                        && !matches!(g.0, 79 | 146 | 345 | 346)
                })
                .cloned(),
        );
        out
    }

    /// MitCad's extended data of the view (its sheet by the layout's name
    /// `layout`, its category, description and layer state); None when it
    /// has none of them.
    pub fn own_xdata(&self, layout: Option<&str>) -> Option<XData> {
        let mut groups = Vec::new();
        let mut pair = |key: &str, value: &str| {
            if !value.is_empty() {
                groups.push(RawGroup::new(1000, key));
                groups.push(RawGroup::new(1000, value));
            }
        };
        if self.paper.is_some() {
            pair("SHEET", layout.unwrap_or_default());
        }
        pair("CATEGORY", &self.category);
        pair("DESCRIPTION", &self.description);
        pair("LAYER_STATE", &self.layer_state);
        (!groups.is_empty()).then(|| XData {
            app: VIEW_APP.to_string(),
            groups,
        })
    }
}

/// Whether a text can be a named view's name: DXF's table names (no `<`,
/// `>`, `/`, `\`, `"`, `:`, `;`, `?`, `*`, `|`, `,`, `=` or backquote, at
/// most 255 letters).
pub fn check_view_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a name for the view.".to_string());
    }
    if name.chars().count() > 255 {
        return Err("A view's name has at most 255 letters.".to_string());
    }
    if let Some(c) = name.chars().find(|c| "<>/\\\":;?*|,=`".contains(*c)) {
        return Err(format!("A view's name cannot have “{c}” in it."));
    }
    Ok(name)
}

/// A text of a view besides its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewDetail {
    Category,
    Description,
    LayerState,
}

/// Whether a category, description or layer state's name fits a DXF
/// group: at most [`DETAIL_LETTERS`] letters, no line break. Each refusal
/// a whole message of its own.
pub fn check_view_detail(what: ViewDetail, text: &str) -> Result<(), String> {
    if text.chars().count() > DETAIL_LETTERS {
        return Err(match what {
            ViewDetail::Category => "A view's category has at most 255 letters.",
            ViewDetail::Description => "A view's description has at most 255 letters.",
            ViewDetail::LayerState => "A view's layer state has at most 255 letters.",
        }
        .to_string());
    }
    if text.contains(['\n', '\r']) {
        return Err(match what {
            ViewDetail::Category => "A view's category is one line.",
            ViewDetail::Description => "A view's description is one line.",
            ViewDetail::LayerState => "A view's layer state is one line.",
        }
        .to_string());
    }
    Ok(())
}

/// The model space's active view read from a `VPORT` record named
/// `*ACTIVE` (its middle 12, 22 in display coordinates from its target 17,
/// 27, turned by its twist 51; its height 40 and its width the height
/// times 41); None for one that does not look straight down (16 to 36) or
/// has no size.
pub fn active_view_of(groups: &[RawGroup]) -> Option<ViewWindow> {
    if let Some(z) = number(groups, 36) {
        let x = number(groups, 16).unwrap_or(0.0);
        let y = number(groups, 26).unwrap_or(0.0);
        if z <= 0.0 || x.abs() > PLAN * z || y.abs() > PLAN * z {
            return None;
        }
    }
    let twist = number(groups, 51).unwrap_or(0.0).to_radians();
    let target = [
        number(groups, 17).unwrap_or(0.0),
        number(groups, 27).unwrap_or(0.0),
    ];
    let c = turned(
        [
            number(groups, 12).unwrap_or(0.0),
            number(groups, 22).unwrap_or(0.0),
        ],
        -twist,
    );
    let height = number(groups, 40)?;
    let aspect = number(groups, 41).unwrap_or(1.0);
    ViewWindow::new(
        [c[0] + target[0], c[1] + target[1]],
        height,
        height * aspect,
    )
}

/// A `*ACTIVE` viewport's groups showing `view`: its middle (12, 22, from
/// its target and turned by its twist), height (40) and aspect (41)
/// written over the record's; the record as it is when it shows that view
/// already.
pub fn active_view_groups(groups: &[RawGroup], view: &ViewWindow) -> Option<Vec<RawGroup>> {
    if active_view_of(groups).is_some_and(|v| v.same_as(view)) {
        return None;
    }
    let twist = number(groups, 51).unwrap_or(0.0).to_radians();
    let target = [
        number(groups, 17).unwrap_or(0.0),
        number(groups, 27).unwrap_or(0.0),
    ];
    let c = turned(
        [view.center[0] - target[0], view.center[1] - target[1]],
        twist,
    );
    let values = [
        (12, real(c[0])),
        (22, real(c[1])),
        (40, real(view.height)),
        (41, real(view.width / view.height)),
    ];
    let mut out = groups.to_vec();
    for (code, value) in values {
        match out.iter_mut().find(|g| g.0 == code) {
            Some(g) => g.1 = value,
            None => out.push(RawGroup::new(code, value)),
        }
    }
    Some(out)
}

impl Drafting {
    /// The named view of this name (any case).
    pub fn named_view(&self, name: &str) -> Option<&NamedView> {
        self.tables.views.by_name(name.trim())
    }

    /// Whether the file's views MitCad keeps as they are (3D ones) have
    /// one of this name (any case).
    fn kept_view_named(&self, name: &str) -> bool {
        self.objects.iter().any(|o| {
            o.kind == "VIEW"
                && o.value(2)
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case(name.trim()))
        })
    }

    /// Saves a window of a space under a name: a new named view, or the
    /// one of that name (any case) given it, keeping its handle, its
    /// category, description and layer state and the groups it was read
    /// with. Its handle; refused for a name DXF does not take, or one a 3D
    /// view of the file has.
    pub fn save_named_view(
        &mut self,
        name: &str,
        paper: Option<String>,
        window: ViewWindow,
        twist: f64,
        ucs: Option<Ucs>,
    ) -> Result<Handle, String> {
        let name = check_view_name(name)?.to_string();
        if self.kept_view_named(&name) {
            return Err("The drawing has a 3D view of that name: choose another name.".to_string());
        }
        if let Some(old) = self.tables.views.by_name(&name).map(|v| v.handle) {
            if let Some(view) = self.tables_mut().views.get_mut(old) {
                view.name = name;
                view.paper = paper;
                view.window = window;
                view.twist = normal_angle(twist);
                view.ucs = ucs;
            }
            return Ok(old);
        }
        let handle = self.next_handle();
        self.tables_mut()
            .views
            .insert(NamedView::new(handle, name, paper, window, twist, ucs));
        Ok(handle)
    }

    /// Renames a named view; refused when there is none of that name, or
    /// another view has the new one.
    pub fn rename_named_view(&mut self, name: &str, to: &str) -> Result<(), String> {
        let to = check_view_name(to)?.to_string();
        let Some(handle) = self.named_view(name).map(|v| v.handle) else {
            return Err("There is no view of that name.".to_string());
        };
        let taken = self
            .tables
            .views
            .by_name(&to)
            .is_some_and(|v| v.handle != handle);
        if taken || self.kept_view_named(&to) {
            return Err("Another view has that name.".to_string());
        }
        if let Some(view) = self.tables_mut().views.get_mut(handle) {
            view.name = to;
        }
        Ok(())
    }

    /// Sets a named view's category, description or layer state (those
    /// given); refused when there is no view of that name or a text does
    /// not fit.
    pub fn set_named_view_details(
        &mut self,
        name: &str,
        category: Option<&str>,
        description: Option<&str>,
        layer_state: Option<&str>,
    ) -> Result<(), String> {
        for (what, text) in [
            (ViewDetail::Category, category),
            (ViewDetail::Description, description),
            (ViewDetail::LayerState, layer_state),
        ] {
            if let Some(text) = text {
                check_view_detail(what, text)?;
            }
        }
        let Some(handle) = self.named_view(name).map(|v| v.handle) else {
            return Err("There is no view of that name.".to_string());
        };
        let changed = self.tables.views.get(handle).is_some_and(|v| {
            category.is_some_and(|c| c != v.category)
                || description.is_some_and(|d| d != v.description)
                || layer_state.is_some_and(|s| s != v.layer_state)
        });
        if !changed {
            return Ok(());
        }
        if let Some(view) = self.tables_mut().views.get_mut(handle) {
            if let Some(c) = category {
                view.category = c.trim().to_string();
            }
            if let Some(d) = description {
                view.description = d.to_string();
            }
            if let Some(s) = layer_state {
                view.layer_state = s.trim().to_string();
            }
        }
        Ok(())
    }

    /// Deletes a named view; refused when there is none of that name.
    pub fn delete_named_view(&mut self, name: &str) -> Result<NamedView, String> {
        let Some(handle) = self.named_view(name).map(|v| v.handle) else {
            return Err("There is no view of that name.".to_string());
        };
        self.tables_mut()
            .views
            .remove(handle)
            .ok_or_else(|| "There is no view of that name.".to_string())
    }

    /// Sets the model space's active view (the window the Model tab opens
    /// on and the file's `*ACTIVE` viewport shows); none for the extents.
    pub fn set_active_view(&mut self, view: Option<ViewWindow>) {
        if self.tables.active_view != view {
            self.tables_mut().active_view = view;
        }
    }
}

#[cfg(test)]
mod tests;
