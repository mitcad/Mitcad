// SPDX-License-Identifier: MIT
//! Coil: a helix (or a flat spiral) with a circular, square or triangular
//! section, placed on a plane at a point in the plane's coordinates, with
//! the operations of an extrusion. The axis is the plane's normal; the
//! coil starts on the plane, on the side of the centre the plane's x axis
//! points to. `at` places it by picked geometry instead (mitcad#656,
//! `place_at.rs`): its frame is the plane, its origin the centre. A helical
//! coil can have flat ends, as a helix's (`start`, `end`; mitcad#3361).

use serde::{Deserialize, Serialize};

use super::extrude::{Operation, apply_operation, check_participants, participant_bodies};
use super::geom_ref::{GeomRef, Want};
use super::helix::{EndAngle, HelixEnd};
use super::place_at::{PlaceAt, map_at};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::sweeps::{CoilPosition, CoilSection, CoilSpec};

/// How the helix is sized (the coil types).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Helix<P = ParamId> {
    RevolutionsAndHeight {
        revolutions: P,
        height: P,
    },
    RevolutionsAndPitch {
        revolutions: P,
        pitch: P,
    },
    HeightAndPitch {
        height: P,
        pitch: P,
    },
    /// A flat spiral growing `pitch` in radius per revolution.
    Spiral {
        revolutions: P,
        pitch: P,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoilDef<P = ParamId> {
    /// An origin plane, a construction plane or a planar face; none with
    /// `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// The centre, in the plane's coordinates.
    #[serde(default)]
    pub center: [f64; 2],
    /// The diameter the section lies on (see `section_position`).
    pub diameter: P,
    pub helix: Helix<P>,
    /// A cone's angle: positive widens the coil as it rises (not for a
    /// spiral).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clockwise: bool,
    #[serde(default, skip_serializing_if = "is_circular")]
    pub section: CoilSection,
    #[serde(default, skip_serializing_if = "is_on_center")]
    pub section_position: CoilPosition,
    /// The diameter of the circle, or of the circle round the square or the
    /// triangle.
    pub section_size: P,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Placed by picked geometry instead of `plane` and `center`
    /// (mitcad#656, `place_at.rs`).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt<P>>,
    /// Flat ends (mitcad#3361), as a helix's ([`HelixEnd`]): over the
    /// flat part the section turns without rising (the start's on the
    /// plane), over the transition the pitch changes linearly between zero
    /// and the pitch; both in addition to the turns at the full pitch. None
    /// for the pitch all the way; not for a spiral.
    #[serde(
        default = "super::pattern::none",
        skip_serializing_if = "Option::is_none"
    )]
    pub start: Option<HelixEnd<P>>,
    #[serde(
        default = "super::pattern::none",
        skip_serializing_if = "Option::is_none"
    )]
    pub end: Option<HelixEnd<P>>,
    /// Keep Appearances of a join (mitcad#5765, as an extrusion's,
    /// mitcad#5763): where the join merges several existing bodies into
    /// one, the faces of the bodies merged into it keep their looks. Left
    /// out or false: the joined body shows its own look alone; the other
    /// operations bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    /// Whether the side faces of a square or triangular section, which the
    /// coil has in pieces of a third of a turn (`side0#4`), also have the
    /// names they had when each was one face (`side0_whole`, mitcad#7056):
    /// references saved then are found by those. Adding a coil sets it to
    /// false ([`CoilDef::settle_names`]), reading a design saved before the
    /// choice to true (`file/coil_names.rs`); none means true.
    #[serde(
        default = "super::pattern::none",
        skip_serializing_if = "Option::is_none"
    )]
    pub whole_names: Option<bool>,
    /// The names of its sides that the design holds and that may have been
    /// saved for other faces or edges than they find now, since the file did
    /// not tell whether the faces were in pieces when they were picked
    /// (mitcad#7056): set when such a design is read, told as warnings
    /// (`coil_sides.rs`), taken off by Auto Fix ([`CoilDef::keep_names`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsure_names: Vec<UnsureNames>,
}

/// The names in [`CoilDef::unsure_names`] that one feature holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsureNames {
    /// The feature; the coil itself for the names the design holds outside
    /// its features (appearances, print settings, …).
    pub feature: FeatureUid,
    pub names: Vec<String>,
}

fn is_circular(section: &CoilSection) -> bool {
    *section == CoilSection::Circular
}

fn is_on_center(position: &CoilPosition) -> bool {
    *position == CoilPosition::OnCenter
}

impl<P> CoilDef<P> {
    pub const TYPE: &'static str = "coil";
    pub const BASE_NAME: &'static str = "Coil";

    // Written by hand: the helix maps by its kind (`helix.pitch`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<CoilDef<Q>, E> {
        let helix = match &self.helix {
            Helix::RevolutionsAndHeight {
                revolutions,
                height,
            } => Helix::RevolutionsAndHeight {
                revolutions: f("helix.revolutions", revolutions)?,
                height: f("helix.height", height)?,
            },
            Helix::RevolutionsAndPitch { revolutions, pitch } => Helix::RevolutionsAndPitch {
                revolutions: f("helix.revolutions", revolutions)?,
                pitch: f("helix.pitch", pitch)?,
            },
            Helix::HeightAndPitch { height, pitch } => Helix::HeightAndPitch {
                height: f("helix.height", height)?,
                pitch: f("helix.pitch", pitch)?,
            },
            Helix::Spiral { revolutions, pitch } => Helix::Spiral {
                revolutions: f("helix.revolutions", revolutions)?,
                pitch: f("helix.pitch", pitch)?,
            },
        };
        Ok(CoilDef {
            plane: self.plane.clone(),
            center: self.center,
            diameter: f("diameter", &self.diameter)?,
            helix,
            angle: self.angle.as_ref().map(|v| f("angle", v)).transpose()?,
            clockwise: self.clockwise,
            section: self.section,
            section_position: self.section_position,
            section_size: f("section_size", &self.section_size)?,
            operation: self.operation,
            participants: self.participants.clone(),
            at: map_at(&self.at, &mut *f)?,
            start: self
                .start
                .as_ref()
                .map(|e| e.map_params(f, "start"))
                .transpose()?,
            end: self
                .end
                .as_ref()
                .map(|e| e.map_params(f, "end"))
                .transpose()?,
            keep_appearances: self.keep_appearances,
            whole_names: self.whole_names,
            unsure_names: self.unsure_names.clone(),
        })
    }

    /// Gives a coil added by a command without `whole_names` the pieces'
    /// names alone (mitcad#7056), and one edited without it what the coil
    /// it replaces (`before`) had, so that the references to it keep being
    /// found. An edit that gives no unsure names keeps those it had: only
    /// Auto Fix takes them off ([`CoilDef::keep_names`]).
    pub(crate) fn settle_names(&mut self, before: Option<&Self>) {
        if self.whole_names.is_none() {
            self.whole_names = before.map_or(Some(false), |b| b.whole_names);
        }
        if self.unsure_names.is_empty()
            && let Some(before) = before
        {
            self.unsure_names.clone_from(&before.unsure_names);
        }
    }

    /// Takes the names `feature` holds off [`CoilDef::unsure_names`]: they
    /// mean what they find. Whether there were any.
    pub fn keep_names(&mut self, feature: FeatureUid) -> bool {
        let before = self.unsure_names.len();
        self.unsure_names.retain(|unsure| unsure.feature != feature);
        self.unsure_names.len() != before
    }
}

/// Whether a feature's warning is about names a coil lists as unsure
/// ([`CoilDef::unsure_names`]).
pub fn is_unsure_name(warning: &str) -> bool {
    super::coil_sides::is_unsure(warning)
}

/// The values that must be above zero.
#[derive(Debug, Clone, Copy)]
enum Positive {
    Revolutions,
    Height,
    Pitch,
    Diameter,
    SectionSize,
}

/// A value that must be above zero; one whole message for each, as a word
/// put into a message stays English in the translated one (mitcad#7834).
fn above_zero(v: f64, which: Positive) -> Result<f64, String> {
    if v > 0.0 && v.is_finite() {
        return Ok(v);
    }
    Err(match which {
        Positive::Revolutions => {
            format!("the coil's revolutions must be greater than zero, got {v}")
        }
        Positive::Height => format!("the coil's height must be greater than zero, got {v}"),
        Positive::Pitch => format!("the coil's pitch must be greater than zero, got {v}"),
        Positive::Diameter => format!("the coil's diameter must be greater than zero, got {v}"),
        Positive::SectionSize => {
            format!("the coil's section size must be greater than zero, got {v}")
        }
    })
}

/// Revolutions, pitch and whether it is a spiral, from the helix's values.
fn turns(helix: &Helix, value: &dyn Fn(ParamId) -> f64) -> Result<(f64, f64, bool), String> {
    let positive = |id: ParamId, which: Positive| above_zero(value(id), which);
    Ok(match helix {
        Helix::RevolutionsAndHeight {
            revolutions,
            height,
        } => {
            let n = positive(*revolutions, Positive::Revolutions)?;
            (n, positive(*height, Positive::Height)? / n, false)
        }
        Helix::RevolutionsAndPitch { revolutions, pitch } => (
            positive(*revolutions, Positive::Revolutions)?,
            positive(*pitch, Positive::Pitch)?,
            false,
        ),
        Helix::HeightAndPitch { height, pitch } => {
            let p = positive(*pitch, Positive::Pitch)?;
            (positive(*height, Positive::Height)? / p, p, false)
        }
        Helix::Spiral { revolutions, pitch } => (
            positive(*revolutions, Positive::Revolutions)?,
            positive(*pitch, Positive::Pitch)?,
            true,
        ),
    })
}

fn check_values(def: &CoilDef, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
    let (_, _, spiral) = turns(&def.helix, value)?;
    above_zero(value(def.diameter), Positive::Diameter)?;
    above_zero(value(def.section_size), Positive::SectionSize)?;
    if let Some(id) = def.angle {
        let angle = value(id);
        if spiral && angle != 0.0 {
            return Err("a spiral coil has no angle".to_owned());
        }
        if !(angle.is_finite() && angle.abs() < std::f64::consts::FRAC_PI_2) {
            return Err(format!(
                "the coil's angle must be less than 90 degrees either way, got {angle} rad"
            ));
        }
    }
    end_angles(def, value, spiral)?;
    Ok(())
}

/// An end's angle, zero or more; one whole message for each.
fn end_angle(v: f64, which: EndAngle) -> Result<f64, String> {
    if v >= 0.0 && v.is_finite() {
        return Ok(v);
    }
    Err(match which {
        EndAngle::StartFlat => "the coil's flat start must be an angle of zero or more",
        EndAngle::StartTransition => "the coil's start transition must be an angle of zero or more",
        EndAngle::EndTransition => "the coil's end transition must be an angle of zero or more",
        EndAngle::EndFlat => "the coil's flat end must be an angle of zero or more",
    }
    .to_owned())
}

/// The angles of the ends as [`CoilSpec::ends`] takes them (mitcad#3361):
/// the start's flat part and transition, the end's transition and flat part
/// (zero where there is none). Each is zero or more; a flat part is less
/// than a full turn (a longer one would lie on itself); a spiral has none.
fn end_angles(
    def: &CoilDef,
    value: &dyn Fn(ParamId) -> f64,
    spiral: bool,
) -> Result<[f64; 4], String> {
    let angle = |id: ParamId, which: EndAngle| end_angle(value(id), which);
    let mut ends = [0.0; 4];
    if let Some(e) = &def.start {
        ends[0] = angle(e.flat_angle, EndAngle::StartFlat)?;
        ends[1] = angle(e.transition_angle, EndAngle::StartTransition)?;
    }
    if let Some(e) = &def.end {
        ends[2] = angle(e.transition_angle, EndAngle::EndTransition)?;
        ends[3] = angle(e.flat_angle, EndAngle::EndFlat)?;
    }
    if spiral && ends.iter().any(|a| *a > 0.0) {
        return Err("a spiral coil has no flat ends".to_owned());
    }
    let full_turn = std::f64::consts::TAU - 1e-12;
    if ends[0] >= full_turn {
        return Err(
            "the coil's flat start must be less than a full turn, or the coil lies on itself"
                .to_owned(),
        );
    }
    if ends[3] >= full_turn {
        return Err(
            "the coil's flat end must be less than a full turn, or the coil lies on itself"
                .to_owned(),
        );
    }
    Ok(ends)
}

impl FeatureInfo for CoilDef {
    fn references(&self) -> References {
        let mut references = References::default();
        if let Some(plane) = &self.plane {
            plane.add_to(&mut references);
        }
        if let Some(at) = &self.at {
            at.add_to(&mut references);
        }
        for body in &self.participants {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_participants(ctx, self.operation, &self.participants)?;
        // On a plane, or placed by picked geometry (mitcad#656).
        match (&self.plane, &self.at) {
            (Some(plane), None) => plane.check(ctx, Want::Plane),
            (None, Some(at)) => {
                if self.center != [0.0, 0.0] {
                    return Err("a coil placed by at takes no center".to_owned());
                }
                at.check(ctx)
            }
            (None, None) => Err("a coil needs a plane or a placement (at)".to_owned()),
            (Some(_), Some(_)) => Err("a coil placed by at takes no plane".to_owned()),
        }
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_values(self, value)
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }

    fn keeps_merged_appearances(&self) -> bool {
        self.keep_appearances && self.operation == Operation::Join
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.operation, &self.participants)
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for CoilDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let participants = participant_bodies(ctx, self.operation, &self.participants)?;
        let mut values = Vec::new();
        let _ = self.map_params(&mut |_, id: &ParamId| {
            values.push(*id);
            Ok::<_, ()>(())
        });
        let mut read = Vec::new();
        for id in values {
            read.push((id, ctx.param(id)?));
        }
        let value = |id: ParamId| {
            read.iter()
                .find(|(p, _)| *p == id)
                .map_or(f64::NAN, |(_, v)| *v)
        };
        check_values(self, &value)?;
        let (revolutions, pitch, spiral) = turns(&self.helix, &value)?;
        let ends = end_angles(self, &value, spiral)?;
        let frame = match (&self.plane, &self.at) {
            // Placed by picked geometry (mitcad#656).
            (_, Some(at)) => ctx.place_def(at)?.frame,
            (Some(plane), None) => {
                let plane = ctx.plane(plane)?.frame();
                SketchFrame {
                    origin: plane.point(self.center),
                    ..plane
                }
            }
            (None, None) => return Err("a coil needs a plane or a placement (at)".to_owned()),
        };
        let spec = CoilSpec {
            feature: ctx.uid,
            frame,
            diameter: value(self.diameter),
            revolutions,
            pitch,
            angle: self.angle.map_or(0.0, value),
            spiral,
            clockwise: self.clockwise,
            section: self.section,
            position: self.section_position,
            size: value(self.section_size),
            ends,
            whole_names: self.whole_names.unwrap_or(true),
        };
        let tool = ctx.kernel.coil(&spec).map_err(|e| e.to_string())?;
        apply_operation(ctx, self.operation, participants, tool, "coil")
    }
}
