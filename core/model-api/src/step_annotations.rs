// SPDX-License-Identifier: MIT
//! The design's annotations in STEP AP242 files (mitcad#7236), both ways:
//! `export` with `annotations` gives each annotation of the design as a file
//! has it (`mitcad_model::exchange::ExportAnnotation`), its picture beside
//! its data, and says what of it is not in the file; `import_file` makes the
//! file's annotations the design's own, on the bodies it brought. See
//! `reference/import-export.md`, "Annotations in STEP files".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mitcad_vec3::scale;
use serde_json::{Value, json};

use super::ApiError;
use super::analysis::{MeasureCache, MeasuredPicks};
use super::annotation_pictures::{Beside, picture};
use super::annotations::{
    Units, frame_words, same_shown, stated_value, tolerance_text, value_text, whole_decimals,
};
use super::hole_callouts::CalloutSizes;
use super::measurements::{default_kind, values_of};
use super::prelude::*;
use mitcad_model::datum::Vec3;
use mitcad_model::exchange::{
    AnnotationGap, AnnotationsWritten, ExportAnnotation, ImportedAnnotation, ImportedAnnotations,
};
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::iso286::{FitCode, deviations};
use mitcad_model::kernel::Kernel;
use mitcad_model::step_annotations::{
    FileAnnotation, FileAnnotationKind, FileCondition, FileFrame, FileTolerance,
};
use mitcad_model::topo::FaceName;
use mitcad_model::{
    AUTO_COLOR, Annotation, AnnotationFormat, Characteristic, Document, GeometricTolerance,
    MaterialCondition, MeasureKind, MeasurePick, ModelError, Tolerance, datum_letter,
};

/// The design's annotations for a file, and those that are not for it.
#[derive(Debug, Default)]
pub(super) struct Gathered {
    pub(super) list: Vec<ExportAnnotation>,
    /// Not shown in the design, and not asked for.
    pub(super) hidden: Vec<String>,
    /// Broken, each with why.
    pub(super) broken: Vec<(String, String)>,
    /// On features after the timeline marker.
    pub(super) rolled_back: Vec<String>,
}

/// The document's length unit for values in words.
fn units_of<K: Kernel>(doc: &Document<K>) -> Units {
    let unit = doc.parameters().context().default_length_unit;
    Units::new(unit.symbol(), unit.millimetres())
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// `before` and `rest` with a space between; either may be empty.
fn joined(before: &str, rest: &str) -> String {
    match (before.trim(), rest.trim()) {
        ("", rest) => rest.to_owned(),
        (before, "") => before.to_owned(),
        (before, rest) => format!("{before} {rest}"),
    }
}

/// An angle's tolerance in the model is degrees, a file's radians here.
fn file_deviation(kind: MeasureKind, value: f64) -> f64 {
    if kind.is_angle() {
        value.to_radians()
    } else {
        value
    }
}

/// A deviation back from the file, without the rounding of the way there.
fn model_deviation(kind: MeasureKind, value: f64) -> f64 {
    let value = if kind.is_angle() {
        value.to_degrees()
    } else {
        value
    };
    (value * 1e9).round() / 1e9 + 0.0
}

// Export.

/// A dimension's tolerance as a file has it. `size` is the value it is of.
fn file_tolerance(kind: MeasureKind, tolerance: &Tolerance, size: f64) -> FileTolerance {
    match tolerance {
        Tolerance::Symmetric { value } => FileTolerance::Deviations {
            upper: file_deviation(kind, *value),
            lower: -file_deviation(kind, *value),
        },
        Tolerance::Deviations { upper, lower } => FileTolerance::Deviations {
            upper: file_deviation(kind, *upper),
            lower: file_deviation(kind, *lower),
        },
        Tolerance::Limits { upper, lower } => FileTolerance::Limits {
            upper: file_deviation(kind, *upper),
            lower: file_deviation(kind, *lower),
        },
        Tolerance::Fit { code, .. } => {
            let Ok(fit) = FitCode::parse(code) else {
                return FileTolerance::None; // `Annotation::check` keeps none such
            };
            // A radius' class is its diameter's, its deviations half.
            let radius = kind == MeasureKind::Radius;
            let (size, share) = if radius {
                (2.0 * size, 0.5)
            } else {
                (size, 1.0)
            };
            FileTolerance::Fit {
                hole: fit.hole(),
                deviations: fit
                    .deviations(size)
                    .ok()
                    .map(|(upper, lower)| (upper * share, lower * share)),
                variance: fit.letters,
                grade: fit.grade.to_string(),
            }
        }
    }
}

/// A dimension of the model as a file has it, `value` what its geometry
/// measures.
fn file_dimension(annotation: &Annotation, value: f64, units: Units) -> FileAnnotation {
    let kind = annotation.kind;
    let format = &annotation.format;
    let mut file = FileAnnotation::new(
        match kind {
            MeasureKind::Angle => FileAnnotationKind::Angle,
            MeasureKind::Radius => FileAnnotationKind::Radius,
            MeasureKind::Diameter => FileAnnotationKind::Diameter,
            _ => FileAnnotationKind::Distance,
        },
        &annotation.name,
    );
    if file.kind == FileAnnotationKind::Distance {
        kind.key().clone_into(&mut file.measure);
    }
    // A file's decimals are of millimetres.
    let millimetres = units.drawing().symbol == "mm" && format.length_display.is_none();
    file.decimals = format.decimals.filter(|_| millimetres && !kind.is_angle());
    let own_prefix = format
        .prefix
        .as_deref()
        .filter(|prefix| *prefix != kind.default_prefix())
        .unwrap_or_default();
    file.before = joined(&format.before, own_prefix);
    format.after.trim().clone_into(&mut file.text);
    file.value = stated_value(annotation, units).unwrap_or(value);
    let Some(replace) = &format.replace else {
        if let Some(tolerance) = &annotation.tolerance {
            file.tolerance = file_tolerance(kind, tolerance, value);
        }
        return file;
    };
    // Its own number is the value; other words stand in the value's place.
    if stated_value(annotation, units).is_none() {
        replace.trim().clone_into(&mut file.replace);
    }
    // Its tolerance is not shown beside its own words, unless they say it.
    if let Some(tolerance) = &annotation.tolerance {
        let words = tolerance_text(kind, format, tolerance, file.value, units);
        if let Some(rest) = file.text.strip_prefix(&words) {
            file.text = rest.trim().to_owned();
            file.tolerance = file_tolerance(kind, tolerance, file.value);
        }
    }
    file
}

fn file_condition(condition: MaterialCondition) -> FileCondition {
    match condition {
        MaterialCondition::M => FileCondition::Maximum,
        MaterialCondition::L => FileCondition::Least,
    }
}

fn file_frame(frame: &GeometricTolerance) -> FileFrame {
    FileFrame {
        characteristic: frame.characteristic.key().to_owned(),
        value: frame.value,
        diameter: frame.diameter,
        condition: frame.modifier.map(file_condition),
        datums: frame.datums.iter().map(|d| (d.clone(), None)).collect(),
    }
}

/// A part of a hole callout: what it is, and the hole's face it is of.
type CalloutPart = (FileAnnotation, FaceName);

/// A hole callout as the dimensions and the thread it states: what its
/// lines say, no more. The first has the callout's name.
fn callout_parts(name: &str, callout: &CalloutSizes) -> Vec<CalloutPart> {
    let hole = &callout.sizes.hole;
    let count = if callout.count > 1 {
        format!("{}x", callout.count)
    } else {
        String::new()
    };
    let named =
        |kind: FileAnnotationKind, what: &str| FileAnnotation::new(kind, &joined(name, what));
    let size = |kind: FileAnnotationKind, what: &str, value: f64| {
        let mut file = named(kind, what);
        file.value = value;
        if matches!(
            kind,
            FileAnnotationKind::Distance | FileAnnotationKind::Angle
        ) {
            what.clone_into(&mut file.measure);
        }
        file
    };
    let mut parts = Vec::new();
    // The drill's size and depth: the only ones of a plain hole; a tapped
    // hole's callout has them where its thread ends before the hole does.
    let drill = |parts: &mut Vec<CalloutPart>, what: &str, before: &str| {
        let mut diameter = size(FileAnnotationKind::Diameter, what, hole.diameter);
        before.clone_into(&mut diameter.before);
        // The diameter's own tolerance (mitcad#8219).
        if let Some(tolerance) = &callout.tolerance {
            diameter.tolerance = file_tolerance(MeasureKind::Diameter, tolerance, hole.diameter);
        }
        if hole.through {
            "THRU".clone_into(&mut diameter.text);
        }
        parts.push((diameter, callout.wall.clone()));
        if !hole.through {
            let depth = size(FileAnnotationKind::Distance, "depth", hole.depth);
            parts.push((depth, callout.wall.clone()));
        }
    };
    if let Some(thread) = &callout.sizes.thread {
        let mut note = named(FileAnnotationKind::Note, "");
        note.text = joined(&count, thread);
        let ends = callout
            .sizes
            .thread_depth
            .filter(|t| hole.through || (t - hole.depth).abs() > 1e-6);
        if ends.is_none() && hole.through {
            note.text.push_str(" THRU");
        }
        parts.push((note, callout.wall.clone()));
        let depth = match ends {
            Some(depth) => Some(depth),
            None if hole.through => None,
            None => Some(hole.depth),
        };
        if let Some(depth) = depth {
            let depth = size(FileAnnotationKind::Distance, "thread depth", depth);
            parts.push((depth, callout.wall.clone()));
        }
        if ends.is_some() {
            drill(&mut parts, "drill", "");
        }
    } else {
        drill(&mut parts, "", &count);
    }
    if let Some((diameter, depth)) = hole.counterbore {
        let face = &callout.counterbore;
        let across = size(FileAnnotationKind::Diameter, "counterbore", diameter);
        parts.push((across, face.clone()));
        let depth = size(FileAnnotationKind::Distance, "counterbore depth", depth);
        parts.push((depth, face.clone()));
    } else if let Some((diameter, angle)) = hole.countersink {
        let face = &callout.countersink;
        let across = size(FileAnnotationKind::Diameter, "countersink", diameter);
        parts.push((across, face.clone()));
        let angle = size(FileAnnotationKind::Angle, "countersink angle", angle);
        parts.push((angle, face.clone()));
    }
    parts
}

/// The names of each body's faces, each also without its piece's number.
#[derive(Default)]
struct BodyFaces(HashMap<BodyUid, HashSet<String>>);

impl BodyFaces {
    fn has<K: Kernel>(&mut self, doc: &Document<K>, body: BodyUid, face: &FaceName) -> bool {
        self.0
            .entry(body)
            .or_insert_with(|| {
                let faces = doc
                    .body_shape(body)
                    .and_then(|shape| doc.kernel().faces(shape).ok())
                    .unwrap_or_default();
                let mut names = HashSet::new();
                for name in faces.into_iter().flat_map(|f| f.names) {
                    if let Ok(mut whole) = name.parse::<FaceName>()
                        && !whole.split.is_empty()
                    {
                        whole.split.clear();
                        names.insert(whole.to_string());
                    }
                    names.insert(name);
                }
                names
            })
            .contains(&face.to_string())
    }
}

/// The parts of a hole callout with their picks; the callout's words as a
/// note where it is of no hole feature or a face it states a size of is not
/// on the body.
fn callout_pieces<K: Kernel>(
    doc: &Document<K>,
    annotation: &Annotation,
    lines: &[String],
    faces: &mut BodyFaces,
) -> Vec<(FileAnnotation, MeasurePick)> {
    let pick = &annotation.a;
    let parts = doc
        .hole_callout_sizes(pick)
        .map(|callout| callout_parts(&annotation.name, &callout));
    if let (Some(parts), Some(body)) = (parts, pick.body)
        && parts.iter().all(|(_, face)| faces.has(doc, body, face))
    {
        return parts
            .into_iter()
            .map(|(file, face)| {
                let on = MeasurePick {
                    body: Some(body),
                    face: Some(face),
                    occurrence: pick.occurrence.clone(),
                    ..MeasurePick::default()
                };
                (file, on)
            })
            .collect();
    }
    // Another round face or edge: its diameter, all its words say.
    if let [line] = lines
        && line.starts_with('Ø')
        && let Ok(picks) = doc.measure_picks(pick, None)
        && let Some(found) = values_of(&picks)
            .into_iter()
            .find(|f| f.kind == MeasureKind::Diameter)
    {
        let mut file = FileAnnotation::new(FileAnnotationKind::Diameter, &annotation.name);
        file.value = found.value;
        return vec![(file, pick.clone())];
    }
    let mut note = FileAnnotation::new(FileAnnotationKind::Note, &annotation.name);
    note.text = lines.join("\n");
    vec![(note, pick.clone())]
}

/// The design's annotations as a STEP AP242 file has them: the shown ones
/// at the marker, with `hidden` the others too.
pub(super) fn gathered<K: Kernel>(doc: &Document<K>, hidden: bool) -> Gathered {
    let mut out = Gathered::default();
    if doc.annotations().is_empty() {
        return out;
    }
    let units = units_of(doc);
    let laid = doc.annotations_json(hidden);
    let laid: Vec<&Value> = laid.as_array().into_iter().flatten().collect();
    let annotations = doc.annotations();
    let by_name: HashMap<&str, usize> = annotations
        .iter()
        .enumerate()
        .map(|(i, a)| (a.name.as_str(), i))
        .collect();
    // The dimension each frame stands under, and the frames under each.
    let under: Vec<Option<usize>> = annotations
        .iter()
        .map(|a| by_name.get(a.on.as_deref()?).copied())
        .collect();
    let mut frames: BTreeMap<usize, Vec<Vec<String>>> = BTreeMap::new();
    for (i, on) in under.iter().enumerate() {
        if let Some(on) = on
            && (hidden || annotations[i].visible)
        {
            let cells = laid.get(i).map(|v| strings(&v["label"]["frame"]));
            frames
                .entry(*on)
                .or_default()
                .push(cells.unwrap_or_default());
        }
    }
    let mut faces = BodyFaces::default();
    // Where each annotation's first entry is in the list.
    let mut first: Vec<Option<usize>> = vec![None; annotations.len()];
    // The dimensions before the frames under them.
    let order = (0..annotations.len())
        .filter(|i| under[*i].is_none())
        .chain((0..annotations.len()).filter(|i| under[*i].is_some()));
    for i in order {
        let (annotation, Some(value)) = (&annotations[i], laid.get(i)) else {
            continue;
        };
        let name = &annotation.name;
        // A frame under a hidden dimension is not drawn either.
        let shown = annotation.visible && under[i].is_none_or(|on| annotations[on].visible);
        if !hidden && !shown {
            out.hidden.push(name.clone());
            continue;
        }
        if let Some(error) = value["error"].as_str() {
            if value["rolled_back"].as_bool() == Some(true) {
                out.rolled_back.push(name.clone());
            } else {
                out.broken.push((name.clone(), error.to_owned()));
            }
            continue;
        }
        let lines = strings(&value["label"]["lines"]);
        let mut pieces = match annotation.kind {
            MeasureKind::Datum => {
                let mut file = FileAnnotation::new(FileAnnotationKind::Datum, name);
                file.letter = annotation.letter.clone().unwrap_or_default();
                vec![(file, annotation.a.clone())]
            }
            MeasureKind::Frame => {
                let mut file = FileAnnotation::new(FileAnnotationKind::Frame, name);
                file.frame = annotation.frame.as_ref().map(file_frame);
                file.on = under[i].and_then(|on| first[on]);
                // Of its dimension's feature: its own pick may be stale.
                let of = under[i].map_or(&annotation.a, |on| &annotations[on].a);
                vec![(file, of.clone())]
            }
            MeasureKind::Note | MeasureKind::Material | MeasureKind::ProcessNote => {
                let mut file = FileAnnotation::new(FileAnnotationKind::Note, name);
                file.text = lines.join("\n");
                vec![(file, annotation.a.clone())]
            }
            MeasureKind::HoleCallout => callout_pieces(doc, annotation, &lines, &mut faces),
            _ => {
                let measured = value["value"].as_f64().unwrap_or_default();
                vec![(
                    file_dimension(annotation, measured, units),
                    annotation.a.clone(),
                )]
            }
        };
        // The picture is the annotation's, whatever its data is.
        let beside = Beside {
            over: under[i]
                .and_then(|on| laid.get(on))
                .map(|on| {
                    let lines = strings(&on["label"]["lines"]);
                    if lines.is_empty() {
                        on["label"]["text"]
                            .as_str()
                            .map(|text| vec![text.to_owned()])
                            .unwrap_or_default()
                    } else {
                        lines
                    }
                })
                .unwrap_or_default(),
            under: frames.remove(&i).unwrap_or_default(),
        };
        pieces[0].0.picture = picture(value, &beside).unwrap_or_default();
        first[i] = Some(out.list.len());
        out.list
            .extend(pieces.into_iter().map(|(file, a)| ExportAnnotation {
                source: name.clone(),
                file,
                a,
                b: annotation.b.clone(),
            }));
    }
    out
}

/// A gap's key in the export's answer.
fn gap_key(gap: AnnotationGap) -> &'static str {
    match gap {
        AnnotationGap::NotExported => "not_exported",
        AnnotationGap::Construction => "construction",
        AnnotationGap::TwoComponents => "two_components",
        AnnotationGap::PickNotWritten => "pick_not_written",
        AnnotationGap::DatumMissing => "datum_missing",
        AnnotationGap::KindUnknown => "kind_unknown",
    }
}

/// Why an annotation is not in the file as data, for a person; one whole
/// message for each case.
fn gap_text(name: &str, gap: AnnotationGap, picture: bool) -> String {
    match (gap, picture) {
        (AnnotationGap::NotExported, _) => {
            format!("{name}: left out, as it is about a body that is not in the file")
        }
        (AnnotationGap::Construction, true) => format!(
            "{name}: in the file as a picture only, as it is about a plane, an axis or a sketch, \
             which the file does not have"
        ),
        (AnnotationGap::Construction, false) => format!(
            "{name}: left out, as it is about a plane, an axis or a sketch, which the file does \
             not have"
        ),
        (AnnotationGap::TwoComponents, true) => format!(
            "{name}: in the file as a picture only, as it is about two components, and a file has \
             annotations as data within one component"
        ),
        (AnnotationGap::TwoComponents, false) => format!(
            "{name}: left out, as it is about two components, and a file has annotations as data \
             within one component"
        ),
        (AnnotationGap::PickNotWritten, true) => format!(
            "{name}: in the file as a picture only, as a face, an edge or a point it is about is \
             not in the file on its own"
        ),
        (AnnotationGap::PickNotWritten, false) => format!(
            "{name}: left out, as a face, an edge or a point it is about is not in the file on \
             its own"
        ),
        (AnnotationGap::DatumMissing, true) => format!(
            "{name}: in the file as a picture only, as it refers to a datum that no label of the \
             same component gives"
        ),
        (AnnotationGap::DatumMissing, false) => format!(
            "{name}: left out, as it refers to a datum that no label of the same component gives"
        ),
        (AnnotationGap::KindUnknown, true) => format!(
            "{name}: in the file as a picture only, as the file format has no place for its kind"
        ),
        (AnnotationGap::KindUnknown, false) => {
            format!("{name}: left out, as the file format has no place for its kind")
        }
    }
}

/// What a STEP file of a schema without annotations says of the design's
/// shown ones; none where it has none.
pub(super) fn left_by_schema<K: Kernel>(doc: &Document<K>) -> Option<String> {
    match doc.annotations().iter().filter(|a| a.visible).count() {
        0 => None,
        1 => Some(
            "an annotation is not in the file: AP214 has no place for annotations, AP242 has"
                .to_owned(),
        ),
        plural_count => Some(format!(
            "{plural_count} annotations are not in the file: AP214 has no place for annotations, \
             AP242 has"
        )),
    }
}

/// What the export's answer says of the annotations (`annotations`), with
/// what a person should know of them after `warnings`.
pub(super) fn written_json(
    gathered: &Gathered,
    written: &AnnotationsWritten,
    warnings: &mut Vec<String>,
) -> Option<Value> {
    if written.written.is_empty()
        && written.gaps.is_empty()
        && gathered.hidden.is_empty()
        && gathered.broken.is_empty()
        && gathered.rolled_back.is_empty()
    {
        return None; // the design has none
    }
    let of_gap = |only: bool| {
        written
            .gaps
            .iter()
            .filter(move |(_, gap, _)| (*gap == AnnotationGap::NotExported) == only)
    };
    let not_exported: Vec<&String> = of_gap(true).map(|(name, ..)| name).collect();
    match not_exported.len() {
        0 => {}
        1 => warnings.push(
            "an annotation is left out: it is about a body that is not in the file".to_owned(),
        ),
        plural_count => warnings.push(format!(
            "{plural_count} annotations are left out: they are about bodies that are not in the \
             file"
        )),
    }
    match gathered.hidden.len() {
        0 => {}
        1 => warnings.push("an annotation is left out: it is hidden in the design".to_owned()),
        plural_count => warnings.push(format!(
            "{plural_count} annotations are left out: they are hidden in the design"
        )),
    }
    match gathered.rolled_back.len() {
        0 => {}
        1 => warnings.push(
            "an annotation is left out: it is on a feature after the timeline marker".to_owned(),
        ),
        plural_count => warnings.push(format!(
            "{plural_count} annotations are left out: they are on features after the timeline \
             marker"
        )),
    }
    for (name, _) in &gathered.broken {
        warnings.push(format!("{name}: left out, as it is broken in the design"));
    }
    for (name, gap, picture) in of_gap(false) {
        warnings.push(gap_text(name, *gap, *picture));
    }
    Some(json!({
        "written": written.written.len(),
        "names": written.written,
        "hidden": gathered.hidden,
        "rolled_back": gathered.rolled_back,
        "broken": gathered.broken.iter()
            .map(|(name, reason)| json!({"name": name, "reason": reason}))
            .collect::<Vec<_>>(),
        "not_exported": not_exported,
        "not_data": of_gap(false)
            .map(|(name, gap, picture)| {
                json!({"name": name, "reason": gap_key(*gap), "picture": picture,
                       "text": gap_text(name, *gap, *picture)})
            })
            .collect::<Vec<_>>(),
    }))
}

// Import.

/// The names annotations take, each once in the design.
struct Names {
    taken: BTreeSet<String>,
    /// The last number given after each stem.
    last: HashMap<String, usize>,
}

impl Names {
    fn numbered(&mut self, stem: &str, between: &str) -> String {
        let last = self.last.entry(format!("{stem}{between}")).or_default();
        loop {
            *last += 1;
            let name = format!("{stem}{between}{last}");
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }

    /// The file's name where it is free, else its number counted on
    /// (`Distance1` as `Distance2`); one of the kind's without a name.
    fn free(&mut self, given: &str, kind: MeasureKind) -> String {
        let given = given.trim();
        if given.is_empty() {
            return self.numbered(kind.name_stem(), "");
        }
        if self.taken.insert(given.to_owned()) {
            return given.to_owned();
        }
        let stem = given.trim_end_matches(|c: char| c.is_ascii_digit());
        if stem.is_empty() || stem.len() == given.len() {
            self.numbered(given, " ")
        } else {
            self.numbered(stem, "")
        }
    }
}

/// The letters of a file's datums in the design: each its own, or the next
/// free one where the design has it.
struct Letters {
    /// The design's and those given.
    used: Vec<String>,
    /// By part, the body of the label and the file's letter.
    labels: Vec<(usize, Option<BodyUid>, String, String)>,
    /// Those that frames refer to and no label has, by part and letter.
    unlabelled: BTreeMap<(usize, String), String>,
}

impl Letters {
    fn new_letter<K: Kernel>(&mut self, doc: &Document<K>, letter: &str) -> Result<String, String> {
        let given = datum_letter(letter)?;
        let letter = if self.used.contains(&given) {
            doc.next_datum_letter_besides(&self.used)?
        } else {
            given
        };
        self.used.push(letter.clone());
        Ok(letter)
    }

    /// The design's letter of a datum a frame of `part` on `body` refers to.
    fn referred<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        part: usize,
        body: Option<BodyUid>,
        letter: &str,
    ) -> Result<String, String> {
        let of = |same_body: bool| {
            self.labels
                .iter()
                .find(|(p, b, file, _)| *p == part && file == letter && (!same_body || *b == body))
                .map(|(.., own)| own.clone())
        };
        if let Some(own) = of(true).or_else(|| of(false)) {
            return Ok(own);
        }
        let key = (part, letter.to_owned());
        if let Some(own) = self.unlabelled.get(&key) {
            return Ok(own.clone());
        }
        let own = self.new_letter(doc, letter)?;
        self.unlabelled.insert(key, own.clone());
        Ok(own)
    }
}

/// What the import says of the annotations.
#[derive(Default)]
struct Remarks {
    list: Vec<(String, String)>,
    /// How many are on a component placed more than once.
    first_place: usize,
    as_notes: usize,
    disagree: usize,
    left_out: usize,
}

impl Remarks {
    fn say(&mut self, name: &str, text: impl Into<String>) {
        self.list.push((name.to_owned(), text.into()));
    }
}

/// A file's annotations as they become the design's.
struct Incoming<'a, K: Kernel> {
    doc: &'a Document<K>,
    units: Units,
    names: Names,
    letters: Letters,
    remarks: Remarks,
    made: Vec<Annotation>,
}

fn model_condition(condition: FileCondition) -> MaterialCondition {
    match condition {
        FileCondition::Maximum => MaterialCondition::M,
        FileCondition::Least => MaterialCondition::L,
    }
}

/// The decimals a file's value is compared at where it gives none.
const COMPARED: u8 = 3;

impl<K: Kernel> Incoming<'_, K> {
    /// The first of a side's picks that is in the design, at the place its
    /// component has first there.
    fn placed(&mut self, picks: &[MeasurePick]) -> Option<(MeasurePick, bool)> {
        let mut pick = picks.first()?.clone();
        let body = pick.body?;
        self.doc.body_shape(body)?;
        let component = self.doc.body_component(body)?;
        if component == ComponentUid::ROOT {
            pick.occurrence = None;
            return Some((pick, false));
        }
        let paths = self.doc.assembly().paths_to(component);
        let several = paths.len() > 1;
        pick.occurrence = Some(OccurrencePath(paths.into_iter().next()?));
        Some((pick, several))
    }

    fn measured(&self, a: &MeasurePick, b: Option<&MeasurePick>) -> Result<MeasuredPicks, String> {
        self.doc.measure_picks(a, b).map_err(|e| e.0)
    }

    /// The format a file's value is written with: its decimals are of
    /// millimetres.
    fn format_of(&self, file: &FileAnnotation) -> AnnotationFormat {
        AnnotationFormat {
            decimals: file
                .decimals
                .filter(|_| self.units.drawing().symbol == "mm"),
            before: file.before.clone(),
            after: file.text.clone(),
            ..AnnotationFormat::default()
        }
    }

    /// A tolerance of the file, or why the model has none such.
    fn tolerance(&self, kind: MeasureKind, file: &FileAnnotation) -> Result<Option<Tolerance>, ()> {
        let own = |v: f64| model_deviation(kind, v);
        let deviations_of = |upper: f64, lower: f64| {
            let (upper, lower) = (own(upper), own(lower));
            if upper > 0.0 && upper + lower == 0.0 {
                Ok(Some(Tolerance::Symmetric { value: upper }))
            } else if upper > lower {
                Ok(Some(Tolerance::Deviations { upper, lower }))
            } else {
                Err(())
            }
        };
        match &file.tolerance {
            FileTolerance::None => Ok(None),
            FileTolerance::Deviations { upper, lower } => deviations_of(*upper, *lower),
            FileTolerance::Limits { upper, lower } => {
                let (upper, lower) = (own(*upper), own(*lower));
                if upper > lower {
                    Ok(Some(Tolerance::Limits { upper, lower }))
                } else {
                    Err(())
                }
            }
            FileTolerance::Fit {
                variance,
                grade,
                deviations: given,
                ..
            } => {
                let code = format!(
                    "{}{}",
                    variance.trim(),
                    grade.trim().trim_start_matches("IT")
                );
                if !kind.is_length() || FitCode::parse(&code).is_err() {
                    return Err(());
                }
                // The file's own sizes, where they are not the class's.
                let radius = kind == MeasureKind::Radius;
                let share = if radius { 0.5 } else { 1.0 };
                let same = given.is_none_or(|(upper, lower)| {
                    deviations(&code, file.value / share).is_ok_and(|(u, l)| {
                        (u * share - upper).abs() <= 6e-4 && (l * share - lower).abs() <= 6e-4
                    })
                });
                if same {
                    Ok(Some(Tolerance::Fit {
                        code,
                        deviations: false,
                    }))
                } else {
                    Err(())
                }
            }
        }
    }

    /// A tolerance's words where the model has none such: a class with the
    /// sizes the file gives, two equal deviations.
    fn tolerance_words(&self, kind: MeasureKind, file: &FileAnnotation) -> String {
        let pair = |upper: f64, lower: f64| {
            let words = |v: f64| {
                let v = model_deviation(kind, v);
                let sign = if v < 0.0 { "" } else { "+" };
                let unit = if kind.is_angle() { "°" } else { " mm" };
                format!("{sign}{v}{unit}")
            };
            format!("{}/{}", words(upper), words(lower))
        };
        match &file.tolerance {
            FileTolerance::None => String::new(),
            FileTolerance::Deviations { upper, lower } | FileTolerance::Limits { upper, lower } => {
                pair(*upper, *lower)
            }
            FileTolerance::Fit {
                variance,
                grade,
                deviations,
                ..
            } => {
                let code = format!("{variance}{grade}");
                match deviations {
                    Some((upper, lower)) => format!("{code} ({})", pair(*upper, *lower)),
                    None => code,
                }
            }
        }
    }

    /// A dimension's value and tolerance in words, as the design writes
    /// them, with what the file says beside it.
    fn dimension_words(&self, file: &FileAnnotation, kind: MeasureKind) -> String {
        let format = self.format_of(file);
        let mut words = if file.replace.trim().is_empty() {
            match self.tolerance(kind, file) {
                Ok(tolerance) => {
                    let format = AnnotationFormat {
                        before: String::new(),
                        after: String::new(),
                        ..format
                    };
                    value_text(kind, &format, tolerance.as_ref(), file.value, self.units)
                        .0
                        .text
                }
                Err(()) => {
                    let plain = AnnotationFormat {
                        before: String::new(),
                        after: String::new(),
                        ..format
                    };
                    let value = value_text(kind, &plain, None, file.value, self.units)
                        .0
                        .text;
                    joined(&value, &self.tolerance_words(kind, file))
                }
            }
        } else {
            file.replace.trim().to_owned()
        };
        words = joined(&joined(&file.before, &words), &file.text);
        // What size it is of, where it is no kind of the design's.
        let mut letters = file.measure.trim().chars();
        match letters.next() {
            Some(initial) if file.b.is_empty() => {
                format!("{}{} {words}", initial.to_uppercase(), letters.as_str())
            }
            _ => words,
        }
    }

    /// A feature control frame in words, with what the design's have no
    /// place for.
    fn frame_words(&self, file: &FileAnnotation) -> String {
        let Some(frame) = &file.frame else {
            return file.text.clone();
        };
        let own = characteristic_of(&frame.characteristic).map(|characteristic| {
            let frame = GeometricTolerance {
                characteristic,
                value: frame.value,
                diameter: frame.diameter,
                modifier: frame.condition.map(model_condition),
                datums: Vec::new(),
            };
            frame_words(&frame, self.units, &[]).1
        });
        let mut words = own.unwrap_or_else(|| frame.characteristic.clone());
        for (letter, condition) in &frame.datums {
            words.push_str(" | ");
            words.push_str(letter);
            if let Some(condition) = condition {
                words.push(' ');
                words.push_str(model_condition(*condition).symbol());
            }
        }
        if file.text.trim().is_empty() {
            words
        } else {
            format!("{words}\n{}", file.text.trim())
        }
    }

    /// An annotation as a note with its words, on the first pick.
    fn note(&mut self, given: &str, text: String, a: &MeasurePick) -> Result<String, String> {
        let mut note = Annotation::new("", MeasureKind::Note, AUTO_COLOR, a.clone());
        note.text = Some(text);
        self.leader(note, given)
    }

    /// Adds an annotation on a leader where it has a point to stand at: its
    /// feature's own, else the middle of what is picked.
    fn leader(&mut self, mut annotation: Annotation, given: &str) -> Result<String, String> {
        let picks = self.measured(&annotation.a, None)?;
        if self.doc.leader_stands(&annotation, &picks).is_err() {
            let corners = if picks.outlines[0].is_empty() {
                &picks.extent
            } else {
                &picks.outlines[0]
            };
            if !corners.is_empty() {
                let middle = scale(
                    corners.iter().fold([0.0; 3], |sum: Vec3, p| {
                        std::array::from_fn(|i| sum[i] + p[i])
                    }),
                    1.0 / corners.len() as f64,
                );
                let place = self.doc.pick_transform(&annotation.a).map_err(|e| e.0)?;
                annotation.at = Some(mitcad_model::assembly::inverse(&place).apply_point(middle));
            }
            self.doc.leader_stands(&annotation, &picks)?;
        }
        self.keep(annotation, given)
    }

    /// Names the annotation and keeps it, if the design can.
    fn keep(&mut self, mut annotation: Annotation, given: &str) -> Result<String, String> {
        // Checked before its name is taken.
        let kind = annotation.kind;
        "?".clone_into(&mut annotation.name);
        annotation
            .check()
            .map_err(|e| e.trim_start_matches("?: ").to_owned())?;
        annotation.name = self.names.free(given, kind);
        let name = annotation.name.clone();
        self.made.push(annotation);
        Ok(name)
    }

    /// The value the picks give that a file's dimension is, with its kind.
    fn found(&self, file: &FileAnnotation, picks: &MeasuredPicks) -> Option<(MeasureKind, f64)> {
        let found = values_of(picks);
        let of = |kind: MeasureKind| {
            found
                .iter()
                .find(|f| f.kind == kind)
                .map(|f| (f.kind, f.value))
        };
        match file.kind {
            FileAnnotationKind::Angle => of(MeasureKind::Angle),
            FileAnnotationKind::Radius => of(MeasureKind::Radius),
            FileAnnotationKind::Diameter => of(MeasureKind::Diameter),
            _ => {
                // The measure the file names in the design's words, else the
                // one the picks show first, else another length of theirs
                // that is the file's.
                let named = MeasureKind::ALL
                    .into_iter()
                    .filter(|kind| kind.is_length() && !kind.single())
                    .find(|kind| kind.key() == file.measure)
                    .and_then(of);
                if named.is_some() {
                    return named;
                }
                let usual = default_kind(picks, &found)
                    .filter(|kind| kind.is_length() && !kind.single())
                    .and_then(of)
                    .or_else(|| of(MeasureKind::Distance))?;
                if self.agrees(file, usual.0, usual.1) {
                    return Some(usual);
                }
                found
                    .iter()
                    .filter(|f| f.kind.is_length() && !f.kind.single())
                    .find(|f| self.agrees(file, f.kind, f.value))
                    .map(|f| (f.kind, f.value))
                    .or(Some(usual))
            }
        }
    }

    /// Whether the geometry measures what the file gives: the same number
    /// at the file's decimals, or a size within its two limits where it
    /// gives no other value.
    fn agrees(&self, file: &FileAnnotation, kind: MeasureKind, measured: f64) -> bool {
        if !file.nominal
            && let FileTolerance::Limits { upper, lower } = file.tolerance
        {
            const EDGE: f64 = 1e-6;
            return measured >= file.value + lower - EDGE && measured <= file.value + upper + EDGE;
        }
        let decimals = self.format_of(file).decimals.unwrap_or(COMPARED);
        same_shown(kind, file.value, measured, decimals, self.units)
    }

    fn dimension(
        &mut self,
        file: &FileAnnotation,
        a: &MeasurePick,
        b: Option<&MeasurePick>,
    ) -> Result<String, String> {
        // The kind its words are written as, whether or not it stays one.
        let plain = match file.kind {
            FileAnnotationKind::Angle => MeasureKind::Angle,
            FileAnnotationKind::Radius => MeasureKind::Radius,
            FileAnnotationKind::Diameter => MeasureKind::Diameter,
            _ => MeasureKind::Distance,
        };
        let between = !plain.single();
        let found = if between && b.is_none() {
            None
        } else {
            let picks = self.measured(a, b)?;
            self.found(file, &picks)
        };
        let Some((kind, measured)) = found else {
            let words = self.dimension_words(file, plain);
            let name = self.note(&file.name, words, a)?;
            self.remarks.as_notes += 1;
            self.remarks.say(
                &name,
                "came in as a note: the design has no such dimension of this geometry",
            );
            return Ok(name);
        };
        let mut annotation = Annotation::new("", kind, AUTO_COLOR, a.clone());
        annotation.b = b.filter(|_| between).cloned();
        annotation.format = self.format_of(file);
        let agrees = self.agrees(file, kind, measured);
        let in_words = !file.replace.trim().is_empty();
        let mut lost_tolerance = String::new();
        match self.tolerance(kind, file) {
            Ok(tolerance) => annotation.tolerance = tolerance,
            Err(()) => lost_tolerance = self.tolerance_words(kind, file),
        }
        // The two sizes stay the file's: the design counts them from what it
        // measures.
        if (agrees || !file.nominal)
            && !in_words
            && let Some(Tolerance::Limits { upper, lower }) = &mut annotation.tolerance
        {
            let off = model_deviation(kind, file.value - measured);
            *upper = (*upper + off) + 0.0;
            *lower = (*lower + off) + 0.0;
        }
        if in_words || (!agrees && file.nominal) {
            // Its own number, and its tolerance in words after it: nothing
            // of the file's is corrected.
            let bare = AnnotationFormat {
                before: String::new(),
                after: String::new(),
                ..annotation.format.clone()
            };
            annotation.format.replace = Some(if in_words {
                file.replace.trim().to_owned()
            } else {
                let whole = AnnotationFormat {
                    decimals: Some(whole_decimals(kind, file.value, bare.decimals, self.units)),
                    ..bare.clone()
                };
                value_text(kind, &whole, None, file.value, self.units)
                    .0
                    .text
            });
            if let Some(tolerance) = &annotation.tolerance {
                // Of the number as it is written, as an export reads it.
                let value = stated_value(&annotation, self.units)
                    .filter(|_| !in_words)
                    .unwrap_or(measured);
                let words = tolerance_text(kind, &bare, tolerance, value, self.units);
                annotation.format.after = joined(&words, &annotation.format.after);
            }
        }
        if !lost_tolerance.is_empty() {
            annotation.format.after = joined(&lost_tolerance, &annotation.format.after);
        }
        let name = self.keep(annotation, &file.name)?;
        if !lost_tolerance.is_empty() {
            self.remarks.say(
                &name,
                "its tolerance came in as words: the design has no such tolerance",
            );
        }
        if !agrees {
            self.remarks.disagree += 1;
            let words = |value: f64| {
                let format = AnnotationFormat {
                    decimals: self.format_of(file).decimals,
                    ..AnnotationFormat::default()
                };
                value_text(kind, &format, None, value, self.units).0.text
            };
            let measured = words(measured);
            let text = if file.nominal {
                let given = words(file.value);
                format!("the file gives {given}, the geometry measures {measured}")
            } else {
                format!("the geometry measures {measured}, outside the limits the file gives")
            };
            self.remarks.say(&name, text);
        }
        Ok(name)
    }

    fn datum(
        &mut self,
        part: usize,
        file: &FileAnnotation,
        a: &MeasurePick,
    ) -> Result<String, String> {
        let picks = self.measured(a, None)?;
        let mut label = Annotation::new("", MeasureKind::Datum, AUTO_COLOR, a.clone());
        label.letter = Some("A".to_owned());
        let stands = self.doc.leader_stands(&label, &picks);
        let letter = match stands {
            Ok(()) => self.letters.new_letter(self.doc, &file.letter),
            Err(why) => Err(why),
        };
        let letter = match letter {
            Ok(letter) => letter,
            Err(_) => {
                let name = self.note(&file.name, format!("Datum {}", file.letter), a)?;
                self.remarks.as_notes += 1;
                self.remarks.say(
                    &name,
                    "came in as a note: the design has no such datum label",
                );
                return Ok(name);
            }
        };
        self.letters
            .labels
            .push((part, a.body, file.letter.clone(), letter.clone()));
        let given = if letter == file.letter && !file.name.trim().is_empty() {
            file.name.clone()
        } else {
            format!("Datum{letter}")
        };
        label.letter = Some(letter.clone());
        let name = self.leader(label, &given)?;
        if letter != file.letter {
            self.remarks.say(
                &name,
                format!(
                    "datum {} of the file is {letter} here: the design has a datum {}",
                    file.letter, file.letter
                ),
            );
        }
        Ok(name)
    }

    fn frame(
        &mut self,
        part: usize,
        file: &FileAnnotation,
        a: &MeasurePick,
        on: Option<String>,
    ) -> Result<String, String> {
        if let Some(own) = self.own_frame(part, file, a) {
            let mut annotation = Annotation::new("", MeasureKind::Frame, AUTO_COLOR, a.clone());
            annotation.frame = Some(own);
            annotation.on = on;
            let made = if annotation.on.is_some() {
                self.keep(annotation, &file.name)
            } else {
                self.leader(annotation, &file.name)
            };
            if made.is_ok() {
                return made;
            }
        }
        let words = self.frame_words(file);
        let name = self.note(&file.name, words, a)?;
        self.remarks.as_notes += 1;
        self.remarks.say(
            &name,
            "came in as a note: the design has no feature control frame that says all of it",
        );
        Ok(name)
    }

    /// The file's frame as one of the design's; none where it says what
    /// those cannot.
    fn own_frame(
        &mut self,
        part: usize,
        file: &FileAnnotation,
        a: &MeasurePick,
    ) -> Option<GeometricTolerance> {
        let frame = file.frame.as_ref()?;
        if !file.text.trim().is_empty()
            || frame
                .datums
                .iter()
                .any(|(_, condition)| condition.is_some())
        {
            return None;
        }
        let mut own = GeometricTolerance {
            characteristic: characteristic_of(&frame.characteristic)?,
            value: model_deviation(MeasureKind::Distance, frame.value),
            diameter: frame.diameter,
            modifier: frame.condition.map(model_condition),
            datums: frame
                .datums
                .iter()
                .map(|(letter, _)| letter.clone())
                .collect(),
        };
        // Checked with the file's letters, before any new one is taken.
        let mut probe = Annotation::new("?", MeasureKind::Frame, AUTO_COLOR, a.clone());
        probe.frame = Some(own.clone());
        probe.check().ok()?;
        for letter in &mut own.datums {
            *letter = self.letters.referred(self.doc, part, a.body, letter).ok()?;
        }
        Some(own)
    }

    fn one(
        &mut self,
        of: &ImportedAnnotation,
        on: Option<String>,
    ) -> Result<(String, bool), String> {
        const GONE: &str = "the body it is on did not come in";
        let file = &of.file;
        let Some((a, several)) = self.placed(&of.a) else {
            return Err(GONE.to_owned());
        };
        let b = self.placed(&of.b);
        if b.is_none() && !file.b.is_empty() {
            return Err(GONE.to_owned());
        }
        let b = b.map(|(b, _)| b);
        let name = match file.kind {
            FileAnnotationKind::Datum => self.datum(of.part, file, &a)?,
            FileAnnotationKind::Frame => self.frame(of.part, file, &a, on)?,
            FileAnnotationKind::Note => self.note(&file.name, file.text.clone(), &a)?,
            _ => self.dimension(file, &a, b.as_ref())?,
        };
        if of.a.len() > 1 || of.b.len() > 1 {
            self.remarks.say(
                &name,
                "it is about several faces or edges in the file, and points at the first here",
            );
        }
        Ok((name, several))
    }
}

fn characteristic_of(key: &str) -> Option<Characteristic> {
    Characteristic::ALL.into_iter().find(|c| c.key() == key)
}

/// Puts the annotations of a file on what the import made of it, one undo
/// step `label` for the caller to join to the import's, and tells what
/// became of them; none for a file without any.
pub(super) fn add_imported<K: Kernel>(
    doc: &mut Document<K>,
    imported: &ImportedAnnotations,
    label: &str,
) -> Result<Option<Value>, ApiError> {
    let ImportedAnnotations {
        annotations,
        pictures_only,
        left_out,
    } = imported;
    if annotations.is_empty() && *pictures_only == 0 && left_out.is_empty() {
        return Ok(None);
    }
    doc.side_cache::<MeasureCache>()
        .hold(2 * (doc.annotations().len() + annotations.len()));
    let monitor = doc.monitor().cloned();
    let mut incoming = Incoming {
        doc,
        units: units_of(doc),
        names: Names {
            taken: doc.annotations().iter().map(|a| a.name.clone()).collect(),
            last: HashMap::new(),
        },
        letters: Letters {
            used: doc.all_datum_letters(),
            labels: Vec::new(),
            unlabelled: BTreeMap::new(),
        },
        remarks: Remarks::default(),
        made: Vec::with_capacity(annotations.len()),
    };
    // Where each one of a part is in the list, for the frames under them.
    let mut nth: HashMap<usize, usize> = HashMap::new();
    let within: HashMap<(usize, usize), usize> = annotations
        .iter()
        .enumerate()
        .map(|(i, one)| {
            let n = nth.entry(one.part).or_default();
            *n += 1;
            ((one.part, *n - 1), i)
        })
        .collect();
    // The datums first, whose letters the frames refer to, and the frames
    // last, which stand under dimensions.
    let turn = |kind: FileAnnotationKind| match kind {
        FileAnnotationKind::Datum => 0,
        FileAnnotationKind::Frame => 2,
        _ => 1,
    };
    let mut order: Vec<usize> = (0..annotations.len()).collect();
    order.sort_by_key(|i| turn(annotations[*i].file.kind));
    // The names of those a frame can stand under.
    let mut names: Vec<Option<String>> = vec![None; annotations.len()];
    let mut added: Vec<usize> = Vec::new();
    for (done, i) in order.into_iter().enumerate() {
        if let Some(monitor) = &monitor {
            monitor
                .enter(done, annotations.len())
                .map_err(|_| ApiError::from(ModelError::Cancelled))?;
        }
        let one = &annotations[i];
        let on = one
            .file
            .on
            .and_then(|on| within.get(&(one.part, on)))
            .and_then(|on| names[*on].clone());
        match incoming.one(one, on) {
            Ok((name, several)) => {
                incoming.remarks.first_place += usize::from(several);
                let takes_frame = incoming.made.last().is_some_and(|a| a.kind.takes_frame());
                names[i] = takes_frame.then_some(name);
                added.push(i);
            }
            Err(why) => {
                let name = match one.file.name.trim() {
                    "" => "An annotation without a name",
                    name => name,
                };
                incoming.remarks.left_out += 1;
                incoming.remarks.say(name, format!("not brought in: {why}"));
            }
        }
    }
    let Incoming {
        mut remarks,
        mut made,
        ..
    } = incoming;
    // In the file's order.
    let mut placed: Vec<(usize, Annotation)> = added.into_iter().zip(made.drain(..)).collect();
    placed.sort_by_key(|(i, _)| *i);
    let made: Vec<Annotation> = placed.into_iter().map(|(_, a)| a).collect();
    remarks.left_out += left_out.len();
    let mut kinds: BTreeMap<&'static str, usize> = BTreeMap::new();
    for annotation in &made {
        *kinds.entry(annotation.kind.key()).or_default() += 1;
    }
    let names: Vec<String> = made.iter().map(|a| a.name.clone()).collect();
    if !made.is_empty() {
        doc.add_annotations(made, label)?;
    }
    let mut said: Vec<Value> = remarks
        .list
        .iter()
        .map(|(name, text)| json!({"name": name, "text": text}))
        .collect();
    // What the file's reader left out, in its words: a name and why.
    said.extend(left_out.iter().map(|line| match line.rsplit_once(": ") {
        Some((name, text)) => json!({"name": name, "text": text}),
        None => json!({"text": line}),
    }));
    let mut say = |text: String| said.push(json!({"text": text}));
    match remarks.first_place {
        0 => {}
        1 => say(
            "an annotation is on a component placed more than once: it stands at the first place"
                .to_owned(),
        ),
        plural_count => say(format!(
            "{plural_count} annotations are on components placed more than once: they stand at \
             the first place"
        )),
    }
    match *pictures_only {
        0 => {}
        1 => {
            say("a picture of an annotation has no data in the file and did not come in".to_owned())
        }
        plural_count => say(format!(
            "{plural_count} pictures of annotations have no data in the file and did not come in"
        )),
    }
    Ok(Some(json!({
        "added": names.len(),
        "names": names,
        "kinds": kinds,
        "as_notes": remarks.as_notes,
        "disagree": remarks.disagree,
        "left_out": remarks.left_out,
        "pictures_only": pictures_only,
        "remarks": said,
    })))
}
