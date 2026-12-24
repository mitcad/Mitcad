// SPDX-License-Identifier: MIT
//! Recognize Threads and their conversion (mitcad#5749): the threads
//! modelled in a body (`thread_recognition.rs`), and those picked turned
//! into cosmetic threads, each a Thread Conversion (the grooves replaced
//! by the plain face, `features/thread_conversion.rs`) and a cosmetic
//! Thread on that face over the thread's measured span, all in one undo
//! step. A conversion the geometry refuses refuses the whole step: the
//! body stays as it was.

use std::cell::RefCell;
use std::marker::PhantomData;

use super::{Document, ModelError, invalid};
use crate::features::thread_conversion::plain_face;
use crate::features::{FeatureDef, ThreadConversionDef, ThreadStandard, ValueInput};
use crate::ids::{BodyUid, FeatureUid};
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

impl<K: Kernel> Document<K> {
    /// The threads modelled in a body at the marker (see
    /// `thread_recognition.rs`); none in a body without any.
    pub fn recognize_threads(&self, body: BodyUid) -> Result<Vec<RecognizedThread>, ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        recognize_threads(self.kernel(), shape)
            .map_err(|e| invalid(format!("the body's threads could not be measured: {e}")))
    }

    /// Turns the picked threads of a body into cosmetic threads (see the
    /// module), in its component, at the marker, in one undo step
    /// `Convert Threads`. Refused, with nothing changed, for a thread with
    /// a problem, one without a certain size and none picked, a size that
    /// does not fit it, a thread picked twice, and when the geometry
    /// refuses a conversion. The cosmetic thread covers the thread's
    /// measured span on the plain face (mitcad#5978), not a plain stretch
    /// of the bore or shaft the plain face joined beside it.
    pub fn convert_threads(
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
        let threads = self.recognize_threads(body)?;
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
            let conversion: FeatureDef<ValueInput> =
                FeatureDef::ThreadConversion(ThreadConversionDef {
                    body,
                    faces,
                    origin: thread.start,
                    direction: thread.direction,
                    length: thread.length,
                    diameter,
                    groove_diameter,
                    values: PhantomData,
                });
            defs.push(Planned {
                index: pick.index,
                conversion,
                size: size.clone(),
                right_handed: thread.right_handed,
                internal: thread.internal,
                span: (thread.start, thread.end),
            });
        }
        // The conversions first: the plain faces they leave are measured
        // for the cosmetic threads, which then go on them in the same undo
        // step. Whatever is refused takes the conversions back.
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
                for planned in &defs {
                    let added = state.add_feature_in(&planned.conversion, None, component)?;
                    made.borrow_mut().push(added.uid);
                }
                Ok(("Convert Threads".to_owned(), ()))
            },
            |_, result| failed(&made.borrow(), result),
        )?;
        let made = made.into_inner();
        let threads = self.cosmetic_threads(body, &made, &defs);
        let added: RefCell<Vec<FeatureUid>> = RefCell::new(Vec::new());
        let result = threads.and_then(|threads| {
            self.apply_checked(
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
            )
        });
        match result {
            Ok(converted) => {
                self.merge_undo(depth, "Convert Threads");
                Ok(converted)
            }
            Err(error) => {
                // The conversions go again, not kept for Redo.
                self.try_undo_dropping()?;
                Err(error)
            }
        }
    }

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
    ) -> Result<Vec<FeatureDef<ValueInput>>, ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid(format!("no body {body} at the timeline marker")))?;
        let mut threads = Vec::new();
        for (conversion, planned) in made.iter().zip(defs) {
            let face = plain_face(*conversion);
            let cylinder = self.kernel().face_cylinder(shape, &face).map_err(|e| {
                invalid(format!(
                    "the plain face of the converted thread could not be measured: {e}"
                ))
            })?;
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

/// A thread to convert, planned: its index, its conversion, the size it
/// gets, its hand and side, and its measured span on the axis (start, end).
struct Planned {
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
    use super::ThreadPick;
    use crate::Document;
    use crate::ids::BodyUid;
    use crate::testing::MockKernel;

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

    /// The cosmetic thread's part of its plain face (mitcad#5978): the
    /// whole face when the span reaches both its ends (within a tenth of a
    /// pitch), else the span from the face's low end, whichever way the
    /// span and the face's axis point.
    #[test]
    fn the_cosmetic_thread_covers_the_threads_span_on_its_plain_face() {
        use super::span_part;
        use crate::kernel::{Axis, Cylinder};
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
