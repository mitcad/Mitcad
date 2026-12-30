// SPDX-License-Identifier: MIT
//! Cut sheets (mitcad#853; reference/manufacturing.md, "Cut sheets"): drawings of their
//! own kind kept with the design's drawings, which collect flat parts at
//! 1:1 and write their outlines as DXF and SVG for cutting. The commands
//! add a cut sheet, change its material, add, move, turn and delete its
//! parts and write it; the `cut_sheet` query gives the parts with their
//! loops and the sheet's warnings, and the `drawing` query draws a cut
//! sheet for the application (`drawings.rs` sends cut sheets here, as do
//! `edit_drawing_view` and `delete_drawing_view` for the parts, and
//! `export_drawing`).
//!
//! A part is worked out whenever it is asked for: its body where its
//! occurrence places it in the drawing's component, the face it is seen
//! along (its largest planar face unless one is chosen), the kernel's
//! projection along the face's normal with hidden lines removed
//! (`Kernel::project_view`) and the body's silhouette there
//! (`mitcad_model_drawing::cut_sheet::silhouette`, the material behind
//! each region of the projection asked of `Kernel::segments_crossings`).
//! The result is kept in the document's drawing cache by the body's shape
//! version, its placement and the face chosen.
//!
//! A Flat Pattern part (`"flat": true`, mitcad#1980) is a sheet-metal
//! body's developed blank instead: its outline from the body's own Flat
//! Pattern settings and side (`Document::developed_flat_pattern`) as cut
//! edges, and its bend lines; a body whose pattern cannot be developed
//! gives a warning, as a missing part does.
//!
//! `export_face_dxf` (mitcad#1049, the Make tab's Export Face as DXF)
//! writes one body's outline as a part would have it, seen along a planar
//! face, without a cut sheet; with `outline` `face` (mitcad#5281, This face
//! only) the planar face's own edges and holes in the same frame instead.
//! The body of a Flatten (mitcad#6260) writes its folds as bend lines, as a
//! Flat Pattern's DXF has them.

use mitcad_model_commands::prelude::*;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::annotations::present;
use super::dispatch::named_enum;
use super::drawings::{Shown, groups_json, pens_json};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::cam::CamValue;
use mitcad_model::cam::nest::{PartGrain, StockGrain};
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::features::OccurrencePath;
use mitcad_model::features::end_cap::CapEnd;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::FaceName;
use mitcad_model_build::prelude::*;
use mitcad_model_drawing::bspline::Spline2;
use mitcad_model_drawing::cut_sheet::{self, BendLine, OutlineLoop, PartView, Piece, PlacedPart};
use mitcad_model_drawing::cut_sheet_def::{
    self as def, CutMark, CutOffcut, CutPart, CutSheet, DEFAULT_HEIGHT, DEFAULT_WIDTH, MAX_COUNT,
    MarkKind,
};
use mitcad_model_drawing::def::{Drawing, DrawingSheet, DrawingUid, Subject, SubjectBody};
use mitcad_model_drawing::shared::SharedDrawing;
use mitcad_model_drawing::{P2, ViewSpec, section_axes};
use mitcad_vec3::{cross, dot, unit_div as unit};

// The cutting paths and the plasma program (mitcad#2553).
pub(super) mod cutting;
// Where a part's kerf comes from, and the material and the nesting of the
// parts (mitcad#7222).
mod kerf;
mod packing;
// Parts nested on stock sheets for a CNC router, a setup per sheet and
// the job's PDF (mitcad#3362).
pub(super) mod nest;
// Rectangular parts cut with straight cuts, a page for each sheet.
pub(super) mod saw;

fn yes() -> bool {
    true
}

/// How far a coped end's template goes on along the tube behind the cut,
/// mm (mitcad#7286).
const TEMPLATE_BACK: f64 = 20.0;
/// The side of the box a part that cannot be worked out keeps, mm.
const BROKEN_BOX: f64 = 30.0;

/// A body a part is made of: its uid or name, or with the occurrence that
/// places it (a path from the drawing's component) and how many of it
/// (the command's `count` when left out; mitcad#1980).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum PartBody {
    Named(String),
    Placed {
        body: String,
        #[serde(default)]
        occurrence: Option<OccurrencePath>,
        #[serde(default)]
        count: Option<u32>,
        /// Its grain (mitcad#7222); a BUILD panel's own when left out.
        #[serde(default)]
        grain: Option<PartGrain>,
        /// The template of its coped end instead (mitcad#7286).
        #[serde(default)]
        coped: Option<CapEnd>,
    },
}

/// `add_cut_sheet`: a cut sheet in a component's Drawings folder (the
/// root's when left out), its material's size and the parts it starts
/// with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddCutSheetCommand {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    width: Option<CamValue>,
    #[serde(default)]
    height: Option<CamValue>,
    #[serde(default)]
    bodies: Vec<PartBody>,
    #[serde(default)]
    count: Option<u32>,
    /// The bodies' Flat Patterns (mitcad#1980).
    #[serde(default)]
    flat: bool,
    /// The cutting beam's width (mitcad#1939), 0 for none; null or left
    /// out: From Rules, each part's own Sheet Rules' (mitcad#7222).
    #[serde(default, deserialize_with = "present")]
    kerf: Option<Option<CamValue>>,
    /// The parts placed by nesting (mitcad#1939), those that do not fit on
    /// further sheets (mitcad#7222).
    #[serde(default)]
    nest: bool,
    /// The room between nested parts and from the sheet's edges
    /// (mitcad#2553); 5 mm when left out.
    #[serde(default)]
    gap: Option<CamValue>,
    /// The room from the sheet's edges when it is not `gap` (mitcad#7222).
    #[serde(default)]
    edge: Option<CamValue>,
    /// The most sheets the nesting may take; as many as needed when left
    /// out.
    #[serde(default)]
    sheets: Option<u32>,
    /// Which way the material's grain runs.
    #[serde(default)]
    grain: StockGrain,
    /// The offcut the first sheet is cut from: a closed sketch profile.
    #[serde(default)]
    offcut: Option<CutOffcut>,
    /// The plasma torch's settings (mitcad#2553); the defaults when left
    /// out.
    #[serde(default)]
    cutting: Option<mitcad_cam::sheet_cut::PlasmaSettings>,
}

/// `edit_cut_sheet`: its name and its material's size.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditCutSheetCommand {
    drawing: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    width: Option<CamValue>,
    #[serde(default)]
    height: Option<CamValue>,
    /// The cutting beam's width, 0 for none (mitcad#1939); null: From Rules
    /// (mitcad#7222).
    #[serde(default, deserialize_with = "present")]
    kerf: Option<Option<CamValue>>,
    #[serde(default)]
    grain: Option<StockGrain>,
    /// The offcut the sheet is cut from; null for a whole sheet.
    #[serde(default, deserialize_with = "present")]
    offcut: Option<Option<CutOffcut>>,
    /// The plasma torch's settings that change (mitcad#2553); the others
    /// stay.
    #[serde(default)]
    cutting: Option<serde_json::Map<String, Value>>,
}

/// `add_cut_sheet_parts`: bodies as parts, each `count` times.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddPartsCommand {
    drawing: String,
    bodies: Vec<PartBody>,
    /// The planar face they are seen along (one body only).
    #[serde(default)]
    face: Option<FaceName>,
    #[serde(default)]
    count: Option<u32>,
    /// Where the first one's middle goes on the sheet; a free place when
    /// left out.
    #[serde(default)]
    at: Option<P2>,
    /// The bodies' Flat Patterns (mitcad#1980).
    #[serde(default)]
    flat: bool,
    /// Sketches marked on the parts (mitcad#1939).
    #[serde(default)]
    marks: Vec<CutMark>,
}

/// `edit_cut_sheet_part`: what is given changes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditPartCommand {
    drawing: String,
    part: u32,
    #[serde(default)]
    place: Option<P2>,
    #[serde(default, rename = "move")]
    shift: Option<P2>,
    /// Degrees counter-clockwise.
    #[serde(default)]
    rotation: Option<f64>,
    /// Turned by this many degrees more (90: a quarter turn left).
    #[serde(default)]
    turn: Option<f64>,
    /// A planar face of its body; null for the largest.
    #[serde(default, deserialize_with = "present")]
    face: Option<Option<FaceName>>,
    /// The sketches marked on it (mitcad#1939), in place of its marks.
    #[serde(default)]
    marks: Option<Vec<CutMark>>,
    /// Its grain (mitcad#7222); null: a BUILD panel's own, else free.
    #[serde(default, deserialize_with = "present")]
    grain: Option<Option<PartGrain>>,
}

/// `nest_cut_sheet`: the parts of a cut sheet nested, those that do not fit
/// on further sheets (mitcad#1939, mitcad#7222).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NestCommand {
    drawing: String,
    /// The room between the parts and from the edges; as it was nested
    /// last when left out, 5 mm the first time.
    #[serde(default)]
    gap: Option<CamValue>,
    /// The room from the edges when it is not `gap`.
    #[serde(default)]
    edge: Option<CamValue>,
    /// The most sheets it may take; as many as needed when left out.
    #[serde(default)]
    sheets: Option<u32>,
}

/// `export_cut_sheet`: the file and its format (from its extension when
/// left out), with the parts' names on the layer `LABEL` or not.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportCutSheetCommand {
    drawing: String,
    path: String,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    labels: bool,
    /// A DXF file's length unit (`mm`, `in`, …); the design's when left
    /// out (mitcad#1408).
    #[serde(default)]
    units: Option<String>,
}

/// `export_face_dxf` (mitcad#1049): a body seen square on to one of its
/// planar faces from outside (in the occurrence that places it, wherever
/// it is shown when left out), its outline at 1:1 as a cut sheet's part
/// has it, the lower left corner of its box at the origin, written as DXF
/// for laser, waterjet or plasma cutting, in `units` (the design's when
/// left out, mitcad#1408); a cylindrical or conical face laid flat at its
/// own size instead (mitcad#4131, `developed_face_view`); with `outline`
/// `face` a planar face's own outline in the same frame (mitcad#5281,
/// `face_only_view`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportFaceDxfCommand {
    body: BodyUid,
    face: FaceName,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    path: String,
    #[serde(default)]
    units: Option<String>,
    #[serde(default)]
    outline: FaceOutline,
    /// Written on the layer LABEL in the middle of the outline, as a part's
    /// name on a cut sheet (mitcad#7785); none when left out.
    #[serde(default)]
    label: Option<String>,
}

/// Which outline Export Face as DXF writes of a planar face (mitcad#5281):
/// the body's seen along the face (Body along the face, the default, as
/// cut sheets and Drawing Pack have it) or the face's own edges and holes
/// (This face only). A cylindrical or conical face is its own laid flat
/// either way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FaceOutline {
    #[default]
    Body,
    Face,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum CutSheetCommand {
        "add_cut_sheet" => AddCutSheet(Box<AddCutSheetCommand>),
        "edit_cut_sheet" => EditCutSheet(Box<EditCutSheetCommand>),
        "add_cut_sheet_parts" => AddParts(Box<AddPartsCommand>),
        "edit_cut_sheet_part" => EditPart(Box<EditPartCommand>),
        "delete_cut_sheet_parts" => DeleteParts {
            drawing: String,
            parts: Vec<u32>,
        },
        "export_cut_sheet" => Export(Box<ExportCutSheetCommand>),
        "export_face_dxf" => ExportFace(Box<ExportFaceDxfCommand>),
        // The parts laid out by nesting (mitcad#1939).
        "nest_cut_sheet" => Nest(Box<NestCommand>),
        // The plasma program written to a file (mitcad#2553).
        "post_cut_sheet" => Post(Box<cutting::PostCutSheetCommand>),
    }
}

/// The `cut_sheet` query: a cut sheet's parts, with their loops unless
/// `geometry` is false.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CutSheetQuery {
    drawing: String,
    #[serde(default = "yes")]
    geometry: bool,
}

/// A part moved, turned or seen along another face (`edit_cut_sheet_part`,
/// and `edit_drawing_view` on a cut sheet).
#[derive(Debug, Default)]
pub(super) struct PartEdit {
    pub(super) place: Option<P2>,
    pub(super) shift: Option<P2>,
    pub(super) rotation: Option<f64>,
    pub(super) turn: Option<f64>,
    pub(super) face: Option<Option<FaceName>>,
    /// The sketches marked on it (mitcad#1939).
    pub(super) marks: Option<Vec<CutMark>>,
    /// Its grain (mitcad#7222).
    pub(super) grain: Option<Option<PartGrain>>,
}

/// A part laid out on its sheet.
struct PartState {
    part: CutPart,
    /// Its body's name (its uid when the body is gone).
    name: String,
    view: Result<Arc<PartView>, String>,
    /// On the sheet; empty when it is not worked out.
    loops: Vec<OutlineLoop>,
    /// A Flat Pattern's bend lines on the sheet (mitcad#1980).
    bends: Vec<BendLine>,
    /// Its marks on the sheet (mitcad#1939).
    marks: Vec<cut_sheet::Mark>,
    /// Its body (or the occurrence placing it) is gone.
    missing: bool,
    off_sheet: bool,
    overlaps: Vec<u32>,
    /// How wide its cut is, and from where (mitcad#7222).
    kerf: kerf::PartKerf,
}

/// A cut sheet's parts laid out, with what is wrong with them.
struct Layout {
    parts: Vec<PartState>,
    warnings: Vec<String>,
    /// What it is cut from (mitcad#7222); a stand-in when that has a
    /// problem.
    material: packing::Material,
    /// The sheet's own kerf; none when it is From Rules.
    own_kerf: Option<f64>,
    /// Why its material or its kerf cannot be worked out: nothing is
    /// written then. Among the warnings too.
    problems: Vec<String>,
}

impl Layout {
    /// Refused while the material or the kerf has a problem.
    fn check(&self) -> Result<(), ApiError> {
        match self.problems.first() {
            Some(problem) => Err(ApiError(problem.clone())),
            None => Ok(()),
        }
    }
}

/// The sheet box of a part, or a box about its place when it is not
/// worked out.
fn part_box(state: &PartState) -> (P2, P2) {
    cut_sheet::bounds(&state.loops).unwrap_or_else(|| {
        let p = state.part.place;
        let h = BROKEN_BOX / 2.0;
        ([p[0] - h, p[1] - h], [p[0] + h, p[1] + h])
    })
}

fn piece_json(piece: &Piece) -> Value {
    match piece {
        Piece::Line(a, b) => json!({"line": [a, b]}),
        Piece::Arc {
            center,
            radius,
            start,
            sweep,
        } => json!({"arc": {"center": center, "radius": radius, "start": start, "sweep": sweep}}),
        Piece::Polyline(points) => json!({"polyline": points}),
        Piece::Spline { .. } => piece.exact().map_or(Value::Null, |s| spline_json(&s)),
    }
}

/// A B-spline as the queries give it (mitcad#853).
fn spline_json(s: &Spline2) -> Value {
    json!({"spline": {"degree": s.degree, "knots": s.knots, "poles": s.poles,
                      "weights": if s.is_rational() { s.weights.clone() } else { Vec::new() }}})
}

fn loops_json(loops: &[OutlineLoop]) -> Value {
    json!(
        loops
            .iter()
            .map(|l| json!({
                "outer": l.outer,
                "pieces": l.pieces.iter().map(piece_json).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()
    )
}

/// The name a new cut sheet takes in a component's Drawings folder, none of
/// those `given` to others made with it.
fn next_name(drawings: &[SharedDrawing], component: ComponentUid, given: &[String]) -> String {
    (1..)
        .map(|n| format!("CutSheet{n}"))
        .find(|name| {
            !given.contains(name)
                && !drawings
                    .iter()
                    .any(|d| d.component == component && d.name == *name)
        })
        .expect("a free name")
}

/// The planar face to lie a body on: the largest, the one facing up most
/// (+Z, then +Y, then +X) among those as large.
fn largest(faces: &[(FaceName, f64, Vec3)]) -> Option<(FaceName, Vec3)> {
    let higher = |a: Vec3, b: Vec3| {
        for k in [2, 1, 0] {
            if (a[k] - b[k]).abs() > 1e-9 {
                return a[k] > b[k];
            }
        }
        false
    };
    let mut best: Option<&(FaceName, f64, Vec3)> = None;
    for face in faces {
        best = Some(match best {
            None => face,
            Some(b) => {
                let tie = (face.1 - b.1).abs() <= 1e-6 * b.1.abs().max(1.0);
                if (face.1 > b.1 && !tie) || (tie && higher(face.2, b.2)) {
                    face
                } else {
                    b
                }
            }
        });
    }
    best.map(|(face, _, normal)| (face.clone(), *normal))
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777).
pub(super) trait CutSheetsOps<K: Kernel> {
    fn run_cut_sheet_command(&mut self, command: CutSheetCommand) -> Result<Value, ApiError>;

    /// `cut_sheet`: the parts with their loops and the sheet's warnings.
    fn cut_sheet_json(&self, query: &CutSheetQuery) -> Result<Value, ApiError>;

    /// The `drawing` query of a cut sheet: its sheet with its parts as
    /// views (`type` `part`) and their outlines as groups; with
    /// `cutting_paths` its cutting paths too (mitcad#2553).
    fn cut_sheet_drawing_json(
        &self,
        drawing: &Drawing,
        geometry: bool,
        cutting_paths: bool,
    ) -> Value;

    /// A part moved, turned or seen along another face.
    fn edit_cut_part(
        &mut self,
        drawing: &str,
        part: u32,
        edit: PartEdit,
    ) -> Result<Value, ApiError>;

    fn delete_cut_parts(&mut self, drawing: &str, parts: &[u32]) -> Result<Value, ApiError>;

    /// Writes a cut sheet as DXF or SVG (`format`, else the path's
    /// extension), a DXF file in `units` (the design's when left out,
    /// mitcad#1408); `check` refuses a path.
    fn export_cut_sheet_checked(
        &self,
        drawing: &str,
        path: &str,
        format: Option<&str>,
        labels: bool,
        units: Option<&str>,
        check: &dyn Fn(&str) -> Result<(), String>,
    ) -> Result<Value, ApiError>;
}

/// Where new parts go.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Placing {
    /// The first one's middle there, the others in free places.
    At(P2),
    /// Each in a free place.
    Free,
    /// Nowhere yet: they are nested next.
    Nested,
}

/// The document's methods used only in this module.
trait CutSheetsLocal<K: Kernel> {
    /// A part worked out: its body where it is placed, the face it lies
    /// on and its outline.
    fn part_view(&self, component: ComponentUid, part: &CutPart) -> Result<Arc<PartView>, String>;

    /// A cut sheet's parts laid out with their warnings.
    fn lay_out(&self, drawing: &Drawing) -> Layout;

    /// New parts of bodies, `count` of each, placed as `at` says; with
    /// `flat` their Flat Patterns (mitcad#1980).
    fn new_parts(
        &self,
        drawing: &Drawing,
        bodies: &[PartBody],
        face: Option<&FaceName>,
        count: Option<u32>,
        at: Placing,
        flat: bool,
    ) -> Result<Vec<CutPart>, ApiError>;

    /// A Flat Pattern part worked out (mitcad#1980): the body's developed
    /// blank and its bend lines.
    fn flat_part_view(&self, part: &CutPart) -> Result<Arc<PartView>, String>;

    /// A coped end's template worked out (mitcad#7286): the outside of the
    /// tube unrolled, cut along the cope, with a line along the tube at the
    /// longest side.
    fn template_view(&self, part: &CutPart, end: CapEnd) -> Result<Arc<PartView>, String>;

    /// A cut sheet by its id or name, and its own part.
    fn find_cut_sheet(&self, text: &str) -> Result<(Drawing, CutSheet), ApiError>;

    /// `export_face_dxf` (mitcad#1049): one body's outline seen along a
    /// face, written as DXF.
    fn export_face_dxf(&self, command: &ExportFaceDxfCommand) -> Result<Value, ApiError>;
}

/// Torch settings as given, if they can cut (mitcad#2553).
fn check_cutting(
    cutting: Option<mitcad_cam::sheet_cut::PlasmaSettings>,
) -> Result<Option<mitcad_cam::sheet_cut::PlasmaSettings>, ApiError> {
    if let Some(settings) = &cutting {
        settings.check().map_err(|e| ApiError(e.message))?;
    }
    Ok(cutting)
}

/// How far a face may bend two ways and still be laid flat as a cylinder or
/// cone (mitcad#4131): its Gaussian curvature times the square of its size,
/// which a sphere's face has near 10 and a cylinder's or cone's none (its
/// stored surface may be a spline within 1e-6 mm of one).
const BENDS_TWO_WAYS: f64 = 1e-6;

/// Export Face as DXF of a cylindrical or conical face (mitcad#4131): the
/// face laid flat at its own surface and size, seen from outside the body
/// (turned over again where its occurrence mirrors the body), with its
/// holes; a face across its seam opened there. None for a planar face and
/// for a face the body does not have, which the body's outline seen along
/// the face exports or refuses as before. A face that cannot be laid flat
/// (curved two ways, or of a trim the development cannot follow) is
/// refused in words before anything is written, the face its place (the
/// message paints it on hover, mitcad#3273).
fn developed_face_view<K: Kernel>(
    doc: &Document<K>,
    command: &ExportFaceDxfCommand,
) -> Result<Option<PartView>, ApiError> {
    use mitcad_model::notice::{NoticePlace, placed};
    let Some(shape) = doc.body_shape(command.body) else {
        return Ok(None);
    };
    let kernel = doc.kernel();
    let face = &command.face;
    if kernel.face_plane(shape, face).is_ok() || kernel.count_faces(shape, face).unwrap_or(0) == 0 {
        return Ok(None);
    }
    // A refusal about the face: its words for the person, the face and the
    // why for agents.
    let refused = |message: String, why: &str| {
        ApiError(placed(
            message,
            NoticePlace::Face {
                body: Some(command.body.to_string()),
                name: face.to_string(),
            },
            format!("face {face} of {} cannot be laid flat: {why}", command.body),
        ))
    };
    let subject = Subject::Bodies {
        bodies: vec![SubjectBody {
            body: command.body,
            occurrence: command.occurrence.clone(),
        }],
    };
    let shown: Shown = doc
        .subject_bodies(ComponentUid::ROOT, &subject)
        .map_err(ApiError)?
        .into_iter()
        .next()
        .ok_or_else(|| ApiError("the body is not shown anywhere in the design".into()))?;
    let l = &shown.transform.linear;
    let determinant = l[0][0] * (l[1][1] * l[2][2] - l[1][2] * l[2][1])
        - l[0][1] * (l[1][0] * l[2][2] - l[1][2] * l[2][0])
        + l[0][2] * (l[1][0] * l[2][1] - l[1][1] * l[2][0]);
    let curved_two_ways = |gaussian: f64, size: f64| gaussian * size * size > BENDS_TWO_WAYS;
    if let Ok(bending) = kernel.face_bending(shape, face)
        && curved_two_ways(bending.gaussian, bending.size)
    {
        return Err(refused(
            "The face is curved two ways, as a sphere or a torus is, so it cannot be laid flat \
             without stretching: Export Face as DXF takes a flat, cylindrical or conical face."
                .into(),
            &format!(
                "Gaussian curvature {:e} /mm\u{b2} over {:.3} mm",
                bending.gaussian, bending.size
            ),
        ));
    }
    let development = kernel.face_development(shape, face).map_err(|e| {
        let e = e.to_string();
        refused(
            format!(
                "The face cannot be laid flat: {}. Export Face as DXF takes a flat face, or a \
                 cylindrical or conical face whose edges can be laid flat with it.",
                mitcad_model::notice::user_message(&e)
            ),
            &e,
        )
    })?;
    let regions = mitcad_model_commands::sheet::developed_face::developed_face_regions(
        &development,
        determinant < 0.0,
    )
    .map_err(|e| refused(format!("The face cannot be laid flat: {e}."), &e))?;
    let view =
        mitcad_model_drawing::developed_face::developed_part_view(&face.to_string(), &regions)
            .map_err(|e| refused(format!("The face cannot be laid flat: {e}."), &e))?;
    if view.outline.loops.is_empty() {
        return Err(refused(
            "The face cannot be laid flat: it has no outline.".into(),
            "no outline",
        ));
    }
    Ok(Some(view))
}

/// The view of a Flatten's body with its folds as bend lines (mitcad#6260):
/// up where the source's faces fold towards the side the view shows. The
/// view as it is for every other body.
fn with_folds<K: Kernel>(
    doc: &Document<K>,
    command: &ExportFaceDxfCommand,
    view: Arc<PartView>,
) -> Result<Arc<PartView>, ApiError> {
    let folds = doc
        .flat_folds(command.body, &command.face)
        .map_err(|e| ApiError(e.to_string()))?;
    let (Some(frame), Some(shape), false) = (
        view.frame.as_ref(),
        doc.body_shape(command.body),
        folds.is_empty(),
    ) else {
        return Ok(view);
    };
    let mut bends = Vec::new();
    for fold in &folds {
        let curve = doc
            .kernel()
            .edge_geometry(shape, &fold.edge)
            .map_err(|e| ApiError(e.to_string()))?;
        // (A net folds along straight lines only.)
        if let CurveGeometry::Line { start, end } = curve {
            bends.push(BendLine::line(
                frame.point(start),
                frame.point(end),
                fold.angle > 0.0,
            ));
        }
    }
    Ok(Arc::new(PartView {
        bends,
        ..(*view).clone()
    }))
}

/// A line or an arc of a curved fold's crease (mitcad#6787) as a bend line.
fn crease_line(piece: &mitcad_model::profile::SegmentGeometry, up: bool) -> Option<BendLine> {
    use mitcad_model::profile::SegmentGeometry;
    match *piece {
        SegmentGeometry::Line { start, end } => Some(BendLine::line(start, end, up)),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => Some(BendLine::along(
            cut_sheet::BendArc {
                center,
                radius,
                start: start_angle,
                sweep: end_angle - start_angle,
            },
            up,
        )),
        _ => None,
    }
}

/// Export Face as DXF of a planar face with `outline` `face` (mitcad#5281,
/// This face only): the face's own boundary (`Kernel::face_boundary`, its
/// holes too) moved where its occurrence places the body and seen along
/// the face's normal from outside, in the frame the body's outline along
/// it has (`part_view`), joined into closed loops
/// ([`mitcad_model_drawing::face_outline::face_part_view`]). A face that
/// is not flat, is gone or whose edges cannot be written as closed loops
/// is refused in words before anything is written, the face its place.
fn face_only_view<K: Kernel>(
    doc: &Document<K>,
    command: &ExportFaceDxfCommand,
) -> Result<PartView, ApiError> {
    use mitcad_model::notice::{FeatureError, NoticePlace, placed};
    let face = &command.face;
    let refused = |message: String, why: &str| {
        ApiError(placed(
            message,
            NoticePlace::Face {
                body: Some(command.body.to_string()),
                name: face.to_string(),
            },
            format!(
                "face {face} of {} cannot be written alone: {why}",
                command.body
            ),
        ))
    };
    let shape = doc.body_shape(command.body).ok_or_else(|| {
        ApiError(
            FeatureError::new("The face's body is no longer in the design.")
                .with_detail(format!("the body {} is gone", command.body))
                .text(),
        )
    })?;
    let kernel = doc.kernel();
    if matches!(kernel.count_faces(shape, face), Ok(0)) {
        return Err(refused(
            "The face is no longer on its body.".into(),
            "the body has no such face",
        ));
    }
    let plane = kernel.face_plane(shape, face).map_err(|e| {
        refused(
            "This face is not flat: This face only writes a flat face's own outline.".into(),
            &e.to_string(),
        )
    })?;
    let subject = Subject::Bodies {
        bodies: vec![SubjectBody {
            body: command.body,
            occurrence: command.occurrence.clone(),
        }],
    };
    let shown: Shown = doc
        .subject_bodies(ComponentUid::ROOT, &subject)
        .map_err(ApiError)?
        .into_iter()
        .next()
        .ok_or_else(|| ApiError("the body is not shown anywhere in the design".into()))?;
    // Seen along the normal from outside, as the body's outline is.
    let normal = unit(shown.transform.apply_vector(plane.normal)).ok_or_else(|| {
        refused(
            "The face has no direction to be seen along.".into(),
            "no normal",
        )
    })?;
    let (toward_eye, x) = section_axes(normal);
    let boundary = kernel.face_boundary(shape, face).map_err(|e| {
        let e = e.to_string();
        refused(
            format!(
                "The face's edges cannot be read: {}.",
                mitcad_model::notice::user_message(&e)
            ),
            &e,
        )
    })?;
    let curves: Vec<_> = boundary.into_iter().map(|(_, curve)| curve).collect();
    let frame = cut_sheet::MarkFrame {
        transform: Some(shown.transform),
        origin: [0.0; 3],
        x,
        y: cross(toward_eye, x),
        mirror: false,
    };
    mitcad_model_drawing::face_outline::face_part_view(&face.to_string(), &curves, frame)
        .map_err(|e| refused(format!("This face cannot be written alone: {e}."), &e))
}

impl<K: Kernel> CutSheetsLocal<K> for Document<K> {
    fn part_view(&self, component: ComponentUid, part: &CutPart) -> Result<Arc<PartView>, String> {
        if let Some(end) = part.coped {
            return self.template_view(part, end);
        }
        if part.flat {
            return self.flat_part_view(part);
        }
        let subject = Subject::Bodies {
            bodies: vec![SubjectBody {
                body: part.body,
                occurrence: part.occurrence.clone(),
            }],
        };
        let first: Shown = self
            .subject_bodies(component, &subject)?
            .into_iter()
            .next()
            .ok_or_else(|| format!("the body {} is empty", part.body))?;
        let shape = self
            .body_shape(part.body)
            .ok_or_else(|| format!("the body {} is gone", part.body))?;
        let version = self.body_version(part.body).unwrap_or(0);
        let mut fp = Fingerprint::new("cut-sheet-part-v1");
        fp.str(&part.body.to_string()).u128(version);
        for row in &first.transform.linear {
            for v in row {
                fp.f64(*v);
            }
        }
        for v in &first.transform.translation {
            fp.f64(*v);
        }
        fp.str(
            &part
                .face
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        );
        let key = fp.finish();
        if let Some(view) = self.drawing_cache().part_view(key) {
            return Ok(view);
        }

        // The body's planar faces, their normals where the body is placed.
        let kernel = self.kernel();
        let placed_normal = |normal: Vec3| unit(first.transform.apply_vector(normal));
        let mut faces: Vec<(FaceName, f64, Vec3)> = Vec::new();
        for info in kernel.faces(shape).map_err(|e| e.to_string())? {
            if info.surface != "plane" {
                continue;
            }
            let Some(name) = info.names.first().and_then(|n| n.parse::<FaceName>().ok()) else {
                continue;
            };
            let Ok(plane) = kernel.face_plane(shape, &name) else {
                continue;
            };
            if let Some(normal) = placed_normal(plane.normal) {
                faces.push((name, info.area, normal));
            }
        }
        let (face, normal) = match &part.face {
            Some(face) => {
                let plane = kernel
                    .face_plane(shape, face)
                    .map_err(|_| format!("{face} is no planar face of {}", first.name))?;
                let normal = placed_normal(plane.normal)
                    .ok_or_else(|| format!("{face} of {} has no normal", first.name))?;
                (face.clone(), normal)
            }
            None => largest(&faces)
                .ok_or_else(|| format!("{} has no planar face to lie on", first.name))?,
        };

        // Seen along the normal from outside the body: its lines, and the
        // material behind them asked along lines of sight across the whole
        // body. The hidden lines too (mitcad#4235): along a face's normal
        // the walls that stand on it are seen edge-on, where the hidden-line
        // removal may call the rim of a disc or of a ring hidden, and the
        // material alone tells which lines bound the shadow.
        let (toward_eye, x_axis) = section_axes(normal);
        let spec = ViewSpec {
            toward_eye,
            x_axis,
            hidden: true,
            smooth: true,
            exact: true,
            // Cut sheets write the curves as they are (mitcad#853).
            quick: false,
            section: None,
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: None,
        };
        let shown = vec![first.clone()];
        let projection = self.projected(&shown, &spec)?;
        let placed = self.placed_shapes(&shown)?;
        let body = placed
            .first()
            .ok_or_else(|| format!("the body {} is gone", part.body))?;
        let bounds = kernel
            .bounding_box(body)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("the body {} is empty", part.body))?;
        let depths: Vec<f64> = bounds.corners().map(|c| dot(c, normal)).collect();
        let near = depths.iter().copied().fold(f64::INFINITY, f64::min) - 1.0;
        let far = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 1.0;
        let y_axis = spec.y_axis();
        let outline = cut_sheet::silhouette(&projection.edges, |points: &[P2]| {
            let segments: Vec<(Vec3, Vec3)> = points
                .iter()
                .map(|p| {
                    let at = |depth: f64| -> Vec3 {
                        std::array::from_fn(|k| {
                            x_axis[k] * p[0] + y_axis[k] * p[1] + normal[k] * depth
                        })
                    };
                    (at(near), at(far))
                })
                .collect();
            kernel
                .segments_crossings(body, &segments)
                .map(|all| all.iter().map(|c| !c.is_empty()).collect::<Vec<bool>>())
                .map_err(|e| e.to_string())
        })?;
        if outline.loops.is_empty() {
            return Err(format!(
                "nothing of {} is seen along the normal of {face}",
                first.name
            ));
        }
        let view = Arc::new(PartView {
            face: face.to_string(),
            faces: faces
                .iter()
                .map(|(name, area, _)| (name.to_string(), *area))
                .collect(),
            outline,
            bends: Vec::new(),
            // The projection's coordinates (mitcad#1939): along the view's
            // axes from the origin, the body where its occurrence puts it.
            frame: Some(cut_sheet::MarkFrame {
                transform: Some(first.transform),
                origin: [0.0; 3],
                x: x_axis,
                y: y_axis,
                mirror: false,
            }),
            own_marks: Vec::new(),
            tears: 0,
        });
        self.drawing_cache().keep_part_view(key, Arc::clone(&view));
        Ok(view)
    }

    fn flat_part_view(&self, part: &CutPart) -> Result<Arc<PartView>, String> {
        if self.body_shape(part.body).is_none() {
            return Err(format!("the body {} is gone", part.body));
        }
        // Kept by the body's shape and its Flat Pattern's settings.
        let version = self.body_version(part.body).unwrap_or(0);
        let mut fp = Fingerprint::new("cut-sheet-flat-part-v1");
        fp.str(&part.body.to_string()).u128(version);
        let settings = self
            .flat_pattern_defs()
            .get(&part.body)
            .map(|def| json!(def).to_string())
            .unwrap_or_default();
        fp.str(&settings);
        let key = fp.finish();
        if let Some(view) = self.drawing_cache().part_view(key) {
            return Ok(view);
        }
        let outcome = self
            .developed_flat_pattern(part.body)
            .map_err(|e| mitcad_model::notice::user_message(&e.to_string()))?;
        let pattern = match &*outcome {
            Ok(pattern) => pattern,
            Err(failure) => return Err(failure.diagnostics.join("; ")),
        };
        let loops =
            mitcad_model::sheet::flat_dxf::outline_loops(&pattern.regions).map_err(|e| {
                format!(
                    "the Flat Pattern of {} cannot be drawn: {}",
                    self.body_name(part.body),
                    mitcad_model::notice::user_message(&e)
                )
            })?;
        // A kerf bend's slits are cuts in place of its line (mitcad#1939).
        // A Tear's slit is one cut line (mitcad#4188): the outline is
        // closed across its mouth.
        let slits: Vec<cut_sheet::Mark> = pattern
            .bends
            .iter()
            .flat_map(|bend| &bend.slits)
            .map(|line| (line.start, line.end))
            .chain(pattern.tears.iter().map(|tear| (tear.start, tear.end)))
            .map(|(start, end)| cut_sheet::Mark {
                kind: MarkKind::Cut,
                piece: cut_sheet::Piece::Line(start, end),
            })
            .collect();
        let bends: Vec<BendLine> = pattern
            .bends
            .iter()
            .filter(|bend| bend.slits.is_empty())
            .flat_map(|bend| {
                let up = bend.direction == "up";
                bend.centerlines
                    .iter()
                    .map(move |line| BendLine::line(line.start, line.end, up))
                    // A curved fold's crease (mitcad#6787).
                    .chain(
                        bend.crease
                            .iter()
                            .filter_map(move |piece| crease_line(piece, up)),
                    )
            })
            .collect();
        let mut view = cut_sheet::flat_part_view(&loops, bends);
        view.frame = Some(cut_sheet::MarkFrame {
            transform: None,
            origin: pattern.frame.origin,
            x: pattern.frame.x_axis,
            y: pattern.frame.y_axis,
            // The frame lies as the outline's coordinates, mirrored with
            // them where they are (mitcad#4967): nothing to turn over again.
            mirror: false,
        });
        view.own_marks = slits;
        view.tears = pattern.tears.len();
        if view.outline.loops.is_empty() {
            return Err(format!(
                "the Flat Pattern of {} has no outline",
                self.body_name(part.body)
            ));
        }
        let view = Arc::new(view);
        self.drawing_cache().keep_part_view(key, Arc::clone(&view));
        Ok(view)
    }

    fn template_view(&self, part: &CutPart, end: CapEnd) -> Result<Arc<PartView>, String> {
        if self.body_shape(part.body).is_none() {
            return Err(format!("the body {} is gone", part.body));
        }
        let name = self.body_name(part.body);
        let not_coped = || format!("End {} of {name} is not coped", end.letter());
        let component = self
            .feature(part.body.feature)
            .map(|f| f.component)
            .ok_or_else(not_coped)?;
        let cope = self.cope_on(component, end).ok_or_else(not_coped)?;
        // Kept by the coped body's shape, which changes with the cut.
        let mut fp = Fingerprint::new("cut-sheet-cope-v1");
        fp.str(&part.body.to_string())
            .u128(self.body_version(part.body).unwrap_or(0))
            .str(end.as_str());
        let key = fp.finish();
        if let Some(view) = self.drawing_cache().part_view(key) {
            return Ok(view);
        }
        let flat = self
            .unrolled_cope(&cope)
            .map_err(|e| format!("the template of {name} cannot be drawn: {e}"))?;
        let (Some(first), Some(last)) = (flat.points.first(), flat.points.last()) else {
            return Err(format!("the template of {name} has no outline"));
        };
        let longest =
            flat.points.iter().copied().fold(
                *first,
                |best, p| if p[1] > best[1] + 1e-9 { p } else { best },
            );
        let corners = [[0.0, -TEMPLATE_BACK], [flat.around, -TEMPLATE_BACK]];
        let cut: Vec<P2> = flat.points.iter().rev().copied().collect();
        let view = Arc::new(PartView {
            outline: cut_sheet::Outline {
                loops: vec![OutlineLoop {
                    outer: true,
                    pieces: vec![
                        Piece::Line(corners[0], corners[1]),
                        Piece::Line(corners[1], *last),
                        Piece::Polyline(cut),
                        Piece::Line(*first, corners[0]),
                    ],
                }],
            },
            own_marks: vec![cut_sheet::Mark {
                kind: MarkKind::Engrave,
                piece: Piece::Line([longest[0], -TEMPLATE_BACK], longest),
            }],
            ..PartView::default()
        });
        self.drawing_cache().keep_part_view(key, Arc::clone(&view));
        Ok(view)
    }

    fn lay_out(&self, drawing: &Drawing) -> Layout {
        let empty = CutSheet::default();
        let cut = drawing.cut_sheet.as_ref().unwrap_or(&empty);
        let mut problems = Vec::new();
        let material = packing::material(self, cut).unwrap_or_else(|e| {
            problems.push(e);
            packing::stand_in(cut)
        });
        let own_kerf = kerf::own(self, cut).unwrap_or_else(|e| {
            problems.push(e);
            Some(0.0)
        });
        let mut parts: Vec<PartState> = cut
            .parts
            .iter()
            .map(|part| {
                let view = self.part_view(drawing.component, part);
                let loops = match &view {
                    Ok(view) => cut_sheet::placed(&view.outline, part.place, part.rotation),
                    Err(_) => Vec::new(),
                };
                let bends = match &view {
                    Ok(view) => cut_sheet::placed_bends(view, part.place, part.rotation),
                    Err(_) => Vec::new(),
                };
                let marks = match &view {
                    Ok(view) => {
                        let mut marks = view.own_marks.clone();
                        if let Some(frame) = &view.frame {
                            for mark in &part.marks {
                                if let Some(lines) = self.sketch_mark_polylines(mark.sketch) {
                                    marks.extend(frame.marks(mark.kind, &lines));
                                }
                            }
                        }
                        cut_sheet::placed_marks(view, &marks, part.place, part.rotation)
                    }
                    Err(_) => Vec::new(),
                };
                let missing = match &view {
                    Ok(_) => false,
                    Err(e) => self.body_shape(part.body).is_none() || e.ends_with("is gone"),
                };
                let name = if let Some(end) = part.coped
                    && let Some(f) = self.feature(part.body.feature)
                {
                    // A template has its member's name (mitcad#7286).
                    format!(
                        "{} (end {})",
                        self.assembly().name(f.component),
                        end.letter()
                    )
                } else if self.body_shape(part.body).is_some() {
                    self.body_name(part.body)
                } else {
                    part.body.to_string()
                };
                let off_sheet = material.left_by(&loops);
                PartState {
                    part: part.clone(),
                    name,
                    view,
                    loops,
                    bends,
                    marks,
                    missing,
                    off_sheet,
                    overlaps: Vec::new(),
                    kerf: kerf::part_kerf(self, own_kerf, part.body),
                }
            })
            .collect();
        let mut warnings = problems.clone();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (i, a) in parts.iter().enumerate() {
            for (j, b) in parts.iter().enumerate().skip(i + 1) {
                if cut_sheet::overlap(&a.loops, &b.loops) {
                    pairs.push((i, j));
                }
            }
        }
        for (i, j) in pairs {
            let (a, b) = (parts[i].part.id, parts[j].part.id);
            warnings.push(format!(
                "component {a} ({}) overlaps component {b} ({})",
                parts[i].name, parts[j].name
            ));
            parts[i].overlaps.push(b);
            parts[j].overlaps.push(a);
        }
        for state in &parts {
            match &state.view {
                Err(e) if state.missing => warnings.push(format!(
                    "component {} ({}) is missing: {e}",
                    state.part.id, state.name
                )),
                Err(e) => {
                    warnings.push(format!("component {} ({}): {e}", state.part.id, state.name))
                }
                Ok(_) if state.off_sheet => warnings.push(format!(
                    "component {} ({}) leaves the sheet",
                    state.part.id, state.name
                )),
                Ok(_) => {}
            }
        }
        Layout {
            parts,
            warnings,
            material,
            own_kerf,
            problems,
        }
    }

    fn new_parts(
        &self,
        drawing: &Drawing,
        bodies: &[PartBody],
        face: Option<&FaceName>,
        count: Option<u32>,
        at: Placing,
        flat: bool,
    ) -> Result<Vec<CutPart>, ApiError> {
        let check = |count: u32| {
            if count == 0 || count > MAX_COUNT {
                Err(ApiError(format!(
                    "a component is added 1 to {MAX_COUNT} times, not {count}"
                )))
            } else {
                Ok(count)
            }
        };
        let count = check(count.unwrap_or(1))?;
        if face.is_some() && bodies.len() != 1 {
            return Err(ApiError(
                "a face is chosen for one body at a time".to_owned(),
            ));
        }
        if face.is_some() && flat {
            return Err(ApiError(
                "a Flat Pattern lies flat: it takes no face".to_owned(),
            ));
        }
        let empty = CutSheet::default();
        let cut = drawing.cut_sheet.as_ref().unwrap_or(&empty);
        let layout = self.lay_out(drawing);
        let mut places = packing::FreePlaces::on(&layout);
        let mut next_id = cut.next_part_id();
        let mut out: Vec<CutPart> = Vec::new();
        for input in bodies {
            let (text, occurrence, own_count, grain, coped) = match input {
                PartBody::Named(text) => (text, None, None, None, None),
                PartBody::Placed {
                    body,
                    occurrence,
                    count,
                    grain,
                    coped,
                } => (body, occurrence.clone(), *count, *grain, *coped),
            };
            if coped.is_some() && (flat || face.is_some()) {
                return Err(ApiError(
                    "a coped end's template is no Flat Pattern and takes no face".to_owned(),
                ));
            }
            let count = match own_count {
                Some(own) => check(own)?,
                None => count,
            };
            let body = self.body_by_uid_or_name(text)?;
            let mut part = CutPart {
                id: 0,
                body,
                occurrence,
                face: face.cloned(),
                place: [0.0, 0.0],
                rotation: 0.0,
                flat,
                marks: Vec::new(),
                grain,
                coped,
            };
            let view = self.part_view(drawing.component, &part).map_err(ApiError)?;
            if view.outline.bounds().is_none() {
                return Err(ApiError(format!("{text} has no outline")));
            }
            let kerf = kerf::part_kerf(self, layout.own_kerf, body).width;
            for _ in 0..count {
                part.id = next_id;
                next_id += 1;
                part.place = match at {
                    Placing::At(at) if out.is_empty() => at,
                    Placing::Nested => [0.0, 0.0],
                    Placing::At(_) | Placing::Free => places.find(&view, kerf),
                };
                if at != Placing::Nested {
                    places.take(&view, part.place, part.rotation, kerf);
                }
                out.push(part.clone());
            }
        }
        Ok(out)
    }

    fn export_face_dxf(&self, command: &ExportFaceDxfCommand) -> Result<Value, ApiError> {
        let part = CutPart {
            id: 1,
            body: command.body,
            occurrence: command.occurrence.clone(),
            face: Some(command.face.clone()),
            place: [0.0, 0.0],
            rotation: 0.0,
            flat: false,
            marks: Vec::new(),
            grain: None,
            coped: None,
        };
        // A cylindrical or conical face laid flat (mitcad#4131); a planar
        // face's body seen along it as before, or the face's own outline
        // (mitcad#5281).
        let developed = developed_face_view(self, command)?;
        let laid_flat = developed.is_some();
        let face_only = !laid_flat && command.outline == FaceOutline::Face;
        let view = match developed {
            Some(view) => Arc::new(view),
            None if face_only => Arc::new(face_only_view(self, command)?),
            None => with_folds(
                self,
                command,
                self.part_view(ComponentUid::ROOT, &part)
                    .map_err(ApiError)?,
            )?,
        };
        let size = view
            .outline
            .bounds()
            .map_or([0.0, 0.0], |(lo, hi)| [hi[0] - lo[0], hi[1] - lo[1]]);
        let name = self.body_name(command.body);
        let label = command.label.as_deref().filter(|label| !label.is_empty());
        let placed = PlacedPart {
            id: 1,
            name: label.unwrap_or(&name).to_owned(),
            loops: cut_sheet::placed(&view.outline, [size[0] / 2.0, size[1] / 2.0], 0.0),
            bends: cut_sheet::placed_bends(&view, [size[0] / 2.0, size[1] / 2.0], 0.0),
            marks: Vec::new(),
            process: self.sheet_process_of_body(command.body),
        };
        let path = &command.path;
        let unit = super::exchange::dxf_unit(self, command.units.as_deref())?;
        let text = mitcad_dxf::write_string(
            &mitcad_model::exchange::dxf_in_unit(
                cut_sheet::dxf(std::slice::from_ref(&placed), label.is_some()),
                unit,
            ),
            &mitcad_dxf::WriteOptions::default(),
        )
        .map_err(|e| ApiError(format!("cannot write {path}: {e}")))?;
        std::fs::write(path, text).map_err(|e| ApiError(format!("cannot write {path}: {e}")))?;
        let outer = placed.loops.iter().filter(|l| l.outer).count();
        let up = placed.bends.iter().filter(|b| b.up).count();
        let mut written = json!({
            "path": path,
            "body": command.body,
            "name": name,
            "face": view.face,
            "outer": outer,
            "inner": placed.loops.len() - outer,
            "width": size[0],
            "height": size[1],
            "units": unit.symbol(),
            "laid_flat": laid_flat,
            // The face's own outline (laid flat or This face only), or the
            // body's along it (mitcad#5281).
            "outline": if laid_flat || face_only { "face" } else { "body" },
        });
        // A Flatten's folds (mitcad#6260).
        if !placed.bends.is_empty() {
            written["bends"] = json!({"up": up, "down": placed.bends.len() - up});
        }
        Ok(written)
    }

    fn find_cut_sheet(&self, text: &str) -> Result<(Drawing, CutSheet), ApiError> {
        let drawing = self.find_drawing(text)?.clone();
        let cut = drawing
            .cut_sheet
            .clone()
            .ok_or_else(|| ApiError(format!("{} is a drawing, not a cut sheet", drawing.name)))?;
        Ok((drawing, cut))
    }
}

impl<K: Kernel> CutSheetsOps<K> for Document<K> {
    fn run_cut_sheet_command(&mut self, command: CutSheetCommand) -> Result<Value, ApiError> {
        refuse_saw_plan(self, &command)?;
        match command {
            CutSheetCommand::AddCutSheet(c) => {
                let component = match &c.component {
                    Some(text) => self.component_by_ref(text)?,
                    None => ComponentUid::ROOT,
                };
                let mut cut = CutSheet {
                    width: c.width.clone().unwrap_or(DEFAULT_WIDTH.into()),
                    height: c.height.clone().unwrap_or(DEFAULT_HEIGHT.into()),
                    cutting: check_cutting(c.cutting.clone())?,
                    grain: c.grain,
                    offcut: c.offcut.clone(),
                    ..CutSheet::default()
                };
                packing::rectangle(self, &cut).map_err(ApiError)?;
                packing::material(self, &cut).map_err(ApiError)?;
                // From Rules unless a kerf of its own is given.
                kerf::set(self, &mut cut, Some(&c.kerf.clone().flatten()))?;
                let ask = packing::Ask {
                    gap: c.gap.as_ref(),
                    edge: c.edge.as_ref(),
                    sheets: c.sheets,
                };
                if c.nest {
                    ask.keep(self, &mut cut)?;
                } else {
                    // Checked, though only a nesting uses it.
                    ask.keep(self, &mut cut.clone())?;
                }
                let name = match &c.name {
                    Some(name) => name.clone(),
                    None => next_name(self.drawings(), component, &[]),
                };
                let mut drawing = Drawing {
                    uid: DrawingUid(0),
                    name,
                    component,
                    sheets: vec![DrawingSheet::new("Sheet1").into()],
                    revisions: Vec::new(),
                    exported: 0,
                    defaults: Default::default(),
                    cut_sheet: Some(cut),
                    instructions: None,
                    drafting: Default::default(),
                };
                let at = if c.nest {
                    Placing::Nested
                } else {
                    Placing::Free
                };
                let parts = self.new_parts(&drawing, &c.bodies, None, c.count, at, c.flat)?;
                let ids: Vec<u32> = parts.iter().map(|p| p.id).collect();
                if let Some(cut) = &mut drawing.cut_sheet {
                    cut.parts = parts;
                }
                let further = if c.nest {
                    packing::nest_sheet(self, &mut drawing, c.sheets)?
                } else {
                    Vec::new()
                };
                let label = format!("Add {}", drawing.name.trim());
                let drawings = kept(self, &label, further, |doc| doc.add_drawing(drawing))?;
                let added = self.find_drawing(&drawings[0].to_string())?.clone();
                let mut answer = json!({
                    "drawing": drawings[0],
                    "name": added.name,
                    "component": added.component,
                    "parts": ids,
                });
                sheets_json(self, &drawings, &mut answer)?;
                Ok(answer)
            }
            CutSheetCommand::EditCutSheet(c) => {
                let (old, mut cut) = self.find_cut_sheet(&c.drawing)?;
                let mut changed = old.clone();
                if let Some(name) = &c.name {
                    changed.name.clone_from(name);
                }
                if let Some(width) = &c.width {
                    cut.width = width.clone();
                }
                if let Some(height) = &c.height {
                    cut.height = height.clone();
                }
                if c.width.is_some() || c.height.is_some() {
                    packing::rectangle(self, &cut).map_err(ApiError)?;
                }
                if let Some(offcut) = &c.offcut {
                    cut.offcut.clone_from(offcut);
                    packing::material(self, &cut).map_err(ApiError)?;
                }
                if let Some(grain) = c.grain {
                    cut.grain = grain;
                }
                kerf::set(self, &mut cut, c.kerf.as_ref())?;
                if let Some(changes) = &c.cutting {
                    let mut value = json!(cut.cutting.clone().unwrap_or_default());
                    if let Some(fields) = value.as_object_mut() {
                        for (key, field) in changes {
                            fields.insert(key.clone(), field.clone());
                        }
                    }
                    let settings = serde_json::from_value(value)
                        .map_err(|e| ApiError(format!("the cutting settings: {e}")))?;
                    cut.cutting = check_cutting(Some(settings))?;
                }
                changed.cut_sheet = Some(cut);
                let label = if c.width.is_none()
                    && c.height.is_none()
                    && c.kerf.is_none()
                    && c.cutting.is_none()
                    && c.grain.is_none()
                    && c.offcut.is_none()
                {
                    format!("Rename {}", old.name)
                } else {
                    format!("Edit {}", old.name)
                };
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid}))
            }
            CutSheetCommand::AddParts(c) => {
                let (old, mut cut) = self.find_cut_sheet(&c.drawing)?;
                if c.bodies.is_empty() {
                    return Err(ApiError("add_cut_sheet_parts needs bodies".to_owned()));
                }
                let at = c.at.map_or(Placing::Free, Placing::At);
                let mut parts =
                    self.new_parts(&old, &c.bodies, c.face.as_ref(), c.count, at, c.flat)?;
                for part in parts.iter_mut().filter(|p| p.coped.is_none()) {
                    part.marks.clone_from(&c.marks);
                }
                let ids: Vec<u32> = parts.iter().map(|p| p.id).collect();
                let label = match ids.as_slice() {
                    [one] => format!("Add component {one} to {}", old.name),
                    _ => format!("Add {} components to {}", ids.len(), old.name),
                };
                cut.parts.extend(parts);
                let mut changed = old.clone();
                changed.cut_sheet = Some(cut);
                self.set_drawing(old.uid, label, changed)?;
                let now = self.find_drawing(&old.uid.to_string())?.clone();
                let warnings = self.lay_out(&now).warnings;
                Ok(json!({"drawing": old.uid, "parts": ids, "warnings": warnings}))
            }
            CutSheetCommand::EditPart(c) => self.edit_cut_part(
                &c.drawing,
                c.part,
                PartEdit {
                    place: c.place,
                    shift: c.shift,
                    rotation: c.rotation,
                    turn: c.turn,
                    face: c.face,
                    marks: c.marks,
                    grain: c.grain,
                },
            ),
            CutSheetCommand::DeleteParts { drawing, parts } => {
                self.delete_cut_parts(&drawing, &parts)
            }
            CutSheetCommand::Export(c) => self.export_cut_sheet_checked(
                &c.drawing,
                &c.path,
                c.format.as_deref(),
                c.labels,
                c.units.as_deref(),
                &|_: &str| Ok(()),
            ),
            CutSheetCommand::ExportFace(c) => self.export_face_dxf(&c),
            CutSheetCommand::Post(c) => cutting::post(self, &c),
            CutSheetCommand::Nest(c) => {
                let (old, mut cut) = self.find_cut_sheet(&c.drawing)?;
                let ask = packing::Ask {
                    gap: c.gap.as_ref(),
                    edge: c.edge.as_ref(),
                    sheets: c.sheets,
                };
                ask.keep(self, &mut cut)?;
                let mut changed = old.clone();
                changed.cut_sheet = Some(cut);
                let further = packing::nest_sheet(self, &mut changed, c.sheets)?;
                let label = format!("Nest the components of {}", old.name);
                let step = label.clone();
                let drawings = kept(self, &label, further, |doc| {
                    doc.set_drawing(old.uid, step, changed).map(|()| old.uid)
                })?;
                let mut answer = json!({"drawing": old.uid});
                sheets_json(self, &drawings, &mut answer)?;
                Ok(answer)
            }
        }
    }

    fn edit_cut_part(&mut self, drawing: &str, id: u32, edit: PartEdit) -> Result<Value, ApiError> {
        let (old, mut cut) = self.find_cut_sheet(drawing)?;
        let component = old.component;
        let part = cut
            .part_mut(id)
            .ok_or_else(|| ApiError(format!("{} has no component {id}", old.name)))?;
        let finite = |p: P2| p[0].is_finite() && p[1].is_finite();
        if let Some(place) = edit.place {
            part.place = place;
        }
        if let Some(by) = edit.shift {
            part.place = [part.place[0] + by[0], part.place[1] + by[1]];
        }
        if !finite(part.place) {
            return Err(ApiError("a component's place is two numbers".to_owned()));
        }
        for degrees in [edit.rotation, edit.turn].into_iter().flatten() {
            if !degrees.is_finite() {
                return Err(ApiError(format!("{degrees} is no angle")));
            }
        }
        if let Some(rotation) = edit.rotation {
            part.rotation = def::normalized_degrees(rotation);
        }
        if let Some(turn) = edit.turn {
            part.rotation = def::normalized_degrees(part.rotation + turn);
        }
        let moved = edit.place.is_some() || edit.shift.is_some();
        let turned = edit.rotation.is_some() || edit.turn.is_some();
        let refaced = edit.face.is_some();
        if edit.face.is_some() && part.flat {
            return Err(ApiError(format!(
                "component {id} of {} is a Flat Pattern: it takes no face",
                old.name
            )));
        }
        if (edit.face.is_some() || edit.marks.is_some()) && part.coped.is_some() {
            return Err(ApiError(format!(
                "component {id} of {} is a coped end's template: it takes no face and no marks",
                old.name
            )));
        }
        let marked = edit.marks.is_some() || edit.grain.is_some();
        if let Some(grain) = edit.grain {
            part.grain = grain;
        }
        if let Some(marks) = edit.marks {
            part.marks = marks;
        }
        if let Some(face) = edit.face {
            part.face = face;
            let checked = part.clone();
            self.part_view(component, &checked).map_err(ApiError)?;
        }
        let label = match (moved, turned, refaced || marked) {
            (true, false, false) => format!("Move component {id} of {}", old.name),
            (false, true, false) => format!("Turn component {id} of {}", old.name),
            _ => format!("Edit component {id} of {}", old.name),
        };
        let mut changed = old.clone();
        changed.cut_sheet = Some(cut);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "part": id}))
    }

    fn delete_cut_parts(&mut self, drawing: &str, parts: &[u32]) -> Result<Value, ApiError> {
        let (old, mut cut) = self.find_cut_sheet(drawing)?;
        if parts.is_empty() {
            return Err(ApiError("delete_cut_sheet_parts needs parts".to_owned()));
        }
        if let Some(id) = parts.iter().find(|id| cut.part(**id).is_none()) {
            return Err(ApiError(format!("{} has no component {id}", old.name)));
        }
        cut.parts.retain(|p| !parts.contains(&p.id));
        let label = match parts {
            [one] => format!("Delete component {one} of {}", old.name),
            _ => format!("Delete {} components of {}", parts.len(), old.name),
        };
        let mut changed = old.clone();
        changed.cut_sheet = Some(cut);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "deleted": parts}))
    }

    fn export_cut_sheet_checked(
        &self,
        drawing: &str,
        path: &str,
        format: Option<&str>,
        labels: bool,
        units: Option<&str>,
        check: &dyn Fn(&str) -> Result<(), String>,
    ) -> Result<Value, ApiError> {
        let (drawing, cut) = self.find_cut_sheet(drawing)?;
        if cut.saw.is_some() {
            return Err(ApiError(format!(
                "{} is a saw plan: it is written as PDF or SVG with export_drawing",
                drawing.name
            )));
        }
        let unit = super::exchange::dxf_unit(self, units)?;
        let extension = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let format = match format.map(str::to_ascii_lowercase).or(extension) {
            Some(f) if f == "dxf" || f == "svg" => f,
            Some(f) => {
                return Err(ApiError(format!(
                    "a cut sheet is written as DXF or SVG, not {f}"
                )));
            }
            None => {
                return Err(ApiError(format!(
                    "{path}: give a .dxf or .svg file or \"format\""
                )));
            }
        };
        check(path).map_err(ApiError)?;
        let layout = self.lay_out(&drawing);
        layout.check()?;
        let [width, height] = layout.material.size;
        let mut slits = 0;
        let mut parts: Vec<PlacedPart> = Vec::new();
        for s in layout.parts.iter().filter(|s| s.view.is_ok()) {
            // A slit the beam cuts in one pass is one line (mitcad#7214).
            let (loops, lines) = cut_sheet::narrow_slits(&s.loops, s.kerf.width);
            slits += lines.len();
            let lines = lines.into_iter().map(|piece| cut_sheet::Mark {
                kind: MarkKind::Cut,
                piece,
            });
            parts.push(PlacedPart {
                id: s.part.id,
                name: s.name.clone(),
                // The beam's path half the kerf away from the material
                // (mitcad#1939).
                loops: cut_sheet::kerf_compensated(&loops, s.kerf.width),
                bends: s.bends.clone(),
                marks: s.marks.iter().cloned().chain(lines).collect(),
                process: self.sheet_process_of_body(s.part.body),
            });
        }
        if parts.is_empty() {
            return Err(ApiError(format!(
                "{} has no component to cut",
                drawing.name
            )));
        }
        // A template says which tube it is for (mitcad#7286).
        let labels = labels || layout.parts.iter().any(|s| s.part.coped.is_some());
        let bytes = if format == "dxf" {
            mitcad_dxf::write_string(
                &mitcad_model::exchange::dxf_in_unit(cut_sheet::dxf(&parts, labels), unit),
                &mitcad_dxf::WriteOptions::default(),
            )
            .map_err(|e| ApiError(format!("cannot write {path}: {e}")))?
            .into_bytes()
        } else {
            cut_sheet::svg(&parts, width, height, labels).into_bytes()
        };
        std::fs::write(path, bytes).map_err(|e| ApiError(format!("cannot write {path}: {e}")))?;
        let outer: usize = parts
            .iter()
            .map(|p| p.loops.iter().filter(|l| l.outer).count())
            .sum();
        let loops: usize = parts.iter().map(|p| p.loops.len()).sum();
        let bends: usize = parts.iter().map(|p| p.bends.len()).sum();
        let mut answer = json!({
            "path": path,
            "format": format,
            "drawing": drawing.uid,
            "name": drawing.name,
            "parts": parts.len(),
            "outer": outer,
            "inner": loops - outer,
            "slits": slits,
            "bends": bends,
            "labels": labels,
            "sheets": 1,
            "width": width,
            "height": height,
            "units": (format == "dxf").then_some(unit.symbol()),
            "warnings": layout.warnings,
        });
        kerf::put_json(&mut answer, &cut, &layout);
        Ok(answer)
    }

    fn cut_sheet_json(&self, query: &CutSheetQuery) -> Result<Value, ApiError> {
        let (drawing, cut) = self.find_cut_sheet(&query.drawing)?;
        let layout = self.lay_out(&drawing);
        let parts: Vec<Value> = layout
            .parts
            .iter()
            .map(|s| part_json(s, query.geometry))
            .collect();
        // How many of each part: the same body, occurrence and face.
        let mut counts: Vec<(String, Value)> = Vec::new();
        for s in &layout.parts {
            let face = s.view.as_ref().map(|v| v.face.clone()).unwrap_or_default();
            let key = format!(
                "{}|{:?}|{}|{face}",
                s.part.body,
                s.part.coped,
                s.part
                    .occurrence
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default()
            );
            match counts.iter_mut().find(|(k, _)| *k == key) {
                Some((_, value)) => {
                    let n = value["count"].as_u64().unwrap_or(0) + 1;
                    value["count"] = json!(n);
                    if let Some(ids) = value["parts"].as_array_mut() {
                        ids.push(json!(s.part.id));
                    }
                }
                None => counts.push((
                    key,
                    json!({"body": s.part.body, "name": s.name, "face": face,
                           "occurrence": s.part.occurrence, "count": 1, "parts": [s.part.id]}),
                )),
            }
        }
        let mut answer = json!({
            "drawing": drawing.uid,
            "name": drawing.name,
            "component": drawing.component,
            "component_name": self.assembly().name(drawing.component),
            "kind": "cut_sheet",
            "parts": parts,
            "counts": counts.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
            "warnings": layout.warnings,
        });
        material_json(self, &cut, &layout, &mut answer);
        Ok(answer)
    }

    fn cut_sheet_drawing_json(
        &self,
        drawing: &Drawing,
        geometry: bool,
        cutting_paths: bool,
    ) -> Value {
        let empty = CutSheet::default();
        let cut = drawing.cut_sheet.as_ref().unwrap_or(&empty);
        let layout = self.lay_out(drawing);
        let views: Vec<Value> = layout
            .parts
            .iter()
            .map(|s| {
                let mut view = part_json(s, false);
                view["type"] = json!("part");
                view["label"] = json!(s.name);
                if s.view.is_err() {
                    view["broken"] = json!(true);
                }
                view
            })
            .collect();
        let placed: Vec<PlacedPart> = layout
            .parts
            .iter()
            .filter(|s| s.view.is_ok())
            .map(|s| PlacedPart {
                id: s.part.id,
                name: s.name.clone(),
                loops: s.loops.clone(),
                bends: s.bends.clone(),
                marks: s.marks.clone(),
                process: self.sheet_process_of_body(s.part.body),
            })
            .collect();
        let [width, height] = layout.material.size;
        let sheet_name = drawing
            .sheets
            .first()
            .map_or_else(|| "Sheet1".to_owned(), |s| s.name.clone());
        let mut sheet = json!({
            "name": sheet_name,
            "size": size_text(self, [width, height]),
            "orientation": "landscape",
            "projection": "third_angle",
            "width": width,
            "height": height,
            "title_block": {},
            "template": null,
            "units": "mm",
            "views": views,
            "scale": "1:1",
            "warnings": layout.warnings,
            "annotations": [],
            "title_fields": [],
        });
        // The cutting paths over the parts (mitcad#2553).
        let paths =
            cutting_paths.then(|| cutting::cutting(&layout, &cutting::settings_of(cut, None)));
        if geometry {
            let mut drawn = cut_sheet::sheet(width, height, &drawing.name, &placed);
            // An offcut's contour on the sheet (mitcad#7222).
            if let Some(contour) = &layout.material.offcut {
                let mut group = mitcad_model_drawing::sheet::Group::new("view");
                group.id = Some("offcut".to_owned());
                group
                    .items
                    .push(mitcad_model_drawing::sheet::Item::Polyline {
                        pen: mitcad_model_drawing::sheet::Pen::Thin,
                        points: contour.clone(),
                        closed: true,
                    });
                drawn.groups.insert(0, group);
            }
            if let Some(paths) = &paths {
                drawn.groups.extend(cutting::cutting_groups(paths));
            }
            sheet["groups"] = groups_json(&drawn);
            sheet["pens"] = pens_json(&drawn.widths);
        }
        let mut answer = json!({
            "drawing": drawing.uid,
            "name": drawing.name,
            "component": drawing.component,
            "component_name": self.assembly().name(drawing.component),
            "kind": "cut_sheet",
            "cutting": cutting::settings_of(cut, None),
            "sheet": 0,
            "sheets": [sheet],
            "revisions": [],
            "next_revision": "A",
            "datum_letters": [],
            "decimals": null,
            "text_height": null,
        });
        material_json(self, cut, &layout, &mut answer);
        if let Some(paths) = &paths {
            answer["cutting_paths"] = cutting::cutting_json(drawing, paths, false);
        }
        answer
    }
}

/// A saw plan lays its components out itself: of a cut sheet's commands it
/// takes only a new name.
fn refuse_saw_plan<K: Kernel>(
    doc: &Document<K>,
    command: &CutSheetCommand,
) -> Result<(), ApiError> {
    let drawing = match command {
        CutSheetCommand::EditCutSheet(c)
            if c.width.is_some()
                || c.height.is_some()
                || c.kerf.is_some()
                || c.cutting.is_some()
                || c.grain.is_some()
                || c.offcut.is_some() =>
        {
            &c.drawing
        }
        CutSheetCommand::AddParts(c) => &c.drawing,
        CutSheetCommand::EditPart(c) => &c.drawing,
        CutSheetCommand::DeleteParts { drawing, .. } => drawing,
        CutSheetCommand::Nest(c) => &c.drawing,
        CutSheetCommand::Post(c) => &c.drawing,
        _ => return Ok(()),
    };
    let (drawing, cut) = doc.find_cut_sheet(drawing)?;
    if cut.saw.is_some() {
        return Err(ApiError(format!(
            "{} is a saw plan: edit the saw plan instead (plan_saw_cuts)",
            drawing.name
        )));
    }
    Ok(())
}

/// Keeps a drawing changed or added by `first` and the further cut sheets
/// made with it, one undo step `label`; their ids, the first's first.
fn kept<K: Kernel>(
    doc: &mut Document<K>,
    label: &str,
    further: Vec<Drawing>,
    first: impl FnOnce(&mut Document<K>) -> Result<DrawingUid, mitcad_model::ModelError>,
) -> Result<Vec<DrawingUid>, ApiError> {
    if further.is_empty() {
        return Ok(vec![first(doc)?]);
    }
    let depth = doc.undo_depth();
    doc.all_or_nothing(|doc| {
        let mut uids = vec![first(doc)?];
        for drawing in further {
            uids.push(doc.add_drawing(drawing)?);
        }
        doc.merge_undo(depth, label);
        Ok(uids)
    })
}

/// The sheets a command laid out in its answer: `sheets`, each with how
/// many parts it has and how much of it they cover, and all their
/// `warnings`.
fn sheets_json<K: Kernel>(
    doc: &Document<K>,
    drawings: &[DrawingUid],
    answer: &mut Value,
) -> Result<(), ApiError> {
    let mut sheets = Vec::new();
    let mut warnings = Vec::new();
    for uid in drawings {
        let drawing = doc.find_drawing(&uid.to_string())?;
        let layout = doc.lay_out(drawing);
        sheets.push(json!({
            "drawing": uid,
            "name": drawing.name,
            "parts": layout.parts.len(),
            "used": packing::used(&layout),
        }));
        warnings.extend(layout.warnings);
    }
    answer["sheets"] = json!(sheets);
    answer["warnings"] = json!(warnings);
    Ok(())
}

/// A sheet's size in the design's unit (mitcad#7222): `600 x 300 mm`.
pub(super) fn size_text<K: Kernel>(doc: &Document<K>, [width, height]: P2) -> String {
    let unit = doc.parameters().context().default_length_unit;
    // A thousandth of a millimetre, and as fine in a larger unit.
    let decimals = if unit.millimetres() > 1.0 { 4 } else { 3 };
    let of = |mm: f64| mitcad_model_drawing::trim_number(mm / unit.millimetres(), decimals);
    format!("{} x {} {}", of(width), of(height), unit.symbol())
}

/// A cut sheet's size as the drawings are listed, in the design's unit.
pub(super) fn listed_size<K: Kernel>(doc: &Document<K>, cut: &CutSheet) -> String {
    let material = packing::material(doc, cut).unwrap_or_else(|_| packing::stand_in(cut));
    size_text(doc, material.size)
}

/// The material, the kerf and the nesting of a cut sheet in a query's
/// answer (mitcad#7222): the lengths worked out, `expressions` of those
/// given as one, and why the layout is out of date.
fn material_json<K: Kernel>(
    doc: &Document<K>,
    cut: &CutSheet,
    layout: &Layout,
    answer: &mut Value,
) {
    let [width, height] = layout.material.size;
    answer["width"] = json!(width);
    answer["height"] = json!(height);
    kerf::put_json(answer, cut, layout);
    let mut expressions = serde_json::Map::new();
    let mut length = |name: &str, value: Option<&CamValue>| {
        let Some(value) = value else {
            return;
        };
        if let CamValue::Expression(text) = value {
            expressions.insert(name.to_owned(), json!(text));
        }
        if !matches!(name, "kerf" | "width" | "height") {
            answer[name] = json!(kerf::length(doc, value).ok());
        }
    };
    length("width", Some(&cut.width));
    length("height", Some(&cut.height));
    length("kerf", cut.kerf.as_ref());
    length("spacing", cut.spacing.as_ref());
    length("edge", cut.edge.as_ref());
    answer["expressions"] = Value::Object(expressions);
    answer["grain"] = json!(packing::grain_name(cut.grain));
    if let Some(offcut) = &cut.offcut {
        // Its box above; the size of the further sheets.
        answer["offcut"] = json!(offcut);
        answer["sheet_size"] = json!(packing::rectangle(doc, cut).ok());
    }
    answer["used"] = json!(packing::used(layout));
    answer["nested"] = json!(cut.nested.is_some());
    answer["out_of_date"] = json!(packing::out_of_date(doc, cut, layout));
}

/// A part as the queries give it.
fn part_json(s: &PartState, geometry: bool) -> Value {
    let (lo, hi) = part_box(s);
    let mut value = json!({
        "id": s.part.id,
        "body": s.part.body,
        "body_name": s.name,
        "occurrence": s.part.occurrence,
        "own_face": s.part.face.is_some(),
        "flat": s.part.flat,
        "coped": s.part.coped,
        "place": s.part.place,
        "rotation": s.part.rotation,
        "box": [lo, hi],
        "missing": s.missing,
        "off_sheet": s.off_sheet,
        "overlaps": s.overlaps,
        "kerf": s.kerf.width,
        "grain": s.part.grain,
    });
    match &s.view {
        Ok(view) => {
            let (vlo, vhi) = view.outline.bounds().unwrap_or(([0.0; 2], [0.0; 2]));
            value["face"] = json!(view.face);
            value["faces"] = json!(
                view.faces
                    .iter()
                    .map(|(face, area)| json!({"face": face, "area": area}))
                    .collect::<Vec<_>>()
            );
            value["size"] = json!([vhi[0] - vlo[0], vhi[1] - vlo[1]]);
            value["outer"] = json!(view.outline.outer());
            value["inner"] = json!(view.outline.inner());
            // Its outline's B-splines on the sheet (mitcad#853).
            value["splines"] = json!(
                s.loops
                    .iter()
                    .flat_map(|l| &l.pieces)
                    .filter_map(Piece::exact)
                    .map(|spline| spline_json(&spline)["spline"].clone())
                    .collect::<Vec<_>>()
            );
            value["bends"] = json!(s.bends.len());
            if geometry {
                value["loops"] = loops_json(&s.loops);
                // A Flat Pattern's bend lines on the sheet (mitcad#1980).
                value["bend_lines"] = json!(
                    s.bends
                        .iter()
                        .map(|b| {
                            let mut line = json!({"line": [b.start, b.end], "up": b.up});
                            // An arc of a curved fold's crease (mitcad#6787).
                            if let Some(a) = b.arc {
                                line["arc"] = json!({"center": a.center, "radius": a.radius,
                                                     "start": a.start, "sweep": a.sweep});
                            }
                            line
                        })
                        .collect::<Vec<_>>()
                );
                // Its open cut lines on the sheet (mitcad#4188): a kerf
                // bend's slits and each Tear's slit.
                value["cut_lines"] = json!(
                    s.marks
                        .iter()
                        .filter(|m| m.kind == MarkKind::Cut)
                        .filter_map(|m| match m.piece {
                            Piece::Line(a, b) => Some(json!({"line": [a, b],
                                "length": (b[0] - a[0]).hypot(b[1] - a[1])})),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                );
            }
        }
        Err(e) => {
            value["face"] = json!(s.part.face);
            value["error"] = json!(e);
        }
    }
    value
}
