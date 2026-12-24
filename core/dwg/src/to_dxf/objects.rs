// SPDX-License-Identifier: MIT
//! The objects of DXF's `OBJECTS` section: dictionaries (with a default
//! entry too), dictionary variables, layouts with their plot settings,
//! groups, multiline styles, image definitions, annotation scales,
//! extended records, multileader styles and a multileader's annotative
//! context data ([`super::mleader`]), table
//! styles ([`super::table`]), fields and field lists from R2004
//! ([`super::field`]), image definition reactors, the annotative
//! context data of other kinds ([`super::context`]), and from R2000 the
//! draw order of a block's entities, the raster variables, named page
//! setups and plot styles' placeholders (mitcad#6406). Every other object is
//! kept as stored ([`keep`]): its type and bytes in the drawing's own
//! group, for the DWG writer; a proxy object of the drawing with its
//! class read from its own fields.

use crate::{DwgError, Version};

use super::entities::count;
use super::frame::{Obj, binary, cmc, color_groups, raw_group};
use super::{Cx, G, Item, Role, V};

/// Decodes an object of the `OBJECTS` section.
pub(super) fn convert(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    item.role = Role::Object;
    let name = o.type_name.clone();
    match name.as_str() {
        "DICTIONARY" => dictionary(o, &mut item.body, false),
        "ACDBDICTIONARYWDFLT" => {
            item.kind = "ACDBDICTIONARYWDFLT".to_string();
            dictionary(o, &mut item.body, true)
        }
        "DICTIONARYVAR" => {
            let schema = o.data.rc()?;
            let value = o.text()?;
            let g = &mut item.body;
            g.s(100, "DictionaryVariables");
            g.i(280, i64::from(schema));
            g.s(1, value);
            Ok(())
        }
        "LAYOUT" => layout(o, &mut item.body),
        "GROUP" => group(o, &mut item.body),
        "MLINESTYLE" => mline_style(o, &mut item.body),
        "IMAGEDEF" => image_def(o, &mut item.body),
        "SCALE" => scale(o, &mut item.body),
        "SPATIAL_FILTER" => spatial_filter(o, &mut item.body),
        "XRECORD" => xrecord(o, &mut item.body),
        "MLEADERSTYLE" => super::mleader::style(o, &mut item.body),
        "TABLESTYLE" => super::table::style(o, &mut item.body),
        // R2004's in the specification's layout (mitcad#4877).
        "FIELD" if o.v >= Version::R2004 => super::field::field(o, item, &mut cx.fields),
        "FIELDLIST" if o.v >= Version::R2004 => super::field::list(o, &mut item.body),
        "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => {
            mleader_context(o, item, cx);
            Ok(())
        }
        // mitcad#4877: image definition reactors and annotative context
        // data.
        "IMAGEDEF_REACTOR" => image_def_reactor(o, item),
        // A plot style's placeholder has no data and no groups of its own
        // (mitcad#6406).
        "ACDBPLACEHOLDER" => {
            or_kept(o, item, cx, |o, _| o.at_data_end());
            Ok(())
        }
        // mitcad#6406: a block's draw order, the raster variables and the
        // named page setups.
        "SORTENTSTABLE" | "RASTERVARIABLES" | "PLOTSETTINGS" if o.v >= Version::R2000 => {
            let read: fn(&mut Obj, &mut G) -> Result<(), DwgError> = match name.as_str() {
                "SORTENTSTABLE" => sort_table,
                "RASTERVARIABLES" => raster_variables,
                _ => page_setup,
            };
            or_kept(o, item, cx, read);
            Ok(())
        }
        n if super::context::decodes(n) => super::context::convert(o, &mut item.body),
        _ => {
            keep(o, item, cx, "");
            Ok(())
        }
    }
}

/// A multileader's context data object (mitcad#4877), decoded; one whose
/// data does not read is kept as stored under its own type, as before it
/// was decoded, with the reason in the warnings (a proxy object would
/// part it from its multileader's annotative scales).
fn mleader_context(o: &mut Obj, item: &mut Item, cx: &mut Cx) {
    or_kept(o, item, cx, super::mleader::context_data);
}

/// An object decoded by `read`, or, where its data does not read, kept as
/// stored under its own type with the reason in the warnings.
fn or_kept(
    o: &mut Obj,
    item: &mut Item,
    cx: &mut Cx,
    read: fn(&mut Obj, &mut G) -> Result<(), DwgError>,
) {
    let at = (o.data.position(), o.handles.position(), o.strings.clone());
    let mut g = G::default();
    match read(o, &mut g) {
        Ok(()) => item.body = g,
        Err(e) => {
            o.data.set_position(at.0);
            o.handles.set_position(at.1);
            o.strings = at.2;
            keep(o, item, cx, "");
            cx.note_kept(&item.kind, &e.to_string());
        }
    }
}

/// An object kept as stored. One whose data did not read (a multileader
/// or table style of a layout not decoded among them) goes, as does a
/// style of those two kinds always, as DXF's `ACAD_PROXY_OBJECT` with its
/// `AcDbProxyObject` part (its class, data and handles, as a proxy
/// entity's: a DXF reader discards the drawing without it), and so do the
/// objects of the associative framework ([`associative`]: constraint
/// groups, variables, dependencies, networks, mitcad#5117), whose DXF
/// layout is not known, and fields and their lists not decoded (one whose
/// data did not read: without their groups DWG TrueView discards the
/// drawing, "Class separator for class AcDbIdSet expected"); the others
/// under their own type. Each keeps its
/// bytes ([`raw_group`]) for the DWG writer.
pub(super) fn keep(o: &mut Obj, item: &mut Item, cx: &mut Cx, why: &str) {
    item.role = Role::Object;
    *cx.kept_raw.entry(item.kind.clone()).or_default() += 1;
    if !why.is_empty() {
        cx.note_kept(&item.kind, why);
    }
    let mut g = G::default();
    // A proxy object of the drawing: its class from its own fields
    // (mitcad#4877).
    let proxy = o.type_code == PROXY_OBJECT || as_proxy(&item.kind, why);
    let class = match o.type_code {
        PROXY_OBJECT => proxy_class(o),
        code => Some(i64::from(code)),
    };
    if proxy && let Some(class) = class {
        item.kind = "ACAD_PROXY_OBJECT".to_string();
        g.s(100, "AcDbProxyObject");
        g.i(90, 499);
        g.i(91, class);
        let (data, bits) = o.rest_bits();
        g.i(93, bits as i64);
        binary(&mut g, 310, &data);
        for (code, h) in o.rest_handles() {
            let group = match code {
                2 => 350,
                3 => 360,
                4 => 330,
                _ => 340,
            };
            g.h(group, h);
        }
        g.i(94, 0);
        g.i(95, 0);
        g.i(70, 0);
    }
    raw_group(o, &mut g);
    item.body = g;
}

/// The proxy object's type.
const PROXY_OBJECT: u16 = 0x1F3;

/// A proxy object's class (mitcad#4877), its fields read: the class, the
/// drawing format of its data (from R2018 on, two numbers), whether its
/// data is DXF's. None, the reader where it was, when they do not read.
fn proxy_class(o: &mut Obj) -> Option<i64> {
    fn fields(o: &mut Obj) -> Result<i64, DwgError> {
        let class = o.data.bl()?;
        o.data.bl()?;
        if o.v >= Version::R2018 {
            o.data.bl()?;
        }
        o.data.bit()?;
        Ok(i64::from(class))
    }
    let at = o.data.position();
    match fields(o) {
        Ok(class) if (500..=i64::from(u16::MAX)).contains(&class) => Some(class),
        _ => {
            o.data.set_position(at);
            None
        }
    }
}

/// Whether an object kept as stored goes as `ACAD_PROXY_OBJECT`: one whose
/// data did not read (`why`), a multileader or table style, a field or a
/// field list, or an object of the associative framework.
pub(super) fn as_proxy(kind: &str, why: &str) -> bool {
    !why.is_empty()
        || matches!(kind, "MLEADERSTYLE" | "TABLESTYLE" | "FIELD" | "FIELDLIST")
        || associative(kind)
}

/// Whether a class (by its DXF name) is one of the associative framework's
/// (mitcad#5117): the format's constraint groups
/// (`ACDBASSOC2DCONSTRAINTGROUP`), variables, value, geometry and
/// dimension dependencies, networks, actions and their parameters
/// (`ACDBASSOC…`, the dimension dependency's body `ASSOCDIMDEPENDENCYBODY`
/// in files of R2010). A DXF file holds them with groups of their own,
/// whose layout is not known: an object of them kept under its own type
/// with no groups makes a strict reader discard the drawing, as a scale or
/// an extended record without its groups did (mitcad#4752).
pub(crate) fn associative(kind: &str) -> bool {
    let upper = kind.to_ascii_uppercase();
    upper.starts_with("ACDBASSOC") || upper.starts_with("ASSOC")
}

fn dictionary(o: &mut Obj, g: &mut G, with_default: bool) -> Result<(), DwgError> {
    let v = o.v;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    if v == Version::R14 {
        o.data.rc()?;
    }
    let (cloning, hard_owner) = if v >= Version::R2000 {
        (o.data.bs()?, o.data.rc()?)
    } else {
        (1, 0)
    };
    let mut names = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        names.push(o.text()?);
    }
    g.s(100, "AcDbDictionary");
    if hard_owner != 0 {
        g.i(280, i64::from(hard_owner));
    }
    g.i(281, i64::from(cloning));
    let code = if hard_owner != 0 { 360 } else { 350 };
    for name in names {
        let h = o.h()?;
        g.s(3, name);
        g.h(code, h);
    }
    if with_default {
        let default = o.h_or_none();
        g.s(100, "AcDbDictionaryWithDefault");
        g.h(340, default);
    }
    Ok(())
}

/// The plot settings of a layout or of a named page setup.
struct Plot {
    page: String,
    printer: String,
    flags: i16,
    margins: [f64; 4],
    paper: [f64; 2],
    paper_name: String,
    origin: [f64; 2],
    units: i16,
    rotation: i16,
    plot_type: i16,
    window_min: [f64; 2],
    window_max: [f64; 2],
    /// The view plotted, by its name (up to R2000; a handle after).
    view_name: String,
    numerator: f64,
    denominator: f64,
    style_sheet: String,
    scale_type: i16,
    scale: f64,
    image_origin: [f64; 2],
    /// The shade plot's mode, resolution level and resolution (R2004 on).
    shade: Option<(i16, i16, i16)>,
}

/// Reads the plot settings' data.
fn plot_settings(o: &mut Obj) -> Result<Plot, DwgError> {
    use Version::*;
    let v = o.v;
    let page = o.text()?;
    let printer = o.text()?;
    let d = &mut o.data;
    let flags = d.bs()?;
    let margins = [d.bd()?, d.bd()?, d.bd()?, d.bd()?];
    let paper = [d.bd()?, d.bd()?];
    let paper_name = o.text()?;
    let d = &mut o.data;
    let origin = d.bd2()?;
    let units = d.bs()?;
    let rotation = d.bs()?;
    let plot_type = d.bs()?;
    let window_min = d.bd2()?;
    let window_max = d.bd2()?;
    let view_name = if v <= R2000 { o.text()? } else { String::new() };
    let d = &mut o.data;
    let numerator = d.bd()?;
    let denominator = d.bd()?;
    let style_sheet = o.text()?;
    let d = &mut o.data;
    let scale_type = d.bs()?;
    let scale = d.bd()?;
    let image_origin = d.bd2()?;
    let shade = if v >= R2004 {
        Some((d.bs()?, d.bs()?, d.bs()?))
    } else {
        None
    };
    Ok(Plot {
        page,
        printer,
        flags,
        margins,
        paper,
        paper_name,
        origin,
        units,
        rotation,
        plot_type,
        window_min,
        window_max,
        view_name,
        numerator,
        denominator,
        style_sheet,
        scale_type,
        scale,
        image_origin,
        shade,
    })
}

/// The groups of plot settings, with the view plotted (R2004 on) by its
/// handle, 0 for none.
fn plot_groups(g: &mut G, p: Plot, plot_view: u64) {
    g.s(100, "AcDbPlotSettings");
    g.s(1, p.page);
    g.s(2, p.printer);
    g.s(4, p.paper_name);
    if !p.view_name.is_empty() {
        g.s(6, p.view_name);
    } else if plot_view != 0 {
        g.n(6, plot_view);
    }
    for (k, m) in p.margins.iter().enumerate() {
        g.r(40 + k as i32, *m);
    }
    g.r(44, p.paper[0]);
    g.r(45, p.paper[1]);
    g.r(46, p.origin[0]);
    g.r(47, p.origin[1]);
    g.r(48, p.window_min[0]);
    g.r(49, p.window_min[1]);
    g.r(140, p.window_max[0]);
    g.r(141, p.window_max[1]);
    g.r(142, p.numerator);
    g.r(143, p.denominator);
    g.i(70, i64::from(p.flags));
    g.i(72, i64::from(p.units));
    g.i(73, i64::from(p.rotation));
    g.i(74, i64::from(p.plot_type));
    g.s(7, p.style_sheet);
    g.i(75, i64::from(p.scale_type));
    g.r(147, p.scale);
    if let Some((mode, level, dpi)) = p.shade {
        g.i(76, i64::from(mode));
        g.i(77, i64::from(level));
        g.i(78, i64::from(dpi));
    }
    g.r(148, p.image_origin[0]);
    g.r(149, p.image_origin[1]);
}

/// A named page setup (`PLOTSETTINGS`, mitcad#6406): a layout's plot
/// settings of their own, with the handles of the view plotted (R2004 on)
/// and of the shade plot's visual style (R2007 on, DXF 333).
fn page_setup(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let plot = plot_settings(o)?;
    o.at_data_end()?;
    let view = if o.v >= Version::R2004 {
        o.h_or_none()
    } else {
        0
    };
    let style = if o.v >= Version::R2007 {
        o.h_or_none()
    } else {
        0
    };
    plot_groups(g, plot, view);
    if style != 0 {
        g.h(333, style);
    }
    Ok(())
}

/// A block's draw order (`SORTENTSTABLE`, mitcad#6406): BL the entity
/// count, then each entity's sort handle, in the data; the handles are the
/// block record and the entities in the same order. DXF has each entity
/// (331) with its sort handle (5).
fn sort_table(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let mut order = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        order.push(o.data.handle(0)?.handle);
    }
    o.at_data_end()?;
    let block = o.h()?;
    g.s(100, "AcDbSortentsTable");
    g.h(330, block);
    for sort in order {
        let entity = o.h()?;
        g.h(331, entity);
        g.h(5, sort);
    }
    Ok(())
}

/// The raster variables (mitcad#6406): their class version, the images'
/// frame, their display quality and the unit they are inserted in.
fn raster_variables(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let version = o.data.bl()?;
    let frame = o.data.bs()?;
    let quality = o.data.bs()?;
    let units = o.data.bs()?;
    o.at_data_end()?;
    g.s(100, "AcDbRasterVariables");
    g.i(90, i64::from(version));
    g.i(70, i64::from(frame));
    g.i(71, i64::from(quality));
    g.i(72, i64::from(units));
    Ok(())
}

fn layout(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let plot = plot_settings(o)?;
    // The layout.
    let name = o.text()?;
    let d = &mut o.data;
    let tab = d.bs()?;
    let layout_flags = d.bs()?;
    let ucs_origin = d.bd3()?;
    let limits_min = d.rd2()?;
    let limits_max = d.rd2()?;
    let base = d.bd3()?;
    let ucs_x = d.bd3()?;
    let ucs_y = d.bd3()?;
    let elevation = d.bd()?;
    let ortho = d.bs()?;
    let extents_min = d.bd3()?;
    let extents_max = d.bd3()?;
    if v >= R2004 {
        // The count of its viewports, whose handles follow the others.
        d.bl()?;
    }
    // Its handles.
    let plot_view = if v >= R2004 { o.h_or_none() } else { 0 };
    if v >= R2007 {
        o.h_or_none();
    }
    let block = o.h()?;
    let viewport = o.h_or_none();
    let base_ucs = o.h_or_none();
    let named_ucs = o.h_or_none();
    plot_groups(g, plot, plot_view);
    g.s(100, "AcDbLayout");
    g.s(1, name);
    g.i(70, i64::from(layout_flags));
    g.i(71, i64::from(tab));
    g.p2(10, limits_min);
    g.p2(11, limits_max);
    g.p3(12, base);
    g.p3(14, extents_min);
    g.p3(15, extents_max);
    g.r(146, elevation);
    g.p3(13, ucs_origin);
    g.p3(16, ucs_x);
    g.p3(17, ucs_y);
    g.i(76, i64::from(ortho));
    g.h(330, block);
    if viewport != 0 {
        g.h(331, viewport);
    }
    if named_ucs != 0 {
        g.h(345, named_ucs);
    }
    if base_ucs != 0 {
        g.h(346, base_ucs);
    }
    Ok(())
}

fn group(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let description = o.text()?;
    let unnamed = o.data.bs()?;
    let selectable = o.data.bs()?;
    let n = o.data.bl()?;
    let n = count(o, n, 0)?;
    g.s(100, "AcDbGroup");
    g.s(300, description);
    g.i(70, i64::from(unnamed));
    g.i(71, i64::from(selectable));
    for _ in 0..n {
        let h = o.h()?;
        g.h(340, h);
    }
    Ok(())
}

/// The multiline style's flags: the file's bits in turn are DXF's 1, 2,
/// 16, 32, 64, 256, 512 and 1024.
fn mline_flags(bits: i16) -> i64 {
    const DXF: [i64; 8] = [1, 2, 16, 32, 64, 256, 512, 1024];
    DXF.iter()
        .enumerate()
        .filter(|(k, _)| bits & (1 << k) != 0)
        .map(|(_, f)| *f)
        .sum()
}

fn mline_style(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let v = o.v;
    let name = o.text()?;
    let description = o.text()?;
    let flags = o.data.bs()?;
    let fill = cmc(o)?;
    let start = o.data.bd()?;
    let end = o.data.bd()?;
    let n = usize::from(o.data.rc()?);
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        let offset = o.data.bd()?;
        let color = cmc(o)?;
        let index = if v < Version::R2018 {
            Some(o.data.bs()?)
        } else {
            None
        };
        lines.push((offset, color, index));
    }
    g.s(100, "AcDbMlineStyle");
    g.s(2, name);
    g.i(70, mline_flags(flags));
    g.s(3, description);
    color_groups(g, 62, fill);
    g.deg(51, start);
    g.deg(52, end);
    g.i(71, n as i64);
    for (offset, color, index) in lines {
        g.r(49, offset);
        color_groups(g, 62, color);
        match index {
            // By its index in the line type table, resolved with the
            // table (`super::line_type_indexes`).
            Some(32767) => g.s(6, "BYLAYER"),
            Some(32766) => g.s(6, "BYBLOCK"),
            Some(i) => g.i(6, i64::from(i)),
            None => {
                let h = o.h_or_none();
                g.n(6, h);
            }
        }
    }
    Ok(())
}

/// An annotation scale: its flags, name, paper and drawing units and
/// whether it is a unit scale. A DXF reader needs its `AcDbScale` part:
/// without it the drawing is discarded.
fn scale(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let flags = o.data.bs()?;
    let name = o.text()?;
    let paper = o.data.bd()?;
    let drawing = o.data.bd()?;
    let unit = o.data.bit()?;
    if !(paper.is_finite() && drawing.is_finite() && paper > 0.0 && drawing > 0.0) {
        return Err(DwgError::Corrupt(format!(
            "a scale of {paper} to {drawing}"
        )));
    }
    g.s(100, "AcDbScale");
    g.i(70, i64::from(flags));
    g.s(300, name);
    g.r(140, paper);
    g.r(141, drawing);
    g.i(290, i64::from(unit));
    Ok(())
}

/// A spatial filter (mitcad#5215), a block reference's clip boundary: BS
/// the point count, its points (2RD), the extrusion (3BD), the boundary's
/// origin (3BD), BS clipping on, BS the front clip plane's flag with its
/// distance (BD), BS the back one's with its distance, then twelve BD of
/// the reference's inverse and twelve of the boundary's transform.
fn spatial_filter(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let n = o.data.bs()?;
    if !(2..=10_000).contains(&n) {
        return Err(DwgError::Corrupt(format!("a clip boundary of {n} points")));
    }
    let mut points = Vec::with_capacity(n as usize);
    for _ in 0..n {
        points.push(o.data.rd2()?);
    }
    let extrusion = o.data.bd3()?;
    let origin = o.data.bd3()?;
    let display = o.data.bs()?;
    let front_flag = o.data.bs()?;
    let front = if front_flag != 0 {
        Some(o.data.bd()?)
    } else {
        None
    };
    let back_flag = o.data.bs()?;
    let back = if back_flag != 0 {
        Some(o.data.bd()?)
    } else {
        None
    };
    let mut matrices = [0.0; 24];
    for m in &mut matrices {
        *m = o.data.bd()?;
    }
    g.s(100, "AcDbFilter");
    g.s(100, "AcDbSpatialFilter");
    g.i(70, i64::from(n));
    for p in points {
        g.r(10, p[0]);
        g.r(20, p[1]);
    }
    g.p3(210, extrusion);
    g.p3(11, origin);
    g.i(71, i64::from(display));
    g.i(72, i64::from(front_flag != 0));
    if let Some(f) = front {
        g.r(40, f);
    }
    g.i(73, i64::from(back_flag != 0));
    if let Some(b) = back {
        g.r(41, b);
    }
    for m in matrices {
        g.r(40, m);
    }
    Ok(())
}

/// An extended record: its data's groups and its cloning flag. The data
/// is a byte block of groups, each a code (RS) and its value by the
/// code's type; a code of no known type, or a block that does not end
/// with its last group, keeps the record as stored.
fn xrecord(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let block = o.data.bytes(n)?;
    let cloning = if o.v >= Version::R2000 {
        o.data.bs()?
    } else {
        1
    };
    let groups = xrecord_groups(&block, o.v >= Version::R2007)?;
    g.s(100, "AcDbXrecord");
    g.i(280, i64::from(cloning));
    g.0.extend(groups);
    Ok(())
}

/// The groups of an extended record's data block. From R2007 on a text is
/// a length in characters (RS) and UTF-16; before, a length (RS), a code
/// page (RC) and the bytes.
pub(super) fn xrecord_groups(block: &[u8], wide: bool) -> Result<Vec<(i32, V)>, DwgError> {
    struct Cursor<'a> {
        block: &'a [u8],
        at: usize,
    }
    impl<'a> Cursor<'a> {
        fn take<const N: usize>(&mut self) -> Result<[u8; N], DwgError> {
            Ok(*self.bytes(N)?.as_chunks::<N>().0.first().ok_or_else(past)?)
        }
        fn bytes(&mut self, n: usize) -> Result<&'a [u8], DwgError> {
            let b = self.block.get(self.at..self.at + n).ok_or_else(past)?;
            self.at += n;
            Ok(b)
        }
        fn rs(&mut self) -> Result<i16, DwgError> {
            Ok(i16::from_le_bytes(self.take()?))
        }
        fn rd(&mut self) -> Result<f64, DwgError> {
            Ok(f64::from_le_bytes(self.take()?))
        }
    }
    fn past() -> DwgError {
        DwgError::Corrupt("an extended record's data past its end".to_string())
    }
    let mut c = Cursor { block, at: 0 };
    let mut out = Vec::new();
    while c.at < block.len() {
        let code = i32::from(c.rs()?);
        match code {
            0..=9 | 100..=105 | 300..=309 | 410..=419 | 430..=439 | 470..=479 | 999..=1009 => {
                let len = c.rs()? as u16 as usize;
                let text = if wide {
                    let units: Vec<u16> = c
                        .bytes(len * 2)?
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|u| u16::from_le_bytes(*u))
                        .collect();
                    String::from_utf16_lossy(&units)
                } else {
                    c.bytes(1)?;
                    crate::bits::latin1(c.bytes(len)?)
                };
                out.push((code, V::S(text.trim_end_matches('\0').to_string())));
            }
            10..=19 | 110..=112 | 210 | 1010..=1013 => {
                for k in 0..3 {
                    out.push((code + 10 * k, V::R(c.rd()?)));
                }
            }
            40..=59 | 140..=149 | 460..=469 | 1014..=1059 => out.push((code, V::R(c.rd()?))),
            60..=79 | 170..=179 | 270..=279 | 370..=389 | 400..=409 | 1060..=1070 => {
                out.push((code, V::I(i64::from(c.rs()?))));
            }
            90..=99 | 420..=429 | 440..=459 | 1071 => {
                out.push((code, V::I(i64::from(i32::from_le_bytes(c.take()?)))));
            }
            160..=169 => out.push((code, V::I(i64::from_le_bytes(c.take()?)))),
            280..=299 => out.push((code, V::I(i64::from(c.take::<1>()?[0])))),
            310..=319 => {
                let len = usize::from(c.take::<1>()?[0]);
                let hex: String = c.bytes(len)?.iter().map(|b| format!("{b:02X}")).collect();
                out.push((code, V::S(hex)));
            }
            320..=369 | 390..=399 | 480..=481 => {
                out.push((code, V::H(u64::from_le_bytes(c.take()?))));
            }
            _ => {
                return Err(DwgError::Corrupt(format!(
                    "an extended record's group code {code}"
                )));
            }
        }
    }
    Ok(out)
}

fn image_def(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let d = &mut o.data;
    let version = d.bl()?;
    let size = d.rd2()?;
    let path = o.text()?;
    let d = &mut o.data;
    let loaded = d.bit()?;
    let units = d.rc()?;
    let pixel = d.rd2()?;
    g.s(100, "AcDbRasterImageDef");
    g.i(90, i64::from(version));
    g.s(1, path);
    g.p2(10, size);
    g.p2(11, pixel);
    g.i(280, i64::from(loaded));
    g.i(281, i64::from(units));
    Ok(())
}

/// An image definition's reactor (mitcad#4877): its class version and,
/// in DXF, its image (its owner) again.
fn image_def_reactor(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let version = o.data.bl()?;
    o.at_data_end()?;
    let owner = item.owner;
    let g = &mut item.body;
    g.s(100, "AcDbRasterImageDefReactor");
    g.i(90, i64::from(version));
    g.h(330, owner);
    Ok(())
}
