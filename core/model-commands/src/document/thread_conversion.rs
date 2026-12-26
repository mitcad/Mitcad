// SPDX-License-Identifier: MIT
//! Recognize Threads and their conversion (mitcad#5749): the threads
//! modelled in a body (`thread_recognition.rs`), and those picked turned
//! into cosmetic threads, each a Thread Conversion (the grooves replaced
//! by the plain face, `features/thread_conversion.rs`) and a cosmetic
//! Thread on that face over the thread's measured span, all in one undo
//! step. A conversion the geometry refuses refuses the whole step: the
//! body, Undo and Redo stay as they were. Recognize Threads says so beforehand
//! (mitcad#6561): it tries each thread's conversion on the body, and gives
//! the reason of one that is refused as the thread's problem. What a try
//! made is kept (mitcad#6806, `TriedConversions`): Recognize Threads asked
//! again on the same body, and the conversion after it, take it.

#[allow(unused_imports)]
use crate::ops::*;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::time::Instant;

use super::{Document, ModelError, invalid};
use crate::features::thread_conversion::plain_face;
use crate::features::{FeatureDef, ThreadConversionDef, ThreadStandard, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{Cylinder, Kernel};
use crate::recompute::{FeatureStatus, Recomputed};
use crate::thread_recognition::{RecognizedThread, SizeMatch, recognize_threads};
use crate::topo::FaceName;
use mitcad_vec3::{dot, sub};

/// A recognised thread to convert: its index in the body's list, and the
/// size it gets when it matched several (or when another one is wanted);
/// None takes the size it matched.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadPick {
    pub index: usize,
    pub size: Option<(ThreadStandard, String)>,
}

/// A thread converted: the two features made and the size it got.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedThread {
    pub index: usize,
    pub conversion: FeatureUid,
    pub thread: FeatureUid,
    pub standard: ThreadStandard,
    pub designation: String,
    pub internal: bool,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ThreadConversionCommands<K: Kernel> {
    /// The threads modelled in a body at the marker (see
    /// `thread_recognition.rs`); none in a body without any. A thread
    /// without a problem of its own whose grooves the geometry cannot
    /// replace has the reason as its problem: its conversion is tried on
    /// the body, which stays as it is (mitcad#6561). That takes about as
    /// long as converting them, the first time: a cancel of the document's
    /// monitor stops it ([`ModelError::Cancelled`]). A conversion that can
    /// be made is not tried again while the body stays as it is, and the
    /// first thread converted takes the body its try made (mitcad#6806).
    fn recognize_threads(&self, body: BodyUid) -> Result<Vec<RecognizedThread>, ModelError>;

    /// Turns the picked threads of a body into cosmetic threads (see the
    /// module), in its component, at the marker, in one undo step
    /// `Convert Threads`. Refused, with nothing changed, for a thread with
    /// a problem, one without a certain size and none picked, a size that
    /// does not fit it, a thread picked twice, and when the geometry
    /// refuses a conversion. The cosmetic thread covers the thread's
    /// measured span on the plain face (mitcad#5978), not a plain stretch
    /// of the bore or shaft the plain face joined beside it.
    fn convert_threads(
        &mut self,
        body: BodyUid,
        picks: &[ThreadPick],
    ) -> Result<Vec<ConvertedThread>, ModelError>;
}

impl<K: Kernel> ThreadConversionCommands<K> for Document<K> {
    fn recognize_threads(&self, body: BodyUid) -> Result<Vec<RecognizedThread>, ModelError> {
        let mut threads = self.measured_threads(body)?;
        for thread in &mut threads {
            if thread.problems.is_empty()
                && let Some(why) = self.conversion_problem(body, thread)?
            {
                thread.problems.push(why);
            }
        }
        Ok(threads)
    }

    fn convert_threads(
        &mut self,
        body: BodyUid,
        picks: &[ThreadPick],
    ) -> Result<Vec<ConvertedThread>, ModelError> {
        if picks.is_empty() {
            return Err(invalid("no thread picked to convert"));
        }
        let component = self
            .body_component(body)
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        self.state.editable(component)?;
        // (Not tried first: the step below makes the conversions, and a
        // refusal there takes it back.)
        let threads = self.measured_threads(body)?;
        let mut planned: Vec<(&ThreadPick, &RecognizedThread, SizeMatch)> = Vec::new();
        for pick in picks {
            if planned.iter().any(|(p, _, _)| p.index == pick.index) {
                return Err(invalid("a thread is picked more than once"));
            }
            let thread = threads.get(pick.index).ok_or_else(|| {
                invalid(format!(
                    "the body has no thread {} (it has {})",
                    pick.index,
                    threads.len()
                ))
            })?;
            if let Some(problem) = thread.problems.first() {
                return Err(invalid(format!(
                    "the thread cannot be converted: {problem}"
                )));
            }
            let size = match &pick.size {
                Some((standard, designation)) => thread
                    .sizes
                    .iter()
                    .find(|s| s.standard == *standard && s.designation == *designation)
                    .cloned()
                    .ok_or_else(|| {
                        invalid(format!(
                            "the size {designation} does not fit the thread's diameter and pitch"
                        ))
                    })?,
                None => match thread.matched_size() {
                    Some(size) => size.clone(),
                    None if thread.sizes.is_empty() => {
                        return Err(invalid(
                            "no size of the thread table fits the thread's diameter and pitch",
                        ));
                    }
                    None => {
                        let names: Vec<&str> = thread
                            .sizes
                            .iter()
                            .map(|s| s.designation.as_str())
                            .collect();
                        return Err(invalid(format!(
                            "the thread's size is not certain: choose one of {}",
                            names.join(", ")
                        )));
                    }
                },
            };
            planned.push((pick, thread, size));
        }
        let mut defs = Vec::new();
        for (pick, thread, size) in &planned {
            let conversion: FeatureDef<ValueInput> =
                FeatureDef::ThreadConversion(conversion_of(body, thread, size)?);
            defs.push(Planned {
                index: pick.index,
                conversion,
                size: size.clone(),
                right_handed: thread.right_handed,
                internal: thread.internal,
                span: (thread.start, thread.end),
            });
        }
        self.all_or_nothing(|doc| doc.convert_planned(body, component, &defs))
    }
}

/// This crate's own part of the methods above.
pub(crate) trait ThreadConversionOps<K: Kernel> {
    /// The threads modelled in a body as they are measured, their
    /// conversions not tried.
    fn measured_threads(&self, body: BodyUid) -> Result<Vec<RecognizedThread>, ModelError>;

    /// Why the thread's conversion would be refused, None when it would be
    /// made (mitcad#6561): the conversion the command makes, tried on the
    /// body with the size the thread matched. One that matched several has
    /// a problem only when none of them can be made; one without a size has
    /// nothing to try. A cancelled try is no answer.
    fn conversion_problem(
        &self,
        body: BodyUid,
        thread: &RecognizedThread,
    ) -> Result<Option<String>, ModelError>;

    /// The body `shape` as the conversion would leave it as `feature`, the
    /// thread's plain face made; the error the conversion would end in.
    fn try_conversion(
        &self,
        shape: &K::Shape,
        feature: FeatureUid,
        conversion: &ThreadConversionDef,
    ) -> Result<K::Shape, String>;

    /// The plain face the conversion `made` left on the shape, measured.
    fn plain_cylinder(&self, shape: &K::Shape, made: FeatureUid) -> Result<Cylinder, ModelError>;

    /// The steps of [`Document::convert_threads`]. The conversions first:
    /// the plain faces they leave are measured for the cosmetic threads,
    /// which then go on them in the same undo step. Whatever is refused or
    /// cancelled takes the conversions back.
    fn convert_planned(
        &mut self,
        body: BodyUid,
        component: ComponentUid,
        defs: &[Planned],
    ) -> Result<Vec<ConvertedThread>, ModelError>;

    /// The cosmetic threads of the conversions `made` (their plain faces on
    /// the body at the marker), each over its thread's measured span
    /// (mitcad#5978): the plain face may run on past it, where it joined a
    /// plain stretch of the bore or shaft beside the thread, and the
    /// cosmetic thread covers the thread's own span only. An end of the span
    /// within [`SPAN_END`] of the face's end takes the face's end, and a
    /// span that reaches both is the whole face.
    fn cosmetic_threads(
        &self,
        body: BodyUid,
        made: &[FeatureUid],
        defs: &[Planned],
    ) -> Result<Vec<FeatureDef<ValueInput>>, ModelError>;
}

impl<K: Kernel> ThreadConversionOps<K> for Document<K> {
    fn measured_threads(&self, body: BodyUid) -> Result<Vec<RecognizedThread>, ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        recognize_threads(self.kernel(), shape)
            .map_err(|e| invalid(format!("the body's threads could not be measured: {e}")))
    }

    fn conversion_problem(
        &self,
        body: BodyUid,
        thread: &RecognizedThread,
    ) -> Result<Option<String>, ModelError> {
        let sizes = match thread.matched_size() {
            Some(size) => std::slice::from_ref(size),
            None => thread.sizes.as_slice(),
        };
        let (shape, version) = self
            .body_shape(body)
            .zip(self.body_version(body))
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        // The new faces named after the feature a conversion would add now,
        // so that it can take the body made here as it is (mitcad#6806).
        let feature = self.next_feature_uid();
        let kept = &self.cache.tried_conversions;
        let mut problem = None;
        for size in sizes {
            let conversion: ThreadConversionDef = match conversion_of(body, thread, size) {
                Ok(conversion) => conversion,
                Err(why) => {
                    problem = problem.or(Some(why.to_string()));
                    continue;
                }
            };
            let key = conversion.tried_key(feature, version);
            if kept.known(key) {
                return Ok(None);
            }
            let start = Instant::now();
            let tried = || self.try_conversion(shape, feature, &conversion);
            let tried = match self.monitor() {
                Some(monitor) => {
                    let tried = self.kernel().interruptible(monitor, tried);
                    if monitor.is_cancelled() {
                        return Err(ModelError::Cancelled);
                    }
                    tried
                }
                None => tried(),
            };
            match tried {
                Ok(plain) => {
                    let bytes = self.kernel().shape_memory(&plain);
                    kept.keep(version, key, plain, bytes, start.elapsed());
                    return Ok(None);
                }
                Err(why) => problem = problem.or(Some(why)),
            }
        }
        Ok(problem)
    }

    fn try_conversion(
        &self,
        shape: &K::Shape,
        feature: FeatureUid,
        conversion: &ThreadConversionDef,
    ) -> Result<K::Shape, String> {
        let plain = conversion.with_plain_face(self.kernel(), feature, shape, &conversion.faces)?;
        self.plain_cylinder(&plain, feature)
            .map_err(|e| e.to_string())?;
        Ok(plain)
    }

    fn plain_cylinder(&self, shape: &K::Shape, made: FeatureUid) -> Result<Cylinder, ModelError> {
        self.kernel()
            .face_cylinder(shape, &plain_face(made))
            .map_err(|e| {
                invalid(format!(
                    "the plain face of the converted thread could not be measured: {e}"
                ))
            })
    }

    fn convert_planned(
        &mut self,
        body: BodyUid,
        component: ComponentUid,
        defs: &[Planned],
    ) -> Result<Vec<ConvertedThread>, ModelError> {
        let depth = self.undo_depth();
        let failed = |added: &[FeatureUid], result: &Recomputed<K::Shape>| {
            for uid in added {
                if let Some(FeatureStatus::Failed(error)) = result.result(*uid).map(|r| &r.status) {
                    return Err(invalid(error.message.clone()));
                }
            }
            Ok(())
        };
        let made: RefCell<Vec<FeatureUid>> = RefCell::new(Vec::new());
        self.apply_checked(
            |state| {
                for planned in defs {
                    let added = state.add_feature_in(&planned.conversion, None, component)?;
                    made.borrow_mut().push(added.uid);
                }
                Ok(("Convert Threads".to_owned(), ()))
            },
            |_, result| failed(&made.borrow(), result),
        )?;
        let made = made.into_inner();
        let threads = self.cosmetic_threads(body, &made, defs)?;
        let added: RefCell<Vec<FeatureUid>> = RefCell::new(Vec::new());
        let converted = self.apply_checked(
            |state| {
                let mut converted = Vec::new();
                for ((planned, conversion), thread) in defs.iter().zip(&made).zip(&threads) {
                    let cosmetic = state.add_feature_in(thread, None, component)?;
                    added.borrow_mut().push(cosmetic.uid);
                    converted.push(ConvertedThread {
                        index: planned.index,
                        conversion: *conversion,
                        thread: cosmetic.uid,
                        standard: planned.size.standard,
                        designation: planned.size.designation.clone(),
                        internal: planned.internal,
                    });
                }
                Ok(("Convert Threads".to_owned(), converted))
            },
            |_, result| failed(&added.borrow(), result),
        )?;
        self.merge_undo(depth, "Convert Threads");
        Ok(converted)
    }

    fn cosmetic_threads(
        &self,
        body: BodyUid,
        made: &[FeatureUid],
        defs: &[Planned],
    ) -> Result<Vec<FeatureDef<ValueInput>>, ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        let mut threads = Vec::new();
        for (conversion, planned) in made.iter().zip(defs) {
            let face = plain_face(*conversion);
            let cylinder = self.plain_cylinder(shape, *conversion)?;
            let part = span_part(&cylinder, planned.span, planned.size.pitch);
            let mut thread = serde_json::json!({
                "type": "thread",
                "faces": [{"body": body.to_string(), "face": face.to_string()}],
                "thread": {
                    "standard": planned.size.standard,
                    "designation": planned.size.designation,
                    "right_handed": planned.right_handed,
                },
            });
            if let Some((length, offset)) = part {
                thread["length"] = serde_json::json!(length);
                thread["offset"] = serde_json::json!(offset);
                thread["location"] = serde_json::json!("low_end");
            }
            threads.push(
                serde_json::from_value(thread)
                    .map_err(|e| invalid(format!("the cosmetic thread: {e}")))?,
            );
        }
        Ok(threads)
    }
}

/// The conversion of a recognised thread of the body to a size: its faces
/// replaced by the plain face, at an internal thread's minor diameter, at
/// an external one's major diameter.
fn conversion_of<P>(
    body: BodyUid,
    thread: &RecognizedThread,
    size: &SizeMatch,
) -> Result<ThreadConversionDef<P>, ModelError> {
    let faces = thread
        .faces
        .iter()
        .map(|name| {
            name.parse::<FaceName>()
                .map_err(|_| invalid("a face of the thread has no usable name"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (diameter, groove_diameter) = if thread.internal {
        (size.minor_diameter, thread.major_diameter)
    } else {
        (size.major_diameter, thread.minor_diameter)
    };
    Ok(ThreadConversionDef {
        body,
        faces,
        origin: thread.start,
        direction: thread.direction,
        length: thread.length,
        diameter,
        groove_diameter,
        values: PhantomData,
    })
}

/// A thread to convert, planned: its index, its conversion, the size it
/// gets, its hand and side, and its measured span on the axis (start, end).
pub(crate) struct Planned {
    index: usize,
    conversion: FeatureDef<ValueInput>,
    size: SizeMatch,
    right_handed: bool,
    internal: bool,
    span: ([f64; 3], [f64; 3]),
}

/// How near the end of its plain face an end of a thread's span may lie
/// and be taken as reaching it, in pitches, and at least [`SPAN_END_MM`]:
/// the span is measured on the mesh of the flanks, which ends within a few
/// hundredths of a millimetre of the face's end. A plain stretch a tenth
/// of a pitch long or longer stays without the thread.
const SPAN_END: f64 = 0.1;
const SPAN_END_MM: f64 = 0.05;

/// The part of a plain face (`cylinder`) a thread's span (`start`, `end` on
/// its axis) covers, as a cosmetic thread's length and offset from the
/// face's low end (see [`Document::cosmetic_threads`]); None for the whole
/// face.
fn span_part(cylinder: &Cylinder, span: ([f64; 3], [f64; 3]), pitch: f64) -> Option<(f64, f64)> {
    let along = |p: [f64; 3]| dot(sub(p, cylinder.axis.origin), cylinder.axis.direction);
    let (a, b) = (along(span.0), along(span.1));
    let near = (SPAN_END * pitch).max(SPAN_END_MM);
    let from = a.min(b);
    let to = a.max(b);
    let from = if from <= near { 0.0 } else { from };
    let to = if to >= cylinder.length - near {
        cylinder.length
    } else {
        to
    };
    let whole = from <= 0.0 && to >= cylinder.length;
    (!whole && to > from).then_some((to - from, from))
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use std::f64::consts::TAU;
    use std::sync::Arc;
    use std::time::Duration;

    use mitcad_vec3::{norm, scale};
    use serde_json::json;

    use super::{ThreadPick, conversion_of, plain_face};
    use crate::Document;
    use crate::ModelError;
    use crate::datum::SurfaceGeometry;
    use crate::exchange::FaceMeshes;
    use crate::features::thread_conversion::TriedConversions;
    use crate::features::{FeatureDef, ThreadConversionDef, ValueInput};
    use crate::ids::{BodyUid, FeatureUid};
    use crate::kernel::{Axis, Cylinder};
    use crate::monitor::RecomputeMonitor;
    use crate::test_support::{def, fails_and_leaves_redo, undo_a_step};
    use crate::testing::MockKernel;
    use crate::topo::FaceName;

    /// The command refuses what it cannot do before anything changes.
    #[test]
    fn nothing_picked_or_no_body_is_refused() {
        let mut doc = Document::new(MockKernel::default());
        let body: BodyUid = "F1.b0".parse().unwrap();
        let error = doc.convert_threads(body, &[]).unwrap_err().to_string();
        assert!(error.contains("no thread picked"), "{error}");
        let pick = ThreadPick {
            index: 0,
            size: None,
        };
        let error = doc.convert_threads(body, &[pick]).unwrap_err().to_string();
        assert!(error.contains("no body"), "{error}");
        assert!(doc.recognize_threads(body).is_err());
    }

    /// An M10x1.5 shaft's grooves as a mesh of one face: 8 turns of the
    /// basic profile about Z from z 0, the normals out of the material.
    fn m10_grooves() -> FaceMeshes {
        let (lead, depth) = (1.5, 0.541266 * 1.5);
        let h = lead / TAU;
        let slope = depth / (0.3125 * lead);
        let mut mesh = FaceMeshes::default();
        for k in 0..8 * 36 {
            let angle = TAU * f64::from(k) / 36.0;
            let (sin, cos) = angle.sin_cos();
            for j in 0..32 {
                // A flat crest P/8 wide, a flank, a flat root P/4 wide and
                // the other flank.
                let phase = f64::from(j) / 32.0;
                let (r, slope) = if phase < 0.125 {
                    (5.0, 0.0)
                } else if phase < 0.4375 {
                    (5.0 - (phase - 0.125) / 0.3125 * depth, -slope)
                } else if phase < 0.6875 {
                    (5.0 - depth, 0.0)
                } else {
                    (5.0 - depth + (phase - 0.6875) / 0.3125 * depth, slope)
                };
                let n = [r, slope * h, -slope * r];
                let n = scale(n, 1.0 / norm(n));
                mesh.vertices
                    .push([r * cos, r * sin, phase * lead + h * angle]);
                mesh.normals
                    .push([n[0] * cos - n[1] * sin, n[0] * sin + n[1] * cos, n[2]]);
            }
        }
        // (The samples are the triangles' vertices, wherever they lie.)
        let count = mesh.vertices.len() as u32;
        mesh.triangles = (0..count).map(|v| [v, v, v]).collect();
        // The rod's faces: its bottom, its top and its grooves.
        mesh.face_triangles = vec![0, 0, count];
        mesh
    }

    /// A rod with the M10x1.5 grooves of [`m10_grooves`] and the feature
    /// that converts them next: a mock whose replaced face is a cylinder.
    fn grooved_rod() -> (Document<MockKernel>, FeatureUid, FeatureUid) {
        let mut doc = Document::new(MockKernel::default());
        let rod = doc
            .add_feature(
                &def(json!({"type": "cylinder", "plane": "xy", "center": [0, 0],
                    "diameter": 10, "height": 30, "operation": "new_body"})),
                None,
            )
            .unwrap()
            .uid;
        let body = BodyUid::new(rod, 0);
        let history = doc.body_shape(body).unwrap().history.clone();
        let made = FeatureUid(rod.0 + 1);
        let kernel = doc.kernel();
        kernel.lists_geometry.set(true);
        kernel.measures.set(true);
        kernel.replaces_faces.set(true);
        kernel
            .shape_face_meshes
            .borrow_mut()
            .insert(history, m10_grooves());
        let cylinder = SurfaceGeometry::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        };
        {
            let mut surfaces = kernel.stored_surfaces.borrow_mut();
            let grooves = SurfaceGeometry::Other {
                kind: "bspline".to_owned(),
            };
            surfaces.insert(format!("{rod}:side0"), grooves);
            // The plain shank beside the thread gives the plain face.
            surfaces.insert(format!("{rod}:top"), cylinder.clone());
            surfaces.insert(format!("{made}:replace({rod}:side0)"), cylinder);
        }
        kernel.face_cylinders.borrow_mut().insert(
            plain_face(made).to_string(),
            Cylinder {
                axis: Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 5.0,
                length: 30.0,
                internal: false,
            },
        );
        (doc, rod, made)
    }

    /// The grooves are replaced once (mitcad#6806): Recognize Threads asked
    /// again on the same body, and the conversion after it, take what the
    /// first try made; a cancelled try is not kept, nor one once the memory
    /// cache is cleared. The conversion's time is what the try took, by
    /// which the result store knows what it saves.
    #[test]
    fn a_tried_conversion_is_kept_for_the_conversion() {
        let (mut doc, rod, made) = grooved_rod();
        let body = BodyUid::new(rod, 0);

        let monitor = Arc::new(RecomputeMonitor::new());
        *doc.kernel().cancel_on.borrow_mut() = Some(("replace_faces", monitor.clone()));
        doc.set_monitor(Some(monitor));
        let stopped = doc.recognize_threads(body);
        assert!(matches!(stopped, Err(ModelError::Cancelled)), "{stopped:?}");
        doc.set_monitor(None);
        doc.kernel().cancel_on.borrow_mut().take();
        assert_eq!(doc.kernel().count("replace_faces"), 1);

        let threads = doc.recognize_threads(body).unwrap();
        assert_eq!(threads.len(), 1, "{threads:?}");
        assert!(threads[0].problems.is_empty(), "{:?}", threads[0].problems);
        assert_eq!(doc.kernel().count("replace_faces"), 2);
        assert_eq!(doc.recognize_threads(body).unwrap(), threads);
        assert_eq!(doc.kernel().count("replace_faces"), 2);

        let size = threads[0].matched_size().unwrap().clone();
        let tried: ThreadConversionDef = conversion_of(body, &threads[0], &size).unwrap();
        let key = tried.tried_key(made, doc.body_version(body).unwrap());
        let (_, took) = doc.cache.tried_conversions.plain(key).unwrap();
        let conversion: FeatureDef<ValueInput> =
            FeatureDef::ThreadConversion(conversion_of(body, &threads[0], &size).unwrap());
        assert_eq!(doc.add_feature(&conversion, None).unwrap().uid, made);
        assert_eq!(doc.kernel().count("replace_faces"), 2);
        let result = doc.last_result().result(made).unwrap();
        assert!(result.status.is_ok(), "{:?}", result.status);
        assert!(result.output.as_ref().unwrap().time >= took);
        let plain = &doc.body_shape(body).unwrap().faces;
        assert!(plain.contains(&plain_face(made)), "{plain:?}");

        // Undone, the body is the one it was tried on.
        doc.undo().unwrap();
        assert_eq!(doc.recognize_threads(body).unwrap(), threads);
        assert_eq!(doc.kernel().count("replace_faces"), 2);
        doc.clear_memory_cache();
        assert_eq!(doc.recognize_threads(body).unwrap(), threads);
        assert_eq!(doc.kernel().count("replace_faces"), 3);
    }

    /// Many threads' tried conversions keep to their room (mitcad#6806):
    /// the first body whatever its size, the others while they fit, each
    /// still known; another body's take their place.
    #[test]
    fn tried_conversions_keep_to_their_room() {
        let kept = TriedConversions::default();
        let took = Duration::from_millis(1);
        let half = 40 * 1024 * 1024;
        for (key, bytes) in [(1, 1 << 40), (2, half), (3, half)] {
            kept.keep(7, key, format!("body {key}"), bytes, took);
        }
        assert_eq!(kept.plain(1), Some(("body 1".to_owned(), took)));
        assert_eq!(kept.plain(2), Some(("body 2".to_owned(), took)));
        assert_eq!(kept.plain(3), None);
        assert!(kept.known(3) && !kept.known(4));
        kept.keep(8, 4, "body 4".to_owned(), half, took);
        assert!(kept.known(4) && !kept.known(1));
    }

    /// Recognize Threads tries the conversion (mitcad#6561): a thread whose
    /// grooves can be replaced has no problem; one whose replacement takes
    /// a face of the part with it has the reason the command refuses it
    /// with, and nothing changes.
    #[test]
    fn a_thread_that_cannot_be_converted_says_why_before() {
        let (mut doc, rod, _) = grooved_rod();
        let body = BodyUid::new(rod, 0);
        let threads = doc.recognize_threads(body).unwrap();
        assert_eq!(threads.len(), 1, "{threads:?}");
        assert_eq!(threads[0].matched_size().unwrap().designation, "M10x1.5");
        assert!(threads[0].problems.is_empty(), "{:?}", threads[0].problems);

        // (The mock changes what a replacement does; the try is made again.)
        doc.clear_memory_cache();
        // The replacement takes the rod's end face with it.
        let end = FaceName::new(rod, "bottom", None);
        doc.kernel().replace_loses.borrow_mut().push(end.clone());
        let threads = doc.recognize_threads(body).unwrap();
        let lost = "a face beside the grooves would be lost";
        assert_eq!(threads[0].problems.len(), 1, "{:?}", threads[0].problems);
        assert!(
            threads[0].problems[0].contains(lost),
            "{:?}",
            threads[0].problems
        );
        assert_eq!(threads[0].matched_size().unwrap().designation, "M10x1.5");
        let depth = doc.undo_depth();
        let pick = ThreadPick {
            index: 0,
            size: None,
        };
        let error = doc.convert_threads(body, &[pick]).unwrap_err().to_string();
        assert!(error.contains(lost), "{error}");
        assert_eq!(doc.undo_depth(), depth);
        assert!(doc.body_shape(body).unwrap().faces.contains(&end));
    }

    /// Convert Threads that fails after its conversions, the plain face
    /// they left not measurable for the cosmetic thread or the command
    /// cancelled then: the conversions go, though the monitor is cancelled,
    /// and Redo offers the user's step (mitcad#6786).
    #[test]
    fn a_conversion_whose_cosmetic_thread_fails_leaves_redo() {
        let pick = ThreadPick {
            index: 0,
            size: None,
        };

        let (mut doc, rod, made) = grooved_rod();
        let body = BodyUid::new(rod, 0);
        let made = plain_face(made).to_string();
        let measured = doc.kernel().face_cylinders.borrow_mut().remove(&made);
        assert!(measured.is_some(), "{made}");
        undo_a_step(&mut doc);
        let error = fails_and_leaves_redo(&mut doc, |doc| {
            doc.convert_threads(body, std::slice::from_ref(&pick))
        });
        assert!(error.contains("could not be measured"), "{error}");

        let (mut doc, rod, _) = grooved_rod();
        let body = BodyUid::new(rod, 0);
        undo_a_step(&mut doc);
        let error = fails_and_leaves_redo(&mut doc, |doc| {
            let monitor = Arc::new(RecomputeMonitor::new());
            monitor.cancel_after(1);
            doc.set_monitor(Some(monitor));
            doc.convert_threads(body, &[pick])
        });
        assert_eq!(error, ModelError::Cancelled.to_string());
    }

    /// The cosmetic thread's part of its plain face (mitcad#5978): the
    /// whole face when the span reaches both its ends (within a tenth of a
    /// pitch), else the span from the face's low end, whichever way the
    /// span and the face's axis point.
    #[test]
    fn the_cosmetic_thread_covers_the_threads_span_on_its_plain_face() {
        use super::span_part;
        // A bore of 20 along -z from z 10: its low end at z -10.
        let bore = Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, -10.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 2.458734,
            length: 20.0,
            internal: true,
        };
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-9;
        // Over the whole bore, the span's ends a few hundredths short.
        assert_eq!(
            span_part(&bore, ([0.0, 0.0, 9.97], [0.0, 0.0, -9.96]), 1.0),
            None
        );
        // The upper 12: from 8 above the low end, 12 long.
        let (length, offset) = span_part(&bore, ([0.0, 0.0, 9.99], [0.0, 0.0, -2.0]), 1.0).unwrap();
        assert!(
            close(length, 12.0) && close(offset, 8.0),
            "{length} {offset}"
        );
        // A plain stretch of 0.6 at the low end stays without the thread.
        let (length, offset) = span_part(&bore, ([0.0, 0.0, -9.4], [0.0, 0.0, 10.0]), 1.0).unwrap();
        assert!(
            close(length, 19.4) && close(offset, 0.6),
            "{length} {offset}"
        );
    }
}
