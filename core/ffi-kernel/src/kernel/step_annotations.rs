// SPDX-License-Identifier: MIT
//! The 3D annotations of STEP AP242 files (mitcad#7236) over the bridge:
//! a list of `mitcad::io::StepAnnotation` that the STEP tree's writing
//! (`step_tree.rs`) takes and the reading (`file_structure.rs`) fills.

use mitcad_model::step_annotations::{
    FileAnnotation, FileAnnotationKind, FileCondition, FileFrame, FilePick, FilePicture,
    FileTolerance,
};

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// `mitcad::io::StepAnnotationKind`.
    enum AnnotationKind {
        Distance,
        Angle,
        Radius,
        Diameter,
        Note,
        Datum,
        Frame,
    }

    /// What of a body a pick is.
    enum AnnotationPickOf {
        Body,
        Face,
        Edge,
        Vertex,
    }

    /// A body of the part, or its face, edge or vertex at `index`.
    struct AnnotationPick {
        body: usize,
        of: AnnotationPickOf,
        index: usize,
    }

    /// `mitcad::io::StepTolerance::Form`.
    enum AnnotationTolerance {
        Plain,
        Deviations,
        Limits,
        Fit,
    }

    /// A material condition.
    enum AnnotationCondition {
        Regardless,
        Maximum,
        Least,
    }

    /// A datum a frame refers to.
    struct AnnotationDatum {
        letter: String,
        condition: AnnotationCondition,
    }

    /// `mitcad::io::StepAnnotation`, flat. The picture's lines are runs of
    /// `points` (three numbers a point), each as long as `line_points` says.
    struct Annotation {
        kind: AnnotationKind,
        name: String,
        a: Vec<AnnotationPick>,
        b: Vec<AnnotationPick>,
        value: f64,
        nominal: bool,
        measure: String,
        has_decimals: bool,
        decimals: u8,
        tolerance: AnnotationTolerance,
        upper: f64,
        lower: f64,
        has_deviations: bool,
        hole: bool,
        variance: String,
        grade: String,
        text: String,
        before: String,
        replace: String,
        letter: String,
        characteristic: String,
        zone: f64,
        zone_diameter: bool,
        zone_condition: AnnotationCondition,
        datums: Vec<AnnotationDatum>,
        has_on: bool,
        on: usize,
        origin: [f64; 3],
        normal: [f64; 3],
        x: [f64; 3],
        points: Vec<f64>,
        line_points: Vec<usize>,
    }

    unsafe extern "C++" {
        include!("bridge/step_annotations.hpp");
        include!("bridge/trycatch.hpp");

        type AnnotationList;

        fn new_annotation_list() -> UniquePtr<AnnotationList>;
        fn push_annotation(list: Pin<&mut AnnotationList>, annotation: &Annotation) -> Result<()>;
        fn annotation_count(list: &AnnotationList) -> usize;
        fn annotation_at(list: &AnnotationList, index: usize) -> Result<Annotation>;
    }
}

use ffi::{
    Annotation, AnnotationCondition, AnnotationDatum, AnnotationKind, AnnotationPick,
    AnnotationPickOf, AnnotationTolerance,
};

fn condition(from: Option<FileCondition>) -> AnnotationCondition {
    match from {
        None => AnnotationCondition::Regardless,
        Some(FileCondition::Maximum) => AnnotationCondition::Maximum,
        Some(FileCondition::Least) => AnnotationCondition::Least,
    }
}

fn condition_of(from: AnnotationCondition) -> Option<FileCondition> {
    match from {
        AnnotationCondition::Maximum => Some(FileCondition::Maximum),
        AnnotationCondition::Least => Some(FileCondition::Least),
        _ => None,
    }
}

fn picks(from: &[FilePick]) -> Vec<AnnotationPick> {
    from.iter()
        .map(|pick| {
            let (of, index) = match *pick {
                FilePick::Body { .. } => (AnnotationPickOf::Body, 0),
                FilePick::Face { face, .. } => (AnnotationPickOf::Face, face),
                FilePick::Edge { edge, .. } => (AnnotationPickOf::Edge, edge),
                FilePick::Vertex { vertex, .. } => (AnnotationPickOf::Vertex, vertex),
            };
            AnnotationPick {
                body: pick.body(),
                of,
                index,
            }
        })
        .collect()
}

fn picks_of(from: &[AnnotationPick]) -> Vec<FilePick> {
    from.iter()
        .map(|pick| match pick.of {
            AnnotationPickOf::Face => FilePick::Face {
                body: pick.body,
                face: pick.index,
            },
            AnnotationPickOf::Edge => FilePick::Edge {
                body: pick.body,
                edge: pick.index,
            },
            AnnotationPickOf::Vertex => FilePick::Vertex {
                body: pick.body,
                vertex: pick.index,
            },
            _ => FilePick::Body { body: pick.body },
        })
        .collect()
}

/// An annotation to write, for the C++ side.
pub(super) fn to_bridge(from: &FileAnnotation) -> Annotation {
    let mut out = Annotation {
        kind: match from.kind {
            FileAnnotationKind::Distance => AnnotationKind::Distance,
            FileAnnotationKind::Angle => AnnotationKind::Angle,
            FileAnnotationKind::Radius => AnnotationKind::Radius,
            FileAnnotationKind::Diameter => AnnotationKind::Diameter,
            FileAnnotationKind::Note => AnnotationKind::Note,
            FileAnnotationKind::Datum => AnnotationKind::Datum,
            FileAnnotationKind::Frame => AnnotationKind::Frame,
        },
        name: from.name.clone(),
        a: picks(&from.a),
        b: picks(&from.b),
        value: from.value,
        nominal: from.nominal,
        measure: from.measure.clone(),
        has_decimals: from.decimals.is_some(),
        decimals: from.decimals.unwrap_or_default(),
        tolerance: AnnotationTolerance::Plain,
        upper: 0.0,
        lower: 0.0,
        has_deviations: false,
        hole: false,
        variance: String::new(),
        grade: String::new(),
        text: from.text.clone(),
        before: from.before.clone(),
        replace: from.replace.clone(),
        letter: from.letter.clone(),
        characteristic: String::new(),
        zone: 0.0,
        zone_diameter: false,
        zone_condition: AnnotationCondition::Regardless,
        datums: Vec::new(),
        has_on: from.on.is_some(),
        on: from.on.unwrap_or_default(),
        origin: from.picture.origin,
        normal: from.picture.normal,
        x: from.picture.x,
        points: from
            .picture
            .lines
            .iter()
            .flatten()
            .flat_map(|point| point.iter().copied())
            .collect(),
        line_points: from.picture.lines.iter().map(Vec::len).collect(),
    };
    match &from.tolerance {
        FileTolerance::None => {}
        FileTolerance::Deviations { upper, lower } => {
            out.tolerance = AnnotationTolerance::Deviations;
            (out.upper, out.lower) = (*upper, *lower);
        }
        FileTolerance::Limits { upper, lower } => {
            out.tolerance = AnnotationTolerance::Limits;
            (out.upper, out.lower) = (*upper, *lower);
        }
        FileTolerance::Fit {
            hole,
            variance,
            grade,
            deviations,
        } => {
            out.tolerance = AnnotationTolerance::Fit;
            out.hole = *hole;
            out.variance.clone_from(variance);
            out.grade.clone_from(grade);
            out.has_deviations = deviations.is_some();
            (out.upper, out.lower) = deviations.unwrap_or_default();
        }
    }
    if let Some(frame) = &from.frame {
        out.characteristic.clone_from(&frame.characteristic);
        out.zone = frame.value;
        out.zone_diameter = frame.diameter;
        out.zone_condition = condition(frame.condition);
        out.datums = frame
            .datums
            .iter()
            .map(|(letter, material)| AnnotationDatum {
                letter: letter.clone(),
                condition: condition(*material),
            })
            .collect();
    }
    out
}

/// An annotation read, from the C++ side.
pub(super) fn from_bridge(from: Annotation) -> FileAnnotation {
    let mut points = from
        .points
        .chunks_exact(3)
        .map(|point| [point[0], point[1], point[2]]);
    let lines = from
        .line_points
        .iter()
        .map(|&count| points.by_ref().take(count).collect())
        .collect();
    FileAnnotation {
        kind: match from.kind {
            AnnotationKind::Distance => FileAnnotationKind::Distance,
            AnnotationKind::Angle => FileAnnotationKind::Angle,
            AnnotationKind::Radius => FileAnnotationKind::Radius,
            AnnotationKind::Diameter => FileAnnotationKind::Diameter,
            AnnotationKind::Datum => FileAnnotationKind::Datum,
            AnnotationKind::Frame => FileAnnotationKind::Frame,
            _ => FileAnnotationKind::Note,
        },
        a: picks_of(&from.a),
        b: picks_of(&from.b),
        value: from.value,
        nominal: from.nominal,
        decimals: from.has_decimals.then_some(from.decimals),
        tolerance: match from.tolerance {
            AnnotationTolerance::Deviations => FileTolerance::Deviations {
                upper: from.upper,
                lower: from.lower,
            },
            AnnotationTolerance::Limits => FileTolerance::Limits {
                upper: from.upper,
                lower: from.lower,
            },
            AnnotationTolerance::Fit => FileTolerance::Fit {
                hole: from.hole,
                variance: from.variance,
                grade: from.grade,
                deviations: from.has_deviations.then_some((from.upper, from.lower)),
            },
            _ => FileTolerance::None,
        },
        frame: (from.kind == AnnotationKind::Frame).then(|| FileFrame {
            characteristic: from.characteristic,
            value: from.zone,
            diameter: from.zone_diameter,
            condition: condition_of(from.zone_condition),
            datums: from
                .datums
                .into_iter()
                .map(|datum| (datum.letter, condition_of(datum.condition)))
                .collect(),
        }),
        on: from.has_on.then_some(from.on),
        picture: FilePicture {
            origin: from.origin,
            normal: from.normal,
            x: from.x,
            lines,
        },
        name: from.name,
        measure: from.measure,
        text: from.text,
        before: from.before,
        replace: from.replace,
        letter: from.letter,
    }
}
