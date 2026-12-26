// SPDX-License-Identifier: MIT
//! Shaft Groove (mitcad#6397; reference/holes-machine-elements.md "Shaft
//! grooves"): a retaining ring's groove, a key's keyway or a groove of
//! typed sizes, cut into a shaft's or a bore's cylindrical face. The sizes
//! come from the standards' tables ([`tables`]) by the face's diameter,
//! read again at each recompute, or by a chosen `size`; `width`,
//! `diameter` and `depth` given replace the table's.
//!
//! The face is read as a Shaft Spline's is ([`super::seat`]): its axis, the
//! end measured from (the end nearer `near`, the other one with `flip`),
//! its diameter and length, and whether it is a hole's wall. `offset` runs
//! from that end to the groove's near wall, or to its far one
//! (`offset_to`), which is the wall a ring that holds a part bears on; left
//! out it is the standard's smallest margin, 0 for a keyway.
//!
//! A keyway's `length` left out is the longest standard key that fits a
//! shaft, and the whole face in a bore. Its ends are round (form A) or
//! square (form B); where it reaches an end of the face it is open there.
//! It lies `angle` from the x axis a spline's tooth 1 is measured from
//! ([`super::shaft_spline`]). `mate` names a shaft's keyway: the bore's
//! takes its standard, size, width and side, also through `mate_link` from
//! another component where the two are assembled.
//!
//! The body keeps its id. The groove's faces are `wall_a`, `bottom` and
//! `wall_b` (a ring's, `wall_a` nearer the end measured from), or `side_a`,
//! `side_b`, `end_a`, `end_b` and `bottom` (a keyway's). The result keeps
//! the frame [`MOUNT`]: a ring's on the axis at the far wall, z out of that
//! wall into the groove; a keyway's in the middle of its bottom, z out of
//! the material, x along the axis. Library parts are placed on it.
//!
//! The feature owns the read-only parameter `size_parameter`, the size it
//! found, and a keyway's `length_parameter`, its length: a ring or a key
//! placed on the groove takes its size from them.

/// The standards' sizes.
pub use mitcad_model_leaves::features::shaft_groove::tables;
pub use mitcad_model_leaves::length_text::mm;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, dot, scale};

use super::base::apply_tool;
use super::face_refs::{add_faces, check_faces, kernel_error};
use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::seat::Seat;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo, FeatureOutput,
    RecomputeRole, References, is_false,
};
use crate::datum::{DatumPlane, Vec3};
use crate::expr::{ParamKind, ParamSpec, Unit};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BooleanOp, GearStep, GearSweepSpec, Kernel};
use crate::links::OccurrenceLink;
use crate::notice::NoticePlace;
use crate::parameters::{ParamId, Parameters};
use crate::profile::{SegmentGeometry, SketchFrame};
use crate::recompute::Read;
use crate::topo::FaceName;
use crate::transform::Transform;
use mitcad_model_base::segments::NamedSegment;
pub use tables::GrooveStandard;
use tables::{KeyRow, RingRow};

/// How far the tool reaches past the round surface, mm.
const OUTSIDE: f64 = 1.0;

/// Lengths closer than this are the same, mm.
const SAME: f64 = 1.0e-6;

/// How far a mate's way out of the shaft may lean along the bore (the sine
/// of its angle): a keyway more than about 0.6 degrees askew does not run
/// along the bore.
const ASKEW: f64 = 0.01;

/// The name of the frame a groove's result keeps.
pub const MOUNT: &str = "groove";

fn none<P>() -> Option<P> {
    None
}

/// What the groove is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrooveKind {
    RetainingRing,
    Keyway,
    /// A ring groove of a typed width and bottom diameter.
    Custom,
}

/// The wall of a ring's groove its offset runs to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OffsetTo {
    #[default]
    NearSide,
    FarSide,
}

fn is_near(to: &OffsetTo) -> bool {
    *to == OffsetTo::NearSide
}

/// The ends of a shaft's keyway.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywayEnds {
    /// Form A.
    #[default]
    Round,
    /// Form B.
    Square,
}

/// How a key sits, for the drawing's text: the model is nominal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyFit {
    #[default]
    Normal,
    Tight,
    Free,
}

impl KeyFit {
    /// The width's tolerance class in a shaft or a hub (`hole`).
    pub fn class(self, hole: bool) -> &'static str {
        match (self, hole) {
            (Self::Normal, false) => "N9",
            (Self::Normal, true) => "JS9",
            (Self::Tight, _) => "P9",
            (Self::Free, false) => "H9",
            (Self::Free, true) => "D10",
        }
    }
}

/// A groove cut into a shaft's or a bore's cylindrical face (see the
/// module's documentation). Lengths in millimetres, angles in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct ShaftGrooveDef<P = ParamId> {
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
    pub kind: GrooveKind,
    /// Left out: by the face for a ring (DIN 471 on a shaft, DIN 472 in a
    /// bore), DIN 6885-1 for a keyway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<GrooveStandard>,
    /// The ring's nominal diameter (DIN 6799's groove diameter), the key's
    /// width; left out by the face's diameter.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size: Option<P>,
    /// A shaft's keyway this bore's one mates with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate: Option<FeatureUid>,
    /// The mate is another component's, seen where this link says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate_link: Option<OccurrenceLink>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    #[serde(default, skip_serializing_if = "is_near")]
    pub offset_to: OffsetTo,
    /// Replaces the table's width.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    /// A ring groove's bottom diameter; replaces the table's.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    /// A keyway's depth from the round surface's highest point; replaces
    /// the table's.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub depth: Option<P>,
    /// A keyway's length.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// A shaft's keyway; default round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<KeywayEnds>,
    /// A keyway's angle about the axis; default 0.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// A keyway's; default normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<KeyFit>,
    /// The feature's own read-only parameter: the size found. Made by the
    /// document; a custom groove has none.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size_parameter: Option<P>,
    /// The feature's own read-only parameter: a keyway's length.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub length_parameter: Option<P>,
}

/// The slot of [`ShaftGrooveDef::size_parameter`].
const SIZE_PARAMETER: &str = "size_parameter";
/// The slot of [`ShaftGrooveDef::length_parameter`].
const LENGTH_PARAMETER: &str = "length_parameter";

impl<P> ShaftGrooveDef<P> {
    pub const TYPE: &'static str = "shaft_groove";
    pub const BASE_NAME: &'static str = "ShaftGroove";

    map_params! {
        ShaftGrooveDef {
            body: copy,
            face: clone,
            near: copy,
            flip: copy,
            kind: copy,
            standard: copy,
            size: option,
            mate: copy,
            mate_link: clone,
            offset: option,
            offset_to: copy,
            width: option,
            diameter: option,
            depth: option,
            length: option,
            ends: copy,
            angle: option,
            fit: copy,
            size_parameter: option,
            length_parameter: option,
        }
    }

    /// The fields its kind takes are there, and no others.
    fn check_fields(&self) -> Result<(), String> {
        if self.near.is_some_and(|p| p.iter().any(|v| !v.is_finite())) {
            return Err("the picked point must be finite".to_owned());
        }
        if self.mate_link.is_some() && self.mate.is_none() {
            return Err(NO_MATE.to_owned());
        }
        let far = self.offset_to == OffsetTo::FarSide;
        let ring = self.kind != GrooveKind::Keyway;
        let custom = self.kind == GrooveKind::Custom;
        let mated = self.mate.is_some();
        // Each field, whether it is given and whether the kind takes it.
        let refused: Vec<&str> = [
            ("standard", self.standard.is_some(), !custom && !mated),
            ("size", self.size.is_some(), !custom && !mated),
            ("mate", mated, !ring),
            ("offset_to", far, ring),
            ("diameter", self.diameter.is_some(), ring),
            ("depth", self.depth.is_some(), !ring),
            ("length", self.length.is_some(), !ring),
            ("ends", self.ends.is_some(), !ring && !mated),
            ("angle", self.angle.is_some(), !ring && !mated),
            ("fit", self.fit.is_some(), !ring),
        ]
        .into_iter()
        .filter(|(_, given, taken)| *given && !taken)
        .map(|(name, _, _)| name)
        .collect();
        if !refused.is_empty() {
            let fields = refused.join(", ");
            return Err(match self.kind {
                GrooveKind::RetainingRing => format!("a retaining ring's groove takes no {fields}"),
                GrooveKind::Custom => format!("a custom ring groove takes no {fields}"),
                GrooveKind::Keyway if mated => format!(
                    "a hub's keyway takes its standard, size and angle from its mate: leave out {fields}"
                ),
                GrooveKind::Keyway => format!("a keyway takes no {fields}"),
            });
        }
        if custom && (self.width.is_none() || self.diameter.is_none()) {
            return Err("a custom ring groove needs its width and its bottom diameter".to_owned());
        }
        if let Some(standard) = self.standard
            && standard.is_ring() != ring
        {
            let name = standard.name();
            return Err(if ring {
                format!("{name} is for keys: select a retaining ring's standard")
            } else {
                format!("{name} is for retaining rings: select a key's standard")
            });
        }
        Ok(())
    }
}

/// What a mate that is no shaft's keyway is told.
const NO_MATE: &str = "Pick a face of a shaft's keyway.";

impl ShaftGrooveDef {
    /// The parameters the feature sets itself.
    pub(crate) fn own_parameters(&self) -> impl Iterator<Item = ParamId> {
        self.size_parameter.into_iter().chain(self.length_parameter)
    }

    /// The parameters its own values use (not those it sets).
    pub(crate) fn used_parameters(&self) -> Vec<ParamId> {
        let mut used = Vec::new();
        let _ = self.map_params(&mut |slot, id: &ParamId| {
            if slot != SIZE_PARAMETER && slot != LENGTH_PARAMETER {
                used.push(*id);
            }
            Ok::<_, ()>(())
        });
        used
    }
}

/// Gives a groove the parameters it sets: those it has (`old`, by slot),
/// else new ones (`ring_size1`, `key_size1`, `key_length1`), and none its
/// kind does not have. Returns the names of the new ones.
pub(crate) fn settle_parameters(
    params: &mut Parameters,
    def: &mut ShaftGrooveDef,
    owner: FeatureUid,
    owner_name: &str,
    old: &dyn Fn(&str) -> Option<ParamId>,
) -> Result<Vec<String>, String> {
    let mut created = Vec::new();
    let keyway = def.kind == GrooveKind::Keyway;
    let slots = [
        (
            SIZE_PARAMETER,
            &mut def.size_parameter,
            def.kind != GrooveKind::Custom,
            if keyway { "key_size" } else { "ring_size" },
            "size",
        ),
        (
            LENGTH_PARAMETER,
            &mut def.length_parameter,
            keyway,
            "key_length",
            "length",
        ),
    ];
    for (slot, field, wanted, prefix, what) in slots {
        if !wanted {
            *field = None;
            continue;
        }
        if let Some(id) = *field
            && params.owner(id) != Some(owner)
        {
            return Err(format!(
                "a groove sets the parameter of its {what} itself: leave out {}",
                params.name(id)
            ));
        }
        let kept = field.or_else(|| {
            old(slot).filter(|id| params.get(*id).is_some() && params.owner(*id) == Some(owner))
        });
        *field = Some(match kept {
            Some(id) => {
                params.set_kind(id, ParamKind::Reference);
                id
            }
            None => {
                let unit = Unit::of_length(params.context().default_length_unit);
                let name = params.table().unused_name(prefix);
                let spec = ParamSpec::from_value(ParamKind::Reference, &name, 0.0, unit)
                    .with_comment(&format!("{owner_name} {what}"));
                created.push(name);
                params.add(spec, Some(owner)).map_err(|e| e.to_string())?
            }
        });
    }
    Ok(created)
}

/// A key's width for a message: a square inch key's in inches.
fn key_name(standard: GrooveStandard, width: f64) -> String {
    if standard.is_inch() {
        format!("{} in", mm(width / 25.4))
    } else {
        format!("{} mm", mm(width))
    }
}

/// Why a standard has no ring for a diameter, with the nearest sizes.
fn no_ring(standard: GrooveStandard, diameter: f64, hole: bool) -> String {
    let name = standard.name();
    let d = mm(diameter);
    if standard == GrooveStandard::Din6799 {
        let rows = tables::rings(standard);
        let from = rows.iter().map(|r| r.from).fold(f64::INFINITY, f64::min);
        let to = rows.iter().map(|r| r.to).fold(0.0, f64::max);
        return format!(
            "{name} has no ring for a {d} mm shaft. Its rings are for shafts of {} mm to {} mm: change the shaft, select a Size or use Custom Ring Groove.",
            mm(from),
            mm(to)
        );
    }
    let sizes = tables::rings(standard).iter().map(|r| r.size);
    match (tables::nearest(sizes, diameter), hole) {
        ((Some(a), Some(b)), false) => format!(
            "{name} has no ring for a {d} mm shaft. The nearest sizes are {} mm and {} mm: change the shaft, select a Size or use Custom Ring Groove.",
            mm(a),
            mm(b)
        ),
        ((Some(a), Some(b)), true) => format!(
            "{name} has no ring for a {d} mm bore. The nearest sizes are {} mm and {} mm: change the bore, select a Size or use Custom Ring Groove.",
            mm(a),
            mm(b)
        ),
        ((a, b), false) => format!(
            "{name} has no ring for a {d} mm shaft. The nearest size is {} mm: change the shaft, select a Size or use Custom Ring Groove.",
            mm(a.or(b).unwrap_or(0.0))
        ),
        ((a, b), true) => format!(
            "{name} has no ring for a {d} mm bore. The nearest size is {} mm: change the bore, select a Size or use Custom Ring Groove.",
            mm(a.or(b).unwrap_or(0.0))
        ),
    }
}

/// Why a standard has no key for a diameter.
fn no_key(standard: GrooveStandard, diameter: f64, hole: bool) -> String {
    let name = standard.name();
    let rows = tables::keys(standard);
    let over = mm(rows.first().map_or(0.0, |r| r.over));
    let to = mm(rows.last().map_or(0.0, |r| r.to));
    let d = mm(diameter);
    if hole {
        format!(
            "{name} has no key for a {d} mm bore. Its keys are for bores over {over} mm up to {to} mm: change the bore or select a Size."
        )
    } else {
        format!(
            "{name} has no key for a {d} mm shaft. Its keys are for shafts over {over} mm up to {to} mm: change the shaft or select a Size."
        )
    }
}

/// Why By Diameter finds no size of a standard for a shaft or a bore
/// (`hole`) of `diameter`: the message the feature fails with, for its
/// panel. None when it finds one.
pub fn no_size_for(standard: GrooveStandard, diameter: f64, hole: bool) -> Option<String> {
    if standard.is_ring() {
        tables::ring_for(standard, diameter)
            .is_none()
            .then(|| no_ring(standard, diameter, hole))
    } else {
        tables::key_for(standard, diameter)
            .is_none()
            .then(|| no_key(standard, diameter, hole))
    }
}

/// Why a standard has no such size.
fn no_size(standard: GrooveStandard, size: f64) -> String {
    let name = standard.name();
    let sizes: Vec<f64> = if standard.is_ring() {
        tables::rings(standard).iter().map(|r| r.size).collect()
    } else {
        tables::keys(standard).iter().map(|r| r.width).collect()
    };
    let said = |v: f64| key_name(standard, v);
    match tables::nearest(sizes.into_iter(), size) {
        (Some(a), Some(b)) => format!(
            "{name} has no size {}. The nearest sizes are {} and {}.",
            said(size),
            said(a),
            said(b)
        ),
        (a, b) => format!(
            "{name} has no size {}. The nearest size is {}.",
            said(size),
            said(a.or(b).unwrap_or(0.0))
        ),
    }
}

/// The standard a groove on a shaft or in a bore (`hole`) has, checked
/// against the face.
fn standard_for(
    kind: GrooveKind,
    given: Option<GrooveStandard>,
    hole: bool,
) -> Result<GrooveStandard, String> {
    let standard = given.unwrap_or(match (kind, hole) {
        (GrooveKind::Keyway, _) => GrooveStandard::Din6885,
        (_, false) => GrooveStandard::Din471,
        (_, true) => GrooveStandard::Din472,
    });
    if standard.fits(hole) {
        return Ok(standard);
    }
    let name = standard.name();
    Err(if hole {
        format!("{name} is for shafts, and this face is a bore: use DIN 472.")
    } else {
        format!("{name} is for bores, and this face is a shaft: use DIN 471.")
    })
}

/// A groove's sizes on a face, worked out from the definition, the tables
/// and the face: where its walls are from the end measured from, and how
/// deep it is.
#[derive(Debug, Clone, PartialEq)]
struct Sizes {
    /// The size that names it, for its own parameter.
    size: f64,
    /// The walls' (a keyway's ends') distances from the end.
    near: f64,
    far: f64,
    width: f64,
    /// The bottom's distance from the axis.
    bottom: f64,
    /// What builds with a caveat.
    warnings: Vec<String>,
}

impl Sizes {
    /// The groove lies on the face.
    fn check_place(&self, length: f64) -> Result<(), String> {
        if self.near < -SAME {
            return Err(format!(
                "The groove starts before the end of the face: it is {} mm wide and its far side is {} mm from the end.",
                mm(self.far - self.near),
                mm(self.far)
            ));
        }
        if self.far > length + SAME {
            return Err(format!(
                "The groove runs past the end of the face: the face is {} mm long, the groove ends at {} mm.",
                mm(length),
                mm(self.far)
            ));
        }
        Ok(())
    }
}

/// The face a groove is cut into, as the sizes need it.
#[derive(Debug, Clone, Copy)]
struct Round {
    diameter: f64,
    length: f64,
    hole: bool,
}

fn ring_sizes(def: &ShaftGrooveDef<f64>, face: Round) -> Result<Sizes, String> {
    let Round {
        diameter,
        length,
        hole,
    } = face;
    let mut warnings = Vec::new();
    let mut named = None;
    let row: Option<&RingRow> = if def.kind == GrooveKind::Custom {
        None
    } else {
        let standard = standard_for(def.kind, def.standard, hole)?;
        named = Some(standard);
        Some(match def.size {
            None => tables::ring_for(standard, diameter)
                .ok_or_else(|| no_ring(standard, diameter, hole))?,
            Some(size) => {
                let row = tables::ring_of(standard, size).ok_or_else(|| no_size(standard, size))?;
                if !row.fits(diameter) {
                    let (s, d) = (mm(row.size), mm(diameter));
                    warnings.push(if standard == GrooveStandard::Din6799 {
                        format!(
                            "The ring of size {s} is for shafts of {} mm to {} mm: this shaft is {d} mm.",
                            mm(row.from),
                            mm(row.to)
                        )
                    } else if hole {
                        format!("The ring of size {s} is for a {s} mm bore: this bore is {d} mm.")
                    } else {
                        format!("The ring of size {s} is for a {s} mm shaft: this shaft is {d} mm.")
                    });
                }
                row
            }
        })
    };
    let margin = row.map_or(0.0, |r| r.margin);
    let width = def.width.or(row.map(|r| r.width)).unwrap_or(f64::NAN);
    let across = def.diameter.or(row.map(|r| r.bottom)).unwrap_or(f64::NAN);
    if !hole && across >= diameter - SAME {
        return Err(format!(
            "The groove's bottom, {} mm across, is not below the shaft's surface of {} mm.",
            mm(across),
            mm(diameter)
        ));
    }
    if hole && across <= diameter + SAME {
        return Err(format!(
            "The groove's bottom, {} mm across, is not outside the bore's surface of {} mm.",
            mm(across),
            mm(diameter)
        ));
    }
    let near = match def.offset_to {
        OffsetTo::NearSide => def.offset.unwrap_or(margin),
        OffsetTo::FarSide => def.offset.unwrap_or(margin + width) - width,
    };
    let sizes = Sizes {
        size: row.map_or(f64::NAN, |r| r.size),
        near,
        far: near + width,
        width,
        bottom: across / 2.0,
        warnings,
    };
    sizes.check_place(length)?;
    let mut sizes = sizes;
    let left = sizes.near.min(length - sizes.far).max(0.0);
    if let Some(standard) = named
        && left < margin - SAME
    {
        let (name, left, least) = (standard.name(), mm(left), mm(margin));
        sizes.warnings.push(if hole {
            format!(
                "The groove is {left} mm from the bore's end: {name} asks for at least {least} mm."
            )
        } else {
            format!(
                "The groove is {left} mm from the shaft's end: {name} asks for at least {least} mm."
            )
        });
    }
    Ok(sizes)
}

/// What a hub's keyway takes from its mate: the standard, the key's width
/// b, a typed width of the keyway, and the way out of the shaft.
struct Mate {
    standard: GrooveStandard,
    size: f64,
    width: Option<f64>,
    out: Vec3,
}

fn key_sizes(def: &ShaftGrooveDef<f64>, mate: Option<&Mate>, face: Round) -> Result<Sizes, String> {
    let Round {
        diameter,
        length,
        hole,
    } = face;
    let mut warnings = Vec::new();
    let standard = match mate {
        Some(mate) => mate.standard,
        None => standard_for(def.kind, def.standard, hole)?,
    };
    let row: &KeyRow = match mate.map(|m| m.size).or(def.size) {
        None => {
            tables::key_for(standard, diameter).ok_or_else(|| no_key(standard, diameter, hole))?
        }
        Some(size) => {
            let row = tables::key_of(standard, size).ok_or_else(|| no_size(standard, size))?;
            if !row.fits(diameter) {
                let key = key_name(standard, row.width);
                let (over, to, d) = (mm(row.over), mm(row.to), mm(diameter));
                warnings.push(if hole {
                    format!(
                        "The key {key} wide is for bores over {over} mm up to {to} mm: this bore is {d} mm."
                    )
                } else {
                    format!(
                        "The key {key} wide is for shafts over {over} mm up to {to} mm: this shaft is {d} mm."
                    )
                });
            }
            row
        }
    };
    let width = def
        .width
        .or(mate.and_then(|m| m.width))
        .unwrap_or(row.width);
    if width >= diameter - SAME {
        return Err(if hole {
            format!(
                "The keyway, {} mm wide, is wider than the bore of {} mm.",
                mm(width),
                mm(diameter)
            )
        } else {
            format!(
                "The keyway, {} mm wide, is wider than the shaft of {} mm.",
                mm(width),
                mm(diameter)
            )
        });
    }
    let depth = def.depth.unwrap_or_else(|| row.depth(diameter, hole));
    if !hole && depth >= diameter / 2.0 - SAME {
        return Err(format!(
            "The keyway, {} mm deep, reaches the middle of the shaft.",
            mm(depth)
        ));
    }
    let offset = def.offset.unwrap_or(0.0);
    let room = length - offset;
    if room <= SAME {
        return Err(format!(
            "The groove starts past the end of the face: the face is {} mm long, the groove starts at {} mm.",
            mm(length),
            mm(offset)
        ));
    }
    let along = match def.length {
        Some(along) => along,
        None if hole => room,
        None => tables::key_lengths(row)
            .into_iter()
            .rfind(|l| *l <= room + SAME)
            .unwrap_or(room),
    };
    if !hole
        && let Some((shortest, _)) = row.lengths
        && along < shortest - SAME
    {
        warnings.push(format!(
            "No standard key fits this keyway: the shortest key {} wide is {} mm long.",
            key_name(standard, row.width),
            mm(shortest)
        ));
    }
    let sizes = Sizes {
        size: row.width,
        near: offset,
        far: offset + along,
        width,
        bottom: if hole {
            diameter / 2.0 + depth
        } else {
            diameter / 2.0 - depth
        },
        warnings,
    };
    sizes.check_place(length)?;
    Ok(sizes)
}

/// The outline of a keyway seen from outside, x along the axis from the end
/// measured from, y across: its ends round or square; one that reaches an
/// end of the face is open there.
fn keyway_outline(sizes: &Sizes, length: f64, round: bool) -> Result<Vec<NamedSegment>, String> {
    use std::f64::consts::FRAC_PI_2;
    let w = sizes.width / 2.0;
    let round_a = round && sizes.near > SAME;
    let round_b = round && sizes.far < length - SAME;
    let from = sizes.near + if round_a { w } else { 0.0 };
    let to = sizes.far - if round_b { w } else { 0.0 };
    if to - from <= SAME {
        return Err(format!(
            "The keyway is too short for its round ends: it is {} mm long and {} mm wide.",
            mm(sizes.far - sizes.near),
            mm(sizes.width)
        ));
    }
    let segment = |name: &str, geometry: SegmentGeometry| NamedSegment {
        name: name.to_owned(),
        geometry,
    };
    let line = |start: [f64; 2], end: [f64; 2]| SegmentGeometry::Line { start, end };
    let arc = |x: f64, start_angle: f64| SegmentGeometry::Arc {
        center: [x, 0.0],
        radius: w,
        start_angle,
        end_angle: start_angle + 2.0 * FRAC_PI_2,
    };
    Ok(vec![
        segment("side_a", line([from, -w], [to, -w])),
        segment(
            "end_b",
            if round_b {
                arc(to, -FRAC_PI_2)
            } else {
                line([to, -w], [to, w])
            },
        ),
        segment("side_b", line([to, w], [from, w])),
        segment(
            "end_a",
            if round_a {
                arc(from, FRAC_PI_2)
            } else {
                line([from, w], [from, -w])
            },
        ),
    ])
}

/// The values of a definition that do not need the face.
fn check_numbers(def: &ShaftGrooveDef<f64>) -> Result<(), String> {
    for (value, positive) in [
        (def.size, "the size must be greater than zero"),
        (def.width, "the width must be greater than zero"),
        (
            def.diameter,
            "the bottom diameter must be greater than zero",
        ),
        (def.depth, "the depth must be greater than zero"),
        (def.length, "the length must be greater than zero"),
    ] {
        if value.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
            return Err(positive.to_owned());
        }
    }
    if def.offset.is_some_and(|v| !(v.is_finite() && v >= 0.0)) {
        return Err("the offset must not be negative".to_owned());
    }
    if def.angle.is_some_and(|v| !v.is_finite()) {
        return Err("the angle must be a number".to_owned());
    }
    Ok(())
}

/// The shaft's keyway a hub's one mates with, at this point of the
/// timeline, in the feature's coordinates.
fn mate_of<K: Kernel>(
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
        .ok_or("the shaft's keyway it mates with no longer exists")?;
    let FeatureDef::ShaftGroove(def) = &entry.def else {
        // Another component's: also a mate Replace Component found nothing
        // for (mitcad#6886).
        return Err(if link.is_some() {
            "the component it mates with has no such keyway: pick the shaft's keyway".to_owned()
        } else {
            NO_MATE.to_owned()
        });
    };
    if def.kind != GrooveKind::Keyway || def.mate.is_some() {
        return Err(NO_MATE.to_owned());
    }
    let result = ctx.env.result_of(uid);
    let output = result.and_then(|r| r.output.clone());
    let made = result.is_some_and(|r| r.status.is_ok());
    ctx.reads
        .push(Read::Output(uid, output.as_ref().map(|o| o.version)));
    let moved = match link {
        None if entry.component != ctx.component() => {
            return Err(
                "the mate is in another component: pick the shaft's keyway in its occurrence"
                    .to_owned(),
            );
        }
        None => Transform::IDENTITY,
        Some(link) => {
            let (component, transform) = ctx.linked(link).map_err(|e| {
                crate::notice::said(
                    "the occurrence of the shaft's keyway it mates with is no longer in the design",
                    format!("the mate's occurrence: {e}"),
                )
            })?;
            if entry.component != component {
                return Err(
                    "the mate is not in the component its occurrence places: pick the shaft's keyway again"
                        .to_owned(),
                );
            }
            transform
        }
    };
    let own = output
        .as_ref()
        .and_then(|o| o.extras.mounts.as_ref())
        .and_then(|m| m.get(MOUNT).copied())
        .filter(|_| made)
        .ok_or("the shaft's keyway it mates with is not made at this point of the timeline")?;
    let size = def.size_parameter.ok_or(NO_MATE)?;
    let frame = moved.after(&own);
    Ok(Mate {
        standard: def.standard.unwrap_or(GrooveStandard::Din6885),
        size: ctx.param(size)?,
        width: def.width.map(|id| ctx.param(id)).transpose()?,
        out: std::array::from_fn(|r| frame.linear[r][2]),
    })
}

/// The direction square to `axis` at `angle` from the x axis a spline's
/// tooth 1 is measured from, about the axis's canonical way.
fn direction(axis: Vec3, angle: f64) -> Vec3 {
    let (x, y) = angle_axes(axis);
    let (s, c) = angle.sin_cos();
    add(scale(x, c), scale(y, s))
}

/// The directions at 0 and at 90 degrees about `axis`, whichever way it
/// runs.
fn angle_axes(axis: Vec3) -> (Vec3, Vec3) {
    let sign = axis
        .iter()
        .find(|v| v.abs() > 1.0e-6)
        .map_or(1.0, |v| v.signum());
    let up = scale(axis, sign);
    let x = DatumPlane::from_normal([0.0; 3], up, None).frame().x_axis;
    (x, cross(up, x))
}

/// The `angle` of a keyway about `axis` whose way from the axis to its
/// bottom is `out` (both of length 1), as [`direction`] reads it; None when
/// that leans along the axis, where a mating keyway fails.
pub(crate) fn angle_of(axis: Vec3, out: Vec3) -> Option<f64> {
    if dot(out, axis).abs() > ASKEW {
        return None;
    }
    let (x, y) = angle_axes(axis);
    Some(dot(out, y).atan2(dot(out, x)))
}

fn frame_of(origin: Vec3, x: Vec3, z: Vec3) -> Transform {
    let y = cross(z, x);
    Transform {
        linear: std::array::from_fn(|r| [x[r], y[r], z[r]]),
        translation: origin,
    }
}

impl FeatureInfo for ShaftGrooveDef {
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
            match &ctx.feature(mate)?.def {
                FeatureDef::ShaftGroove(def)
                    if def.kind == GrooveKind::Keyway && def.mate.is_none() => {}
                FeatureDef::ShaftGroove(_) => return Err(NO_MATE.to_owned()),
                // Another component's fails on the timeline: so a mate
                // Replace Component found nothing for stays, naming the
                // replacement (mitcad#6886).
                _ if self.mate_link.is_some() => {}
                _ => return Err(NO_MATE.to_owned()),
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let def: ShaftGrooveDef<f64> =
            self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        check_numbers(&def)
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    // Its frame and the sizes it sets are not stored.
    fn stored(&self) -> bool {
        false
    }

    // It sets its size's and length's parameters.
    fn role(&self) -> RecomputeRole {
        RecomputeRole::Barrier
    }
}

impl<K: Kernel> Evaluate<K> for ShaftGrooveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // Its own parameters are results, not read.
        let own: ShaftGrooveDef<f64> = self.map_params(&mut |slot, id| {
            if slot == SIZE_PARAMETER || slot == LENGTH_PARAMETER {
                Ok(0.0)
            } else {
                ctx.param(*id)
            }
        })?;
        check_numbers(&own)?;
        let seat = Seat {
            shaft: GeomRef::Face {
                body: self.body,
                face: self.face.clone(),
            },
            link: None,
            offset: None,
            flip: self.flip,
            near: self.near,
        };
        let frame = ctx.seat(&seat)?;
        let mate = match self.mate {
            Some(uid) => Some(mate_of(ctx, uid, self.mate_link.as_ref())?),
            None => None,
        };
        let face = Round {
            diameter: frame.diameter,
            length: frame.length,
            hole: frame.hole,
        };
        let keyway = self.kind == GrooveKind::Keyway;
        // What is wrong with the sizes is about the picked face.
        let about = |message: String| {
            super::geom_ref::placed_at(
                NoticePlace::face(self.face.to_string()),
                self.body,
                &message,
                format!("face {}: {message}", self.face),
            )
        };
        if mate.is_some() && !face.hole {
            return Err(about(
                "Mate With is for a hub's keyway: pick the wall of its bore.".to_owned(),
            ));
        }
        if face.hole && self.ends.is_some() {
            return Err(about(
                "a bore's keyway runs open to its ends: only a shaft's keyway has round or square ends"
                    .to_owned(),
            ));
        }
        let sizes = if keyway {
            key_sizes(&own, mate.as_ref(), face)
        } else {
            ring_sizes(&own, face)
        }
        .map_err(about)?;
        let radius = face.diameter / 2.0;
        let at = |along: f64| add(frame.end, scale(frame.axis, along));
        let (sketch, loops, height, names, mount);
        if keyway {
            // Out of the shaft at the keyway: the mate's way, seen square
            // to this axis, or the angle's.
            let out = match &mate {
                Some(mate) => {
                    let along = dot(mate.out, frame.axis);
                    let across = add(mate.out, scale(frame.axis, -along));
                    if along.abs() > ASKEW {
                        return Err(about(
                            "the shaft's keyway lies across the bore where the two are assembled: place the hub on the shaft"
                                .to_owned(),
                        ));
                    }
                    mitcad_vec3::unit(across).ok_or("the mate's keyway has no direction")?
                }
                None => direction(frame.axis, own.angle.unwrap_or(0.0)),
            };
            // From outside the material to the bottom.
            let edge = (radius * radius - sizes.width * sizes.width / 4.0)
                .max(0.0)
                .sqrt();
            let (from, into) = if face.hole {
                (edge - OUTSIDE.min(edge / 2.0), out)
            } else {
                (radius + OUTSIDE, scale(out, -1.0))
            };
            sketch = SketchFrame {
                origin: add(frame.end, scale(out, from)),
                x_axis: frame.axis,
                y_axis: cross(into, frame.axis),
            };
            let round = !face.hole && own.ends.unwrap_or_default() == KeywayEnds::Round;
            loops = vec![keyway_outline(&sizes, face.length, round).map_err(about)?];
            height = (sizes.bottom - from).abs();
            names = ("outside", "bottom");
            mount = frame_of(
                add(at((sizes.near + sizes.far) / 2.0), scale(out, sizes.bottom)),
                frame.axis,
                scale(into, -1.0),
            );
        } else {
            let x = direction(frame.axis, 0.0);
            sketch = SketchFrame {
                origin: at(sizes.near),
                x_axis: x,
                y_axis: cross(frame.axis, x),
            };
            let circle = super::gear_profile::circle;
            loops = if face.hole {
                vec![
                    circle("bottom", sizes.bottom),
                    circle("inside", radius - OUTSIDE.min(radius / 2.0)),
                ]
            } else {
                vec![
                    circle("outside", radius + OUTSIDE),
                    circle("bottom", sizes.bottom),
                ]
            };
            height = sizes.width;
            names = ("wall_a", "wall_b");
            mount = frame_of(at(sizes.far), x, scale(frame.axis, -1.0));
        }
        let tool = ctx
            .kernel
            .gear_sweep(&GearSweepSpec {
                feature: ctx.uid,
                frame: sketch,
                loops: &loops,
                turn: 0.0,
                start: 0.0,
                steps: &[GearStep {
                    length: height,
                    twist: 0.0,
                    shift: 0.0,
                }],
                start_name: names.0,
                end_name: names.1,
            })
            .map_err(kernel_error)?;
        let body = ctx.surface_body(self.body)?;
        let changes = apply_tool(ctx, BooleanOp::Cut, &[(self.body, body)], &tool, "groove")?;
        for warning in &sizes.warnings {
            ctx.warn_at(
                warning.clone(),
                vec![NoticePlace::face(format!("{}:bottom", ctx.uid))],
            );
        }
        let mut output = FeatureOutput {
            changes,
            tool: Some(tool),
            ..FeatureOutput::default()
        };
        output.extras.mount(MOUNT, mount);
        if let Some(id) = self.size_parameter {
            output.extras.measured.push((id, sizes.size));
        }
        if let Some(id) = self.length_parameter {
            output.extras.measured.push((id, sizes.far - sizes.near));
        }
        Ok(output)
    }
}

/// A face a callout stands on: a groove's sizes as built.
#[derive(Debug, Clone, Copy)]
pub struct CalloutFace {
    /// The diameter of the shaft or the bore.
    pub diameter: f64,
    pub hole: bool,
}

/// The lines a Hole Callout writes on a groove's face
/// (`hole_callouts.rs`): the designation (`DIN 471 - 25`, `DIN 6885-1 - 8 ×
/// 7 × 32`; a custom groove has none), then the width and the bottom's
/// diameter or the depth with their tolerances (`1.3 H13 × Ø23.9 h12`, `8
/// N9 ↧ 4 +0.2/0`). `value` gives the parameters' values, `length` writes
/// a length in the drawing's units, `mate` is the keyway a hub's one mates
/// with. A typed value has no tolerance, the table's is not for it.
pub fn callout(
    def: &ShaftGrooveDef,
    mate: Option<&ShaftGrooveDef>,
    value: &dyn Fn(ParamId) -> Option<f64>,
    face: CalloutFace,
    length: &dyn Fn(f64) -> String,
) -> Option<Vec<String>> {
    let CalloutFace { diameter, hole } = face;
    let own: ShaftGrooveDef<f64> = def.map_params(&mut |_, id| value(*id).ok_or(())).ok()?;
    let with = |text: String, class: &str| {
        if class.is_empty() {
            text
        } else {
            format!("{text} {class}")
        }
    };
    if def.kind == GrooveKind::Custom {
        return Some(vec![format!(
            "{} × Ø{}",
            length(own.width?),
            length(own.diameter?)
        )]);
    }
    let size = own.size_parameter?;
    if def.kind == GrooveKind::RetainingRing {
        let standard = standard_for(def.kind, def.standard, hole).ok()?;
        let row = tables::ring_of(standard, size)?;
        let width = own
            .width
            .map_or_else(|| with(length(row.width), &row.width_class), length);
        let bottom = own
            .diameter
            .map_or_else(|| with(length(row.bottom), &row.bottom_class), length);
        return Some(vec![
            format!("{} - {}", standard.name(), mm(row.size)),
            format!("{width} × Ø{bottom}"),
        ]);
    }
    let standard = match (def.mate, mate) {
        (Some(_), None) => return None,
        (_, Some(mate)) => mate.standard,
        (None, None) => def.standard,
    }
    .unwrap_or(GrooveStandard::Din6885);
    let mate_width = match mate.and_then(|m| m.width) {
        Some(id) => Some(value(id)?),
        None => None,
    };
    let row = tables::key_of(standard, size)?;
    let along = own.length_parameter?;
    let name = standard.name();
    // The key's own designation has its length; a hub's keyway, as long as
    // the hub, does not.
    let designation = if standard.is_inch() {
        format!(
            "{name} - {} × {} in",
            mm(row.width / 25.4),
            mm(row.height / 25.4)
        )
    } else if hole {
        format!("{name} - {} × {}", mm(row.width), mm(row.height))
    } else {
        format!(
            "{name} - {} × {} × {}",
            mm(row.width),
            mm(row.height),
            mm(along)
        )
    };
    let width = match own.width.or(mate_width) {
        Some(w) => length(w),
        // The classes are DIN 6885-1's.
        None if standard.is_inch() => length(row.width),
        None => with(length(row.width), def.fit.unwrap_or_default().class(hole)),
    };
    let depth = own.depth.map_or_else(
        || with(length(row.depth(diameter, hole)), &row.depth_tolerance),
        length,
    );
    Some(vec![designation, format!("{width} ↧ {depth}")])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(extra: serde_json::Value) -> ShaftGrooveDef<f64> {
        let mut value = serde_json::json!({"body": "F1.b0", "face": "F1:side0"});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    const SHAFT: Round = Round {
        diameter: 25.0,
        length: 40.0,
        hole: false,
    };

    #[test]
    fn a_kind_takes_its_own_fields() {
        let refused = |extra| def(extra).check_fields().unwrap_err();
        assert!(
            def(serde_json::json!({"kind": "retaining_ring"}))
                .check_fields()
                .is_ok()
        );
        assert_eq!(
            refused(serde_json::json!({"kind": "retaining_ring", "depth": 1, "fit": "tight"})),
            "a retaining ring's groove takes no depth, fit"
        );
        assert_eq!(
            refused(serde_json::json!({"kind": "keyway", "offset_to": "far_side"})),
            "a keyway takes no offset_to"
        );
        assert_eq!(
            refused(serde_json::json!({"kind": "custom", "width": 3})),
            "a custom ring groove needs its width and its bottom diameter"
        );
        assert_eq!(
            refused(serde_json::json!({"kind": "keyway", "standard": "din_471"})),
            "DIN 471 is for retaining rings: select a key's standard"
        );
        assert_eq!(
            refused(serde_json::json!({"kind": "keyway", "mate": "F2", "size": 8})),
            "a hub's keyway takes its standard, size and angle from its mate: leave out size"
        );
    }

    #[test]
    fn a_keyway_takes_the_longest_key_that_fits() {
        let sizes = key_sizes(&def(serde_json::json!({"kind": "keyway"})), None, SHAFT).unwrap();
        assert_eq!((sizes.size, sizes.near, sizes.far), (8.0, 0.0, 40.0));
        assert_eq!(sizes.bottom, 8.5);
        let from_5 = def(serde_json::json!({"kind": "keyway", "offset": 5}));
        assert_eq!(key_sizes(&from_5, None, SHAFT).unwrap().far, 37.0);
        let short = def(serde_json::json!({"kind": "keyway", "length": 12}));
        assert_eq!(
            key_sizes(&short, None, SHAFT).unwrap().warnings,
            ["No standard key fits this keyway: the shortest key 8 mm wide is 18 mm long."]
        );
    }

    #[test]
    fn a_keyways_direction_gives_its_angle_back() {
        // Whichever way the axis runs (mitcad#6886): the angle is written
        // into a hub's keyway whose mate goes.
        for axis in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, -0.6, 0.8],
        ] {
            for angle in [0.0, 0.7, -2.5] {
                let back = angle_of(axis, direction(axis, angle)).unwrap();
                assert!((back - angle).abs() < 1e-14, "{axis:?} {angle}: {back}");
            }
        }
        // Leaning along the axis: none.
        assert_eq!(angle_of([1.0, 0.0, 0.0], [0.6, 0.8, 0.0]), None);
    }

    #[test]
    fn a_keyway_is_open_where_it_reaches_the_end() {
        let ends = |offset: f64| {
            let sizes = key_sizes(
                &def(serde_json::json!({"kind": "keyway", "offset": offset, "length": 20})),
                None,
                SHAFT,
            )
            .unwrap();
            keyway_outline(&sizes, SHAFT.length, true)
                .unwrap()
                .iter()
                .map(|s| matches!(s.geometry, SegmentGeometry::Arc { .. }))
                .collect::<Vec<_>>()
        };
        assert_eq!(ends(5.0), [false, true, false, true]);
        assert_eq!(ends(0.0), [false, true, false, false]);
        assert_eq!(ends(20.0), [false, false, false, true]);
    }
}
