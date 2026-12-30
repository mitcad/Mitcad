// SPDX-License-Identifier: MIT
//! The `threads` query with `linked` (mitcad#6716): the cosmetic threads of
//! the bodies made in other designs (linked designs, library components,
//! derived parts), which the query's own list does not have since their
//! features are elsewhere, with what the view needs to draw them as it
//! draws the design's own. They come from the resolver the `interference`
//! query uses (`document/cosmetic_threads.rs`), each once per body whatever
//! the number of its occurrences.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::Document;
use super::cosmetic_threads::cylinder_on;
use crate::features::thread_table;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::thread_mates::ResolvedThread;
use mitcad_vec3::distance;

impl<K: Kernel> Document<K> {
    /// The cosmetic threads of the linked bodies and derived parts among
    /// `bodies` (None: all of them), in the order of the bodies. A thread
    /// that is not found on its body any more is not listed.
    pub fn linked_threads_json(&self, bodies: Option<&BTreeSet<BodyUid>>) -> Value {
        let shown: BTreeSet<BodyUid> = self
            .bodies()
            .into_iter()
            .map(|body| body.uid)
            .filter(|uid| bodies.is_none_or(|wanted| wanted.contains(uid)))
            .collect();
        let threads = self.linked_threads_on(&shown);
        let mut listed = Vec::new();
        for body in shown {
            for thread in threads.of(body).filter(|thread| thread.modeled.is_none()) {
                listed.push(self.linked_thread_json(body, thread));
            }
        }
        Value::Array(listed)
    }

    fn linked_thread_json(&self, body: BodyUid, thread: &ResolvedThread) -> Value {
        let length = distance(thread.start, thread.end);
        let mut value = json!({
            "feature": body.feature,
            "name": thread.name,
            "body": body,
            "linked": true,
            "standard": thread.basis,
            "designation": thread.designation,
            "class": thread.class,
            "right_handed": thread.right_handed,
            "modeled": false,
            "major_diameter": thread.major,
            "minor_diameter": thread.minor,
            "pitch": thread.pitch,
            "internal": thread.internal,
            "start": thread.start,
            "end": thread.end,
        });
        if let Some(face) = thread.on.first() {
            value["face"] = json!(face);
        }
        if thread.starts > 1 {
            value["starts"] = json!(thread.starts);
            value["lead"] = json!(thread.pitch * f64::from(thread.starts));
        }
        // The face it is on; where that is not known (a body that records
        // no face of it), the crest of its size.
        let mut radius = if thread.internal {
            thread.minor / 2.0
        } else {
            thread.major / 2.0
        };
        // A tapering thread starts at `start` (`cosmetic_threads.rs` turns
        // it so); its table row says how much it tapers and its diameters
        // there.
        if thread.tapers
            && let Some((taper, (major, minor))) =
                thread_table::lookup(thread.basis, &thread.designation)
                    .ok()
                    .and_then(|data| {
                        let start = data
                            .taper_start(thread.internal)
                            .map_or((data.major, data.minor), |(major, minor, _)| (major, minor));
                        Some((data.taper?.per_length, start))
                    })
        {
            // (Those further along where a feature took its first turns,
            // mitcad#7638.)
            let grown = if thread.internal {
                -taper * thread.start_gone
            } else {
                taper * thread.start_gone
            };
            let (major, minor) = (major + grown, minor + grown);
            value["taper"] = json!(taper);
            value["start_major_diameter"] = json!(major);
            value["start_minor_diameter"] = json!(minor);
            value["taper_from_end"] = json!(false);
            // Its cone's far end, when nothing of the face is left.
            radius = if thread.internal {
                minor / 2.0 - taper * length / 2.0
            } else {
                major / 2.0 + taper * length / 2.0
            };
        }
        let on_face = thread.on.iter().find_map(|face| {
            let shape = self.body_shape(body)?;
            cylinder_on(self.kernel(), shape, std::slice::from_ref(face)).flatten()
        });
        value["radius"] = json!(on_face.map_or(radius, |cylinder| cylinder.radius));
        value
    }
}
