// SPDX-License-Identifier: MIT
//! The modes of Trace Image together: what is traced (the whole image, a
//! region of it, the live wire through points, a brushed corridor) and
//! how (outlines, middle lines or edges), with the paths smaller than the
//! least size left out. Everything in pixel coordinates.

use crate::corridor::{self, Found};
use crate::edges;
use crate::grey::{Grey, Mask};
use crate::livewire;
use crate::outline::{self, dark_ink, otsu};
use crate::path::Path;

/// The most pixels the whole image is traced at; a larger image is traced
/// smaller by a whole factor (a warning says so).
pub const MAX_TRACED: usize = 1 << 24;

/// How far a magnetic point is moved to the strongest edge near it,
/// pixels.
pub const SNAP_RADIUS: f64 = 6.0;

/// Room around a region for the smoothing and the gradient, pixels.
const MARGIN: usize = 8;

/// What the whole image or a region is traced into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detect {
    /// Middle lines when the ink is thin strokes, else outlines.
    Auto,
    /// The ink's outlines: closed loops.
    Outline,
    /// The middle lines of the ink's strokes.
    Centerline,
    /// The edges of the image (a photo).
    Edges,
}

impl Detect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Outline => "outline",
            Self::Centerline => "centerline",
            Self::Edges => "edges",
        }
    }
}

/// A part of the image to trace.
#[derive(Debug, Clone, PartialEq)]
pub enum Region {
    /// Two opposite corners.
    Box([[f64; 2]; 2]),
    /// The corners of a polygon.
    Polygon(Vec<[f64; 2]>),
    /// Brush strokes of a width (painted).
    Strokes {
        lines: Vec<Vec<[f64; 2]>>,
        width: f64,
    },
}

impl Region {
    /// Its bounding box `[x0, y0, x1, y1]` in pixels, None when it has no
    /// points.
    fn bounds(&self) -> Option<[f64; 4]> {
        let (points, grow): (Vec<[f64; 2]>, f64) = match self {
            Self::Box(corners) => (corners.to_vec(), 0.0),
            Self::Polygon(corners) => (corners.clone(), 0.0),
            Self::Strokes { lines, width } => (lines.concat(), width / 2.0),
        };
        let first = points.first()?;
        let mut b = [first[0], first[1], first[0], first[1]];
        for p in &points {
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
        }
        Some([b[0] - grow, b[1] - grow, b[2] + grow, b[3] + grow])
    }

    /// Its pixels in an image of `width × height` whose pixel `(0, 0)` is
    /// the whole image's `offset`.
    fn mask(&self, width: usize, height: usize, offset: [f64; 2]) -> Mask {
        let moved = |p: &[f64; 2]| [p[0] - offset[0], p[1] - offset[1]];
        match self {
            Self::Box([a, b]) => {
                let (a, b) = (moved(a), moved(b));
                let corners = [a, [b[0], a[1]], b, [a[0], b[1]]];
                Mask::polygon(width, height, &corners)
            }
            Self::Polygon(corners) => {
                let corners: Vec<[f64; 2]> = corners.iter().map(moved).collect();
                Mask::polygon(width, height, &corners)
            }
            Self::Strokes { lines, width: w } => {
                let mut mask = Mask::empty(width, height);
                for line in lines {
                    let line: Vec<[f64; 2]> = line.iter().map(moved).collect();
                    mask.add_stroke(&line, w / 2.0);
                }
                mask
            }
        }
    }
}

/// What is traced.
#[derive(Debug, Clone, PartialEq)]
pub enum TraceInput {
    /// Every outline (line, edge) of the image.
    Whole,
    /// Those inside the region.
    Region(Region),
    /// The live wire through the points, back to the first when closed.
    Magnetic { points: Vec<[f64; 2]>, closed: bool },
    /// The line that runs along the brushed corridor.
    Corridor { line: Vec<[f64; 2]>, width: f64 },
}

/// How it is traced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceOptions {
    pub detect: Detect,
    /// The ink's brightness level (0 to 1); Otsu's when None.
    pub level: Option<f64>,
    /// The edges' sensitivity (0 to 1; [`edges::contrast`]).
    pub sensitivity: f64,
    /// Paths smaller than this (pixels) are left out
    /// ([`Path::smaller_than`]).
    pub least_size: f64,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            detect: Detect::Auto,
            level: None,
            sensitivity: 0.5,
            least_size: 10.0,
        }
    }
}

/// What a trace found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Traced {
    pub paths: Vec<Path>,
    /// What the whole image or region was traced into (Auto decided);
    /// None for the magnetic and corridor modes.
    pub detected: Option<Detect>,
    /// The ink's level used for outlines and middle lines.
    pub level: Option<f64>,
    /// Paths left out as smaller than the least size.
    pub left_out: usize,
    /// In words: an image traced smaller, a corridor that found a thin
    /// stroke's middle line.
    pub notes: Vec<String>,
}

/// Traces the image (see the module docs). An error says in words why
/// nothing could be traced; a trace that finds nothing has no paths.
pub fn trace(grey: &Grey, input: &TraceInput, options: &TraceOptions) -> Result<Traced, String> {
    if grey.width == 0 || grey.height == 0 {
        return Err("the image has no pixels".to_owned());
    }
    match input {
        TraceInput::Whole => {
            let pixels = grey.width * grey.height;
            let mut factor = 1;
            while pixels / (factor * factor) > MAX_TRACED {
                factor += 1;
            }
            let mut traced = if factor > 1 {
                let small = grey.shrunk(factor);
                let mut small_options = *options;
                small_options.least_size /= factor as f64;
                let mut traced = detect(&small, &small_options, None)?;
                for path in &mut traced.paths {
                    for p in &mut path.points {
                        p[0] *= factor as f64;
                        p[1] *= factor as f64;
                    }
                }
                traced.notes.push(format!(
                    "the image is large: it was traced at 1/{factor} of its pixels across"
                ));
                traced
            } else {
                detect(grey, options, None)?
            };
            traced.paths.retain(|p| p.points.len() >= 2);
            Ok(traced)
        }
        TraceInput::Region(region) => {
            let b = region.bounds().ok_or("the region to trace has no points")?;
            let x0 = (b[0].floor().max(0.0) as usize).saturating_sub(MARGIN);
            let y0 = (b[1].floor().max(0.0) as usize).saturating_sub(MARGIN);
            let x1 = ((b[2].ceil().max(0.0) as usize) + MARGIN).min(grey.width);
            let y1 = ((b[3].ceil().max(0.0) as usize) + MARGIN).min(grey.height);
            if x0 >= x1 || y0 >= y1 {
                return Err("the region to trace lies outside the image".to_owned());
            }
            let part = grey.crop(x0, y0, x1 - x0, y1 - y0);
            let offset = [x0 as f64, y0 as f64];
            let mask = region.mask(part.width, part.height, offset);
            if mask.count() == 0 {
                return Err("the region to trace lies outside the image".to_owned());
            }
            let mut traced = detect(&part, options, Some(&mask))?;
            traced.paths = traced.paths.into_iter().map(|p| p.moved(offset)).collect();
            Ok(traced)
        }
        TraceInput::Magnetic { points, closed } => {
            if points.len() < 2 {
                return Err("the magnetic trace needs at least two points".to_owned());
            }
            let (part, offset) = around(grey, points, 32.0);
            let local: Vec<[f64; 2]> = points
                .iter()
                .map(|p| [p[0] - offset[0], p[1] - offset[1]])
                .collect();
            let found = edges::detect(&part, options.sensitivity);
            let path = livewire::through(&found, &local, *closed, SNAP_RADIUS)
                .ok_or("no path along the image's edges joins the points")?;
            Ok(Traced {
                paths: vec![path.moved(offset)],
                ..Traced::default()
            })
        }
        TraceInput::Corridor { line, width } => {
            if width.is_nan() || width.is_infinite() || *width <= 0.0 {
                return Err("the brush width must be greater than zero".to_owned());
            }
            let (part, offset) = around(grey, line, width / 2.0 + MARGIN as f64);
            let local: Vec<[f64; 2]> = line
                .iter()
                .map(|p| [p[0] - offset[0], p[1] - offset[1]])
                .collect();
            let found = edges::detect(&part, options.sensitivity);
            let (path, note) = match corridor::follow(&part, &found, &local, *width)? {
                Found::Stroke(path) => (
                    path,
                    Some("the corridor follows the middle of a thin stroke".to_owned()),
                ),
                Found::Edge(path) => (path, None),
            };
            Ok(Traced {
                paths: vec![path.moved(offset)],
                notes: note.into_iter().collect(),
                ..Traced::default()
            })
        }
    }
}

/// The part of the image around the points with `room` pixels on each
/// side, and where it starts.
fn around(grey: &Grey, points: &[[f64; 2]], room: f64) -> (Grey, [f64; 2]) {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in points {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    // Room for a live wire that bends away from the straight line.
    let room = room.max(0.25 * (b[2] - b[0]).max(b[3] - b[1]));
    let x0 = (b[0] - room).floor().clamp(0.0, grey.width as f64) as usize;
    let y0 = (b[1] - room).floor().clamp(0.0, grey.height as f64) as usize;
    let x1 = ((b[2] + room).ceil().clamp(0.0, grey.width as f64) as usize).max(x0 + 1);
    let y1 = ((b[3] + room).ceil().clamp(0.0, grey.height as f64) as usize).max(y0 + 1);
    let x0 = x0.min(grey.width - 1);
    let y0 = y0.min(grey.height - 1);
    (grey.crop(x0, y0, x1 - x0, y1 - y0), [x0 as f64, y0 as f64])
}

/// The outlines, middle lines or edges of `grey`, those inside `mask`
/// (the parts inside), the small ones left out.
fn detect(grey: &Grey, options: &TraceOptions, mask: Option<&Mask>) -> Result<Traced, String> {
    let level = options
        .level
        .map_or_else(|| otsu(grey), |l| l.clamp(0.0, 1.0) as f32);
    let dark = dark_ink(grey, level);
    let ink = outline::ink(grey, level, dark);
    let detected = match options.detect {
        Detect::Auto => {
            if thin_strokes(&ink) {
                Detect::Centerline
            } else {
                Detect::Outline
            }
        }
        other => other,
    };
    let paths = match detected {
        Detect::Edges => edges::paths(&edges::detect(grey, options.sensitivity)),
        Detect::Centerline => crate::centerline::paths(&ink),
        _ => outline::outlines(grey, level, dark),
    };
    let mut traced = Traced {
        detected: Some(detected),
        level: (detected != Detect::Edges).then_some(f64::from(level)),
        ..Traced::default()
    };
    for path in paths {
        let parts = match mask {
            Some(mask) => path.inside(mask),
            None => vec![path],
        };
        for part in parts {
            if part.smaller_than(options.least_size) {
                traced.left_out += 1;
            } else {
                traced.paths.push(part);
            }
        }
    }
    Ok(traced)
}

/// Whether the ink is thin strokes (a line drawing): twice its area over
/// its border, about a stroke's width, is at most 8 pixels.
fn thin_strokes(ink: &Mask) -> bool {
    let (w, h) = (ink.width, ink.height);
    let mut area = 0usize;
    let mut border = 0usize;
    for y in 0..h {
        for x in 0..w {
            if !ink.get(x, y) {
                continue;
            }
            area += 1;
            let edge = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || !ink.get(x - 1, y)
                || !ink.get(x + 1, y)
                || !ink.get(x, y - 1)
                || !ink.get(x, y + 1);
            border += usize::from(edge);
        }
    }
    // No ink worth the name: outlines (of nothing, or of the few specks).
    if area < 16 || border == 0 {
        return false;
    }
    2.0 * area as f64 / border as f64 <= 8.0
}
