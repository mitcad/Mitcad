// SPDX-License-Identifier: MIT
//! Trace: the lines its picks give (docs/cam.md, "Trace"), open or closed,
//! each at its own height: sketch curves, edges, faces' and profiles'
//! outlines, whole sketches with their open curves, whole sketch texts and
//! texts typed in the operation. A text of a single-line font, whose
//! letters a font file draws out and back, is read as its strokes, each
//! once; one of an outline font is cut round both sides of its strokes,
//! which a note tells. And how deep the tip goes from each line: Bottom,
//! else Line Width or Axial Offset, else the Auto depth of a line that
//! lies on the stock's or the part's top.

#[allow(unused_imports)]
use crate::ops::*;

use std::sync::Arc;

use super::patterns::ProgramPlace;
use super::typed_text::TEXT;
use super::{Outlines, SetupFrame};
use crate::SketchFrame;
use crate::cam::engine;
use crate::cam::engine::ops::{
    Fades, FadesTold, Heights, TraceLine, TraceOp, line_depth, single_strokes, specks_on_strokes,
};
use crate::cam::engine::playback::{Meant, cut_program};
use crate::cam::engine::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::cam::engine::stock::{Grid, HeightMap};
use crate::cam::engine::tool::{Cutting, Tool, ToolShape};
use crate::cam::engine::toolpath::Toolpath;
use crate::cam::outline::{self, Chain, Seg};
use crate::cam::{CamInput, CamOperation, CamSetup, CamText, OperationKind, ValueKind};
use crate::document::Document;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::sketch::def::SketchDef;
use crate::sketch::text::{PlacedContour, TextOutline};
use crate::transform::Transform;
use mitcad_cam::geom::{Contour, Vertex};
use serde_json::{Map, Value, json};

/// How deep a line on the top is cut when nothing says how deep: by an end
/// mill, below the line (mm).
pub(super) const AUTO_DEPTH: f64 = 0.2;
/// And by a V-bit: the line's width (mm), more for a wider flat tip.
const AUTO_LINE_WIDTH: f64 = 0.3;
/// How much wider than its flat tip a V-bit's Auto line is.
const WIDER_THAN_TIP: f64 = 0.1;
/// How far apart, as a share of the letters' height, a font file's way out
/// along a stroke and its way back may lie: a unit or two of its grid.
const STROKE_TOLERANCE: f64 = 0.002;
/// A text's lines wider than this share of its height run together.
const CLOSE_LETTERS: f64 = 1.0 / 6.0;

/// How high over its lines and how low under them the block stands that a
/// Trace's fades are tried out in (mm).
const SWEEP_ABOVE: f64 = 1.0;

/// In how many directions that sweep is moved aside by the tolerance of the
/// grid's arcs.
const SWEEP_SIDES: usize = 8;
/// How far, in that tolerance: enough for all of it between two of the
/// directions as well.
const SWEEP_ASIDE: f64 = 1.25;

/// Bottoms this near each other are one (mm).
const SAME_DEPTH: f64 = 1e-6;

const NOT_LEVEL_EDGES: &str = "Edges of the operation are not level with the work plane.";
const NOT_LEVEL_SKETCH: &str = "A sketch of the operation is not level with the work plane.";
const NOT_LEVEL_CURVES: &str = "Sketch curves of the operation are not level with the work plane.";
const NOT_LEVEL_TEXT: &str = "A text of the operation is not level with the work plane.";
pub(super) const NO_LINES: &str =
    "The trace has no lines: pick sketch curves, edges, faces, profiles, a sketch or a text.";

/// Millimetres in words, to the thousandth.
fn mm(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// A text among a Trace's lines.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TracedText {
    /// Its lines, by their index in the operation's outlines.
    pub lines: std::ops::Range<usize>,
    /// Its letters' height (mm).
    pub height: f64,
}

/// How deep a Trace goes from a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TraceDepth {
    /// Every line down to the operation's Bottom.
    Bottom(f64),
    /// So far below each line (a V-bit's Line Width and the Axial Offset).
    Below(f64),
    /// Nothing given: this far below a line on the top or of a text, the
    /// tip on any other line.
    Auto(f64),
}

/// A Trace's values as worked out for its tool.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TraceValues {
    pub depth: TraceDepth,
    /// A V-bit's Line Width: given, or Auto's.
    pub line_width: Option<f64>,
}

impl TraceValues {
    /// How deep the tip goes on a line at `z`; `on_top` when it lies on
    /// the stock's or the part's top or is a text's.
    pub fn bottom(&self, z: f64, on_top: bool) -> f64 {
        match self.depth {
            TraceDepth::Bottom(b) => b,
            TraceDepth::Below(d) => z - d,
            TraceDepth::Auto(d) if on_top => z - d,
            TraceDepth::Auto(_) => z,
        }
    }
}

/// Whether a line at `z` lies on the stock's or the machined bodies' top.
fn lies_on_top(sf: &SetupFrame, z: f64) -> bool {
    z >= sf.stock_max[2].min(sf.bodies_top) - 1e-6
}

/// The segments of an outline in their own order as an outline, closed
/// when it comes back to its start.
fn in_order(segs: &[Seg]) -> Option<Chain> {
    let (first, last) = (segs.first()?, segs.last()?);
    let apart = (first.a[0] - last.b[0]).hypot(first.a[1] - last.b[1]);
    let mut vertices: Vec<Vertex> = segs
        .iter()
        .map(|s| Vertex::new(s.a[0], s.a[1], s.bulge))
        .collect();
    let closed = apart <= outline::JOIN;
    if !closed {
        vertices.push(Vertex::line(last.b[0], last.b[1]));
    }
    let z = first.a[2];
    let level = segs
        .iter()
        .all(|s| (s.a[2] - z).abs() <= outline::JOIN && (s.b[2] - z).abs() <= outline::JOIN);
    Some(Chain {
        contour: Contour { closed, vertices },
        z,
        level,
        heights: Vec::new(),
    })
}

impl Outlines {
    /// A line of a Trace.
    fn add_line(&mut self, line: Contour, z: f64) {
        self.widen(&line);
        self.contours.push((line.clone(), z));
        self.all.push((line, z));
    }

    fn add_level(&mut self, chains: Vec<Chain>, not_level: &str) -> Result<(), String> {
        for chain in chains {
            if !chain.level {
                return Err(not_level.to_owned());
            }
            self.add_line(chain.contour, chain.z);
        }
        Ok(())
    }

    fn note_once(&mut self, note: String) {
        if !self.left_out.contains(&note) {
            self.left_out.push(note);
        }
    }
}

/// What to tell about a Trace's fades: the closed lines, which have none, and
/// the lines too short for theirs, with the lengths they got.
pub(super) fn fade_notes(told: &FadesTold) -> Vec<String> {
    let mut notes = Vec::new();
    match told.closed {
        0 => {}
        1 => notes.push(
            "1 closed line of the trace has no ends to fade: it is cut at its full depth."
                .to_owned(),
        ),
        plural_count => notes.push(format!(
            "{plural_count} closed lines of the trace have no ends to fade: they are cut at their full depth."
        )),
    }
    if !told.shortened.is_empty() {
        // Without a word between the two lengths: the text is a value.
        let lengths = |end: usize| {
            let all = told.shortened.iter().map(|l| l[end]);
            let low = mm(all.clone().fold(f64::INFINITY, f64::min));
            let high = mm(all.fold(0.0, f64::max));
            if high - low < 1e-9 {
                format!("{high} mm")
            } else {
                format!("{low}–{high} mm")
            }
        };
        let fades = |end: usize| told.shortened.iter().any(|l| l[end] > 0.0);
        // A message of its own, translated in turn.
        let cut = match (fades(0), fades(1)) {
            (true, true) => format!(
                "Fade In is cut {} and Fade Out {} long, and they meet at the full depth",
                lengths(0),
                lengths(1)
            ),
            (true, false) => format!("Fade In is cut {} long", lengths(0)),
            _ => format!("Fade Out is cut {} long", lengths(1)),
        };
        notes.push(match told.shortened.len() {
            1 => format!("1 of the trace's lines is too short for the fades: {cut}."),
            plural_count => {
                format!("{plural_count} of the trace's lines are too short for the fades: {cut}.")
            }
        });
    }
    notes
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTraceOps<K: Kernel> {
    /// The lines of a Trace's picks, in the order picked, in the work
    /// coordinates: its outlines, each a line with its height.
    fn cam_trace_outlines(&self, op: &CamOperation, sf: &SetupFrame) -> Result<Outlines, String>;

    fn cam_trace_input(
        &self,
        input: &CamInput,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String>;

    /// Every curve of `sketch` that is not construction, open or closed,
    /// then its texts.
    fn cam_trace_sketch(
        &self,
        sketch: FeatureUid,
        placement: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String>;

    /// A text typed in the operation, laid out as a V-Carve's is.
    #[allow(clippy::too_many_arguments)]
    fn cam_trace_typed_text(
        &self,
        text: &CamText,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String>;

    /// The lines of a text laid out in the sketch frame `frame`, letter by
    /// letter: each stroke of a single-line font once, an outline font's
    /// outlines round, with a note.
    fn cam_trace_text(
        text: &TextOutline,
        frame: &SketchFrame,
        placement: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String>;

    /// How deep a Trace cuts with `tool` (its Line Width, Axial Offset or
    /// Bottom, or Auto).
    fn cam_trace_values(&self, op: &CamOperation, tool: &Tool) -> Result<TraceValues, String>;

    /// A Trace's Axial Offset and Line Width (`trace_axial_offset`,
    /// `trace_line_width`) and how deep below its line that is
    /// (`trace_depth`): set, or by default (`default`: a line on the top).
    fn cam_trace_auto(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        values: &mut Map<String, Value>,
    );

    /// The Bottom a Trace has with none given: its lines' (`lines`), the
    /// lowest and the highest when they differ (`lines_by_line`).
    fn cam_trace_bottom_entry(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Option<Value>;

    /// The bottom of each of a Trace's lines (work Z), in their order.
    fn cam_trace_bottoms(values: &TraceValues, outlines: &Outlines, sf: &SetupFrame) -> Vec<f64>;

    /// How deep into the part a Trace cuts on purpose, line by line: from
    /// it, or from the part's top where it lies over it, down to its bottom;
    /// from its Top to a Bottom given over the lines (a sketch at the part's
    /// foot whose lines are engraved in its top). Beside the lines nothing:
    /// on the wrong side of an outline the tool cuts into the part. Nor
    /// through the stock, but to a Bottom given.
    fn cam_trace_meant(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: &Tool,
        tolerance: f64,
    ) -> Vec<Meant>;

    /// A Trace's Fade In, Fade Out and Fade Shape (none: 0 and Linear).
    fn cam_trace_fades(&self, op: &CamOperation) -> Result<Fades, String>;

    /// The tool once along the lines of a Trace that fades, on their center,
    /// as deep as each place of them is to be cut; None without fades and
    /// beside the lines.
    fn cam_trace_sweep(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: &Tool,
    ) -> Option<Result<Toolpath, String>>;

    /// How low (work Z) each operation of a program is to cut at the nodes
    /// of `grid`, where its copy is: a Trace with fades no lower than the
    /// tool goes along them. None for the others, which cut as deep as they
    /// are meant to wherever they do.
    fn cam_meant_floors(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        placed: &[ProgramPlace],
        program: &Program,
        grid: &Grid,
    ) -> Vec<Option<Arc<Vec<f64>>>>;

    /// What to tell about a Trace's lines: letters its line is too wide
    /// for, and a cut deeper than its tool's flutes.
    fn cam_trace_notes(
        op: &CamOperation,
        outlines: &Outlines,
        bottoms: &[f64],
        top: f64,
        tool: &Tool,
    ) -> Vec<String>;
}

impl<K: Kernel> CamTraceOps<K> for Document<K> {
    fn cam_trace_outlines(&self, op: &CamOperation, sf: &SetupFrame) -> Result<Outlines, String> {
        let mut out = Outlines::default();
        for input in &op.inputs {
            let picked = self.cam_input_placement(input)?;
            for moved in self.cam_nest_moves(sf, input)? {
                let placement = moved.after(&picked);
                self.cam_trace_input(input, &placement, &moved, sf, &mut out)?;
            }
        }
        Ok(out)
    }

    fn cam_trace_input(
        &self,
        input: &CamInput,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String> {
        match input {
            CamInput::Stock => out.add_line(
                Contour::rectangle(
                    [sf.stock_min[0], sf.stock_min[1]],
                    [sf.stock_max[0], sf.stock_max[1]],
                ),
                sf.stock_max[2],
            ),
            CamInput::Face { body, face, .. } => {
                let (loops, z) = self.cam_face_loops(*body, face, placement, sf)?;
                for c in loops {
                    out.add_line(c, z);
                }
            }
            CamInput::Region { sketch, region, .. } => {
                let gone = || "A sketch profile of the operation is gone.".to_owned();
                if let Some(text) = region.text() {
                    let output = self.sketch_output(*sketch).ok_or_else(gone)?;
                    let text = output
                        .texts
                        .iter()
                        .find(|t| t.id == text)
                        .ok_or_else(gone)?;
                    return Self::cam_trace_text(text, &output.frame, placement, sf, out);
                }
                let (frame, profile) = self.profile_region(*sketch, region).ok_or_else(gone)?;
                let (loops, z) = Self::cam_profile_loops(
                    profile,
                    &frame,
                    placement,
                    sf,
                    "A sketch profile of the operation is not level with the work plane.",
                )?;
                for c in loops {
                    out.add_line(c, z);
                }
            }
            CamInput::Sketch { sketch, .. } => {
                self.cam_trace_sketch(*sketch, placement, sf, out)?;
            }
            CamInput::Text {
                text,
                at,
                occurrence,
                ..
            } => {
                self.cam_trace_typed_text(text, at, occurrence, placement, moved, sf, out)?;
            }
            CamInput::Edges { body, edges, .. } => {
                let segs = self.cam_edge_segments(*body, edges, placement, &sf.frame)?;
                out.add_level(outline::chains(segs), NOT_LEVEL_EDGES)?;
            }
            CamInput::Curves { sketch, curves, .. } => {
                let output = self
                    .sketch_output(*sketch)
                    .ok_or_else(|| "A sketch of the operation is gone or failed.".to_owned())?;
                let mut segs = Vec::new();
                for name in curves {
                    let uid = crate::cam::curve_input_uid(name)?;
                    let curve = output
                        .solved
                        .curves
                        .get(&uid)
                        .ok_or_else(|| "A sketch curve of the operation is gone.".to_owned())?;
                    let piece =
                        outline::piece_of_sketch_curve(curve, &output.frame).placed(placement);
                    segs.extend(outline::work_segments(&piece, &sf.frame));
                }
                out.add_level(outline::chains(segs), NOT_LEVEL_CURVES)?;
            }
            CamInput::Point { .. } | CamInput::Body { .. } | CamInput::Avoid { .. } => {}
        }
        Ok(())
    }

    fn cam_trace_sketch(
        &self,
        sketch: FeatureUid,
        placement: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String> {
        let output = self
            .sketch_output(sketch)
            .ok_or_else(|| "A sketch of the operation is gone or failed.".to_owned())?;
        let drawn = match self.feature(sketch).map(|e| &e.def) {
            Some(crate::features::FeatureDef::Sketch(def)) => def,
            _ => return Err("A sketch of the operation is gone or failed.".to_owned()),
        };
        let mut segs = Vec::new();
        for curve in drawn.profile_curves() {
            let Some(curve) = output.solved.curves.get(&curve.id) else {
                continue;
            };
            let piece = outline::piece_of_sketch_curve(curve, &output.frame).placed(placement);
            segs.extend(outline::work_segments(&piece, &sf.frame));
        }
        if segs.is_empty() && output.texts.is_empty() {
            return Err("A sketch of the operation has no curves to trace.".to_owned());
        }
        out.add_level(outline::chains(segs), NOT_LEVEL_SKETCH)?;
        for text in output.texts.iter() {
            Self::cam_trace_text(text, &output.frame, placement, sf, out)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn cam_trace_typed_text(
        &self,
        text: &CamText,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String> {
        let anchor = self.cam_text_anchor(at, occurrence, placement, moved, sf)?;
        let (sketch_text, solved) = self.cam_sketch_text(text, &anchor)?;
        let def = SketchDef {
            texts: vec![sketch_text],
            ..SketchDef::default()
        };
        let frame = SketchFrame {
            origin: sf.frame.to_model([0.0, 0.0, anchor.z()]),
            x_axis: sf.frame.x,
            y_axis: sf.frame.y,
        };
        let texts = def.text_outlines(&solved, self.kernel())?;
        for text in texts.iter().filter(|t| t.id == TEXT) {
            Self::cam_trace_text(text, &frame, &Transform::IDENTITY, sf, out)?;
        }
        Ok(())
    }

    fn cam_trace_text(
        text: &TextOutline,
        frame: &SketchFrame,
        placement: &Transform,
        sf: &SetupFrame,
        out: &mut Outlines,
    ) -> Result<(), String> {
        let height = text.laid_height();
        // As far off as the font's own grid puts the way back.
        let tolerance = (height * STROKE_TOLERANCE).clamp(0.01, 0.2);
        let read = |contours: &[PlacedContour]| -> Result<(Vec<(Contour, f64)>, bool), String> {
            let mut lines = Vec::new();
            // One stroke tells a single-line font: its rings, an o, are
            // drawn round once as well.
            let mut single = false;
            for c in contours {
                let segs: Vec<Seg> = c
                    .parts
                    .iter()
                    .flat_map(|part| {
                        let piece = outline::piece_of_sketch_curve(part, frame).placed(placement);
                        outline::work_segments(&piece, &sf.frame)
                    })
                    .collect();
                let Some(chain) = in_order(&segs) else {
                    continue;
                };
                if !chain.level {
                    return Err(NOT_LEVEL_TEXT.to_owned());
                }
                match single_strokes(&chain.contour, tolerance) {
                    Some(strokes) => {
                        // (A speck alone tells nothing: any font may have one.)
                        single |= strokes.iter().any(|s| s.length() > 2.0 * tolerance);
                        lines.extend(strokes.into_iter().map(|s| (s, chain.z)));
                    }
                    None => lines.push((chain.contour, chain.z)),
                }
            }
            Ok((lines, single))
        };
        // Strokes that cross are as the font has them: merging is for
        // outlines.
        let (lines, single) = match text.unmerged.as_deref().map(read).transpose()? {
            Some((lines, true)) => (lines, true),
            _ => read(&text.contours)?,
        };
        let strokes: Vec<Contour> = lines.iter().map(|(line, _)| line.clone()).collect();
        let lines: Vec<(Contour, f64)> = lines
            .into_iter()
            .zip(specks_on_strokes(&strokes, tolerance))
            .filter_map(|(line, left_out)| (!left_out).then_some(line))
            .collect();
        if lines.is_empty() {
            return Err("A text of the operation has no letters to trace.".to_owned());
        }
        if !single {
            out.note_once(format!(
                "{} is an outline font: the trace cuts round both sides of each stroke. For one cut a stroke choose a single-line font, for letters as wide as they are drawn a V-Carve.",
                if text.family.is_empty() {
                    "The text's font"
                } else {
                    &text.family
                }
            ));
        }
        let first = out.contours.len();
        for (line, z) in lines {
            out.add_line(line, z);
        }
        out.traced_texts.push(TracedText {
            lines: first..out.contours.len(),
            height,
        });
        Ok(())
    }

    fn cam_trace_values(&self, op: &CamOperation, tool: &Tool) -> Result<TraceValues, String> {
        let OperationKind::Trace {
            axial_offset,
            line_width,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Trace.".to_owned());
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        let offset = length(axial_offset)?;
        if offset.is_some_and(|o| !o.is_finite()) {
            return Err("The Axial Offset must be a number.".to_owned());
        }
        if let Some(width) = length(line_width)? {
            let depth = line_depth(tool, width).map_err(|e| e.message)?;
            return Ok(TraceValues {
                depth: TraceDepth::Below(depth - offset.unwrap_or(0.0)),
                line_width: Some(width),
            });
        }
        if let Some(bottom) = length(&op.depths.bottom)? {
            return Ok(TraceValues {
                depth: TraceDepth::Bottom(bottom),
                line_width: None,
            });
        }
        if let Some(offset) = offset {
            return Ok(TraceValues {
                depth: TraceDepth::Below(-offset),
                line_width: None,
            });
        }
        if let ToolShape::VBit { tip_diameter, .. } = tool.shape {
            let width = AUTO_LINE_WIDTH
                .max(tip_diameter + WIDER_THAN_TIP)
                .min(tool.diameter);
            if let Ok(depth) = line_depth(tool, width) {
                return Ok(TraceValues {
                    depth: TraceDepth::Auto(depth),
                    line_width: Some(width),
                });
            }
        }
        Ok(TraceValues {
            depth: TraceDepth::Auto(AUTO_DEPTH),
            line_width: None,
        })
    }

    fn cam_trace_auto(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        values: &mut Map<String, Value>,
    ) {
        let OperationKind::Trace {
            axial_offset,
            line_width,
            ..
        } = &op.kind
        else {
            return;
        };
        let Ok(engine_tool) = tool.engine() else {
            return;
        };
        let Ok(found) = self.cam_trace_values(op, &engine_tool) else {
            return;
        };
        let source = |given: bool| if given { "set" } else { "default" };
        if let Some(width) = found.line_width {
            values.insert(
                "trace_line_width".into(),
                json!({"value": width, "source": source(line_width.is_some())}),
            );
        }
        let (depth, given) = match found.depth {
            TraceDepth::Bottom(_) => return,
            TraceDepth::Below(d) => (d, true),
            TraceDepth::Auto(d) => (d, false),
        };
        values.insert(
            "trace_depth".into(),
            json!({"value": depth, "source": source(given)}),
        );
        let offset = match self.cam_value(axial_offset, ValueKind::Length) {
            Ok(Some(o)) => json!({"value": o, "source": "set"}),
            Ok(None) if found.line_width.is_some() => json!({"value": 0.0, "source": "default"}),
            Ok(None) => json!({"value": -depth, "source": "default"}),
            Err(_) => return,
        };
        values.insert("trace_axial_offset".into(), offset);
    }

    fn cam_trace_bottom_entry(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Option<Value> {
        let machine = self.state().cam.machine(setup.machine.as_deref()?)?;
        let tool = machine.tools.get(op.tool)?.engine().ok()?;
        let values = self.cam_trace_values(op, &tool).ok()?;
        let outlines = self.cam_trace_outlines(op, sf).ok()?;
        let bottoms = Self::cam_trace_bottoms(&values, &outlines, sf);
        let low = bottoms.iter().copied().reduce(f64::min)?;
        let high = bottoms.iter().copied().reduce(f64::max)?;
        Some(if high - low <= SAME_DEPTH {
            json!({"value": low, "source": "lines"})
        } else {
            json!({"min": low, "max": high, "source": "lines_by_line"})
        })
    }

    fn cam_trace_bottoms(values: &TraceValues, outlines: &Outlines, sf: &SetupFrame) -> Vec<f64> {
        outlines
            .contours
            .iter()
            .enumerate()
            .map(|(k, (_, z))| {
                let text = outlines.traced_texts.iter().any(|t| t.lines.contains(&k));
                values.bottom(*z, text || lies_on_top(sf, *z))
            })
            .collect()
    }

    fn cam_trace_meant(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: &Tool,
        tolerance: f64,
    ) -> Vec<Meant> {
        if !matches!(op.kind, OperationKind::Trace { sideways, .. }
            if sideways == crate::cam::Sideways::Off)
        {
            return Vec::new();
        }
        let (Ok(values), Ok(outlines), Ok(levels)) = (
            self.cam_trace_values(op, tool),
            self.cam_trace_outlines(op, sf),
            self.cam_op_levels(op, sf),
        ) else {
            return Vec::new();
        };
        let bottoms = Self::cam_trace_bottoms(&values, &outlines, sf);
        let lines = bottoms.iter().zip(&outlines.contours);
        let meant = lines.map(|(bottom, (_, z))| {
            let over = matches!(values.depth, TraceDepth::Bottom(b) if b >= *z);
            let top = if over { levels.top } else { *z };
            let bottom = match values.depth {
                TraceDepth::Bottom(_) => *bottom,
                _ => bottom.max(sf.over_the_bottom(tolerance)),
            };
            Meant {
                depth: top.min(sf.bodies_top) - bottom,
                top,
            }
        });
        Meant::widest(meant.collect())
    }

    fn cam_trace_fades(&self, op: &CamOperation) -> Result<Fades, String> {
        let OperationKind::Trace {
            fade_in,
            fade_out,
            fade_shape,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Trace.".to_owned());
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        Ok(Fades {
            fade_in: super::non_negative(length(fade_in)?, "The Fade In")?,
            fade_out: super::non_negative(length(fade_out)?, "The Fade Out")?,
            shape: *fade_shape,
        })
    }

    fn cam_trace_sweep(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: &Tool,
    ) -> Option<Result<Toolpath, String>> {
        if !matches!(op.kind, OperationKind::Trace { sideways, .. }
            if sideways == crate::cam::Sideways::Off)
        {
            return None;
        }
        let fades = match self.cam_trace_fades(op) {
            Ok(fades) if fades.is_none() => return None,
            Ok(fades) => fades,
            Err(e) => return Some(Err(e)),
        };
        let sweep = || -> Result<Toolpath, String> {
            let values = self.cam_trace_values(op, tool)?;
            let outlines = self.cam_trace_outlines(op, sf)?;
            let bottoms = Self::cam_trace_bottoms(&values, &outlines, sf);
            let top = self.cam_op_levels(op, sf)?.top;
            let lines = outlines.contours.iter().zip(&bottoms);
            let whole = TraceOp {
                lines: lines
                    .filter(|(_, bottom)| **bottom < top - 1e-9)
                    .map(|((line, _), bottom)| TraceLine {
                        line: line.clone(),
                        top,
                        bottom: *bottom,
                        text: 0,
                    })
                    .collect(),
                sideways: crate::cam::Sideways::Off,
                step_down: tool.flute_length,
                heights: Heights {
                    clearance: top + SWEEP_ABOVE,
                    retract: top + SWEEP_ABOVE,
                    feed: None,
                },
                // (Where it goes is asked, not how fast.)
                cutting: Cutting {
                    spindle_rpm: 1.0,
                    feed: 1.0,
                    plunge_feed: 1.0,
                    ramp_feed: None,
                },
                entry: engine::ops::Entry::Plunge,
                extension: self
                    .cam_value(&op.tangential_extension, ValueKind::Length)?
                    .unwrap_or(0.0),
                one_way: false,
                repeat: 0,
                preserve_order: true,
                order_by_depth: false,
                hop: None,
                fades,
            };
            engine::ops::trace_sweep(&whole, tool).map_err(|e| e.message)
        };
        Some(sweep())
    }

    fn cam_meant_floors(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        placed: &[ProgramPlace],
        program: &Program,
        grid: &Grid,
    ) -> Vec<Option<Arc<Vec<f64>>>> {
        let floor = |place: &ProgramPlace, tool: &Tool| -> Option<Arc<Vec<f64>>> {
            let op = setup.operations.iter().find(|o| o.id == place.id)?;
            let sweep = self.cam_trace_sweep(op, sf, tool)?;
            let found = || -> Result<Vec<f64>, String> {
                let at = self.cam_place_of(setup, sf, place)?;
                let toolpath = engine::pattern::placed(&sweep?, at);
                let (low, high) = toolpath.bounds().ok_or_else(String::new)?;
                // Out of a block as high as the tool starts: what stays as
                // high is not cut on purpose at all.
                let mut map = HeightMap::flat(*grid, low[2] - SWEEP_ABOVE, high[2]);
                let mut alone = Program::new("", high[2]);
                // The passes start on a closed line where they come to it
                // and cut a fade in other stretches: the lines their arcs
                // are cut by lie beside this sweep's, by the grid's tolerance
                // at most. So much to every side is meant too, else a node
                // at the edge of a flat tool would be a gouge as deep as
                // the line.
                let aside = SWEEP_ASIDE * grid.chord_tolerance();
                let round = (0..SWEEP_SIDES).map(|k| {
                    let (sin, cos) =
                        (std::f64::consts::TAU * k as f64 / SWEEP_SIDES as f64).sin_cos();
                    engine::pattern::shifted(&toolpath, [aside * cos, aside * sin])
                });
                let sweeps: Vec<Toolpath> = round.collect();
                for toolpath in std::iter::once(toolpath).chain(sweeps) {
                    alone.operations.push(ProgramOp {
                        name: String::new(),
                        tool: tool.clone(),
                        spindle_rpm: 0.0,
                        spindle: SpindleDirection::default(),
                        coolant: Coolant::default(),
                        toolpath,
                        copy: None,
                        notes: String::new(),
                    });
                }
                cut_program(&alone, &mut map, |_, _| true).map_err(|_| String::new())?;
                Ok(map.z)
            };
            // (Unread, nothing of it is meant.)
            Some(Arc::new(
                found().unwrap_or_else(|_| vec![f64::INFINITY; grid.nodes()]),
            ))
        };
        placed
            .iter()
            .zip(&program.operations)
            .map(|(place, made)| floor(place, &made.tool))
            .collect()
    }

    fn cam_trace_notes(
        op: &CamOperation,
        outlines: &Outlines,
        bottoms: &[f64],
        top: f64,
        tool: &Tool,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        let beside = matches!(op.kind, OperationKind::Trace { sideways, .. }
            if sideways != crate::cam::Sideways::Off);
        // As wide as the tool cuts at the line's height.
        let width = |k: usize| -> f64 {
            let below = outlines.contours[k].1 - bottoms[k];
            match tool.shape {
                ToolShape::VBit {
                    angle,
                    tip_diameter,
                } => (tip_diameter + 2.0 * below.max(0.0) * (angle / 2.0).to_radians().tan())
                    .min(tool.diameter),
                _ => tool.diameter,
            }
        };
        let mut close: Option<(f64, f64)> = None;
        for text in outlines.traced_texts.iter().filter(|_| !beside) {
            let wide = text.lines.clone().map(width).fold(0.0, f64::max);
            if wide > text.height * CLOSE_LETTERS && close.is_none_or(|(h, _)| text.height < h) {
                close = Some((text.height, wide));
            }
        }
        if let Some((height, wide)) = close {
            notes.push(format!(
                "Letters {} mm high run together with lines {} mm wide: use a finer tool, less depth or larger letters.",
                mm(height),
                mm(wide)
            ));
        }
        match bottoms.iter().filter(|b| **b >= top - 1e-9).count() {
            0 => {}
            1 => notes.push(
                "1 of the trace's lines lies at its Top or over it and is not cut.".to_owned(),
            ),
            plural_count => notes.push(format!(
                "{plural_count} of the trace's lines lie at its Top or over it and are not cut."
            )),
        }
        let deepest = bottoms.iter().copied().fold(top, f64::min);
        if top - deepest > tool.flute_length + 1e-6 {
            notes.push(format!(
                "The trace goes {} mm deep below its Top, but the tool's flutes are {} mm long: its shank can rub.",
                mm(top - deepest),
                mm(tool.flute_length)
            ));
        }
        notes
    }
}
