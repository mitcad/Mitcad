// SPDX-License-Identifier: MIT
//! Accepted overlaps (mitcad#7242; `reference/construction-measure.md`,
//! "Accepted overlaps"): the commands `accept_overlap`,
//! `edit_accepted_overlap` and `remove_accepted_overlap`, and what the
//! `interference` query says of the overlaps the design accepts
//! ([`Judgement`]). The model is `mitcad_model::AcceptedOverlap`, how an
//! overlap is measured and compared `mitcad_model::overlap_extent`.
//!
//! A check gives each pair it found to [`judge`], which measures the depth
//! and the place only of a pair that a record is about: a design without
//! accepted overlaps is checked and answered as if there were none. The
//! check over a motion (`interference_motion.rs`) asks it at every position
//! at which it measured the pair's overlap.

use std::collections::BTreeSet;
use std::fmt::Write;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::analysis::{
    CheckedInstance, InterferenceTarget, instances_of, kernel_error, min_volume, placed_shapes,
    placements,
};
use super::dispatch::named_enum;
use super::thread_joints::{JointSide, ThreadJoint, joint_of};
use mitcad_model::analysis::{Interference, InterferenceCheck, Selection};
use mitcad_model::datum::Vec3;
use mitcad_model::exchange::MeshTolerance;
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::kernel::{Kernel, KernelError};
use mitcad_model::overlap_extent::{Growth, OverlapExtent, OverlapLimits, OverlapPiece, deepest};
use mitcad_model::transform::Transform;
use mitcad_model::{AcceptedOverlap, Document, InterferenceBody, ModelError, ResolvedOverlap};

/// What a pair says when it could not be compared with the accepted one.
const NOT_COMPARED: &str = "The depth and the place of the overlap could not be measured, so it is \
                            not known to be the accepted one.";

/// The angle between neighbouring facets the depth is looked for on.
const FACETS: f64 = 0.35;

/// A body as a check placed it.
pub(crate) struct OverlapSide<'a, S> {
    /// The body in the design: the one a machined piece stands for.
    body: BodyUid,
    path: &'a [OccurrenceUid],
    /// As checked.
    shape: &'a S,
    /// From the coordinates the body was made in to those it was checked
    /// in.
    placed: Transform,
}

impl<'a, S> OverlapSide<'a, S> {
    pub(crate) fn new<K: Kernel<Shape = S>>(
        doc: &Document<K>,
        checked: &'a CheckedInstance<'_, S>,
        shape: &'a S,
        placed: &Transform,
    ) -> Self {
        let body = source_body(doc, checked.uid);
        Self {
            body,
            path: &checked.occurrence.0,
            shape,
            placed: placed.after(&doc.overlap_base(body)),
        }
    }

    /// The same body elsewhere: `shape` is it as moved by `by` from where it
    /// was checked.
    pub(super) fn moved<'b>(&'b self, shape: &'b S, by: &Transform) -> OverlapSide<'b, S> {
        OverlapSide {
            body: self.body,
            path: self.path,
            shape,
            placed: by.after(&self.placed),
        }
    }
}

/// The design's body that `body` is: a machined occurrence's piece stands
/// for the body it was cut from.
fn source_body<K: Kernel>(doc: &Document<K>, body: BodyUid) -> BodyUid {
    doc.machined_occurrences().replaced_by(body).unwrap_or(body)
}

/// How much, how deep and where two bodies overlap: `overlap` is what they
/// share, less what their mating threads share by design, and `volume` its
/// volume.
fn extent_of<K: Kernel>(
    kernel: &K,
    sides: &[OverlapSide<'_, K::Shape>; 2],
    overlap: &K::Shape,
    volume: f64,
) -> Result<OverlapExtent, KernelError> {
    let separate = kernel.connected_pieces(overlap)?;
    let pieces: Vec<&K::Shape> = if separate.is_empty() {
        vec![overlap]
    } else {
        separate.iter().collect()
    };
    let place = |side: &OverlapSide<'_, K::Shape>| -> Result<Vec<OverlapPiece>, KernelError> {
        let back = side
            .placed
            .inverse_rigid()
            .ok_or(KernelError::Unsupported("the place on a scaled body"))?;
        let mut found = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            let bounds = if back.is_identity() {
                kernel.bounding_box(piece)?
            } else {
                kernel.bounding_box(&kernel.transform_shape(piece, &back, None)?)?
            };
            found.extend(bounds.map(|b| OverlapPiece {
                min: b.min,
                max: b.max,
            }));
        }
        Ok(found)
    };
    let places = [place(&sides[0])?, place(&sides[1])?];
    let size = kernel
        .bounding_box(overlap)?
        .map_or(0.0, |b| mitcad_vec3::distance(b.min, b.max));
    let off = (size / 5000.0).clamp(0.005, 0.05);
    let mesh = kernel.triangle_mesh(
        overlap,
        &MeshTolerance {
            deviation: off,
            angle: FACETS,
            face_triangles: 0,
            max_edge: 0.0,
        },
    )?;
    let triangles = mesh
        .triangles
        .iter()
        .map(|corners| corners.map(|i| mesh.vertices[i as usize]));
    let distances =
        |points: &[Vec3]| kernel.distances_from_both(sides[0].shape, sides[1].shape, points);
    let (mut depth, place) = deepest(triangles, off, distances)?;
    // The mesh is up to `off` beside a curved face: the depth at the point
    // of the face itself, where the kernel finds it.
    if let Some(near) = place
        && let [[a, b]] = distances(&[near])?.as_slice()
    {
        let on = usize::from(b < a);
        let face = Selection {
            shape: sides[on].shape,
            name: None,
        };
        if let Ok(point) = kernel.nearest_point(&face, near)
            && let [there] = distances(&[point])?.as_slice()
        {
            depth = depth.max(there[1 - on]);
        }
    }
    Ok(OverlapExtent {
        volume,
        depth,
        places,
    })
}

/// What the accepted overlaps say of a pair that overlaps; the numbers are
/// places in the list of the records.
#[derive(Debug, Clone)]
pub(crate) enum Verdict {
    /// Accepted by the record, this deep.
    Accepted { by: usize, depth: f64 },
    /// More than the first record about the pair accepts.
    Grown {
        by: usize,
        growth: Vec<Growth>,
        depth: f64,
    },
    /// It could not be measured: not accepted.
    Unmeasured,
}

impl Verdict {
    /// Writes into a pair of an answer what is said of it: the record that
    /// accepts it, when it goes to the accepted ones.
    pub(super) fn write<K: Kernel>(
        &self,
        doc: &Document<K>,
        records: &[ResolvedOverlap],
        pair: &mut Value,
    ) -> Option<usize> {
        match self {
            Self::Accepted { by, depth } => {
                pair["state"] = json!("accepted");
                pair["depth"] = json!(depth);
                pair["accepted"] = record_json(doc, &records[*by]);
                return Some(*by);
            }
            Self::Grown { by, growth, depth } => {
                pair["grown"] = json!({
                    "in": growth,
                    "depth": depth,
                    "accepted": record_json(doc, &records[*by]),
                });
            }
            Self::Unmeasured => {
                if let Some(told) = pair["diagnostics"].as_array_mut() {
                    told.push(json!(NOT_COMPARED));
                } else {
                    pair["diagnostics"] = json!([NOT_COMPARED]);
                }
            }
        }
        None
    }
}

/// The records about two bodies as placed, and whether each has them the
/// other way round.
pub(super) fn records_about<S>(
    records: &[ResolvedOverlap],
    sides: &[OverlapSide<'_, S>; 2],
) -> Vec<(usize, bool)> {
    let [a, b] = sides;
    records
        .iter()
        .enumerate()
        .filter_map(|(i, record)| {
            let swapped = record.overlap.matches((a.body, a.path), (b.body, b.path))?;
            Some((i, swapped))
        })
        .collect()
}

/// What `records` say of the overlap of two bodies; None when no record is
/// about them. The one place that decides it, for every check of the
/// design: a pair one of the records accepts is accepted, else it has grown
/// over the first one's.
pub(crate) fn judge<K: Kernel>(
    kernel: &K,
    records: &[ResolvedOverlap],
    sides: &[OverlapSide<'_, K::Shape>; 2],
    overlap: &K::Shape,
    volume: f64,
) -> Option<Verdict> {
    let about = records_about(records, sides);
    let &(first, _) = about.first()?;
    let Ok(now) = extent_of(kernel, sides, overlap, volume) else {
        return Some(Verdict::Unmeasured);
    };
    let mut grown = None;
    for (i, swapped) in about {
        let accepted = &records[i].overlap;
        let growth = if swapped {
            accepted
                .extent
                .growth(&now.swapped(), &accepted.limits, !accepted.every)
        } else {
            accepted
                .extent
                .growth(&now, &accepted.limits, !accepted.every)
        };
        if growth.is_empty() {
            return Some(Verdict::Accepted {
                by: i,
                depth: now.depth,
            });
        }
        grown.get_or_insert(growth);
    }
    Some(Verdict::Grown {
        by: first,
        growth: grown.unwrap_or_default(),
        depth: now.depth,
    })
}

/// What a check found, as the judgement reads it.
pub(super) struct Checked<'a, S> {
    pub(super) bodies: &'a [CheckedInstance<'a, S>],
    pub(super) shapes: &'a [&'a S],
    pub(super) placed: &'a [Transform],
    pub(super) found: &'a InterferenceCheck<S>,
    /// The threads of each pair found.
    pub(super) joints: &'a [Option<ThreadJoint<S>>],
    /// The bodies are the whole design's, not chosen ones.
    pub(super) whole: bool,
}

/// What the design's accepted overlaps are in a check.
pub(super) struct Judgement {
    records: Vec<ResolvedOverlap>,
    /// Of each pair found.
    verdicts: Vec<Option<Verdict>>,
    /// The pairs found of threads alone that records are about, by record.
    joined: Vec<(usize, usize)>,
    /// The pairs not computed that records are about, by record.
    uncomputed: Vec<(usize, usize)>,
    /// The placements of records without an overlap, by record.
    gone: Vec<(usize, [Option<usize>; 2])>,
    /// The records with a body that is gone.
    broken: Vec<usize>,
}

/// The part of a pair's overlap that is not its threads', and its volume;
/// None when nothing else is left.
fn left_of<'a, S>(
    pair: &'a Interference<S>,
    joint: Option<&'a ThreadJoint<S>>,
) -> Option<(&'a S, f64)> {
    match joint {
        Some(joint) => joint
            .remaining()
            .map(|volume| (joint.left.as_ref().unwrap_or(&pair.shape), volume)),
        None => Some((&pair.shape, pair.volume)),
    }
}

impl Judgement {
    /// Measures the pairs that accepted overlaps are about.
    pub(super) fn of<K: Kernel>(doc: &Document<K>, checked: &Checked<'_, K::Shape>) -> Self {
        let records = doc.resolved_overlaps();
        let mut judgement = Self {
            verdicts: vec![None; checked.found.pairs.len()],
            records,
            joined: Vec::new(),
            uncomputed: Vec::new(),
            gone: Vec::new(),
            broken: Vec::new(),
        };
        if judgement.records.is_empty() {
            return judgement;
        }
        let sides: Vec<OverlapSide<'_, K::Shape>> = checked
            .bodies
            .iter()
            .zip(checked.shapes)
            .zip(checked.placed)
            .map(|((body, shape), placed)| OverlapSide::new(doc, body, shape, placed))
            .collect();
        let pair = |first: usize, second: usize| {
            [first, second].map(|i| OverlapSide {
                body: sides[i].body,
                path: sides[i].path,
                shape: sides[i].shape,
                placed: sides[i].placed,
            })
        };
        // The bodies each record's overlaps were found on.
        let mut met: Vec<BTreeSet<(usize, usize)>> = vec![BTreeSet::new(); judgement.records.len()];
        let mut meet = |record: usize, first: usize, second: usize, swapped: bool| {
            met[record].insert(if swapped {
                (second, first)
            } else {
                (first, second)
            });
        };
        for (i, found) in checked.found.pairs.iter().enumerate() {
            let both = pair(found.first, found.second);
            let about = records_about(&judgement.records, &both);
            for &(record, swapped) in &about {
                meet(record, found.first, found.second, swapped);
            }
            match left_of(found, checked.joints[i].as_ref()) {
                Some((overlap, volume)) => {
                    judgement.verdicts[i] =
                        judge(doc.kernel(), &judgement.records, &both, overlap, volume);
                }
                None => {
                    if let Some(&(record, _)) = about.first() {
                        judgement.joined.push((record, i));
                    }
                }
            }
        }
        for (i, &(first, second)) in checked.found.uncomputed.iter().enumerate() {
            let about = records_about(&judgement.records, &pair(first, second));
            for &(record, swapped) in &about {
                meet(record, first, second, swapped);
            }
            if let Some(&(record, _)) = about.first() {
                judgement.uncomputed.push((record, i));
            }
        }
        for (record, met) in met.iter().enumerate() {
            let overlap = &judgement.records[record].overlap;
            if checked.whole && doc.overlap_broken(overlap) {
                judgement.broken.push(record);
                continue;
            }
            let on = [0, 1].map(|side| {
                (0..sides.len())
                    .filter(|&i| overlap.takes(side, (sides[i].body, sides[i].path)))
                    .collect::<Vec<usize>>()
            });
            let one = |list: &[usize]| match list {
                [only] => Some(*only),
                _ => None,
            };
            if on.iter().any(Vec::is_empty) {
                // One of the bodies is not in this check, or placed nowhere.
                if checked.whole && met.is_empty() {
                    judgement.gone.push((record, [one(&on[0]), one(&on[1])]));
                }
                continue;
            }
            if !overlap.every {
                if met.is_empty() {
                    judgement.gone.push((record, [one(&on[0]), one(&on[1])]));
                }
                continue;
            }
            // Of every placement: those that overlap nothing, of the body
            // that has more of them.
            let side = usize::from(on[1].len() > on[0].len());
            for &i in &on[side] {
                let meets = met
                    .iter()
                    .any(|&(a, b)| if side == 0 { a == i } else { b == i });
                if !meets {
                    let other = one(&on[1 - side]).filter(|&other| other != i);
                    judgement.gone.push((
                        record,
                        if side == 0 {
                            [Some(i), other]
                        } else {
                            [other, Some(i)]
                        },
                    ));
                }
            }
        }
        judgement
    }

    /// Writes into the pair `i` of the answer what is said of it: true when
    /// it is accepted, and goes to the accepted ones.
    pub(super) fn write<K: Kernel>(&self, doc: &Document<K>, i: usize, pair: &mut Value) -> bool {
        self.verdicts
            .get(i)
            .and_then(Option::as_ref)
            .and_then(|verdict| verdict.write(doc, &self.records, pair))
            .is_some()
    }

    /// The answer's `accepted`: the pairs accepted (`taken`, each with its
    /// place among the pairs found), and the records without an overlap to
    /// accept, in the records' order.
    pub(super) fn rows<K: Kernel>(
        &self,
        doc: &Document<K>,
        checked: &Checked<'_, K::Shape>,
        taken: Vec<(usize, Value)>,
        pair_of: impl Fn(usize, usize) -> Value,
    ) -> Vec<Value> {
        let mut rows: Vec<(usize, Value)> = taken
            .into_iter()
            .map(|(i, pair)| match &self.verdicts[i] {
                Some(Verdict::Accepted { by, .. }) => (*by, pair),
                _ => (self.records.len(), pair),
            })
            .collect();
        let mut add = |record: usize, mut row: Value, state: &str| {
            row["state"] = json!(state);
            row["accepted"] = record_json(doc, &self.records[record]);
            rows.push((record, row));
        };
        for &(record, i) in &self.joined {
            let pair = &checked.found.pairs[i];
            add(record, pair_of(pair.first, pair.second), "threads");
        }
        for &(record, i) in &self.uncomputed {
            let (first, second) = checked.found.uncomputed[i];
            add(record, pair_of(first, second), "uncomputed");
        }
        for (record, placed) in &self.gone {
            let row = match placed {
                [Some(first), Some(second)] => pair_of(*first, *second),
                _ => partly_placed(doc, &self.records[*record].overlap, checked, placed),
            };
            add(*record, row, "gone");
        }
        for &record in &self.broken {
            let row = partly_placed(doc, &self.records[record].overlap, checked, &[None, None]);
            add(record, row, "broken");
        }
        rows.sort_by_key(|(record, _)| *record);
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

/// The two bodies of a record of which not both are at one placement in the
/// check: their names, for one that is gone the name it had, and the
/// placements known.
fn partly_placed<K: Kernel>(
    doc: &Document<K>,
    overlap: &AcceptedOverlap,
    checked: &Checked<'_, K::Shape>,
    placed: &[Option<usize>; 2],
) -> Value {
    let name = |side: usize| {
        let body = overlap.bodies[side].body;
        if doc.body_shape(body).is_some() {
            doc.body_name(body)
        } else {
            overlap.names[side].clone()
        }
    };
    let mut row = json!({
        "a": overlap.bodies[0].body,
        "b": overlap.bodies[1].body,
        "names": [name(0), name(1)],
    });
    let paths = [0, 1].map(|side| match placed[side] {
        Some(i) => checked.bodies[i].occurrence.clone(),
        None => overlap.bodies[side].occurrence.clone().unwrap_or_default(),
    });
    if !paths.iter().all(OccurrencePath::is_empty) {
        // (An occurrence that is gone has no name.)
        let named = |path: &OccurrencePath| {
            if path
                .0
                .iter()
                .all(|o| doc.assembly().occurrence(*o).is_some())
            {
                doc.assembly().path_name(&path.0)
            } else {
                String::new()
            }
        };
        row["occurrence_names"] = json!([named(&paths[0]), named(&paths[1])]);
        row["occurrences"] = json!(paths);
    }
    row
}

/// An accepted overlap as answers give it.
fn record_json<K: Kernel>(doc: &Document<K>, record: &ResolvedOverlap) -> Value {
    let overlap = &record.overlap;
    let mut value = json!({
        "note": overlap.note,
        "volume": overlap.extent.volume,
        "depth": overlap.extent.depth,
        "volume_limit": overlap.limits.volume,
        "depth_limit": overlap.limits.depth,
        "every": overlap.every,
    });
    match record.from {
        Some(component) => value["from"] = json!(doc.assembly().name(component)),
        None => value["id"] = json!(overlap.id),
    }
    value
}

/// The text answer's lines of the accepted overlaps.
pub(super) fn accepted_lines(
    rows: &[Value],
    side: impl Fn(&Value, usize) -> String,
) -> Vec<String> {
    let mut lines = vec![format!("Accepted overlaps: {}", rows.len())];
    for row in rows {
        let accepted = &row["accepted"];
        let state = match row["state"].as_str() {
            Some("accepted") => format!(
                "{:.3} mm3, {:.3} mm deep",
                row["remaining_volume"]
                    .as_f64()
                    .or_else(|| row["volume"].as_f64())
                    .unwrap_or(0.0),
                row["depth"].as_f64().unwrap_or(0.0)
            ),
            Some("gone") => "no longer overlaps".to_owned(),
            Some("threads") => "only their threads overlap".to_owned(),
            Some("uncomputed") => "could not be computed".to_owned(),
            _ => "a body is gone".to_owned(),
        };
        let mut line = format!("  {} and {}: {state}", side(row, 0), side(row, 1));
        if let Some(note) = accepted["note"].as_str().filter(|note| !note.is_empty()) {
            let _ = write!(line, " ({note})");
        }
        if let Some(from) = accepted["from"].as_str() {
            let _ = write!(line, ", accepted in the design of {from}");
        }
        lines.push(line);
    }
    lines
}

/// The text answer's line of a pair that has grown past what is accepted.
pub(super) fn grown_line(pair: &Value) -> Option<String> {
    let grown = pair["grown"].as_object()?;
    let depth = grown["depth"].as_f64().unwrap_or(0.0);
    let number = |key: &str| grown["accepted"][key].as_f64().unwrap_or(0.0);
    let elsewhere = grown["in"]
        .as_array()
        .is_some_and(|what| what.iter().any(|w| w == "place"));
    Some(format!(
        "Grown: accepted {:.3} mm3, {:.3} mm deep; now {depth:.3} mm deep{}",
        number("volume"),
        number("depth"),
        if elsewhere { ", at another place" } else { "" }
    ))
}

/// Two bodies whose overlap is accepted, each as the `interference` query
/// takes and gives them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OverlapPair {
    a: InterferenceTarget,
    b: InterferenceTarget,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum AcceptedOverlapCommand {
        "accept_overlap" => Accept {
            pairs: Vec<OverlapPair>,
            /// Why it is meant; may be empty.
            note: String,
            /// For every placement of both bodies, also of those added
            /// later.
            #[serde(default)]
            every: bool,
            /// Percent of the volume.
            #[serde(default)]
            volume_limit: Option<f64>,
            /// Millimetres.
            #[serde(default)]
            depth_limit: Option<f64>,
            /// Whether mating threads are taken off first, as the
            /// `interference` query's.
            #[serde(default = "yes")]
            threads: bool,
        },
        "edit_accepted_overlap" => Edit {
            id: u32,
            #[serde(default)]
            note: Option<String>,
            #[serde(default)]
            volume_limit: Option<f64>,
            #[serde(default)]
            depth_limit: Option<f64>,
        },
        "remove_accepted_overlap" => Remove {
            ids: Vec<u32>,
        },
    }
}

fn yes() -> bool {
    true
}

fn limits_with(
    mut limits: OverlapLimits,
    volume: Option<f64>,
    depth: Option<f64>,
) -> OverlapLimits {
    limits.volume = volume.unwrap_or(limits.volume);
    limits.depth = depth.unwrap_or(limits.depth);
    limits
}

/// Runs a command.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: AcceptedOverlapCommand,
) -> Result<Value, ApiError> {
    match command {
        AcceptedOverlapCommand::Accept {
            pairs,
            note,
            every,
            volume_limit,
            depth_limit,
            threads,
        } => {
            let limits = limits_with(OverlapLimits::default(), volume_limit, depth_limit);
            limits.check().map_err(ApiError)?;
            let mut overlaps: Vec<AcceptedOverlap> = Vec::new();
            for pair in &pairs {
                for mut overlap in measured(doc, pair, every, threads)? {
                    overlap.note.clone_from(&note);
                    overlap.limits = limits;
                    // The pairs of the same two bodies are one overlap when
                    // it is for every placement of them.
                    let known = overlaps
                        .iter_mut()
                        .find(|known| every && known.same_bodies(&overlap));
                    match known {
                        Some(known) => join(known, &overlap),
                        None => overlaps.push(overlap),
                    }
                }
            }
            let ids = doc.accept_overlaps(overlaps)?;
            Ok(json!({"accepted": of_ids(doc, &ids)}))
        }
        AcceptedOverlapCommand::Edit {
            id,
            note,
            volume_limit,
            depth_limit,
        } => {
            let limits = doc
                .accepted_overlaps()
                .iter()
                .find(|overlap| overlap.id == id)
                .map(|overlap| overlap.limits)
                .unwrap_or_default();
            doc.edit_accepted_overlap(
                id,
                note.as_deref(),
                limits_with(limits, volume_limit, depth_limit),
            )?;
            Ok(json!({"accepted": of_ids(doc, &[id])}))
        }
        AcceptedOverlapCommand::Remove { ids } => {
            doc.remove_accepted_overlaps(&ids)?;
            Ok(json!({}))
        }
    }
}

/// The accepted overlaps of these numbers, each once.
fn of_ids<K: Kernel>(doc: &Document<K>, ids: &[u32]) -> Vec<Value> {
    doc.accepted_overlaps()
        .iter()
        .filter(|overlap| ids.contains(&overlap.id))
        .map(|overlap| {
            let mut value = record_json(
                doc,
                &ResolvedOverlap {
                    overlap: overlap.clone(),
                    from: None,
                },
            );
            value["names"] = json!(overlap.names);
            value
        })
        .collect()
}

/// `known` takes in what `other`, of the same two bodies, accepts too.
fn join(known: &mut AcceptedOverlap, other: &AcceptedOverlap) {
    let extent = if known.bodies[0].body == other.bodies[0].body {
        other.extent.clone()
    } else {
        other.extent.swapped()
    };
    known.extent = known.extent.joined(&extent);
}

/// The overlaps of a pair the user chose, measured now: that of the two
/// placements chosen, or of every two placements the choice takes in when it
/// is for `every` placement.
fn measured<K: Kernel>(
    doc: &Document<K>,
    pair: &OverlapPair,
    every: bool,
    threads: bool,
) -> Result<Vec<AcceptedOverlap>, ApiError> {
    let sides = [instances_of(doc, &pair.a)?, instances_of(doc, &pair.b)?];
    if !every && sides.iter().any(|placed| placed.len() > 1) {
        return Err(ApiError(
            "a body is placed more than once: give the placement of each body, or accept the \
             overlap for every placement of both"
                .to_owned(),
        ));
    }
    let keys = [0, 1].map(|side: usize| {
        sides[side]
            .iter()
            .map(|i| (i.uid, i.occurrence.clone()))
            .collect::<Vec<_>>()
    });
    let mut bodies: Vec<CheckedInstance<'_, K::Shape>> = Vec::new();
    for instance in sides.into_iter().flatten() {
        if !bodies
            .iter()
            .any(|b| b.uid == instance.uid && b.occurrence == instance.occurrence)
        {
            bodies.push(instance);
        }
    }
    let on = |side: usize, i: usize| {
        keys[side]
            .iter()
            .any(|(uid, path)| *uid == bodies[i].uid && *path == bodies[i].occurrence)
    };
    let chosen = |first: usize, second: usize| {
        (on(0, first) && on(1, second)) || (on(1, first) && on(0, second))
    };
    let mut moved = Vec::new();
    let shapes = placed_shapes(doc.kernel(), &bodies, &mut moved)?;
    let placed = placements(&bodies);
    let known = doc.mating_threads_on(&bodies.iter().map(|b| b.uid).collect());
    let found = in_job(doc, || {
        let found = doc.kernel().interference_check(&shapes, min_volume())?;
        let mut overlaps = Vec::new();
        for pair in found.pairs.iter().filter(|p| chosen(p.first, p.second)) {
            let joint = threads.then(|| {
                let sides = [pair.first, pair.second]
                    .map(|i| JointSide::new(&known, bodies[i].uid, &placed[i]));
                joint_of(doc.kernel(), pair, &sides, min_volume())
            });
            let Some((shape, volume)) = left_of(pair, joint.as_ref()) else {
                continue;
            };
            let sides = [pair.first, pair.second]
                .map(|i| OverlapSide::new(doc, &bodies[i], shapes[i], &placed[i]));
            overlaps.push((
                [pair.first, pair.second],
                sides.each_ref().map(|side| side.body),
                extent_of(doc.kernel(), &sides, shape, volume)?,
            ));
        }
        let uncomputed = found
            .uncomputed
            .iter()
            .any(|&(first, second)| chosen(first, second));
        let overlapping = found.pairs.iter().any(|p| chosen(p.first, p.second));
        Ok::<_, KernelError>((overlaps, uncomputed, overlapping))
    })?;
    let (overlaps, uncomputed, overlapping) = found.map_err(kernel_error("interference"))?;
    if overlaps.is_empty() {
        return Err(ApiError(
            if uncomputed {
                "the overlap of the bodies could not be computed, so it cannot be accepted"
            } else if overlapping {
                "the bodies overlap only where their threads mate: there is nothing to accept"
            } else {
                "the bodies do not overlap: there is nothing to accept"
            }
            .to_owned(),
        ));
    }
    Ok(overlaps
        .into_iter()
        .map(|(at, uids, extent)| AcceptedOverlap {
            id: 0,
            bodies: [0, 1].map(|side: usize| InterferenceBody {
                body: uids[side],
                occurrence: (!every).then(|| bodies[at[side]].occurrence.clone()),
            }),
            every,
            within: OccurrencePath::default(),
            names: at.map(|i| bodies[i].name.clone()),
            note: String::new(),
            extent,
            limits: OverlapLimits::default(),
        })
        .collect())
}

/// Runs `f`, one measurement of the kernel, so that a job's Cancel stops it
/// (mitcad#7910). Unlike [`in_job`], a measurement that was finished all the
/// same is answered: nothing changed the document meanwhile, and a query
/// that gives way to another read would otherwise measure it again.
pub(super) fn measured_in_job<K: Kernel, R>(
    doc: &Document<K>,
    f: impl FnOnce() -> Result<R, ApiError>,
) -> Result<R, ApiError> {
    let Some(monitor) = doc.monitor() else {
        return f();
    };
    let result = doc.kernel().interruptible(monitor, f);
    if result.is_err() && monitor.is_cancelled() {
        return Err(ModelError::Cancelled.into());
    }
    result
}

/// Runs `f`, long operations of the kernel, so that a job's Cancel stops
/// them.
pub(super) fn in_job<K: Kernel, R>(
    doc: &Document<K>,
    f: impl FnOnce() -> R,
) -> Result<R, ApiError> {
    let Some(monitor) = doc.monitor() else {
        return Ok(f());
    };
    let result = doc.kernel().interruptible(monitor, f);
    if monitor.is_cancelled() {
        return Err(ModelError::Cancelled.into());
    }
    Ok(result)
}
