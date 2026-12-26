// SPDX-License-Identifier: MIT
//! Images and PDF underlays in a view's tiles (mitcad#5219). An image is
//! handed to the app to paint (its file, its corners and clip in the
//! space, its adjustments: [`ImagePaint`]) with its frame drawn here by
//! `IMAGEFRAME`; an image whose file was not found draws its frame and
//! its path. An underlay's page is drawn as its paths in their colors,
//! the layers turned off left out, clipped, faded and its contrast
//! lowered, or in its pen's color when monochrome; its images
//! (mitcad#5319) as images from their files in the cache, within the
//! page's clip (`page_clip`), and its texts in a font MitCad has as text
//! runs, all in their places among its paths.

use serde::Serialize;

use mitcad_geom2d::geometry::P2;

use super::{Affine, Pen, Renderer, TileBuilder, flat, stroke_into};
use crate::entity::Text;
use crate::kinds::{Image, PdfUnderlay, UNDERLAY_INVERTED, UNDERLAY_MONOCHROME};
use crate::rect::Rect;
use crate::underlay::{PdfImage, PdfPage, PdfText};

/// An image for the app to paint, in the space's coordinates.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImagePaint {
    /// Its file's path as the drawing names it.
    pub file: String,
    /// Where MitCad last found the file, absolute; empty when not known.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub found: String,
    /// Its definition's handle, the same for every image of the file.
    pub definition: String,
    /// The outer corner of its lower left pixel.
    pub at: P2,
    /// Its whole width along its rows.
    pub u: P2,
    /// Its whole height up its columns.
    pub v: P2,
    /// Its size in pixels.
    pub pixels: [f64; 2],
    /// Its clip boundary (flat points, closed); empty when not clipped.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clip: Vec<f64>,
    /// The boundary keeps what is outside it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inverted: bool,
    /// 0 to 100, 50 as the file has it.
    pub brightness: u8,
    /// 0 to 100, 50 as the file has it.
    pub contrast: u8,
    /// 0 to 100, 0 as the file has it.
    pub fade: u8,
    /// Its background pixels are not drawn (`transparency`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub transparent: bool,
    /// An image of a PDF underlay's page (mitcad#5319): the clip the page
    /// draws it within, rings (flat points, closed) of an even-odd area in
    /// the space; it is drawn within both this and `clip`. Empty when the
    /// page does not clip it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_clip: Vec<Vec<f64>>,
}

/// Whether a point is inside a polygon (even-odd).
pub(crate) fn inside(ring: &[P2], p: P2) -> bool {
    let mut odd = false;
    let n = ring.len();
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

/// The parts of a polyline a clip polygon keeps: inside it, or outside
/// it when `inverted`.
pub(crate) fn clip_polyline(points: &[P2], ring: &[P2], inverted: bool) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut current: Vec<P2> = Vec::new();
    let n = ring.len();
    for w in points.windows(2) {
        let (p, q) = (w[0], w[1]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let mut ts = vec![0.0, 1.0];
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-300 {
                continue;
            }
            let f = [a[0] - p[0], a[1] - p[1]];
            let t = (f[0] * e[1] - f[1] * e[0]) / den;
            let s = (f[0] * d[1] - f[1] * d[0]) / den;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
                ts.push(t);
            }
        }
        ts.sort_by(f64::total_cmp);
        for pair in ts.windows(2) {
            let (t0, t1) = (pair[0], pair[1]);
            if t1 - t0 <= 1e-12 {
                continue;
            }
            let at = |t: f64| [p[0] + d[0] * t, p[1] + d[1] * t];
            let mid = at(0.5 * (t0 + t1));
            if inside(ring, mid) != inverted {
                let (a, b) = (at(t0), at(t1));
                if current.last() != Some(&a) {
                    if current.len() >= 2 {
                        out.push(std::mem::take(&mut current));
                    }
                    current.clear();
                    current.push(a);
                }
                current.push(b);
            } else if current.len() >= 2 {
                out.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

/// Whether a polygon is convex (either way round).
fn convex(ring: &[P2]) -> bool {
    let n = ring.len();
    let mut sign = 0.0f64;
    for k in 0..n {
        let (a, b, c) = (ring[k], ring[(k + 1) % n], ring[(k + 2) % n]);
        let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if cross.abs() < 1e-300 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// A ring cut to a convex clip polygon (Sutherland–Hodgman).
fn cut_to_convex(ring: &[P2], clip: &[P2]) -> Vec<P2> {
    let mut area = 0.0;
    for k in 0..clip.len() {
        let (a, b) = (clip[k], clip[(k + 1) % clip.len()]);
        area += a[0] * b[1] - b[0] * a[1];
    }
    let side = |a: P2, b: P2, p: P2| {
        let c = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if area >= 0.0 { c >= 0.0 } else { c <= 0.0 }
    };
    let cross_at = |a: P2, b: P2, p: P2, q: P2| -> P2 {
        let (d, e) = ([q[0] - p[0], q[1] - p[1]], [b[0] - a[0], b[1] - a[1]]);
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-300 {
            return p;
        }
        let f = [a[0] - p[0], a[1] - p[1]];
        let t = (f[0] * e[1] - f[1] * e[0]) / den;
        [p[0] + d[0] * t, p[1] + d[1] * t]
    };
    let mut out: Vec<P2> = ring.to_vec();
    for k in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[k], clip[(k + 1) % clip.len()]);
        let input = std::mem::take(&mut out);
        for i in 0..input.len() {
            let (p, q) = (input[(i + input.len() - 1) % input.len()], input[i]);
            match (side(a, b, p), side(a, b, q)) {
                (true, true) => out.push(q),
                (true, false) => out.push(cross_at(a, b, p, q)),
                (false, true) => {
                    out.push(cross_at(a, b, p, q));
                    out.push(q);
                }
                (false, false) => {}
            }
        }
    }
    out
}

/// The rings of a fill a clip keeps: cut to a convex boundary that keeps
/// its inside; else a ring kept whole when its first point is kept.
pub(crate) fn clip_fill(rings: Vec<Vec<P2>>, ring: &[P2], inverted: bool) -> Vec<Vec<P2>> {
    if !inverted && convex(ring) {
        return rings
            .iter()
            .map(|r| cut_to_convex(r, ring))
            .filter(|r| r.len() >= 3)
            .collect();
    }
    let keep = rings
        .iter()
        .any(|r| r.first().is_some_and(|p| inside(ring, *p) != inverted));
    if keep { rings } else { Vec::new() }
}

fn bounds(points: &[P2]) -> Option<Rect> {
    let mut it = points.iter();
    let first = it.next()?;
    let mut r = Rect {
        min: *first,
        max: *first,
    };
    for p in it {
        r.min = [r.min[0].min(p[0]), r.min[1].min(p[1])];
        r.max = [r.max[0].max(p[0]), r.max[1].max(p[1])];
    }
    Some(r)
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.min[0] <= b.max[0] && b.min[0] <= a.max[0] && a.min[1] <= b.max[1] && b.min[1] <= a.max[1]
}

/// A PDF color with an underlay's contrast: lowered towards a middle
/// grey.
fn with_contrast(c: [u8; 3], contrast: u8) -> [u8; 3] {
    let k = f64::from(contrast.clamp(20, 100)) / 100.0;
    c.map(|v| {
        (128.0 + (f64::from(v) - 128.0) * k)
            .round()
            .clamp(0.0, 255.0) as u8
    })
}

/// An image's fade (0 to 100) as the view paints it (mitcad#5381): its
/// own, and drawn `faded` (a locked layer's, or the rest of the space
/// while a block or an external reference is edited in place) half of
/// what is left faded again, as the lines around it are
/// ([`super::LOCKED_FADE`]); the app paints its pixels and has no pen
/// opacity of its own for them.
pub(super) fn shown_fade(own: u8, faded: bool) -> u8 {
    let own = own.min(100);
    if !faded {
        return own;
    }
    let kept = (1.0 - f64::from(own) / 100.0) * super::LOCKED_FADE;
    ((1.0 - kept) * 100.0).round().clamp(0.0, 100.0) as u8
}

impl Renderer<'_> {
    /// An image: handed to the app with its frame; the frame and the
    /// file's path only when its file was not found.
    pub(super) fn image(&self, i: &Image, map: &Affine, pen: &Pen, out: &mut TileBuilder) {
        let def = self.tables.image_defs.get(i.definition);
        let found = def.is_some_and(|d| d.loaded);
        let shown = i.display & 1 != 0 || i.display == 0;
        let corners = [
            i.at,
            [i.at[0] + i.u[0] * i.size[0], i.at[1] + i.u[1] * i.size[0]],
            [
                i.at[0] + i.u[0] * i.size[0] + i.v[0] * i.size[1],
                i.at[1] + i.u[1] * i.size[0] + i.v[1] * i.size[1],
            ],
            [i.at[0] + i.v[0] * i.size[1], i.at[1] + i.v[1] * i.size[1]],
        ];
        let clip_ring = crate::underlay::image_clip_ring(i);
        // IMAGEFRAME: 0 no frame, 1 shown and plotted, 2 shown only.
        let frame = match self.header.image_frame {
            0 => !found,
            2 => self.plot.is_none() || !found,
            _ => true,
        };
        let group = self.group_of(pen, out);
        if frame {
            let ring: Vec<P2> = match &clip_ring {
                Some(r) if !i.clip_inverted => r.clone(),
                _ => corners.to_vec(),
            };
            let mut closed: Vec<P2> = ring.iter().map(|p| map.apply(*p)).collect();
            if let Some(first) = closed.first().copied() {
                closed.push(first);
            }
            stroke_into(closed, None, 0.0, group);
            if i.clip_inverted
                && let Some(r) = &clip_ring
            {
                let mut closed: Vec<P2> = r.iter().map(|p| map.apply(*p)).collect();
                if let Some(first) = closed.first().copied() {
                    closed.push(first);
                }
                stroke_into(closed, None, 0.0, group);
            }
        }
        let Some(def) = def else {
            return;
        };
        if !found {
            // The path in words along the frame's lower edge.
            let width = i.u[0].hypot(i.u[1]) * i.size[0];
            let height = (i.v[0].hypot(i.v[1]) * i.size[1]).min(width / 8.0).max(0.0) / 8.0;
            if height > 0.0 && height.is_finite() {
                let rotation = i.u[1].atan2(i.u[0]);
                let up = [-rotation.sin() * height, rotation.cos() * height];
                let text = Text {
                    at: [i.at[0] + up[0], i.at[1] + up[1]],
                    align_at: None,
                    height,
                    text: def.path.clone(),
                    rotation,
                    width_factor: 1.0,
                    oblique: 0.0,
                    style: self.tables.current_text_style,
                    halign: 0,
                    valign: 0,
                    flags: 0,
                };
                self.text_into(&text, map, group);
            }
            return;
        }
        if !shown {
            return;
        }
        let at = map.apply(i.at);
        let u = map.vector([i.u[0] * i.size[0], i.u[1] * i.size[0]]);
        let v = map.vector([i.v[0] * i.size[1], i.v[1] * i.size[1]]);
        let clip = clip_ring
            .map(|r| {
                let mut ring: Vec<P2> = r.iter().map(|p| map.apply(*p)).collect();
                if let Some(first) = ring.first().copied() {
                    ring.push(first);
                }
                flat(&ring)
            })
            .unwrap_or_default();
        group.images.push(ImagePaint {
            file: def.path.clone(),
            found: def.found.clone(),
            definition: def.handle.hex(),
            at,
            u,
            v,
            pixels: i.size,
            inverted: i.clip_inverted && !clip.is_empty(),
            clip,
            brightness: i.brightness,
            contrast: i.contrast,
            fade: shown_fade(i.fade, pen.faded),
            transparent: i.display & 8 != 0,
            page_clip: Vec::new(),
        });
    }

    /// An underlay's page as its paths; a frame of the page when the page
    /// was not read.
    pub(super) fn pdf_underlay(
        &self,
        u: &PdfUnderlay,
        map: &Affine,
        pen: &Pen,
        out: &mut TileBuilder,
    ) {
        let def = self.tables.pdf_defs.get(u.definition);
        let page = def.map(|d| &d.content).filter(|c| !c.is_empty());
        let Some(page) = page else {
            if let Some(corners) = u.page_corners().or_else(|| {
                let unit = if u.unit_mm > 0.0 { u.unit_mm } else { 1.0 };
                let p = PdfUnderlay {
                    page: [210.0, 297.0],
                    unit_mm: unit,
                    ..u.clone()
                };
                p.page_corners()
            }) {
                let group = self.group_of(pen, out);
                let mut ring: Vec<P2> = corners.iter().map(|p| map.apply(*p)).collect();
                ring.push(ring[0]);
                stroke_into(ring, None, 0.0, group);
            }
            return;
        };
        let unit = if u.unit_mm > 0.0 && u.unit_mm.is_finite() {
            u.unit_mm
        } else {
            1.0
        };
        let to_space = |x: f64, y: f64| map.apply(u.place([x / unit, y / unit]));
        let clip: Option<Vec<P2>> = crate::underlay::underlay_clip_ring(u)
            .map(|r| r.into_iter().map(|p| map.apply(p)).collect());
        let inverted = u.flags & UNDERLAY_INVERTED != 0;
        let monochrome = u.flags & UNDERLAY_MONOCHROME != 0;
        // The pen's color and weight, as `group_of` takes them.
        let (pen_color, weight) = match self.plot {
            Some(plot) => plot.pen(pen.color, pen.index, pen.style, pen.weight),
            None => (
                pen.color,
                (self.header.lwdisplay && pen.weight > 0.0).then_some(pen.weight),
            ),
        };
        let base = f64::from(pen.shown_alpha().unwrap_or(u8::MAX));
        let alpha = base * (1.0 - f64::from(u.fade.min(100)) / 100.0);
        let alpha = (alpha < 254.5).then(|| alpha.round().clamp(0.0, 254.0) as u8);
        let window = &self.spec.window;
        let color_of = |c: [u8; 3]| -> Option<[u8; 3]> {
            if monochrome {
                pen_color
            } else {
                Some(with_contrast(c, u.contrast))
            }
        };
        // The page's images and texts (mitcad#5319), in their places
        // among its paths.
        let mut extras: Vec<(u32, Extra<'_>)> = page
            .rasters
            .iter()
            .map(|r| (r.order, Extra::Raster(r)))
            .chain(
                page.runs
                    .iter()
                    .filter(|t| !t.outlined)
                    .map(|t| (t.order, Extra::Text(t))),
            )
            .filter(|(_, e)| page.shows(e.layer(), &u.layers_off))
            .collect();
        extras.sort_by_key(|(order, _)| *order);
        let mut next_extra = 0;
        let look = PageLook {
            u,
            page,
            definition: def.map(|d| d.handle.hex()).unwrap_or_default(),
            unit,
            clip: clip.as_deref(),
            inverted,
            weight,
            alpha,
            faded: pen.faded,
            pen_color,
            monochrome,
        };
        for (index, path) in page.paths.iter().enumerate() {
            while next_extra < extras.len() && extras[next_extra].0 as usize <= index {
                self.page_extra(&extras[next_extra].1, &look, map, out);
                next_extra += 1;
            }
            if !page.shows(path.layer, &u.layers_off) {
                continue;
            }
            let parts: Vec<Vec<P2>> = path
                .parts
                .iter()
                .map(|flat| {
                    flat.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|xy| to_space(xy[0], xy[1]))
                        .collect()
                })
                .collect();
            let all: Vec<P2> = parts.iter().flatten().copied().collect();
            let Some(b) = bounds(&all) else {
                continue;
            };
            if !overlaps(&b, window) {
                continue;
            }
            if let Some(fill) = path.fill {
                let rings: Vec<Vec<P2>> = parts.iter().filter(|p| p.len() >= 3).cloned().collect();
                let rings = match &clip {
                    Some(c) => clip_fill(rings, c, inverted),
                    None => rings,
                };
                if !rings.is_empty() {
                    let group = out.group(color_of(fill), weight, alpha);
                    group.fills.push(rings.iter().map(|r| flat(r)).collect());
                }
            }
            if let Some(stroke) = path.stroke {
                let group = out.group(color_of(stroke), weight, alpha);
                for part in &parts {
                    match &clip {
                        Some(c) => {
                            for piece in clip_polyline(part, c, inverted) {
                                stroke_into(piece, None, 0.0, group);
                            }
                        }
                        None => stroke_into(part.clone(), None, 0.0, group),
                    }
                }
            }
        }
        for (_, extra) in &extras[next_extra..] {
            self.page_extra(extra, &look, map, out);
        }
    }

    /// A PDF page's image or text in a font MitCad has (mitcad#5319).
    fn page_extra(
        &self,
        extra: &Extra<'_>,
        look: &PageLook<'_>,
        map: &Affine,
        out: &mut TileBuilder,
    ) {
        match extra {
            Extra::Raster(r) => self.page_raster(r, look, map, out),
            Extra::Text(t) => self.page_text(t, look, map, out),
        }
    }

    /// A page's image: handed to the app as an attached image is, from
    /// its file in the cache, in a group of its own so that what the page
    /// paints before it is under it and what it paints after over it.
    fn page_raster(&self, r: &PdfImage, look: &PageLook<'_>, map: &Affine, out: &mut TileBuilder) {
        let data = if r.data.is_empty() {
            look.page
                .rasters
                .iter()
                .find(|o| o.id == r.id && !o.data.is_empty())
                .map_or("", |o| o.data.as_str())
        } else {
            r.data.as_str()
        };
        let Some(file) = crate::underlay::image_file(&r.id, data, r.jpeg) else {
            return;
        };
        let place = |p: [f64; 2]| map.apply(look.place(p));
        let at = place(r.at);
        let right = place([r.at[0] + r.u[0], r.at[1] + r.u[1]]);
        let top = place([r.at[0] + r.v[0], r.at[1] + r.v[1]]);
        let far = [right[0] + top[0] - at[0], right[1] + top[1] - at[1]];
        let Some(b) = bounds(&[at, right, top, far]) else {
            return;
        };
        if !overlaps(&b, &self.spec.window) {
            return;
        }
        let page_clip: Vec<Vec<f64>> = r
            .clip
            .iter()
            .map(|ring| {
                let mut pts: Vec<P2> = ring.as_chunks::<2>().0.iter().map(|p| place(*p)).collect();
                if pts.first() != pts.last()
                    && let Some(first) = pts.first().copied()
                {
                    pts.push(first);
                }
                flat(&pts)
            })
            .collect();
        let clip = look
            .clip
            .map(|ring| {
                let mut pts = ring.to_vec();
                if let Some(first) = pts.first().copied() {
                    pts.push(first);
                }
                flat(&pts)
            })
            .unwrap_or_default();
        let path = file.to_string_lossy().into_owned();
        out.seal();
        out.group(None, None, None).images.push(ImagePaint {
            file: path.clone(),
            found: path,
            definition: look.definition.clone(),
            at,
            u: [right[0] - at[0], right[1] - at[1]],
            v: [top[0] - at[0], top[1] - at[1]],
            pixels: [f64::from(r.pixels[0]), f64::from(r.pixels[1])],
            inverted: look.inverted && !clip.is_empty(),
            clip,
            brightness: 50,
            contrast: (look.u.contrast / 2).min(100),
            fade: shown_fade(look.u.fade, look.faded),
            transparent: r.alpha,
            page_clip,
        });
        out.seal();
    }

    /// A page's text in a font MitCad has: a run at its place, size and
    /// slant, within the page's clip and the underlay's.
    fn page_text(&self, t: &PdfText, look: &PageLook<'_>, map: &Affine, out: &mut TileBuilder) {
        let at = look.place(t.at);
        let end = look.place([t.at[0] + t.along[0], t.at[1] + t.along[1]]);
        let top = look.place([t.at[0] + t.up[0] * t.cap, t.at[1] + t.up[1] * t.cap]);
        let along = [end[0] - at[0], end[1] - at[1]];
        let up = [top[0] - at[0], top[1] - at[1]];
        let width = along[0].hypot(along[1]);
        let height = up[0].hypot(up[1]);
        if height.is_nan() || height <= 0.0 {
            return;
        }
        let dir = if width > 0.0 {
            [along[0] / width, along[1] / width]
        } else {
            [up[1] / height, -up[0] / height]
        };
        // The box on the screen, to leave out what the window does not
        // show.
        let corners = [at, end, [end[0] + up[0], end[1] + up[1]], top].map(|p| map.apply(p));
        let Some(b) = bounds(&corners) else {
            return;
        };
        if !overlaps(&b, &self.spec.window) {
            return;
        }
        let Some(mut run) = self.run(map, at, dir, height, width, &t.text) else {
            return;
        };
        // Its letters' slant and whether it is mirrored across its
        // baseline.
        let perp = [-dir[1], dir[0]];
        let (along_up, across_up) = (
            up[0] * dir[0] + up[1] * dir[1],
            up[0] * perp[0] + up[1] * perp[1],
        );
        if across_up < 0.0 {
            run.mirror = 4;
        }
        run.oblique = along_up.atan2(across_up.abs());
        run.font = t.font.clone();
        run.bold = t.bold;
        run.italic = t.italic;
        if let Some(ring) = look.clip {
            run.clips.push(super::RunClip {
                ring: closed_flat(ring.iter().copied()),
                inverted: look.inverted,
            });
        }
        let color = if look.monochrome {
            look.pen_color
        } else {
            Some(with_contrast(t.color, look.u.contrast))
        };
        let group = out.group(color, look.weight, look.alpha);
        if t.clip.is_empty() {
            group.texts.push(run);
            return;
        }
        // Within the page's clip: once for each of its outer rings, with
        // the holes in it.
        let rings: Vec<Vec<P2>> = t
            .clip
            .iter()
            .map(|r| r.as_chunks::<2>().0.to_vec())
            .collect();
        let area = |r: &[P2]| crate::underlay::pdf_clip::signed_area2(r);
        for outer in rings.iter().filter(|r| area(r) > 0.0) {
            let mut copy = run.clone();
            copy.clips.push(super::RunClip {
                ring: closed_flat(outer.iter().map(|p| map.apply(look.place(*p)))),
                inverted: false,
            });
            for hole in rings.iter().filter(|r| area(r) < 0.0) {
                if hole
                    .first()
                    .is_some_and(|p| crate::underlay::pdf_clip::inside_ring(outer, *p))
                {
                    copy.clips.push(super::RunClip {
                        ring: closed_flat(hole.iter().map(|p| map.apply(look.place(*p)))),
                        inverted: true,
                    });
                }
            }
            group.texts.push(copy);
        }
    }
}

/// A page's image or text among its paths.
enum Extra<'p> {
    Raster(&'p PdfImage),
    Text(&'p PdfText),
}

impl Extra<'_> {
    fn layer(&self) -> Option<u32> {
        match self {
            Extra::Raster(r) => r.layer,
            Extra::Text(t) => t.layer,
        }
    }
}

/// How an underlay draws its page: its placing, clip and look.
struct PageLook<'p> {
    u: &'p PdfUnderlay,
    page: &'p PdfPage,
    definition: String,
    unit: f64,
    /// The underlay's clip boundary in the view's coordinates.
    clip: Option<&'p [P2]>,
    inverted: bool,
    weight: Option<f64>,
    alpha: Option<u8>,
    /// Drawn faded (a locked layer, an edit in place): its images too
    /// (mitcad#5381, [`shown_fade`]).
    faded: bool,
    pen_color: Option<[u8; 3]>,
    monochrome: bool,
}

impl PageLook<'_> {
    /// A point of the page (millimetres) in the space.
    fn place(&self, p: [f64; 2]) -> P2 {
        self.u.place([p[0] / self.unit, p[1] / self.unit])
    }
}

/// Points flat, closed.
fn closed_flat(points: impl Iterator<Item = P2>) -> Vec<f64> {
    let mut pts: Vec<P2> = points.collect();
    if pts.first() != pts.last()
        && let Some(first) = pts.first().copied()
    {
        pts.push(first);
    }
    flat(&pts)
}
