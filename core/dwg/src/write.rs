// SPDX-License-Identifier: MIT
//! A 2D drawing ([`mitcad_dxf::Drawing`]: lines, arcs, circles, points,
//! ellipses, splines and texts on layers) written as an R2000 (`AC1015`)
//! `.dwg` file (mitcad#728, the drawing export beside PDF, SVG and DXF).
//!
//! R2000 is the version every reader of the format reads, and its
//! container is the plain one: the sections one after another at the
//! addresses the file header lists, nothing compressed. The file holds
//! what such a drawing needs (the specification's chapters 3, 9, 10, 20,
//! 21 to 23 and 26): the header variables in full, the classes, the
//! tables (blocks, layers, text style, line types, views, UCSs, viewports,
//! applications, dimension styles, viewport entity headers) with their
//! standard entries, the named objects dictionary with the groups, layouts,
//! multiline styles, plot settings and plot styles, the model and paper
//! space blocks with their layouts, the entities in model space, the
//! object map, the object free space record, the template record (the
//! measurement) and an empty preview. The second file header of R13 to
//! R2000 is left out: readers find the sections by the first header's
//! locators.
//!
//! Texts are in the drawing's code page (ANSI 1252); other characters are
//! written as `\U+XXXX`, as the format keeps them before R2007.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_dxf::{Drawing, Geometry, Layer, Linetype, Point2, Spline, Text, TextStyle};

use crate::bits::{BitWriter, write_modular_short};
use crate::classes::Class;
use crate::container::{FILE_HEADER_END_SENTINEL, HEADER_END_SENTINEL, HEADER_SENTINEL};
use crate::crc::{crc16, crc32, page_checksum};
use crate::objects::line_weight_index;
use crate::{DwgError, Version};

const V: Version = Version::R2000;

/// Options of [`drawing`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WriteOptions {
    /// When the drawing was made, seconds since 1970-01-01 UTC (the
    /// creation and update dates of the file); None: now.
    pub time: Option<f64>,
    /// The paper's width and height in drawing units (the limits and the
    /// layout's paper); None: the drawing's extents.
    pub paper: Option<[f64; 2]>,
}

// Object types (the specification's 20.3) and the classes the file lists.
mod code {
    pub const TEXT: u16 = 1;
    pub const BLOCK: u16 = 4;
    pub const ENDBLK: u16 = 5;
    pub const ARC: u16 = 0x11;
    pub const CIRCLE: u16 = 0x12;
    pub const LINE: u16 = 0x13;
    pub const POINT: u16 = 0x1B;
    pub const ELLIPSE: u16 = 0x23;
    pub const SPLINE: u16 = 0x24;
    pub const DICTIONARY: u16 = 0x2A;
    pub const BLOCK_CONTROL: u16 = 0x30;
    pub const BLOCK_HEADER: u16 = 0x31;
    pub const LAYER_CONTROL: u16 = 0x32;
    pub const LAYER: u16 = 0x33;
    pub const STYLE_CONTROL: u16 = 0x34;
    pub const STYLE: u16 = 0x35;
    pub const LTYPE_CONTROL: u16 = 0x38;
    pub const LTYPE: u16 = 0x39;
    pub const VIEW_CONTROL: u16 = 0x3C;
    pub const UCS_CONTROL: u16 = 0x3E;
    pub const VPORT_CONTROL: u16 = 0x40;
    pub const VPORT: u16 = 0x41;
    pub const APPID_CONTROL: u16 = 0x42;
    pub const APPID: u16 = 0x43;
    pub const DIMSTYLE_CONTROL: u16 = 0x44;
    pub const DIMSTYLE: u16 = 0x45;
    pub const VX_CONTROL: u16 = 0x46;
    pub const MLINESTYLE: u16 = 0x49;
    /// The classes, numbered from 500 in the order of [`super::classes`].
    pub const DICTIONARY_WITH_DEFAULT: u16 = 500;
    pub const PLACEHOLDER: u16 = 501;
    pub const LAYOUT: u16 = 502;
}

/// The classes of the objects the file holds that have no fixed type.
pub fn classes() -> Vec<Class> {
    let class = |number, cpp: &str, dxf: &str| Class {
        number,
        flags: 0,
        app_name: "ObjectDBX Classes".into(),
        cpp_name: cpp.into(),
        dxf_name: dxf.into(),
        entity: false,
    };
    vec![
        class(
            code::DICTIONARY_WITH_DEFAULT,
            "AcDbDictionaryWithDefault",
            "ACDBDICTIONARYWDFLT",
        ),
        class(code::PLACEHOLDER, "AcDbPlaceHolder", "ACDBPLACEHOLDER"),
        class(code::LAYOUT, "AcDbLayout", "LAYOUT"),
    ]
}

// The handles of the objects every file has.
const BLOCK_CONTROL: u64 = 0x1;
const LAYER_CONTROL: u64 = 0x2;
const STYLE_CONTROL: u64 = 0x3;
const LTYPE_CONTROL: u64 = 0x5;
const VIEW_CONTROL: u64 = 0x6;
const UCS_CONTROL: u64 = 0x7;
const VPORT_CONTROL: u64 = 0x8;
const APPID_CONTROL: u64 = 0x9;
const DIMSTYLE_CONTROL: u64 = 0xA;
const VX_CONTROL: u64 = 0xB;
const NAMED_OBJECTS: u64 = 0xC;
const GROUPS: u64 = 0xD;
const MLINESTYLES: u64 = 0xE;
const PLOTSTYLE_NORMAL: u64 = 0xF;
const LAYER_0: u64 = 0x10;
const STYLE: u64 = 0x11;
const LT_BYBLOCK: u64 = 0x12;
const LT_BYLAYER: u64 = 0x13;
const LT_CONTINUOUS: u64 = 0x14;
const APPID: u64 = 0x15;
const DIMSTYLE: u64 = 0x16;
const VPORT: u64 = 0x17;
const MLINESTYLE: u64 = 0x18;
const LAYOUTS: u64 = 0x19;
const PLOTSETTINGS: u64 = 0x1A;
const PLOTSTYLES: u64 = 0x1B;
const MODEL: u64 = 0x1C;
const MODEL_BLOCK: u64 = 0x1D;
const MODEL_ENDBLK: u64 = 0x1E;
const MODEL_LAYOUT: u64 = 0x1F;
const PAPER: u64 = 0x20;
const PAPER_BLOCK: u64 = 0x21;
const PAPER_ENDBLK: u64 = 0x22;
const PAPER_LAYOUT: u64 = 0x23;
/// The drawing's own layers, then its entities, from here on.
const FIRST_FREE: u64 = 0x24;

// Handle reference codes (the specification's 2.13).
const SOFT_OWNER: u8 = 2;
const HARD_OWNER: u8 = 3;
const SOFT_POINTER: u8 = 4;
const HARD_POINTER: u8 = 5;

/// An entity's line weight, by layer (the R2000 index).
const LINEWEIGHT_BYLAYER: u8 = 29;
/// A layer's flags: plotted; its line weight's index goes in the bits
/// 0x03E0 (mitcad#5403).
const LAYER_PLOTTED: i16 = 0x10;

/// The drawing written as an R2000 `.dwg` file.
pub fn drawing(d: &Drawing, options: &WriteOptions) -> Result<Vec<u8>, DwgError> {
    for (i, e) in d.entities.iter().enumerate() {
        if !valid(&e.geometry) {
            return Err(DwgError::Unsupported(format!(
                "entity {i}: invalid geometry on layer {}",
                e.layer
            )));
        }
    }
    let time = options.time.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |t| t.as_secs_f64())
    });
    let plan = Plan::new(d, options, time);
    let objects = plan.objects(d);
    Ok(assemble_r2000(
        header_r2000(&plan.header_values()),
        &classes(),
        &objects,
        (plan.day, plan.ms),
        plan.metric,
    ))
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn valid(g: &Geometry) -> bool {
    match g {
        Geometry::Point(p) => finite(&[p.x, p.y]),
        Geometry::Line { start, end } => finite(&[start.x, start.y, end.x, end.y]),
        Geometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => finite(&[center.x, center.y, *radius, *start_angle, *end_angle]) && *radius > 0.0,
        Geometry::Circle { center, radius } => {
            finite(&[center.x, center.y, *radius]) && *radius > 0.0
        }
        Geometry::Ellipse {
            center,
            major_axis,
            ratio,
            start_param,
            end_param,
        } => {
            finite(&[
                center.x,
                center.y,
                major_axis.x,
                major_axis.y,
                *ratio,
                *start_param,
                *end_param,
            ]) && major_axis.length() > 0.0
                && *ratio > 0.0
                && *ratio <= 1.0
        }
        Geometry::Spline(s) => {
            let points = s
                .control_points
                .iter()
                .chain(&s.fit_points)
                .all(|p| finite(&[p.x, p.y]));
            let polygon =
                (s.control_points.is_empty() && s.knots.is_empty()) || s.domain().is_some();
            let weights = s.weights.is_empty() || s.weights.len() == s.control_points.len();
            points
                && polygon
                && weights
                && finite(&s.knots)
                && finite(&s.weights)
                && (s.control_points.len() > s.degree as usize || s.fit_points.len() >= 2)
        }
        Geometry::Text(t) => finite(&[t.position.x, t.position.y, t.height, t.rotation]),
    }
}

/// An entry of the layer table.
struct LayerEntry {
    name: String,
    /// The colour index, 1 to 255.
    color: i16,
    on: bool,
    frozen: bool,
    /// Its lines' weight, hundredths of a millimetre; None: the default.
    lineweight: Option<i16>,
    /// The name of its line type.
    linetype: String,
    handle: u64,
}

/// What the file holds, worked out before any object is written: the
/// layers and their handles, the entities' handles, the extents, the
/// paper and the next free handle.
struct Plan {
    /// The layer table, layer 0 first.
    layers: Vec<LayerEntry>,
    /// The text styles with their handles: Standard first (`STYLE`), then
    /// one with a TrueType font for each script of full-width texts
    /// (mitcad#4020), with handles after the layers'.
    styles: Vec<(TextStyle, u64)>,
    /// The drawing's own line types (dashed, chain, phantom: not ByBlock,
    /// ByLayer or Continuous) with their handles, after the styles'
    /// (mitcad#5403).
    linetypes: Vec<(Linetype, u64)>,
    /// Each entity of the drawing becomes this many entities (a text of
    /// several lines one per line), with handles from `first_entity` on.
    first_entity: u64,
    entity_count: u64,
    seed: u64,
    extents: Option<([f64; 3], [f64; 3])>,
    paper: [f64; 2],
    insunits: i16,
    metric: bool,
    /// The Julian day and the milliseconds into it.
    day: i32,
    ms: i32,
    guid: [String; 2],
}

impl Plan {
    fn new(d: &Drawing, options: &WriteOptions, time: f64) -> Plan {
        // The layer table: 0, the drawing's layers, then the layers only
        // entities name.
        let mut layers = vec![LayerEntry {
            name: "0".to_owned(),
            color: 7,
            on: true,
            frozen: false,
            lineweight: None,
            linetype: "Continuous".to_owned(),
            handle: LAYER_0,
        }];
        let mut next = FIRST_FREE;
        let mut add = |layer: &Layer, layers: &mut Vec<LayerEntry>| {
            let color = layer.color.clamp(1, 255);
            if let Some(entry) = layers
                .iter_mut()
                .find(|l| l.name.eq_ignore_ascii_case(&layer.name))
            {
                if entry.handle == LAYER_0 {
                    entry.color = color;
                    entry.on = layer.visible;
                    entry.frozen = layer.frozen;
                    entry.lineweight = layer.lineweight;
                    entry.linetype = layer.linetype.clone();
                }
                return;
            }
            layers.push(LayerEntry {
                name: layer.name.clone(),
                color,
                on: layer.visible,
                frozen: layer.frozen,
                lineweight: layer.lineweight,
                linetype: layer.linetype.clone(),
                handle: next,
            });
            next += 1;
        };
        for layer in &d.layers {
            add(layer, &mut layers);
        }
        for e in &d.entities {
            add(&Layer::new(e.layer.clone()), &mut layers);
        }
        let styles: Vec<(TextStyle, u64)> = TextStyle::of_drawing(d)
            .into_iter()
            .map(|style| {
                if style == TextStyle::STANDARD {
                    (style, STYLE)
                } else {
                    next += 1;
                    (style, next - 1)
                }
            })
            .collect();
        // The drawing's own line types, each name once, as the DXF writer
        // writes them.
        let mut linetypes: Vec<(Linetype, u64)> = Vec::new();
        for linetype in &d.linetypes {
            let known = standard_linetype(&linetype.name).is_some()
                || linetypes
                    .iter()
                    .any(|(l, _)| l.name.eq_ignore_ascii_case(&linetype.name));
            if !known {
                linetypes.push((linetype.clone(), next));
                next += 1;
            }
        }
        let entity_count: u64 = d.entities.iter().map(|e| pieces(&e.geometry) as u64).sum();
        let extents = d
            .bounds()
            .map(|(lo, hi)| ([lo.x, lo.y, 0.0], [hi.x, hi.y, 0.0]));
        let paper = options.paper.unwrap_or(match extents {
            Some((lo, hi)) => [hi[0].max(lo[0] + 1.0), hi[1].max(lo[1] + 1.0)],
            None => [420.0, 297.0],
        });
        let (day, ms) = julian(time);
        // Identifiers of the drawing and of this version of it, from what
        // it holds and when it was written.
        let mut hash = Fnv::default();
        hash.add(&time.to_le_bytes());
        hash.add(&(d.entities.len() as u64).to_le_bytes());
        for l in &layers {
            hash.add(l.name.as_bytes());
        }
        if let Some((lo, hi)) = extents {
            for v in lo.iter().chain(&hi) {
                hash.add(&v.to_le_bytes());
            }
        }
        let a = hash.0;
        hash.add(b"version");
        let b = hash.0;
        hash.add(b"guid");
        let c = hash.0;
        Plan {
            layers,
            styles,
            linetypes,
            first_entity: next,
            entity_count,
            seed: next + entity_count,
            extents,
            paper,
            insunits: d.units.code() as i16,
            metric: d.units.is_metric(),
            day,
            ms,
            guid: [guid(a, b), guid(b, c)],
        }
    }

    fn layer_handle(&self, name: &str) -> u64 {
        self.layers
            .iter()
            .find(|l| l.name == name)
            .or_else(|| {
                self.layers
                    .iter()
                    .find(|l| l.name.eq_ignore_ascii_case(name))
            })
            .map_or(LAYER_0, |l| l.handle)
    }

    /// The handle of a layer's line type: the drawing's own one's,
    /// Continuous for a standard one (a layer's lines are not by layer or
    /// by block) and for one the drawing does not define.
    fn linetype_handle(&self, name: &str) -> u64 {
        if standard_linetype(name).is_some() {
            return LT_CONTINUOUS;
        }
        self.linetypes
            .iter()
            .find(|(l, _)| l.name.eq_ignore_ascii_case(name))
            .map_or(LT_CONTINUOUS, |(_, h)| *h)
    }

    /// The handle of the text style an entity is written in: its text's
    /// style ([`TextStyle::of_text`]: by its characters and its face,
    /// mitcad#5247), Standard for anything else.
    fn style_handle(&self, g: &Geometry) -> u64 {
        let Geometry::Text(t) = g else {
            return STYLE;
        };
        let style = TextStyle::of_text(t);
        self.styles
            .iter()
            .find(|(s, _)| *s == style)
            .map_or(STYLE, |(_, h)| *h)
    }

    /// The values of the header variables.
    fn header_values(&self) -> HeaderR2000 {
        HeaderR2000 {
            handles: HeaderHandles {
                layer: LAYER_0,
                text_style: STYLE,
                linetype: LT_BYLAYER,
                dim_style: DIMSTYLE,
                mline_style: MLINESTYLE,
                controls: [
                    BLOCK_CONTROL,
                    LAYER_CONTROL,
                    STYLE_CONTROL,
                    LTYPE_CONTROL,
                    VIEW_CONTROL,
                    UCS_CONTROL,
                    VPORT_CONTROL,
                    APPID_CONTROL,
                    DIMSTYLE_CONTROL,
                    VX_CONTROL,
                ],
                groups: GROUPS,
                mline_styles: MLINESTYLES,
                named_objects: NAMED_OBJECTS,
                layouts: LAYOUTS,
                plot_settings: PLOTSETTINGS,
                plot_styles: PLOTSTYLES,
                paper: PAPER,
                model: MODEL,
                by_layer: LT_BYLAYER,
                by_block: LT_BYBLOCK,
                continuous: LT_CONTINUOUS,
                dim_text_style: STYLE,
                materials: 0,
                colors: 0,
                visual_styles: 0,
            },
            day: self.day,
            ms: self.ms,
            seed: self.seed,
            limits: ([0.0, 0.0], self.paper),
            paper_limits: ([0.0, 0.0], self.paper),
            extents: self.extents,
            insbase: [0.0; 3],
            insunits: self.insunits,
            guid: self.guid.clone(),
            ltscale: 1.0,
            text_size: 2.5,
            xclipframe: 2,
            splinesegs: 8,
            splinetype: 6,
        }
    }

    /// The model space's first and last entity.
    fn entity_range(&self) -> (u64, u64) {
        if self.entity_count == 0 {
            (0, 0)
        } else {
            (self.first_entity, self.first_entity + self.entity_count - 1)
        }
    }

    /// Every object by handle.
    fn objects(&self, d: &Drawing) -> BTreeMap<u64, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut put = |o: Obj| {
            out.insert(o.handle, o.finish());
        };
        self.tables(&mut put);
        self.dictionaries(&mut put);
        self.blocks(&mut put);
        // The entities in model space, linked in order.
        let (first, last) = self.entity_range();
        let mut h = first;
        for e in &d.entities {
            let layer = self.layer_handle(&e.layer);
            let style = self.style_handle(&e.geometry);
            for piece in entities(&e.geometry) {
                let prev = if h == first { 0 } else { h - 1 };
                let next = if h == last { 0 } else { h + 1 };
                put(entity(h, layer, style, &piece, prev, next));
                h += 1;
            }
        }
        out
    }

    fn tables(&self, put: &mut impl FnMut(Obj)) {
        // The control objects.
        let control = |code, handle, entries: &[u64]| {
            let mut o = Obj::object(code, handle, 0, &[]);
            o.data.bl(entries.len() as i32);
            for &e in entries {
                o.h(SOFT_OWNER, e);
            }
            o
        };
        let mut blocks = control(code::BLOCK_CONTROL, BLOCK_CONTROL, &[]);
        blocks.h(HARD_OWNER, MODEL);
        blocks.h(HARD_OWNER, PAPER);
        put(blocks);
        let layers: Vec<u64> = self.layers.iter().map(|l| l.handle).collect();
        put(control(code::LAYER_CONTROL, LAYER_CONTROL, &layers));
        let styles: Vec<u64> = self.styles.iter().map(|(_, h)| *h).collect();
        put(control(code::STYLE_CONTROL, STYLE_CONTROL, &styles));
        // Line types: Continuous and the drawing's own; BYBLOCK and BYLAYER
        // are not counted, and come last, in that order.
        let ltype_entries: Vec<u64> = std::iter::once(LT_CONTINUOUS)
            .chain(self.linetypes.iter().map(|(_, h)| *h))
            .collect();
        let mut ltypes = control(code::LTYPE_CONTROL, LTYPE_CONTROL, &ltype_entries);
        ltypes.h(HARD_OWNER, LT_BYBLOCK);
        ltypes.h(HARD_OWNER, LT_BYLAYER);
        put(ltypes);
        put(control(code::VIEW_CONTROL, VIEW_CONTROL, &[]));
        put(control(code::UCS_CONTROL, UCS_CONTROL, &[]));
        put(control(code::VPORT_CONTROL, VPORT_CONTROL, &[VPORT]));
        put(control(code::APPID_CONTROL, APPID_CONTROL, &[APPID]));
        // The dimension style control: from R2000 a count of further
        // handles (none) after the entries' count. A reader that does not
        // expect it stops at the object's data size.
        let mut o = Obj::object(code::DIMSTYLE_CONTROL, DIMSTYLE_CONTROL, 0, &[]);
        o.data.bl(1).rc(0);
        o.h(SOFT_OWNER, DIMSTYLE);
        put(o);
        put(control(code::VX_CONTROL, VX_CONTROL, &[]));

        // The layers.
        for LayerEntry {
            name,
            color,
            on,
            frozen,
            lineweight,
            linetype,
            handle,
        } in &self.layers
        {
            let mut o = Obj::object(code::LAYER, *handle, LAYER_CONTROL, &[]);
            o.tv(name);
            entry_flags(&mut o);
            // Plotted, with its line weight's index (the pen's width,
            // mitcad#5403; the default's when it has none).
            let mut flags = LAYER_PLOTTED | (i16::from(line_weight_index(*lineweight)) << 5);
            if *frozen {
                flags |= 1;
            }
            // The specification names the 2 bit "on"; layers that are on
            // have it clear in drawings (0x3F0 in an R2018 one), so it
            // is set for a layer that is off, besides the negated colour.
            if !*on {
                flags |= 2;
            }
            o.data.bs(flags);
            // A layer that is off has its colour negated.
            o.data.bs(if *on { *color } else { -*color });
            o.h(HARD_POINTER, 0); // xref block
            o.h(HARD_POINTER, PLOTSTYLE_NORMAL);
            o.h(HARD_POINTER, self.linetype_handle(linetype));
            o.h(HARD_POINTER, 0);
            put(o);
        }

        // The text styles: Standard in `txt`, a full-width script's in its
        // TrueType font (mitcad#4020).
        for (style, handle) in &self.styles {
            let mut o = Obj::object(code::STYLE, *handle, STYLE_CONTROL, &[]);
            o.tv(style.name);
            entry_flags(&mut o);
            o.data.bit(false).bit(false); // vertical, shape file
            o.data.bd(0.0).bd(1.0).bd(0.0); // fixed height, width factor, oblique
            o.data.rc(0); // generation
            o.data.bd(2.5); // last height
            o.tv(style.font);
            o.tv("");
            o.h(HARD_POINTER, 0);
            put(o);
        }

        // The line types.
        for (handle, name, description) in [
            (LT_BYBLOCK, "ByBlock", ""),
            (LT_BYLAYER, "ByLayer", ""),
            (LT_CONTINUOUS, "Continuous", "Solid line"),
        ] {
            let mut o = Obj::object(code::LTYPE, handle, LTYPE_CONTROL, &[]);
            o.tv(name);
            entry_flags(&mut o);
            o.tv(description);
            o.data.bd(0.0); // pattern length
            o.data.rc(b'A').rc(0); // alignment, no dashes
            o.data.bytes(&[0; 256]); // the strings area
            o.h(HARD_POINTER, 0);
            put(o);
        }
        // The drawing's own: their dashes in drawing units, each a plain
        // dash (no shape or text in it), as the DXF writer writes them
        // (mitcad#5403).
        for (linetype, handle) in &self.linetypes {
            let mut o = Obj::object(code::LTYPE, *handle, LTYPE_CONTROL, &[]);
            o.tv(&linetype.name);
            entry_flags(&mut o);
            o.tv(&linetype.description);
            let dashes = &linetype.elements[..linetype.elements.len().min(255)];
            o.data.bd(dashes.iter().map(|e| e.abs()).sum()); // pattern length
            o.data.rc(b'A').rc(dashes.len() as u8);
            for &length in dashes {
                o.data.bd(length);
                o.data.bs(0); // shape number
                o.data.rd(0.0).rd(0.0); // offset
                o.data.bd(1.0).bd(0.0); // scale, rotation
                o.data.bs(0); // shape flags: none
            }
            o.data.bytes(&[0; 256]); // the strings area
            o.h(HARD_POINTER, 0); // xref block
            for _ in dashes {
                o.h(HARD_POINTER, 0); // the dash's shape file: none
            }
            put(o);
        }

        // The application of the drawing's own extended data.
        let mut o = Obj::object(code::APPID, APPID, APPID_CONTROL, &[]);
        o.tv("ACAD");
        entry_flags(&mut o);
        o.data.rc(0);
        o.h(HARD_POINTER, 0);
        put(o);

        // The dimension style, ISO values.
        let mut o = Obj::object(code::DIMSTYLE, DIMSTYLE, DIMSTYLE_CONTROL, &[]);
        o.tv("Standard");
        entry_flags(&mut o);
        dimension_values(&mut o.data);
        o.data.bit(false);
        o.h(HARD_POINTER, 0); // xref block
        o.h(HARD_POINTER, STYLE); // DIMTXSTY
        for _ in 0..4 {
            o.h(HARD_POINTER, 0); // DIMLDRBLK, DIMBLK, DIMBLK1, DIMBLK2
        }
        put(o);

        // The active viewport: the whole drawing in view.
        let (lo, hi) = self.view();
        let mut o = Obj::object(code::VPORT, VPORT, VPORT_CONTROL, &[]);
        o.tv("*Active");
        entry_flags(&mut o);
        let height = (hi[1] - lo[1]).max(1.0) * 1.1;
        let width = (hi[0] - lo[0]).max(1.0) * 1.1;
        o.data.bd(height).bd(width); // the aspect ratio times the height
        o.data.rd((lo[0] + hi[0]) / 2.0).rd((lo[1] + hi[1]) / 2.0);
        o.data.bd3([0.0; 3]).bd3([0.0, 0.0, 1.0]); // target, direction
        o.data.bd(0.0).bd(50.0).bd(0.0).bd(0.0); // twist, lens, clips
        // View mode: no perspective, no clipping; the fourth bit is the
        // opposite of the front clip at the eye.
        o.data.bit(false).bit(false).bit(false).bit(true);
        o.data.rc(0); // render mode
        o.data.rd(0.0).rd(0.0).rd(1.0).rd(1.0); // lower left, upper right
        o.data.bit(false).bs(1000).bit(true); // UCSFOLLOW, circle zoom, fast zoom
        o.data.bit(true).bit(true); // UCS icon on, at the origin
        o.data.bit(false).rd(10.0).rd(10.0); // grid
        o.data.bit(false).bit(false).bs(0).bd(0.0); // snap, style, isopair, angle
        o.data.rd(0.0).rd(0.0).rd(10.0).rd(10.0); // snap base, spacing
        o.data.bit(false).bit(true); // unknown, UCS per viewport
        o.data
            .bd3([0.0; 3])
            .bd3([1.0, 0.0, 0.0])
            .bd3([0.0, 1.0, 0.0]);
        o.data.bd(0.0).bs(0); // UCS elevation, orthographic type
        o.h(HARD_POINTER, 0); // xref block
        o.h(HARD_POINTER, 0); // named UCS
        o.h(HARD_POINTER, 0); // base UCS
        put(o);
    }

    /// The box the view and the layouts show.
    fn view(&self) -> ([f64; 3], [f64; 3]) {
        self.extents
            .unwrap_or(([0.0; 3], [self.paper[0], self.paper[1], 0.0]))
    }

    fn dictionaries(&self, put: &mut impl FnMut(Obj)) {
        fn dictionary(handle: u64, owner: u64, reactors: &[u64], items: &[(&str, u64)]) -> Obj {
            let mut o = Obj::object(code::DICTIONARY, handle, owner, reactors);
            dictionary_items(&mut o, items);
            o
        }
        put(dictionary(
            NAMED_OBJECTS,
            0,
            &[],
            &[
                ("ACAD_GROUP", GROUPS),
                ("ACAD_LAYOUT", LAYOUTS),
                ("ACAD_MLINESTYLE", MLINESTYLES),
                ("ACAD_PLOTSETTINGS", PLOTSETTINGS),
                ("ACAD_PLOTSTYLENAME", PLOTSTYLES),
            ],
        ));
        let parent = [NAMED_OBJECTS];
        put(dictionary(GROUPS, NAMED_OBJECTS, &parent, &[]));
        put(dictionary(
            LAYOUTS,
            NAMED_OBJECTS,
            &parent,
            &[("Layout1", PAPER_LAYOUT), ("Model", MODEL_LAYOUT)],
        ));
        put(dictionary(
            MLINESTYLES,
            NAMED_OBJECTS,
            &parent,
            &[("Standard", MLINESTYLE)],
        ));
        put(dictionary(PLOTSETTINGS, NAMED_OBJECTS, &parent, &[]));
        // The plot styles: a dictionary with "Normal" as its default.
        let mut o = Obj::object(
            code::DICTIONARY_WITH_DEFAULT,
            PLOTSTYLES,
            NAMED_OBJECTS,
            &parent,
        );
        dictionary_items(&mut o, &[("Normal", PLOTSTYLE_NORMAL)]);
        o.h(HARD_POINTER, PLOTSTYLE_NORMAL);
        put(o);
        put(Obj::object(
            code::PLACEHOLDER,
            PLOTSTYLE_NORMAL,
            PLOTSTYLES,
            &[PLOTSTYLES],
        ));

        // The standard multiline style: two lines half a unit apart.
        let mut o = Obj::object(code::MLINESTYLE, MLINESTYLE, MLINESTYLES, &[MLINESTYLES]);
        o.tv("Standard");
        o.tv("");
        o.data.bs(0).bs(256); // flags, fill colour by layer
        o.data.bd(FRAC_PI_2).bd(FRAC_PI_2);
        o.data.rc(2);
        for offset in [0.5, -0.5] {
            // Colour and line type by layer.
            o.data.bd(offset).bs(256).bs(0x7fff);
        }
        put(o);

        // The layouts: Model and Layout1.
        let (lo, hi) = self.view();
        for (handle, name, block, order, model) in [
            (MODEL_LAYOUT, "Model", MODEL, 0, true),
            (PAPER_LAYOUT, "Layout1", PAPER, 1, false),
        ] {
            let mut o = Obj::object(code::LAYOUT, handle, LAYOUTS, &[LAYOUTS]);
            o.tv(""); // page setup name
            o.tv(""); // printer or configuration
            o.data.bs(if model { 1712 } else { 688 }); // plot layout flags
            o.data.bd(0.0).bd(0.0).bd(0.0).bd(0.0); // margins
            o.data.bd(self.paper[0]).bd(self.paper[1]);
            o.tv(""); // paper size
            o.data.bd(0.0).bd(0.0); // plot origin
            o.data.bs(1).bs(0).bs(if model { 1 } else { 5 }); // mm, no rotation, extents or layout
            o.data.bd(0.0).bd(0.0).bd(0.0).bd(0.0); // window
            tv(&mut o.data, ""); // plot view name
            o.data.bd(1.0).bd(1.0); // custom scale
            o.tv(""); // style sheet
            o.data.bs(if model { 0 } else { 16 }).bd(1.0); // scale type, factor
            o.data.bd(0.0).bd(0.0); // paper image origin
            o.tv(name);
            o.data.bl(order).bs(1); // tab order, flags (PSLTSCALE)
            o.data.bd3([0.0; 3]); // UCS origin
            o.data.rd(0.0).rd(0.0).rd(self.paper[0]).rd(self.paper[1]); // limits
            o.data.bd3([0.0; 3]); // insertion base
            o.data.bd3([1.0, 0.0, 0.0]).bd3([0.0, 1.0, 0.0]);
            o.data.bd(0.0).bs(0); // elevation, orthographic type
            if model {
                o.data.bd3(lo).bd3(hi);
            } else {
                o.data.bd3([1e20; 3]).bd3([-1e20; 3]);
            }
            o.h(SOFT_POINTER, block);
            o.h(SOFT_POINTER, 0); // last active viewport
            o.h(HARD_POINTER, 0); // base UCS
            o.h(HARD_POINTER, 0); // named UCS
            put(o);
        }
    }

    fn blocks(&self, put: &mut impl FnMut(Obj)) {
        let (first, last) = self.entity_range();
        for (handle, name, begin, end, layout, range) in [
            (
                MODEL,
                "*Model_Space",
                MODEL_BLOCK,
                MODEL_ENDBLK,
                MODEL_LAYOUT,
                (first, last),
            ),
            (
                PAPER,
                "*Paper_Space",
                PAPER_BLOCK,
                PAPER_ENDBLK,
                PAPER_LAYOUT,
                (0, 0),
            ),
        ] {
            let mut o = Obj::object(code::BLOCK_HEADER, handle, BLOCK_CONTROL, &[]);
            o.tv(name);
            entry_flags(&mut o);
            // Anonymous, attributes, xref, overlaid, loaded.
            o.data
                .bit(false)
                .bit(false)
                .bit(false)
                .bit(false)
                .bit(false);
            o.data.bd3([0.0; 3]);
            o.tv(""); // xref path
            o.data.rc(0); // no inserts
            o.tv(""); // description
            o.data.bl(0); // no preview
            o.h(HARD_POINTER, 0);
            o.h(HARD_OWNER, begin);
            o.h(SOFT_POINTER, range.0);
            o.h(SOFT_POINTER, range.1);
            o.h(HARD_OWNER, end);
            o.h(HARD_POINTER, layout);
            put(o);
            // Its BLOCK and ENDBLK entities.
            let mut b = Obj::entity(code::BLOCK, begin, LAYER_0, Some(handle), 0, 0);
            b.tv(name);
            put(b);
            put(Obj::entity(code::ENDBLK, end, LAYER_0, Some(handle), 0, 0));
        }
    }
}

/// The dimension variables of the dimension style, in the order of an
/// R2000 DIMSTYLE (the header's are in another order): ISO values.
fn dimension_values(w: &mut BitWriter) {
    tv(w, ""); // DIMPOST
    tv(w, ""); // DIMAPOST
    // DIMSCALE DIMASZ DIMEXO DIMDLI DIMEXE DIMRND DIMDLE DIMTP DIMTM
    for v in [1.0, 2.5, 0.625, 3.75, 1.25, 0.0, 0.0, 0.0, 0.0] {
        w.bd(v);
    }
    // DIMTOL DIMLIM DIMTIH DIMTOH DIMSE1 DIMSE2
    for _ in 0..6 {
        w.bit(false);
    }
    w.bs(1).bs(8).bs(0); // DIMTAD DIMZIN DIMAZIN
    // DIMTXT DIMCEN DIMTSZ DIMALTF DIMLFAC DIMTVP DIMTFAC DIMGAP DIMALTRND
    for v in [2.5, 2.5, 0.0, 0.0394, 1.0, 0.0, 1.0, 0.625, 0.0] {
        w.bd(v);
    }
    w.bit(false).bs(3); // DIMALT DIMALTD
    w.bit(true).bit(false).bit(false).bit(false); // DIMTOFL DIMSAH DIMTIX DIMSOXD
    w.bs(0).bs(0).bs(0); // DIMCLRD DIMCLRE DIMCLRT
    // DIMADEC DIMDEC DIMTDEC DIMALTU DIMALTTD DIMAUNIT DIMFRAC DIMLUNIT
    // DIMDSEP DIMTMOVE DIMJUST
    for v in [0, 2, 2, 2, 3, 0, 0, 2, 44, 0, 0] {
        w.bs(v);
    }
    w.bit(false).bit(false); // DIMSD1 DIMSD2
    w.bs(0).bs(8).bs(0).bs(0); // DIMTOLJ DIMTZIN DIMALTZ DIMALTTZ
    w.bit(false).bs(3); // DIMUPT DIMFIT
    w.bs(-2).bs(-2); // DIMLWD DIMLWE
    // The entry's last bit (its flags' first bit), which a strict reader reads
    // before the handles.
    w.bit(false);
}

fn dictionary_items(o: &mut Obj, items: &[(&str, u64)]) {
    o.data.bl(items.len() as i32);
    o.data.bs(1).rc(0); // cloning: keep existing; not the hard owner
    for (name, _) in items {
        o.tv(name);
    }
    for (_, handle) in items {
        o.h(SOFT_OWNER, *handle);
    }
}

/// The handle of a standard line type, by its name in any case.
fn standard_linetype(name: &str) -> Option<u64> {
    [
        ("ByBlock", LT_BYBLOCK),
        ("ByLayer", LT_BYLAYER),
        ("Continuous", LT_CONTINUOUS),
    ]
    .iter()
    .find(|(n, _)| n.eq_ignore_ascii_case(name))
    .map(|(_, h)| *h)
}

/// A table entry's flags: not referenced, not from an xref.
fn entry_flags(o: &mut Obj) {
    o.data.bit(false).bs(0).bit(false);
}

/// One entity as the file stores it.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Point([f64; 3]),
    Line([f64; 3], [f64; 3]),
    Circle([f64; 3], f64),
    Arc([f64; 3], f64, f64, f64),
    Ellipse {
        center: [f64; 3],
        major: [f64; 3],
        ratio: f64,
        start: f64,
        end: f64,
    },
    Spline(Spline),
    Text {
        at: [f64; 3],
        height: f64,
        rotation: f64,
        value: String,
    },
}

fn p3(p: Point2) -> [f64; 3] {
    [p.x, p.y, 0.0]
}

/// How many entities the geometry becomes.
fn pieces(g: &Geometry) -> usize {
    match g {
        Geometry::Text(t) => t.content.split('\n').count(),
        _ => 1,
    }
}

/// The entities of one geometry.
fn entities(g: &Geometry) -> Vec<Piece> {
    let full = |start: f64, end: f64| end - start >= TAU - 1e-12;
    match g {
        Geometry::Point(p) => vec![Piece::Point(p3(*p))],
        Geometry::Line { start, end } => vec![Piece::Line(p3(*start), p3(*end))],
        Geometry::Circle { center, radius } => vec![Piece::Circle(p3(*center), *radius)],
        Geometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            if full(*start_angle, *end_angle) {
                vec![Piece::Circle(p3(*center), *radius)]
            } else {
                vec![Piece::Arc(
                    p3(*center),
                    *radius,
                    start_angle.rem_euclid(TAU),
                    end_angle.rem_euclid(TAU),
                )]
            }
        }
        Geometry::Ellipse {
            center,
            major_axis,
            ratio,
            start_param,
            end_param,
        } => {
            let (start, end) = if full(*start_param, *end_param) {
                (0.0, TAU)
            } else {
                (start_param.rem_euclid(TAU), end_param.rem_euclid(TAU))
            };
            vec![Piece::Ellipse {
                center: p3(*center),
                major: p3(*major_axis),
                ratio: *ratio,
                start,
                end,
            }]
        }
        Geometry::Spline(s) => vec![Piece::Spline(s.clone())],
        Geometry::Text(t) => text_lines(t),
    }
}

/// A text a TEXT entity per line, each line 5/3 of the height below the
/// one before.
fn text_lines(t: &Text) -> Vec<Piece> {
    let down = Point2::polar(t.rotation).perp() * (-t.height * 5.0 / 3.0);
    t.content
        .split('\n')
        .enumerate()
        .map(|(i, line)| Piece::Text {
            at: p3(t.position + down * i as f64),
            height: t.height,
            rotation: t.rotation,
            value: line.to_owned(),
        })
        .collect()
}

/// An entity in model space with its links to the one before and after.
fn entity(handle: u64, layer: u64, style: u64, piece: &Piece, prev: u64, next: u64) -> Obj {
    let kind = match piece {
        Piece::Point(_) => code::POINT,
        Piece::Line(..) => code::LINE,
        Piece::Circle(..) => code::CIRCLE,
        Piece::Arc(..) => code::ARC,
        Piece::Ellipse { .. } => code::ELLIPSE,
        Piece::Spline(_) => code::SPLINE,
        Piece::Text { .. } => code::TEXT,
    };
    let mut o = Obj::entity(kind, handle, layer, None, prev, next);
    let z = [0.0, 0.0, 1.0];
    let w = &mut o.data;
    match piece {
        Piece::Point(p) => {
            w.bd3(*p).bt(0.0).be(z).bd(0.0);
        }
        Piece::Line(a, b) => {
            let flat = a[2] == 0.0 && b[2] == 0.0;
            w.bit(flat);
            w.rd(a[0]).dd(b[0], a[0]).rd(a[1]).dd(b[1], a[1]);
            if !flat {
                w.rd(a[2]).dd(b[2], a[2]);
            }
            w.bt(0.0).be(z);
        }
        Piece::Circle(c, r) => {
            w.bd3(*c).bd(*r).bt(0.0).be(z);
        }
        Piece::Arc(c, r, start, end) => {
            w.bd3(*c).bd(*r).bt(0.0).be(z).bd(*start).bd(*end);
        }
        Piece::Ellipse {
            center,
            major,
            ratio,
            start,
            end,
        } => {
            w.bd3(*center).bd3(*major).bd3(z);
            w.bd(*ratio).bd(*start).bd(*end);
        }
        Piece::Spline(s) => spline(w, s),
        Piece::Text {
            at,
            height,
            rotation,
            value,
        } => {
            // Data flags: no elevation, no alignment point, no oblique
            // angle, no width factor, generation and alignments the
            // defaults; the rotation when there is one.
            let mut flags = 0x01 | 0x02 | 0x04 | 0x10 | 0x20 | 0x40 | 0x80;
            if *rotation == 0.0 {
                flags |= 0x08;
            }
            w.rc(flags);
            w.rd(at[0]).rd(at[1]);
            w.be(z).bt(0.0);
            if *rotation != 0.0 {
                w.rd(rotation.rem_euclid(TAU));
            }
            w.rd(*height);
            tv(w, value);
            o.h(HARD_POINTER, style);
        }
    }
    o
}

/// A spline: by its control points and knots, or by its fit points.
fn spline(w: &mut BitWriter, s: &Spline) {
    if s.control_points.is_empty() {
        w.bl(2).bl(s.degree as i32);
        w.bd(1e-10).bd3([0.0; 3]).bd3([0.0; 3]);
        w.bl(s.fit_points.len() as i32);
        for p in &s.fit_points {
            w.bd3(p3(*p));
        }
        return;
    }
    let rational = s.is_rational();
    w.bl(1).bl(s.degree as i32);
    w.bit(rational).bit(s.closed).bit(s.periodic);
    w.bd(1e-10).bd(1e-10);
    w.bl(s.knots.len() as i32).bl(s.control_points.len() as i32);
    w.bit(rational);
    for k in &s.knots {
        w.bd(*k);
    }
    for (i, p) in s.control_points.iter().enumerate() {
        w.bd3(p3(*p));
        if rational {
            w.bd(s.weight(i));
        }
    }
}

/// One object's data and handle streams while it is written.
struct Obj {
    handle: u64,
    code: u16,
    entity: bool,
    data: BitWriter,
    handles: BitWriter,
}

impl Obj {
    /// A non-entity object with its owner and persistent reactors.
    fn object(code: u16, handle: u64, owner: u64, reactors: &[u64]) -> Obj {
        let mut o = Obj {
            handle,
            code,
            entity: false,
            data: BitWriter::new(V),
            handles: BitWriter::new(V),
        };
        o.data.bl(reactors.len() as i32);
        o.h(SOFT_POINTER, owner);
        for &r in reactors {
            o.h(SOFT_POINTER, r);
        }
        o.h(HARD_OWNER, 0); // no extension dictionary
        o
    }

    /// An entity on a layer: in model space (`owner` None), else owned by
    /// a block header; linked to the entities before and after it.
    fn entity(code: u16, handle: u64, layer: u64, owner: Option<u64>, prev: u64, next: u64) -> Obj {
        let mut o = Obj {
            handle,
            code,
            entity: true,
            data: BitWriter::new(V),
            handles: BitWriter::new(V),
        };
        o.data.bb(if owner.is_some() { 0 } else { 2 });
        o.data.bl(0); // reactors
        o.data.bit(false); // the links are stored
        o.data.bs(256); // colour by layer
        o.data.bd(1.0); // line type scale
        o.data.bb(0).bb(0); // line type and plot style by layer
        o.data.bs(0); // visible
        o.data.rc(LINEWEIGHT_BYLAYER);
        if let Some(owner) = owner {
            o.h(SOFT_POINTER, owner);
        }
        o.h(HARD_OWNER, 0); // no extension dictionary
        o.h(SOFT_POINTER, prev);
        o.h(SOFT_POINTER, next);
        o.h(HARD_POINTER, layer);
        o
    }

    fn h(&mut self, code: u8, handle: u64) {
        self.handles.handle(code, handle);
    }

    fn tv(&mut self, s: &str) {
        tv(&mut self.data, s);
    }

    /// The object's bytes: its size, the data, the handles and the CRC.
    fn finish(self) -> Vec<u8> {
        let mut head = BitWriter::new(V);
        head.ot(self.code);
        let mut after = BitWriter::new(V);
        after.handle(0, self.handle).bs(0); // the handle, no extended data
        if self.entity {
            after.bit(false); // no graphics
        }
        // The size in bits of everything before the handles, counted from
        // the type on (with the 32 bits of this size).
        let endbit = head.len + 32 + after.len + self.data.len;
        let mut all = head;
        all.rl(endbit as u32);
        all.append(&after);
        all.append(&self.data);
        all.append(&self.handles);
        all.align();
        let mut out = Vec::new();
        write_modular_short(&mut out, all.data.len() as u64);
        out.extend_from_slice(&all.data);
        let crc = crc16(0xC0C1, &out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }
}

/// TV of R2000: a bit short length and the text in the code page.
fn tv(w: &mut BitWriter, s: &str) {
    let mut bytes = encode(s);
    bytes.truncate(i16::MAX as usize);
    w.bs(bytes.len() as i16).bytes(&bytes);
}

/// The characters of code page 1252 at 0x80 to 0x9F (0 where it has none).
pub(crate) const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// A text in code page 1252; other characters as `\U+XXXX`, and `%%`
/// (which starts a control code) as `%%%%%%`.
pub fn encode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut percents = 0;
    for c in s.chars() {
        let u = c as u32;
        if c == '%' {
            percents += 1;
            if percents == 2 {
                // "%%%" is a percent sign: "%%" becomes two of them.
                out.extend_from_slice(b"%%%%%");
                percents = 0;
            } else {
                out.push(b'%');
            }
            continue;
        }
        percents = 0;
        if (0x20..0x7f).contains(&u) || (0xa0..=0xff).contains(&u) {
            out.push(u as u8);
        } else if let Some(i) = CP1252_HIGH
            .iter()
            .position(|&h| h != 0 && u32::from(h) == u)
        {
            out.push(0x80 + i as u8);
        } else if u < 0x20 {
            // Control characters are left out (tabs become spaces).
            if c == '\t' {
                out.push(b' ');
            }
        } else {
            out.extend_from_slice(format!("\\U+{u:04X}").as_bytes());
        }
    }
    out
}

/// A text read back from the code page (as `latin1` gives it): the code
/// page's characters at 0x80 to 0x9F, `\U+XXXX`, and `%%%` a percent sign.
pub fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\'
            && chars.get(i + 1) == Some(&'U')
            && chars.get(i + 2) == Some(&'+')
            && i + 7 <= chars.len()
        {
            let hex: String = chars[i + 3..i + 7].iter().collect();
            if let Some(d) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(d);
                i += 7;
                continue;
            }
        }
        if c == '%' && chars.get(i + 1) == Some(&'%') && chars.get(i + 2) == Some(&'%') {
            out.push('%');
            i += 3;
            continue;
        }
        let u = c as u32;
        if (0x80..0xa0).contains(&u) {
            let h = CP1252_HIGH[(u - 0x80) as usize];
            out.push(char::from_u32(u32::from(h)).filter(|_| h != 0).unwrap_or(c));
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// The Julian day of a time (seconds since 1970) and the milliseconds
/// into it.
pub(crate) fn julian(seconds: f64) -> (i32, i32) {
    let jd = seconds / 86_400.0 + 2_440_587.5;
    let day = jd.floor();
    let ms = ((jd - day) * 86_400_000.0).round().min(86_399_999.0);
    (day as i32, ms as i32)
}

/// FNV-1a, 64 bits: identifiers from the drawing's content.
pub(crate) struct Fnv(pub(crate) u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub(crate) fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

pub(crate) fn guid(a: u64, b: u64) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xffff,
        b >> 48,
        b & 0xffff_ffff_ffff
    )
}

/// The handles the header variables of R2000 name: the current layer and
/// styles, the table controls (blocks, layers, text styles, line types,
/// views, UCSs, viewports, applications, dimension styles, viewport
/// entity headers), the named dictionaries, the spaces' block records and
/// the standard line types.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct HeaderHandles {
    pub layer: u64,
    pub text_style: u64,
    pub linetype: u64,
    pub dim_style: u64,
    pub mline_style: u64,
    pub controls: [u64; 10],
    pub groups: u64,
    pub mline_styles: u64,
    pub named_objects: u64,
    pub layouts: u64,
    pub plot_settings: u64,
    pub plot_styles: u64,
    pub paper: u64,
    pub model: u64,
    pub by_layer: u64,
    pub by_block: u64,
    pub continuous: u64,
    /// The dimension variables' text style (DIMTXSTY).
    pub dim_text_style: u64,
    /// The dictionaries of materials and colors (R2004 on) and of visual
    /// styles (R2007 on), 0 for none.
    pub materials: u64,
    pub colors: u64,
    pub visual_styles: u64,
}

/// The values of the header variables of R2000 that differ from drawing
/// to drawing; the others are a metric drawing's defaults.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeaderR2000 {
    pub handles: HeaderHandles,
    /// The Julian day and the milliseconds into it (creation and update).
    pub day: i32,
    pub ms: i32,
    pub seed: u64,
    /// The model space's and the paper space's limits.
    pub limits: ([f64; 2], [f64; 2]),
    pub paper_limits: ([f64; 2], [f64; 2]),
    /// The model space's extents.
    pub extents: Option<([f64; 3], [f64; 3])>,
    /// The model space's base point, `$INSBASE` (mitcad#5192).
    pub insbase: [f64; 3],
    pub insunits: i16,
    /// FINGERPRINTGUID and VERSIONGUID.
    pub guid: [String; 2],
    pub ltscale: f64,
    pub text_size: f64,
    /// `$XCLIPFRAME` (mitcad#5215): 0 no clip frame, 1 shown and plotted,
    /// 2 shown and not plotted.
    pub xclipframe: u8,
    /// `$SPLINESEGS` and `$SPLINETYPE` (mitcad#5320): a polyline's spline
    /// fit's points to a frame segment (8, negative values too) and its
    /// type (5 quadratic, 6 cubic, the default).
    pub splinesegs: i16,
    pub splinetype: i16,
}

/// The header variables (chapter 9) of R2000, from the sentinel to the
/// end sentinel.
pub(crate) fn header_r2000(p: &HeaderR2000) -> Vec<u8> {
    header_vars(p, V)
}

/// The header variables' streams while they are written: from R2007 on
/// the texts go to a string stream and the handles to a handle stream
/// after the data; before, all three are the data.
struct Vars {
    v: Version,
    data: BitWriter,
    strings: BitWriter,
    handles: BitWriter,
}

impl Vars {
    fn bits(&mut self, values: &[bool]) {
        for &b in values {
            self.data.bit(b);
        }
    }
    fn text(&mut self, s: &str) {
        if self.v >= Version::R2007 {
            self.strings.text16(s);
        } else {
            tv(&mut self.data, s);
        }
    }
    fn h(&mut self, code: u8, handle: u64) {
        if self.v >= Version::R2007 {
            self.handles.handle(code, handle);
        } else {
            self.data.handle(code, handle);
        }
    }
    fn null(&mut self) {
        self.h(HARD_POINTER, 0);
    }
    /// A color by its index (R2004 on in its RGB form, the index 0: 0xC0
    /// by layer, 0xC1 by block, 0xC3 and an index).
    fn cmc(&mut self, index: i16) {
        self.data
            .bs(if self.v >= Version::R2004 { 0 } else { index });
        if self.v >= Version::R2004 {
            let value = match index {
                256 => 0xC000_0000u32,
                0 => 0xC100_0000,
                i => 0xC300_0000 | (i.unsigned_abs() as u32 & 0xff),
            };
            self.data.bl(value as i32).rc(0);
        }
    }
}

/// The header variables (chapter 9) of a version from R2000 on, from the
/// sentinel to the end sentinel: those of [`HeaderR2000`] from it, the
/// others a metric drawing's defaults.
pub(crate) fn header_vars(p: &HeaderR2000, v: Version) -> Vec<u8> {
    use Version::*;
    let hh = &p.handles;
    let mut w = Vars {
        v,
        data: BitWriter::new(v),
        strings: BitWriter::new(v),
        handles: BitWriter::new(v),
    };
    if v >= R2013 {
        w.data.bll(0); // REQUIREDVERSIONS
    }
    w.data
        .bd(crate::header::FIRST_VALUE)
        .bd(1.0)
        .bd(1.0)
        .bd(1.0);
    for _ in 0..4 {
        w.text("");
    }
    w.data.bl(24).bl(0);
    if v < R2004 {
        w.null(); // the current viewport entity header
    }
    w.bits(&[true, true]); // DIMASO DIMSHO
    // PLINEGEN ORTHOMODE REGENMODE FILLMODE QTEXTMODE PSLTSCALE LIMCHECK
    w.bits(&[false, false, true, true, false, true, false]);
    if v >= R2004 {
        w.bits(&[false]);
    }
    w.bits(&[true, false, false, false]); // USRTIMER SKPOLY ANGDIR SPLFRAME
    w.bits(&[false, true]); // MIRRTEXT WORLDVIEW
    w.bits(&[true, false, true]); // TILEMODE PLIMCHECK VISRETAIN
    w.bits(&[false, false]); // DISPSILH PELLIPSE
    w.data.bs(1); // PROXYGRAPHICS
    // TREEDEPTH LUNITS LUPREC AUNITS AUPREC
    for x in [3020, 2, 4, 0, 0] {
        w.data.bs(x);
    }
    w.data.bs(1).bs(0); // ATTMODE PDMODE
    if v >= R2004 {
        w.data.bl(0).bl(0).bl(0);
    }
    // USERI1-5 SPLINESEGS SURFU SURFV SURFTYPE SURFTAB1 SURFTAB2
    // SPLINETYPE: the spline fit's two the drawing's (mitcad#5320).
    let spline = [0, 0, 0, 0, 0, p.splinesegs, 6, 6, 6, 6, 6, p.splinetype];
    // SHADEDGE SHADEDIF UNITMODE MAXACTVP ISOLINES CMLJUST TEXTQLTY
    for x in spline.into_iter().chain([3, 70, 0, 64, 4, 0, 50]) {
        w.data.bs(x);
    }
    // LTSCALE TEXTSIZE TRACEWID SKETCHINC FILLETRAD THICKNESS ANGBASE
    // PDSIZE PLINEWID USERR1-5 CHAMFERA-D FACETRES CMLSCALE CELTSCALE
    for x in [
        p.ltscale,
        p.text_size,
        1.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.5,
        1.0,
        1.0,
    ] {
        w.data.bd(x);
    }
    // MENUNAME: in every version (from R2007 on in the string stream,
    // where drawings of the format's own program have 14 texts in R2010
    // and R2018 with it; the reader skips texts there).
    w.text(if v >= R2007 { "." } else { "acad" });
    // TDCREATE TDUPDATE (day, milliseconds), TDINDWG TDUSRTIMER
    w.data.bl(p.day).bl(p.ms).bl(p.day).bl(p.ms);
    if v >= R2004 {
        w.data.bl(0).bl(0).bl(0);
    }
    w.data.bl(0).bl(0).bl(0).bl(0);
    w.cmc(256); // CECOLOR: by layer
    w.data.handle(0, p.seed); // HANDSEED
    w.h(HARD_POINTER, hh.layer); // CLAYER
    w.h(HARD_POINTER, hh.text_style); // TEXTSTYLE
    w.h(HARD_POINTER, hh.linetype); // CELTYPE
    if v >= R2007 {
        w.null(); // CMATERIAL
    }
    w.h(HARD_POINTER, hh.dim_style); // DIMSTYLE
    w.h(HARD_POINTER, hh.mline_style); // CMLSTYLE
    w.data.bd(0.0); // PSVPSCALE
    let origin = [0.0; 3];
    let x = [1.0, 0.0, 0.0];
    let y = [0.0, 1.0, 0.0];
    // Paper space, then model space: INSBASE EXTMIN EXTMAX LIMMIN LIMMAX
    // ELEVATION UCSORG UCSXDIR UCSYDIR UCSNAME, the orthographic UCS's
    // reference, view and base, and the six orthographic origins.
    let paper = (origin, ([1e20; 3], [-1e20; 3]), p.paper_limits);
    let model = (
        p.insbase,
        p.extents.unwrap_or(([1e20; 3], [-1e20; 3])),
        p.limits,
    );
    for (base, (min, max), (lo, hi)) in [paper, model] {
        w.data.bd3(base).bd3(min).bd3(max);
        w.data.rd(lo[0]).rd(lo[1]).rd(hi[0]).rd(hi[1]);
        w.data.bd(0.0).bd3(origin).bd3(x).bd3(y);
        w.null();
        w.null();
        w.data.bs(0);
        w.null();
        for _ in 0..6 {
            w.data.bd3(origin);
        }
    }
    w.text(""); // DIMPOST
    w.text(""); // DIMAPOST
    // DIMSCALE DIMASZ DIMEXO DIMDLI DIMEXE DIMRND DIMDLE DIMTP DIMTM
    for x in [1.0, 2.5, 0.625, 3.75, 1.25, 0.0, 0.0, 0.0, 0.0] {
        w.data.bd(x);
    }
    if v >= R2007 {
        // DIMFXL DIMJOGANG DIMTFILL DIMTFILLCLR
        w.data.bd(1.0).bd(std::f64::consts::FRAC_PI_4).bs(0);
        w.cmc(0);
    }
    w.bits(&[false; 6]); // DIMTOL DIMLIM DIMTIH DIMTOH DIMSE1 DIMSE2
    w.data.bs(1).bs(8).bs(0); // DIMTAD DIMZIN DIMAZIN
    if v >= R2007 {
        w.data.bs(0); // DIMARCSYM
    }
    // DIMTXT DIMCEN DIMTSZ DIMALTF DIMLFAC DIMTVP DIMTFAC DIMGAP
    for x in [2.5, 2.5, 0.0, 0.0394, 1.0, 0.0, 1.0, 0.625] {
        w.data.bd(x);
    }
    w.data.bd(0.0).bit(false).bs(3); // DIMALTRND DIMALT DIMALTD
    w.bits(&[true, false, false, false]); // DIMTOFL DIMSAH DIMTIX DIMSOXD
    for _ in 0..3 {
        w.cmc(0); // DIMCLRD DIMCLRE DIMCLRT
    }
    // DIMADEC DIMDEC DIMTDEC DIMALTU DIMALTTD DIMAUNIT DIMFRAC DIMLUNIT
    // DIMDSEP DIMTMOVE DIMJUST
    for x in [0, 2, 2, 2, 3, 0, 0, 2, 44, 0, 0] {
        w.data.bs(x);
    }
    w.bits(&[false, false]); // DIMSD1 DIMSD2
    w.data.bs(0).bs(8).bs(0).bs(0); // DIMTOLJ DIMTZIN DIMALTZ DIMALTTZ
    w.data.bit(false).bs(3); // DIMUPT DIMATFIT
    if v >= R2007 {
        w.data.bit(false); // DIMFXLON
    }
    if v >= R2010 {
        // DIMTXTDIRECTION DIMALTMZF DIMALTMZS DIMMZF DIMMZS
        w.data.bit(false).bd(100.0);
        w.text("");
        w.data.bd(100.0);
        w.text("");
    }
    w.h(HARD_POINTER, hh.dim_text_style); // DIMTXSTY
    for _ in 0..4 {
        w.null(); // DIMLDRBLK DIMBLK DIMBLK1 DIMBLK2
    }
    if v >= R2007 {
        for _ in 0..3 {
            w.null(); // DIMLTYPE DIMLTEX1 DIMLTEX2
        }
    }
    w.data.bs(-2).bs(-2); // DIMLWD DIMLWE
    // The table controls; the viewport entity headers' until R2000.
    let controls = if v <= R2000 { 10 } else { 9 };
    for control in &hh.controls[..controls] {
        w.h(HARD_OWNER, *control);
    }
    w.h(HARD_POINTER, hh.groups);
    w.h(HARD_POINTER, hh.mline_styles);
    w.h(HARD_OWNER, hh.named_objects);
    w.data.bs(1).bs(70); // TSTACKALIGN TSTACKSIZE
    w.text(""); // HYPERLINKBASE
    w.text(""); // STYLESHEET
    w.h(HARD_POINTER, hh.layouts);
    w.h(HARD_POINTER, hh.plot_settings);
    w.h(HARD_POINTER, hh.plot_styles);
    if v >= R2004 {
        // The materials' and the colors' dictionaries (none: null).
        w.h(HARD_POINTER, hh.materials);
        w.h(HARD_POINTER, hh.colors);
    }
    if v >= R2007 {
        w.h(HARD_POINTER, hh.visual_styles);
    }
    if v >= R2013 {
        w.null(); // an unknown dictionary
    }
    // CELWEIGHT by layer, line weights shown (`$LWDISPLAY` on: 0x0200
    // clear, so the layers' weights show when the file is opened,
    // mitcad#5403), long names, plot styles by colour.
    w.data.bl(i32::from(LINEWEIGHT_BYLAYER) | 0x0800 | 0x2000);
    w.data.bs(p.insunits);
    w.data.bs(0); // CEPSNTYPE: by layer
    w.text(&p.guid[0]); // FINGERPRINTGUID
    w.text(&p.guid[1]); // VERSIONGUID
    if v >= R2004 {
        // SORTENTS INDEXCTL HIDETEXT XCLIPFRAME DIMASSOC HALOGAP
        for x in [127u8, 0, 1, p.xclipframe, 2, 0] {
            w.data.rc(x);
        }
        w.data.bs(257).bs(257); // OBSCUREDCOLOR INTERSECTIONCOLOR
        w.data.rc(0).rc(0); // OBSCUREDLTYPE INTERSECTIONDISPLAY
        w.text(""); // PROJECTNAME
    }
    w.h(HARD_POINTER, hh.paper);
    w.h(HARD_POINTER, hh.model);
    w.h(HARD_POINTER, hh.by_layer);
    w.h(HARD_POINTER, hh.by_block);
    w.h(HARD_POINTER, hh.continuous);
    if v >= R2007 {
        // CAMERADISPLAY, two unknown longs and a real, STEPSPERSEC
        // STEPSIZE 3DDWFPREC LENSLENGTH CAMERAHEIGHT SOLIDHIST SHOWHIST
        // PSOLWIDTH PSOLHEIGHT LOFTANG1 LOFTANG2 LOFTMAG1 LOFTMAG2
        // LOFTPARAM LOFTNORMALS LATITUDE LONGITUDE NORTHDIRECTION
        // TIMEZONE LIGHTGLYPHDISPLAY TILEMODELIGHTSYNCH DWFFRAME DGNFRAME
        // REALWORLDSCALE INTERFERECOLOR INTERFEREOBJVS INTERFEREVPVS
        // DRAGVS CSHADOW SHADOWPLANELOCATION
        w.data.bit(false).bl(0).bl(10).bd(1.0);
        w.data.bd(2.0).bd(6.0).bd(2.0).bd(50.0).bd(0.0);
        w.data.rc(1).rc(1);
        w.data.bd(0.25).bd(4.0);
        w.data.bd(FRAC_PI_2).bd(FRAC_PI_2).bd(0.0).bd(0.0);
        w.data.bs(7).rc(1);
        w.data.bd(37.795).bd(-122.394).bd(0.0);
        w.data.bl(-8000);
        w.data.rc(1).rc(1).rc(2).rc(0);
        w.data.bit(true);
        w.cmc(1);
        w.null();
        w.null();
        w.null();
        w.data.rc(0).bd(0.0);
    }
    if v < R2007 {
        // Four shorts of R14 on that readers do not need (gone in R2007).
        w.data.bs(0).bs(0).bs(0).bs(0);
    }
    let Vars {
        data,
        strings,
        handles,
        ..
    } = w;
    let mut body = BitWriter::new(v);
    if v >= R2007 {
        // The size in bits up to the handles, counted from its own field,
        // then the data, the strings with their size and flag.
        let mut rest = data;
        rest.append(&strings);
        rest.rs(strings.len as u16).bit(true);
        body.rl((rest.len + 32) as u32);
        body.append(&rest);
        body.append(&handles);
    } else {
        body = data;
    }
    body.align();
    let mut out = HEADER_SENTINEL.to_vec();
    out.extend_from_slice(&(body.data.len() as u32).to_le_bytes());
    if (matches!(v, R2010 | R2013) && crate::header::maintenance_of(v) > 3) || v >= R2018 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&body.data);
    let crc = crc16(0xC0C1, &out[16..]);
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&HEADER_END_SENTINEL);
    out
}

/// The start and end sentinels of the preview (the specification's 14.2).
const PREVIEW_SENTINEL: [u8; 16] = [
    0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28, 0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B,
];
const PREVIEW_END_SENTINEL: [u8; 16] = [
    0xE0, 0xDA, 0x92, 0xF8, 0x2B, 0xC9, 0xD7, 0xD7, 0x62, 0xA8, 0x35, 0xC0, 0x62, 0xBB, 0xEF, 0xD4,
];

/// The file: the file header with five section locators, the header
/// variables (as [`header_r2000`] writes them), the classes, the padding,
/// the objects, the object map, the object free space record (its date the
/// Julian day and milliseconds `date`), the template record (`metric` the
/// measurement) and the (empty) preview.
pub(crate) fn assemble_r2000(
    header: Vec<u8>,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    date: (i32, i32),
    metric: bool,
) -> Vec<u8> {
    const LOCATORS: usize = 5;
    let classes = crate::classes::write_counted(classes, objects, V);
    let header_at = 0x19 + 9 * LOCATORS + 2 + 16;
    let classes_at = header_at + header.len();
    // 0x200 bytes of padding after the classes (R13C3 on).
    let objects_at = classes_at + classes.len() + 0x200;
    let (object_data, map) = crate::objmap::object_stream(objects, Vec::new(), objects_at as u64);
    let map_at = objects_at + object_data.len();
    let map_bytes = crate::objmap::write(&map);
    let free_at = map_at + map_bytes.len();
    // The object free space record (chapter 21 and 25).
    let mut free = Vec::new();
    free.extend_from_slice(&0u32.to_le_bytes());
    free.extend_from_slice(&(map.len() as u32 + 3).to_le_bytes());
    free.extend_from_slice(&date.0.to_le_bytes());
    free.extend_from_slice(&date.1.to_le_bytes());
    free.extend_from_slice(&(objects_at as u32).to_le_bytes());
    free.push(4);
    for v in [0x32u32, 0, 0x64, 0, 0x200, 0, 0xffff_ffff, 0] {
        free.extend_from_slice(&v.to_le_bytes());
    }
    debug_assert_eq!(free.len(), 53);
    let template_at = free_at + free.len();
    // The template record: no description, MEASUREMENT.
    let mut template = 0u16.to_le_bytes().to_vec();
    template.extend_from_slice(&u16::from(metric).to_le_bytes());
    let preview_at = template_at + template.len();

    let mut out = Vec::new();
    out.extend_from_slice(V.id().as_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 1]);
    out.extend_from_slice(&(preview_at as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&30u16.to_le_bytes()); // ANSI 1252
    out.extend_from_slice(&(LOCATORS as u32).to_le_bytes());
    for (n, at, size) in [
        (0u8, header_at, header.len()),
        (1, classes_at, classes.len()),
        (2, map_at, map_bytes.len()),
        (3, free_at, free.len()),
        (4, template_at, template.len()),
    ] {
        out.push(n);
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&(size as u32).to_le_bytes());
    }
    let crc = crc16(0, &out) ^ 0x3CC4;
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&FILE_HEADER_END_SENTINEL);
    debug_assert_eq!(out.len(), header_at);
    out.extend(header);
    out.extend(classes);
    out.resize(objects_at, 0);
    out.extend(object_data);
    out.extend(map_bytes);
    out.extend(free);
    out.extend(template);
    out.extend_from_slice(&PREVIEW_SENTINEL);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.push(0); // no images
    out.extend_from_slice(&PREVIEW_END_SENTINEL);
    out
}

/// The drawing's own version number in the file header and the
/// auxiliary header (0x19 for R2004 to 0x21 for R2018).
pub(crate) fn version_number(v: Version) -> u8 {
    match v {
        Version::R2004 => 0x19,
        Version::R2007 => 0x1b,
        Version::R2010 => 0x1d,
        Version::R2013 => 0x1f,
        _ => 0x21,
    }
}

/// A text of the small sections of R2004 on: a 16-bit length counting the
/// closing zero, then the characters with it (UTF-16 from R2007 on).
fn small_text(out: &mut Vec<u8>, v: Version, s: &str) {
    if v >= Version::R2007 {
        let units: Vec<u16> = s.encode_utf16().chain([0]).collect();
        out.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
    } else {
        let bytes: Vec<u8> = encode(s).into_iter().chain([0]).collect();
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend(bytes);
    }
}

fn le16(out: &mut Vec<u8>, x: u16) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn le32(out: &mut Vec<u8>, x: u32) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn le64(out: &mut Vec<u8>, x: u64) {
    out.extend_from_slice(&x.to_le_bytes());
}

/// A data section of a file of R2004 on.
pub(crate) struct DataSection {
    pub name: &'static str,
    pub data: Vec<u8>,
    /// Its id in the section map (the sections' own numbers: the header
    /// variables 1 to the summary 9, the others after it).
    pub id: u32,
    /// Its pages' size: 0x7400 for a compressed section, the data rounded
    /// up to 0x80 bytes in one page for a plain one.
    pub page: usize,
    pub compressed: bool,
    /// 2 for the file dependencies, as drawings of the format's own
    /// program mark them; 0 for the others.
    pub encrypted: u32,
}

impl DataSection {
    fn packed(name: &'static str, data: Vec<u8>, id: u32) -> DataSection {
        DataSection {
            name,
            data,
            id,
            page: crate::container::MAX_PAGE_SIZE,
            compressed: true,
            encrypted: 0,
        }
    }

    fn plain(name: &'static str, data: Vec<u8>, id: u32, encrypted: u32) -> DataSection {
        DataSection {
            page: data.len().div_ceil(0x80).max(1) * 0x80,
            name,
            data,
            id,
            compressed: false,
            encrypted,
        }
    }
}

/// The summary information (R2007 on): eight empty texts (title, subject,
/// author, keywords, comments, last saved by, revision, hyperlink base),
/// the editing time, the creation and update dates, no properties.
fn summary_info(v: Version, date: (i32, i32)) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..8 {
        small_text(&mut out, v, "");
    }
    for x in [0, 0, date.0, date.1, date.0, date.1] {
        le32(&mut out, x as u32);
    }
    le16(&mut out, 0);
    le32(&mut out, 0);
    le32(&mut out, 0);
    out
}

/// An empty preview: its sentinels around the size 1 and no images.
fn empty_preview() -> Vec<u8> {
    let mut out = PREVIEW_SENTINEL.to_vec();
    le32(&mut out, 1);
    out.push(0);
    out.extend_from_slice(&PREVIEW_END_SENTINEL);
    out
}

/// The application information (R2007 on): the list's name and its three
/// entries (the program's name and version, a comment, the product
/// information), each after 16 bytes of zeros where the format's own
/// program writes a checksum, as other writers' drawings have them.
fn app_info(v: Version) -> Vec<u8> {
    let mut out = Vec::new();
    le32(&mut out, 2);
    small_text(&mut out, v, "AppInfoDataList");
    le32(&mut out, 3);
    let version = mitcad_appinfo::version();
    for text in [
        format!("MitCad {version}"),
        "This file was last saved by MitCad.".to_string(),
        format!(
            "<ProductInformation name =\"MitCad\" build_version=\"{version}\" \
             registry_version=\"{version}\" install_id_string=\"MitCad\" \
             registry_localeID=\"1033\"/>"
        ),
    ] {
        out.extend_from_slice(&[0; 16]);
        small_text(&mut out, v, &text);
    }
    out
}

/// The auxiliary header (the specification's 5.5, as drawings of R2004 to
/// R2018 have it): the versions, one save, the dates and the handle seed.
/// The maintenance release is a 32-bit field from R2018 on.
fn aux_header(v: Version, date: (i32, i32), seed: u64) -> Vec<u8> {
    let number = u16::from(version_number(v));
    let maintenance = crate::header::maintenance_of(v);
    let wide = v >= Version::R2018;
    let version_pair = |out: &mut Vec<u8>| {
        le16(out, number);
        if wide {
            le32(out, u32::from(maintenance));
        } else {
            le16(out, u16::from(maintenance));
        }
    };
    let mut out = vec![0xff, 0x77, 0x01];
    version_pair(&mut out);
    le32(&mut out, 1); // saves
    le32(&mut out, 0xffff_ffff);
    le16(&mut out, 1); // saves, first part
    le16(&mut out, 0); // second part
    le32(&mut out, 0);
    version_pair(&mut out); // created by
    version_pair(&mut out); // saved by
    for x in [5, 0x893, 5, 0x893, 0, 1] {
        le16(&mut out, x);
    }
    out.resize(out.len() + 20, 0);
    for x in [date.0, date.1, date.0, date.1] {
        le32(&mut out, x as u32);
    }
    le32(
        &mut out,
        u32::try_from(seed).unwrap_or(u32::MAX).min(0x7fff_ffff),
    );
    le32(&mut out, 0); // plot date
    le16(&mut out, 0);
    le16(&mut out, 1); // saves, first part
    for x in [0u32, 0, 0, 1, 0, 0, 0] {
        le32(&mut out, x); // the fourth: saves
    }
    out.resize(out.len() + if wide { 10 } else { 4 }, 0);
    debug_assert_eq!(out.len(), if wide { 0x87 } else { 0x7b });
    out
}

/// The object free space record: the object count, the update date and
/// the fixed fields drawings have; 32-bit fields with the objects' offset
/// to R2007 (the specification's form), 64-bit ones from R2010 on.
fn object_free_space(v: Version, objects: usize, date: (i32, i32)) -> Vec<u8> {
    let wide = v >= Version::R2010;
    let mut out = Vec::new();
    let field = |out: &mut Vec<u8>, x: u64| {
        if wide {
            le64(out, x);
        } else {
            le32(out, x as u32);
        }
    };
    field(&mut out, 0);
    field(&mut out, objects as u64);
    le32(&mut out, date.0 as u32);
    le32(&mut out, date.1 as u32);
    if !wide {
        le32(&mut out, 0); // the objects' offset
    }
    out.push(4);
    for x in [0x32u64, 0, 0x64, 0, 0x200, 0, 0xffff_ffff, 0] {
        field(&mut out, x);
    }
    debug_assert_eq!(out.len(), if wide { 0x59 } else { 0x35 });
    out
}

/// What a file of R2004 on holds.
#[derive(Clone, Copy)]
pub(crate) struct Content<'a> {
    pub classes: &'a [Class],
    /// The objects' bytes, by handle.
    pub objects: &'a BTreeMap<u64, Vec<u8>>,
    /// The bodies the data storage keeps (R2013 on), by their entities'
    /// handles in rising order.
    pub bodies: &'a [(u64, Vec<u8>)],
}

/// The data sections of a file of R2004 on, in the order of their pages:
/// the summary and the application information (R2007 on), an empty
/// preview, no file dependencies, the data storage (R2013 on, with the
/// bodies it keeps), the revision history, the objects, the free space and
/// template records, the object map, the classes, the auxiliary header and
/// the header variables.
pub(crate) fn data_sections(
    v: Version,
    header: Vec<u8>,
    content: &Content,
    date: (i32, i32),
    metric: bool,
    seed: u64,
) -> Vec<DataSection> {
    use crate::container as c;
    let Content {
        classes,
        objects,
        bodies,
    } = *content;
    // The objects start with 0x0dca.
    let (object_data, map) =
        crate::objmap::object_stream(objects, 0x0dcau32.to_le_bytes().to_vec(), 0);
    let mut deps = Vec::new();
    le32(&mut deps, 0); // no features
    le32(&mut deps, 0); // no files
    // The revision history: one revision from R2007 on, three zeros in
    // R2004 (as drawings have them).
    let mut revisions = Vec::new();
    let history: &[u32] = if v >= Version::R2007 {
        &[0, 0, 1, 0]
    } else {
        &[0, 0, 0]
    };
    for x in history {
        le32(&mut revisions, *x);
    }
    // The template record: an empty description (from R2007 on with its
    // closing zero), MEASUREMENT.
    let mut template = Vec::new();
    if v >= Version::R2007 {
        small_text(&mut template, v, "");
    } else {
        le16(&mut template, 0);
    }
    le16(&mut template, u16::from(metric));
    let mut out = Vec::new();
    // The ids of the header variables to the revision history are fixed
    // (1 to 8); the others follow in this order (the summary 9 when it is
    // written). R2004's summary and application information are left out,
    // as other writers' R2004 drawings leave them (their texts are 8-bit
    // there).
    let mut id = 8;
    let mut next = || {
        id += 1;
        id
    };
    let summary = (v >= Version::R2007)
        .then(|| DataSection::plain("AcDb:SummaryInfo", summary_info(v, date), next(), 0));
    let preview = DataSection::plain("AcDb:Preview", empty_preview(), next(), 0);
    let app =
        (v >= Version::R2007).then(|| DataSection::plain("AcDb:AppInfo", app_info(v), next(), 0));
    let storage = (v >= Version::R2013)
        .then(|| DataSection::packed(c::DATA_STORAGE, crate::datastore::write(bodies), next()));
    let deps = DataSection::plain("AcDb:FileDepList", deps, next(), 2);
    // In the order of the pages of the format's own drawings.
    out.extend(summary);
    out.push(preview);
    out.extend(app);
    out.push(deps);
    out.extend(storage);
    out.extend([
        DataSection::packed("AcDb:RevHistory", revisions, 8),
        DataSection::packed(c::OBJECTS, object_data, 7),
        DataSection::packed(
            "AcDb:ObjFreeSpace",
            object_free_space(v, map.len(), date),
            6,
        ),
        DataSection::packed("AcDb:Template", template, 5),
        DataSection::packed(c::HANDLES, crate::objmap::write(&map), 4),
        DataSection::packed(
            c::CLASSES,
            crate::classes::write_counted(classes, objects, v),
            3,
        ),
        DataSection::packed("AcDb:AuxHeader", aux_header(v, date, seed), 2),
        DataSection::packed(c::HEADER, header, 1),
    ]);
    out
}

/// A system page of R2004 on (the section map, the page map): its type,
/// sizes, compression and checksum, then its compressed data, padded to 32
/// bytes.
fn r2004_system_page(kind: u32, data: &[u8]) -> Vec<u8> {
    let compressed = crate::lz::compress(data);
    let mut out = Vec::new();
    for x in [kind, data.len() as u32, compressed.len() as u32, 2, 0] {
        le32(&mut out, x);
    }
    let sum = page_checksum(page_checksum(0, &out), &compressed);
    out[16..20].copy_from_slice(&sum.to_le_bytes());
    out.extend(compressed);
    out.resize(out.len().div_ceil(0x20) * 0x20, 0);
    out
}

/// The R2004 and later file but R2007's (the specification's chapter 4):
/// the file header with its masked data, the data pages of every section
/// of [`data_sections`] (each page of a compressed section holds the whole
/// page size, its end zeros, as the format's own program writes them), the
/// section map, the page map stored without its padding, an empty system
/// page header and the copy of the header data at the end.
pub(crate) fn assemble_r2004(
    v: Version,
    header: Vec<u8>,
    content: &Content,
    date: (i32, i32),
    metric: bool,
    seed: u64,
) -> Vec<u8> {
    use crate::container as c;
    let maintenance = crate::header::maintenance_of(v);
    let number = version_number(v);
    let sections = data_sections(v, header, content, date, metric, seed);
    // The data pages, numbered from 1, from 0x100 on.
    let mut pages: Vec<Vec<u8>> = Vec::new();
    let mut address = 0x100u64;
    let mut listed: Vec<Vec<(u32, u32, u64)>> = Vec::new();
    let mut first_page: BTreeMap<&str, u64> = BTreeMap::new();
    for section in &sections {
        let mut list = Vec::new();
        for (k, chunk) in section.data.chunks(section.page).enumerate() {
            let number = pages.len() as u32 + 1;
            let mut raw = chunk.to_vec();
            raw.resize(section.page, 0);
            let stored = if section.compressed {
                crate::lz::compress(&raw)
            } else {
                raw
            };
            let start = (k * section.page) as u64;
            let mut head = [0u32; 8];
            head[0] = c::DATA_PAGE_TYPE;
            head[1] = section.id;
            head[2] = stored.len() as u32;
            head[3] = (32 + stored.len()).div_ceil(0x20) as u32 * 0x20;
            head[4] = start as u32;
            head[5] = (start >> 32) as u32;
            // The data's checksum, then the header's with it as the seed.
            head[7] = page_checksum(0, &stored);
            let plain_head: Vec<u8> = head.iter().flat_map(|h| h.to_le_bytes()).collect();
            head[6] = page_checksum(head[7], &plain_head);
            let mask = 0x4164_536b_u32 ^ address as u32;
            let mut bytes = Vec::new();
            for h in head {
                le32(&mut bytes, h ^ mask);
            }
            bytes.extend(stored);
            bytes.resize(bytes.len().div_ceil(0x20) * 0x20, 0);
            list.push((number, head[2], start));
            first_page.entry(section.name).or_insert(address);
            address += bytes.len() as u64;
            pages.push(bytes);
        }
        listed.push(list);
    }
    // The section map: an unnamed empty section, then the others from the
    // highest id down.
    let mut order: Vec<usize> = (0..sections.len()).collect();
    order.sort_by_key(|k| std::cmp::Reverse(sections[*k].id));
    let mut smap = Vec::new();
    let count = sections.len() as u32 + 1;
    for x in [count, 2, 0x7400, 0, count] {
        le32(&mut smap, x);
    }
    let describe =
        |smap: &mut Vec<u8>, name: &str, size: u64, fields: [u32; 4], list: &[(u32, u32, u64)]| {
            le64(smap, size);
            let [page, compressed, id, encrypted] = fields;
            for x in [list.len() as u32, page, 1, compressed, id, encrypted] {
                le32(smap, x);
            }
            let mut n = name.as_bytes().to_vec();
            n.resize(64, 0);
            smap.extend(n);
            for (number, size, start) in list {
                le32(smap, *number);
                le32(smap, *size);
                le64(smap, *start);
            }
        };
    describe(&mut smap, "", 0, [0x7400, 2, 0, 0], &[]);
    for k in order {
        let s = &sections[k];
        let compressed = if s.compressed { 2 } else { 1 };
        describe(
            &mut smap,
            s.name,
            s.data.len() as u64,
            [s.page as u32, compressed, s.id, s.encrypted],
            &listed[k],
        );
    }
    let section_map_id = pages.len() as u32 + 1;
    let section_map = r2004_system_page(c::SECTION_MAP_TYPE, &smap);
    let page_map_id = section_map_id + 1;
    // The page map lists every page with its size, itself too; its size
    // depends on its own length, so it is made until it settles.
    let page_map = |own: u32| {
        let mut m = Vec::new();
        for (k, bytes) in pages.iter().enumerate() {
            le32(&mut m, k as u32 + 1);
            le32(&mut m, bytes.len() as u32);
        }
        for (n, size) in [
            (section_map_id, section_map.len() as u32),
            (page_map_id, own),
        ] {
            le32(&mut m, n);
            le32(&mut m, size);
        }
        r2004_system_page(c::PAGE_MAP_TYPE, &m)
    };
    let mut pm = page_map(0);
    for _ in 0..3 {
        pm = page_map(pm.len() as u32);
    }
    let section_map_at = address;
    let page_map_at = section_map_at + section_map.len() as u64;
    // The page map is stored without its padding; an empty system page
    // header and the header data's copy follow it.
    let stored_map = 0x14 + u32::from_le_bytes([pm[8], pm[9], pm[10], pm[11]]) as usize;
    let end = page_map_at + pm.len() as u64;
    let second = page_map_at + stored_map as u64 + 0x14;
    // The file header.
    let page_address = |name: &str| first_page.get(name).map_or(0, |a| *a as u32 + 0x20);
    let mut out = Vec::new();
    out.extend_from_slice(v.id().as_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, maintenance, 3]);
    le32(&mut out, page_address("AcDb:Preview"));
    out.extend_from_slice(&[number, maintenance]);
    le16(&mut out, 30); // ANSI 1252
    // The version of the application that wrote the file (none in the
    // drawings of R2018).
    if v >= Version::R2018 {
        out.extend_from_slice(&[0, 0, 0]);
    } else {
        out.extend_from_slice(&[0, number, maintenance]);
    }
    le32(&mut out, 0); // not encrypted
    le32(&mut out, 0);
    le32(&mut out, page_address("AcDb:SummaryInfo"));
    le32(&mut out, 0); // no VBA project
    le32(&mut out, 0x80);
    le32(&mut out, page_address("AcDb:AppInfo"));
    out.resize(0x80, 0);
    let mut h = b"AcFssFcAJMB\0".to_vec();
    // 0x0c: 0, 0x6c, 4, the gaps of the page tree (none), 1, the last page.
    for x in [0u32, 0x6c, 4, 0, 0, 0, 1, page_map_id] {
        le32(&mut h, x);
    }
    le64(&mut h, end - 0x100); // where the last page ends
    le64(&mut h, second); // the header data's copy
    // No gaps; the page count; 0x20, 0x80, 0x40; the page map's id.
    for x in [0u32, page_map_id, 0x20, 0x80, 0x40, page_map_id] {
        le32(&mut h, x);
    }
    le64(&mut h, page_map_at - 0x100);
    // The section map's id, the size of the page array, of the gap array,
    // the CRC (0 while it is computed).
    for x in [section_map_id, page_map_id, 0, 0] {
        le32(&mut h, x);
    }
    debug_assert_eq!(h.len(), 0x6c);
    let crc = crc32(0, &h);
    h[0x68..].copy_from_slice(&crc.to_le_bytes());
    let mask = crate::container::magic_sequence(0x100);
    let masked: Vec<u8> = h.iter().zip(&mask).map(|(a, b)| a ^ b).collect();
    out.extend(&masked);
    out.extend_from_slice(&mask[0x100 - 0x14..]);
    debug_assert_eq!(out.len(), 0x100);
    for bytes in pages {
        out.extend(bytes);
    }
    out.extend(section_map);
    out.extend_from_slice(&pm[..stored_map]);
    for x in [c::PAGE_MAP_TYPE, 0, 0, 2, 0] {
        le32(&mut out, x);
    }
    debug_assert_eq!(out.len() as u64, second);
    out.extend(masked);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::{EntityData, Kind};
    use mitcad_dxf::Units;

    fn sample() -> Drawing {
        let mut d = Drawing::new(Units::Millimeters);
        let mut visible = Layer::new("VISIBLE");
        visible.color = 7;
        d.layers.push(visible);
        let mut hidden = Layer::new("HIDDEN");
        hidden.color = 8;
        hidden.visible = false;
        d.layers.push(hidden);
        d.push(
            "VISIBLE",
            Geometry::Line {
                start: Point2::new(10.0, 10.0),
                end: Point2::new(410.0, 10.0),
            },
        );
        d.push(
            "VISIBLE",
            Geometry::Line {
                start: Point2::new(10.0, 10.0),
                end: Point2::new(10.0, 287.0),
            },
        );
        d.push(
            "HIDDEN",
            Geometry::arc(Point2::new(100.0, 100.0), 20.0, 0.25, 4.0),
        );
        d.push(
            "VISIBLE",
            Geometry::Circle {
                center: Point2::new(200.0, 150.0),
                radius: 3.3,
            },
        );
        d.push("THIN", Geometry::Point(Point2::new(5.0, 6.0)));
        d.push(
            "THIN",
            Geometry::Ellipse {
                center: Point2::new(300.0, 200.0),
                major_axis: Point2::new(30.0, 10.0),
                ratio: 0.5,
                start_param: 0.0,
                end_param: TAU,
            },
        );
        d.push(
            "THIN",
            Geometry::Spline(Spline {
                degree: 2,
                control_points: vec![
                    Point2::new(0.0, 0.0),
                    Point2::new(5.0, 10.0),
                    Point2::new(10.0, 0.0),
                ],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                ..Spline::default()
            }),
        );
        d.push(
            "TEXT",
            Geometry::Text(Text {
                position: Point2::new(300.0, 20.0),
                height: 3.5,
                rotation: 0.0,
                content: "4x Ø6.6 THRU – 50%% ±0.1 ⌴".into(),
                ..Default::default()
            }),
        );
        d.push(
            "TEXT",
            Geometry::Text(Text {
                position: Point2::new(50.0, 60.0),
                height: 2.5,
                rotation: FRAC_PI_2,
                content: "UP\nTWO".into(),
                ..Default::default()
            }),
        );
        d
    }

    fn options() -> WriteOptions {
        WriteOptions {
            time: Some(1_793_000_000.0),
            paper: Some([420.0, 297.0]),
        }
    }

    #[test]
    fn a_drawing_reads_back_in_full() {
        let d = sample();
        let bytes = drawing(&d, &options()).unwrap();
        assert_eq!(&bytes[..6], b"AC1015");
        let file = crate::read(&bytes).unwrap();
        assert_eq!(file.version, Version::R2000);
        assert!(file.failed.is_empty(), "{:?}", file.failed);
        assert!(file.warnings.is_empty(), "{:?}", file.warnings);
        assert_eq!(file.codepage, 30);
        let h = file.header.as_ref().unwrap();
        assert_eq!(h.insunits, Some(4));
        assert_eq!(h.extmin.map(|p| p[2]), Some(0.0));
        assert_eq!(h.extmax.map(|p| p[0]), d.bounds().map(|b| b.1.x));
        assert_eq!(h.handseed, Some(file.objects.keys().max().unwrap() + 1));
        assert_eq!(file.classes, classes());
        let counts = file.type_counts();
        for (name, n) in [
            ("LINE", 2),
            ("ARC", 1),
            ("CIRCLE", 1),
            ("POINT", 1),
            ("ELLIPSE", 1),
            ("SPLINE", 1),
            ("TEXT", 3),
            ("BLOCK", 2),
            ("ENDBLK", 2),
            ("BLOCK_RECORD", 2),
            ("LAYER", 5),
            ("LAYOUT", 2),
            ("DICTIONARY", 5),
            ("ACDBDICTIONARYWDFLT", 1),
            ("ACDBPLACEHOLDER", 1),
            ("LTYPE", 3),
            ("STYLE", 1),
            ("DIMSTYLE", 1),
            ("VPORT", 1),
            ("APPID", 1),
            ("MLINESTYLE", 1),
        ] {
            assert_eq!(counts.get(name), Some(&n), "{name}: {counts:?}");
        }
        // The layers: 0 first, the hidden one off.
        let layers: Vec<_> = file
            .objects
            .values()
            .filter_map(|o| match &o.kind {
                Kind::Layer(l) => Some(l.clone()),
                _ => None,
            })
            .collect();
        let names: Vec<_> = layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["0", "VISIBLE", "HIDDEN", "THIN", "TEXT"]);
        assert!(layers[2].off && !layers[1].off && !layers[0].off);
        // The entities in model space, linked one after another.
        let entities: Vec<_> = file
            .objects
            .values()
            .filter_map(|o| match &o.kind {
                Kind::Entity(c, data) if c.entmode == 2 => Some((o.handle, c, data)),
                _ => None,
            })
            .collect();
        assert_eq!(entities.len(), 10);
        for pair in entities.windows(2) {
            assert_eq!(pair[0].1.next, Some(pair[1].0));
        }
        assert_eq!(entities.last().unwrap().1.next, Some(0));
        let block_header = |name: &str| {
            file.objects
                .values()
                .any(|o| matches!(&o.kind, Kind::BlockHeader(b) if b.name == name && !b.anonymous))
        };
        assert!(block_header("*Model_Space") && block_header("*Paper_Space"));
        assert!(matches!(entities[0].2, EntityData::Line { .. }));
    }

    #[test]
    fn the_geometry_reads_back_as_written() {
        let d = sample();
        let file = crate::read(&drawing(&d, &options()).unwrap()).unwrap();
        let back = crate::flat::drawing(&file);
        assert_eq!(back.units, Units::Millimeters);
        // The lines, the arc, the circle, the point and the ellipse exactly;
        // the spline is not read back; the text of two lines comes back
        // as two texts.
        assert_eq!(back.entities.len(), d.entities.len());
        assert_eq!(back.entities[..6], d.entities[..6]);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let texts: Vec<_> = back
            .entities
            .iter()
            .filter_map(|e| match &e.geometry {
                Geometry::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 3);
        assert_eq!(texts[0].content, "4x Ø6.6 THRU – 50%% ±0.1 ⌴");
        assert_eq!(texts[0].height, 3.5);
        assert_eq!(texts[1].content, "UP");
        assert_eq!(texts[2].content, "TWO");
        assert!(close(texts[1].rotation, FRAC_PI_2));
        // The second line lies 5/3 of the height left of the first (the
        // text runs upward).
        assert!(close(texts[2].position.x, 50.0 + 2.5 * 5.0 / 3.0));
        assert!(close(texts[2].position.y, 60.0));
        let layer = back.layer("HIDDEN").unwrap();
        assert!(!layer.visible);
        assert_eq!(layer.color, 8);
    }

    #[test]
    fn the_sections_have_their_checks() {
        let bytes = drawing(&sample(), &options()).unwrap();
        // The file header's CRC, five locators.
        let at = 0x19 + 9 * 5;
        let crc = crc16(0, &bytes[..at]) ^ 0x3CC4;
        assert_eq!(&bytes[at..at + 2], &crc.to_le_bytes());
        assert_eq!(&bytes[at + 2..at + 18], &FILE_HEADER_END_SENTINEL);
        // Each object's CRC covers its size and data.
        let (_, sections) = crate::container::read(&bytes).unwrap();
        let map = crate::objmap::read(&sections.handles).unwrap();
        for (&handle, &offset) in &map {
            let mut q = offset as usize;
            let size = crate::bits::modular_short(&bytes, &mut q).unwrap() as usize;
            let end = q + size;
            let crc = crc16(0xC0C1, &bytes[offset as usize..end]);
            assert_eq!(&bytes[end..end + 2], &crc.to_le_bytes(), "{handle:X}");
        }
        // The free space record names where the objects start; the preview
        // is where the file header says.
        let locator = |n: usize| {
            let at = 0x19 + 9 * n;
            u32::from_le_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize
        };
        let free = locator(3);
        let first = *map.values().min().unwrap() as usize;
        assert_eq!(&bytes[free + 16..free + 20], &(first as u32).to_le_bytes());
        let template = locator(4);
        assert_eq!(&bytes[template..template + 4], &[0, 0, 1, 0]);
        let preview = u32::from_le_bytes(bytes[0x0D..0x11].try_into().unwrap()) as usize;
        assert_eq!(&bytes[preview..preview + 16], &PREVIEW_SENTINEL);
        assert!(bytes.ends_with(&PREVIEW_END_SENTINEL));
    }

    #[test]
    fn an_empty_drawing_is_a_drawing() {
        let bytes = drawing(&Drawing::new(Units::Inches), &WriteOptions::default()).unwrap();
        let file = crate::read(&bytes).unwrap();
        assert!(file.failed.is_empty(), "{:?}", file.failed);
        let h = file.header.unwrap();
        assert_eq!(h.insunits, Some(1));
        assert_eq!(h.extmin, Some([1e20; 3]));
    }

    #[test]
    fn invalid_geometry_is_refused() {
        let mut d = Drawing::new(Units::Millimeters);
        d.push(
            "A",
            Geometry::Circle {
                center: Point2::new(0.0, f64::NAN),
                radius: 1.0,
            },
        );
        let error = drawing(&d, &options()).unwrap_err();
        assert!(error.to_string().contains("entity 0"), "{error}");
    }

    /// The text styles of a read file by handle: name and font file.
    fn styles(file: &crate::DwgFile) -> BTreeMap<u64, (String, String)> {
        file.objects
            .values()
            .filter_map(|o| match &o.kind {
                Kind::Style(s) => Some((o.handle, (s.name.clone(), s.font.clone()))),
                _ => None,
            })
            .collect()
    }

    /// Each TEXT's value as stored and its style's name.
    fn text_styles(file: &crate::DwgFile) -> Vec<(String, String)> {
        let styles = styles(file);
        file.objects
            .values()
            .filter_map(|o| match &o.kind {
                Kind::Entity(_, EntityData::Text { value, style, .. }) => {
                    let name = style.and_then(|h| styles.get(&h)).map(|s| s.0.clone());
                    Some((decode(value), name.unwrap_or_default()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_hangul_text_names_a_font_with_hangul_and_latin_texts_keep_txt() {
        // mitcad#4020: a Korean note in the shape font `txt` showed each
        // syllable as `?` in a receiving program.
        let latin = crate::read(&drawing(&sample(), &options()).unwrap()).unwrap();
        let standard = ("Standard".to_owned(), "txt".to_owned());
        assert_eq!(styles(&latin), BTreeMap::from([(STYLE, standard.clone())]));
        assert!(text_styles(&latin).iter().all(|(_, s)| s == "Standard"));

        let mut d = sample();
        d.push(
            "TEXT",
            Geometry::Text(Text {
                position: Point2::new(10.0, 40.0),
                height: 3.5,
                rotation: 0.0,
                content: "주의: M10 볼트\n체결".into(),
                ..Default::default()
            }),
        );
        let bytes = drawing(&d, &options()).unwrap();
        let file = crate::read(&bytes).unwrap();
        assert!(file.failed.is_empty(), "{:?}", file.failed);
        assert!(file.warnings.is_empty(), "{:?}", file.warnings);
        let h = file.header.as_ref().unwrap();
        assert_eq!(h.handseed, Some(file.objects.keys().max().unwrap() + 1));
        let fonts: Vec<_> = styles(&file).into_values().collect();
        assert_eq!(
            fonts,
            [standard, ("Korean".to_owned(), "malgun.ttf".to_owned())]
        );
        // The Korean text's two lines in the Korean style, the other texts
        // in Standard as before.
        let texts = text_styles(&file);
        let korean: Vec<_> = texts.iter().filter(|(_, s)| s == "Korean").collect();
        assert_eq!(korean.len(), 2, "{texts:?}");
        assert_eq!(korean[0].0, "주의: M10 볼트");
        assert_eq!(korean[1].0, "체결");
        assert_eq!(texts.iter().filter(|(_, s)| s == "Standard").count(), 3);
        // The style control lists both.
        assert_eq!(file.type_counts().get("STYLE"), Some(&2));
    }

    #[test]
    fn texts_keep_their_characters() {
        for s in ["Ø6.6", "a – b", "50%% off", "⌀ 6", "x\ty", "€ ™ “q”"] {
            let bytes = encode(s);
            let latin: String = bytes.iter().map(|&b| char::from(b)).collect();
            let expected = s.replace('\t', " ");
            assert_eq!(decode(&latin), expected, "{s}");
        }
        assert_eq!(encode("⌀"), b"\\U+2300");
        assert_eq!(encode("Ø"), [0xD8]);
        assert_eq!(encode("–"), [0x96]);
    }

    #[test]
    fn julian_dates() {
        // 2000-01-01 00:00 UTC is Julian day 2451544.5: the day 2451544
        // and half of it.
        assert_eq!(julian(946_684_800.0), (2_451_544, 43_200_000));
    }

    /// The header's colors by layer (CECOLOR) and by block (the dimension
    /// colors) carry from R2004 on the method bytes the readers take them
    /// by: 0xC0 by layer, 0xC1 by block (as the objects' colors have them).
    #[test]
    fn header_colors_by_layer_and_by_block() {
        for v in [Version::R2004, Version::R2007, Version::R2018] {
            let mut w = Vars {
                v,
                data: BitWriter::new(v),
                strings: BitWriter::new(v),
                handles: BitWriter::new(v),
            };
            w.cmc(256);
            w.cmc(0);
            let mut r = crate::bits::BitReader::new(&w.data.data, v);
            for method in [0xC0u32, 0xC1] {
                assert_eq!(r.bs().unwrap(), 0, "{v:?}");
                assert_eq!(r.bl().unwrap() as u32 >> 24, method, "{v:?}");
                assert_eq!(r.rc().unwrap(), 0, "{v:?}");
            }
        }
    }

    #[test]
    fn layers_keep_their_line_weights_and_line_types() {
        // mitcad#5403: every layer came out with the default weight and
        // Continuous, so the lines were thin and solid when opened and
        // printed.
        let mut d = sample();
        let weigh = |name: &str, weight: Option<i16>, linetype: &str| {
            let mut layer = Layer::new(name);
            layer.lineweight = weight;
            layer.linetype = linetype.to_owned();
            layer
        };
        d.layers = vec![
            weigh("VISIBLE", Some(35), "CONTINUOUS"),
            weigh("HIDDEN", Some(18), "DASHED"),
            weigh("CENTER", Some(18), "CHAIN"),
            weigh("EXTRA_THICK", Some(70), "CONTINUOUS"),
            weigh("ODD", Some(27), "UNDEFINED"),
            weigh("TEXT", None, "CONTINUOUS"),
        ];
        d.linetypes = vec![
            Linetype::of_dashes("DASHED", "Dashed __ __ __", &[3.0, 1.5]),
            Linetype::of_dashes("CHAIN", "Long dash dotted", &[12.0, 1.5, 0.0, 1.5]),
            // A second definition of a name is left out, as in the DXF.
            Linetype::of_dashes("dashed", "", &[1.0, 1.0]),
        ];
        d.push(
            "CENTER",
            Geometry::Line {
                start: Point2::new(0.0, 50.0),
                end: Point2::new(100.0, 50.0),
            },
        );
        let bytes = drawing(&d, &options()).unwrap();
        let file = crate::read(&bytes).unwrap();
        assert!(file.failed.is_empty(), "{:?}", file.failed);
        assert!(file.warnings.is_empty(), "{:?}", file.warnings);
        // Line weights shown when the file is opened.
        assert_eq!(file.header.as_ref().unwrap().lwdisplay, Some(true));
        // ByBlock, ByLayer, Continuous and the drawing's two.
        assert_eq!(file.type_counts().get("LTYPE"), Some(&5));
        let back = crate::flat::drawing(&file);
        let layer = |name: &str| {
            let l = back.layer(name).unwrap_or_else(|| panic!("{name}"));
            (l.lineweight, l.linetype.to_ascii_uppercase())
        };
        assert_eq!(layer("0"), (None, "CONTINUOUS".into()));
        assert_eq!(layer("VISIBLE"), (Some(35), "CONTINUOUS".into()));
        assert_eq!(layer("HIDDEN"), (Some(18), "DASHED".into()));
        assert_eq!(layer("CENTER"), (Some(18), "CHAIN".into()));
        assert_eq!(layer("EXTRA_THICK"), (Some(70), "CONTINUOUS".into()));
        // A weight between the standard ones takes the nearest; a line
        // type the drawing does not define is Continuous.
        assert_eq!(layer("ODD"), (Some(25), "CONTINUOUS".into()));
        assert_eq!(layer("TEXT"), (None, "CONTINUOUS".into()));
        // The drawing's own line types with their dashes.
        assert_eq!(back.linetypes, d.linetypes[..2]);
        // The entities stay by layer, the geometry as written.
        assert_eq!(back.entities.last(), d.entities.last());
    }

    #[test]
    fn line_weight_indices() {
        use crate::objects::{line_weight_index, line_weight_of_index};
        for (i, w) in crate::objects::LINE_WEIGHTS.iter().enumerate() {
            assert_eq!(line_weight_index(Some(*w)), i as u8);
            assert_eq!(line_weight_of_index(i as u8), Some(*w));
        }
        assert_eq!(line_weight_index(None), 31);
        assert_eq!(line_weight_index(Some(-3)), 31);
        assert_eq!(line_weight_index(Some(500)), 23);
        for index in [24, 29, 30, 31] {
            assert_eq!(line_weight_of_index(index), None);
        }
    }
}
