// SPDX-License-Identifier: MIT
//! Thread Conversion (mitcad#5749): a thread modelled as helical grooves
//! in a body (an imported supplier part, recognised by
//! `thread_recognition.rs`) replaced by the plain face it is cut into: an
//! internal thread's bore at the size's minor diameter, an external one's
//! shaft at its major diameter. A cosmetic Thread on that face, added in the
//! same step by `Document::convert_threads`, then stands for it.
//!
//! The grooves' faces (flanks, crests, roots and the ends where the grooves
//! stop inside the material, which recognition lists) are replaced with a
//! cylinder about the thread's axis, as Replace Face replaces faces with a
//! face of any surface type: the region between the faces and the cylinder,
//! closed by the neighbouring faces continued along their surfaces, is
//! added to the body or taken from it. So a cross bore the thread runs
//! into, a chamfer it starts from and every other face beside it stay
//! where they are. The new face is `<feature>:plain` (pieces `#k`). Crests
//! that already lie on it (a thread cut into a plain hole or shaft of the
//! size) stay as they are and become pieces of it; the cylinder is then
//! theirs exactly, within the import's tolerance of the size's diameter.
//!
//! The replacement is refused, and the body left as it was, when it would
//! not be one cylinder of that diameter about the axis, when a face beside
//! the grooves would go, or when it changes the volume by more than the
//! grooves' band can hold.

use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::SurfaceGeometry;
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, ToolInput};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::topo::FaceName;
use crate::transform::{PrimitiveShape, PrimitiveSpec};
use mitcad_vec3::{add, cross, dot, norm, scale, sub};

/// Has no values: what it replaces was measured on the imported body, not
/// sized by the user; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadConversionDef<P = ParamId> {
    pub body: BodyUid,
    /// The thread's faces: its flanks, crests and roots, and its grooves'
    /// ends.
    pub faces: Vec<FaceName>,
    /// The thread's axis where its span starts, and the unit direction
    /// along it to where it ends.
    pub origin: [f64; 3],
    pub direction: [f64; 3],
    /// The span's length along the axis, mm.
    pub length: f64,
    /// The plain face's diameter: an internal thread's minor diameter (the
    /// bore of a tapped hole), an external one's major diameter.
    pub diameter: f64,
    /// The grooves' other diameter, mm: how far from the plain face they
    /// reach (an internal thread's roots, an external one's).
    pub groove_diameter: f64,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> ThreadConversionDef<P> {
    pub const TYPE: &'static str = "thread_conversion";
    pub const BASE_NAME: &'static str = "ThreadConversion";

    map_params! {
        ThreadConversionDef {
            body: copy,
            faces: clone,
            origin: copy,
            direction: copy,
            length: copy,
            diameter: copy,
            groove_diameter: copy,
            values: phantom,
        }
    }
}

/// The plain face's name: `<feature>:plain`.
pub fn plain_face(feature: FeatureUid) -> FaceName {
    FaceName::new(feature, "plain", None)
}

/// A unit vector at right angles to the unit vector `v`.
fn perpendicular(v: [f64; 3]) -> [f64; 3] {
    let other = if v[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let p = cross(v, other);
    scale(p, 1.0 / norm(p))
}

/// A face name without its piece numbers (`F1:import(3)` of
/// `F1:import(3)#1`).
fn whole(name: &str) -> &str {
    let mut rest = name;
    while let Some(at) = rest.rfind('#') {
        let piece = &rest[at + 1..];
        if piece.is_empty() || !piece.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        rest = &rest[..at];
    }
    rest
}

/// How far the thread's own crests may lie from the plain face the size
/// gives and still be taken as it, mm: the import's geometric tolerance.
const CREST_TOLERANCE: f64 = 0.01;

impl ThreadConversionDef {
    /// The plain face's cylinder: a point on its axis at the span's start,
    /// the unit axis along the span and the radius. Where the thread's
    /// crests (or roots) already lie on a cylinder about the axis within
    /// the import's tolerance of that diameter (a thread cut into a plain
    /// hole or shaft of the size, its minor or major diameter written
    /// rounded), that cylinder exactly: those faces then lie on the plain
    /// face and stay as they are, and no sliver of a flank a fraction of a
    /// micrometre wide is left between them and it. Without such a face of
    /// the thread's own, a face of the body on such a cylinder (the plain
    /// stretch of the bore or shaft beside the thread, mitcad#5978) gives
    /// it, so the plain face continues that stretch without a step.
    fn plain_cylinder(
        &self,
        geometries: &[(Vec<String>, SurfaceGeometry)],
    ) -> ([f64; 3], [f64; 3], f64) {
        let own: BTreeSet<String> = self.faces.iter().map(ToString::to_string).collect();
        let end = add(self.origin, scale(self.direction, self.length));
        let off_axis = |point: [f64; 3], origin: [f64; 3], along: [f64; 3]| {
            let off = sub(point, origin);
            norm(sub(off, scale(along, dot(off, along))))
        };
        // The thread's own faces first, then the plain bore or shaft beside
        // it (mitcad#5978: a stretch of it past the thread, which stays as
        // it is and which the plain face then continues).
        let mut ordered: Vec<&(Vec<String>, SurfaceGeometry)> = geometries
            .iter()
            .filter(|(names, _)| names.iter().any(|n| own.contains(whole(n))))
            .collect();
        ordered.extend(
            geometries
                .iter()
                .filter(|(names, _)| !names.iter().any(|n| own.contains(whole(n)))),
        );
        for (_, surface) in ordered {
            let SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            } = surface
            else {
                continue;
            };
            let length = norm(*axis);
            if length <= 0.0 || !length.is_finite() {
                continue;
            }
            let mut along = scale(*axis, 1.0 / length);
            if dot(along, self.direction) < 0.0 {
                along = scale(along, -1.0);
            }
            if (radius - self.diameter / 2.0).abs() > CREST_TOLERANCE
                || off_axis(self.origin, *origin, along) > CREST_TOLERANCE
                || off_axis(end, *origin, along) > CREST_TOLERANCE
            {
                continue;
            }
            let start = add(*origin, scale(along, dot(sub(self.origin, *origin), along)));
            return (start, along, *radius);
        }
        (self.origin, self.direction, self.diameter / 2.0)
    }
}

impl FeatureInfo for ThreadConversionDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "faces of the thread")?;
        let finite = self
            .origin
            .iter()
            .chain(&self.direction)
            .all(|v| v.is_finite());
        if !finite || (norm(self.direction) - 1.0).abs() > 1.0e-6 {
            return Err("the thread's axis must be a point and a unit direction".to_owned());
        }
        if !(self.length > 0.0 && self.length.is_finite()) {
            return Err("the thread's length must be greater than zero".to_owned());
        }
        if !(self.diameter > 0.0 && self.groove_diameter > 0.0)
            || !self.diameter.is_finite()
            || !self.groove_diameter.is_finite()
        {
            return Err("the thread's diameters must be greater than zero".to_owned());
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ThreadConversionDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        // The body Recognize Threads made when it tried this conversion
        // (mitcad#6806): the same faces of the same body replaced the same
        // way, for this feature.
        let tried = ctx
            .env
            .bodies
            .get(&self.body)
            .filter(|_| faces == self.faces)
            .and_then(|b| {
                let key = self.tried_key(ctx.uid, b.version);
                ctx.env.tried_conversions.plain(key)
            });
        let plain = match tried {
            Some((plain, took)) => {
                ctx.kept_time += took;
                plain
            }
            None => self.with_plain_face(ctx.kernel, ctx.uid, &shape, &faces)?,
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, plain)],
            ..FeatureOutput::default()
        })
    }
}

/// The memory the bodies of tried conversions may take besides the first
/// one's, estimated ([`Kernel::shape_memory`]).
const TRIED_BYTES: u64 = 64 * 1024 * 1024;

/// The conversions Recognize Threads tried on a body and could make
/// (mitcad#6806, `recompute::Cache::tried_conversions`), so that the dialog
/// opened again on the body, and the conversion itself, do not replace the
/// same grooves again: each by all it depends on
/// ([`ThreadConversionDef::tried_key`]), with the body it made. Those of one
/// state of one body: a conversion tried on another takes their place. The
/// first body is kept (a conversion of the thread makes it anyway), the
/// others while they take little memory; without its body a conversion is
/// known to be possible, and is made again. A refused one is not kept.
#[doc(hidden)]
pub struct TriedConversions<S>(Mutex<Tried<S>>);

#[doc(hidden)]
pub struct Tried<S> {
    /// The version of the body they were tried on.
    on: u128,
    /// What the bodies after the first take in memory, estimated.
    bytes: u64,
    made: Vec<TriedConversion<S>>,
}

struct TriedConversion<S> {
    key: u128,
    /// The body with the plain face, and how long it took to make.
    plain: Option<(S, Duration)>,
}

impl<S> Default for TriedConversions<S> {
    fn default() -> Self {
        Self(Mutex::new(Tried {
            on: 0,
            bytes: 0,
            made: Vec::new(),
        }))
    }
}

impl<S> TriedConversions<S> {
    fn tried(&self) -> MutexGuard<'_, Tried<S>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the conversion was tried and could be made.
    #[doc(hidden)]
    pub fn known(&self, key: u128) -> bool {
        self.tried().made.iter().any(|t| t.key == key)
    }

    /// Keeps a conversion made on the body of version `on`, its result
    /// `plain` of `bytes` made in `took`.
    #[doc(hidden)]
    pub fn keep(&self, on: u128, key: u128, plain: S, bytes: u64, took: Duration) {
        let mut tried = self.tried();
        if tried.on != on {
            tried.on = on;
            tried.bytes = 0;
            tried.made.clear();
        }
        if tried.made.iter().any(|t| t.key == key) {
            return;
        }
        let first = tried.made.is_empty();
        let room = first || tried.bytes.saturating_add(bytes) <= TRIED_BYTES;
        if room && !first {
            tried.bytes += bytes;
        }
        tried.made.push(TriedConversion {
            key,
            plain: room.then_some((plain, took)),
        });
    }

    /// Lets go of all of them.
    pub(crate) fn clear(&self) {
        let mut tried = self.tried();
        tried.bytes = 0;
        tried.made.clear();
    }
}

impl<S: Clone> TriedConversions<S> {
    /// The body the conversion made and how long that took, when it is
    /// kept.
    #[doc(hidden)]
    pub fn plain(&self, key: u128) -> Option<(S, Duration)> {
        self.tried()
            .made
            .iter()
            .find(|t| t.key == key)
            .and_then(|t| t.plain.clone())
    }
}

impl ThreadConversionDef {
    /// What the conversion depends on (mitcad#6806): the feature its new
    /// faces are named after, the version of its body and all it is given.
    #[doc(hidden)]
    pub fn tried_key(&self, feature: FeatureUid, version: u128) -> u128 {
        let mut key = Fingerprint::new("tried-thread-conversion");
        key.u64(feature.0)
            .str(&self.body.to_string())
            .u128(version)
            .u64(self.faces.len() as u64);
        for face in &self.faces {
            key.str(&face.to_string());
        }
        for value in self.origin.iter().chain(&self.direction).chain([
            &self.length,
            &self.diameter,
            &self.groove_diameter,
        ]) {
            key.f64(*value);
        }
        key.finish()
    }

    /// The body `shape` with the thread's `faces` replaced by the plain
    /// face, named as `feature`'s; an error in words when the replacement
    /// is not safe (see the module). What the feature evaluates to, and
    /// what Recognize Threads tries beforehand (mitcad#6561).
    #[doc(hidden)]
    pub fn with_plain_face<K: Kernel>(
        &self,
        kernel: &K,
        feature: FeatureUid,
        shape: &K::Shape,
        faces: &[FaceName],
    ) -> Result<K::Shape, String> {
        let before = kernel.face_geometries(shape).map_err(kernel_error)?;
        let (start, axis, radius) = self.plain_cylinder(&before);
        // The cylinder past both ends of the span by its depth and a
        // little; Replace Face continues the target along its surface
        // anyway.
        let margin = (self.groove_diameter - self.diameter).abs() + 1.0;
        let x_axis = perpendicular(axis);
        let frame = SketchFrame {
            origin: sub(start, scale(axis, margin)),
            x_axis,
            y_axis: cross(axis, x_axis),
        };
        let cylinder = kernel
            .primitive(&PrimitiveSpec {
                feature,
                frame,
                shape: PrimitiveShape::Cylinder {
                    radius,
                    height: self.length + 2.0 * margin,
                },
            })
            .map_err(kernel_error)?;
        let side = FaceName::new(feature, "side0", None);
        let replaced = kernel
            .replace_faces(
                feature,
                shape,
                faces,
                &ToolInput::Face {
                    shape: &cylinder,
                    face: &side,
                },
                false,
            )
            .map_err(|e| unsafe_repair(&kernel_error(e)))?;
        // The new face's pieces, `<feature>:replace(<face>)`, become
        // `<feature>:plain`; each must lie on the cylinder.
        let on_cylinder = |surface: &SurfaceGeometry| match surface {
            SurfaceGeometry::Cylinder {
                origin,
                axis: along,
                radius: r,
            } => {
                let off = sub(*origin, start);
                let across = sub(off, scale(axis, dot(off, axis)));
                dot(*along, axis).abs() >= 1.0 - 1.0e-9
                    && norm(across) <= 1.0e-6 * radius.max(1.0)
                    && (r - radius).abs() <= 1.0e-6 * radius.max(1.0)
            }
            _ => false,
        };
        let after = kernel.face_geometries(&replaced).map_err(kernel_error)?;
        let mut renames = Vec::new();
        for (names, surface) in &after {
            for name in names {
                let Ok(parsed) = name.parse::<FaceName>() else {
                    continue;
                };
                if parsed.feature != feature || parsed.role != "replace" {
                    continue;
                }
                if !on_cylinder(surface) {
                    return Err(unsafe_repair(
                        "the grooves' faces would not become one plain cylinder",
                    ));
                }
                let mut plain = plain_face(feature);
                plain.split = parsed.split.clone();
                renames.push((parsed, plain));
            }
        }
        if renames.is_empty() {
            return Err(unsafe_repair("no plain face took the grooves' place"));
        }
        // Every face beside the grooves stays, but for those already on the
        // plain face's cylinder (a piece of a crest or of the plain hole
        // the thread was not recognised on): the plain face's pieces merge
        // with them, and which name the merged face keeps is the kernel's
        // choice.
        let replaced_names: BTreeSet<String> = faces.iter().map(ToString::to_string).collect();
        let kept: BTreeSet<&str> = after
            .iter()
            .flat_map(|(names, _)| names.iter().map(|n| whole(n)))
            .collect();
        for (names, surface) in &before {
            let Some(name) = names.first() else {
                continue;
            };
            if replaced_names.contains(name)
                || replaced_names.contains(whole(name))
                || on_cylinder(surface)
            {
                continue;
            }
            if !kept.contains(whole(name)) {
                return Err(unsafe_repair("a face beside the grooves would be lost"));
            }
        }
        // No more material changes than the band between the plain face and
        // the grooves' far diameter holds along the span (with a margin for
        // the ends' run-outs).
        let volume = |s: &K::Shape| {
            kernel
                .mass_properties(s)
                .map(|m| m.volume)
                .map_err(kernel_error)
        };
        let (old, new) = (volume(shape)?, volume(&replaced)?);
        let outer = self.diameter.max(self.groove_diameter) / 2.0;
        let inner = self.diameter.min(self.groove_diameter) / 2.0;
        let band = std::f64::consts::PI
            * (outer * outer - inner * inner)
            * (self.length + 2.0 * (outer - inner));
        if (new - old).abs() > 1.05 * band + 1.0e-9 * old.abs() {
            return Err(unsafe_repair(
                "it would change more of the body than the grooves hold",
            ));
        }
        kernel
            .rename_faces(&replaced, "", &renames)
            .map_err(kernel_error)
    }
}

/// A refused replacement, in words.
fn unsafe_repair(why: &str) -> String {
    format!("the thread's grooves cannot be replaced by a plain face: {why}")
}
