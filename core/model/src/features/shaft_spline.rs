// SPDX-License-Identifier: MIT
//! Shaft Spline (mitcad#2646; reference/holes-machine-elements.md "Shaft splines"): involute
//! splines of ISO 4156 and DIN 5480 and straight-sided ones of ISO 14, cut
//! into a cylindrical face: teeth on a shaft (an external spline), spaces
//! in a bore (an internal one). The outlines are [`profile`]'s.
//!
//! The face is read as a seat on a shaft is ([`super::seat`]): its axis,
//! its end measured from (the end nearer `near`, the other one with
//! `flip`), its diameter and length, and whether it is a hole's wall. The
//! spline starts `offset` from that end and runs `length` along the axis
//! (the rest of the face without it); `run_out` more lets the cutter leave:
//! along it the spaces' depth falls straight to nothing (the roots rise on
//! a cone to the shaft's surface, or fall to the bore's). A shaft wider
//! than the spline's major diameter is turned down to it along the spline;
//! a narrower one, and a bore wider than the spline's minor diameter, are
//! refused, since the teeth would not be whole.
//!
//! Tooth 1 (an internal spline's space 1) lies `angle` from the x axis of
//! the plane square to the axis that planes without an x axis have
//! ([`crate::datum::DatumPlane::from_normal`]), taken about the axis
//! pointing the way whose first clearly non-zero coordinate is positive,
//! so that a shaft and a bore on one axis share it, whichever end each is
//! measured from. `mate` names an external spline feature: the internal
//! spline takes its standard, sizes and angle, and mates with it.
//!
//! The mate may be another component's spline (mitcad#2708): `mate_link`
//! says where both components are seen ([`OccurrenceLink`], as a seat's
//! `link`). Its sizes are its definition's; its angle is its tooth 1's
//! direction, which every spline keeps in its result as the frame
//! [`MOUNT`] (the origin where the spline starts on its axis, x through
//! tooth 1, z along the axis), moved into the bore's component by the
//! placements at this point of the timeline and measured there about the
//! bore's axis, so that the spaces lie on the shaft's teeth where the two
//! are assembled.
//!
//! The body keeps its id; the tool's faces are named after the outline's
//! segments (`F7:flank_a(3)`), the sweep's ends `start` and `end`.

/// The standards' sizes and the splines' outlines.
pub use mitcad_model_leaves::features::shaft_spline::profile;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, dot, scale};

use super::base::apply_tool;
use super::face_refs::{add_faces, check_faces, kernel_error};
use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::seat::Seat;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::{DatumPlane, Vec3};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BooleanOp, GearStep, GearSweepSpec, Kernel};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::recompute::Read;
use crate::topo::FaceName;
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};
use mitcad_model_base::segments::NamedSegment;
pub use profile::{
    InvoluteSpline, Iso14Size, SplineFit, SplineRoot, SplineStandard, StraightSpline, Teeth,
};

/// How far the tool reaches past the shaft's surface (or past the
/// spline's major circle in a run-out), mm.
const OUTSIDE: f64 = 1.0;

fn none<P>() -> Option<P> {
    None
}

/// Fields of a definition by name, and whether each is given.
type Fields<'a> = &'a [(&'static str, bool)];

/// A spline cut into a shaft's or a bore's cylindrical face (see the
/// module's documentation). Lengths in millimetres, angles in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct ShaftSplineDef<P = ParamId> {
    /// The shaft's or the hub's body.
    pub body: BodyUid,
    /// Its cylindrical face: a shaft's side or a bore's wall.
    pub face: FaceName,
    /// Where the face was picked: the end nearer it is the end measured
    /// from (the face's low end along its axis without it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<Vec3>,
    /// Measured from the face's other end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// An external spline feature this internal one mates with: its
    /// standard, sizes and angle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate: Option<FeatureUid>,
    /// The mate is another component's spline, seen where this link says
    /// (`{"source": "O1", "target": "O2"}`, mitcad#2708).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate_link: Option<OccurrenceLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<SplineStandard>,
    /// ISO 4156, DIN 5480.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub module: Option<P>,
    /// ISO 4156, DIN 5480.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub teeth: Option<P>,
    /// DIN 5480: d_B.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub reference_diameter: Option<P>,
    /// ISO 4156: 30 (default), 37.5 or 45 degrees.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub pressure_angle: Option<P>,
    /// ISO 4156: flat (default at 30 degrees) or fillet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<SplineRoot>,
    /// ISO 14: `6x23x26`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// The external spline's fit class; default h.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<SplineFit>,
    /// Along the axis; default the rest of the face.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// From the end measured from; default 0.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// Past the spline's length, where the spaces run out; default 0.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub run_out: Option<P>,
    /// Tooth 1's angle about the axis; default 0.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

impl<P> ShaftSplineDef<P> {
    pub const TYPE: &'static str = "shaft_spline";
    pub const BASE_NAME: &'static str = "ShaftSpline";

    map_params! {
        ShaftSplineDef {
            body: copy,
            face: clone,
            near: copy,
            flip: copy,
            mate: copy,
            mate_link: clone,
            standard: copy,
            module: option,
            teeth: option,
            reference_diameter: option,
            pressure_angle: option,
            root: copy,
            size: clone,
            fit: copy,
            length: option,
            offset: option,
            run_out: option,
            angle: option,
        }
    }

    /// The fields that give the spline's sizes, by name, where present.
    fn size_fields(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        for (name, present) in [
            ("standard", self.standard.is_some()),
            ("module", self.module.is_some()),
            ("teeth", self.teeth.is_some()),
            ("reference_diameter", self.reference_diameter.is_some()),
            ("pressure_angle", self.pressure_angle.is_some()),
            ("root", self.root.is_some()),
            ("size", self.size.is_some()),
            ("angle", self.angle.is_some()),
        ] {
            if present {
                fields.push(name);
            }
        }
        fields
    }

    /// The fields a standard takes are there, and no others.
    fn check_fields(&self) -> Result<(), String> {
        if self.near.is_some_and(|p| p.iter().any(|v| !v.is_finite())) {
            return Err("the picked point must be finite".to_owned());
        }
        if self.mate_link.is_some() && self.mate.is_none() {
            return Err(
                "the mate's occurrence is given without a mate: pick the shaft's spline".to_owned(),
            );
        }
        if self.mate.is_some() {
            let given = self.size_fields();
            if !given.is_empty() {
                return Err(format!(
                    "a mating spline takes its standard, sizes and angle from its mate: leave out {}",
                    given.join(", ")
                ));
            }
            if self.fit.is_some() {
                return Err(
                    "an internal spline is H: the fit class is given on the shaft's spline"
                        .to_owned(),
                );
            }
            return Ok(());
        }
        let Some(standard) = self.standard else {
            return Err(
                "give the spline's standard (iso_4156, din_5480 or iso_14) or a mate".to_owned(),
            );
        };
        let (needed, refused): (Fields, Fields) = match standard {
            SplineStandard::Iso4156 => (
                &[
                    ("module", self.module.is_some()),
                    ("teeth", self.teeth.is_some()),
                ],
                &[
                    ("reference_diameter", self.reference_diameter.is_some()),
                    ("size", self.size.is_some()),
                ],
            ),
            SplineStandard::Din5480 => (
                &[
                    ("reference_diameter", self.reference_diameter.is_some()),
                    ("module", self.module.is_some()),
                    ("teeth", self.teeth.is_some()),
                ],
                &[
                    ("pressure_angle", self.pressure_angle.is_some()),
                    ("root", self.root.is_some()),
                    ("size", self.size.is_some()),
                ],
            ),
            SplineStandard::Iso14 => (
                &[("size", self.size.is_some())],
                &[
                    ("module", self.module.is_some()),
                    ("teeth", self.teeth.is_some()),
                    ("reference_diameter", self.reference_diameter.is_some()),
                    ("pressure_angle", self.pressure_angle.is_some()),
                    ("root", self.root.is_some()),
                ],
            ),
        };
        let name = standard.name();
        // The article in the message's own text, not a value (mitcad#3005).
        let an = name.starts_with('I');
        let missing: Vec<&str> = needed.iter().filter(|(_, p)| !p).map(|(n, _)| *n).collect();
        if !missing.is_empty() {
            let fields = missing.join(", ");
            return Err(if an {
                format!("an {name} spline needs {fields}")
            } else {
                format!("a {name} spline needs {fields}")
            });
        }
        let extra: Vec<&str> = refused
            .iter()
            .filter(|(_, p)| *p)
            .map(|(n, _)| *n)
            .collect();
        if !extra.is_empty() {
            let fields = extra.join(", ");
            return Err(if an {
                format!("an {name} spline takes no {fields}")
            } else {
                format!("a {name} spline takes no {fields}")
            });
        }
        if let Some(size) = &self.size {
            profile::iso14_size(size)?;
        }
        Ok(())
    }
}

/// A spline's standard and basic sizes, without the face it is cut into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplineForm {
    Involute {
        standard: SplineStandard,
        spline: InvoluteSpline,
        root: SplineRoot,
        /// DIN 5480's reference diameter.
        reference: f64,
    },
    Straight(Iso14Size),
}

impl SplineForm {
    /// The standard and sizes of a definition with its values (for a
    /// mating spline, its mate's definition).
    pub fn of(def: &ShaftSplineDef<f64>) -> Result<Self, String> {
        match def.standard {
            Some(SplineStandard::Iso4156) => {
                let angle = def.pressure_angle.unwrap_or(30f64.to_radians());
                let root = def
                    .root
                    .unwrap_or(if (angle.to_degrees() - 30.0).abs() < 1.0e-6 {
                        SplineRoot::Flat
                    } else {
                        SplineRoot::Fillet
                    });
                let spline = InvoluteSpline::iso_4156(
                    def.module.unwrap_or(f64::NAN),
                    def.teeth.unwrap_or(f64::NAN),
                    angle,
                    root,
                )?;
                Ok(Self::Involute {
                    standard: SplineStandard::Iso4156,
                    spline,
                    root,
                    reference: f64::NAN,
                })
            }
            Some(SplineStandard::Din5480) => {
                let reference = def.reference_diameter.unwrap_or(f64::NAN);
                let spline = InvoluteSpline::din_5480(
                    reference,
                    def.module.unwrap_or(f64::NAN),
                    def.teeth.unwrap_or(f64::NAN),
                )?;
                Ok(Self::Involute {
                    standard: SplineStandard::Din5480,
                    spline,
                    root: SplineRoot::Flat,
                    reference,
                })
            }
            Some(SplineStandard::Iso14) => Ok(Self::Straight(profile::iso14_size(
                def.size.as_deref().unwrap_or(""),
            )?)),
            None => Err("the spline has no standard".to_owned()),
        }
    }

    /// The number of teeth (keys).
    pub fn teeth(&self) -> usize {
        match self {
            Self::Involute { spline, .. } => spline.teeth,
            Self::Straight(size) => size.count,
        }
    }

    /// The outline of the external spline with a fit, or of the internal
    /// one, tooth (space) 1 at `phase`; with its smallest and largest
    /// radius.
    pub fn outline(&self, internal: bool, fit: SplineFit, phase: f64) -> Result<Outline, String> {
        match self {
            Self::Involute { spline, .. } => {
                let es = profile::deviation(fit, spline.pitch_diameter())?;
                let teeth = if internal {
                    spline.internal()
                } else {
                    spline.external(es)
                };
                let segments = if internal {
                    profile::internal_outline(&teeth, phase)?
                } else {
                    profile::external_outline(&teeth, phase)?
                };
                Ok(Outline {
                    segments,
                    minor: teeth.low,
                    major: teeth.high,
                })
            }
            Self::Straight(size) => {
                let basic = StraightSpline::of(size);
                let spline = if internal {
                    basic
                } else {
                    basic.external(fit)?
                };
                Ok(Outline {
                    segments: profile::straight_outline(&spline, internal, phase)?,
                    minor: spline.minor / 2.0,
                    major: spline.major / 2.0,
                })
            }
        }
    }

    /// The designation a callout writes: `EXT 24z x 2.5m x 30P x h ISO
    /// 4156`, `DIN 5480 W 25x1.25x18 f`, `ISO 14 6x23x26 H`.
    pub fn designation(&self, internal: bool, fit: SplineFit) -> String {
        let class = if internal { "H" } else { fit.letter() };
        let number = |v: f64| {
            let text = format!("{v:.4}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        match self {
            Self::Involute {
                standard: SplineStandard::Din5480,
                spline,
                reference,
                ..
            } => format!(
                "DIN 5480 {} {}x{}x{} {class}",
                if internal { "N" } else { "W" },
                number(*reference),
                number(spline.module),
                spline.teeth
            ),
            Self::Involute { spline, root, .. } => format!(
                "{} {}z x {}m x {}{} x {class} ISO 4156",
                if internal { "INT" } else { "EXT" },
                spline.teeth,
                number(spline.module),
                number(spline.pressure_angle.to_degrees()),
                if *root == SplineRoot::Flat { "P" } else { "R" }
            ),
            Self::Straight(size) => format!("ISO 14 {} {class}", size.designation()),
        }
    }
}

/// A spline's closed outline and its smallest and largest radius.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub segments: Vec<NamedSegment>,
    pub minor: f64,
    pub major: f64,
}

/// The values of a spline feature: its own lengths, and its standard,
/// sizes and angle (a mate's for a mating spline).
#[derive(Debug, Clone)]
struct Values {
    form: SplineForm,
    fit: SplineFit,
    angle: f64,
    length: Option<f64>,
    offset: f64,
    run_out: f64,
}

/// A spline's own length (none: the rest of the face), offset and
/// run-out.
fn own_lengths(def: &ShaftSplineDef<f64>) -> Result<(Option<f64>, f64, f64), String> {
    let length = def.length;
    if let Some(l) = length
        && (!l.is_finite() || l <= 0.0)
    {
        return Err(format!("the length must be greater than zero, got {l}"));
    }
    let offset = def.offset.unwrap_or(0.0);
    if !offset.is_finite() || offset < 0.0 {
        return Err(format!("the offset must not be negative, got {offset}"));
    }
    let run_out = def.run_out.unwrap_or(0.0);
    if !run_out.is_finite() || run_out < 0.0 {
        return Err(format!("the run-out must not be negative, got {run_out}"));
    }
    Ok((length, offset, run_out))
}

impl Values {
    /// `sizes` is the definition that gives the standard and sizes (the
    /// mate's for a mating spline), with its values.
    fn new(def: &ShaftSplineDef<f64>, sizes: &ShaftSplineDef<f64>) -> Result<Self, String> {
        let (length, offset, run_out) = own_lengths(def)?;
        let form = SplineForm::of(sizes)?;
        let angle = sizes.angle.unwrap_or(0.0);
        if !angle.is_finite() {
            return Err("the angle must be a number".to_owned());
        }
        Ok(Self {
            form,
            fit: def.fit.unwrap_or_default(),
            angle,
            length,
            offset,
            run_out,
        })
    }
}

/// The name of the frame a spline's result keeps (see the module's
/// documentation): on its axis where it starts, x through tooth 1 (an
/// internal spline's space 1), z along the axis.
pub const MOUNT: &str = "spline";

/// The external spline a mating spline takes its sizes from.
struct Mate {
    /// Its definition with its values.
    def: ShaftSplineDef<f64>,
    /// Another component's spline: its frame ([`MOUNT`]) in this
    /// feature's component's coordinates.
    frame: Option<Transform>,
}

/// The external spline a mating spline takes its sizes from, with its
/// values; through `link` another component's, with its frame.
fn mate_def<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    link: Option<&OccurrenceLink>,
) -> Result<Mate, String> {
    let entry = ctx
        .env
        .features
        .iter()
        .find(|f| f.uid == uid)
        .cloned()
        .ok_or("the shaft's spline it mates with no longer exists")?;
    let FeatureDef::ShaftSpline(def) = &entry.def else {
        // Another component's: also a mate Replace Component found nothing
        // for (mitcad#6486).
        return Err(if link.is_some() {
            "the component it mates with has no such spline: pick the shaft's spline".to_owned()
        } else {
            "the mate is not a shaft spline".to_owned()
        });
    };
    if def.mate.is_some() {
        return Err("the mate is itself a mating spline: pick the shaft's spline".to_owned());
    }
    let result = ctx.env.result_of(uid);
    let output = result.and_then(|r| r.output.clone());
    ctx.reads
        .push(Read::Output(uid, output.as_ref().map(|o| o.version)));
    let frame = match link {
        None if entry.component != ctx.component() => {
            return Err(
                "the mate is in another component: pick the shaft's spline in its occurrence"
                    .to_owned(),
            );
        }
        None => None,
        Some(link) => {
            let (component, transform) = ctx.linked(link).map_err(|e| {
                crate::notice::said(
                    "the occurrence of the shaft's spline it mates with is no longer in the design",
                    format!("the mate's occurrence: {e}"),
                )
            })?;
            if entry.component != component {
                return Err(
                    "the mate is not in the component its occurrence places: pick the shaft's spline again"
                        .to_owned(),
                );
            }
            let made = result.is_some_and(|r| r.status.is_ok());
            let own = output
                .as_ref()
                .and_then(|o| o.extras.mounts.as_ref())
                .and_then(|m| m.get(MOUNT).copied())
                .filter(|_| made)
                .ok_or(
                    "the shaft's spline it mates with is not made at this point of the timeline",
                )?;
            Some(transform.after(&own))
        }
    };
    let def = def.map_params(&mut |_, id| ctx.param(*id))?;
    Ok(Mate { def, frame })
}

/// The angle about `axis_up` from `x_axis` (both in the plane square to
/// it) of a direction, seen along that plane; None when the direction runs
/// along the axis.
fn angle_about(axis_up: Vec3, x_axis: Vec3, direction: Vec3) -> Option<f64> {
    let y_axis = cross(axis_up, x_axis);
    let (x, y) = (dot(direction, x_axis), dot(direction, y_axis));
    (x.hypot(y) > 1.0e-9).then(|| y.atan2(x))
}

/// The `angle` that puts tooth 1 (space 1) of a spline cut about `axis`
/// along the x axis of `frame`, a spline's frame ([`MOUNT`]) in the same
/// coordinates; None when that runs along the axis.
pub(crate) fn tooth_angle(axis: Vec3, frame: &Transform) -> Option<f64> {
    let (axis_up, _) = canonical(axis);
    let x_axis = DatumPlane::from_normal([0.0; 3], axis_up, None)
        .frame()
        .x_axis;
    angle_about(axis_up, x_axis, std::array::from_fn(|r| frame.linear[r][0]))
}

/// A spline's frame ([`MOUNT`]): at `origin` on the axis, x through tooth 1
/// at `angle` about `axis_up` from `x_axis`, z along `axis`.
fn spline_frame(origin: Vec3, axis: Vec3, axis_up: Vec3, x_axis: Vec3, angle: f64) -> Transform {
    let (s, c) = angle.sin_cos();
    let x = add(scale(x_axis, c), scale(cross(axis_up, x_axis), s));
    let y = cross(axis, x);
    Transform {
        linear: std::array::from_fn(|r| [x[r], y[r], axis[r]]),
        translation: origin,
    }
}

/// The axis pointing the way whose first clearly non-zero coordinate is
/// positive, and whether that is the other way (-1) or not (1).
fn canonical(axis: Vec3) -> (Vec3, f64) {
    let sign = axis
        .iter()
        .find(|v| v.abs() > 1.0e-6)
        .map_or(1.0, |v| v.signum());
    (scale(axis, sign), sign)
}

fn cut<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    target: &K::Shape,
    tool: &K::Shape,
    op: BooleanOp,
) -> Result<K::Shape, String> {
    let output = ctx
        .kernel
        .boolean(op, &[target], tool)
        .map_err(kernel_error)?;
    let mut pieces = output.pieces.into_iter();
    match (pieces.next(), pieces.next()) {
        (Some(piece), None) => Ok(piece.shape),
        _ => Err("the run-out leaves no single cutter".to_owned()),
    }
}

fn cone<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    origin: Vec3,
    axis: Vec3,
    shape: PrimitiveShape,
) -> Result<K::Shape, String> {
    ctx.kernel
        .primitive(&PrimitiveSpec {
            feature: ctx.uid,
            frame: DatumPlane::from_normal(origin, axis, None).frame(),
            shape,
        })
        .map_err(kernel_error)
}

/// A length for a message: at most four decimals.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl FeatureInfo for ShaftSplineDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, std::iter::once(&self.face));
        if let Some(mate) = self.mate {
            references.features.insert(mate);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, std::slice::from_ref(&self.face), "face")?;
        self.check_fields()?;
        if let Some(mate) = self.mate {
            let entry = ctx.feature(mate)?;
            match &entry.def {
                FeatureDef::ShaftSpline(def) if def.mate.is_none() => {}
                FeatureDef::ShaftSpline(_) => {
                    return Err(
                        "the mate is itself a mating spline: pick the shaft's spline".to_owned(),
                    );
                }
                // Another component's fails on the timeline, as its other
                // faults do: so a mate Replace Component found nothing for
                // stays, naming the replacement (mitcad#6486).
                _ if self.mate_link.is_some() => {}
                _ => return Err("the mate is not a shaft spline".to_owned()),
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let def: ShaftSplineDef<f64> =
            self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        if self.mate.is_some() {
            // The sizes are the mate's, checked with it.
            return own_lengths(&def).map(|_| ());
        }
        Values::new(&def, &def).map(|_| ())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ShaftSplineDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let own: ShaftSplineDef<f64> = self.map_params(&mut |_, id| ctx.param(*id))?;
        let (sizes, mate_frame) = match self.mate {
            Some(uid) => {
                let mate = mate_def(ctx, uid, self.mate_link.as_ref())?;
                (mate.def, mate.frame)
            }
            None => (own.clone(), None),
        };
        let mut values = Values::new(&own, &sizes)?;
        let seat = Seat {
            shaft: GeomRef::Face {
                body: self.body,
                face: self.face.clone(),
            },
            link: None,
            offset: Some(values.offset),
            flip: self.flip,
            near: self.near,
        };
        let frame = ctx.seat(&seat)?;
        let internal = frame.hole;
        if self.mate.is_some() && !internal {
            return Err("a mating spline goes into a bore: pick the hole's wall".to_owned());
        }
        if internal && values.fit != SplineFit::H {
            return Err(
                "an internal spline is H: the fit class is given on the shaft's spline".to_owned(),
            );
        }
        let length = match values.length {
            Some(length) => length,
            None => frame.length - values.offset,
        };
        if length <= 1.0e-9 {
            return Err("the spline starts past the face's far end".to_owned());
        }
        let (axis_up, sign) = canonical(frame.axis);
        let x_axis = DatumPlane::from_normal(frame.origin, axis_up, None)
            .frame()
            .x_axis;
        if let Some(mate) = mate_frame {
            // Another component's shaft: its tooth 1 where the two are
            // assembled, measured about this bore's axis.
            values.angle = tooth_angle(frame.axis, &mate).ok_or(
                "the shaft's spline lies across the bore where the two are assembled: place the hub on the shaft",
            )?;
        }
        let sketch = SketchFrame {
            origin: frame.origin,
            x_axis,
            y_axis: cross(frame.axis, x_axis),
        };
        let outline = values
            .form
            .outline(internal, values.fit, sign * values.angle)?;
        let radius = frame.diameter / 2.0;
        let tolerance = 1.0e-6 * radius.max(1.0);
        let loops = if internal {
            if radius > outline.minor + tolerance {
                return Err(format!(
                    "the bore is wider than the spline's minor diameter of {} mm",
                    mm(2.0 * outline.minor)
                ));
            }
            vec![outline.segments.clone()]
        } else {
            if radius < outline.major - tolerance {
                return Err(format!(
                    "the shaft is thinner than the spline's major diameter of {} mm",
                    mm(2.0 * outline.major)
                ));
            }
            vec![
                super::gear_profile::circle("outside", radius + OUTSIDE),
                outline.segments.clone(),
            ]
        };
        let mut tool = ctx
            .kernel
            .gear_sweep(&GearSweepSpec {
                feature: ctx.uid,
                frame: sketch,
                loops: &loops,
                turn: 0.0,
                start: 0.0,
                steps: &[GearStep {
                    length: length + values.run_out,
                    twist: 0.0,
                    shift: 0.0,
                }],
                start_name: "start",
                end_name: "end",
            })
            .map_err(kernel_error)?;
        if values.run_out > 0.0 {
            // The spaces' depth falls on a cone from the roots where the
            // spline's length ends to the face's surface.
            let at = add(frame.origin, scale(frame.axis, length));
            let height = values.run_out;
            tool = if internal {
                let ring = cone::<K>(
                    ctx,
                    at,
                    frame.axis,
                    PrimitiveShape::Cylinder {
                        radius: outline.major + OUTSIDE,
                        height,
                    },
                )?;
                let inside = cone::<K>(
                    ctx,
                    at,
                    frame.axis,
                    PrimitiveShape::Cone {
                        radius: outline.major,
                        top_radius: radius,
                        height,
                    },
                )?;
                let beyond = cut(ctx, &ring, &inside, BooleanOp::Cut)?;
                cut(ctx, &tool, &beyond, BooleanOp::Cut)?
            } else {
                let inside = cone::<K>(
                    ctx,
                    at,
                    frame.axis,
                    PrimitiveShape::Cone {
                        radius: outline.minor,
                        top_radius: radius,
                        height,
                    },
                )?;
                cut(ctx, &tool, &inside, BooleanOp::Cut)?
            };
        }
        let body = ctx.surface_body(self.body)?;
        let changes = apply_tool(ctx, BooleanOp::Cut, &[(self.body, body)], &tool, "spline")?;
        let mut output = FeatureOutput {
            changes,
            tool: Some(tool),
            ..FeatureOutput::default()
        };
        // Tooth 1's frame, which a mating spline of another component
        // reads (mitcad#2708).
        output.extras.mount(
            MOUNT,
            spline_frame(frame.origin, frame.axis, axis_up, x_axis, values.angle),
        );
        Ok(output)
    }
}

/// The callout of a spline feature's face (`hole_callouts.rs`): its
/// designation; `mate` the definition a mating spline names, `value` the
/// parameters' values, `internal` whether the spline is in a bore.
pub fn callout(
    def: &ShaftSplineDef,
    mate: Option<&ShaftSplineDef>,
    value: &dyn Fn(ParamId) -> Option<f64>,
    internal: bool,
) -> Option<String> {
    let valued = |d: &ShaftSplineDef| -> Option<ShaftSplineDef<f64>> {
        d.map_params(&mut |_, id| value(*id).ok_or(())).ok()
    };
    let sizes = match (def.mate, mate) {
        (Some(_), Some(mate)) => valued(mate)?,
        (Some(_), None) => return None,
        (None, _) => valued(def)?,
    };
    let form = SplineForm::of(&sizes).ok()?;
    Some(form.designation(internal, def.fit.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_is_taken_one_way() {
        assert_eq!(canonical([0.0, 0.0, -1.0]), ([0.0, 0.0, 1.0], -1.0));
        assert_eq!(canonical([0.0, 0.0, 1.0]), ([0.0, 0.0, 1.0], 1.0));
        let (a, s) = canonical([-0.6, 0.8, 0.0]);
        assert_eq!(s, -1.0);
        assert!((a[0] - 0.6).abs() < 1e-15 && (a[1] + 0.8).abs() < 1e-15);
    }

    fn def(value: serde_json::Value) -> ShaftSplineDef<f64> {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_standard_takes_its_own_fields() {
        let base = serde_json::json!({"body": "F1.b0", "face": "F1:side0"});
        let with = |extra: serde_json::Value| {
            let mut v = base.clone();
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            def(v)
        };
        assert!(
            with(serde_json::json!({"standard": "iso_4156", "module": 2.5, "teeth": 24}))
                .check_fields()
                .is_ok()
        );
        assert_eq!(
            with(serde_json::json!({"standard": "iso_4156", "module": 2.5})).check_fields(),
            Err("an ISO 4156 spline needs teeth".to_owned())
        );
        assert_eq!(
            with(serde_json::json!({"standard": "iso_14", "size": "6x23x26", "teeth": 6}))
                .check_fields(),
            Err("an ISO 14 spline takes no teeth".to_owned())
        );
        assert!(
            with(serde_json::json!({"standard": "iso_14", "size": "6x23x27"}))
                .check_fields()
                .unwrap_err()
                .contains("ISO 14 has no such size")
        );
        assert!(
            with(serde_json::json!({"mate": "F3", "module": 2}))
                .check_fields()
                .unwrap_err()
                .contains("leave out module")
        );
        assert!(
            with(serde_json::json!({"mate": "F3", "fit": "f"}))
                .check_fields()
                .unwrap_err()
                .contains("internal spline is H")
        );
        assert!(
            with(serde_json::json!({}))
                .check_fields()
                .unwrap_err()
                .contains("standard")
        );
        // Another component's mate (mitcad#2708): the link only with a
        // mate.
        assert!(
            with(serde_json::json!({"mate": "F3", "mate_link": {"source": "O1"}}))
                .check_fields()
                .is_ok()
        );
        assert!(
            with(serde_json::json!({"standard": "iso_14", "size": "6x23x26",
                                    "mate_link": {"source": "O1"}}))
            .check_fields()
            .unwrap_err()
            .contains("without a mate")
        );
    }

    #[test]
    fn tooth_1_is_measured_about_the_axis() {
        let up = [0.0, 0.0, 1.0];
        let x = [1.0, 0.0, 0.0];
        let a = angle_about(up, x, [0.0, 2.0, 0.0]).unwrap();
        assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-15);
        // A tilt along the axis does not count; a direction along it has
        // no angle.
        let b = angle_about(up, x, [-1.0, 0.0, 5.0]).unwrap();
        assert!((b - std::f64::consts::PI).abs() < 1e-15);
        assert_eq!(angle_about(up, x, [0.0, 0.0, -1.0]), None);
        // The frame keeps tooth 1 as its x axis, the spline's axis as z,
        // whichever way the axis runs.
        let frame = spline_frame([0.0, 0.0, 40.0], [0.0, 0.0, -1.0], up, x, a);
        let column = |c: usize| -> [f64; 3] { std::array::from_fn(|r| frame.linear[r][c]) };
        assert!((column(0)[1] - 1.0).abs() < 1e-15 && column(0)[0].abs() < 1e-15);
        assert_eq!(column(2), [0.0, 0.0, -1.0]);
        assert!((angle_about(up, x, column(0)).unwrap() - a).abs() < 1e-15);
    }

    #[test]
    fn a_splines_frame_gives_its_angle_back() {
        // Whichever way the axis runs (mitcad#6486): the angle is written
        // into a hub's spline whose mate goes.
        for axis in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, -0.6, 0.8],
        ] {
            let (up, _) = canonical(axis);
            let x = DatumPlane::from_normal([0.0; 3], up, None).frame().x_axis;
            for angle in [0.0, 0.7, -2.5] {
                let frame = spline_frame([3.0, 4.0, 5.0], axis, up, x, angle);
                let back = tooth_angle(axis, &frame).unwrap();
                assert!((back - angle).abs() < 1e-14, "{axis:?} {angle}: {back}");
            }
        }
        // Tooth 1 along the axis: none.
        let across = spline_frame(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            0.0,
        );
        assert_eq!(tooth_angle([1.0, 0.0, 0.0], &across), None);
    }

    #[test]
    fn designations_name_the_standard_and_the_fit() {
        let iso = SplineForm::of(&def(
            serde_json::json!({"body": "F1.b0", "face": "F1:side0",
            "standard": "iso_4156", "module": 2.5, "teeth": 24}),
        ))
        .unwrap();
        assert_eq!(
            iso.designation(false, SplineFit::F),
            "EXT 24z x 2.5m x 30P x f ISO 4156"
        );
        assert_eq!(
            iso.designation(true, SplineFit::F),
            "INT 24z x 2.5m x 30P x H ISO 4156"
        );
        let din = SplineForm::of(&def(
            serde_json::json!({"body": "F1.b0", "face": "F1:side0",
            "standard": "din_5480", "reference_diameter": 25, "module": 1.25, "teeth": 18}),
        ))
        .unwrap();
        assert_eq!(
            din.designation(false, SplineFit::H),
            "DIN 5480 W 25x1.25x18 h"
        );
        assert_eq!(
            din.designation(true, SplineFit::H),
            "DIN 5480 N 25x1.25x18 H"
        );
        let straight = SplineForm::of(&def(
            serde_json::json!({"body": "F1.b0", "face": "F1:side0",
            "standard": "iso_14", "size": "6 x 23 x 26"}),
        ))
        .unwrap();
        assert_eq!(
            straight.designation(false, SplineFit::E),
            "ISO 14 6x23x26 e"
        );
    }
}
