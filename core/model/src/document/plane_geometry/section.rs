// SPDX-License-Identifier: MIT
//! Where a sketch's plane cuts the visible bodies (mitcad#2324): the curves
//! of the section, each with the face it lies on, in sketch coordinates, as
//! `sketch.project` with `section` makes them of that face. What the
//! drawing tools snap to besides the body edges in the plane: a point on a
//! section curve, its ends and the centre of a circle or arc, projected
//! (the face's section, linked) only when a point is placed there. The
//! bodies are those of the `plane_geometry` query (the visible ones before
//! the sketch, other components' where the design policy lets the sketch
//! reference them); a body whose box the plane does not cross is not cut.
//!
//! The application reads the section in the background and lets it give
//! way to the user's next edit (mitcad#4098): a cancel stops the read
//! between bodies and inside a body's section (the kernel's call runs under
//! the job's monitor, [`Kernel::interruptible`]), and each body's section is
//! kept once made ([`SectionCache`]), so the next read goes on from where
//! the cancelled one stopped and a slow section of a large assembly
//! completes over a few edits instead of never.
//!
//! A cancel cannot stop the geometry kernel inside one face's intersection
//! with the plane (OCCT's face/face intersection takes no progress range),
//! so one slow face held each edit for that face's whole time (mitcad#4163).
//! The body's section therefore runs as a call that goes on past the cancel
//! ([`Kernel::continued_section_curves`], `crate::abandon::continued`): over
//! a detached copy of the body, on a thread of its own, while the read
//! waits for it; the read gives way within milliseconds of a cancel, and
//! the next read of the same body and plane takes the section when it is
//! done, however many edits it outlasts.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use mitcad_vec3::cross;

use super::{Document, ModelError};
use super::{Inputs, PlaneItem, PlaneShape, Seen, box_reach, off_plane, unit};
use crate::abandon::{ContinuedKey, new_continued_reader};
use crate::datum::DatumPlane;
use crate::fingerprint::Fingerprint;
use crate::ids::FeatureUid;
use crate::kernel::{BoundingBox, Kernel, KernelError, SectionCurve};
use crate::sketch::project::{Projected, project, section_plane, transform_curve};
use crate::topo::TopoName;

/// The sections of single bodies made by the reads of sketch sections
/// (mitcad#4098), each by what it was made from ([`section_key`]: the body,
/// the version of its shape and the plane where it is cut, in the body's
/// own coordinates). A side cache of the document: it changes no state. A
/// read keeps what it made, also when a cancel stops it, and drops the
/// sections it no longer needs: those of bodies changed, moved against the
/// plane, hidden or no longer crossing it, and of another plane.
pub(crate) struct SectionCache {
    kept: Mutex<HashMap<u128, Arc<Vec<SectionCurve>>>>,
    /// The document's reader of the kernel's sections that go on past a
    /// cancel (mitcad#4163, [`Kernel::continued_section_curves`]): a
    /// section a cancelled read left running is the next read's.
    reader: u64,
}

impl Default for SectionCache {
    fn default() -> Self {
        Self {
            kept: Mutex::default(),
            reader: new_continued_reader(),
        }
    }
}

impl SectionCache {
    fn kept(&self) -> std::sync::MutexGuard<'_, HashMap<u128, Arc<Vec<SectionCurve>>>> {
        match self.kept.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn get(&self, key: u128) -> Option<Arc<Vec<SectionCurve>>> {
        self.kept().get(&key).cloned()
    }

    fn put(&self, key: u128, pieces: Arc<Vec<SectionCurve>>) {
        self.kept().insert(key, pieces);
    }

    /// Keeps only the sections of `wanted`.
    fn retain(&self, wanted: &HashSet<u128>) {
        self.kept().retain(|key, _| wanted.contains(key));
    }
}

/// What a body's section is made from: the body, the version of its shape
/// (a changed shape has another) and the plane in the body's coordinates
/// (a sketch plane moved, or the body's occurrence moved against it, gives
/// another).
fn section_key<S>(body: &Seen<'_, S>, local: &DatumPlane) -> u128 {
    let mut key = Fingerprint::new("plane_section");
    key.str(&body.body.to_string()).u128(body.version);
    for v in [local.origin, local.x_axis, local.y_axis] {
        for x in v {
            key.f64(x);
        }
    }
    key.finish()
}

impl<K: Kernel> Document<K> {
    /// The curves where the plane of `sketch` cuts the visible bodies before
    /// it (the `plane_geometry` query with `section`), in sketch
    /// coordinates, each as a [`PlaneItem`] whose `source` is the face it
    /// lies on (the `source` of `sketch.project` with `section`): a line,
    /// circle, arc, ellipse or B-spline per piece, as
    /// [`Kernel::section_curves`] gives the body's section. Only bodies
    /// whose bounding box the plane crosses are cut. Pieces on faces without
    /// names, and B-splines joined across faces (no single face's section
    /// gives them), are left out: nothing could follow them. A body the
    /// kernel cannot cut gives nothing. A job that reads it in the
    /// background stops at a cancel between bodies and inside a body's
    /// section (mitcad#4098); the sections of the bodies it finished are
    /// kept for the next read ([`SectionCache`]).
    pub fn plane_section(&self, sketch: FeatureUid) -> Result<Vec<PlaneItem>, ModelError> {
        let Inputs { frame, seen, .. } = self.plane_inputs(sketch)?;
        let normal = unit(cross(frame.x_axis, frame.y_axis));
        let plane = DatumPlane {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        };
        let kernel = &self.kernel;
        let monitor = self.monitor();
        let cancelled = || monitor.is_some_and(|m| m.is_cancelled());
        // The bodies the plane can cut, each with the plane where it is
        // (the sketch's plane moved back by the link) and the key of its
        // section.
        let mut cut = Vec::new();
        for body in &seen {
            if cancelled() {
                return Err(ModelError::Cancelled);
            }
            let to_sketch = body.to_sketch.as_ref();
            let reaches = |b: &BoundingBox| {
                let (low, high, diagonal) = box_reach(b, to_sketch, frame.origin, normal);
                !off_plane(low, high, diagonal.max(1.0))
            };
            // The cheap enclosing box first, as for the edges in the plane;
            // the tight one only for a body that can reach the plane.
            let crosses = match kernel.enclosing_box(body.shape) {
                Ok(Some(b)) if !reaches(&b) => false,
                // Stopped inside by a cancel too (mitcad#7744).
                _ => match self.body_read(|| kernel.bounding_box(body.shape)) {
                    Ok(Some(b)) => reaches(&b),
                    _ => true,
                },
            };
            if !crosses {
                continue;
            }
            let local = match to_sketch {
                Some(t) => section_plane(&crate::assembly::inverse(t), &plane),
                None => plane,
            };
            let key = section_key(body, &local);
            cut.push((body, local, key));
        }
        // What the earlier reads made for bodies or planes this one does
        // not look at goes.
        let cache = self.side_cache::<SectionCache>();
        cache.retain(&cut.iter().map(|(_, _, key)| *key).collect());
        let mut items = Vec::new();
        for (body, local, key) in cut {
            if cancelled() {
                return Err(ModelError::Cancelled);
            }
            let pieces = match cache.get(key) {
                Some(pieces) => pieces,
                None => {
                    // The kernel's section goes on past the cancel and the
                    // next read takes it (mitcad#4163); a kernel that cannot
                    // makes it as before.
                    let continued = ContinuedKey {
                        reader: cache.reader,
                        what: key,
                    };
                    let section =
                        || match kernel.continued_section_curves(body.shape, &local, continued) {
                            Err(KernelError::Unsupported(_)) => {
                                kernel.section_curves(body.shape, None, &local)
                            }
                            made => made,
                        };
                    let made = match monitor {
                        Some(m) => kernel.interruptible(m, section),
                        None => section(),
                    };
                    // A section stopped by the cancel is no answer and is
                    // not kept; one the kernel cannot make is kept as
                    // nothing, as it answers each time.
                    let pieces = match made {
                        Ok(pieces) => Arc::new(pieces),
                        Err(_) if cancelled() => return Err(ModelError::Cancelled),
                        Err(_) => Arc::new(Vec::new()),
                    };
                    cache.put(key, Arc::clone(&pieces));
                    pieces
                }
            };
            let to_sketch = body.to_sketch.as_ref();
            for piece in pieces.iter() {
                let Some(face) = piece.faces.first() else {
                    continue;
                };
                if piece.faces.iter().any(|f| f != face) {
                    continue;
                }
                let curve = match to_sketch {
                    Some(t) => transform_curve(t, &piece.curve),
                    None => piece.curve.clone(),
                };
                let Some(Projected::Curve(c)) = project(std::slice::from_ref(&curve), &frame)
                    .into_iter()
                    .next()
                else {
                    continue;
                };
                items.push(PlaneItem {
                    source: TopoName::Face(face.clone()),
                    body: body.body,
                    occurrence: body.occurrence.clone(),
                    shape: PlaneShape::Curve(c),
                    out_of_plane: None,
                });
            }
        }
        Ok(items)
    }
}
