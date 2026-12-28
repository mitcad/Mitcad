// SPDX-License-Identifier: MIT
//! Commands for data exchange: `import_file`, `export` and `export_sketch`
//! (see `reference/import-export.md`).

use mitcad_model_commands::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::import_to_origin::{ImportedHere, move_to_origin};
use super::step_annotations::{Gathered, add_imported, gathered, left_by_schema, written_json};
use super::wing_structures::WingStructuresOps;
use mitcad_model::exchange::{
    BedChoice, Coordinates, ExportFormat, ExportOptions, ExportPlacement, Imported,
    ImportedAnnotations, LengthUnit, OnBed, PlateFiles, ReadOptions, Refinement, Settle,
    StepSchema,
};
use mitcad_model::exchange::{ImportStructure, ImportedComponent, ImportedFile};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, REFERENCE_WING};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportFileCommand {
    path: String,
    /// The base feature's name.
    #[serde(default)]
    name: Option<String>,
    /// STL and OBJ: millimetres per file unit.
    #[serde(default)]
    unit_mm: Option<f64>,
    /// A STEP assembly as components (the default) or one base feature
    /// (mitcad#1274).
    #[serde(default)]
    structure: ImportStructure,
    /// Find Repeated Parts on the imported base features in the same undo
    /// step (mitcad#1277).
    #[serde(default)]
    repeated_parts: bool,
    /// Into a new component named after the file, placed in the active
    /// component (true), or straight into the active component (false);
    /// by default true for a STEP, IGES or BRep file imported into a
    /// design that has content (mitcad#1629).
    #[serde(default)]
    wrap: Option<bool>,
    /// Move to origin (mitcad#5435): what the file brought moved by one
    /// translation, its box's middle to the origin in X and Y and its
    /// lowest point to Z = 0, in the import's undo step.
    #[serde(default)]
    to_origin: bool,
    /// STEP AP242 (mitcad#7236): the annotations the file has as data, on
    /// the bodies it brings (by default true).
    #[serde(default)]
    annotations: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportCommand {
    path: String,
    /// STEP AP242 (mitcad#7236): the design's annotations as data and as
    /// pictures (by default true), the hidden ones with
    /// `hidden_annotations`.
    #[serde(default)]
    annotations: Option<bool>,
    #[serde(default)]
    hidden_annotations: bool,
    /// Bodies at the marker by uid or name; all when left out.
    #[serde(default)]
    bodies: Vec<String>,
    /// By the file extension when left out.
    #[serde(default)]
    format: Option<ExportFormat>,
    #[serde(default)]
    schema: StepSchema,
    #[serde(default)]
    unit: LengthUnit,
    #[serde(default)]
    refinement: Refinement,
    #[serde(default)]
    ascii: bool,
    /// Colours of bodies by uid or name (sRGB in [0, 1]), over imported
    /// ones: what the application shows (mitcad#13).
    #[serde(default)]
    colors: BTreeMap<String, [f64; 3]>,
    /// `design` (the default) or `component` (mitcad#17, mitcad#19), or
    /// `{"frame": <coordinate system>}` (mitcad#1775).
    #[serde(default)]
    coordinates: Option<CoordinatesInput>,
    /// Only the placements by this occurrence (`O1/O4` or `Arm:1/Pin:2`).
    #[serde(default)]
    occurrence: Option<String>,
    /// USDZ: the design file's folder, which relative texture paths are
    /// relative to (mitcad#123).
    #[serde(default)]
    design_folder: Option<String>,
    /// 3MF: the slicer whose settings go with the bodies (`bambu_studio`,
    /// `orcaslicer`, `qidi_studio`, `prusaslicer`, `cura`; mitcad#640).
    #[serde(default)]
    dialect: Option<String>,
    /// 3MF and STL: the bodies on the print bed by their print bed faces,
    /// centred on the plate (mitcad#731).
    #[serde(default)]
    on_bed: bool,
    /// Per body (uid or name), the occurrences whose placements are
    /// written (`O1/O4` or `Arm:1/Pin:2`, `""` the design itself; an empty
    /// list all of them): 3MF since mitcad#856, every format since
    /// mitcad#4107 (Export… of the occurrences picked).
    #[serde(default)]
    occurrences: BTreeMap<String, Vec<String>>,
    /// 3MF on the print bed (mitcad#856): occurrences sent whole, each
    /// one object as assembled.
    #[serde(default)]
    whole: Vec<String>,
    /// On the print bed (mitcad#857): the print bed face that turns the
    /// piece it is in, `{"body", "occurrence"}`, or a list of them (one
    /// per piece).
    #[serde(default)]
    bed_face: Option<BedFaces>,
    /// On the print bed (mitcad#857): only how the bodies would lie, with
    /// each piece's `choices`; nothing is written.
    #[serde(default)]
    plan: bool,
    /// On the print bed (mitcad#1109): each piece's box centred over the
    /// plate (default true).
    #[serde(default)]
    center: Option<bool>,
    /// On the print bed (mitcad#1109): each piece's lowest point on the bed
    /// (default true).
    #[serde(default)]
    drop: Option<bool>,
    /// On the print bed (mitcad#1109): a piece without a usable print bed
    /// face turned onto the face the automatic orientation finds (default
    /// true).
    #[serde(default)]
    auto_orient: Option<bool>,
    /// 3MF (mitcad#1050): the design's print plates instead of the
    /// bodies, on the print bed: every plate in one file (`one_file`) or a
    /// file per plate beside the path (`file_per_plate`).
    #[serde(default)]
    plates: Option<PlatesMode>,
    /// 3MF (mitcad#1050): one print plate (id or name) alone, in the path.
    #[serde(default)]
    plate: Option<String>,
    /// On the print bed (mitcad#1491): the clearance between two
    /// neighbouring pieces beyond their brims, mm (default 5).
    #[serde(default)]
    spacing: Option<f64>,
    /// USDZ (mitcad#1596): each placement in the colours of the filaments
    /// it prints with by height, in place of the appearances.
    #[serde(default)]
    print_colors: bool,
    /// USDZ (mitcad#1597): time-sampled placements, from poses given per
    /// occurrence or body, or from a motion study.
    #[serde(default)]
    animation: Option<AnimationInput>,
    /// 3MF with a slicer's settings (mitcad#2008): the print job's
    /// material per body (uid or name), a material id or null for "None
    /// (slicer's own)"; a body not listed prints with the design's. Some
    /// bodies null and others not is refused: the slicer's project cannot
    /// leave one body to the slicer.
    #[serde(default)]
    print_materials: BTreeMap<String, Option<String>>,
    /// URDF (mitcad#2100): the ROS package's name, the file's made one
    /// when left out.
    #[serde(default)]
    package: Option<String>,
    /// URDF (mitcad#2100): the `effort` (N·m or N) and `velocity` (rad/s
    /// or m/s) of revolute and prismatic joints.
    #[serde(default)]
    effort: Option<f64>,
    #[serde(default)]
    velocity: Option<f64>,
    /// URDF: return existing package outputs before writing.
    #[serde(default)]
    check_existing: bool,
    /// With no `bodies` (mitcad#3191): only the bodies the design shows,
    /// as File › Export's Visible bodies writes them.
    #[serde(default)]
    visible: bool,
    /// The visible bodies as this Display State shows them (mitcad#5538),
    /// without applying it; implies `visible`.
    #[serde(default)]
    display_state: Option<String>,
    /// 3MF and STL (mitcad#5564): the bodies written as one part, their
    /// solids joined as Combine's Join joins them, in the export only.
    #[serde(default)]
    merge: bool,
    /// 3MF and STL (mitcad#6169): the bodies' print appearances as relief.
    #[serde(default)]
    print_textures: bool,
}

/// `export`'s `animation` (mitcad#1597; reference/import-export.md, *Animated USDZ*).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnimationInput {
    /// Frames per second.
    fps: f64,
    /// The first frame's time code (default 0); the others follow one
    /// apart.
    #[serde(default)]
    start: Option<f64>,
    /// Each frame's time code, increasing (instead of `start`).
    #[serde(default)]
    times: Option<Vec<f64>>,
    /// The coordinates of the tracks' poses: `parent` (default) or
    /// `design`.
    #[serde(default)]
    space: Option<mitcad_model::exchange::AnimationSpace>,
    /// Poses given: per occurrence or body, one transform per frame.
    #[serde(default)]
    tracks: Option<Vec<TrackInput>>,
    /// Or a motion study (name), sampled from step `from` (default 0) to
    /// `to` (default its last step) at `frames` frames (default one per
    /// step, both ends included).
    #[serde(default)]
    study: Option<String>,
    /// Or an explode view (name, mitcad#2113; of the design or of any
    /// assembly component, each placement of it moving, mitcad#2328), played from
    /// `from` seconds (default 0, assembled) to `to` (default its end,
    /// exploded) at `frames` frames (default `fps` per second, both ends
    /// included).
    #[serde(default)]
    explode: Option<String>,
    #[serde(default)]
    from: Option<f64>,
    #[serde(default)]
    to: Option<f64>,
    #[serde(default)]
    frames: Option<usize>,
}

/// A track of `animation`: an occurrence (path) or a body (uid or name)
/// and its poses.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackInput {
    #[serde(default)]
    occurrence: Option<String>,
    #[serde(default)]
    body: Option<String>,
    transforms: Vec<PoseInput>,
}

/// A pose: three or four rows of four numbers (the rotation's rows with
/// the translation last; a fourth row `[0, 0, 0, 1]`), or the same 12 or
/// 16 numbers row by row.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum PoseInput {
    Rows(Vec<Vec<f64>>),
    Flat(Vec<f64>),
}

impl PoseInput {
    fn transform(&self) -> Result<Transform, String> {
        let rows: Vec<Vec<f64>> = match self {
            Self::Rows(rows) => rows.clone(),
            Self::Flat(numbers) if numbers.len() == 12 || numbers.len() == 16 => {
                numbers.chunks(4).map(<[f64]>::to_vec).collect()
            }
            Self::Flat(numbers) => {
                return Err(format!(
                    "a pose is three or four rows of four numbers, or 12 or 16 numbers, not {}",
                    numbers.len()
                ));
            }
        };
        if rows.iter().flatten().any(|v| !v.is_finite()) {
            return Err("the pose is not finite".to_owned());
        }
        mitcad_model::assembly::from_rows(&rows).map_err(|e| {
            let e = e.replace("an occurrence transform", "a pose");
            if e.contains("last row") {
                format!(
                    "{e} (a pose maps p to M·p: the translation is the last column; a matrix \
                     with the translation in its last row is transposed)"
                )
            } else {
                e
            }
        })
    }
}

/// The most frames a study is sampled at (mitcad#1597).
const MAX_STUDY_FRAMES: usize = mitcad_model::exchange::usdz_animation::MAX_FRAMES;

/// An `animation` as the model takes it: the poses given, or the study's
/// sampled without changing the document (mitcad#1597).
fn animation_of<K: Kernel>(
    doc: &mut Document<K>,
    input: &AnimationInput,
) -> Result<mitcad_model::exchange::UsdzAnimation, ApiError> {
    use mitcad_model::exchange::{
        AnimationPoses, AnimationTarget, AnimationTrack, UsdzAnimation, usdz_animation,
    };
    let err = |m: String| ApiError(format!("animation: {m}"));
    if !(input.fps.is_finite() && input.fps > 0.0) {
        return Err(err(format!(
            "fps must be a positive number of frames per second, not {}",
            input.fps
        )));
    }
    if input.start.is_some() && input.times.is_some() {
        return Err(err("give start or times, not both".to_owned()));
    }
    // The frames' time codes: given, or one apart from the start.
    let times_for = |frames: usize| -> Result<Vec<f64>, ApiError> {
        let times = match &input.times {
            Some(times) => {
                if times.len() != frames {
                    return Err(err(format!(
                        "{} times for {frames} frames: give one time code per frame",
                        times.len()
                    )));
                }
                times.clone()
            }
            None => {
                let start = input.start.unwrap_or(0.0);
                (0..frames).map(|k| start + k as f64).collect()
            }
        };
        usdz_animation::check_timing(input.fps, &times).map_err(err)?;
        Ok(times)
    };
    // An explode view's steps played (mitcad#2113): as a study's
    // placements, sampled along its seconds.
    if let Some(name) = &input.explode {
        if input.tracks.is_some() || input.study.is_some() {
            return Err(err(
                "give tracks, study or explode (an explode view's name), one of them".to_owned(),
            ));
        }
        if input.space.is_some() {
            return Err(err(
                "space is for tracks; an explode view's placements are its own".to_owned(),
            ));
        }
        let seconds = doc.explode_view(name)?.seconds();
        let from = input.from.unwrap_or(0.0);
        let to = input.to.unwrap_or(seconds);
        if !(from.is_finite() && to.is_finite()) {
            return Err(err("from and to must be finite times in seconds".to_owned()));
        }
        let frames = match input.frames {
            Some(frames) => frames,
            None => (((to - from).abs() * input.fps).round() as usize).saturating_add(1),
        };
        if frames == 0 || frames > MAX_STUDY_FRAMES {
            return Err(err(format!(
                "frames must be 1 to {MAX_STUDY_FRAMES}, not {frames}"
            )));
        }
        let times = times_for(frames)?;
        // A view of any assembly component (mitcad#2328): the occurrences
        // below it in their parents, and its own bodies' motions.
        let mut placements = Vec::with_capacity(frames);
        let mut bodies = Vec::with_capacity(frames);
        for k in 0..frames {
            let t = if frames == 1 {
                from
            } else {
                from + (to - from) * k as f64 / (frames - 1) as f64
            };
            let state = doc.explode_state(name, Some(t))?;
            placements.push(doc.explode_parent_placements(&state));
            bodies.push(doc.explode_body_motions(&state));
        }
        return Ok(UsdzAnimation {
            fps: input.fps,
            times,
            poses: AnimationPoses::Explode {
                name: name.clone(),
                placements,
                bodies,
            },
        });
    }
    let poses = match (&input.tracks, &input.study) {
        (Some(_), Some(_)) => {
            return Err(err(
                "give tracks (poses per occurrence or body) or study, not both".to_owned(),
            ));
        }
        (None, None) => {
            return Err(err(
                "give tracks (poses per occurrence or body), study (a motion study's name) or \
                 explode (an explode view's name)"
                    .to_owned(),
            ));
        }
        (Some(tracks), None) => {
            if let Some(key) = [
                ("from", input.from.is_some()),
                ("to", input.to.is_some()),
                ("frames", input.frames.is_some()),
            ]
            .iter()
            .find_map(|(k, given)| given.then_some(*k))
            {
                return Err(err(format!(
                    "{key} is for a study; tracks have one pose per frame"
                )));
            }
            let first = tracks
                .first()
                .ok_or_else(|| err("tracks is empty: give at least one".to_owned()))?;
            let frames = first.transforms.len();
            let mut made = Vec::with_capacity(tracks.len());
            for (i, track) in tracks.iter().enumerate() {
                let target = match (&track.occurrence, &track.body) {
                    (Some(path), None) => AnimationTarget::Occurrence(
                        doc.assembly()
                            .find_path(path)
                            .ok_or_else(|| err(format!("there is no occurrence {path}")))?,
                    ),
                    (None, Some(body)) => {
                        AnimationTarget::Body(doc.body_by_uid_or_name(body).map_err(|e| err(e.0))?)
                    }
                    _ => {
                        return Err(err(format!(
                            "track {i} needs an occurrence (a path like Arm:1/Pin:1) or a body \
                             (a uid or name), one of them"
                        )));
                    }
                };
                let label = track
                    .occurrence
                    .as_deref()
                    .or(track.body.as_deref())
                    .unwrap_or_default();
                if track.transforms.len() != frames {
                    return Err(err(format!(
                        "{label} has {} poses, the first track {frames}: every track has one \
                         pose per frame",
                        track.transforms.len()
                    )));
                }
                let transforms = track
                    .transforms
                    .iter()
                    .enumerate()
                    .map(|(k, pose)| {
                        pose.transform()
                            .map_err(|e| err(format!("{label}, frame {k}: {e}")))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                made.push(AnimationTrack { target, transforms });
            }
            if frames == 0 {
                return Err(err("a track needs at least one pose".to_owned()));
            }
            let times = times_for(frames)?;
            UsdzAnimation {
                fps: input.fps,
                times,
                poses: AnimationPoses::Tracks {
                    space: input.space.unwrap_or_default(),
                    tracks: made,
                },
            }
        }
        (None, Some(study)) => {
            if input.space.is_some() {
                return Err(err(
                    "space is for tracks; a study's placements are its own".to_owned()
                ));
            }
            let steps = f64::from(doc.motion_study(study)?.steps);
            let from = input.from.unwrap_or(0.0);
            let to = input.to.unwrap_or(steps);
            if !(from.is_finite() && to.is_finite()) {
                return Err(err("from and to must be finite steps".to_owned()));
            }
            let frames = match input.frames {
                Some(frames) => frames,
                None => ((to - from).abs().round() as usize).saturating_add(1),
            };
            if frames == 0 || frames > MAX_STUDY_FRAMES {
                return Err(err(format!(
                    "frames must be 1 to {MAX_STUDY_FRAMES}, not {frames}"
                )));
            }
            let times = times_for(frames)?;
            let at: Vec<f64> = (0..frames)
                .map(|k| {
                    if frames == 1 {
                        from
                    } else {
                        from + (to - from) * k as f64 / (frames - 1) as f64
                    }
                })
                .collect();
            let placements = doc.study_placements(study, &at)?;
            UsdzAnimation {
                fps: input.fps,
                times,
                poses: AnimationPoses::Study {
                    name: study.clone(),
                    placements,
                },
            }
        }
    };
    Ok(poses)
}

/// `coordinates`: `design`, `component`, or a coordinate system's frame by
/// uid or name, `{"frame": "CoordinateSystem1"}` (mitcad#1775).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CoordinatesInput {
    Design,
    Component,
    Frame(String),
}

/// `plates` (mitcad#1050).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PlatesMode {
    OneFile,
    FilePerPlate,
}

/// A print bed face chosen (mitcad#857): a body (uid or name) and the
/// occurrence of its placement (`O1/O4` or `Arm:1/Pin:2`, `""` the design
/// itself).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BedFaceChoice {
    body: String,
    #[serde(default)]
    occurrence: String,
}

/// `bed_face`: one, or one per piece.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum BedFaces {
    One(BedFaceChoice),
    Many(Vec<BedFaceChoice>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportSketchCommand {
    /// Uid or name.
    sketch: String,
    path: String,
    /// `r2000` (default) or `r12`.
    #[serde(default)]
    version: Option<String>,
    /// The file's length unit (`mm`, `in`, …); the design's when left out
    /// (mitcad#1408).
    #[serde(default)]
    units: Option<String>,
    /// Also write the construction curves and center lines, on the layer
    /// `construction` (mitcad#1445); left out by default.
    #[serde(default)]
    construction: bool,
    /// Also write the sketch's free-standing points as POINT entities on
    /// the layer `POINTS` (mitcad#1963: hole marks); written by default.
    #[serde(default = "written")]
    points: bool,
}

/// `points` of `export_sketch` when it is left out (mitcad#1963).
fn written() -> bool {
    true
}

/// The length unit a DXF export writes (mitcad#1408): its `units`, or the
/// design's when it names none.
pub(super) fn dxf_unit<K: Kernel>(
    doc: &Document<K>,
    units: Option<&str>,
) -> Result<mitcad_model::expr::LengthUnit, ApiError> {
    let design = doc.parameters().context().default_length_unit;
    mitcad_model::exchange::dxf_export_unit(units, design).map_err(ApiError)
}

/// The length unit an IGES file of a sketch is written in (mitcad#3540):
/// a unit IGES files have (millimetres, centimetres, metres, inches or
/// feet). Another unit is refused when the export names it (`named`) and
/// gives millimetres when it is only the design's.
pub(super) fn iges_unit(
    unit: mitcad_model::expr::LengthUnit,
    named: bool,
) -> Result<LengthUnit, ApiError> {
    use mitcad_model::expr::LengthUnit as Unit;
    Ok(match unit {
        Unit::Millimetre => LengthUnit::Millimeter,
        Unit::Centimetre => LengthUnit::Centimeter,
        Unit::Metre => LengthUnit::Meter,
        Unit::Inch => LengthUnit::Inch,
        Unit::Foot => LengthUnit::Foot,
        _ if !named => LengthUnit::Millimeter,
        _ => {
            return Err(ApiError(
                "IGES files are written in mm, cm, m, in or ft".to_owned(),
            ));
        }
    })
}

/// An export's warnings as a person reads them (mitcad#1727,
/// `docs/ui-conventions.md` "What a message says"): where a warning of
/// `warnings` is written for agents (the missing printer profile, naming
/// `import_print_profile`; a warning about a slicer's keys, naming them,
/// mitcad#4397), `warning_messages` beside it gives every warning in plain
/// words, which the application shows, and `warning_keys` beside that,
/// when any warning is about keys, the keys of each (an empty list for one
/// about none), which the application shows by their plain names and
/// counts where they have none; `warnings` keeps the agents' texts.
fn with_shown_warnings(result: &mut Value, keyed: &[mitcad_model::print_files::KeyedWarning]) {
    use mitcad_model::print_files::{NO_PRINTER_PROFILE, NO_PRINTER_PROFILE_MESSAGE};
    let Some(warnings) = result.get("warnings").and_then(Value::as_array) else {
        return;
    };
    let keyed_of = |w: &Value| {
        w.as_str()
            .and_then(|text| keyed.iter().find(|k| k.text == text))
    };
    let any_keyed = warnings.iter().any(|w| keyed_of(w).is_some());
    if !any_keyed
        && !warnings
            .iter()
            .any(|w| w.as_str() == Some(NO_PRINTER_PROFILE))
    {
        return;
    }
    let shown: Vec<Value> = warnings
        .iter()
        .map(|w| match (w.as_str(), keyed_of(w)) {
            (Some(NO_PRINTER_PROFILE), _) => json!(NO_PRINTER_PROFILE_MESSAGE),
            (_, Some(k)) => json!(k.message),
            _ => w.clone(),
        })
        .collect();
    let keys: Vec<Value> = warnings
        .iter()
        .map(|w| json!(keyed_of(w).map(|k| k.keys.as_slice()).unwrap_or_default()))
        .collect();
    result["warning_messages"] = Value::Array(shown);
    if any_keyed {
        result["warning_keys"] = Value::Array(keys);
    }
}

pub(super) fn imported_json(imported: &Imported) -> Value {
    let bodies: Vec<Value> = imported
        .bodies
        .iter()
        .map(|b| json!({"uid": b.uid, "name": b.name, "kind": b.kind.as_str()}))
        .collect();
    let mut out =
        json!({"uid": imported.feature.uid, "name": imported.feature.name, "bodies": bodies});
    if !imported.warnings.is_empty() {
        out["warnings"] = json!(imported.warnings);
    }
    out
}

/// The reply of an `import_file` that kept a STEP assembly (mitcad#1274)
/// or a glTF file's node tree (mitcad#1826): the first base feature's `uid`
/// and `name` and every body it and the others made, as for one base
/// feature, and the components; a glTF file's bodies outside its
/// components (`loose`) come first.
fn components_json(
    components: &[ImportedComponent],
    warnings: &[String],
    loose: Option<&Imported>,
) -> Value {
    let features: Vec<&Imported> = loose
        .into_iter()
        .chain(components.iter().filter_map(|c| c.feature.as_ref()))
        .collect();
    let first = features.first().copied();
    let bodies: Vec<Value> = features
        .iter()
        .flat_map(|f| &f.bodies)
        .map(|b| json!({"uid": b.uid, "name": b.name, "kind": b.kind.as_str()}))
        .collect();
    let list: Vec<Value> = components
        .iter()
        .map(|c| {
            json!({
                "uid": c.component.to_string(),
                "name": c.name,
                "occurrences": c.occurrences.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "feature": c.feature.as_ref().map(|f| f.feature.uid.to_string()),
                "bodies": c.feature.as_ref().map_or(0, |f| f.bodies.len()),
            })
        })
        .collect();
    let mut out = json!({
        "uid": first.map(|f| f.feature.uid.to_string()),
        "name": first.map(|f| f.feature.name.clone()),
        "bodies": bodies,
        "structure": "components",
        "components": list,
        "occurrences": components.iter().map(|c| c.occurrences.len()).sum::<usize>(),
    });
    if !warnings.is_empty() {
        out["warnings"] = json!(warnings);
    }
    out
}

/// Whether a file may be written: an error in words when it may not.
type OutputCheck<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// A URDF package whose files are checked before they are written
/// (mitcad#6158), as [`DrawingApi`](super::DrawingApi) checks a drawing's.
pub trait UrdfExportApi {
    /// Runs an `export` command with `format` `urdf` as
    /// [`DocumentApi::command`](super::DocumentApi::command) does, after
    /// `check` has taken every file of the package; when it refuses one,
    /// nothing is written.
    fn export_urdf_checked(
        &mut self,
        request: &str,
        check: impl Fn(&str) -> Result<(), String>,
    ) -> Result<Value, ApiError>;
}

impl<K: Kernel> UrdfExportApi for Document<K> {
    fn export_urdf_checked(
        &mut self,
        request: &str,
        check: impl Fn(&str) -> Result<(), String>,
    ) -> Result<Value, ApiError> {
        use super::DocumentLocal;
        let value = super::read_json(request)?;
        self.with_policy_checks(|doc| {
            doc.run_checked_action(value, |doc, value| {
                match super::parse::<super::Command>(value, "command")? {
                    super::Command::Export(command)
                        if command.format == Some(ExportFormat::Urdf) =>
                    {
                        doc.export_urdf_command(command, Some(&check))
                    }
                    _ => Err(ApiError("expected an export to URDF".to_owned())),
                }
            })
        })
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait ExchangeOps<K: Kernel> {
    fn export_bend_table_command(&self, command: ExportBendTableCommand)
    -> Result<Value, ApiError>;
    fn import_file_command(&mut self, command: ImportFileCommand) -> Result<Value, ApiError>;

    /// `&mut`: an animation from a motion study evaluates its steps with
    /// the document's cache (mitcad#1597); nothing else changes.
    fn export_command(&mut self, command: ExportCommand) -> Result<Value, ApiError>;
    /// `export` with `format` `urdf` (mitcad#2100); each file of the
    /// package first given to `check`, when there is one (mitcad#6158).
    fn export_urdf_command(
        &self,
        command: ExportCommand,
        check: Option<OutputCheck<'_>>,
    ) -> Result<Value, ApiError>;

    fn export_sketch_command(&self, command: ExportSketchCommand) -> Result<Value, ApiError>;

    /// A body at the marker by its uid or display name.
    fn body_by_uid_or_name(&self, body: &str) -> Result<BodyUid, ApiError>;

    fn export_flat_pattern_command(
        &self,
        command: ExportFlatPatternCommand,
    ) -> Result<Value, ApiError>;
}

/// `import_file` once its options are checked: the file into the design,
/// then Move to origin or Find Repeated Parts, one undo step. The caller
/// takes back what a failure leaves.
fn import_file<K: Kernel>(
    doc: &mut Document<K>,
    command: &ImportFileCommand,
) -> Result<Value, ApiError> {
    let options = ReadOptions {
        unit_mm: command.unit_mm.unwrap_or(1.0),
    };
    let depth = doc.undo_depth();
    let active = doc.active_component();
    // A file into a design with content: in a component of its own
    // named after the file (mitcad#1629).
    let wrap = command
        .wrap
        .unwrap_or_else(|| doc.import_wraps_by_default(&command.path));
    let mut annotations = ImportedAnnotations::default();
    let (imported, wrapper) = if command.annotations != Some(false) {
        // With its annotations (mitcad#7236), which go on what it brings.
        let (imported, wrapper, found) = doc.import_file_annotated(
            &command.path,
            &options,
            command.name.as_deref(),
            command.structure,
            wrap,
        )?;
        annotations = found;
        (imported, wrapper)
    } else if wrap {
        let (imported, wrapper) = doc.import_file_wrapped(
            &command.path,
            &options,
            command.name.as_deref(),
            command.structure,
        )?;
        (imported, Some(wrapper))
    } else {
        let imported = doc.import_file_structured(
            &command.path,
            &options,
            command.name.as_deref(),
            command.structure,
        )?;
        (imported, None)
    };
    // The base features Find Repeated Parts runs on (mitcad#1277): the
    // one base feature, or each part's of the components.
    let bases: Vec<FeatureUid> = match &imported {
        ImportedFile::Base(imported) => vec![imported.feature.uid],
        ImportedFile::Components {
            components, loose, ..
        } => components
            .iter()
            .filter_map(|c| c.feature.as_ref())
            .chain(loose)
            .map(|f| f.feature.uid)
            .collect(),
    };
    let mut out = match &imported {
        ImportedFile::Base(imported) => imported_json(imported),
        ImportedFile::Components {
            components,
            warnings,
            loose,
        } => components_json(components, warnings, loose.as_ref()),
    };
    if let Some(wrapper) = &wrapper {
        out["component"] = json!({
            "uid": wrapper.component.to_string(),
            "name": wrapper.name,
            "occurrence": wrapper.occurrence.to_string(),
        });
    }
    // Move to origin (mitcad#5435): the moves in the import's undo
    // step.
    if command.to_origin {
        let label = doc.undo_label().unwrap_or("Import").to_owned();
        let here = ImportedHere::of(doc, &imported, wrapper.as_ref(), active);
        out["to_origin"] = move_to_origin(doc, &here)?;
        doc.merge_undo(depth, &label);
    }
    // Repeated parts (mitcad#1277): the copies among the imported
    // bodies made occurrences of one component, in the import's undo
    // step.
    if command.repeated_parts {
        let label = doc.undo_label().unwrap_or("Import").to_owned();
        let mut found = mitcad_model::RepeatedParts {
            parts: Vec::new(),
            kept: Vec::new(),
            combines: Vec::new(),
        };
        for base in bases {
            let mut one = doc.find_repeated_parts(base, None)?;
            found.parts.append(&mut one.parts);
            found.kept.append(&mut one.kept);
            found.combines.append(&mut one.combines);
        }
        doc.merge_undo(depth, &label);
        out["repeated_parts"] = super::components::repeated_parts_json(&found);
    }
    // The file's annotations (mitcad#7236), last: on the bodies where they
    // ended up, in the import's undo step.
    let label = doc.undo_label().unwrap_or("Import").to_owned();
    if let Some(added) = add_imported(doc, &annotations, &label)? {
        doc.merge_undo(depth, &label);
        out["annotations"] = added;
    }
    Ok(out)
}

impl<K: Kernel> ExchangeOps<K> for Document<K> {
    fn import_file_command(&mut self, command: ImportFileCommand) -> Result<Value, ApiError> {
        // Move to origin moves the bodies the import made; Find Repeated
        // Parts makes some of them occurrences (mitcad#5435).
        if command.to_origin && command.repeated_parts {
            return Err(ApiError(
                "Move to origin and Find Repeated Parts cannot both be part of one import"
                    .to_owned(),
            ));
        }
        // A failure after the file came in takes the import back, and Redo
        // offers what it did before the import (mitcad#6775).
        self.taken_back_if_failed(|doc| import_file(doc, &command))
    }

    fn export_command(&mut self, command: ExportCommand) -> Result<Value, ApiError> {
        let format = match command.format {
            Some(format) => format,
            None => ExportFormat::of_path(&command.path).ok_or_else(|| {
                ApiError(format!(
                    "{}: unknown file type; use .step, .iges, .stl, .obj, .brep, .3mf, .usdz or .urdf, or give \"format\"",
                    command.path
                ))
            })?,
        };
        // A URDF package of the whole design (mitcad#2100).
        if format == ExportFormat::Urdf {
            return self.export_urdf_command(command, None);
        }
        if command.check_existing {
            return Err(ApiError(
                "check_existing is for URDF export (format urdf)".to_owned(),
            ));
        }
        if command.package.is_some() || command.effort.is_some() || command.velocity.is_some() {
            return Err(ApiError(
                "package, effort and velocity are for URDF export (format urdf)".to_owned(),
            ));
        }
        let dialect = match command.dialect.as_deref() {
            None => None,
            Some(id) => {
                if format != ExportFormat::ThreeMf {
                    return Err(ApiError(
                        "a slicer's settings go into 3MF files only".to_owned(),
                    ));
                }
                Some(mitcad_model::print_keys::Dialect::from_id(id).ok_or_else(|| {
                    ApiError(format!(
                        "{id} is no slicer: bambu_studio, orcaslicer, qidi_studio, prusaslicer or cura"
                    ))
                })?)
            }
        };
        let options = ExportOptions {
            format,
            step_schema: command.schema,
            unit: command.unit,
            refinement: command.refinement,
            ascii: command.ascii,
            design_folder: command.design_folder.map(std::path::PathBuf::from),
            dialect,
        };
        let bodies = command
            .bodies
            .iter()
            .map(|body| self.body_by_uid_or_name(body))
            .collect::<Result<Vec<_>, _>>()?;
        let mut colors = BTreeMap::new();
        for (body, color) in &command.colors {
            if !color.iter().all(|c| (0.0..=1.0).contains(c)) {
                return Err(ApiError(format!(
                    "the color of {body} must have components from 0 to 1"
                )));
            }
            colors.insert(self.body_by_uid_or_name(body)?, *color);
        }
        let within = match &command.occurrence {
            Some(path) => Some(
                self.assembly()
                    .find_path(path)
                    .ok_or_else(|| ApiError(format!("there is no occurrence {path}")))?,
            ),
            None => None,
        };
        let find = |path: &str| {
            self.assembly()
                .find_path(path)
                .ok_or_else(|| ApiError(format!("there is no occurrence {path}")))
        };
        let mut occurrences = BTreeMap::new();
        for (body, paths) in &command.occurrences {
            let uid = self.body_by_uid_or_name(body)?;
            let paths = paths
                .iter()
                .map(|p| find(p.as_str()))
                .collect::<Result<Vec<_>, _>>()?;
            occurrences.insert(uid, paths);
        }
        let whole = command
            .whole
            .iter()
            .map(|p| find(p.as_str()))
            .collect::<Result<Vec<_>, _>>()?;
        // The print bed faces chosen (mitcad#857).
        let chosen: Vec<&BedFaceChoice> = match &command.bed_face {
            None => Vec::new(),
            Some(BedFaces::One(one)) => vec![one],
            Some(BedFaces::Many(many)) => many.iter().collect(),
        };
        let mut bed_faces = Vec::with_capacity(chosen.len());
        for choice in chosen {
            let uid = self.body_by_uid_or_name(&choice.body)?;
            bed_faces.push((uid, find(choice.occurrence.as_str())?));
        }
        // The print plates (mitcad#1050): on the print bed.
        let plates = match (command.plates, &command.plate) {
            (Some(_), Some(_)) => {
                return Err(ApiError(
                    "plates writes every plate, plate one of them: give one".to_owned(),
                ));
            }
            (Some(PlatesMode::OneFile), None) => Some(PlateFiles::OneFile),
            (Some(PlatesMode::FilePerPlate), None) => Some(PlateFiles::FilePerPlate),
            (None, Some(plate)) => Some(PlateFiles::Only(self.plate_index(plate)?)),
            (None, None) => None,
        };
        let on_bed = command.on_bed || plates.is_some();
        // The automatic orientation and the settling (mitcad#1109): on the
        // print bed only, each true unless given false; `center` also for a
        // slicer's 3MF, which is centred on the plate without `on_bed` too
        // (mitcad#1596).
        let centre_alone = dialect.is_some();
        let rules = [
            command.center.filter(|_| !centre_alone),
            command.drop,
            command.auto_orient,
        ];
        if !on_bed && (rules.iter().any(Option::is_some) || command.spacing.is_some()) {
            return Err(ApiError(
                "center, drop, auto_orient and spacing are for the bodies put on the print bed \
                 (on_bed)"
                    .to_owned(),
            ));
        }
        // The clearance between neighbouring pieces (mitcad#1491).
        if let Some(spacing) = command.spacing
            && !(spacing.is_finite() && (0.0..=1000.0).contains(&spacing))
        {
            return Err(ApiError(format!(
                "spacing is a clearance in mm from 0 to 1000, not {spacing}"
            )));
        }
        // An animation (mitcad#1597): USDZ only; a study's steps sampled
        // without changing the document.
        let animation = match &command.animation {
            Some(_) if format != ExportFormat::Usdz => {
                return Err(ApiError(
                    "animation is for USDZ export (format usdz)".to_owned(),
                ));
            }
            Some(input) => Some(animation_of(self, input)?),
            None => None,
        };
        // A coordinate system by uid or name (mitcad#1775).
        let coordinates = match &command.coordinates {
            None => None,
            Some(CoordinatesInput::Design) => Some(Coordinates::Design),
            Some(CoordinatesInput::Component) => Some(Coordinates::Component),
            Some(CoordinatesInput::Frame(text)) => {
                let is_frame = |def: &FeatureDef| matches!(def, FeatureDef::CoordinateSystem(_));
                let entry = self
                    .feature_by_text(text, Some(&is_frame))?
                    .ok_or_else(|| ApiError(format!("there is no coordinate system {text}")))?;
                Some(Coordinates::Frame(entry.uid))
            }
        };
        // The print appearances' relief (mitcad#6169).
        if command.print_textures && !matches!(format, ExportFormat::ThreeMf | ExportFormat::Stl) {
            return Err(ApiError(
                "print_textures is for 3MF and STL files".to_owned(),
            ));
        }
        // The print job's materials (mitcad#2008).
        if !command.print_materials.is_empty() && dialect.is_none() {
            return Err(ApiError(
                "print_materials go with a slicer's settings: give the slicer (dialect)".to_owned(),
            ));
        }
        let mut print_materials = BTreeMap::new();
        for (body, material) in &command.print_materials {
            let uid = self.body_by_uid_or_name(body)?;
            if let Some(id) = material
                && self.material(id).is_none()
            {
                return Err(ApiError(format!("there is no material {id}")));
            }
            print_materials.insert(uid, material.clone());
        }
        let job: Vec<Option<String>> = print_materials.values().cloned().collect();
        mitcad_model::print_files::check_job(&job).map_err(ApiError)?;
        // The annotations (mitcad#7236): STEP AP242 has a place for them.
        let ap242 = format == ExportFormat::Step && command.schema == StepSchema::Ap242;
        if command.annotations == Some(true) && !ap242 {
            return Err(ApiError(
                "annotations are written to STEP AP242 files only: no other format or schema \
                 written here has a place for them"
                    .to_owned(),
            ));
        }
        let mut annotated = if ap242 && command.annotations != Some(false) {
            gathered(self, command.hidden_annotations)
        } else {
            Gathered::default()
        };
        let placement = ExportPlacement {
            annotations: std::mem::take(&mut annotated.list),
            coordinates,
            within,
            on_bed,
            occurrences,
            whole,
            bed_faces,
            plan_only: command.plan,
            auto_orient: command.auto_orient.unwrap_or(true),
            settle: Settle {
                center: command.center.unwrap_or(true),
                drop: command.drop.unwrap_or(true),
            },
            plates,
            spacing: command.spacing,
            animation,
            print_colors: command.print_colors,
            print_materials,
            visible: command.visible,
            display_state: command.display_state,
            merge: command.merge,
            print_textures: command.print_textures,
        };
        let mut exported =
            self.export_bodies(&command.path, &bodies, &options, &colors, &placement)?;
        // Decals (mitcad#2244): the formats that carry colours do not write
        // them yet, and the report says so.
        let without_decals = super::decals::not_written(self, format, &exported.bodies);
        exported.warnings.extend(without_decals.clone());
        let mut result =
            json!({"path": command.path, "format": format.as_str(), "bodies": exported.bodies});
        if format == ExportFormat::ThreeMf {
            // Each body's mesh, and the bodies left out (mitcad#13).
            result["meshes"] = exported
                .bodies
                .iter()
                .zip(&exported.meshes)
                .map(|(uid, mesh)| {
                    json!({"body": uid, "name": self.body_name(*uid),
                           "triangles": mesh.triangles, "volume": mesh.volume})
                })
                .collect();
            result["skipped"] = exported
                .skipped
                .iter()
                .map(|(uid, why)| json!({"body": uid, "name": self.body_name(*uid), "reason": why}))
                .collect();
            // The slicer's settings (mitcad#640): each part's filament slot
            // (a body split by its placements' settings is several parts,
            // mitcad#1061) and what the slicer does not take as the design
            // has it.
            if let Some(dialect) = dialect {
                result["dialect"] = json!(dialect.id());
                // Geometry only or a print project (mitcad#2008).
                if let Some(delivery) = exported.delivery {
                    result["delivery"] = json!(delivery.as_str());
                }
                // Each part's slot, then the slots of faces coloured on
                // their own that no part has (mitcad#4348).
                let mut filaments: Vec<usize> =
                    exported.slots.iter().map(|slot| slot + 1).collect();
                let mut painted: Vec<usize> = exported
                    .paint_slots
                    .iter()
                    .flatten()
                    .map(|slot| slot + 1)
                    .filter(|slot| !filaments.contains(slot))
                    .collect();
                painted.sort_unstable();
                painted.dedup();
                filaments.extend(painted);
                result["filaments"] = json!(filaments);
                result["warnings"] = json!(exported.warnings);
                // Each part's body, name, material and own values written
                // (mitcad#1052, mitcad#1061).
                result["printed"] = exported
                    .parts
                    .iter()
                    .zip(&exported.printed)
                    .enumerate()
                    .map(|(i, ((uid, name), (material, own)))| {
                        let mut part = json!({"body": uid, "name": name,
                               "material": material, "own_values": own});
                        // The slots its faces coloured on their own are
                        // painted with (mitcad#4348).
                        if let Some(slots) = exported.paint_slots.get(i).filter(|s| !s.is_empty()) {
                            part["painted"] =
                                json!(slots.iter().map(|s| s + 1).collect::<Vec<_>>());
                        }
                        part
                    })
                    .collect();
                // The filament changes and pauses at print heights written
                // (mitcad#1596).
                if !exported.layer_events.is_empty() {
                    result["filament_changes"] = exported
                        .layer_events
                        .iter()
                        .map(|e| {
                            let mut event = json!({"plate": e.plate, "height": e.height,
                                   "print_z": e.print_z, "layer": e.layer,
                                   "kind": e.kind.as_str(), "material": e.material});
                            // At a plane or face (mitcad#1643): the height
                            // worked out, its source and the body measured
                            // from.
                            if let Some(at) = &e.at {
                                let at = json!(at);
                                let face = at.get("face").is_some();
                                event["source"] = json!(if face { "face" } else { "plane" });
                                event["at"] = at;
                                event["body"] = json!(e.body);
                            } else {
                                event["source"] = json!("height");
                            }
                            event
                        })
                        .collect();
                }
            } else if !exported.warnings.is_empty() {
                // Filament changes without a slicer (mitcad#1596).
                result["warnings"] = json!(exported.warnings);
            }
        }
        // The decals left out of a CAD or mesh file (mitcad#7204); the
        // formats below give all their warnings.
        if matches!(
            format,
            ExportFormat::Step | ExportFormat::Iges | ExportFormat::Obj
        ) && let Some(warning) = without_decals
        {
            result["warnings"] = json!([warning]);
        }
        // What prints otherwise than its print appearance says
        // (mitcad#6169).
        if format == ExportFormat::Stl && !exported.warnings.is_empty() {
            result["warnings"] = json!(exported.warnings);
        }
        if format == ExportFormat::Usdz {
            // The materials, the bodies left out and what was written
            // otherwise (mitcad#123).
            result["materials"] = json!(exported.materials);
            result["skipped"] = exported
                .skipped
                .iter()
                .map(|(uid, why)| json!({"body": uid, "name": self.body_name(*uid), "reason": why}))
                .collect();
            result["warnings"] = json!(exported.warnings);
            // The frames and what moves (mitcad#1597).
            if let Some(animation) = &exported.animation {
                result["animation"] = json!({
                    "fps": animation.fps,
                    "start": animation.start,
                    "end": animation.end,
                    "frames": animation.frames,
                    "moved": animation.moved,
                });
            }
        }
        // The annotations written and why others are not (mitcad#7236).
        if ap242 {
            let mut warnings = Vec::new();
            if let Some(annotations) =
                written_json(&annotated, &exported.annotations, &mut warnings)
            {
                result["annotations"] = annotations;
                if !warnings.is_empty() {
                    result["warnings"] = json!(warnings);
                }
            }
        } else if format == ExportFormat::Step
            && command.annotations.is_none()
            && let Some(warning) = left_by_schema(self)
        {
            result["warnings"] = json!([warning]);
        }
        // The bodies as one part (mitcad#5564): what was joined and what
        // went in as it is.
        if let Some(merged) = &exported.merged {
            let names = |uids: &[BodyUid]| -> Vec<String> {
                uids.iter().map(|uid| self.body_name(*uid)).collect()
            };
            result["merged"] = json!({
                "name": merged.name,
                "joined": merged.joined,
                "joined_names": names(&merged.joined),
                "apart": merged
                    .apart
                    .iter()
                    .map(|(uid, why)| json!({"body": uid, "name": self.body_name(*uid), "reason": why}))
                    .collect::<Vec<_>>(),
                "triangles": merged.triangles,
                "volume": merged.volume,
            });
            result["warnings"] = json!(exported.warnings);
        }
        // How the bodies were put on the print bed (mitcad#731).
        if let Some(on_bed) = &exported.on_bed {
            result["bed"] = self.on_bed_json(on_bed);
            result["warnings"] = json!(exported.warnings);
        }
        // Each print plate as written, and the files (mitcad#1050).
        if plates.is_some() {
            let mut files: Vec<&str> = Vec::new();
            let written: Vec<Value> = exported
                .plates
                .iter()
                .map(|plate| {
                    if let Some(path) = plate.path.as_deref()
                        && !files.contains(&path)
                    {
                        files.push(path);
                    }
                    json!({
                        "id": plate.id,
                        "name": plate.name,
                        "path": plate.path,
                        "bodies": plate.bodies,
                        "pieces": plate.pieces,
                        "origin": plate.origin,
                        "bed": plate.on_bed.as_ref().map(|b| self.on_bed_json(b)),
                        "warnings": plate.warnings,
                    })
                })
                .collect();
            result["plates"] = json!(written);
            result["files"] = json!(files);
            result["warnings"] = json!(exported.warnings);
        }
        // The wings that are only references, when every body was to be
        // written (mitcad#7196); of the bodies shown or placed in an
        // occurrence, those that are.
        if bodies.is_empty() {
            let placed = if let Some(name) = &placement.display_state {
                Some(self.display_state_instances(name)?)
            } else if placement.visible {
                Some(self.shown_instances())
            } else {
                placement.within.as_ref().map(|_| self.instances())
            };
            let asked: Option<BTreeSet<BodyUid>> = placed.map(|placed| {
                let within = placement.within.as_deref().unwrap_or_default();
                placed
                    .iter()
                    .filter(|i| i.path.starts_with(within))
                    .map(|i| i.body)
                    .collect()
            });
            let left_out: Vec<BodyUid> = self
                .reference_wing_bodies()
                .into_iter()
                .filter(|body| asked.as_ref().is_none_or(|asked| asked.contains(body)))
                .filter(|body| !exported.bodies.contains(body))
                .collect();
            self.tell_left_out(&left_out, &mut result);
        }
        with_shown_warnings(&mut result, &exported.keyed_warnings);
        Ok(result)
    }

    fn export_urdf_command(
        &self,
        command: ExportCommand,
        check: Option<OutputCheck<'_>>,
    ) -> Result<Value, ApiError> {
        // The whole design, where it places the bodies: the options of
        // body files do not apply. Nor do the visible bodies, the design's
        // or a Display State's (mitcad#6147): a package leaves hidden
        // placements out by itself, but not what Isolate hides, which
        // `visible` would.
        let given = [
            (!command.bodies.is_empty(), "bodies"),
            (command.coordinates.is_some(), "coordinates"),
            (command.occurrence.is_some(), "occurrence"),
            (!command.occurrences.is_empty(), "occurrences"),
            (!command.whole.is_empty(), "whole"),
            (command.dialect.is_some(), "dialect"),
            (!command.print_materials.is_empty(), "print_materials"),
            (command.on_bed, "on_bed"),
            (command.bed_face.is_some(), "bed_face"),
            (command.plan, "plan"),
            (command.center.is_some(), "center"),
            (command.drop.is_some(), "drop"),
            (command.auto_orient.is_some(), "auto_orient"),
            (command.spacing.is_some(), "spacing"),
            (command.animation.is_some(), "animation"),
            (
                command.plates.is_some() || command.plate.is_some(),
                "plates",
            ),
            (command.print_colors, "print_colors"),
            (command.display_state.is_some(), "display_state"),
            (command.visible, "visible"),
            (command.merge, "merge"),
        ];
        if let Some((_, field)) = given.iter().find(|(set, _)| *set) {
            return Err(ApiError(format!(
                "a URDF package is written from the whole design as it moves: {field} does not \
                 apply"
            )));
        }
        let mut colors = BTreeMap::new();
        for (body, color) in &command.colors {
            if !color.iter().all(|c| (0.0..=1.0).contains(c)) {
                return Err(ApiError(format!(
                    "the color of {body} must have components from 0 to 1"
                )));
            }
            colors.insert(self.body_by_uid_or_name(body)?, *color);
        }
        let options = mitcad_model_commands::exchange::UrdfOptions {
            package: command.package.clone(),
            refinement: command.refinement,
            effort: command.effort,
            velocity: command.velocity,
            colors,
        };
        let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let plan = self.prepare_urdf(&command.path, &options)?;
        if command.check_existing {
            let existing = plan.existing_files()?;
            if !existing.is_empty() {
                return Ok(json!({
                    "path": command.path,
                    "format": "urdf",
                    "existing_files": existing.into_iter().map(text).collect::<Vec<_>>(),
                }));
            }
        }
        if let Some(check) = check {
            for file in plan.files() {
                check(&text(file)).map_err(ApiError)?;
            }
        }
        let mut exported = plan.write()?;
        // Its bodies' colours are written, their decals not (mitcad#7204).
        exported.warnings.extend(super::decals::not_written(
            self,
            ExportFormat::Urdf,
            &exported.bodies,
        ));
        Ok(json!({
            "path": command.path,
            "format": "urdf",
            "folder": text(&exported.folder),
            "package": exported.package,
            "urdf": text(&exported.urdf),
            "links": exported.links,
            "joints": exported.joints,
            "meshes": exported.meshes,
            "bodies": exported.bodies,
            "skipped": exported
                .skipped
                .iter()
                .map(|(uid, why)| {
                    // Marked where that is why, not where it is hidden.
                    if why == REFERENCE_WING {
                        self.left_out_row(*uid, why)
                    } else {
                        json!({"body": uid, "name": self.body_name(*uid), "reason": why})
                    }
                })
                .collect::<Vec<_>>(),
            "left_out": exported
                .left_out
                .iter()
                .map(|uid| json!({"joint": uid, "name": self.feature(*uid).map(|e| e.name.clone())}))
                .collect::<Vec<_>>(),
            "warnings": exported.warnings,
        }))
    }

    fn export_sketch_command(&self, command: ExportSketchCommand) -> Result<Value, ApiError> {
        let extension = std::path::Path::new(&command.path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("dxf") => {}
            // The sketch's curves as wire geometry (mitcad#3540).
            Some("igs" | "iges") => return self.export_sketch_iges_command(&command),
            _ => {
                return Err(ApiError(format!(
                    "{}: sketches are exported to .iges or .dxf files",
                    command.path
                )));
            }
        }
        let version = match command.version.as_deref() {
            None | Some("r2000") => mitcad_dxf::DxfVersion::R2000,
            Some("r12") => mitcad_dxf::DxfVersion::R12,
            Some(other) => {
                return Err(ApiError(format!(
                    "unknown DXF version “{other}” (expected r2000 or r12)"
                )));
            }
        };
        let options = mitcad_dxf::WriteOptions {
            version,
            ..mitcad_dxf::WriteOptions::default()
        };
        // The sketch of a name it shares with other features (its extrude,
        // mitcad#1107); an unknown uid is reported by the export.
        let sketch = self.exported_sketch(&command.sketch)?;
        let unit = dxf_unit(self, command.units.as_deref())?;
        let entities = self.export_sketch_dxf(
            sketch,
            &command.path,
            unit,
            command.construction,
            command.points,
            &options,
        )?;
        let mut result =
            json!({"path": command.path, "entities": entities, "units": unit.symbol()});
        // Whether construction geometry was written (mitcad#1445), and the
        // free-standing points (mitcad#1963).
        result["construction"] = json!(command.construction);
        result["points"] = json!(command.points);
        Ok(result)
    }

    fn body_by_uid_or_name(&self, body: &str) -> Result<BodyUid, ApiError> {
        if let Ok(uid) = body.parse::<BodyUid>() {
            return Ok(uid);
        }
        self.bodies()
            .into_iter()
            .find(|b| b.name == body)
            .map(|b| b.uid)
            .ok_or_else(|| ApiError(format!("no body at the timeline marker is named {body}")))
    }

    fn export_flat_pattern_command(
        &self,
        command: ExportFlatPatternCommand,
    ) -> Result<Value, ApiError> {
        use mitcad_model::sheet::flat_dxf::{self, FlatDxfOptions};
        let extension = std::path::Path::new(&command.path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if extension.as_deref() != Some("dxf") {
            return Err(ApiError(format!(
                "{}: Flat Patterns are exported to .dxf files",
                command.path
            )));
        }
        let version = match command.version.as_deref() {
            None | Some("r2000") => mitcad_dxf::DxfVersion::R2000,
            Some("r12") => mitcad_dxf::DxfVersion::R12,
            Some(other) => {
                return Err(ApiError(format!(
                    "unknown DXF version “{other}” (expected r2000 or r12)"
                )));
            }
        };
        let write = mitcad_dxf::WriteOptions {
            version,
            ..mitcad_dxf::WriteOptions::default()
        };
        let body = self.body_by_uid_or_name(&command.body)?;
        let unit = dxf_unit(self, command.units.as_deref())?;
        let options = FlatDxfOptions {
            unit,
            tangents: command.tangents,
            folds: command.folds,
            ..FlatDxfOptions::default()
        };
        let (def, drawing) = self.export_flat_pattern_dxf(
            body,
            &command.path,
            command.reference_side,
            &options,
            &write,
        )?;
        let count = |layer: &str| drawing.entities.iter().filter(|e| e.layer == layer).count();
        let layers: Vec<Value> = drawing
            .layers
            .iter()
            .map(|l| json!({"name": l.name, "entities": count(&l.name)}))
            .collect();
        let bounds = drawing
            .bounds()
            .map(|(min, max)| json!({"min": [min.x, min.y], "max": [max.x, max.y]}));
        Ok(json!({
            "path": command.path,
            "body": body,
            "unit": unit.symbol(),
            "units": unit.symbol(),
            "stationary": def.stationary,
            "reference_side": def.reference_side,
            "entities": drawing.entities.len(),
            "layers": layers,
            "bends": {"up": count(flat_dxf::BEND_UP), "down": count(flat_dxf::BEND_DOWN)},
            "bounds": bounds,
        }))
    }

    fn export_bend_table_command(
        &self,
        command: ExportBendTableCommand,
    ) -> Result<Value, ApiError> {
        use mitcad_model::sheet::bend_table::BendTableFormat;

        let path = std::path::Path::new(&command.path);
        let format = command.format.unwrap_or_else(|| {
            match path.extension().and_then(|extension| extension.to_str()) {
                Some(extension) if extension.eq_ignore_ascii_case("json") => BendTableFormat::Json,
                _ => BendTableFormat::Csv,
            }
        });
        let body = self.body_by_uid_or_name(&command.body)?;
        let (def, table) = self.bend_table(body, command.reference_side)?;
        let text = match format {
            BendTableFormat::Csv => table.csv(),
            BendTableFormat::Json => serde_json::to_string_pretty(&table)
                .map_err(|error| ApiError(format!("cannot encode the bend table: {error}")))?,
        };
        mitcad_model::file::write_atomically(path, text.as_bytes())
            .map_err(|error| ApiError(format!("cannot write {}: {error}", command.path)))?;
        Ok(json!({
            "path": command.path,
            "body": body,
            "format": format,
            "reference_side": def.reference_side,
            "bends": table.bends,
            "rows": table.rows.len(),
        }))
    }
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait ExchangeLocal<K: Kernel> {
    /// The `bed` of an export's result: the body and face on the bed, the
    /// transform after the design's placements (rows of the turn with the
    /// move last), the plate's centre, the bodies kept as assembled and
    /// the bed faces that cannot be used.
    fn on_bed_json(&self, on_bed: &OnBed) -> Value;

    /// The sketch `export_sketch` names: by its name (of a name it shares
    /// with other features, the sketch's, mitcad#1107) or its uid; an
    /// unknown uid is reported by the export.
    fn exported_sketch(&self, sketch: &str) -> Result<FeatureUid, ApiError>;

    /// `export_sketch` to an `.igs`/`.iges` file (mitcad#3540): the
    /// sketch's curves as wire geometry, in `units` (`mm`, `cm`, `m`, `in`
    /// or `ft`; the design's unit when it is one of those, else
    /// millimetres).
    fn export_sketch_iges_command(&self, command: &ExportSketchCommand) -> Result<Value, ApiError>;
}

impl<K: Kernel> ExchangeLocal<K> for Document<K> {
    fn exported_sketch(&self, sketch: &str) -> Result<FeatureUid, ApiError> {
        let is_sketch = |def: &FeatureDef| matches!(def, FeatureDef::Sketch(_));
        match self.feature_by_text(sketch, Some(&is_sketch))? {
            Some(entry) => Ok(entry.uid),
            None => sketch
                .trim()
                .parse::<FeatureUid>()
                .map_err(|_| ApiError(format!("no feature is named {sketch}"))),
        }
    }

    fn export_sketch_iges_command(&self, command: &ExportSketchCommand) -> Result<Value, ApiError> {
        let sketch = self.exported_sketch(&command.sketch)?;
        let named = command.units.is_some();
        let unit = iges_unit(dxf_unit(self, command.units.as_deref())?, named)?;
        let curves = self.export_sketch_iges(sketch, &command.path, unit, command.construction)?;
        Ok(json!({
            "path": command.path,
            "format": "iges",
            "curves": curves,
            "units": unit,
            "construction": command.construction,
            // IGES files of a sketch hold its curves only.
            "points": false,
        }))
    }

    fn on_bed_json(&self, on_bed: &OnBed) -> Value {
        let rows_of = |transform: Option<Transform>| {
            transform.map(|t| {
                let row = |r: usize| {
                    let [x, y, z] = t.linear[r];
                    [x, y, z, t.translation[r]]
                };
                [row(0), row(1), row(2)]
            })
        };
        let rows = rows_of(on_bed.transform);
        // The bed faces a piece kept as assembled could lie on, one per
        // placement (mitcad#857): the occurrence by uids, as `bed_face`
        // takes it, and by names.
        let choices_of = |choices: &[BedChoice]| -> Vec<Value> {
            choices
                .iter()
                .map(|choice| {
                    let path = choice.path.as_deref().unwrap_or(&[]);
                    let uids: Vec<String> = path.iter().map(ToString::to_string).collect();
                    json!({
                        "body": choice.body,
                        "name": self.body_name(choice.body),
                        "face": (!choice.face.is_empty()).then_some(&choice.face),
                        "occurrence": uids.join("/"),
                        "occurrence_name": self.assembly().path_name(path),
                    })
                })
                .collect()
        };
        // The occurrence of the placement whose face lies on the bed
        // (mitcad#1109): by uids, as `bed_face` takes it, and by names;
        // null without a face.
        let occurrence_of = |path: &Option<Vec<mitcad_model::ids::OccurrenceUid>>| {
            path.as_ref().map(|path| {
                let uids: Vec<String> = path.iter().map(ToString::to_string).collect();
                (uids.join("/"), self.assembly().path_name(path))
            })
        };
        // The file's other objects, each on the bed by itself (mitcad#856).
        let objects: Vec<Value> = on_bed
            .objects
            .iter()
            .map(|object| {
                let at = occurrence_of(&object.occurrence);
                json!({
                    "name": object.name,
                    "body": object.face.as_ref().map(|(uid, _)| *uid),
                    "face": object.face.as_ref().map(|(_, face)| face).filter(|face| !face.is_empty()),
                    "auto": object.auto,
                    "occurrence": at.as_ref().map(|(uids, _)| uids),
                    "occurrence_name": at.as_ref().map(|(_, name)| name),
                    "transform": rows_of(object.transform),
                    "kept": object.kept,
                    "choices": choices_of(&object.choices),
                })
            })
            .collect();
        let at = occurrence_of(&on_bed.occurrence);
        let problems: Vec<Value> = on_bed
            .problems
            .iter()
            .map(|(uid, why)| json!({"body": uid, "name": self.body_name(*uid), "reason": why}))
            .collect();
        // A body laid down by its print orientation's direction
        // (mitcad#2910) is named with a null `face`.
        json!({
            "body": on_bed.face.as_ref().map(|(uid, _)| *uid),
            "name": on_bed.face.as_ref().map(|(uid, _)| self.body_name(*uid)),
            "face": on_bed.face.as_ref().map(|(_, face)| face).filter(|face| !face.is_empty()),
            "auto": on_bed.auto,
            "occurrence": at.as_ref().map(|(uids, _)| uids),
            "occurrence_name": at.as_ref().map(|(_, name)| name),
            "transform": rows,
            "center": on_bed.settle.center,
            "drop": on_bed.settle.drop,
            "plate": on_bed.plate,
            "kept": on_bed.kept,
            "problems": problems,
            "objects": objects,
            "on_faces": on_bed.on_faces,
            "choices": choices_of(&on_bed.choices),
        })
    }
}

/// `export_flat_pattern_dxf` (mitcad#210): a body's Flat Pattern as a DXF
/// drawing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportFlatPatternCommand {
    /// Uid or name of the sheet-metal body.
    body: String,
    path: String,
    /// The drawing unit (`mm`, `in`, …); the design's when left out
    /// (mitcad#1408). `unit` is its older name.
    #[serde(default, alias = "unit")]
    units: Option<String>,
    /// `r2000` (default) or `r12`.
    #[serde(default)]
    version: Option<String>,
    /// Also the bends' tangent lines, on `BEND_TANGENT`.
    #[serde(default)]
    tangents: bool,
    /// Also the fold lines of a pattern laid flat by triangulation, on the
    /// bend layers (mitcad#2442).
    #[serde(default)]
    folds: bool,
    /// The side the drawing looks at; the Flat Pattern's when left out.
    #[serde(default)]
    reference_side: Option<mitcad_model::sheet::SheetReferenceSide>,
}

/// `export_bend_table` (mitcad#2241): manufacturing data for the same
/// developed sheet as a Flat Pattern drawing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportBendTableCommand {
    body: String,
    path: String,
    #[serde(default)]
    format: Option<mitcad_model::sheet::bend_table::BendTableFormat>,
    #[serde(default)]
    reference_side: Option<mitcad_model::sheet::SheetReferenceSide>,
}
