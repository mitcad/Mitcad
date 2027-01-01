// SPDX-License-Identifier: MIT
//! A PDF underlay converted to entities (mitcad#8119): what the underlay
//! shows of its page as lines, polylines, solid hatches and single-line
//! texts in its place, scaled and turned as it is, so that they are edited,
//! saved and exported without the PDF file.
//!
//! What is converted is what is visible: the layers the underlay shows,
//! within the page and the underlay's clip boundary, cut there. A closed
//! outline stays a closed polyline, a fill becomes a solid hatch with its
//! holes, and a text whose letters the file names becomes a text, without
//! the outlines the page draws its letters with. A white background of the
//! whole page is left out. Images, and what MitCad does not read of a page,
//! are not converted: [`Converted::notes`] says so in words, before
//! anything is changed.

use mitcad_geom2d::geometry::P2;

use super::pdf_clip::{Area, ClipArea, Op, Ring, boolean, bounds, signed_area2};
use super::{PdfPage, PdfText};
use crate::entity::{
    Boundary, Color, Common, Entity, EntityKind, Hatch, HatchLoop, Line, LinetypeRef, Lineweight,
    Polyline, Text, Vertex,
};
use crate::handle::Handle;
use crate::kinds::{PdfUnderlay, UNDERLAY_INVERTED, UNDERLAY_MONOCHROME};
use crate::raw::Attached;
use crate::space::{Drafting, SpaceId};
use crate::text::layout::measure;
use crate::text::style::{MAX_OBLIQUE, NAME_REFUSED, TextStyleEdit};

/// The most entities a page is converted to; the page's rest is left out.
pub const MAX_CONVERTED: usize = 200_000;

/// How far outside the page what lies on its edge may be, mm.
const EDGE: f64 = 0.05;

/// The share of a text's box that is to be visible for the text to be
/// converted as a whole; below the rest of it, it is out of sight.
const WHOLE: f64 = 0.98;

/// What a PDF underlay was converted to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Converted {
    /// The entities in its place, in their draw order.
    pub handles: Vec<Handle>,
    pub lines: usize,
    pub polylines: usize,
    /// Those of the polylines that are closed.
    pub closed: usize,
    pub fills: usize,
    pub texts: usize,
    /// Texts that stay as the outlines of their letters.
    pub outlined: usize,
    /// Images that are not converted.
    pub images: usize,
    /// Texts that are not converted.
    pub texts_left_out: usize,
    /// Shadings and patterns that are not converted.
    pub shadings: usize,
    /// The page has more than is converted, or than MitCad read of it.
    pub truncated: bool,
}

impl Converted {
    /// What is not converted or converted otherwise, in sentences; empty
    /// when the page is converted whole.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self.images {
            0 => {}
            1 => out.push("1 image is left out.".to_string()),
            plural_count => out.push(format!("{plural_count} images are left out.")),
        }
        match self.texts_left_out {
            0 => {}
            1 => out.push(
                "1 text is left out: cut by a clip, or in a font MitCad cannot read.".to_string(),
            ),
            plural_count => out.push(format!(
                "{plural_count} texts are left out: cut by a clip, or in a font MitCad cannot read."
            )),
        }
        match self.shadings {
            0 => {}
            1 => out.push("1 shading or pattern is left out.".to_string()),
            plural_count => out.push(format!(
                "{plural_count} shadings and patterns are left out."
            )),
        }
        match self.outlined {
            0 => {}
            1 => out.push(
                "1 text stays as outlines: cut by a clip, or the letters are not named in the file."
                    .to_string(),
            ),
            plural_count => out.push(format!(
                "{plural_count} texts stay as outlines: cut by a clip, or the letters are not named in the file."
            )),
        }
        if self.truncated {
            out.push(
                "The page has more than MitCad converts: its last part is left out.".to_string(),
            );
        }
        out
    }
}

/// A text of the page that becomes a text entity, in millimetres on the
/// page: one run, or several the page writes on after another.
struct Written {
    /// It comes before the page's path of this index.
    order: usize,
    at: P2,
    along: P2,
    up: P2,
    text: String,
    font: String,
    cap: f64,
    color: [u8; 3],
    layer: Option<u32>,
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn minus(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: P2) -> f64 {
    a[0].hypot(a[1])
}

/// Whether every letter of a text can be written: none is missing or known
/// only to its font.
fn readable(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.chars().any(|c| {
            c == '\u{FFFD}'
                || ('\u{E000}'..='\u{F8FF}').contains(&c)
                || (c.is_control() && c != '\t')
        })
}

/// A text's box on the page: from its baseline to the height of its
/// capitals.
fn text_box(t: &PdfText) -> Ring {
    let rise = [t.up[0] * t.cap, t.up[1] * t.cap];
    let end = add(t.at, t.along);
    vec![t.at, end, add(end, rise), add(t.at, rise)]
}

/// The share of a ring's area (its points in either order) that lies inside
/// other rings (even-odd); 0 for a ring of no area.
fn share(ring: &[P2], inside: &[Ring]) -> f64 {
    let whole = signed_area2(ring).abs();
    if whole <= 1e-12 {
        return 0.0;
    }
    let one = [ring.to_vec()];
    let cut = boolean(
        Area::even_odd(&one),
        Some(Area::even_odd(inside)),
        Op::Intersect,
    );
    cut.iter().map(|r| signed_area2(r)).sum::<f64>().abs() / whole
}

/// How much of a text the page and the underlay show.
fn text_share(t: &PdfText, area: &ClipArea) -> f64 {
    let ring = text_box(t);
    let shown = share(&ring, &area.rings);
    if t.clip.is_empty() {
        return shown;
    }
    let clip: Vec<Ring> = t.clip.iter().map(|r| ring_of(r)).collect();
    shown.min(share(&ring, &clip))
}

/// Flat points as points.
fn points_of(flat: &[f64]) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::with_capacity(flat.len() / 2);
    for p in flat.as_chunks::<2>().0 {
        if out.last() != Some(p) {
            out.push(*p);
        }
    }
    out
}

/// Flat points as a ring, its repeated last point left out.
fn ring_of(flat: &[f64]) -> Ring {
    let mut ring = points_of(flat);
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

/// What an underlay shows of its page, in millimetres on the page: the
/// page, and inside (or outside) the clip boundary. None when that is
/// nothing.
fn visible(u: &PdfUnderlay, page: &PdfPage, unit: f64) -> Option<ClipArea> {
    let [w, h] = page.size;
    let sheet = vec![
        [-EDGE, -EDGE],
        [w + EDGE, -EDGE],
        [w + EDGE, h + EDGE],
        [-EDGE, h + EDGE],
    ];
    let whole = ClipArea::of(&[sheet], true)?;
    let Some(clip) = u.clip_polygon().filter(|_| u.clipped()) else {
        return Some(whole);
    };
    let ring: Ring = clip.iter().map(|p| [p[0] * unit, p[1] * unit]).collect();
    if u.flags & UNDERLAY_INVERTED == 0 {
        return whole.and(&ClipArea::of(&[ring], true)?);
    }
    let rings = boolean(
        Area::even_odd(&whole.rings),
        Some(Area::even_odd(&[ring])),
        Op::Subtract,
    );
    ClipArea::of(&rings, true)
}

/// Whether a fill is the page's white background.
fn background(rings: &[Ring], color: [u8; 3], page: &PdfPage) -> bool {
    let [w, h] = page.size;
    rings.len() == 1
        && rings[0].len() == 4
        && color.iter().all(|c| *c >= 250)
        && signed_area2(&rings[0]).abs() / 2.0 >= 0.98 * w * h
        && bounds(rings).is_some_and(|b| b[2] - b[0] >= 0.98 * w && b[3] - b[1] >= 0.98 * h)
}

/// The page's texts that become texts and the paths that draw their
/// letters (which are then left out); texts that stay as they are drawn and
/// those that go are counted.
fn texts_of(
    page: &PdfPage,
    off: &[String],
    area: &ClipArea,
    out: &mut Converted,
) -> (Vec<Written>, Vec<bool>) {
    let mut written: Vec<Written> = Vec::new();
    let mut replaced = vec![false; page.paths.len()];
    for t in &page.runs {
        if !page.shows(t.layer, off) {
            continue;
        }
        let shown = text_share(t, area);
        if shown <= 1.0 - WHOLE {
            continue;
        }
        if shown < WHOLE || t.unnamed || !readable(&t.text) || (t.outlined && t.glyphs.is_none()) {
            if t.outlined {
                out.outlined += 1;
            } else {
                out.texts_left_out += 1;
            }
            continue;
        }
        if let Some([first, end]) = t.glyphs {
            let end = (end as usize).min(replaced.len());
            replaced[(first as usize).min(end)..end].fill(true);
        }
        let run = Written {
            order: t.glyphs.map_or(t.order, |g| g[0]) as usize,
            at: t.at,
            along: t.along,
            up: t.up,
            text: t.text.replace('\t', " "),
            font: t.font.clone(),
            cap: t.cap,
            color: t.color,
            layer: t.layer,
        };
        match written.last_mut() {
            Some(last) if goes_on(last, &run) => {
                let gap = gap_after(last, &run);
                if gap > 0.18 && !last.text.ends_with(' ') && !run.text.starts_with(' ') {
                    last.text.push(' ');
                }
                last.text.push_str(&run.text);
                last.along = minus(add(run.at, run.along), last.at);
            }
            _ => written.push(run),
        }
    }
    (written, replaced)
}

/// The gap from a text's end to the start of the next along its baseline,
/// in heights of its font.
fn gap_after(last: &Written, next: &Written) -> f64 {
    let size = length(last.up);
    let along = length(last.along);
    if size <= 0.0 || along <= 0.0 {
        return f64::INFINITY;
    }
    let d = minus(next.at, add(last.at, last.along));
    (d[0] * last.along[0] + d[1] * last.along[1]) / along / size
}

/// Whether a text is written on after another: the same font, size, color
/// and layer, on its baseline, no more than a word's space on (a page that
/// spaces its letters writes a word in many runs).
fn goes_on(last: &Written, next: &Written) -> bool {
    let size = length(last.up);
    let along = length(last.along);
    if size <= 0.0 || along <= 0.0 {
        return false;
    }
    let same = last.font == next.font
        && last.color == next.color
        && last.layer == next.layer
        && length(minus(last.up, next.up)) <= 0.01 * size;
    let d = minus(next.at, add(last.at, last.along));
    let across = (d[0] * last.along[1] - d[1] * last.along[0]).abs() / along;
    let turned = (last.along[0] * next.along[1] - last.along[1] * next.along[0]).abs()
        > 0.01 * along * length(next.along);
    same && !turned && across <= 0.02 * size && (-0.2..=0.6).contains(&gap_after(last, next))
}

/// The family a PDF font's name names: without its style, `Helvetica` the
/// sheets' own font (empty).
fn family(font: &str) -> String {
    let base = font.split(['-', ',']).next().unwrap_or(font).trim();
    let base = ["PSMT", "MT", "PS"]
        .iter()
        .find_map(|s| base.strip_suffix(s))
        .unwrap_or(base);
    match base {
        "Helvetica" => String::new(),
        "TimesNewRoman" | "Times" => "Times New Roman".to_string(),
        "CourierNew" | "Courier" => "Courier New".to_string(),
        other => other
            .chars()
            .filter(|c| !NAME_REFUSED.contains(*c) && !c.is_control())
            .collect(),
    }
}

/// The drawing's text style of a font's family whose texts give their own
/// height, else a new one named for it.
fn style_for(d: &mut Drafting, font: &str) -> Result<Handle, String> {
    let family = family(font);
    let found = d
        .tables
        .text_styles
        .iter()
        .find(|s| {
            s.font.eq_ignore_ascii_case(&family)
                && s.big_font.is_empty()
                && s.height == 0.0
                && s.flags == 0
        })
        .map(|s| s.handle);
    if let Some(h) = found {
        return Ok(h);
    }
    let taken: Vec<String> = d
        .tables
        .text_styles
        .iter()
        .map(|s| s.name.clone())
        .collect();
    let name = super::unique_name(if family.is_empty() { "PDF" } else { &family }, &taken);
    let mut seed = d.seed;
    let handle = d.tables_mut().add_text_style(&mut seed, &name)?;
    d.seed = seed;
    d.tables_mut().edit_text_style(
        handle,
        &TextStyleEdit {
            font: Some(family),
            ..TextStyleEdit::default()
        },
    )?;
    Ok(handle)
}

/// A page's text as a text entity: on its baseline, as high and as wide as
/// the page writes it.
fn text_entity(
    d: &mut Drafting,
    t: &Written,
    place: &impl Fn(P2) -> P2,
) -> Result<Option<EntityKind>, String> {
    let at = place(t.at);
    let along = minus(place(add(t.at, t.along)), at);
    let up = minus(place(add(t.at, [t.up[0] * t.cap, t.up[1] * t.cap])), at);
    let width = length(along);
    let rise = length(up);
    if !(rise > 0.0 && rise.is_finite() && width.is_finite()) {
        return Ok(None);
    }
    let dir = if width > 0.0 {
        [along[0] / width, along[1] / width]
    } else {
        [up[1] / rise, -up[0] / rise]
    };
    let slant = up[0] * dir[0] + up[1] * dir[1];
    let across = up[1] * dir[0] - up[0] * dir[1];
    let height = across.abs();
    if height <= 1e-9 * rise {
        return Ok(None);
    }
    let oblique = slant.atan2(height);
    let style = style_for(d, &t.font)?;
    let used = d.tables.text_style_for(style);
    let natural = measure(&t.text, used.metrics.as_ref(), height, 1.0);
    let factor = if natural > 0.0 && width > 0.0 {
        (width / natural).clamp(0.01, 100.0)
    } else {
        1.0
    };
    Ok(Some(EntityKind::Text(Text {
        at,
        align_at: None,
        height,
        // A percent sign is one of the text's own codes.
        text: t.text.replace("%%", "%%%%%%"),
        rotation: dir[1].atan2(dir[0]),
        width_factor: factor,
        oblique: if oblique.abs() < 1e-6 {
            0.0
        } else {
            oblique.clamp(-MAX_OBLIQUE, MAX_OBLIQUE)
        },
        style,
        halign: 0,
        valign: 0,
        // Mirrored across its baseline: upside down.
        flags: if across < 0.0 { 4 } else { 0 },
    })))
}

/// A stroke's part inside the visible area, as lines and polylines.
fn stroke_entities(points: &[P2], area: &ClipArea, place: &impl Fn(P2) -> P2) -> Vec<EntityKind> {
    let closed = points.len() > 3 && points.first() == points.last();
    let mut pieces = area.cut_stroke(points);
    // An outline cut elsewhere than at its start: the piece over its start
    // is one.
    if closed && pieces.len() > 1 {
        let start = points[0];
        let joins = pieces[0].first() == Some(&start)
            && pieces.last().and_then(|p| p.last()) == Some(&start);
        if joins && let Some(mut last) = pieces.pop() {
            last.extend(pieces[0].iter().skip(1));
            pieces[0] = last;
        }
    }
    let mut out = Vec::new();
    for piece in pieces {
        let mut run: Vec<P2> = Vec::with_capacity(piece.len());
        for p in piece {
            if run.last() != Some(&p) {
                run.push(p);
            }
        }
        let round = run.len() > 3 && run.first() == run.last();
        if round {
            run.pop();
        }
        match run.as_slice() {
            [] | [_] => {}
            [a, b] => out.push(EntityKind::Line(Line {
                start: place(*a),
                end: place(*b),
            })),
            _ => out.push(EntityKind::Polyline(Polyline {
                vertices: run.iter().map(|p| Vertex::at(place(*p))).collect(),
                closed: round,
                width: 0.0,
                linetype_gen: false,
                curve: None,
            })),
        }
    }
    out
}

/// A fill's part inside the visible area as a solid hatch, its holes left
/// open.
fn fill_entity(rings: Vec<Ring>, area: &ClipArea, place: &impl Fn(P2) -> P2) -> Option<EntityKind> {
    let (rings, _) = area.cut_fill(rings, true);
    let loops: Vec<HatchLoop> = rings
        .iter()
        .filter(|r| r.len() >= 3 && signed_area2(r).abs() > 1e-9)
        .enumerate()
        .map(|(i, r)| HatchLoop {
            // A polyline, the first the outer one.
            flags: if i == 0 { 3 } else { 2 },
            boundary: Boundary::Polyline {
                vertices: r.iter().map(|p| Vertex::at(place(*p))).collect(),
                closed: true,
            },
            sources: Vec::new(),
        })
        .collect();
    (!loops.is_empty()).then(|| {
        EntityKind::Hatch(Hatch {
            pattern: crate::hatch::library::SOLID.to_string(),
            solid: true,
            associative: false,
            style: 0,
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops,
            pattern_lines: Vec::new(),
            seeds: Vec::new(),
            gradient: None,
        })
    })
}

/// How many images of a page an underlay shows.
fn images_shown(page: &PdfPage, off: &[String], area: &ClipArea) -> usize {
    page.rasters
        .iter()
        .filter(|r| page.shows(r.layer, off))
        .filter(|r| {
            let ring = vec![
                r.at,
                add(r.at, r.u),
                add(add(r.at, r.u), r.v),
                add(r.at, r.v),
            ];
            let clip: Vec<Ring> = r.clip.iter().map(|c| ring_of(c)).collect();
            share(&ring, &area.rings) > 1e-6 && (clip.is_empty() || share(&ring, &clip) > 1e-6)
        })
        .count()
}

/// Converts a PDF underlay of a space: its entities take its place in the
/// draw order, on its layer, and it goes, with its page's definition when
/// nothing else in the drawing shows that page. Refused in words, with
/// nothing changed that is drawn, for another entity, a locked layer, a page
/// that was not read and one with nothing to convert.
pub fn convert_pdf(d: &mut Drafting, space: &SpaceId, h: Handle) -> Result<Converted, String> {
    let store = d
        .space(space)
        .ok_or_else(|| "The sheet is not in the drawing.".to_string())?;
    let entity = store
        .get(h)
        .ok_or_else(|| "The PDF underlay is not in this space.".to_string())?;
    let EntityKind::PdfUnderlay(u) = &entity.kind else {
        return Err("Only a PDF underlay is converted: select one.".to_string());
    };
    let (u, parent) = ((**u).clone(), entity.common.clone());
    let on_top = store.last().is_some_and(|e| e.handle == h);
    if d.tables.layers.get(parent.layer).is_some_and(|l| l.locked) {
        return Err("The PDF underlay is on a locked layer: unlock it first.".to_string());
    }
    let tables = d.tables.clone();
    let Some(page) = tables
        .pdf_defs
        .get(u.definition)
        .map(|def| &def.content)
        .filter(|c| !c.is_empty())
    else {
        return Err(
            "The page of the PDF underlay was not read: attach its file again, then convert it."
                .to_string(),
        );
    };
    let unit = if u.unit_mm > 0.0 && u.unit_mm.is_finite() {
        u.unit_mm
    } else {
        1.0
    };
    let place = |p: P2| u.place([p[0] / unit, p[1] / unit]);
    let mut out = Converted {
        truncated: page.truncated,
        texts_left_out: page.texts,
        images: page.images,
        shadings: page.shadings,
        ..Converted::default()
    };
    let mut made: Vec<(Common, EntityKind)> = Vec::new();
    if let Some(area) = visible(&u, page, unit) {
        out.images += images_shown(page, &u.layers_off, &area);
        // The page's own dashes are lines of their own already.
        let solid = tables
            .linetype_named("Continuous")
            .map_or(LinetypeRef::ByLayer, LinetypeRef::Handle);
        let monochrome = u.flags & UNDERLAY_MONOCHROME != 0;
        // On the underlay's layer, in the page's color (the underlay's own
        // when it is monochrome).
        let common = |color: [u8; 3], weight: Lineweight| Common {
            color: if monochrome {
                parent.color
            } else {
                Color::Rgb(color)
            },
            linetype: solid,
            lineweight: weight,
            linetype_scale: 1.0,
            attached: Attached::default(),
            annotative: None,
            xclip: None,
            ..parent.clone()
        };
        let (written, replaced) = texts_of(page, &u.layers_off, &area, &mut out);
        let mut texts = written.iter().peekable();
        // After the last path one turn more, for the texts behind it.
        let paths = page.paths.iter().map(Some).chain(std::iter::once(None));
        for (index, path) in paths.enumerate() {
            while let Some(t) = texts.next_if(|t| t.order <= index || path.is_none()) {
                if let Some(kind) = text_entity(d, t, &place)? {
                    made.push((common(t.color, Lineweight::ByLayer), kind));
                }
            }
            if made.len() >= MAX_CONVERTED {
                out.truncated = true;
                made.truncate(MAX_CONVERTED);
                break;
            }
            let Some(path) = path else {
                break;
            };
            if replaced[index] || !page.shows(path.layer, &u.layers_off) {
                continue;
            }
            if let Some(color) = path.fill {
                let rings: Vec<Ring> = path
                    .parts
                    .iter()
                    .map(|p| ring_of(p))
                    .filter(|r| r.len() >= 3)
                    .collect();
                if !background(&rings, color, page)
                    && let Some(kind) = fill_entity(rings, &area, &place)
                {
                    made.push((common(color, Lineweight::ByLayer), kind));
                }
            }
            if let Some(color) = path.stroke {
                let hundredths = (path.width * 100.0).round().clamp(0.0, 211.0) as i64;
                let weight = Lineweight::from_dxf(hundredths).unwrap_or_default();
                for part in &path.parts {
                    for kind in stroke_entities(&points_of(part), &area, &place) {
                        made.push((common(color, weight), kind));
                    }
                }
            }
        }
    }
    if made.is_empty() {
        return Err(if out.images > 0 {
            "The PDF page is an image, with no lines or texts to convert. The PDF is unchanged."
        } else {
            "The PDF underlay shows no lines or texts that can be converted. The PDF is unchanged."
        }
        .to_string());
    }
    let mut entities = Vec::with_capacity(made.len());
    for (common, kind) in made {
        match &kind {
            EntityKind::Line(_) => out.lines += 1,
            EntityKind::Polyline(p) => {
                out.polylines += 1;
                out.closed += usize::from(p.closed);
            }
            EntityKind::Hatch(_) => out.fills += 1,
            _ => out.texts += 1,
        }
        let mut e = Entity::new(d.next_handle(), common, kind);
        d.place(&mut e);
        out.handles.push(e.handle);
        entities.push(e);
    }
    let store = d
        .space_mut(space)
        .ok_or_else(|| "The sheet is not in the drawing.".to_string())?;
    store.extend(entities);
    if !on_top {
        let mut anchor = h;
        for made in &out.handles {
            store.move_next_to(*made, anchor, true);
            anchor = *made;
        }
    }
    store.remove(h);
    // The page's definition goes with its last underlay, so that the
    // drawing does not ask for the file any more.
    let shows =
        |k: &EntityKind| matches!(k, EntityKind::PdfUnderlay(o) if o.definition == u.definition);
    let used = std::iter::once(&d.model)
        .chain(d.papers.values())
        .any(|s| s.iter().any(|e| shows(&e.kind)))
        || d.tables
            .blocks
            .iter()
            .any(|b| b.entities.iter().any(|e| shows(&e.kind)));
    if !used {
        d.tables_mut().pdf_defs.remove(u.definition);
    }
    Ok(out)
}
