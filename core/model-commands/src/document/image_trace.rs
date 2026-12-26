// SPDX-License-Identifier: MIT
//! Trace Image (mitcad#2674; reference/app-and-agents.md, "Trace Image"): an image
//! reference that lies on a sketch's plane (or a plane parallel to it)
//! traced into the sketch's own curves. The image's pixels are decoded and
//! traced by `mitcad-image-trace` (the whole image or a region of it, the
//! live wire through points, a brushed corridor), the paths are mapped
//! through the image's placement and calibration into the sketch's
//! coordinates, and fitted into lines, arcs, circles and splines with
//! their evident relations (`mitcad_sketch::trace_fit`). One undo step;
//! the image is not changed. A preview gives the same curves without
//! changing anything.
//!
//! Every place in a request is in the sketch's coordinates (mm), as the
//! sketch tool picks them.

#[allow(unused_imports)]
use crate::ops::*;
use std::sync::{Arc, Mutex};

use mitcad_image_trace::{self as image_trace, Detect, Grey, TraceInput, TraceOptions};
use mitcad_vec3::{cross, dot, sub};

use super::{Document, EmbeddedImage, ModelError, invalid};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sketch::edit::EditReport;
use crate::sketch::trace_fit::{self, FitOptions, TracePlan};

/// A region of the image to trace, in the sketch's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum TraceRegion {
    /// Two opposite corners of a box along the sketch's axes.
    Box([[f64; 2]; 2]),
    /// A polygon's corners.
    Polygon(Vec<[f64; 2]>),
    /// Painted strokes of a brush `width` mm wide.
    Strokes {
        lines: Vec<Vec<[f64; 2]>>,
        width: f64,
    },
}

/// What is traced.
#[derive(Debug, Clone, PartialEq)]
pub enum TraceMode {
    /// Every outline (middle line, edge) of the image.
    Whole,
    /// Those inside the region.
    Region(TraceRegion),
    /// The path along the image's strongest edges through the points (each
    /// moved to the strongest edge near it), back to the first when
    /// closed.
    Magnetic { points: Vec<[f64; 2]>, closed: bool },
    /// The one edge or thin stroke that runs inside the corridor brushed
    /// along the polyline, the brush `width` mm wide.
    Corridor { line: Vec<[f64; 2]>, width: f64 },
}

/// How it is traced and fitted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceSettings {
    /// What the whole image or a region is traced into.
    pub detect: Detect,
    /// The ink's brightness level (0 to 1); automatic when None.
    pub level: Option<f64>,
    /// The edges' sensitivity, 0 to 1 (contrast threshold).
    pub sensitivity: f64,
    /// The largest distance of the curves from the traced path (mm); one
    /// and a half of the image's pixel when None.
    pub tolerance: Option<f64>,
    /// Sharper turns than this are corners (degrees).
    pub corner_angle: f64,
    /// Splines where lines and arcs would take many pieces.
    pub splines: bool,
    /// Outlines and lines smaller than this are left out (mm); ten of the
    /// image's pixels when None.
    pub least_size: Option<f64>,
    /// Horizontal, vertical and tangent relations.
    pub constraints: bool,
}

impl Default for TraceSettings {
    fn default() -> Self {
        Self {
            detect: Detect::Auto,
            level: None,
            sensitivity: 0.5,
            tolerance: None,
            corner_angle: 30.0,
            splines: false,
            least_size: None,
            constraints: true,
        }
    }
}

/// A trace: the image reference (by name), the sketch it goes into, what
/// and how.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageTrace {
    pub sketch: FeatureUid,
    pub image: String,
    pub mode: TraceMode,
    pub settings: TraceSettings,
}

/// What a trace finds before anything goes into the sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct TracePreview {
    /// The fitted curves, in the sketch's coordinates.
    pub plan: TracePlan,
    /// The traced paths before fitting, in the sketch's coordinates
    /// (points, closed).
    pub paths: Vec<(Vec<[f64; 2]>, bool)>,
    /// What the whole image or a region was traced into.
    pub detected: Option<Detect>,
    /// The ink's level used (0 to 1).
    pub level: Option<f64>,
    /// Outlines and lines left out as smaller than the least size.
    pub left_out: usize,
    /// The least size used (mm).
    pub least_size: f64,
    /// The size of the image's pixel in the sketch (mm).
    pub pixel: f64,
    /// What the user is to know, in words.
    pub notes: Vec<String>,
}

/// What a trace put into the sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceOutcome {
    pub preview: TracePreview,
    /// The curves made, path by path.
    pub curves: Vec<EntityUid>,
    /// The relations added.
    pub constraints: usize,
    pub report: EditReport,
}

/// How the image's pixels lie in the sketch: sketch point = `origin` +
/// `u` × along + `v` × down.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PixelMap {
    origin: [f64; 2],
    along: [f64; 2],
    down: [f64; 2],
}

impl PixelMap {
    /// The sketch point of a pixel place.
    fn in_sketch(&self, p: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + p[0] * self.along[0] + p[1] * self.down[0],
            self.origin[1] + p[0] * self.along[1] + p[1] * self.down[1],
        ]
    }

    /// The pixel place of a sketch point.
    fn in_pixels(&self, q: [f64; 2]) -> [f64; 2] {
        let d = [q[0] - self.origin[0], q[1] - self.origin[1]];
        let det = self.along[0] * self.down[1] - self.along[1] * self.down[0];
        [
            (d[0] * self.down[1] - d[1] * self.down[0]) / det,
            (self.along[0] * d[1] - self.along[1] * d[0]) / det,
        ]
    }

    /// The size of a pixel in the sketch.
    fn pixel(&self) -> f64 {
        self.along[0].hypot(self.along[1])
    }
}

/// The image decoded last, by its format and its file's SHA-256: the
/// sketch tool's magnetic path asks for a trace at each move of the
/// pointer (mitcad#2674), and a scanned drawing decoded again each time
/// would make the path lag behind it.
pub(crate) type DecodedImage = (String, String, Arc<Grey>);
static DECODED: Mutex<Option<DecodedImage>> = Mutex::new(None);

/// The image's pixels, decoded once while the same image is traced again.
fn decoded(image: &EmbeddedImage) -> Result<Arc<Grey>, ModelError> {
    let key = image.data.sha256();
    if let Ok(last) = DECODED.lock()
        && let Some((format, sha, grey)) = last.as_ref()
        && *format == image.format
        && sha == key
    {
        return Ok(Arc::clone(grey));
    }
    // The file's bytes as they are (`ImageData::bytes` takes only the PNG
    // and JPEG files of appearances).
    let bytes = crate::base64::decode(image.data.base64())
        .map_err(|e| invalid(format!("the image is no base64 data: {e}")))?;
    let grey = Arc::new(image_trace::decode(&image.format, &bytes).map_err(invalid)?);
    if let Ok(mut last) = DECODED.lock() {
        *last = Some((image.format.clone(), key.to_owned(), Arc::clone(&grey)));
    }
    Ok(grey)
}

/// Why nothing was traced, in words, for a trace that found nothing.
fn nothing_found(mode: &TraceMode, left_out: usize) -> &'static str {
    match (mode, left_out > 0) {
        (TraceMode::Whole, false) => "the image has no outlines or lines to trace",
        (TraceMode::Whole, true) => {
            "the image has no outlines or lines to trace: all it has is smaller than the least size"
        }
        (TraceMode::Region(_), false) => "the region holds no outlines or lines to trace",
        (TraceMode::Region(_), true) => {
            "the region holds no outlines or lines to trace: all it holds is smaller than the \
             least size"
        }
        (TraceMode::Magnetic { .. }, _) => "no edge was found between the points",
        (TraceMode::Corridor { .. }, _) => "no edge or stroke runs along the corridor",
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ImageTraceCommands<K: Kernel> {
    /// The curves a trace would make, without changing anything.
    fn trace_image_preview(&self, request: &ImageTrace) -> Result<TracePreview, ModelError>;

    /// Traces the image into the sketch: its curves and relations added in
    /// one undo step `Trace Image into Sketch1`. A trace that finds nothing
    /// is refused, saying so in words.
    fn trace_image(&mut self, request: &ImageTrace) -> Result<TraceOutcome, ModelError>;
}

impl<K: Kernel> ImageTraceCommands<K> for Document<K> {
    fn trace_image_preview(&self, request: &ImageTrace) -> Result<TracePreview, ModelError> {
        let map = self.pixel_map(request.sketch, &request.image)?;
        let reference = self.image_reference(&request.image)?;
        let grey = decoded(&reference.image)?;
        let pixel = map.pixel();
        let settings = &request.settings;
        let least_size = settings.least_size.unwrap_or(10.0 * pixel).max(0.0);
        let tolerance = settings.tolerance.unwrap_or(1.5 * pixel);
        if tolerance.is_nan() || tolerance <= 0.0 {
            return Err(invalid("the tolerance must be greater than zero"));
        }
        if !(0.0..=1.0).contains(&settings.sensitivity) {
            return Err(invalid("the edge sensitivity must be from 0 to 1"));
        }
        if settings.level.is_some_and(|l| !(0.0..=1.0).contains(&l)) {
            return Err(invalid("the ink's level must be from 0 to 1"));
        }
        if !(1.0..=179.0).contains(&settings.corner_angle) {
            return Err(invalid("the corner angle must be from 1 to 179 degrees"));
        }
        let to_pixels = |points: &[[f64; 2]]| -> Vec<[f64; 2]> {
            points.iter().map(|p| map.in_pixels(*p)).collect()
        };
        let input = match &request.mode {
            TraceMode::Whole => TraceInput::Whole,
            TraceMode::Region(TraceRegion::Box([a, b])) => {
                // The box's corners along the sketch's axes, in pixels.
                let corners = [*a, [b[0], a[1]], *b, [a[0], b[1]]];
                TraceInput::Region(image_trace::Region::Polygon(to_pixels(&corners)))
            }
            TraceMode::Region(TraceRegion::Polygon(corners)) => {
                if corners.len() < 3 {
                    return Err(invalid("a polygon region needs at least three corners"));
                }
                TraceInput::Region(image_trace::Region::Polygon(to_pixels(corners)))
            }
            TraceMode::Region(TraceRegion::Strokes { lines, width }) => {
                if width.is_nan() || *width <= 0.0 {
                    return Err(invalid("the brush width must be greater than zero"));
                }
                TraceInput::Region(image_trace::Region::Strokes {
                    lines: lines.iter().map(|l| to_pixels(l)).collect(),
                    width: width / pixel,
                })
            }
            TraceMode::Magnetic { points, closed } => TraceInput::Magnetic {
                points: to_pixels(points),
                closed: *closed,
            },
            TraceMode::Corridor { line, width } => {
                if width.is_nan() || *width <= 0.0 {
                    return Err(invalid("the brush width must be greater than zero"));
                }
                TraceInput::Corridor {
                    line: to_pixels(line),
                    width: width / pixel,
                }
            }
        };
        let options = TraceOptions {
            detect: settings.detect,
            level: settings.level,
            sensitivity: settings.sensitivity,
            least_size: least_size / pixel,
        };
        let traced = image_trace::trace(&grey, &input, &options).map_err(invalid)?;
        let paths: Vec<(Vec<[f64; 2]>, bool)> = traced
            .paths
            .iter()
            .map(|p| {
                (
                    p.points.iter().map(|q| map.in_sketch(*q)).collect(),
                    p.closed,
                )
            })
            .collect();
        let plan = trace_fit::plan(
            &paths,
            &FitOptions {
                tolerance,
                corner_angle: settings.corner_angle,
                splines: settings.splines,
                pixel,
                constraints: settings.constraints,
            },
        );
        Ok(TracePreview {
            plan,
            paths,
            detected: traced.detected,
            level: traced.level,
            left_out: traced.left_out,
            least_size,
            pixel,
            notes: traced.notes,
        })
    }

    fn trace_image(&mut self, request: &ImageTrace) -> Result<TraceOutcome, ModelError> {
        let preview = self.trace_image_preview(request)?;
        if preview.plan.paths.is_empty() {
            return Err(invalid(nothing_found(&request.mode, preview.left_out)));
        }
        let (made, mut report) =
            self.edit_sketch(request.sketch, "Trace Image into {sketch}", |edit| {
                trace_fit::insert(edit, &preview.plan)
            })?;
        if made.relations_dropped {
            report.warnings.push(
                "the traced curves did not solve with their horizontal, vertical and tangent \
                 relations, so they were added without them"
                    .to_owned(),
            );
        }
        Ok(TraceOutcome {
            preview,
            curves: made.curves,
            constraints: made.constraints,
            report,
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait ImageTraceOps<K: Kernel> {
    /// How the image's pixels lie in the sketch's coordinates, or why the
    /// image cannot be traced into it (it lies on another plane).
    fn pixel_map(&self, sketch: FeatureUid, image: &str) -> Result<PixelMap, ModelError>;
}

impl<K: Kernel> ImageTraceOps<K> for Document<K> {
    fn pixel_map(&self, sketch: FeatureUid, image: &str) -> Result<PixelMap, ModelError> {
        let reference = self.image_reference(image)?;
        let [origin, along, down] = self
            .image_pixel_frame(reference)
            .map_err(|e| invalid(format!("the image's plane: {e}")))?;
        let fail = |e: String| invalid(format!("trace image: {e}"));
        let found = self.projection_target(sketch, None, None, &fail)?;
        let frame = found.frame;
        // The sketch's frame in the design: through its component's
        // occurrence.
        let component = self.state.features[found.position].component;
        let paths = self.assembly().paths_to(component);
        let transform = self.path_transform(paths.first().map_or(&[][..], |p| &p[..]));
        let o = transform.apply_point(frame.origin);
        let x = transform.apply_vector(frame.x_axis);
        let y = transform.apply_vector(frame.y_axis);
        let normal = cross(x, y);
        let image_normal = cross(along, down);
        let lengths = (dot(normal, normal) * dot(image_normal, image_normal)).sqrt();
        if lengths <= 0.0 || dot(normal, image_normal).abs() < (1.0 - 1e-6) * lengths {
            return Err(invalid(
                "the image does not lie on the sketch's plane or a plane parallel to it",
            ));
        }
        let in_sketch = |p: [f64; 3]| [dot(sub(p, o), x), dot(sub(p, o), y)];
        let on_sketch = |v: [f64; 3]| [dot(v, x), dot(v, y)];
        Ok(PixelMap {
            origin: in_sketch(origin),
            along: on_sketch(along),
            down: on_sketch(down),
        })
    }
}
