// SPDX-License-Identifier: MIT
//! The TABLES section (mitcad#4748): each table's own record (the file's,
//! with its count, or a new one), the records the file brought as they
//! were, then MitCad's entries with their extended data; the records a
//! DXF file needs (`*ACTIVE`, `ByBlock`, `ByLayer`, `Continuous`, layer
//! `0`, `Standard`, the application names of the extended data written,
//! the layouts' block records) made where the drawing lacks them.

use super::{TABLES, W, dxf_value_text, first, g, ga, gh, gi, gr};
use crate::entity::{Color, Lineweight};
use crate::handle::Handle;
use crate::named_views::{VIEW_APP, active_view_groups};
use crate::raw::{Attached, RawGroup, XData};
use crate::tables::{BlockDef, DimStyle, Layer, Linetype, LinetypeMark, TextStyle};

/// The application of a layer's description (extended data).
pub(crate) const LAYER_DESCRIPTION_APP: &str = "AcAecLayerStandard";

/// The groups of a `VIEW` record R2007 brought (mitcad#5226): camera
/// plotting, the default lighting, the background, the visual style and
/// the sun.
const VIEW_GROUPS_SINCE_R2007: [i32; 12] =
    [73, 292, 282, 141, 142, 63, 421, 431, 332, 334, 348, 361];

/// A record the writer makes: its handle, owner and groups.
struct Entry<'e> {
    handle: Handle,
    attached: Option<&'e Attached>,
    groups: Vec<RawGroup>,
    /// Its extended data when not its `attached`'s as they are.
    xdata: Option<Vec<XData>>,
}

/// A color's index (DXF 62): 256 by layer, 0 by block; a true color's
/// nearest is not known here, white (7) stands for it beside its 420.
pub(crate) fn color_index(c: Color) -> i64 {
    match c {
        Color::ByLayer => 256,
        Color::ByBlock => 0,
        Color::Index(i) => i64::from(i),
        Color::Rgb(_) => 7,
    }
}

/// A true color's DXF 420 value.
pub(crate) fn true_color(c: Color) -> Option<i64> {
    match c {
        Color::Rgb([r, g, b]) => Some((i64::from(r) << 16) | (i64::from(g) << 8) | i64::from(b)),
        _ => None,
    }
}

impl<'a> W<'a> {
    pub(super) fn tables_section(&mut self) -> String {
        let d = self.d;
        let t = &d.tables;
        // The applications of the tables' extended data, before APPID.
        let mut attached: Vec<&Attached> = Vec::new();
        attached.extend(t.layers.iter().map(|e| &e.attached));
        attached.extend(t.linetypes.iter().map(|e| &e.attached));
        attached.extend(t.text_styles.iter().map(|e| &e.attached));
        attached.extend(t.dim_styles.iter().map(|e| &e.attached));
        attached.extend(t.blocks.iter().map(|e| &e.attached));
        attached.extend(t.ucss.iter().map(|e| &e.attached));
        attached.extend(t.views.iter().map(|e| &e.attached));
        for a in attached {
            for x in a.xdata.iter().filter(|x| super::written_app(&x.app)) {
                self.app(&x.app);
            }
        }
        if t.layers.iter().any(|l| !l.description.is_empty()) {
            self.app(LAYER_DESCRIPTION_APP);
        }
        // MitCad's own fields of the named views (mitcad#5226).
        if t.views.iter().any(|v| v.own_xdata(Some("-")).is_some()) {
            self.app(VIEW_APP);
        }
        self.app("ACAD");
        self.section("TABLES");
        for name in TABLES {
            let entries = self.table_entries(name);
            let raw: Vec<&'a crate::raw::RawObject> =
                self.records.get(name).cloned().unwrap_or_default();
            let count = raw.len() + entries.len();
            let head = self.head_handles[name];
            match self.heads.get(name).copied() {
                Some(o) => {
                    let mut o = o.clone();
                    complete_head(&mut o.groups, name, count);
                    self.raw(&o);
                }
                None => {
                    let mut groups = vec![
                        g(2, name),
                        gh(5, head),
                        g(330, "0"),
                        g(100, "AcDbSymbolTable"),
                        gi(70, count as i64),
                    ];
                    if name == "DIMSTYLE" {
                        groups.push(g(100, "AcDbDimStyleTable"));
                        groups.push(gi(71, 0));
                    }
                    self.record("TABLE", &groups);
                }
            }
            // The model space's active view (mitcad#5226) over the file's
            // first `*ACTIVE` viewport, where it shows another window.
            let active = match (name, t.active_view) {
                ("VPORT", Some(view)) => raw
                    .iter()
                    .find(|o| {
                        first(&o.groups, 2)
                            .is_some_and(|n| n.trim().eq_ignore_ascii_case("*ACTIVE"))
                    })
                    .and_then(|o| {
                        active_view_groups(&o.groups, &view).map(|groups| (o.handle, groups))
                    }),
                _ => None,
            };
            for o in raw {
                if let Some((handle, groups)) = active.as_ref()
                    && *handle == o.handle
                {
                    let mut o = o.clone();
                    o.groups = groups.clone();
                    self.raw(&o);
                    continue;
                }
                match self.record_renames.get(&o.handle).cloned() {
                    // A layout's block record that takes `*Paper_Space`
                    // (mitcad#5105).
                    Some(name) => {
                        let mut o = o.clone();
                        if let Some(n) = o.groups.iter_mut().find(|g| g.0 == 2) {
                            n.1 = name;
                        }
                        self.raw(&o);
                    }
                    None => self.raw(o),
                }
            }
            let code = if name == "DIMSTYLE" { 105 } else { 5 };
            for e in entries {
                self.pair(0, name);
                self.pair(code, &e.handle.hex());
                if let Some(a) = e.attached {
                    self.attached_head(a, None);
                }
                self.pair(330, &head.hex());
                self.groups(&e.groups);
                let xs: Vec<XData> = match e.xdata {
                    Some(xs) => xs,
                    None => e.attached.map(|a| a.xdata.clone()).unwrap_or_default(),
                };
                self.xdata(&xs);
            }
            self.pair(0, "ENDTAB");
        }
        self.end_section();
        self.take()
    }

    /// Whether the file's raw records of a table have one of this name.
    fn raw_named(&self, table: &str, name: &str) -> bool {
        self.records.get(table).is_some_and(|rs| {
            rs.iter()
                .any(|r| first(&r.groups, 2).is_some_and(|n| n.trim().eq_ignore_ascii_case(name)))
        })
    }

    /// A table's entries the writer writes after the file's raw records.
    fn table_entries(&mut self, name: &str) -> Vec<Entry<'a>> {
        let d = self.d;
        let t = &d.tables;
        let mut out: Vec<Entry<'a>> = Vec::new();
        let made = |handle: Handle, groups: Vec<RawGroup>| Entry {
            handle,
            attached: None,
            groups,
            xdata: None,
        };
        match name {
            "VPORT" => {
                if !self.records.contains_key("VPORT") {
                    let (center, height) = match d.model.bounds() {
                        Some(r) if r.is_finite() && r.height() > 0.0 => {
                            (r.center(), r.height().max(r.width() / 1.5) * 1.1)
                        }
                        _ => ([0.0, 0.0], 100.0),
                    };
                    // The model space's active view where it has one
                    // (mitcad#5226).
                    let (center, height, aspect) = match t.active_view {
                        Some(v) => (v.center, v.height, v.width / v.height),
                        None => (center, height, 1.5),
                    };
                    let mut groups = vec![
                        g(100, "AcDbSymbolTableRecord"),
                        g(100, "AcDbViewportTableRecord"),
                        g(2, "*ACTIVE"),
                        gi(70, 0),
                        gr(10, 0.0),
                        gr(20, 0.0),
                        gr(11, 1.0),
                        gr(21, 1.0),
                        gr(12, center[0]),
                        gr(22, center[1]),
                    ];
                    groups.extend([
                        gr(13, 0.0),
                        gr(23, 0.0),
                        gr(14, 10.0),
                        gr(24, 10.0),
                        gr(15, 10.0),
                        gr(25, 10.0),
                        gr(16, 0.0),
                        gr(26, 0.0),
                        gr(36, 1.0),
                        gr(17, 0.0),
                        gr(27, 0.0),
                        gr(37, 0.0),
                        gr(40, height),
                        gr(41, aspect),
                        gr(42, 50.0),
                        gr(43, 0.0),
                        gr(44, 0.0),
                        gr(50, 0.0),
                        gr(51, 0.0),
                        gi(71, 0),
                        gi(72, 100),
                        gi(73, 1),
                        gi(74, 3),
                        gi(75, 0),
                        gi(76, 0),
                        gi(77, 0),
                        gi(78, 0),
                    ]);
                    let h = self.handle();
                    out.push(made(h, groups));
                }
            }
            "LTYPE" => {
                for special in ["ByBlock", "ByLayer"] {
                    if !self.raw_named("LTYPE", special) && t.linetypes.by_name(special).is_none() {
                        let h = self.handle();
                        out.push(made(h, linetype_groups(special, "", &[], &[])));
                    }
                }
                if !self.raw_named("LTYPE", "Continuous")
                    && t.linetypes.by_name("Continuous").is_none()
                {
                    let h = self.handle();
                    out.push(made(
                        h,
                        linetype_groups("Continuous", "Solid line", &[], &[]),
                    ));
                }
                for lt in t.linetypes.iter() {
                    out.push(Entry {
                        handle: lt.handle,
                        attached: Some(&lt.attached),
                        groups: linetype_record(lt),
                        xdata: None,
                    });
                }
            }
            "LAYER" => {
                if t.layers.by_name("0").is_none() && !self.raw_named("LAYER", "0") {
                    let h = self.handle();
                    let mut groups = vec![
                        g(100, "AcDbSymbolTableRecord"),
                        g(100, "AcDbLayerTableRecord"),
                        g(2, "0"),
                        gi(70, 0),
                        gi(62, 7),
                        g(6, "Continuous"),
                        gi(370, -3),
                    ];
                    if !self.plot_style.is_none() {
                        groups.push(gh(390, self.plot_style));
                    }
                    out.push(made(h, groups));
                }
                for layer in t.layers.iter() {
                    let linetype = t
                        .linetypes
                        .get(layer.linetype)
                        .map_or("Continuous", |l| l.name.as_str());
                    // Its own plot style where the file gave it one, else
                    // the default.
                    let plot_style = if layer.plot_style.is_none() {
                        self.plot_style
                    } else {
                        layer.plot_style
                    };
                    out.push(Entry {
                        handle: layer.handle,
                        attached: Some(&layer.attached),
                        groups: layer_record(layer, linetype, plot_style),
                        xdata: Some(layer_xdata(layer)),
                    });
                }
            }
            "STYLE" => {
                if t.text_styles.by_name("Standard").is_none()
                    && !self.raw_named("STYLE", "Standard")
                {
                    let h = self.handle();
                    let style = TextStyle {
                        handle: h,
                        name: "Standard".to_string(),
                        font: "txt".to_string(),
                        big_font: String::new(),
                        height: 0.0,
                        width_factor: 1.0,
                        oblique: 0.0,
                        flags: 0,
                        attached: Attached::default(),
                    };
                    out.push(made(h, style_record(&style)));
                }
                for s in t.text_styles.iter() {
                    out.push(Entry {
                        handle: s.handle,
                        attached: Some(&s.attached),
                        groups: style_record(s),
                        xdata: None,
                    });
                }
            }
            "UCS" => {
                for u in t.ucss.iter() {
                    out.push(Entry {
                        handle: u.handle,
                        attached: Some(&u.attached),
                        groups: u.dxf_groups(),
                        xdata: None,
                    });
                }
            }
            // The named views (mitcad#5226): a paper space view's numbers
            // in the drawing's unit, its sheet by its layout's name.
            "VIEW" => {
                for v in t.views.iter() {
                    let (scale, layout) = match &v.paper {
                        Some(key) => (
                            self.paper_scale,
                            self.layouts
                                .iter()
                                .find(|l| &l.key == key)
                                .map(|l| l.name.clone()),
                        ),
                        None => (1.0, None),
                    };
                    let mut xdata = v.attached.xdata.clone();
                    xdata.extend(v.own_xdata(layout.as_deref()));
                    let mut groups = v.dxf_groups(scale);
                    // A view of a newer file written for an older version:
                    // without the groups R2007 brought (camera plotting,
                    // lighting, background, visual style, sun).
                    if self.version.as_str() < "AC1021" {
                        groups.retain(|g| !VIEW_GROUPS_SINCE_R2007.contains(&g.0));
                    }
                    out.push(Entry {
                        handle: v.handle,
                        attached: Some(&v.attached),
                        groups,
                        xdata: Some(xdata),
                    });
                }
            }
            "APPID" => {
                let apps: Vec<String> = self.apps.values().cloned().collect();
                for app in apps {
                    if !self.raw_named("APPID", &app) {
                        let h = self.handle();
                        out.push(made(
                            h,
                            vec![
                                g(100, "AcDbSymbolTableRecord"),
                                g(100, "AcDbRegAppTableRecord"),
                                g(2, app),
                                gi(70, 0),
                            ],
                        ));
                    }
                }
            }
            "DIMSTYLE" => {
                for s in t.dim_styles.iter() {
                    out.push(Entry {
                        handle: s.handle,
                        attached: Some(&s.attached),
                        groups: self.dim_style_record(s),
                        xdata: None,
                    });
                }
                if t.dim_styles.is_empty() && !self.records.contains_key("DIMSTYLE") {
                    let h = self.handle();
                    out.push(made(
                        h,
                        vec![
                            g(100, "AcDbSymbolTableRecord"),
                            g(100, "AcDbDimStyleTableRecord"),
                            g(2, "Standard"),
                            gi(70, 0),
                        ],
                    ));
                }
            }
            "BLOCK_RECORD" => {
                if self.model_block.is_some() {
                    let mut groups = vec![
                        g(100, "AcDbSymbolTableRecord"),
                        g(100, "AcDbBlockTableRecord"),
                        g(2, "*Model_Space"),
                    ];
                    if !self.model_layout.is_none() {
                        groups.push(gh(340, self.model_layout));
                    }
                    out.push(made(self.model_record, groups));
                }
                let layouts: Vec<(Handle, String, Handle)> = self
                    .layouts
                    .iter()
                    .filter(|l| !l.raw)
                    .map(|l| (l.record, l.block_name.clone(), l.layout))
                    .collect();
                for (record, block_name, layout) in layouts {
                    out.push(made(
                        record,
                        vec![
                            g(100, "AcDbSymbolTableRecord"),
                            g(100, "AcDbBlockTableRecord"),
                            g(2, block_name),
                            gh(340, layout),
                        ],
                    ));
                }
                for b in t.blocks.iter() {
                    out.push(Entry {
                        handle: b.handle,
                        attached: Some(&b.attached),
                        groups: block_record(b),
                        xdata: None,
                    });
                }
                for (record, name) in self.dim_block_records() {
                    out.push(made(
                        record,
                        vec![
                            g(100, "AcDbSymbolTableRecord"),
                            g(100, "AcDbBlockTableRecord"),
                            g(2, name),
                        ],
                    ));
                }
            }
            _ => {}
        }
        out
    }

    /// A dimension style's groups: its fields, then the others as the file
    /// had them.
    fn dim_style_record(&self, s: &DimStyle) -> Vec<RawGroup> {
        let mut out = vec![
            g(100, "AcDbSymbolTableRecord"),
            g(100, "AcDbDimStyleTableRecord"),
            g(2, s.name.clone()),
        ];
        if !s.extra.contains_key(&70) {
            out.push(gi(70, 0));
        }
        if !s.text_format.is_empty() {
            out.push(g(3, s.text_format.clone()));
        }
        out.extend([
            gr(40, s.scale),
            gr(41, s.arrow_size),
            gr(42, s.extension_offset),
            gr(43, s.baseline_spacing),
            gr(44, s.extension_beyond),
            gr(140, s.text_height),
            gr(141, s.center_mark),
            gr(147, s.text_gap),
            gr(144, s.length_factor),
            gi(271, i64::from(s.decimals)),
            gi(179, i64::from(s.angle_decimals)),
            gi(77, i64::from(s.text_above)),
            gi(73, i64::from(s.text_inside_horizontal)),
            gi(74, i64::from(s.text_outside_horizontal)),
            gi(78, i64::from(s.zeros)),
            gi(278, i64::from(u32::from(s.decimal_separator))),
            gi(176, color_index(s.dimension_line_color)),
            gi(177, color_index(s.extension_line_color)),
            gi(178, color_index(s.text_color)),
            gi(371, i64::from(i16::from(s.dimension_line_weight))),
            gi(372, i64::from(i16::from(s.extension_line_weight))),
        ]);
        if !s.text_style.is_none() {
            out.push(gh(340, s.text_style));
        }
        if let Some(arrow) = s.arrow_block {
            out.push(gh(342, arrow));
        }
        for (code, value) in &s.extra {
            out.push(g(i32::from(*code), dxf_value_text(value)));
        }
        out
    }
}

/// DXF 70's bits 16 and 32 of an entry an external reference brings
/// (mitcad#4755): its name is `<reference>|<name>`, which only such an
/// entry may have.
fn dependent(name: &str) -> i64 {
    if name.contains('|') { 48 } else { 0 }
}

/// A line type's groups by name, description, dashes and their marks.
fn linetype_groups(
    name: &str,
    description: &str,
    pattern: &[f64],
    marks: &[Vec<RawGroup>],
) -> Vec<RawGroup> {
    let mut out = vec![
        g(100, "AcDbSymbolTableRecord"),
        g(100, "AcDbLinetypeTableRecord"),
        g(2, name),
        gi(70, dependent(name)),
        g(3, description),
        gi(72, 65),
        gi(73, pattern.len() as i64),
        gr(40, pattern.iter().map(|d| d.abs()).sum()),
    ];
    for (i, dash) in pattern.iter().enumerate() {
        out.push(gr(49, *dash));
        match marks.get(i).filter(|m| !m.is_empty()) {
            Some(mark) => out.extend(mark.iter().cloned()),
            None => out.push(gi(74, 0)),
        }
    }
    out
}

/// A line type's record, its shapes and texts after their dashes
/// (mitcad#4903: DXF 74, 75, 340, 46, 50, 44, 45 and 9).
fn linetype_record(lt: &Linetype) -> Vec<RawGroup> {
    let mut marks: Vec<Vec<RawGroup>> = vec![Vec::new(); lt.pattern.len()];
    for e in &lt.elements {
        let Some(mark) = marks.get_mut(e.dash) else {
            continue;
        };
        if !mark.is_empty() {
            continue;
        }
        mark.push(gi(74, i64::from(e.dxf_flags())));
        mark.push(gi(
            75,
            match &e.mark {
                LinetypeMark::Shape { code } => i64::from(*code),
                LinetypeMark::Text { .. } => 0,
            },
        ));
        mark.push(gh(340, e.style));
        mark.push(gr(46, e.scale));
        mark.push(ga(50, e.rotation));
        mark.push(gr(44, e.offset[0]));
        mark.push(gr(45, e.offset[1]));
        if let LinetypeMark::Text { text } = &e.mark {
            mark.push(g(9, text.clone()));
        }
    }
    linetype_groups(&lt.name, &lt.description, &lt.pattern, &marks)
}

/// A layer's record; `plot_style` its plot style (DXF 390), none written
/// when none.
fn layer_record(layer: &Layer, linetype: &str, plot_style: Handle) -> Vec<RawGroup> {
    let flags = i64::from(layer.frozen) | (i64::from(layer.locked) << 2) | dependent(&layer.name);
    let index = match layer.color {
        Color::Index(i) if i >= 1 => i64::from(i),
        _ => 7,
    };
    let mut out = vec![
        g(100, "AcDbSymbolTableRecord"),
        g(100, "AcDbLayerTableRecord"),
        g(2, layer.name.clone()),
        gi(70, flags),
        gi(62, if layer.off { -index } else { index }),
    ];
    if let Some(rgb) = true_color(layer.color) {
        out.push(gi(420, rgb));
    }
    out.push(g(6, linetype));
    if !layer.plot {
        out.push(gi(290, 0));
    }
    let weight = match layer.lineweight {
        Lineweight::ByLayer | Lineweight::ByBlock => Lineweight::Default,
        w => w,
    };
    out.push(gi(370, i64::from(i16::from(weight))));
    if !plot_style.is_none() {
        out.push(gh(390, plot_style));
    }
    if let Some(a) = layer.alpha {
        out.push(gi(440, 0x0200_0000 | i64::from(a)));
    }
    out
}

/// A layer's extended data with its description (the
/// `AcAecLayerStandard` application's second 1000 group).
fn layer_xdata(layer: &Layer) -> Vec<XData> {
    let mut out: Vec<XData> = Vec::with_capacity(layer.attached.xdata.len() + 1);
    let mut written = false;
    for x in &layer.attached.xdata {
        if !x.app.eq_ignore_ascii_case(LAYER_DESCRIPTION_APP) {
            out.push(x.clone());
            continue;
        }
        if written || layer.description.is_empty() {
            continue;
        }
        written = true;
        let mut x = x.clone();
        let at: Vec<usize> = x
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.0 == 1000)
            .map(|(i, _)| i)
            .collect();
        match at.get(1) {
            Some(i) => {
                if x.groups[*i].1 != layer.description {
                    x.groups[*i].1 = layer.description.clone();
                }
            }
            None => x.groups = vec![g(1000, ""), g(1000, layer.description.clone())],
        }
        out.push(x);
    }
    if !written && !layer.description.is_empty() {
        out.push(XData {
            app: LAYER_DESCRIPTION_APP.to_string(),
            groups: vec![g(1000, ""), g(1000, layer.description.clone())],
        });
    }
    out
}

fn style_record(s: &TextStyle) -> Vec<RawGroup> {
    vec![
        g(100, "AcDbSymbolTableRecord"),
        g(100, "AcDbTextStyleTableRecord"),
        g(2, s.name.clone()),
        gi(70, 0),
        gr(40, s.height),
        gr(41, s.width_factor),
        ga(50, s.oblique),
        gi(71, i64::from(s.flags)),
        gr(42, if s.height > 0.0 { s.height } else { 2.5 }),
        g(3, s.font.clone()),
        g(4, s.big_font.clone()),
    ]
}

/// A block's record: the file's groups with its name after the block
/// table record's marker, or new ones.
fn block_record(b: &BlockDef) -> Vec<RawGroup> {
    let mut out: Vec<RawGroup> = if b.record.is_empty() {
        vec![
            g(100, "AcDbSymbolTableRecord"),
            g(100, "AcDbBlockTableRecord"),
        ]
    } else {
        b.record.clone()
    };
    let at = out
        .iter()
        .position(|x| x.0 == 100 && x.1.trim() == "AcDbBlockTableRecord")
        .map_or(0, |i| i + 1);
    out.insert(at, g(2, b.name.clone()));
    out
}

/// A table's head as the file had it, its count the one written, and with
/// what a strict reader needs that the file lacked: its owner (330), its
/// subclass marker `AcDbSymbolTable` and its count (70), and a dimension
/// style table's own marker (DWG TrueView: "Class separator for class
/// AcDbSymbolTable expected", a head of only its name and handle).
fn complete_head(groups: &mut Vec<RawGroup>, name: &str, count: usize) {
    if let Some(c) = groups.iter_mut().find(|g| g.0 == 70) {
        c.1 = count.to_string();
    }
    if groups
        .iter()
        .any(|g| g.0 == 100 && g.1.trim() == "AcDbSymbolTable")
    {
        return;
    }
    // The name, the application groups and the owner come first.
    let mut at = usize::from(groups.first().is_some_and(|g| g.0 == 2));
    let mut owner = false;
    while let Some(group) = groups.get(at) {
        match group.0 {
            102 if group.1.trim().starts_with('{') => {
                at += 1;
                while groups
                    .get(at)
                    .is_some_and(|g| !(g.0 == 102 && g.1.trim() == "}"))
                {
                    at += 1;
                }
                at += 1;
            }
            330 => {
                owner = true;
                at += 1;
            }
            _ => break,
        }
    }
    let at = at.min(groups.len());
    let mut head = Vec::new();
    if !owner {
        head.push(g(330, "0"));
    }
    head.push(g(100, "AcDbSymbolTable"));
    if !groups.iter().any(|g| g.0 == 70) {
        head.push(gi(70, count as i64));
    }
    if name == "DIMSTYLE"
        && !groups
            .iter()
            .any(|g| g.0 == 100 && g.1.trim() == "AcDbDimStyleTable")
    {
        head.push(g(100, "AcDbDimStyleTable"));
        head.push(gi(71, 0));
    }
    groups.splice(at..at, head);
}
