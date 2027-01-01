// SPDX-License-Identifier: MIT
//! A profile's end cut to a face (mitcad#8196; `reference/build.md`,
//! "BUILD: Trim/Extend"): the end stops at the plane of a picked face, or a
//! gap short of it, and is cut parallel to it, whatever angle the profile
//! meets it at.
//!
//! The cut is worked out at every evaluation, so it follows the face, the
//! profile's line and the profile's turn: how long the profile is to its
//! long point, the cut's angle from square, the direction it leans in and
//! where the long point is across the section ([`trim_cut`]). The feature
//! that gives the profile its length does it: its edge frame along a line
//! or an edge ([`EdgeTrim`]), else its bound length ([`TrimCut`]). The
//! angle, the direction and the long point are reference parameters of that
//! feature, which the profile's derived part takes for its end cut
//! ([`super::derived_part::EndCut`]).
//!
//! How the profile lies is read from the joint that places it, which is
//! later in the timeline ([`crate::recompute::Read::Placing`]): only its
//! definition, never a placement, so nothing goes round in a circle.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::bound_length::{BoundTo, InComponent, target_plane};
use super::geom_ref::GeomRef;
use super::joint::{JointDef, JointOrigin, OccurrencePath};
use super::pattern::none;
use super::{CheckContext, EvalContext, FeatureDef, FeatureEntry};
use crate::assembly::{Assembly, inverse};
use crate::build::BuildItem;
use crate::datum::Vec3;
use crate::expr::ParamKind;
use crate::feature_index::FeatureIndex;
use crate::fingerprint::Fingerprint;
use crate::ids::{ComponentUid, FeatureUid};
use crate::joints::JointKind;
use crate::kernel::Kernel;
use crate::notice::said;
use crate::parameters::{ParamId, Parameters};
use crate::recompute::{Read, def_fingerprint};
use crate::transform::Transform;
use mitcad_vec3::dot;

/// The steepest cut from square: a face nearer to the profile's own
/// direction gives no end.
pub const STEEPEST: f64 = 89.0;

/// The profile as its cut needs it: what its derived part makes of it, which
/// is later in the timeline than the feature that measures the cut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimMember {
    /// Its uncut section's box in its own coordinates, `[x min, x max,
    /// y min, y max]`, mm.
    pub section: [f64; 4],
    /// The mount frame it is placed by, in its own coordinates with that end
    /// at z = 0.
    pub mount: Transform,
}

/// An end's cut to a face: the gap and what each evaluation measures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimCut<P = ParamId> {
    pub member: TrimMember,
    /// How far the end stays off the face, square to it, mm; 0 without it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub gap: Option<P>,
    /// The cut's angle from square, measured.
    pub angle: P,
    /// The direction the cut leans in, measured: its turn about the
    /// profile's z axis from +y.
    pub turn_angle: P,
    /// Where the long point is along that direction, measured.
    pub low: P,
}

impl<P> TrimCut<P> {
    pub(crate) fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<TrimCut<Q>, E> {
        Ok(TrimCut {
            member: self.member,
            gap: match &self.gap {
                Some(gap) => Some(f(&format!("{prefix}.gap"), gap)?),
                None => None,
            },
            angle: f(&format!("{prefix}.angle"), &self.angle)?,
            turn_angle: f(&format!("{prefix}.turn_angle"), &self.turn_angle)?,
            low: f(&format!("{prefix}.low"), &self.low)?,
        })
    }
}

/// An end along a line or an edge cut to a face: the face, on an occurrence
/// path of its own from the edge frame's component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeTrim<P = ParamId> {
    // (Always written: without it the face would read as on the edge's
    // path.)
    #[serde(default)]
    pub occurrence: OccurrencePath,
    pub geometry: GeomRef,
    pub cut: TrimCut<P>,
    /// Where the end's long point is, measured from the line's end there as
    /// the frame's `start` and `end` are. The offset the end keeps when the
    /// face goes.
    pub offset: P,
}

impl<P> EdgeTrim<P> {
    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<EdgeTrim<Q>, E> {
        Ok(EdgeTrim {
            occurrence: self.occurrence.clone(),
            geometry: self.geometry.clone(),
            cut: self.cut.map_params(&format!("{prefix}.cut"), f)?,
            offset: f(&format!("{prefix}.offset"), &self.offset)?,
        })
    }
}

/// An edge frame's trimmed start, for its `map_params!`.
#[allow(clippy::type_complexity)]
pub(crate) fn map_start<P, Q, E>(
    trim: &Option<EdgeTrim<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<EdgeTrim<Q>>, E> {
    trim.as_ref()
        .map(|t| t.map_params("start_trim", f))
        .transpose()
}

/// Its trimmed end.
#[allow(clippy::type_complexity)]
pub(crate) fn map_end<P, Q, E>(
    trim: &Option<EdgeTrim<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<EdgeTrim<Q>>, E> {
    trim.as_ref()
        .map(|t| t.map_params("end_trim", f))
        .transpose()
}

impl TrimCut {
    /// The parameters each evaluation sets.
    pub fn measured(&self) -> [ParamId; 3] {
        [self.angle, self.turn_angle, self.low]
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let [x0, x1, y0, y1] = self.member.section;
        if !(x0 < x1 && y0 < y1) || !self.member.section.iter().all(|v| v.is_finite()) {
            return Err(said(
                "the profile's section has no size: trim it again",
                "trim: the section is empty".to_owned(),
            ));
        }
        Ok(())
    }

    /// The cut of end B (`end_b`) or A of the profile lying at `at` to the
    /// plane `(point, normal)`, both in the feature's component.
    pub(crate) fn measure<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        at: &Transform,
        end_b: bool,
        (point, normal): (Vec3, Vec3),
    ) -> Result<Cut, String> {
        let gap = match self.gap {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let own = inverse(at);
        trim_cut(
            own.apply_point(point),
            own.apply_vector(normal),
            &self.member.section,
            end_b,
            gap,
        )
    }

    /// What `cut` sets the parameters to.
    pub(crate) fn values(&self, cut: &Cut) -> [(ParamId, f64); 3] {
        [
            (self.angle, cut.angle),
            (self.turn_angle, cut.turn),
            (self.low, cut.low),
        ]
    }
}

impl EdgeTrim {
    pub(crate) fn origin(&self) -> JointOrigin {
        JointOrigin {
            occurrence: self.occurrence.clone(),
            geometry: self.geometry.clone(),
            direction: None,
            frame_override: None,
        }
    }

    pub(crate) fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_target(ctx, &self.origin())?;
        self.cut.check()
    }

    /// The plane of its face in the feature's component.
    pub(crate) fn plane<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<(Vec3, Vec3), String> {
        plane_of(
            ctx,
            &BoundTo {
                occurrence: self.occurrence.clone(),
                geometry: self.geometry.clone(),
            },
        )
    }
}

/// Whether an end can be cut to `target`: a planar face, a profile's end or
/// a plane.
pub(crate) fn check_target(ctx: &CheckContext<'_>, target: &JointOrigin) -> Result<(), String> {
    match &target.geometry {
        GeomRef::Face { .. }
        | GeomRef::Mount { .. }
        | GeomRef::Origin(_)
        | GeomRef::Datum(_)
        | GeomRef::FixedPlane { .. } => {}
        other => {
            return Err(said(
                "a profile is trimmed to a flat face or a plane: pick one",
                format!("trim: {other} is no plane"),
            ));
        }
    }
    target.check(ctx).map_err(|e| format!("trim: {e}"))
}

/// The plane of `target` in the feature's component.
pub(crate) fn plane_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    target: &BoundTo,
) -> Result<(Vec3, Vec3), String> {
    let path = &target.occurrence.0;
    let component = crate::joints::path_component(ctx.env.assembly, ctx.component(), path)?;
    let placement = ctx.path_placed(path);
    let (point, normal) = target_plane(&mut InComponent { ctx, component }, &target.geometry)?;
    Ok((placement.apply_point(point), placement.apply_vector(normal)))
}

/// An end's cut to a plane, in the profile's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// Along the profile, where its long point is.
    pub z: f64,
    /// From square, radians.
    pub angle: f64,
    /// Which way it leans ([`turned_lean`]).
    pub turn: f64,
    /// Where across the section its long point is along that lean.
    pub low: f64,
}

/// The direction in the section a cut turned by `turn` leans in: +y turned
/// about z, as [`super::derived_part::Tilt::X`]'s is +y.
pub fn turned_lean(turn: f64) -> Vec3 {
    [-turn.sin(), turn.cos(), 0.0]
}

/// How a cut is turned where no tilt says it: nothing for one that leans
/// along a side of the section, which is the same cut as a tilt's.
pub fn between_tilts(turn: Option<f64>) -> Option<f64> {
    turn.filter(|turn| {
        let quarters = turn / std::f64::consts::FRAC_PI_2;
        (quarters - quarters.round()).abs() > 1e-9
    })
}

/// The least of a section's box along `lean`: where a cut leaning that way
/// has its long point.
pub fn lowest(section: &[f64; 4], lean: Vec3) -> f64 {
    let [x0, x1, y0, y1] = *section;
    (lean[0] * x0).min(lean[0] * x1) + (lean[1] * y0).min(lean[1] * y1)
}

/// How end B (`end_b`) or A of a profile is cut to the plane through `point`
/// across `normal` (either way round), staying `gap` off it on the
/// profile's side; all in the profile's own coordinates, its axis z. A plane
/// that runs along the profile is refused in words.
pub fn trim_cut(
    point: Vec3,
    normal: Vec3,
    section: &[f64; 4],
    end_b: bool,
    gap: f64,
) -> Result<Cut, String> {
    if gap.is_nan() || gap < 0.0 {
        return Err("Gap must be zero or more: an end stops at the face or short of it".to_owned());
    }
    let n = mitcad_vec3::unit(normal).ok_or("the face has no direction")?;
    // Out of the end.
    let out = if end_b { 1.0 } else { -1.0 };
    let n = if n[2] * out < 0.0 { n.map(|v| -v) } else { n };
    let flat = n[0].hypot(n[1]);
    let angle = flat.atan2(n[2].abs());
    if angle >= STEEPEST.to_radians() {
        return Err(said(
            "the face runs along the profile: it gives its end no cut. Pick a face across it",
            format!(
                "the cut's angle would be {} degrees; it is below {STEEPEST}",
                crate::build::round(angle.to_degrees())
            ),
        ));
    }
    let far = dot(n, point) - gap;
    let reach = section.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    // Less than a kernel tells across the section: square.
    if flat * reach < 1e-7 {
        return Ok(Cut {
            z: far / n[2],
            angle: 0.0,
            turn: 0.0,
            low: 0.0,
        });
    }
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut turn = (-n[0]).atan2(n[1]);
    let near = (turn / quarter).round() * quarter;
    if (turn - near).abs() * flat * reach < 1e-9 {
        turn = near;
    }
    let low = lowest(section, turned_lean(turn));
    Ok(Cut {
        z: (far - flat * low) / n[2],
        angle,
        turn,
        low,
    })
}

/// The component whose length or line the feature `measuring` gives, and the
/// joint that places it.
fn placed_by<'a>(
    assembly: &Assembly,
    features: &'a [Arc<FeatureEntry>],
    index: &FeatureIndex,
    measuring: FeatureUid,
) -> Option<(ComponentUid, Option<&'a Arc<FeatureEntry>>)> {
    assembly.components.iter().find_map(|component| {
        let record = component.build.as_ref()?;
        let own = record.bound.contains(&measuring)
            || record.adds.contains(&BuildItem::Feature(measuring));
        own.then(|| {
            let joint = record.joint.and_then(|uid| index.find(features, uid));
            (component.uid, joint)
        })
    })
}

/// What a trim read of the joint that places its profile, for
/// [`Read::Placing`]: the component, the joint and its definition
/// (parameters by name, their values are read on their own).
pub(crate) fn placing_key(
    assembly: &Assembly,
    features: &[Arc<FeatureEntry>],
    index: &FeatureIndex,
    params: &Parameters,
    measuring: FeatureUid,
) -> Option<u128> {
    placed_by(assembly, features, index, measuring).map(|(component, joint)| {
        let mut key = Fingerprint::new("placing");
        key.u32(component.0).option(joint, |k, entry| {
            k.u64(entry.uid.0).u128(def_fingerprint(&entry.def, params));
        });
        key.finish()
    })
}

/// How a trimmed profile lies: from its own coordinates, the end it is held
/// by at z = 0, into those of the feature's component.
pub(crate) struct Lying {
    pub(crate) at: Transform,
    /// It is held by its end B: it runs towards −z.
    pub(crate) held_b: bool,
}

/// How the profile measured by the feature being evaluated lies, from the
/// definition of the joint that places it: on `base`, the frame of the
/// joint's side b before the joint moves it. A profile that slides starts at
/// `start`. One without a joint is where its occurrence is.
pub(crate) fn lying<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    member: &TrimMember,
    base: &Transform,
    start: Option<Vec3>,
) -> Result<Lying, String> {
    let again = "how the profile is placed has changed: trim its end again";
    let env = ctx.env;
    let uid = ctx.uid;
    ctx.reads.push(Read::Placing(
        uid,
        placing_key(env.assembly, env.features, env.index, env.params, uid),
    ));
    let (component, joint) = placed_by(env.assembly, env.features, env.index, uid)
        .ok_or("the profile it trims is gone")?;
    let Some(joint) = joint else {
        let host = ctx.component();
        let mut at = env
            .assembly
            .occurrences
            .iter()
            .filter(|o| o.component == component && o.parent == host);
        return match (at.next(), at.next()) {
            (Some(o), None) if start.is_some() => Ok(Lying {
                at: ctx.placement(o.uid),
                held_b: false,
            }),
            _ => Err(again.to_owned()),
        };
    };
    let FeatureDef::Joint(joint) = &joint.def else {
        return Err(again.to_owned());
    };
    let held_b = match &joint.a.geometry {
        GeomRef::Mount { name, .. } if name == "end_a" => false,
        GeomRef::Mount { name, .. } if name == "end_b" => true,
        _ => return Err(again.to_owned()),
    };
    if !can_measure(joint) {
        return Err(again.to_owned());
    }
    let mut value = |id: Option<ParamId>| match id {
        Some(id) => ctx.param(id),
        None => Ok(0.0),
    };
    let angle = value(joint.angle)?;
    let offsets = [
        value(joint.x_offset)?,
        value(joint.y_offset)?,
        value(joint.offset)?,
    ];
    let mut at = joint_placement(joint, member, base, angle, offsets)?;
    if joint.kind == JointKind::Slider {
        // Where along its slide, the bound length's ray says.
        at.translation = start.ok_or(again)?;
    }
    Ok(Lying { at, held_b })
}

/// Whether a trim can tell how the profile the joint places lies.
pub fn can_measure(joint: &JointDef) -> bool {
    matches!(joint.kind, JointKind::Rigid | JointKind::Slider)
        && joint.offset_from.is_empty()
        && joint.place.is_none()
        && joint.aim.is_none()
        && joint.a.direction.is_none()
        && joint.b.direction.is_none()
}

/// Where a joint puts the profile whose side b is on the frame `base`,
/// before any slide.
pub fn joint_placement<P>(
    joint: &JointDef<P>,
    member: &TrimMember,
    base: &Transform,
    angle: f64,
    offsets: [f64; 3],
) -> Result<Transform, String> {
    let on = match &joint.b.frame_override {
        Some(o) => crate::joints::apply_override(base, o)?,
        None => *base,
    };
    let own = match &joint.a.frame_override {
        Some(o) => crate::joints::apply_override(&member.mount, o)?,
        None => member.mount,
    };
    Ok(on
        .after(&crate::joints::shifted_alignment(
            angle, offsets, joint.flip,
        ))
        .after(&inverse(&own)))
}

/// The parameters an end's cut is measured into are the feature's own
/// references, as a bound length's is.
pub(crate) fn settle(
    params: &mut Parameters,
    measured: impl IntoIterator<Item = ParamId>,
    owner: FeatureUid,
) -> Result<(), String> {
    for id in measured {
        if params.owner(id) != Some(owner) {
            return Err(format!(
                "trim: an end's cut is measured in parameters of the feature's own; give their \
                 first values as numbers, not “{}”",
                params.name(id)
            ));
        }
        params.set_kind(id, ParamKind::Reference);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane leaning both ways across a section that is not centred, at a
    /// gap: every point of the cut is on the plane that far off the face,
    /// and none of the section reaches past the long point.
    #[test]
    fn an_end_is_cut_parallel_to_a_face_that_leans_both_ways() {
        let section = [-10.0, 30.0, -40.0, 40.0];
        let normal = mitcad_vec3::unit([0.3, -0.5, -0.8]).unwrap();
        let point = [5.0, 7.0, 900.0];
        for (end_b, gap) in [(true, 0.0), (true, 4.0), (false, 0.0), (false, 4.0)] {
            let cut = trim_cut(point, normal, &section, end_b, gap).unwrap();
            let lean = turned_lean(cut.turn);
            let out = if end_b { 1.0 } else { -1.0 };
            let across = [
                lean[0] * cut.angle.sin(),
                lean[1] * cut.angle.sin(),
                out * cut.angle.cos(),
            ];
            // Parallel to the face.
            assert!((dot(across, normal).abs() - 1.0).abs() < 1e-12);
            // The gap is square to the face, on the profile's side.
            let long = [lean[0] * cut.low, lean[1] * cut.low, cut.z];
            let off: f64 = (0..3).map(|i| across[i] * (point[i] - long[i])).sum();
            assert!((off - gap).abs() < 1e-9, "{off} {gap}");
            for x in [section[0], section[1]] {
                for y in [section[2], section[3]] {
                    let beyond = across[0] * (x - long[0]) + across[1] * (y - long[1]);
                    assert!(beyond >= -1e-9);
                }
            }
        }
        assert!(trim_cut(point, [1.0, 0.0, 0.01], &section, true, 0.0).is_err());
        assert!(trim_cut(point, normal, &section, true, -1.0).is_err());
    }
}
