// SPDX-License-Identifier: MIT
//! Recognize Threads and their conversion (mitcad#5749): the threads
//! modelled in a body (`thread_recognition.rs`), and those picked turned
//! into cosmetic threads, each a Thread Conversion (the grooves replaced
//! by the plain face, `features/thread_conversion.rs`) and a cosmetic
//! Thread on that face, all in one undo step. A conversion the geometry
//! refuses refuses the whole step: the body stays as it was.

use std::cell::RefCell;
use std::marker::PhantomData;

use super::{Document, ModelError, invalid};
use crate::features::thread_conversion::plain_face;
use crate::features::{FeatureDef, ThreadConversionDef, ThreadStandard, ValueInput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::FeatureStatus;
use crate::thread_recognition::{RecognizedThread, SizeMatch, recognize_threads};
use crate::topo::FaceName;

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
    /// refuses a conversion.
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
            defs.push((
                pick.index,
                conversion,
                size.clone(),
                thread.right_handed,
                thread.internal,
            ));
        }
        let added: RefCell<Vec<FeatureUid>> = RefCell::new(Vec::new());
        self.apply_checked(
            |state| {
                let mut converted = Vec::new();
                for (index, conversion, size, right_handed, internal) in &defs {
                    let made = state.add_feature_in(conversion, None, component)?;
                    added.borrow_mut().push(made.uid);
                    let thread: FeatureDef<ValueInput> = serde_json::from_value(serde_json::json!({
                        "type": "thread",
                        "faces": [{"body": body.to_string(), "face": plain_face(made.uid).to_string()}],
                        "thread": {
                            "standard": size.standard,
                            "designation": size.designation,
                            "right_handed": right_handed,
                        },
                    }))
                    .map_err(|e| invalid(format!("the cosmetic thread: {e}")))?;
                    let cosmetic = state.add_feature_in(&thread, None, component)?;
                    added.borrow_mut().push(cosmetic.uid);
                    converted.push(ConvertedThread {
                        index: *index,
                        conversion: made.uid,
                        thread: cosmetic.uid,
                        standard: size.standard,
                        designation: size.designation.clone(),
                        internal: *internal,
                    });
                }
                Ok(("Convert Threads".to_owned(), converted))
            },
            |_, result| {
                for uid in added.borrow().iter() {
                    if let Some(FeatureStatus::Failed(error)) = result.result(*uid).map(|r| &r.status)
                    {
                        return Err(invalid(error.message.clone()));
                    }
                }
                Ok(())
            },
        )
    }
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
}
