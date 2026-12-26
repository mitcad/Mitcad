// SPDX-License-Identifier: MIT
//! A V-Carve's text and sketches (mitcad#5836): every closed area of a
//! sketch in one pick (`CamInput::Sketch`, its outline set, even-odd), a
//! text typed in the operation (`CamInput::Text`, laid out as a sketch text
//! is, by `mitcad_sketch::text::layout`, at a point, along a straight or
//! round edge or sketch curve, or at a planar face's middle), the letters of
//! a whole sketch text or a typed one in their order in the text (left to
//! right) with their characters and the text's height, which the V-Carve
//! names when a letter's strokes are narrower than its tip, and Edit as
//! Sketch (`cam_operation_text_to_sketch`): the typed text made a sketch of
//! its own that the operation then carves whole (`r{t<n>}`), in one undo
//! step. A typed text in a font file (mitcad#6177) keeps the file's letters
//! with the operation, as a sketch text does ([`read_font_file`]).

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use super::{GONE_BODY, SetupFrame, level_loops};
use crate::cam::engine::ops::VCarveLetter;
use crate::cam::outline::{self, Seg};
use crate::cam::{CamInput, CamOperation, CamText, ValueKind, typed_texts};
use crate::document::{Document, ModelError, invalid};
use crate::features::geom_ref::GeomRef;
use crate::features::{FeatureDef, OccurrencePath};
use crate::ids::{ComponentUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sketch::def::{FrameDef, SketchDef, SketchPlane, region_glyph, text_ink_in};
use crate::sketch::fonts::SINGLE_LINE_FONT;
use crate::sketch::geometry::Curve2;
use crate::sketch::solve::Solved;
use crate::sketch::text::TextOutline;
use crate::sketch::{Entity, EntityKind, SketchText, TextPath, TextVAlign};
use crate::topo::{CurveId, RegionKey, TopoName};
use crate::transform::Transform;
use crate::{ProfileRegion, SketchFrame};
use mitcad_cam::geom::Contour;

/// The id of a typed text where it is laid out, and of the curve it runs
/// along.
pub(super) const TEXT: EntityUid = EntityUid(1);
const PATH: EntityUid = EntityUid(2);

/// How far apart in Z the ends of an edge a text runs along may be and
/// still be level (mm).
const LEVEL: f64 = 1e-6;

const NOT_LEVEL: &str =
    "The edge or curve the typed text runs along is not level with the work plane.";
const NO_PATH: &str = "A typed text runs along one straight or round edge or sketch curve: place it at a point, such an edge or a planar face.";

const NO_LETTERS: &str = "The letters of the typed text are not stored with the design in its font file: choose the font file again.";
const UNREADABLE_FONT: &str =
    "The font file of the typed text cannot be read: choose another font or font file.";

/// The letters of a typed text whose font is a file chosen in this session
/// (mitcad#6177), read from it and stored with the text with its family and
/// licence note; nothing for an installed font or letters stored already. A
/// path that came with the design is never read (mitcad#929).
fn read_font_file(text: &mut CamText) -> Result<(), String> {
    let Some(file) = &text.font_file else {
        return Ok(());
    };
    if text.letters_stored() {
        return Ok(());
    }
    if !file.chosen {
        return Err(NO_LETTERS.to_owned());
    }
    let mut read = SketchText {
        bold: text.bold,
        italic: text.italic,
        ..SketchText::new(TEXT, &text.words, [0.0, 0.0], 1.0)
    };
    crate::sketch::text::use_font_file(&mut read, &file.path)
        .map_err(|_| UNREADABLE_FONT.to_owned())?;
    text.font = read.font;
    text.font_file = read.font_file;
    text.glyphs = read.glyphs;
    Ok(())
}

/// [`read_font_file`] for the typed texts of an operation added or edited.
pub(super) fn read_font_files(op: &mut CamOperation) -> Result<(), String> {
    typed_texts(&mut op.inputs).try_for_each(read_font_file)
}

/// Where a typed text is placed, in the work coordinates: at a point, or
/// along a line or an arc (read from its other end, turned to read left to
/// right, when `flip`), at the height `z`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Anchor {
    Point { at: [f64; 2], z: f64 },
    Path { curve: Curve2, z: f64, flip: bool },
}

impl Anchor {
    pub(super) fn z(&self) -> f64 {
        match self {
            Anchor::Point { z, .. } | Anchor::Path { z, .. } => *z,
        }
    }
}

/// The areas a pick or a typed text gives: each one's loops in the work
/// plane, their height and the letter it is, when it is one.
pub(crate) type Areas = Vec<(Vec<Contour>, f64, Option<VCarveLetter>)>;

/// Commands and queries of this file, on a document.
pub trait CamTypedTextCommands<K: Kernel> {
    /// Edit as Sketch (mitcad#5836, `cam_operation_text_to_sketch`): the
    /// typed text of V-Carve `operation` made a sketch of its own in the
    /// design (on the work plane at the text's height, the sketch's x and y
    /// the work's; a text along an edge runs along a fixed construction
    /// copy of it), and the operation's input that sketch's whole text, so
    /// that the text is edited as any sketch text and the V-Carve follows.
    /// One undo step. Returns the sketch and its text.
    fn cam_operation_text_to_sketch(
        &mut self,
        operation: u32,
    ) -> Result<(FeatureUid, EntityUid), ModelError>;
}

impl<K: Kernel> CamTypedTextCommands<K> for Document<K> {
    fn cam_operation_text_to_sketch(
        &mut self,
        operation: u32,
    ) -> Result<(FeatureUid, EntityUid), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let setup = &self.state().cam.setups[s];
        let op = &setup.operations[o];
        let Some(k) = op
            .inputs
            .iter()
            .position(|i| matches!(i, CamInput::Text { .. }))
        else {
            return Err(invalid(
                "The operation has no typed text to edit as a sketch.",
            ));
        };
        let CamInput::Text {
            text,
            at,
            occurrence,
            ..
        } = &op.inputs[k]
        else {
            return Err(invalid(
                "The operation has no typed text to edit as a sketch.",
            ));
        };
        let sf = self.cam_setup_frame(setup).map_err(invalid)?;
        let placement = self.cam_input_placement(&op.inputs[k]).map_err(invalid)?;
        let anchor = self
            .cam_text_anchor(at, occurrence, &placement, &Transform::IDENTITY, &sf)
            .map_err(invalid)?;
        let (mut sketch_text, solved) = self.cam_sketch_text(text, &anchor).map_err(invalid)?;
        let label = format!("Edit {} Text as Sketch", op.name);
        // The sketch: on the work plane at the text's height, its
        // coordinates the work's, so that the text lies where it did.
        let mut def = SketchDef {
            plane: SketchPlane::Xy,
            frame: Some(Box::new(FrameDef {
                origin: sf.frame.to_model([0.0, 0.0, anchor.z()]),
                x_axis: sf.frame.x,
                y_axis: sf.frame.y,
            })),
            ..SketchDef::default()
        };
        if let Some(curve) = solved.curves.get(&PATH) {
            let path = path_entities(curve)
                .ok_or_else(|| invalid("The typed text's path cannot be drawn in a sketch."))?;
            let id = path.last().map_or(PATH, |e| e.id);
            def.entities = path;
            if let Some(p) = sketch_text.path.as_mut() {
                p.curve = id;
            }
            sketch_text.id = EntityUid(id.0 + 1);
        }
        let text_id = sketch_text.id;
        def.texts = vec![sketch_text];
        let def = FeatureDef::Sketch(def);
        self.apply(|state| {
            let added = state.add_feature_in(&def, None, ComponentUid::ROOT)?;
            let input = &mut state.cam.setups[s].operations[o].inputs[k];
            *input = CamInput::Region {
                sketch: added.uid,
                region: RegionKey::whole_text(text_id),
                occurrence: OccurrencePath::default(),
            };
            Ok((label, (added.uid, text_id)))
        })
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTypedTextOps<K: Kernel> {
    /// A profile region's loops in the work plane, from the sketch frame
    /// `frame` placed by `placement`, with their height.
    fn cam_profile_loops(
        profile: &ProfileRegion,
        frame: &SketchFrame,
        placement: &Transform,
        sf: &SetupFrame,
        not_level: &str,
    ) -> Result<(Vec<Contour>, f64), String>;

    /// The regions of sketch text `text` of `sketch` (its whole-text pick's
    /// pieces) in the text's order, left to right, each with its letter.
    fn cam_text_letters<'a>(
        &self,
        sketch: FeatureUid,
        text: EntityUid,
        pieces: Vec<&'a ProfileRegion>,
    ) -> Vec<(&'a ProfileRegion, Option<VCarveLetter>)>;

    /// Refuses a text whose letters are lines where areas are cut.
    fn cam_text_has_areas(&self, sketch: FeatureUid, text: EntityUid) -> Result<(), String>;

    /// Every closed area of `sketch` (its outline set, mitcad#2194), in the
    /// work plane; the regions of a text's letters named by their letter.
    fn cam_sketch_areas(
        &self,
        sketch: FeatureUid,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Result<Areas, String>;

    /// Where a typed text anchored `at` (picked in `occurrence`, placed by
    /// `placement`, and on a nest's sheet moved by `moved`) lies in the
    /// work coordinates.
    fn cam_text_anchor(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
    ) -> Result<Anchor, String>;

    /// A typed text as a sketch text in the work plane's coordinates at
    /// `anchor`, with the solved curve it runs along (if any).
    fn cam_sketch_text(
        &self,
        text: &CamText,
        anchor: &Anchor,
    ) -> Result<(SketchText, Solved), String>;

    /// A typed text's letters as areas in the work plane, left to right
    /// (see [`Self::cam_text_anchor`] for `placement` and `moved`).
    fn cam_typed_text_letters(
        &self,
        text: &CamText,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
    ) -> Result<Areas, String>;
}

impl<K: Kernel> CamTypedTextOps<K> for Document<K> {
    fn cam_profile_loops(
        profile: &ProfileRegion,
        frame: &SketchFrame,
        placement: &Transform,
        sf: &SetupFrame,
        not_level: &str,
    ) -> Result<(Vec<Contour>, f64), String> {
        let mut segs = Vec::new();
        for profile_loop in &profile.loops {
            for segment in &profile_loop.segments {
                let piece = outline::piece_of_segment(&segment.geometry, frame)?.placed(placement);
                segs.extend(outline::work_segments(&piece, &sf.frame));
            }
        }
        level_loops(outline::chains(segs), not_level)
    }

    fn cam_text_letters<'a>(
        &self,
        sketch: FeatureUid,
        text: EntityUid,
        pieces: Vec<&'a ProfileRegion>,
    ) -> Vec<(&'a ProfileRegion, Option<VCarveLetter>)> {
        let outline = self
            .sketch_output(sketch)
            .and_then(|o| o.texts.iter().find(|t| t.id == text));
        letters_in_order(pieces, text, outline)
    }

    fn cam_text_has_areas(&self, sketch: FeatureUid, text: EntityUid) -> Result<(), String> {
        not_single_line(
            self.sketch_output(sketch)
                .and_then(|o| o.texts.iter().find(|t| t.id == text)),
        )
    }

    fn cam_sketch_areas(
        &self,
        sketch: FeatureUid,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Result<Areas, String> {
        let output = self
            .sketch_output(sketch)
            .ok_or_else(|| "A sketch of the operation is gone or failed.".to_owned())?;
        let set = output.outline_set();
        if set.crossing {
            return Err(
                "Curves of a sketch of the operation cross each other, so its areas are not known: repair the crossing or pick its profiles one by one."
                    .to_owned(),
            );
        }
        if set.regions.is_empty() {
            return Err("A sketch of the operation has no closed areas.".to_owned());
        }
        let mut out = Vec::new();
        for profile in set.regions.iter().filter_map(|&i| output.regions.get(i)) {
            let (loops, z) = Self::cam_profile_loops(
                profile,
                &output.frame,
                placement,
                sf,
                "A sketch of the operation is not level with the work plane.",
            )?;
            let letter = output.texts.iter().find_map(|t| letter_of(profile, t));
            out.push((loops, z, letter));
        }
        Ok(out)
    }

    fn cam_text_anchor(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
    ) -> Result<Anchor, String> {
        match at {
            // A planar face: its outlines' middle.
            GeomRef::Face { body, face } => {
                let (loops, z) = self.cam_face_loops(*body, face, placement, sf)?;
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for p in loops
                    .iter()
                    .flat_map(|c| c.vertices.iter().map(|v| v.pos()))
                {
                    for i in 0..2 {
                        lo[i] = lo[i].min(p[i]);
                        hi[i] = hi[i].max(p[i]);
                    }
                }
                if !(lo[0].is_finite() && hi[0].is_finite()) {
                    return Err("The face the typed text is placed on has no outline.".to_owned());
                }
                Ok(Anchor::Point {
                    at: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0],
                    z,
                })
            }
            // A body's edge: along it.
            GeomRef::Edge { body, edge } => {
                let shape = self.body_shape(*body).ok_or_else(|| GONE_BODY.to_owned())?;
                let curves = self
                    .kernel()
                    .curves_of(shape, &TopoName::Edge(edge.clone()))
                    .unwrap_or_default();
                if curves.is_empty() {
                    return Err("The edge the typed text runs along is gone.".to_owned());
                }
                path_anchor(&Self::cam_curve_segments(&curves, placement, &sf.frame))
            }
            // A sketch curve: along it.
            GeomRef::SketchCurves { sketch, curves } => {
                let [curve] = curves.as_slice() else {
                    return Err(NO_PATH.to_owned());
                };
                let output = self.sketch_output(*sketch).ok_or_else(|| {
                    "The sketch of the curve the typed text runs along is gone or failed."
                        .to_owned()
                })?;
                let curve = output.solved.curves.get(curve).ok_or_else(|| {
                    "The sketch curve the typed text runs along is gone.".to_owned()
                })?;
                let piece = outline::piece_of_sketch_curve(curve, &output.frame).placed(placement);
                path_anchor(&outline::work_segments(&piece, &sf.frame))
            }
            // A point: a vertex, a sketch point, a construction point.
            _ => {
                let w = sf
                    .frame
                    .to_work(moved.apply_point(self.cam_point(at, occurrence)?));
                Ok(Anchor::Point {
                    at: [w[0], w[1]],
                    z: w[2],
                })
            }
        }
    }

    fn cam_sketch_text(
        &self,
        text: &CamText,
        anchor: &Anchor,
    ) -> Result<(SketchText, Solved), String> {
        let params = self.parameters();
        let height = text.height.evaluate(params, ValueKind::Length)?;
        if !(height.is_finite() && height > 0.0) {
            return Err("The typed text's height must be more than 0.".to_owned());
        }
        let angle = match &text.angle {
            Some(a) => a.evaluate(params, ValueKind::Angle)?,
            None => 0.0,
        };
        if !angle.is_finite() {
            return Err("The typed text's angle must be a number.".to_owned());
        }
        let at = match anchor {
            Anchor::Point { at, .. } => *at,
            Anchor::Path { .. } => [0.0, 0.0],
        };
        // The panel's values are asked for before the operation has the
        // letters of a font file chosen now.
        let mut text = text.clone();
        read_font_file(&mut text)?;
        let mut sketch_text = SketchText {
            angle: angle.to_radians(),
            font: text.font,
            font_file: text.font_file,
            glyphs: text.glyphs,
            bold: text.bold,
            italic: text.italic,
            align: text.align,
            valign: text.valign,
            ..SketchText::new(TEXT, &text.words, at, height)
        };
        let mut solved = Solved::default();
        if let Anchor::Path { curve, flip, .. } = anchor {
            solved.curves.insert(PATH, curve.clone());
            sketch_text.path = Some(TextPath {
                curve: PATH,
                above: true,
                fit: false,
                valign: (text.valign != TextVAlign::Baseline).then_some(text.valign),
            });
            sketch_text.valign = TextVAlign::Baseline;
            sketch_text.angle = 0.0;
            sketch_text.flip_x = *flip;
            sketch_text.flip_y = *flip;
        }
        Ok((sketch_text, solved))
    }

    fn cam_typed_text_letters(
        &self,
        text: &CamText,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        placement: &Transform,
        moved: &Transform,
        sf: &SetupFrame,
    ) -> Result<Areas, String> {
        let anchor = self.cam_text_anchor(at, occurrence, placement, moved, sf)?;
        let (sketch_text, solved) = self.cam_sketch_text(text, &anchor)?;
        let def = SketchDef {
            texts: vec![sketch_text],
            ..SketchDef::default()
        };
        let texts = def.text_outlines(&solved, self.kernel())?;
        not_single_line(texts.first())?;
        let regions = def.regions_of(&solved, &texts);
        let ink: Vec<&ProfileRegion> = text_ink_in(&texts, &regions, TEXT)
            .into_iter()
            .map(|r| &r.profile)
            .collect();
        if ink.is_empty() {
            return Err("The typed text has no letters to carve.".to_owned());
        }
        // The work plane at the anchor's height, its x and y the work's.
        let z = anchor.z();
        let frame = SketchFrame {
            origin: sf.frame.to_model([0.0, 0.0, z]),
            x_axis: sf.frame.x,
            y_axis: sf.frame.y,
        };
        let mut out = Vec::new();
        for (profile, letter) in letters_in_order(ink, TEXT, texts.first()) {
            let (loops, z) = Self::cam_profile_loops(
                profile,
                &frame,
                &Transform::IDENTITY,
                sf,
                "The typed text is not level with the work plane.",
            )?;
            out.push((loops, z, letter));
        }
        Ok(out)
    }
}

/// Refuses a single-line font where letters are areas: its strokes have no
/// inside, and only the rings of an o or an 8 would be cut. It is the
/// bundled one, or any whose text has a letter of nothing but strokes.
fn not_single_line(outline: Option<&TextOutline>) -> Result<(), String> {
    let Some(o) = outline else {
        return Ok(());
    };
    if o.family != SINGLE_LINE_FONT && !has_letter_of_strokes(o) {
        return Ok(());
    }
    Err(format!(
        "{} is a single-line font: its letters are lines with no inside. Cut them with a Trace, or choose another font.",
        if o.family.is_empty() {
            "The text's font"
        } else {
            &o.family
        }
    ))
}

/// Whether one of the text's letters is lines alone, with no area.
fn has_letter_of_strokes(outline: &TextOutline) -> bool {
    let mut only_strokes: BTreeMap<u32, bool> = BTreeMap::new();
    for c in &outline.contours {
        if let CurveId::Glyph { glyph, .. } = &c.id {
            *only_strokes.entry(*glyph).or_insert(true) &= c.stroke;
        }
    }
    only_strokes.into_values().any(|only| only)
}

/// The letter a region of text `outline` is, when its outlines are that
/// text's glyph's and the text has characters (not a QR code).
fn letter_of(region: &ProfileRegion, outline: &TextOutline) -> Option<VCarveLetter> {
    let glyph = region_glyph(region, outline.id)?;
    Some(VCarveLetter {
        character: outline.character(glyph)?,
        height: outline.laid_height(),
    })
}

/// The pieces of text `text` in its order (by glyph, left to right for a
/// left-to-right script; regions of no glyph last, as they came), each
/// with its letter when `outline` names it.
fn letters_in_order<'a>(
    pieces: Vec<&'a ProfileRegion>,
    text: EntityUid,
    outline: Option<&TextOutline>,
) -> Vec<(&'a ProfileRegion, Option<VCarveLetter>)> {
    let mut out: Vec<(u32, &ProfileRegion, Option<VCarveLetter>)> = pieces
        .into_iter()
        .map(|p| {
            let glyph = region_glyph(p, text).unwrap_or(u32::MAX);
            (glyph, p, outline.and_then(|o| letter_of(p, o)))
        })
        .collect();
    out.sort_by_key(|(glyph, ..)| *glyph);
    out.into_iter().map(|(_, p, l)| (p, l)).collect()
}

/// The centre, radius, start angle and signed sweep (counter-clockwise
/// positive) of an arc segment in the work plane; None for a line.
fn arc_of(seg: &Seg) -> Option<([f64; 2], f64, f64, f64)> {
    if seg.bulge == 0.0 {
        return None;
    }
    let sweep = 4.0 * seg.bulge.atan();
    let (a, b) = ([seg.a[0], seg.a[1]], [seg.b[0], seg.b[1]]);
    let chord = [b[0] - a[0], b[1] - a[1]];
    let c = chord[0].hypot(chord[1]);
    if c <= 0.0 {
        return None;
    }
    let left = [-chord[1] / c, chord[0] / c];
    let d = c / (2.0 * (sweep / 2.0).tan());
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let center = [mid[0] + left[0] * d, mid[1] + left[1] * d];
    let radius = c / (2.0 * (sweep / 2.0).sin().abs());
    let start = (a[1] - center[1]).atan2(a[0] - center[0]);
    Some((center, radius, start, sweep))
}

/// The path a text anchored on an edge or a sketch curve runs along, from
/// its segments in the work plane: one line, read left to right (upward
/// when it stands upright); or arcs of one circle, joined, read left to
/// right over the top (`flip` when their middle is above the centre) and
/// under the bottom; a whole circle centred on its top.
fn path_anchor(segs: &[Seg]) -> Result<Anchor, String> {
    let first = segs.first().ok_or_else(|| NO_PATH.to_owned())?;
    let z = first.a[2];
    if segs
        .iter()
        .any(|s| (s.a[2] - z).abs() > LEVEL || (s.b[2] - z).abs() > LEVEL)
    {
        return Err(NOT_LEVEL.to_owned());
    }
    if let [line] = segs
        && line.bulge == 0.0
    {
        let (a, b) = ([line.a[0], line.a[1]], [line.b[0], line.b[1]]);
        let backwards = b[0] < a[0] - LEVEL || ((b[0] - a[0]).abs() <= LEVEL && b[1] < a[1]);
        let (a, b) = if backwards { (b, a) } else { (a, b) };
        return Ok(Anchor::Path {
            curve: Curve2::Line { a, b },
            z,
            flip: false,
        });
    }
    let arcs: Vec<_> = segs
        .iter()
        .map(arc_of)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| NO_PATH.to_owned())?;
    let (center, radius, start, _) = arcs[0];
    let same = |c: [f64; 2], r: f64| {
        let tol = 1e-6 * radius.max(1.0);
        (c[0] - center[0]).hypot(c[1] - center[1]) <= tol && (r - radius).abs() <= tol
    };
    if !arcs.iter().all(|&(c, r, _, _)| same(c, r)) {
        return Err(NO_PATH.to_owned());
    }
    let sweep: f64 = arcs.iter().map(|a| a.3).sum();
    if sweep.abs() >= TAU - 1e-9 {
        // A whole circle: its middle at the top, read over it.
        return Ok(Anchor::Path {
            curve: Curve2::Circle {
                center,
                radius,
                start: -PI / 2.0,
            },
            z,
            flip: true,
        });
    }
    // Counter-clockwise from its start; a clockwise one from its end.
    let from = if sweep > 0.0 { start } else { start + sweep };
    let (from, to) = (from, from + sweep.abs());
    let middle = (from + to) / 2.0;
    Ok(Anchor::Path {
        curve: Curve2::Arc {
            center,
            radius,
            start: from,
            end: to,
        },
        z,
        flip: middle.sin() > 0.0,
    })
}

/// The fixed construction entities of a path in a sketch (its points
/// first, its curve last), numbered from 1; None for a curve a typed text
/// does not run along.
fn path_entities(curve: &Curve2) -> Option<Vec<Entity>> {
    let fixed = |id: u32, kind: EntityKind| {
        let mut e = Entity::new(EntityUid(id), kind);
        e.construction = true;
        e.fixed = true;
        e
    };
    let point = |id: u32, at: [f64; 2]| fixed(id, EntityKind::Point { at });
    let on = |center: [f64; 2], radius: f64, angle: f64| {
        [
            center[0] + radius * angle.cos(),
            center[1] + radius * angle.sin(),
        ]
    };
    Some(match curve {
        Curve2::Line { a, b } => vec![
            point(1, *a),
            point(2, *b),
            fixed(
                3,
                EntityKind::Line {
                    start: EntityUid(1),
                    end: EntityUid(2),
                    centerline: false,
                },
            ),
        ],
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => vec![
            point(1, *center),
            point(2, on(*center, *radius, *start)),
            point(3, on(*center, *radius, *end)),
            fixed(
                4,
                EntityKind::Arc {
                    center: EntityUid(1),
                    start: EntityUid(2),
                    end: EntityUid(3),
                },
            ),
        ],
        Curve2::Circle {
            center,
            radius,
            start,
        } => vec![
            point(1, *center),
            fixed(
                2,
                EntityKind::Circle {
                    center: EntityUid(1),
                    radius: *radius,
                    start: *start,
                },
            ),
        ],
        _ => return None,
    })
}

#[cfg(test)]
#[path = "typed_text_tests.rs"]
mod tests;
