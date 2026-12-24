// SPDX-License-Identifier: MIT
//! The OBJECTS section (mitcad#4748): the root dictionary first (the
//! file's, or one made), the objects the file brought as they were (a
//! dictionary with the entries MitCad added or removed, a renamed
//! layout, a representation's context data with its place), then the
//! objects MitCad keeps as tables (groups, image definitions, multiline,
//! multileader and table styles, under their dictionaries) and those the
//! writer made (layouts, scales, context data, dictionaries). A layout
//! carries its sheet's size as its paper and limits (mitcad#5032): a new
//! one's, a file's layout's written over its own only when the sheet's
//! size was changed.

use std::collections::{HashMap, HashSet};

use super::tables::color_index;
use super::{Made, PaperOut, W, dict_entries, dxf_value_text, first, g, ga, gh, gi, gr};
use crate::dxf::read::layout_tab;
use crate::entity::EntityKind;
use crate::entity::LinetypeRef;
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};

/// The PDF underlays of a definition in every space and block
/// (mitcad#5219).
fn underlays_of(d: &crate::space::Drafting, def: Handle) -> Vec<Handle> {
    let spaces = std::iter::once(&d.model).chain(d.papers.values());
    let blocks = d.tables.blocks.iter().map(|b| &b.entities);
    let mut out = Vec::new();
    for store in spaces.chain(blocks) {
        for e in store.iter() {
            if let EntityKind::PdfUnderlay(u) = &e.kind
                && u.definition == def
            {
                out.push(e.handle);
            }
        }
    }
    out
}

fn is_dictionary(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("DICTIONARY") || kind.eq_ignore_ascii_case("ACDBDICTIONARYWDFLT")
}

impl W<'_> {
    /// The root dictionary and its named dictionaries; the layouts'
    /// `LAYOUT` objects; the dictionaries the tables need.
    pub(super) fn plan_dictionaries(&mut self) {
        let d = self.d;
        let root = self.objects.iter().find(|o| {
            is_dictionary(&o.kind) && first(&o.groups, 330).is_some_and(|v| v.trim() == "0")
        });
        match root {
            Some(r) => {
                self.root = r.handle;
                self.root_raw = true;
                self.named = dict_entries(&r.groups)
                    .into_iter()
                    .map(|(n, h)| (n.trim().to_string(), h, false))
                    .collect();
            }
            None => self.root = self.handle(),
        }
        self.named_dict("ACAD_GROUP");
        let t = &d.tables;
        if !t.mline_styles.is_empty() {
            self.named_dict("ACAD_MLINESTYLE");
        }
        if !t.mleader_styles.is_empty() {
            self.named_dict("ACAD_MLEADERSTYLE");
        }
        if !t.table_styles.is_empty() {
            self.named_dict("ACAD_TABLESTYLE");
        }
        if !t.image_defs.is_empty() {
            self.named_dict("ACAD_IMAGE_DICT");
        }
        // The PDF underlays' definitions (mitcad#5219), in the versions
        // that have them (R2010 on).
        if !t.pdf_defs.is_empty() && self.version.as_str() >= "AC1024" {
            self.named_dict("ACAD_PDFDEFINITIONS");
        }
        self.plan_images();
        let layout_dict = self.named_dict("ACAD_LAYOUT");
        let scale = self.paper_scale;
        if self.model_block.is_some() {
            let layout = self.model_layout;
            let record = self.model_record;
            self.made.push(Made {
                kind: "LAYOUT".to_string(),
                handle: layout,
                groups: layout_groups(layout_dict, "Model", 0, record, None, scale),
            });
            self.dict_adds
                .entry(layout_dict)
                .or_default()
                .push(("Model".to_string(), layout));
        }
        let layouts = self.layouts.clone();
        for l in layouts {
            // The sheet's plot settings, where it has its own (mitcad#5225).
            let plot = d.tables.plot_settings.get(&l.key);
            if let Some(s) = plot.filter(|_| !l.layout.is_none()) {
                self.layout_plots.insert(l.layout, s.clone());
            }
            if l.raw {
                if l.named && !l.layout.is_none() {
                    self.layout_names.insert(l.layout, l.name.clone());
                }
                if let Some(paper) = l.paper.as_ref().filter(|_| !l.layout.is_none()) {
                    self.layout_papers.insert(l.layout, paper.clone());
                }
                // Its place among the sheets as its tab, where that
                // changes it (mitcad#5105).
                let retab = l.tab > 0
                    && self.objects.iter().any(|o| {
                        o.handle == l.layout && layout_tab(o).is_some_and(|t| t != l.tab as i64)
                    });
                if retab {
                    self.layout_tabs.insert(l.layout, l.tab);
                }
                continue;
            }
            let mut groups = layout_groups(
                layout_dict,
                &l.name,
                l.tab,
                l.record,
                l.paper.as_ref(),
                scale,
            );
            if let Some(s) = plot {
                set_layout_plot(&mut groups, s);
            }
            self.made.push(Made {
                kind: "LAYOUT".to_string(),
                handle: l.layout,
                groups,
            });
            self.dict_adds
                .entry(layout_dict)
                .or_default()
                .push((l.name.clone(), l.layout));
        }
        self.plan_plot_styles();
        self.plan_variables();
    }

    /// The images' objects a file needs that MitCad makes (mitcad#5219): a
    /// reactor (`IMAGEDEF_REACTOR`) for each image without one of the
    /// file, and the raster variables (`RASTERVARIABLES` under
    /// `ACAD_IMAGE_VARS`, the frame setting `IMAGEFRAME`) when the drawing
    /// has images or a frame setting of its own and the file had none.
    fn plan_images(&mut self) {
        let d = self.d;
        let kept: HashSet<Handle> = self
            .objects
            .iter()
            .filter(|o| o.kind.eq_ignore_ascii_case("IMAGEDEF_REACTOR"))
            .map(|o| o.handle)
            .collect();
        let mut images: Vec<(Handle, Handle, Handle)> = Vec::new();
        // A version before R2010 has no PDF underlays: they are left out
        // with their definitions (an underlay without one is invalid).
        let pdf_written = self.version.as_str() >= "AC1024";
        let spaces = std::iter::once(&d.model).chain(d.papers.values());
        let blocks = d.tables.blocks.iter().map(|b| &b.entities);
        for store in spaces.chain(blocks) {
            for e in store.iter() {
                match &e.kind {
                    EntityKind::Image(i) => images.push((e.handle, i.reactor, i.definition)),
                    EntityKind::PdfUnderlay(_) if !pdf_written => {
                        self.dropped.insert(e.handle);
                    }
                    _ => {}
                }
            }
        }
        for (image, reactor, def) in images {
            if !reactor.is_none() && kept.contains(&reactor) {
                continue;
            }
            if !d.tables.image_defs.contains(def) {
                continue;
            }
            let h = self.handle();
            self.image_reactors.insert(image, (h, def));
        }
        let frame = d.header.image_frame;
        let has_vars = self
            .objects
            .iter()
            .any(|o| o.kind.eq_ignore_ascii_case("RASTERVARIABLES"));
        let needed = !d.tables.image_defs.is_empty() || frame != 1;
        if has_vars || !needed || self.named_handle("ACAD_IMAGE_VARS").is_some() {
            return;
        }
        let h = self.handle();
        let root = self.root;
        self.named.push(("ACAD_IMAGE_VARS".to_string(), h, false));
        if self.root_raw {
            self.dict_adds
                .entry(root)
                .or_default()
                .push(("ACAD_IMAGE_VARS".to_string(), h));
        }
        // The images' unit: 0 none, 1 mm, 2 cm, 3 m, 5 inch, 6 foot.
        let units = match d.header.units.mm_per_unit() {
            Some(1.0) => 1,
            Some(10.0) => 2,
            Some(1000.0) => 3,
            Some(25.4) => 5,
            Some(304.8) => 6,
            _ => 0,
        };
        self.made.push(Made {
            kind: "RASTERVARIABLES".to_string(),
            handle: h,
            groups: vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, root),
                g(102, "}"),
                gh(330, root),
                g(100, "AcDbRasterVariables"),
                gi(90, 0),
                gi(70, i64::from(frame.min(2))),
                gi(71, 1),
                gi(72, units),
            ],
        });
        self.kinds.insert("RASTERVARIABLES".to_string());
    }

    /// The header's annotation scale and model space line type scaling as
    /// the variable dictionary's `CANNOSCALE` and `MSLTSCALE`
    /// (`ACAD_VARIABLEDICTIONARY`, `DICTIONARYVAR`), where a strict reader
    /// reads them; it reports them as unknown in the header (mitcad#5033).
    /// A file's object of the name is written with the value now, one is
    /// made for each the file lacks.
    fn plan_variables(&mut self) {
        let d = self.d;
        let header = &d.header;
        let vars = [
            ("CANNOSCALE", header.cannoscale.clone()),
            (
                "MSLTSCALE",
                if header.msltscale { "1" } else { "0" }.to_string(),
            ),
        ];
        let dict = self.named_dict("ACAD_VARIABLEDICTIONARY");
        let entries = self
            .objects
            .iter()
            .find(|o| o.handle == dict)
            .map(|o| dict_entries(&o.groups))
            .unwrap_or_default();
        for (name, value) in vars {
            let kept = entries
                .iter()
                .find(|(n, _)| n.trim().eq_ignore_ascii_case(name))
                .map(|(_, h)| *h)
                .filter(|h| {
                    self.objects
                        .iter()
                        .any(|o| o.handle == *h && o.kind.eq_ignore_ascii_case("DICTIONARYVAR"))
                });
            if let Some(h) = kept {
                self.var_values.insert(h, value);
                continue;
            }
            let h = self.handle();
            self.made.push(Made {
                kind: "DICTIONARYVAR".to_string(),
                handle: h,
                groups: vec![
                    g(102, "{ACAD_REACTORS"),
                    gh(330, dict),
                    g(102, "}"),
                    gh(330, dict),
                    g(100, "DictionaryVariables"),
                    gi(280, 0),
                    g(1, value),
                ],
            });
            self.kinds.insert("DICTIONARYVAR".to_string());
            self.dict_adds
                .entry(dict)
                .or_default()
                .push((name.to_string(), h));
        }
    }

    /// The plot style name dictionary (`ACAD_PLOTSTYLENAME`) and its
    /// default, which each layer names with DXF 390: a strict reader
    /// refuses a layer without one (mitcad#5033, as mitcad#2315's flat
    /// patterns). The file's default is kept; without the dictionary, one
    /// with a default is made with its one entry `Normal`, a placeholder.
    fn plan_plot_styles(&mut self) {
        if let Some(dict) = self.named_handle("ACAD_PLOTSTYLENAME") {
            // The file's: its default, else its first entry.
            if let Some(o) = self.objects.iter().find(|o| o.handle == dict) {
                self.plot_style = first(&o.groups, 340)
                    .and_then(Handle::parse_hex)
                    .or_else(|| dict_entries(&o.groups).first().map(|(_, h)| *h))
                    .unwrap_or(Handle::NONE);
            }
            // Their classes, where the file's (or MitCad's names,
            // mitcad#5225) have none.
            self.kinds.insert("ACDBDICTIONARYWDFLT".to_string());
            self.kinds.insert("ACDBPLACEHOLDER".to_string());
            return;
        }
        let root = self.root;
        let dict = self.handle();
        let normal = self.handle();
        // Named by the root, written below as a dictionary with a default.
        self.named
            .push(("ACAD_PLOTSTYLENAME".to_string(), dict, false));
        if self.root_raw {
            self.dict_adds
                .entry(root)
                .or_default()
                .push(("ACAD_PLOTSTYLENAME".to_string(), dict));
        }
        self.made.push(Made {
            kind: "ACDBDICTIONARYWDFLT".to_string(),
            handle: dict,
            groups: vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, root),
                g(102, "}"),
                gh(330, root),
                g(100, "AcDbDictionary"),
                gi(281, 1),
                g(3, "Normal"),
                gh(350, normal),
                g(100, "AcDbDictionaryWithDefault"),
                gh(340, normal),
            ],
        });
        self.made.push(Made {
            kind: "ACDBPLACEHOLDER".to_string(),
            handle: normal,
            groups: vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, dict),
                g(102, "}"),
                gh(330, dict),
            ],
        });
        self.kinds.insert("ACDBDICTIONARYWDFLT".to_string());
        self.kinds.insert("ACDBPLACEHOLDER".to_string());
        self.plot_style = normal;
    }

    /// The root's dictionary of a name: the file's, or one made.
    pub(super) fn named_dict(&mut self, name: &str) -> Handle {
        if let Some((_, h, _)) = self
            .named
            .iter()
            .find(|(n, _, _)| n.eq_ignore_ascii_case(name))
        {
            return *h;
        }
        let h = self.handle();
        self.named.push((name.to_string(), h, true));
        if self.root_raw {
            let root = self.root;
            self.dict_adds
                .entry(root)
                .or_default()
                .push((name.to_string(), h));
        }
        h
    }

    /// The handle of a named dictionary when there is one.
    fn named_handle(&self, name: &str) -> Option<Handle> {
        self.named
            .iter()
            .find(|(n, _, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, h, _)| *h)
    }

    pub(super) fn objects_section(&mut self) -> String {
        let d = self.d;
        let t = &d.tables;
        self.section("OBJECTS");
        // The managed dictionaries' entries, from the tables.
        let mut managed: HashMap<Handle, Vec<(String, Handle)>> = HashMap::new();
        if let Some(h) = self.named_handle("ACAD_GROUP") {
            let mut n = 0;
            let entries = t
                .groups
                .iter()
                .map(|group| {
                    let name = if group.name.is_empty() {
                        n += 1;
                        format!("*A{n}")
                    } else {
                        group.name.clone()
                    };
                    (name, group.handle)
                })
                .collect();
            managed.insert(h, entries);
        }
        let mut by_name = |name: &str, entries: Vec<(String, Handle)>| {
            if let Some(h) = self.named_handle(name) {
                managed.insert(h, entries);
            }
        };
        by_name(
            "ACAD_MLINESTYLE",
            t.mline_styles
                .iter()
                .map(|s| (s.name.clone(), s.handle))
                .collect(),
        );
        by_name(
            "ACAD_MLEADERSTYLE",
            t.mleader_styles
                .iter()
                .map(|s| (s.name.clone(), s.handle))
                .collect(),
        );
        by_name(
            "ACAD_TABLESTYLE",
            t.table_styles
                .iter()
                .map(|s| (s.name.clone(), s.handle))
                .collect(),
        );
        by_name(
            "ACAD_IMAGE_DICT",
            t.image_defs
                .iter()
                .map(|s| (s.name.clone(), s.handle))
                .collect(),
        );
        // The PDF underlays' definitions (mitcad#5219): none in a version
        // before R2010.
        let pdf_written = self.version.as_str() >= "AC1024";
        by_name(
            "ACAD_PDFDEFINITIONS",
            if pdf_written {
                t.pdf_defs
                    .iter()
                    .map(|s| (s.name.clone(), s.handle))
                    .collect()
            } else {
                Vec::new()
            },
        );
        // The root first.
        let root = self.root;
        let root_raw = self.objects.iter().find(|o| o.handle == root).copied();
        match root_raw {
            Some(o) => self.raw_dictionary(o, &managed),
            None => {
                let mut groups = vec![g(330, "0"), g(100, "AcDbDictionary"), gi(281, 1)];
                for (name, h, _) in &self.named {
                    groups.push(g(3, name.clone()));
                    groups.push(gh(350, *h));
                }
                self.pair(0, "DICTIONARY");
                self.pair(5, &root.hex());
                self.groups(&groups);
            }
        }
        // The named dictionaries made here.
        let made_named: Vec<(String, Handle)> = self
            .named
            .iter()
            .filter(|(_, _, made)| *made)
            .map(|(n, h, _)| (n.clone(), *h))
            .collect();
        for (_, h) in &made_named {
            let mut groups = super::annotative::dictionary(root);
            let entries = managed
                .get(h)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .chain(self.dict_adds.get(h).cloned().unwrap_or_default());
            for (name, target) in entries {
                groups.push(g(3, name));
                groups.push(gh(350, target));
            }
            self.pair(0, "DICTIONARY");
            self.pair(5, &h.hex());
            self.groups(&groups);
        }
        // The file's objects.
        let objects: Vec<&RawObject> = self.objects.clone();
        for o in objects {
            if o.handle == root || self.dropped.contains(&o.handle) {
                continue;
            }
            if is_dictionary(&o.kind) {
                self.raw_dictionary(o, &managed);
            } else if self.layout_names.contains_key(&o.handle)
                || self.layout_papers.contains_key(&o.handle)
                || self.layout_tabs.contains_key(&o.handle)
                || self.layout_plots.contains_key(&o.handle)
            {
                let mut o = o.clone();
                if let Some(name) = self.layout_names.get(&o.handle) {
                    rename_layout(&mut o.groups, name);
                }
                if let Some(tab) = self.layout_tabs.get(&o.handle) {
                    set_layout_tab(&mut o.groups, *tab);
                }
                if let Some(paper) = self.layout_papers.get(&o.handle) {
                    set_layout_paper(&mut o.groups, paper, self.paper_scale);
                }
                if let Some(s) = self.layout_plots.get(&o.handle) {
                    set_layout_plot(&mut o.groups, s);
                }
                self.raw(&o);
            } else if o.kind.eq_ignore_ascii_case("RASTERVARIABLES") {
                // The images' frame setting now (mitcad#5219).
                let mut o = o.clone();
                let frame = i64::from(d.header.image_frame.min(2)).to_string();
                match o.groups.iter_mut().find(|x| x.0 == 70) {
                    Some(x) => x.1 = frame,
                    None => o.groups.push(g(70, frame)),
                }
                self.kept_object(&o);
            } else if super::orphans::is_draw_order(&o.kind) {
                let o = self.draw_order(o);
                self.kept_object(&o);
            } else if let Some(value) = self.var_values.get(&o.handle) {
                // A variable of the header (mitcad#5033): its value now.
                let mut o = o.clone();
                match o.groups.iter_mut().find(|x| x.0 == 1) {
                    Some(x) => x.1 = value.clone(),
                    None => o.groups.push(g(1, value.clone())),
                }
                self.raw(&o);
            } else if let Some(groups) = self.patched_context(o) {
                self.raw(&RawObject {
                    kind: o.kind.clone(),
                    handle: o.handle,
                    groups,
                });
            } else {
                // As it is, or as a proxy object without its kind's
                // subclass groups (mitcad#5165).
                self.kept_object(o);
            }
        }
        // The tables' objects.
        for group in t.groups.iter() {
            let mut groups = vec![
                g(100, "AcDbGroup"),
                g(300, group.description.clone()),
                gi(70, i64::from(group.unnamed)),
                gi(71, i64::from(group.selectable)),
            ];
            groups.extend(group.entities.iter().map(|h| gh(340, *h)));
            let o = self.named_handle("ACAD_GROUP").unwrap_or(Handle::NONE);
            self.object("GROUP", group.handle, &group.attached, o, &groups);
        }
        for def in t.image_defs.iter() {
            let groups = vec![
                g(100, "AcDbRasterImageDef"),
                gi(90, 0),
                g(1, def.path.clone()),
                gr(10, def.pixels[0]),
                gr(20, def.pixels[1]),
                gr(11, def.pixel_size[0]),
                gr(21, def.pixel_size[1]),
                gi(280, i64::from(def.loaded)),
                gi(281, i64::from(def.resolution_units)),
            ];
            let o = self.named_handle("ACAD_IMAGE_DICT").unwrap_or(Handle::NONE);
            self.kinds.insert("IMAGEDEF".to_string());
            // The reactors made for its images (mitcad#5219) after the
            // file's, its dictionary first when the file named none.
            let mut made: Vec<(Handle, Handle)> = self
                .image_reactors
                .iter()
                .filter(|(_, (_, d))| *d == def.handle)
                .map(|(image, (reactor, _))| (*reactor, *image))
                .collect();
            made.sort();
            let mut attached = def.attached.clone();
            if !made.is_empty() && attached.reactors.is_empty() {
                attached.reactors.push(o);
            }
            attached.reactors.extend(made.iter().map(|(r, _)| *r));
            self.object("IMAGEDEF", def.handle, &attached, o, &groups);
        }
        // The images' reactors made here (mitcad#5219), each owned by its
        // image.
        let mut reactors: Vec<(Handle, Handle)> = self
            .image_reactors
            .iter()
            .map(|(image, (reactor, _))| (*reactor, *image))
            .collect();
        reactors.sort();
        for (reactor, image) in reactors {
            self.kinds.insert("IMAGEDEF_REACTOR".to_string());
            self.pair(0, "IMAGEDEF_REACTOR");
            self.pair(5, &reactor.hex());
            self.pair(330, &image.hex());
            self.groups(&[
                g(100, "AcDbRasterImageDefReactor"),
                gi(90, 2),
                gh(330, image),
            ]);
        }
        // The PDF underlays' definitions (mitcad#5219, R2010 on): the
        // file and page, their dictionary and underlays as reactors.
        if pdf_written {
            for def in t.pdf_defs.iter() {
                let o = self
                    .named_handle("ACAD_PDFDEFINITIONS")
                    .unwrap_or(Handle::NONE);
                let mut attached = def.attached.clone();
                if attached.reactors.is_empty() {
                    attached.reactors.push(o);
                    attached.reactors.extend(underlays_of(d, def.handle));
                }
                let groups = vec![
                    g(100, "AcDbUnderlayDefinition"),
                    g(1, def.path.clone()),
                    g(2, def.page.clone()),
                ];
                self.kinds.insert("PDFDEFINITION".to_string());
                self.object("PDFDEFINITION", def.handle, &attached, o, &groups);
            }
        }
        for s in t.mline_styles.iter() {
            let mut groups = vec![
                g(100, "AcDbMlineStyle"),
                g(2, s.name.clone()),
                gi(70, i64::from(s.flags)),
                g(3, s.description.clone()),
                gi(62, color_index(s.fill_color)),
                ga(51, s.start_angle),
                ga(52, s.end_angle),
                gi(71, s.elements.len() as i64),
            ];
            for e in &s.elements {
                groups.push(gr(49, e.offset));
                groups.push(gi(62, color_index(e.color)));
                let linetype = match e.linetype {
                    LinetypeRef::ByLayer => "BYLAYER".to_string(),
                    LinetypeRef::ByBlock => "BYBLOCK".to_string(),
                    LinetypeRef::Handle(h) => t
                        .linetypes
                        .get(h)
                        .map_or_else(|| "BYLAYER".to_string(), |l| l.name.clone()),
                };
                groups.push(g(6, linetype));
            }
            let o = self.named_handle("ACAD_MLINESTYLE").unwrap_or(Handle::NONE);
            self.object("MLINESTYLE", s.handle, &s.attached, o, &groups);
        }
        for s in t.mleader_styles.iter() {
            let mut groups = vec![
                g(100, "AcDbMLeaderStyle"),
                g(3, s.description.clone()),
                gi(170, i64::from(s.content_type)),
                gi(173, i64::from(s.leader_type)),
                gi(290, i64::from(s.landing)),
                gr(42, s.landing_gap),
                gi(291, i64::from(s.dogleg)),
                gr(43, s.dogleg_length),
            ];
            if let Some(h) = s.arrow {
                groups.push(gh(341, h));
            }
            groups.push(gr(44, s.arrow_size));
            if let Some(h) = s.text_style {
                groups.push(gh(342, h));
            }
            groups.push(gr(45, s.text_height));
            if let Some(h) = s.block {
                groups.push(gh(343, h));
            }
            groups.push(gr(142, s.scale));
            for (code, value) in &s.extra {
                groups.push(g(i32::from(*code), dxf_value_text(value)));
            }
            let o = self
                .named_handle("ACAD_MLEADERSTYLE")
                .unwrap_or(Handle::NONE);
            self.kinds.insert("MLEADERSTYLE".to_string());
            self.object("MLEADERSTYLE", s.handle, &s.attached, o, &groups);
        }
        for s in t.table_styles.iter() {
            let mut groups = vec![
                g(100, "AcDbTableStyle"),
                g(3, s.description.clone()),
                gi(70, i64::from(s.flow)),
                gi(71, i64::from(s.flags)),
                gr(40, s.horizontal_margin),
                gr(41, s.vertical_margin),
                gi(280, i64::from(s.no_title)),
                gi(281, i64::from(s.no_header)),
            ];
            for (code, value) in &s.extra {
                groups.push(g(i32::from(*code), dxf_value_text(value)));
            }
            for c in &s.cells {
                let style = t
                    .text_styles
                    .get(c.text_style)
                    .map_or_else(|| "Standard".to_string(), |st| st.name.clone());
                groups.extend([
                    g(7, style),
                    gr(140, c.text_height),
                    gi(170, i64::from(c.alignment)),
                    gi(62, color_index(c.text_color)),
                    gi(63, color_index(c.fill_color)),
                    gi(283, i64::from(c.filled)),
                ]);
            }
            let o = self.named_handle("ACAD_TABLESTYLE").unwrap_or(Handle::NONE);
            self.kinds.insert("TABLESTYLE".to_string());
            self.object("TABLESTYLE", s.handle, &s.attached, o, &groups);
        }
        // What the writer made.
        let made = std::mem::take(&mut self.made);
        for m in &made {
            if m.kind == "DICTIONARY" {
                let mut groups = m.groups.clone();
                for (name, target) in self.dict_adds.get(&m.handle).cloned().unwrap_or_default() {
                    groups.push(g(3, name));
                    groups.push(gh(350, target));
                }
                self.pair(0, &m.kind);
                self.pair(5, &m.handle.hex());
                self.groups(&groups);
            } else {
                self.pair(0, &m.kind);
                self.pair(5, &m.handle.hex());
                self.groups(&m.groups);
            }
        }
        self.end_section();
        self.take()
    }

    /// An object MitCad keeps as a table entry: its kind, handle, other
    /// applications' groups, owner, groups and extended data.
    fn object(
        &mut self,
        kind: &str,
        handle: Handle,
        attached: &crate::raw::Attached,
        owner: Handle,
        groups: &[RawGroup],
    ) {
        self.pair(0, kind);
        self.pair(5, &handle.hex());
        self.attached_head(attached, None);
        self.pair(330, &owner.hex());
        self.groups(groups);
        self.xdata(&attached.xdata);
    }

    /// A dictionary of the file: as it was, or with its entries changed (a
    /// managed one's from the tables, those of objects left out removed,
    /// renamed layouts, entries added).
    fn raw_dictionary(&mut self, o: &RawObject, managed: &HashMap<Handle, Vec<(String, Handle)>>) {
        let adds = self.dict_adds.get(&o.handle).cloned().unwrap_or_default();
        let entries = dict_entries(&o.groups);
        let rebuilt = managed.get(&o.handle);
        let changed = rebuilt.is_some()
            || !adds.is_empty()
            || entries
                .iter()
                .any(|(_, h)| self.dropped.contains(h) || self.layout_names.contains_key(h));
        if !changed {
            self.raw(o);
            return;
        }
        let code = o
            .groups
            .iter()
            .find(|x| x.0 == 350 || x.0 == 360)
            .map_or(350, |x| x.0);
        let mut groups: Vec<RawGroup> = o
            .groups
            .iter()
            .filter(|x| !matches!(x.0, 3 | 350 | 360))
            .cloned()
            .collect();
        // Where the entries go: before extended data.
        let at = groups
            .iter()
            .position(|x| x.0 >= 1000)
            .unwrap_or(groups.len());
        let mut out: Vec<(String, Handle)> = Vec::new();
        match rebuilt {
            Some(rebuilt) => {
                out.extend(rebuilt.iter().cloned());
                // The file's entries of raw objects still written.
                for (n, h) in &entries {
                    let modelled = rebuilt.iter().any(|(_, r)| r == h);
                    let raw = self.objects.iter().any(|r| r.handle == *h);
                    if !modelled && raw && !self.dropped.contains(h) {
                        out.push((n.clone(), *h));
                    }
                }
            }
            None => {
                for (n, h) in entries {
                    if self.dropped.contains(&h) {
                        continue;
                    }
                    let name = self.layout_names.get(&h).cloned().unwrap_or(n);
                    out.push((name, h));
                }
            }
        }
        out.extend(adds);
        let mut tail: Vec<RawGroup> = groups.split_off(at);
        for (name, h) in out {
            groups.push(g(3, name));
            groups.push(gh(code, h));
        }
        groups.append(&mut tail);
        self.raw(&RawObject {
            kind: o.kind.clone(),
            handle: o.handle,
            groups,
        });
    }
}

/// A layout's name set: group 1 after its `AcDbLayout` marker.
fn rename_layout(groups: &mut [RawGroup], name: &str) {
    let Some(at) = groups
        .iter()
        .position(|x| x.0 == 100 && x.1.trim() == "AcDbLayout")
    else {
        return;
    };
    if let Some(x) = groups[at + 1..].iter_mut().find(|x| x.0 == 1) {
        x.1 = name.to_string();
    }
}

/// A layout's tab order set (DXF 71 after its `AcDbLayout` marker), or
/// added after its flags (70) or name (1) where it has none (mitcad#5105).
fn set_layout_tab(groups: &mut Vec<RawGroup>, tab: usize) {
    let Some(at) = groups
        .iter()
        .position(|x| x.0 == 100 && x.1.trim() == "AcDbLayout")
    else {
        return;
    };
    let value = tab.to_string();
    if let Some(x) = groups[at + 1..].iter_mut().find(|x| x.0 == 71) {
        x.1 = value;
        return;
    }
    let after = [70, 1]
        .iter()
        .find_map(|code| groups[at + 1..].iter().position(|x| x.0 == *code))
        .map_or(at + 1, |i| at + 2 + i);
    groups.insert(after, RawGroup(71, value));
}

/// The paper of a layout without a sheet's size: A3 landscape, mm.
const NEW_PAPER: [f64; 2] = [420.0, 297.0];

/// A paper's name in the lists of papers (DXF 4) for a standard size lying
/// so, width by height (`ISO_A2_(594.00_x_420.00_MM)`,
/// `ANSI_B_(17.00_x_11.00_Inches)`); empty for a size of its own.
fn paper_name(paper: &PaperOut, width: f64, height: f64) -> String {
    if paper.standard.is_empty() {
        String::new()
    } else if paper.inches {
        format!(
            "{}_({:.2}_x_{:.2}_Inches)",
            paper.standard,
            width / 25.4,
            height / 25.4
        )
    } else {
        format!("ISO_{}_({width:.2}_x_{height:.2}_MM)", paper.standard)
    }
}

/// A new layout's `LAYOUT` object: its plot settings (its sheet's paper,
/// lying as the sheet does, the rest none set), its name, tab order and
/// block record, its limits and extents its sheet (`scale`: paper
/// millimeters to the drawing's unit).
fn layout_groups(
    owner: Handle,
    name: &str,
    tab: usize,
    record: Handle,
    paper: Option<&PaperOut>,
    scale: f64,
) -> Vec<RawGroup> {
    let [width, height] = paper.map_or(NEW_PAPER, |p| [p.width, p.height]);
    let media = paper.map_or_else(String::new, |p| paper_name(p, width, height));
    let inches = paper.is_some_and(|p| p.inches);
    let mut out = vec![
        g(102, "{ACAD_REACTORS"),
        gh(330, owner),
        g(102, "}"),
        gh(330, owner),
        g(100, "AcDbPlotSettings"),
        g(1, ""),
        g(4, media),
        g(6, ""),
    ];
    for code in 40..=43 {
        out.push(gr(code, 0.0));
    }
    out.extend([gr(44, width), gr(45, height)]);
    for code in 46..=49 {
        out.push(gr(code, 0.0));
    }
    out.extend([
        gr(140, 0.0),
        gr(141, 0.0),
        gr(142, 1.0),
        gr(143, 1.0),
        gi(70, 688),
        // The paper's units: 0 inches, 1 millimeters.
        gi(72, i64::from(!inches)),
        gi(73, 0),
        gi(74, 5),
        g(7, ""),
        gi(75, 16),
        gr(147, 1.0),
        gi(76, 0),
        gi(77, 2),
        gi(78, 300),
        gr(148, 0.0),
        gr(149, 0.0),
        g(100, "AcDbLayout"),
        g(1, name),
        gi(70, 1),
        gi(71, tab as i64),
        gr(10, 0.0),
        gr(20, 0.0),
        gr(11, width * scale),
        gr(21, height * scale),
        gr(12, 0.0),
        gr(22, 0.0),
        gr(32, 0.0),
        gr(14, 0.0),
        gr(24, 0.0),
        gr(34, 0.0),
        gr(15, width * scale),
        gr(25, height * scale),
        gr(35, 0.0),
        gr(146, 0.0),
        gr(13, 0.0),
        gr(23, 0.0),
        gr(33, 0.0),
        gr(16, 1.0),
        gr(26, 0.0),
        gr(36, 0.0),
        gr(17, 0.0),
        gr(27, 1.0),
        gr(37, 0.0),
        gi(76, 0),
        gh(330, record),
    ]);
    out
}

/// Sets the first group of a code in `groups[start..*end]`, or adds one at
/// its end (moving `end` on).
fn set_group(groups: &mut Vec<RawGroup>, start: usize, end: &mut usize, group: RawGroup) {
    if let Some(x) = groups[start..*end].iter_mut().find(|x| x.0 == group.0) {
        x.1 = group.1;
    } else {
        groups.insert(*end, group);
        *end += 1;
    }
}

/// Where the first group of an object's marker (DXF 100) is.
fn marker(groups: &[RawGroup], name: &str) -> Option<usize> {
    groups
        .iter()
        .position(|x| x.0 == 100 && x.1.trim().eq_ignore_ascii_case(name))
}

/// The number of the first group of a code; 0 for none.
fn number(groups: &[RawGroup], code: i32) -> f64 {
    groups
        .iter()
        .find(|x| x.0 == code)
        .and_then(|x| x.1.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// A file's layout given its sheet's changed size (mitcad#5032): its paper
/// (DXF 44, 45 as the paper lies before its rotation, 73, and its name,
/// 4) and its limits (11/21 from its lower left, 10/20, in the drawing's
/// unit: `scale` from paper millimeters); its device, margins, units,
/// scale and rotation stay the file's.
fn set_layout_paper(groups: &mut Vec<RawGroup>, paper: &PaperOut, scale: f64) {
    let Some(mut at) = marker(groups, "AcDbLayout") else {
        return;
    };
    let plot = marker(groups, "AcDbPlotSettings");
    let start = plot.map_or(0, |i| (i + 1).min(at));
    let turned = groups[start..at]
        .iter()
        .find(|x| x.0 == 73)
        .and_then(|x| x.1.trim().parse::<i64>().ok())
        .is_some_and(|r| matches!(r.rem_euclid(4), 1 | 3));
    let (width, height) = if turned {
        (paper.height, paper.width)
    } else {
        (paper.width, paper.height)
    };
    let name = paper_name(paper, width, height);
    set_group(groups, start, &mut at, g(4, name));
    set_group(groups, start, &mut at, gr(44, width));
    set_group(groups, start, &mut at, gr(45, height));
    // The limits go before the block record's handle (the layout's last
    // 330) and the extended data where they are missing.
    let first = at + 1;
    let mut end = groups[first..]
        .iter()
        .rposition(|x| x.0 == 330)
        .or_else(|| groups[first..].iter().position(|x| x.0 >= 1000))
        .map_or(groups.len(), |i| first + i);
    let x0 = number(&groups[first..], 10);
    let y0 = number(&groups[first..], 20);
    set_group(groups, first, &mut end, gr(10, x0));
    set_group(groups, first, &mut end, gr(20, y0));
    set_group(groups, first, &mut end, gr(11, x0 + paper.width * scale));
    set_group(groups, first, &mut end, gr(21, y0 + paper.height * scale));
}

/// The layout flags (DXF 70 of its plot settings) a sheet's plot settings
/// set (mitcad#5225): shown with plot styles 2, plot with plot styles 32,
/// scale line weights 64, plot line weights 128.
const PLOT_FLAGS: i64 = 2 | 32 | 64 | 128;

/// A layout given its sheet's plot settings (mitcad#5225): its plot style
/// table (DXF 7) and the flags of [`PLOT_FLAGS`]; its other flags stay.
fn set_layout_plot(groups: &mut Vec<RawGroup>, s: &crate::plot::PlotSettings) {
    let Some(mut at) = marker(groups, "AcDbLayout") else {
        return;
    };
    let plot = marker(groups, "AcDbPlotSettings");
    let start = plot.map_or(0, |i| (i + 1).min(at));
    let old = groups[start..at]
        .iter()
        .find(|x| x.0 == 70)
        .and_then(|x| x.1.trim().parse::<i64>().ok())
        .unwrap_or(688);
    let mut flags = old & !PLOT_FLAGS;
    for (on, bit) in [
        (s.display_plot_styles, 2),
        (s.plot_styles, 32),
        (s.scale_lineweights, 64),
        (s.lineweights, 128),
    ] {
        if on {
            flags |= bit;
        }
    }
    set_group(groups, start, &mut at, gi(70, flags));
    set_group(groups, start, &mut at, g(7, s.style_table.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_layout_keeps_its_plot_settings_name() {
        let mut groups = vec![
            g(100, "AcDbPlotSettings"),
            g(1, "page"),
            g(100, "AcDbLayout"),
            g(1, "Layout1"),
        ];
        rename_layout(&mut groups, "Sheet A");
        assert_eq!(groups[1].1, "page");
        assert_eq!(groups[3].1, "Sheet A");
    }

    #[test]
    fn a_layout_s_tab_is_set_or_added_after_its_flags() {
        let mut groups = vec![
            g(100, "AcDbPlotSettings"),
            gi(71, 9),
            g(100, "AcDbLayout"),
            g(1, "Plan"),
            gi(70, 1),
            gi(71, 3),
            g(330, "1F"),
        ];
        set_layout_tab(&mut groups, 1);
        assert_eq!(groups[1].1, "9", "the plot settings' 71 stays");
        assert_eq!(groups[5], gi(71, 1));
        let mut groups = vec![g(100, "AcDbLayout"), g(1, "Plan"), gi(70, 1), g(330, "1F")];
        set_layout_tab(&mut groups, 2);
        assert_eq!(groups[3], gi(71, 2));
        assert_eq!(groups.len(), 5);
    }
}
