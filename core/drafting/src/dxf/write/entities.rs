// SPDX-License-Identifier: MIT
//! Entities (mitcad#4748): each as its DXF type, its handle, its
//! applications' groups, reactors and extension dictionary, its owner,
//! its common properties, its own groups as the reader reads them, and
//! its extended data (an annotative one's flag from `common.annotative`).

use super::tables::{color_index, true_color};
use super::{ViewportOut, W, g, ga, gh, gi, gp, gp2, gr};
use crate::annotation::set_annotative_flag;
use crate::entity::{
    Circle, Color, Common, Entity, EntityKind, Insert, LinetypeRef, Lineweight, PlotStyleRef,
    Polyline, PolylineFit, Text, Transparency, Vertex, Wipeout,
};
use crate::handle::Handle;
use crate::kinds::{AttDef, Image, MLine, PdfUnderlay, Viewport};
use crate::raw::{Attached, RawGroup, XData};

/// A viewport's UCS groups (mitcad#4902): its origin and axes, its
/// orthographic type, elevation and named UCS.
const VIEWPORT_UCS_CODES: [i32; 13] = [
    110, 120, 130, 111, 121, 131, 112, 122, 132, 79, 146, 345, 346,
];

/// A viewport's flag of a boundary that clips it (DXF 90), the entity its
/// 340 names.
const VIEWPORT_CLIPPED: u32 = 0x1_0000;

impl W<'_> {
    /// An object's applications' groups, reactors and extension
    /// dictionary (`xdict` one made for it).
    pub(super) fn attached_head(&mut self, a: &Attached, xdict: Option<Handle>) {
        let app_groups = a.app_groups.clone();
        self.groups(&app_groups);
        // Reactors left out with their objects (a constraint group's
        // dependencies, mitcad#5117) are not named.
        let reactors: Vec<Handle> = a
            .reactors
            .iter()
            .copied()
            .filter(|r| !self.dropped.contains(r))
            .collect();
        if !reactors.is_empty() {
            self.pair(102, "{ACAD_REACTORS");
            for r in &reactors {
                self.pair(330, &r.hex());
            }
            self.pair(102, "}");
        }
        let xdictionary = xdict.unwrap_or(a.xdictionary);
        if !xdictionary.is_none() {
            self.pair(102, "{ACAD_XDICTIONARY");
            self.pair(360, &xdictionary.hex());
            self.pair(102, "}");
        }
    }

    /// Extended data, each application's after its 1001; the annotative
    /// decomposition's left out ([`super::written_app`], mitcad#5154).
    pub(super) fn xdata(&mut self, xs: &[XData]) {
        for x in xs.iter().filter(|x| super::written_app(&x.app)) {
            self.app(&x.app);
            self.pair(1001, &x.app);
            self.groups(&x.groups);
        }
    }

    /// An entity, with what follows it (a block reference's attributes, an
    /// unknown entity's records).
    pub(super) fn entity(&mut self, e: &Entity, owner: Handle, paper: bool) {
        // Left out with what it belongs to: a dropped constraint group's
        // dynamic dimension (mitcad#5117).
        if self.dropped.contains(&e.handle) {
            return;
        }
        // A region with nothing to write in the version (no shape,
        // mitcad#5251, or a body not read that the version keeps in the
        // other place, mitcad#6171): left out, as `in_version` and
        // `regions_left_out` count it.
        if let EntityKind::Region(r) = &e.kind
            && crate::region::sat::unwritten(r, &self.version).is_some()
        {
            return;
        }
        // A multiline text's columns in a version without them: a text
        // per column (mitcad#5222).
        if let Some(parts) = self.mtext_apart(e) {
            for part in &parts {
                self.entity(part, owner, paper);
            }
            return;
        }
        // A multiline text filling more than one column in R2007 to
        // R2013: itself with its first column, then a linked text per
        // further column, which its extended data lists (mitcad#5249).
        if let Some((main, linked)) = self.mtext_linked(e) {
            self.linking = Some((main.handle, linked.iter().map(|l| l.handle).collect()));
            self.entity(&main, owner, paper);
            self.linking = None;
            for part in &linked {
                self.entity(part, owner, paper);
            }
            return;
        }
        // A fitted polyline, or one with tangents, as a 2D `POLYLINE`
        // with its frame (mitcad#5221).
        let kind = if heavy(&e.kind).is_some() {
            "POLYLINE".to_string()
        } else {
            e.kind.dxf_name().to_string()
        };
        self.kinds.insert(kind.clone());
        let body = self.body(e);
        self.pair(0, &kind);
        self.pair(5, &e.handle.hex());
        let xdict = self.new_xdicts.get(&e.handle).copied();
        self.attached_head(&e.common.attached, xdict);
        self.pair(330, &owner.hex());
        self.pair(100, "AcDbEntity");
        if paper {
            self.pair(67, "1");
        }
        let common = self.common_groups(&e.common);
        self.groups(&common);
        self.groups(&body);
        let mut attached = Attached {
            xdata: e.common.attached.xdata.clone(),
            ..Attached::default()
        };
        if e.common.annotative.is_some() {
            set_annotative_flag(&mut attached, true);
        }
        // A PDF underlay's page layers turned off (mitcad#5219), MitCad's
        // own extended data.
        if let EntityKind::PdfUnderlay(u) = &e.kind
            && !u.layers_off.is_empty()
        {
            attached
                .xdata
                .retain(|x| !x.app.eq_ignore_ascii_case(crate::underlay::UNDERLAY_APP));
            attached.xdata.push(crate::underlay::layers_off_xdata(u));
        }
        if let EntityKind::MText(m) = &e.kind {
            self.mtext_xdata(e.handle, m, &mut attached.xdata);
        }
        self.xdata(&attached.xdata);
        match &e.kind {
            EntityKind::Insert(insert) if !insert.attributes.is_empty() => {
                self.attributes(e, insert, paper);
            }
            EntityKind::Unknown(raw) => {
                for f in &raw.followers {
                    self.raw(f);
                }
            }
            EntityKind::Polyline(p) if heavy(&e.kind).is_some() => {
                self.heavy_vertices(e, p, paper);
            }
            _ => {}
        }
    }

    /// A 2D `POLYLINE`'s `VERTEX`es and their `SEQEND` (mitcad#5221): a
    /// spline fit's frame (70 bit 16) and its points (bit 8), a curve
    /// fit's vertices with those the fit added (bit 1), a vertex's tangent
    /// (bit 2, 50).
    fn heavy_vertices(&mut self, e: &Entity, p: &Polyline, paper: bool) {
        let layer = self
            .d
            .tables
            .layers
            .get(e.common.layer)
            .map_or_else(|| "0".to_string(), |l| l.name.clone());
        let fit = crate::pedit::fit_of(p);
        let tangent = |i: usize| crate::pedit::tangent(p, i);
        // (vertex, flags, tangent)
        let mut rows: Vec<(Vertex, i64, Option<f64>)> = Vec::new();
        match fit {
            Some(PolylineFit::Quadratic | PolylineFit::Cubic) => {
                for (i, v) in crate::pedit::frame(p).iter().enumerate() {
                    let t = tangent(i);
                    rows.push((v.clone(), 16 | if t.is_some() { 2 } else { 0 }, t));
                }
                for v in &p.vertices {
                    rows.push((v.clone(), 8, None));
                }
            }
            Some(PolylineFit::Curve) => {
                // The fit's vertices: a frame vertex, then the one the fit
                // put between it and the next.
                for (k, v) in p.vertices.iter().enumerate() {
                    if k % 2 == 0 {
                        let t = tangent(k / 2);
                        rows.push((v.clone(), if t.is_some() { 2 } else { 0 }, t));
                    } else {
                        rows.push((v.clone(), 1, None));
                    }
                }
            }
            None => {
                for (i, v) in p.vertices.iter().enumerate() {
                    let t = tangent(i);
                    rows.push((v.clone(), if t.is_some() { 2 } else { 0 }, t));
                }
            }
        }
        for (v, flags, t) in rows {
            let mut groups = vec![gh(330, e.handle), g(100, "AcDbEntity")];
            if paper {
                groups.push(gi(67, 1));
            }
            groups.push(g(8, layer.clone()));
            groups.push(g(100, "AcDbVertex"));
            groups.push(g(100, "AcDb2dVertex"));
            gp(&mut groups, 10, v.at);
            if v.start_width != 0.0 || v.end_width != 0.0 {
                groups.push(gr(40, v.start_width));
                groups.push(gr(41, v.end_width));
            }
            if v.bulge != 0.0 {
                groups.push(gr(42, v.bulge));
            }
            groups.push(gi(70, flags));
            if let Some(t) = t {
                groups.push(ga(50, t));
            }
            let handle = self.handle();
            self.pair(0, "VERTEX");
            self.pair(5, &handle.hex());
            self.groups(&groups);
        }
        let end = self.handle();
        let mut groups = vec![gh(330, e.handle), g(100, "AcDbEntity")];
        if paper {
            groups.push(gi(67, 1));
        }
        groups.push(g(8, layer));
        self.pair(0, "SEQEND");
        self.pair(5, &end.hex());
        self.groups(&groups);
    }

    /// The groups of the common properties, but their defaults.
    fn common_groups(&self, c: &Common) -> Vec<RawGroup> {
        let t = &self.d.tables;
        let mut out = vec![g(8, t.layers.get(c.layer).map_or("0", |l| l.name.as_str()))];
        match c.linetype {
            LinetypeRef::ByLayer => {}
            LinetypeRef::ByBlock => out.push(g(6, "ByBlock")),
            LinetypeRef::Handle(h) => {
                if let Some(lt) = t.linetypes.get(h) {
                    out.push(g(6, lt.name.clone()));
                }
            }
        }
        match c.color {
            Color::ByLayer => {}
            Color::Rgb(_) => {
                if let Some(rgb) = true_color(c.color) {
                    out.push(gi(420, rgb));
                }
            }
            other => out.push(gi(62, color_index(other))),
        }
        if c.lineweight != Lineweight::ByLayer {
            out.push(gi(370, i64::from(i16::from(c.lineweight))));
        }
        if c.linetype_scale != 1.0 {
            out.push(gr(48, c.linetype_scale));
        }
        if !c.visible {
            out.push(gi(60, 1));
        }
        match c.transparency {
            Transparency::ByLayer => {}
            Transparency::ByBlock => out.push(gi(440, 0x0100_0000)),
            Transparency::Alpha(a) => out.push(gi(440, 0x0200_0000 | i64::from(a))),
        }
        match c.plot_style {
            PlotStyleRef::ByLayer => {}
            PlotStyleRef::ByBlock => out.push(gi(380, 1)),
            PlotStyleRef::Default => out.push(gi(380, 2)),
            PlotStyleRef::Handle(h) => {
                out.push(gi(380, 3));
                out.push(gh(390, h));
            }
        }
        out
    }

    pub(super) fn style_name(&self, h: Handle) -> String {
        self.d
            .tables
            .text_styles
            .get(h)
            .map_or_else(|| "Standard".to_string(), |s| s.name.clone())
    }

    pub(super) fn dim_style_name(&self, h: Handle) -> String {
        self.d
            .tables
            .dim_styles
            .get(h)
            .map_or_else(|| "Standard".to_string(), |s| s.name.clone())
    }

    pub(super) fn block_name(&self, h: Handle) -> String {
        self.d
            .tables
            .blocks
            .get(h)
            .map_or_else(String::new, |b| b.name.clone())
    }

    /// An entity's own groups.
    fn body(&mut self, e: &Entity) -> Vec<RawGroup> {
        let mut out: Vec<RawGroup> = Vec::new();
        match &e.kind {
            EntityKind::Line(l) => {
                out.push(g(100, "AcDbLine"));
                gp(&mut out, 10, l.start);
                gp(&mut out, 11, l.end);
            }
            // A fitted polyline, or one with tangents, as a 2D `POLYLINE`
            // whose `VERTEX`es follow it ([`W::heavy_vertices`],
            // mitcad#5221).
            EntityKind::Polyline(p) if heavy(&e.kind).is_some() => {
                let mut flags = i64::from(p.closed) | (i64::from(p.linetype_gen) << 7);
                let curve_type = match crate::pedit::fit_of(p) {
                    Some(PolylineFit::Curve) => {
                        flags |= 2;
                        0
                    }
                    Some(PolylineFit::Quadratic) => {
                        flags |= 4;
                        5
                    }
                    Some(PolylineFit::Cubic) => {
                        flags |= 4;
                        6
                    }
                    None => 0,
                };
                out.push(g(100, "AcDb2dPolyline"));
                out.push(gi(66, 1));
                gp(&mut out, 10, [0.0, 0.0]);
                out.push(gi(70, flags));
                if p.width != 0.0 {
                    out.push(gr(40, p.width));
                    out.push(gr(41, p.width));
                }
                if curve_type != 0 {
                    out.push(gi(75, curve_type));
                }
            }
            EntityKind::Polyline(p) => {
                out.push(g(100, "AcDbPolyline"));
                out.push(gi(90, p.vertices.len() as i64));
                // Bit 128: its line type's pattern over the vertices
                // (mitcad#5221).
                out.push(gi(
                    70,
                    i64::from(p.closed) | (i64::from(p.linetype_gen) << 7),
                ));
                if p.width != 0.0 {
                    out.push(gr(43, p.width));
                }
                for v in &p.vertices {
                    gp2(&mut out, 10, v.at);
                    if v.start_width != 0.0 || v.end_width != 0.0 {
                        out.push(gr(40, v.start_width));
                        out.push(gr(41, v.end_width));
                    }
                    if v.bulge != 0.0 {
                        out.push(gr(42, v.bulge));
                    }
                }
            }
            EntityKind::Circle(c) => {
                out.push(g(100, "AcDbCircle"));
                gp(&mut out, 10, c.center);
                out.push(gr(40, c.radius));
            }
            EntityKind::Arc(a) => {
                out.push(g(100, "AcDbCircle"));
                gp(&mut out, 10, a.center);
                out.push(gr(40, a.radius));
                out.push(g(100, "AcDbArc"));
                out.push(ga(50, a.start_angle));
                out.push(ga(51, a.end_angle));
            }
            EntityKind::Ellipse(el) => {
                out.push(g(100, "AcDbEllipse"));
                gp(&mut out, 10, el.center);
                gp(&mut out, 11, el.major_axis);
                out.push(gr(40, el.ratio));
                out.push(gr(41, el.start));
                out.push(gr(42, el.end));
            }
            EntityKind::Spline(s) => {
                out.push(g(100, "AcDbSpline"));
                let flags = i64::from(s.closed)
                    | (i64::from(s.periodic) << 1)
                    | (i64::from(!s.weights.is_empty()) << 2)
                    | 8;
                out.push(gi(70, flags));
                out.push(gi(71, i64::from(s.degree)));
                out.push(gi(72, s.knots.len() as i64));
                out.push(gi(73, s.control.len() as i64));
                out.push(gi(74, s.fit.len() as i64));
                // A fit spline's tolerance and end directions
                // (mitcad#5220); its kinks are in its knots.
                if !s.fit.is_empty() {
                    if s.fit_tolerance > 0.0 {
                        out.push(gr(44, s.fit_tolerance));
                    }
                    if let Some(t) = s.start_tangent {
                        gp(&mut out, 12, t);
                    }
                    if let Some(t) = s.end_tangent {
                        gp(&mut out, 13, t);
                    }
                }
                for k in &s.knots {
                    out.push(gr(40, *k));
                }
                for w in &s.weights {
                    out.push(gr(41, *w));
                }
                for p in &s.control {
                    gp(&mut out, 10, *p);
                }
                for p in &s.fit {
                    gp(&mut out, 11, *p);
                }
            }
            EntityKind::Point(p) => {
                out.push(g(100, "AcDbPoint"));
                gp(&mut out, 10, p.at);
                if p.angle != 0.0 {
                    out.push(ga(50, p.angle));
                }
            }
            EntityKind::XLine(l) | EntityKind::Ray(l) => {
                let marker = if matches!(e.kind, EntityKind::XLine(_)) {
                    "AcDbXline"
                } else {
                    "AcDbRay"
                };
                out.push(g(100, marker));
                gp(&mut out, 10, l.base);
                gp(&mut out, 11, l.direction);
            }
            EntityKind::Text(t) => {
                out.extend(self.text_groups(t));
                out.push(g(100, "AcDbText"));
                if t.valign != 0 {
                    out.push(gi(73, i64::from(t.valign)));
                }
            }
            EntityKind::MText(m) => out.extend(self.mtext_groups(m)),
            EntityKind::Hatch(h) => out.extend(super::hatch::hatch_groups(h)),
            EntityKind::Dimension(dim) => {
                let block = dim
                    .block
                    .map(|b| self.block_name(b))
                    .or_else(|| self.made_dim_block(e.handle, None));
                let style = self.dim_style_name(dim.style);
                out.extend(super::dimension::in_version(
                    super::dimension_groups(dim, block.as_deref(), &style),
                    &self.version,
                ));
            }
            EntityKind::ArcDimension(a) => {
                let block = a
                    .dimension
                    .block
                    .map(|b| self.block_name(b))
                    .or_else(|| self.made_dim_block(e.handle, None));
                let style = self.dim_style_name(a.dimension.style);
                out.extend(super::dimension::in_version(
                    super::dimension::arc_dimension_groups(a, block.as_deref(), &style),
                    &self.version,
                ));
            }
            EntityKind::Leader(l) => out.extend(self.leader_groups(l)),
            EntityKind::MLeader(m) => out.extend(self.mleader_groups(m)),
            EntityKind::Table(t) => out.extend(self.table_groups(t)),
            EntityKind::Insert(i) => {
                out.push(g(100, "AcDbBlockReference"));
                if !i.attributes.is_empty() {
                    out.push(gi(66, 1));
                }
                out.push(g(2, self.block_name(i.block)));
                gp(&mut out, 10, i.at);
                if i.scale != [1.0, 1.0] {
                    out.push(gr(41, i.scale[0]));
                    out.push(gr(42, i.scale[1]));
                }
                if i.rotation != 0.0 {
                    out.push(ga(50, i.rotation));
                }
                if i.columns != 1 || i.rows != 1 {
                    out.push(gi(70, i64::from(i.columns)));
                    out.push(gi(71, i64::from(i.rows)));
                    out.push(gr(44, i.column_spacing));
                    out.push(gr(45, i.row_spacing));
                }
            }
            EntityKind::Wipeout(w) => out.extend(wipeout_groups(w)),
            EntityKind::AttDef(a) => out.extend(self.attdef_groups(a)),
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                out.push(g(100, "AcDbTrace"));
                for (i, c) in s.corners.iter().enumerate() {
                    gp(&mut out, 10 + i as i32, *c);
                }
                if s.thickness != 0.0 {
                    out.push(gr(39, s.thickness));
                }
            }
            EntityKind::Image(img) => match self.image_reactors.get(&e.handle) {
                // A reactor made for it (mitcad#5219).
                Some((reactor, _)) => {
                    let mut img = (**img).clone();
                    img.reactor = *reactor;
                    out.extend(image_groups(&img));
                }
                None => out.extend(image_groups(img)),
            },
            EntityKind::MLine(m) => out.extend(self.mline_groups(m)),
            // The body as the file had it, else its loops' (mitcad#5218); from
            // R2013 on in the data storage section (mitcad#5251).
            EntityKind::Region(r) => {
                if let Some(w) = crate::region::sat::written(r, e.handle, &self.version) {
                    out.extend(w.groups);
                    if let Some(data) = w.stored {
                        self.asm_data.insert(e.handle, data);
                    }
                }
            }
            EntityKind::Tolerance(t) => {
                out.push(g(100, "AcDbFcf"));
                out.push(g(3, self.dim_style_name(t.style)));
                gp(&mut out, 10, t.at);
                out.push(g(1, t.text.clone()));
                gp(&mut out, 11, t.direction);
            }
            EntityKind::Viewport(vp) => out.extend(viewport_groups(vp)),
            EntityKind::PdfUnderlay(u) => out.extend(underlay_groups(u)),
            EntityKind::Unknown(raw) => out.extend(raw.groups.iter().cloned()),
        }
        out
    }

    /// A single-line text's `AcDbText` groups (a `TEXT`'s, an
    /// `ATTDEF`'s).
    fn text_groups(&self, t: &Text) -> Vec<RawGroup> {
        let mut out = vec![g(100, "AcDbText")];
        gp(&mut out, 10, t.at);
        out.push(gr(40, t.height));
        out.push(g(1, t.text.clone()));
        if t.rotation != 0.0 {
            out.push(ga(50, t.rotation));
        }
        if t.width_factor != 1.0 {
            out.push(gr(41, t.width_factor));
        }
        if t.oblique != 0.0 {
            out.push(ga(51, t.oblique));
        }
        out.push(g(7, self.style_name(t.style)));
        if t.flags != 0 {
            out.push(gi(71, i64::from(t.flags)));
        }
        if t.halign != 0 {
            out.push(gi(72, i64::from(t.halign)));
        }
        if let Some(p) = t.align_at {
            gp(&mut out, 11, p);
        }
        out
    }

    fn attdef_groups(&self, a: &AttDef) -> Vec<RawGroup> {
        let mut out = self.text_groups(&a.text);
        out.extend([
            g(100, "AcDbAttributeDefinition"),
            gi(280, 0),
            g(3, a.prompt.clone()),
            g(2, a.tag.clone()),
            gi(70, i64::from(a.modes)),
            gi(73, i64::from(a.field_length)),
            gi(74, i64::from(a.text.valign)),
            gi(280, i64::from(a.lock_position)),
        ]);
        out
    }

    /// A block reference's `ATTRIB`s and their `SEQEND`.
    fn attributes(&mut self, e: &Entity, insert: &Insert, paper: bool) {
        let layer = self
            .d
            .tables
            .layers
            .get(e.common.layer)
            .map_or_else(|| "0".to_string(), |l| l.name.clone());
        for a in &insert.attributes {
            let mut groups = vec![gh(330, e.handle), g(100, "AcDbEntity")];
            if paper {
                groups.push(gi(67, 1));
            }
            groups.push(g(8, layer.clone()));
            groups.push(g(100, "AcDbText"));
            gp(&mut groups, 10, a.at);
            groups.push(gr(40, a.height));
            groups.push(g(1, a.text.clone()));
            if a.rotation != 0.0 {
                groups.push(ga(50, a.rotation));
            }
            groups.push(g(7, self.style_name(a.style)));
            groups.extend([
                g(100, "AcDbAttribute"),
                gi(280, 0),
                g(2, a.tag.clone()),
                gi(70, i64::from(a.invisible)),
            ]);
            let handle = if a.handle.is_none() {
                self.handle()
            } else {
                a.handle
            };
            self.pair(0, "ATTRIB");
            self.pair(5, &handle.hex());
            self.groups(&groups);
        }
        let end = self.handle();
        let mut groups = vec![gh(330, e.handle), g(100, "AcDbEntity")];
        if paper {
            groups.push(gi(67, 1));
        }
        groups.push(g(8, layer));
        self.pair(0, "SEQEND");
        self.pair(5, &end.hex());
        self.groups(&groups);
    }

    fn mline_groups(&self, m: &MLine) -> Vec<RawGroup> {
        let style = self.d.tables.mline_styles.get(m.style);
        let mut out = vec![
            g(100, "AcDbMline"),
            g(
                2,
                style.map_or_else(|| "STANDARD".to_string(), |s| s.name.clone()),
            ),
            gh(340, m.style),
            gr(40, m.scale),
            gi(70, i64::from(m.justification)),
            gi(71, i64::from(m.flags)),
            gi(72, m.vertices.len() as i64),
            gi(
                73,
                m.vertices.first().map_or(0, |v| v.elements.len()) as i64,
            ),
        ];
        gp(&mut out, 10, m.start);
        out.extend([gr(210, 0.0), gr(220, 0.0), gr(230, 1.0)]);
        for v in &m.vertices {
            gp(&mut out, 11, v.at);
            gp(&mut out, 12, v.direction);
            gp(&mut out, 13, v.miter);
            for e in &v.elements {
                out.push(gi(74, e.params.len() as i64));
                out.extend(e.params.iter().map(|p| gr(41, *p)));
                out.push(gi(75, e.fill.len() as i64));
                out.extend(e.fill.iter().map(|p| gr(42, *p)));
            }
        }
        out
    }

    /// A sheet's model space viewport over a paper space's `VIEWPORT`, in
    /// the drawing's unit.
    pub(super) fn set_viewport(&self, vp: &mut Viewport, v: &ViewportOut) {
        let s = self.paper_scale;
        vp.center = [v.center[0] * s, v.center[1] * s];
        vp.width = v.width * s;
        vp.height = v.height * s;
        vp.view_height = v.view_height;
        vp.twist = v.twist.radians();
        if !v.twist.is_none() {
            // Its view center is from the model space's origin
            // (mitcad#6837).
            vp.view_target = [0.0, 0.0, 0.0];
        }
        // From its view target: any change of the target goes before this
        // (mitcad#6841).
        crate::dxf::show_middle(vp, v.view_center);
        vp.frozen_layers = v.frozen_layers.clone();
        if let Some(set) = &v.ucs {
            vp.extra.retain(|x| !VIEWPORT_UCS_CODES.contains(&x.0));
            let (x, y) = (set.ucs.x_axis(), set.ucs.y_axis());
            let o = set.ucs.origin;
            vp.extra.extend([
                gr(110, o[0]),
                gr(120, o[1]),
                gr(130, 0.0),
                gr(111, x[0]),
                gr(121, x[1]),
                gr(131, 0.0),
                gr(112, y[0]),
                gr(122, y[1]),
                gr(132, 0.0),
                gi(79, 0),
                gr(146, 0.0),
            ]);
            if let Some(named) = self
                .d
                .tables
                .ucss
                .by_name(&set.name)
                .filter(|_| !set.name.is_empty())
            {
                vp.extra.push(gh(345, named.handle));
            }
        }
    }

    /// A new `VIEWPORT` for a sheet's model space viewport.
    pub(super) fn new_viewport(&mut self, v: &ViewportOut, id: u32) -> Entity {
        // Its layer given (mitcad#5813: a frame hidden on the sheet), else 0.
        let layer = v.layer.unwrap_or_else(|| {
            self.d
                .tables
                .layers
                .by_name("0")
                .map_or(Handle::NONE, |l| l.handle)
        });
        let mut vp = Viewport {
            center: [0.0, 0.0],
            width: 0.0,
            height: 0.0,
            id,
            status: i16::try_from(id).unwrap_or(i16::MAX),
            view_center: [0.0, 0.0],
            view_height: 0.0,
            twist: 0.0,
            view_direction: [0.0, 0.0, 1.0],
            view_target: [0.0, 0.0, 0.0],
            flags: 0,
            frozen_layers: Vec::new(),
            clip: None,
            extra: Vec::new(),
        };
        self.set_viewport(&mut vp, v);
        let handle = self.handle();
        Entity::new(
            handle,
            Common::on(layer),
            EntityKind::Viewport(Box::new(vp)),
        )
    }

    /// Writes a new `VIEWPORT` for a sheet's model space viewport; a round
    /// one (mitcad#6960) after the `CIRCLE` that clips it, which names it
    /// as its reactor.
    pub(super) fn write_new_viewport(&mut self, v: &ViewportOut, id: u32, owner: Handle) {
        let mut e = self.new_viewport(v, id);
        if v.round
            && let EntityKind::Viewport(vp) = &mut e.kind
        {
            let clip = self.handle();
            vp.clip = Some(clip);
            vp.flags |= VIEWPORT_CLIPPED;
            let circle = Circle {
                center: vp.center,
                radius: vp.width / 2.0,
            };
            let mut common = Common::on(e.common.layer);
            common.attached.reactors = vec![e.handle];
            let outline = Entity::new(clip, common, EntityKind::Circle(circle));
            self.entity(&outline, owner, true);
        }
        self.entity(&e, owner, true);
    }
}

/// A `VIEWPORT`'s groups: its fields, then the others as the file had
/// them.
fn viewport_groups(vp: &Viewport) -> Vec<RawGroup> {
    let mut out = vec![g(100, "AcDbViewport")];
    gp(&mut out, 10, vp.center);
    out.push(gr(40, vp.width));
    out.push(gr(41, vp.height));
    out.push(gi(68, i64::from(vp.status)));
    out.push(gi(69, i64::from(vp.id)));
    gp2(&mut out, 12, vp.view_center);
    for (code, v) in [(16, vp.view_direction), (17, vp.view_target)] {
        out.push(gr(code, v[0]));
        out.push(gr(code + 10, v[1]));
        out.push(gr(code + 20, v[2]));
    }
    out.push(gr(45, vp.view_height));
    out.push(ga(51, vp.twist));
    out.push(gi(90, i64::from(vp.flags)));
    for h in &vp.frozen_layers {
        out.push(gh(331, *h));
    }
    if let Some(clip) = vp.clip {
        out.push(gh(340, clip));
    }
    out.extend(vp.extra.iter().cloned());
    out
}

fn image_groups(img: &Image) -> Vec<RawGroup> {
    let mut out = vec![g(100, "AcDbRasterImage"), gi(90, 0)];
    gp(&mut out, 10, img.at);
    gp(&mut out, 11, img.u);
    gp(&mut out, 12, img.v);
    out.push(gr(13, img.size[0]));
    out.push(gr(23, img.size[1]));
    out.push(gh(340, img.definition));
    out.push(gi(70, i64::from(img.display)));
    out.push(gi(280, i64::from(img.clipping)));
    out.push(gi(281, i64::from(img.brightness)));
    out.push(gi(282, i64::from(img.contrast)));
    out.push(gi(283, i64::from(img.fade)));
    if !img.reactor.is_none() {
        out.push(gh(360, img.reactor));
    }
    out.push(gi(71, i64::from(img.clip_type)));
    out.push(gi(91, img.clip.len() as i64));
    for p in &img.clip {
        gp2(&mut out, 14, *p);
    }
    if img.clip_inverted {
        out.push(gi(290, 1));
    }
    out
}

/// A PDF underlay's groups (mitcad#5219): its definition, place, scales,
/// turn, flags, contrast, fade and clip boundary in its own coordinates.
fn underlay_groups(u: &PdfUnderlay) -> Vec<RawGroup> {
    let mut out = vec![g(100, "AcDbUnderlayReference"), gh(340, u.definition)];
    gp(&mut out, 10, u.at);
    out.push(gr(41, u.scale[0]));
    out.push(gr(42, u.scale[1]));
    out.push(gr(43, 1.0));
    out.push(ga(50, u.rotation));
    out.push(gr(210, 0.0));
    out.push(gr(220, 0.0));
    out.push(gr(230, 1.0));
    out.push(gi(280, i64::from(u.flags)));
    out.push(gi(281, i64::from(u.contrast.clamp(20, 100))));
    out.push(gi(282, i64::from(u.fade.min(80))));
    for p in &u.clip {
        gp2(&mut out, 11, *p);
    }
    out
}

/// A wipeout's groups: an image of one pixel over its frame (its
/// boundary's box unless it keeps a turned or larger one), clipped to the
/// boundary (pixel coordinates, y down, centred) when its clip is on
/// (mitcad#5316).
pub(crate) fn wipeout_groups(w: &Wipeout) -> Vec<RawGroup> {
    let mut frame = w.frame();
    if frame.local(frame.at).is_none() {
        frame = Wipeout::box_frame(&w.boundary);
    }
    let mut out = vec![g(100, "AcDbRasterImage"), gi(90, 0)];
    gp(&mut out, 10, frame.at);
    gp(&mut out, 11, frame.u);
    gp(&mut out, 12, frame.v);
    out.push(gr(13, 1.0));
    out.push(gr(23, 1.0));
    out.push(g(340, "0"));
    out.push(gi(70, 7));
    out.push(gi(280, i64::from(w.clipping)));
    out.push(gi(281, 50));
    out.push(gi(282, 50));
    out.push(gi(283, 0));
    out.push(gi(71, 2));
    let mut points: Vec<[f64; 2]> = w
        .boundary
        .iter()
        .map(|p| {
            let l = frame.local(*p).unwrap_or([0.5, 0.5]);
            [l[0] - 0.5, 0.5 - l[1]]
        })
        .collect();
    if let Some(first) = points.first().copied() {
        points.push(first);
    }
    out.push(gi(91, points.len() as i64));
    for p in points {
        gp2(&mut out, 14, p);
    }
    out.push(g(100, "AcDbWipeout"));
    out
}

/// The polyline written as a 2D `POLYLINE` (mitcad#5221): a fitted one,
/// or one whose vertices have tangents; None for another entity.
fn heavy(kind: &EntityKind) -> Option<&Polyline> {
    match kind {
        EntityKind::Polyline(p) if p.curve.is_some() => Some(p),
        _ => None,
    }
}
