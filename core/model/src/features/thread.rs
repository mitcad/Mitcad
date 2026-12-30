// SPDX-License-Identifier: MIT
//! Thread: a screw thread on cylindrical faces.
//! A cosmetic thread changes no geometry; it is data on the faces that the
//! `threads` query lists for display. A modelled thread builds its
//! standard's profile on the faces: the 60-degree one (ISO metric, Unified
//! and NPT threads), or the 55-degree one of the Whitworth (BSW, BSF, G)
//! and ISO 7-1 (R, Rc, Rp) threads, flanks at 27.5 degrees to the radius,
//! whose crests and roots are flat (P/6 wide at the size's d and d1; the
//! standard's rounding, r = 0.137329 P, is left out; mitcad#3606): the
//! basic profile of
//! the size, or the profile of given diameters (a tolerance class's, as
//! .f3d designs store them), turned about its axis by an angle, with
//! optional extra radial and flank clearance for a looser fit (mitcad#195).
//! Either may have a chamfer cut at its free ends (mitcad#304), a cosmetic
//! one too.
//!
//! A modelled straight thread's ends (mitcad#1300): its grooves run out by
//! a pitch through an end of the face with nothing of the body beyond it,
//! and also through one beyond which material lies only on the material's
//! side of the crest (a cone or a countersink that opens away from a
//! hole's thread, a shaft's end chamfer or a neck narrowing away from its
//! thread): they cut into that face as far as they reach it and leave no
//! flat lip. A floor, a shoulder or the hole or shaft going on across the
//! crest stops them flat at the end. End chamfers are cut only at the
//! free ends (a cone already there is the chamfer). Where a partial
//! thread's part ends inside its face and Chamfer Ends asks for that end,
//! the chamfer is the run-out: the grooves go on past the end inside a
//! cone at the chamfer's angle, narrowing from an internal thread's major
//! diameter at the end to the face, widening from an external thread's
//! minor diameter to the face, so that they fade out of it; without a
//! chamfer there the end stays flat. `ends` `flat` keeps the ends as they
//! were cut before: flat at every end that is not free, no run-outs along
//! the chamfers. A modelled thread made or edited by a command without
//! `ends` gets `run_out` ([`ThreadDef::settle_ends`]); one in a design file
//! written before `ends` existed is read as `flat`, so that saved designs
//! (a fillet on an edge of the thread's end, say) keep their shape and
//! names; an import sets `flat` where its source program leaves the lip.
//!
//! A custom thread (mitcad#893) takes a major diameter and a pitch of its
//! own (`custom`, expressions) on the 60-degree profile, or on the profile
//! of the standard it is based on (`custom.basis`, mitcad#4503: Unified,
//! Whitworth with its Rounded Crests and Roots, trapezoidal with its crest
//! clearance), with a designation (`custom.designation`) and a class of
//! that standard (`thread.class`), both labels only; a trapezoidal
//! thread is modelled with the 30-degree profile of ISO 2901 and its crest
//! clearance (`ThreadData::profile`). A modelled thread may have several
//! starts (`starts`, or a trapezoidal designation's lead over its pitch):
//! the grooves evenly spaced round the axis, the lead `starts` pitches.
//!
//! A taper pipe thread (NPT, ISO 7-1 `R`/`Rc`; mitcad#733) is tapered 1:16
//! on the diameter from where it starts: an internal thread at its opening,
//! an external one at its free end (see `ThreadSpec`). Even a cosmetic one
//! changes the geometry: it tapers the bore to its minor diameter (the
//! face's material inside that cone goes), or a shaft to its major diameter.
//! Its diameters at the start are the size's (`ThreadData::taper_start`) or
//! given (`diameters`, as .f3d designs store them). It has no end
//! chamfers.
//!
//! A straight metric thread, modelled or cosmetic, may have an undercut
//! at its ends (mitcad#3137, [`undercut`]): a groove from the public
//! tables (ISO 4755 for an external thread, IS 1369-3's forms for a
//! tapped hole's recess), cut into the geometry after the thread. A
//! modelled thread's grooves run into it (mitcad#5242,
//! [`undercut::UndercutGrooves`]): `run_in` for a thread made or edited by
//! a command, `flat` (as cut before) for one in a design file written
//! before, settled with `ends` ([`ThreadDef::settle_ends`]).

use serde::{Deserialize, Serialize};

// What sets a misfitting face's diameter (mitcad#1632).
pub mod fit;
pub use fit::{FitSource, ThreadFitMiss};
// Thread undercuts from the public tables (mitcad#3137).
pub mod undercut;
pub use undercut::{ThreadUndercut, UndercutForm};

use super::hole::ThreadedWall;
use super::reference::FaceRef;
use super::thread_table::{self, ThreadBasis, ThreadData, ThreadStandard};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{
    Axis, Cylinder, Kernel, ThreadChamfer, ThreadFadeOut, ThreadSpec, ThreadTaper, UndercutSpec,
};
use crate::parameters::ParamId;
use crate::topo::FaceName;
use crate::transform::Transform;

/// A face a pattern or mirror put a cosmetic Thread feature on by its place
/// (a pattern of the thread alone, mitcad#733): no copied feature made the
/// face, so its name does not tell of the thread, and the pattern keeps it
/// with its result (mitcad#6742). The threads query lists the thread there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedThread {
    /// The Thread feature.
    pub thread: FeatureUid,
    pub body: BodyUid,
    pub face: FaceName,
    /// The face as it was before the thread, whose end chamfers, undercut or
    /// cone take some or all of it.
    pub cylinder: Cylinder,
    /// What the thread there was scaled by, on a copy of another size
    /// (mitcad#7129).
    #[serde(default, skip_serializing_if = "ThreadScale::is_none")]
    pub scale: ThreadScale,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_iso(standard: &ThreadStandard) -> bool {
    *standard == ThreadStandard::IsoMetric
}

/// A thread size of a standard (`ThreadInfo` in .f3d designs): `M10x1.5` and `6g`,
/// or `1/4-20 UNC` and `2A`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadSize {
    #[serde(default, skip_serializing_if = "is_iso")]
    pub standard: ThreadStandard,
    /// The size in the standard's table; none for a custom thread
    /// (mitcad#893), whose size the feature gives.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub right_handed: bool,
}

impl ThreadSize {
    pub fn data(&self) -> Result<ThreadData, String> {
        thread_table::lookup(self.standard, &self.designation)
    }

    /// Checks the designation, and the class for an internal or external
    /// thread (either when unknown).
    pub fn check(&self, internal: Option<bool>) -> Result<ThreadData, String> {
        let data = self.data()?;
        if let Some(class) = &self.class {
            thread_table::check_class(self.standard, class, internal)?;
        }
        // ISO 7-1 names the side: `Rc` and `Rp` internal, `R` external
        // (mitcad#733, mitcad#6297).
        if let Some(internal) = internal {
            thread_table::check_side(&data, internal)?;
        }
        Ok(data)
    }
}

/// A custom thread's size (mitcad#893): its major diameter and its pitch,
/// on the 60-degree profile (`ThreadData::custom`), or on the profile of
/// the standard it is based on, with a designation of its own (mitcad#4503,
/// `ThreadData::custom_on`). Its class is the thread's (`ThreadSize::class`),
/// one of the basis's; the designation and the class are labels only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomSize<P = ParamId> {
    pub major: P,
    pub pitch: P,
    /// The standard it is based on (mitcad#4503): its profile's rules and
    /// its classes. ISO metric without (custom threads saved before).
    #[serde(default, skip_serializing_if = "ThreadBasis::is_iso")]
    pub basis: ThreadBasis,
    /// Its designation (mitcad#4503): literal text naming the base size,
    /// without class, hand, lead or starts, written where the thread is
    /// named; nothing is read from it. `<major>x<pitch>` (`10x0.5`) is
    /// written without.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    /// The size of a thread library it was chosen from (mitcad#4520): the
    /// place, the size's id and the version copied. The feature never
    /// reads the library to rebuild; its values above are the copy. A
    /// change of the basis, the major diameter, the pitch or the
    /// designation takes it away (the thread is then detached from the
    /// library's updates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ThreadOrigin>,
}

/// Where a custom thread's size came from (mitcad#4520): a size of the
/// user's (`user`, My library) or the project's (`project`, This project)
/// thread library, by its id and the version copied, and a newer version
/// the design kept its own values over ("Keep these"): not offered again
/// until the library's size changes again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadOrigin {
    pub library: String,
    pub id: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined: Option<u32>,
}

impl ThreadOrigin {
    /// Whether it names the same size version as `other` (what it declined
    /// aside).
    pub fn same_size(&self, other: &ThreadOrigin) -> bool {
        self.library == other.library && self.id == other.id && self.version == other.version
    }

    /// Checks it: a place of a thread library, an id and a version of 1 or
    /// more.
    pub fn check(&self) -> Result<(), String> {
        if self.library != "user" && self.library != "project" {
            return Err(format!(
                "a thread size's origin is a thread library, `user` or `project`, not `{}`",
                self.library
            ));
        }
        if !crate::thread_library::valid_id(&self.id) {
            return Err("a thread size's origin needs the id of the library's size".to_owned());
        }
        if self.version == 0 {
            return Err("a thread size's origin needs the version copied, 1 or more".to_owned());
        }
        Ok(())
    }
}

/// A thread's or a tapped hole's custom size (mitcad#4520), if it has one.
pub fn custom_size_of<P>(def: &super::FeatureDef<P>) -> Option<&CustomSize<P>> {
    match def {
        super::FeatureDef::Thread(thread) => thread.custom.as_ref(),
        super::FeatureDef::Hole(hole) => hole.thread.as_ref().and_then(|t| t.custom.as_ref()),
        _ => None,
    }
}

/// [`custom_size_of`], to change.
pub fn custom_size_mut<P>(def: &mut super::FeatureDef<P>) -> Option<&mut CustomSize<P>> {
    match def {
        super::FeatureDef::Thread(thread) => thread.custom.as_mut(),
        super::FeatureDef::Hole(hole) => hole.thread.as_mut().and_then(|t| t.custom.as_mut()),
        _ => None,
    }
}

impl<P> CustomSize<P> {
    /// The size with its values mapped, under `<prefix>major` and
    /// `<prefix>pitch`.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<CustomSize<Q>, E> {
        Ok(CustomSize {
            major: f(&format!("{prefix}major"), &self.major)?,
            pitch: f(&format!("{prefix}pitch"), &self.pitch)?,
            basis: self.basis,
            designation: self.designation.clone(),
            origin: self.origin.clone(),
        })
    }

    /// The size at a major diameter and a pitch (its evaluated values) on
    /// its basis, named by its designation (mitcad#4503).
    pub fn data(&self, major: f64, pitch: f64) -> Result<ThreadData, String> {
        ThreadData::custom_on(self.basis, major, pitch, &self.designation)
    }

    /// [`CustomSize::data`] of a thread that may give its profile's
    /// diameters itself (`own_profile`, mitcad#7288): the calculated
    /// profile, which is not cut then, needs no core.
    pub fn data_for(
        &self,
        major: f64,
        pitch: f64,
        own_profile: bool,
    ) -> Result<ThreadData, String> {
        if own_profile {
            ThreadData::custom_with_profile(self.basis, major, pitch, &self.designation)
        } else {
            self.data(major, pitch)
        }
    }

    /// Takes the designation's outer spaces off (a command's, mitcad#4503).
    pub(crate) fn settle(&mut self) {
        let trimmed = self.designation.trim();
        if trimmed.len() != self.designation.len() {
            self.designation = trimmed.to_owned();
        }
    }
}

/// Checks that a thread's size is either the table's or custom
/// (mitcad#893): a custom thread (`standard` `custom`) has its `custom`
/// size, and only a custom thread has one. A custom thread's class is one
/// of its basis's (mitcad#4503), of the side `internal` names (either when
/// unknown); its designation is one line of at most 128 characters.
pub(crate) fn check_custom<P>(
    size: &ThreadSize,
    custom: Option<&CustomSize<P>>,
    internal: Option<bool>,
) -> Result<(), String> {
    let is_custom = size.standard == ThreadStandard::Custom;
    if is_custom && custom.is_none() {
        return Err(
            "a custom thread needs its size: `custom` with its `major` diameter and `pitch`"
                .to_owned(),
        );
    }
    if custom.is_some() && !is_custom {
        return Err("only a custom thread (standard `custom`) has a `custom` size".to_owned());
    }
    if let Some(custom) = custom {
        thread_table::check_designation(&custom.designation)?;
        if let Some(origin) = &custom.origin {
            origin.check()?;
        }
        check_custom_class(size, custom.basis, internal)?;
    }
    Ok(())
}

/// Checks a custom thread's class (mitcad#4503): one of its basis's
/// labels, of the side `internal` names (either when unknown), with the
/// messages a size of the basis's table gets; none is fine.
pub(crate) fn check_custom_class(
    size: &ThreadSize,
    basis: ThreadBasis,
    internal: Option<bool>,
) -> Result<(), String> {
    match &size.class {
        Some(class) => thread_table::check_class(basis.standard(), class, internal),
        None => Ok(()),
    }
}

/// A thread's size: the table's for its designation, its class and an
/// ISO 7-1 thread's side checked for an internal or an external face
/// (either when unknown), or a custom thread's of its given major diameter
/// and pitch (mitcad#893) on its basis, its class checked as a table's
/// size's (mitcad#4503).
pub(crate) fn size_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    size: &ThreadSize,
    custom: Option<&CustomSize>,
    internal: Option<bool>,
) -> Result<ThreadData, String> {
    match custom {
        Some(c) if size.standard == ThreadStandard::Custom => {
            let major = ctx.param(c.major)?;
            let pitch = ctx.param(c.pitch)?;
            let data = c.data(major, pitch)?;
            check_custom_class(size, c.basis, internal)?;
            Ok(data)
        }
        _ => size.check(internal),
    }
}

/// The most starts a thread may have.
pub const MAX_STARTS: u32 = 64;

/// A number of starts: a whole number from 1 to [`MAX_STARTS`].
pub(crate) fn starts_value(value: f64) -> Result<u32, String> {
    let whole = value.round();
    if value.is_finite()
        && (value - whole).abs() <= 1e-9
        && (1.0..=f64::from(MAX_STARTS)).contains(&whole)
    {
        Ok(whole as u32)
    } else {
        Err(format!(
            "a thread's number of starts must be a whole number from 1 to {MAX_STARTS}, got {value}"
        ))
    }
}

/// Whether a number of starts suits the size: a designation with a lead
/// (`Tr10x4(P2)`) has its own (2), which `starts` may only repeat.
pub(crate) fn check_starts(starts: u32, data: &ThreadData) -> Result<(), String> {
    if data.starts > 1 && starts != data.starts {
        return Err(format!(
            "{} has {} starts by its lead and pitch, not {starts}: leave out the number of starts",
            data.designation, data.starts
        ));
    }
    Ok(())
}

/// A thread's number of starts (mitcad#893): `starts` (an expression), or
/// its designation's (a trapezoidal thread's lead over its pitch), 1
/// without.
pub(crate) fn thread_starts<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    starts: Option<ParamId>,
    data: &ThreadData,
) -> Result<u32, String> {
    let Some(id) = starts else {
        return Ok(data.starts);
    };
    let starts = starts_value(ctx.param(id)?)?;
    check_starts(starts, data)?;
    Ok(starts)
}

/// The end of the cylinder a partial thread is measured from: where the
/// axis of the face's cylinder points (`HighEnd` in .f3d designs, the default), or
/// the other one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadEnd {
    #[default]
    HighEnd,
    LowEnd,
}

impl ThreadEnd {
    pub fn is_high(&self) -> bool {
        *self == Self::HighEnd
    }
}

/// The ends of a thread that get a chamfer (mitcad#304), measured like
/// `location`: the start is the end `location` names, the end the other
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadChamferEnds {
    Start,
    End,
    Both,
}

impl ThreadChamferEnds {
    /// Whether the low and the high end along the face's cylinder's axis
    /// are asked for, with the thread measured from `location`.
    pub fn low_high(self, location: ThreadEnd) -> (bool, bool) {
        let (start, end) = match self {
            Self::Start => (true, false),
            Self::End => (false, true),
            Self::Both => (true, true),
        };
        if location.is_high() {
            (end, start)
        } else {
            (start, end)
        }
    }
}

/// The default angle of a thread's end chamfer to the axis: 45 degrees
/// (an internal thread's countersink of 90 degrees).
pub const DEFAULT_CHAMFER_ANGLE: f64 = std::f64::consts::FRAC_PI_4;

/// How far (mm) a modelled thread's crest may lie from its face and still
/// be on it, as the OCCT facade tells them apart (`kSame` in
/// `geometry/src/thread.cpp`). A crest off its face takes or covers all of
/// the face along the thread's part (mitcad#628). The facade keeps a face
/// a few micrometres on the material's side of the crest as the crest
/// (`face_on_crest`, mitcad#4529): pieces of it stay between the grooves,
/// but such a face still counts as off here, so the face is measured as it
/// was before the thread, which is the same cylinder.
#[doc(hidden)]
pub const CREST_ON_FACE: f64 = 1e-6;

/// The default diameter of a thread's end chamfer at the end (mitcad#304):
/// a tenth of a pitch below the minor diameter of the size for an external
/// thread, above its major diameter for an internal one, and past the
/// profile's `root` diameter (a class's, moved by a radial clearance) when
/// that lies further out, so that no groove reaches the end's plane. A
/// custom thread's is past its root alone (mitcad#7288): a calculated
/// profile's root lies at or past those diameters anyway, and next to
/// diameters given for the profile the basic size says nothing of the root.
pub fn default_chamfer_diameter(data: &ThreadData, internal: bool, root: Option<f64>) -> f64 {
    let margin = data.pitch / 10.0;
    let basic = if internal { data.major } else { data.minor };
    let root = root.unwrap_or(basic);
    let past = if data.standard == ThreadStandard::Custom {
        root
    } else if internal {
        basic.max(root)
    } else {
        basic.min(root)
    };
    if internal {
        past + margin
    } else {
        past - margin
    }
}

/// Whether a thread part (`thread_part`) reaches the low and the high end
/// of a face of `length` (within a micrometre).
pub(crate) fn part_reaches(part: Option<(f64, f64, bool)>, length: f64) -> (bool, bool) {
    const NEAR: f64 = 1e-6;
    match part {
        None => (true, true),
        Some((l, offset, true)) => (offset + l >= length - NEAR, offset <= NEAR),
        Some((l, offset, false)) => (offset <= NEAR, offset + l >= length - NEAR),
    }
}

/// The diameters of a modelled thread's profile: its crests and roots lie
/// on the major and minor diameters, and it is half a pitch wide at the
/// pitch diameter (`majorDiameter`, `minorDiameter` and `pitchDiameter` of
/// a .f3d design's `ThreadInfo`: the middle of the class's tolerances).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadDiameters<P = ParamId> {
    pub major: P,
    pub minor: P,
    pub pitch: P,
}

/// Checks the diameters given for a thread's profile: finite, above zero
/// and growing from the minor to the pitch to the major one.
pub fn check_diameters(major: f64, minor: f64, pitch: f64) -> Result<(), String> {
    if major.is_finite() && minor > 0.0 && minor < pitch && pitch < major {
        Ok(())
    } else {
        Err(format!(
            "the thread's diameters must grow from the minor ({minor}) to the pitch \
             ({pitch}) to the major one ({major})"
        ))
    }
}

/// Checks that the flanks of a custom thread's profile of given diameters
/// (`major`, `minor` and the pitch diameter) reach both of them before they
/// meet (mitcad#7288): half a pitch wide at the pitch diameter, a tooth and
/// a groove narrow by the flanks' angle on their way to the major and to
/// the minor diameter, and something of each must be left there.
pub(crate) fn check_flanks(
    data: &ThreadData,
    (major, minor, pitch_diameter): (f64, f64, f64),
) -> Result<(), String> {
    let left = |away: f64| data.pitch / 2.0 - away * data.flank_angle().tan();
    if left(major - pitch_diameter) <= 0.0 {
        return Err(
            "the thread's flanks meet before its major diameter: bring the major diameter closer \
             to the pitch diameter or make the pitch longer"
                .to_owned(),
        );
    }
    if left(pitch_diameter - minor) <= 0.0 {
        return Err(
            "the thread's flanks meet before its minor diameter: bring the minor diameter closer \
             to the pitch diameter or make the pitch longer"
                .to_owned(),
        );
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadDef<P = ParamId> {
    /// Cylindrical faces, all internal (hole walls) or all external.
    pub faces: Vec<FaceRef>,
    pub thread: ThreadSize,
    /// Cut the thread into the geometry; cosmetic otherwise.
    #[serde(default, skip_serializing_if = "is_false")]
    pub modeled: bool,
    /// A part of each face, `length` long from `offset`, measured from
    /// `location`; the whole face (`isFullLength` in .f3d designs) without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    #[serde(default, skip_serializing_if = "ThreadEnd::is_high")]
    pub location: ThreadEnd,
    /// A modelled thread's diameters, or a taper pipe thread's where it
    /// starts (mitcad#733); the size's basic ones (D, D1, D2; a taper pipe
    /// thread's at its start) without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub diameters: Option<ThreadDiameters<P>>,
    /// A modelled thread turned about its axis (see `ThreadSpec`); 0
    /// without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// A modelled thread's extra radial clearance per side (see
    /// `ThreadSpec`); 0 without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub radial_clearance: Option<P>,
    /// A modelled thread's extra clearance perpendicular to each flank (see
    /// `ThreadSpec`); 0 without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub flank_clearance: Option<P>,
    /// A chamfer at these ends of each face where the thread runs out
    /// through a free end (mitcad#304), and a modelled thread's run-out
    /// along a cone at the chamfer's angle where its part ends inside the
    /// face (mitcad#1300); none without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chamfer: Option<ThreadChamferEnds>,
    /// The chamfer's angle to the axis; `DEFAULT_CHAMFER_ANGLE` without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chamfer_angle: Option<P>,
    /// The chamfer's diameter at the end; `default_chamfer_diameter` of the
    /// size without (it follows the size).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chamfer_diameter: Option<P>,
    /// A taper pipe thread (`npt`, `iso_taper`) tapered 1:16 on the
    /// diameter (mitcad#733): its cone is cut even when cosmetic, and it
    /// may be modelled (NPT; ISO 7-1 since mitcad#3606). Without it
    /// (threads saved before) a taper pipe thread is a straight one, as it
    /// was: cosmetic only, no cone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub taper: bool,
    /// A custom thread's size (`thread.standard` `custom`, mitcad#893): its
    /// major diameter and pitch; none for a size of the table.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub custom: Option<CustomSize<P>>,
    /// The number of starts (mitcad#893), a whole number of 1 or more: the
    /// grooves evenly spaced round the axis, the lead that many pitches. A
    /// designation with a lead (`Tr10x4(P2)`) gives its own; 1 without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub starts: Option<P>,
    /// How a modelled thread's ends are cut (mitcad#1300, [`ThreadEnds`]).
    /// A stored modelled thread always has it, except in design files
    /// written before it existed, which are read as `flat`; a command
    /// without it means `run_out` ([`ThreadDef::settle_ends`]). Ignored on
    /// a cosmetic thread.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ends: Option<ThreadEnds>,
    /// A modelled straight thread's fade at ends of its part inside the
    /// face (mitcad#3136, [`ThreadFade`]); none without (threads saved
    /// before).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub fade: Option<ThreadFade<P>>,
    /// A thread undercut at ends of its part (mitcad#3137,
    /// [`ThreadUndercut`]), modelled or cosmetic: a groove cut into the
    /// geometry; none without (threads saved before).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub undercut: Option<ThreadUndercut<P>>,
    /// A modelled Whitworth thread's crests and roots rounded as the
    /// standard's profile has them (mitcad#4160, r = 0.137329 P): each crest
    /// one arc tangent to both flanks that touches the crest diameter, each
    /// root two arcs that touch the root diameter, with a flat between them
    /// where the diameters leave room. Flat crests and roots (P/6 wide at
    /// the basic diameters, mitcad#3606) without. A straight thread of one
    /// start without extra clearance only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub rounded: bool,
    /// A modelled thread's faces whole (mitcad#4833): each flank, root and
    /// crest one face over all the turns, as the bodies stored in files
    /// keep threads (the `.f3d` import sets it); each joined face holds
    /// its pieces' names. A face a turn without (later booleans near the
    /// thread are faster on those). Ignored on a cosmetic thread.
    #[serde(default, skip_serializing_if = "is_false")]
    pub whole_faces: bool,
}

/// A modelled straight thread's fade (mitcad#3136): past the asked ends of
/// its part, which must lie inside the face, the grooves taper out to the
/// face over `length` along the axis, from their full depth at the end of
/// the part (`ThreadFadeOut`); [`DEFAULT_FADE_PITCHES`] pitches of the
/// size without (it follows the size). The face must go on at least the
/// fade's length past each such end. `ends` are measured like `location`
/// (as Chamfer Ends'): the start is the end `location` names, the end the
/// other one; `end` without. A tapped hole's fade (`HoleThread::fade`)
/// measures them from the hole's start: its end is the thread's deep end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadFade<P = ParamId> {
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    #[serde(default = "fade_end", skip_serializing_if = "is_fade_end")]
    pub ends: ThreadChamferEnds,
}

impl<P> ThreadFade<P> {
    /// The fade with its length mapped, under `<prefix>length`.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ThreadFade<Q>, E> {
        Ok(ThreadFade {
            length: self
                .length
                .as_ref()
                .map(|v| f(&format!("{prefix}length"), v))
                .transpose()?,
            ends: self.ends,
        })
    }
}

impl ThreadFade {
    /// The fade's length (mm): given, checked, or [`DEFAULT_FADE_PITCHES`]
    /// pitches of `pitch`.
    pub(crate) fn length_of<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        pitch: f64,
    ) -> Result<f64, String> {
        let length = match self.length {
            Some(id) => ctx.param(id)?,
            None => DEFAULT_FADE_PITCHES * pitch,
        };
        check_fade_length(length)?;
        Ok(length)
    }
}

fn fade_end() -> ThreadChamferEnds {
    ThreadChamferEnds::End
}

fn is_fade_end(ends: &ThreadChamferEnds) -> bool {
    *ends == ThreadChamferEnds::End
}

/// The default length of a fade (mitcad#3136), in pitches: 2.5 pitches,
/// the length of the examples the request was made with. (It makes no
/// claim to any standard's run-out.)
pub const DEFAULT_FADE_PITCHES: f64 = 2.5;

/// The part of a face of `length` a thread part (`thread_part`) covers:
/// from and to along the axis of the face's cylinder, from its low end;
/// the whole face without one.
pub(crate) fn part_span(part: Option<(f64, f64, bool)>, length: f64) -> (f64, f64) {
    match part {
        None => (0.0, length),
        Some((l, offset, true)) => (length - offset - l, length - offset),
        Some((l, offset, false)) => (offset, offset + l),
    }
}

/// Checks that a fade of `fade` asked past an end of a thread's part
/// (`asked`) has room on the face, `room` long past that end (mitcad#3136):
/// the end must lie inside the face, and the fade must not run past the
/// face's end. `wall`: a hole's wall rather than a face.
pub(crate) fn check_fade_room(asked: bool, room: f64, fade: f64, wall: bool) -> Result<(), String> {
    const NEAR: f64 = 1e-6;
    if !asked {
        return Ok(());
    }
    if room <= NEAR {
        return Err(if wall {
            "the thread reaches the end of the wall where it is to fade out: a fade needs wall \
             past the thread"
        } else {
            "the thread reaches the end of the face where it is to fade out: a fade needs face \
             past the thread"
        }
        .to_owned());
    }
    if fade > room + NEAR {
        return Err(if wall {
            "the thread's fade runs past the end of the wall: shorten the fade or the thread"
        } else {
            "the thread's fade runs past the end of the face: shorten the fade or the thread"
        }
        .to_owned());
    }
    Ok(())
}

/// How a modelled thread's ends are cut (mitcad#1300).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadEnds {
    /// The grooves run out by a pitch through an end of the face beyond
    /// which material lies only on the material's side of the crest (a
    /// cone or countersink that opens away from the thread), and along the
    /// chamfer's cone at a partial thread's chamfered end inside its face.
    /// Either way a run-out through an end ends short of material it would
    /// meet within the pitch past a clear stretch (a floor or a shoulder
    /// behind a relief groove, mitcad#4528).
    RunOut,
    /// As threads were cut before: the grooves stop flat at every end that
    /// is not free, and no run-out along a chamfer at an end inside the
    /// face. Threads of designs saved before, and imports whose source
    /// program leaves those ends so.
    Flat,
}

impl<P> ThreadDef<P> {
    pub const TYPE: &'static str = "thread";
    pub const BASE_NAME: &'static str = "Thread";

    // Written by hand: the diameters map under nested slots (`diameters.major`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ThreadDef<Q>, E> {
        Ok(ThreadDef {
            faces: self.faces.clone(),
            thread: self.thread.clone(),
            modeled: self.modeled,
            length: self.length.as_ref().map(|v| f("length", v)).transpose()?,
            offset: self.offset.as_ref().map(|v| f("offset", v)).transpose()?,
            location: self.location,
            diameters: match &self.diameters {
                Some(d) => Some(ThreadDiameters {
                    major: f("diameters.major", &d.major)?,
                    minor: f("diameters.minor", &d.minor)?,
                    pitch: f("diameters.pitch", &d.pitch)?,
                }),
                None => None,
            },
            angle: self.angle.as_ref().map(|v| f("angle", v)).transpose()?,
            radial_clearance: self
                .radial_clearance
                .as_ref()
                .map(|v| f("radial_clearance", v))
                .transpose()?,
            flank_clearance: self
                .flank_clearance
                .as_ref()
                .map(|v| f("flank_clearance", v))
                .transpose()?,
            chamfer: self.chamfer,
            chamfer_angle: self
                .chamfer_angle
                .as_ref()
                .map(|v| f("chamfer_angle", v))
                .transpose()?,
            chamfer_diameter: self
                .chamfer_diameter
                .as_ref()
                .map(|v| f("chamfer_diameter", v))
                .transpose()?,
            taper: self.taper,
            custom: self
                .custom
                .as_ref()
                .map(|c| c.map_params("custom.", &mut *f))
                .transpose()?,
            starts: self.starts.as_ref().map(|v| f("starts", v)).transpose()?,
            ends: self.ends,
            fade: self
                .fade
                .as_ref()
                .map(|fade| fade.map_params("fade.", &mut *f))
                .transpose()?,
            undercut: self
                .undercut
                .as_ref()
                .map(|undercut| undercut.map_params("undercut.", &mut *f))
                .transpose()?,
            rounded: self.rounded,
            whole_faces: self.whole_faces,
        })
    }

    /// Whether a modelled thread's ends are cut flat, as before
    /// mitcad#1300 ([`ThreadEnds::Flat`]).
    pub fn flat_ends(&self) -> bool {
        self.ends == Some(ThreadEnds::Flat)
    }

    /// Gives a modelled thread without `ends` `ends`: `run_out` for a
    /// command (a thread made or edited from now on), `flat` for a design
    /// file written before mitcad#1300, whose threads were cut so.
    /// Its undercut's `grooves` too (mitcad#5242): `run_in` with
    /// `run_out`, `flat` with `flat` (a design file written before it).
    pub(crate) fn settle_ends(&mut self, ends: ThreadEnds) {
        if self.modeled && self.ends.is_none() {
            self.ends = Some(ends);
        }
        if self.modeled
            && let Some(undercut) = &mut self.undercut
        {
            undercut.settle_grooves(undercut::UndercutGrooves::settled(ends));
        }
    }

    /// Whether it is a taper pipe thread that tapers (mitcad#733).
    pub fn tapers(&self) -> bool {
        self.taper && self.thread.standard.is_tapered()
    }
}

/// A body's threaded faces with the ends (low, high) to chamfer of each,
/// those whose chamfers are run-outs inside the face (mitcad#1300) and
/// those that fade out (mitcad#3136), and the angle each is turned by.
type ThreadedBody<S> = (BodyUid, S, Vec<FaceName>, Vec<FaceEnds>, Vec<f64>);

/// A face's ends (low, high) to chamfer, those to run out along the
/// chamfer's cone inside the face (mitcad#1300), and those that fade out
/// along a fade's cone (mitcad#3136).
type FaceEnds = ((bool, bool), (bool, bool), (bool, bool));

/// A threaded face with its body, the body's shape before the thread and
/// the face's cylinder (the fit checks, mitcad#1262).
type PlacedFace<S> = (BodyUid, S, FaceName, Cylinder);

/// Whether an axis points "up" as a modelled thread's helix takes it
/// (`geometry/include/mitcad/geometry/thread.hpp`): +Z, across Z +Y, else
/// +X.
pub fn thread_upwards(d: [f64; 3]) -> bool {
    const ACROSS: f64 = 1e-9;
    if d[2].abs() > ACROSS {
        d[2] > 0.0
    } else if d[1].abs() > ACROSS {
        d[1] > 0.0
    } else {
        d[0] > 0.0
    }
}

/// The reference direction of a modelled thread's helix about a unit axis
/// pointing up, and the direction across both (`thread.hpp`): the world X
/// axis projected onto the plane across the axis (the Y axis for axes
/// within about 25 degrees of X), and the axis crossed with it.
pub fn thread_reference(along: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let x = if along[0].abs() > 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let along_x = mitcad_vec3::dot(x, along);
    let reference = mitcad_vec3::unit(std::array::from_fn(|i| x[i] - along_x * along[i]))?;
    Some((reference, mitcad_vec3::cross(along, reference)))
}

/// A modelled thread's frame on a face's cylinder (`thread.hpp`): the point
/// of the axis at the face's low end along the axis pointing up, that axis,
/// and the helix's reference direction and the direction across.
fn thread_frame(c: &Cylinder) -> Option<[[f64; 3]; 4]> {
    let mut along = mitcad_vec3::unit(c.axis.direction)?;
    let mut origin = c.axis.origin;
    if !thread_upwards(along) {
        origin = std::array::from_fn(|i| origin[i] + c.length * along[i]);
        along = along.map(|v| -v);
    }
    let (reference, across) = thread_reference(along)?;
    Some([origin, along, reference, across])
}

/// The angle of a copy of a modelled thread on the face `copy` (mitcad#733):
/// the copy is the original thread (`angle`, `pitch`, right-handed or not)
/// moved by `transform` (a rigid motion or a mirror, which turns it the
/// other way) as a whole, its helix where the moved helix is, not the
/// original's angle measured about the copy's own axis. The original
/// face's cylinder is the copy's moved back. `angle` where the transform
/// is not orthogonal (a scale). The helix rises a `lead` a turn (`pitch`
/// for a single-start thread; mitcad#893).
pub(crate) fn copied_angle(
    angle: f64,
    copy: &Cylinder,
    transform: &Transform,
    (pitch, lead): (f64, f64),
    right_handed: bool,
) -> f64 {
    use std::f64::consts::TAU;
    if !transform.is_orthogonal() || pitch <= 0.0 || lead <= 0.0 {
        return angle;
    }
    let back = crate::assembly::inverse(transform);
    let original = Cylinder {
        axis: Axis {
            origin: back.apply_point(copy.axis.origin),
            direction: back.apply_vector(copy.axis.direction),
        },
        ..*copy
    };
    let (Some([o, u, r, a]), Some([o2, u2, r2, a2])) =
        (thread_frame(&original), thread_frame(copy))
    else {
        return angle;
    };
    // The middle of the groove at `angle` from the low end (an internal
    // thread's three quarters of a pitch, an external one's a quarter; any
    // point of the helix will do, the radius too).
    let base = if copy.internal { 0.75 } else { 0.25 } * pitch;
    let on_helix: [f64; 3] =
        std::array::from_fn(|i| o[i] + base * u[i] + angle.cos() * r[i] + angle.sin() * a[i]);
    let moved = transform.apply_point(on_helix);
    let v: [f64; 3] = std::array::from_fn(|i| moved[i] - o2[i]);
    let along = mitcad_vec3::dot(v, u2);
    let at = mitcad_vec3::dot(v, a2).atan2(mitcad_vec3::dot(v, r2));
    // The copy's helix rises by a lead a turn (falls for a left-hand one):
    // its angle at the low end is where it is `along - base` below.
    let right = right_handed != (transform.determinant() < 0.0);
    let sign = if right { 1.0 } else { -1.0 };
    let turned = at - TAU * (along - base) / (lead * sign);
    // (In (-pi, pi].)
    let turned = turned - TAU * (turned / TAU).round();
    turned + 0.0
}

/// A chamfer angle's check: between 0 and 90 degrees to the axis.
fn check_chamfer_angle(angle: f64) -> Result<(), String> {
    if angle > 0.0 && angle < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(format!(
            "the thread's chamfer angle must be between 0 and 90 degrees to the axis, got {}°",
            angle.to_degrees()
        ))
    }
}

/// Whether a thread of `standard` can be modelled: a taper pipe thread
/// (NPT, ISO 7-1) only tapered (`taper`, mitcad#733, mitcad#3606), as the
/// threads saved before knew it ([`ThreadStandard::check_modeled`]).
pub(crate) fn check_modeled(standard: ThreadStandard, taper: bool) -> Result<(), String> {
    standard.check_modeled(taper)
}

/// The narrowest crest a flank clearance may leave, in pitches.
const MIN_CREST: f64 = 0.02;

/// A clearance's value: a finite length of 0 or more (`what`: "radial
/// clearance"); 0 without.
pub(crate) fn clearance_value(what: &str, value: Option<f64>) -> Result<f64, String> {
    match value {
        None => Ok(0.0),
        Some(v) if v.is_finite() && v >= 0.0 => Ok(v),
        Some(v) => Err(format!(
            "the thread's {what} must be a finite length of 0 or more, got {v}"
        )),
    }
}

/// A modelled thread's extra clearance (radial, flank), read and checked
/// for its own values.
pub(crate) fn thread_clearance<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    radial: Option<ParamId>,
    flank: Option<ParamId>,
) -> Result<(f64, f64), String> {
    let radial = radial.map(|id| ctx.param(id)).transpose()?;
    let flank = flank.map(|id| ctx.param(id)).transpose()?;
    Ok((
        clearance_value("radial clearance", radial)?,
        clearance_value("flank clearance", flank)?,
    ))
}

/// The crest's width along the axis with a flank clearance: half a pitch at
/// the pitch diameter, narrowing along the flanks at `flank_angle` to the
/// radius (30 degrees for the 60-degree profile, 15 for the trapezoidal
/// one) to the crest (the minor diameter of an internal thread, the major
/// one of an external one), each flank moved `flank / cos(flank_angle)`
/// into the tooth.
fn crest_width(
    pitch: f64,
    (major, minor, pitch_diameter): (f64, f64, f64),
    internal: bool,
    flank: f64,
    flank_angle: f64,
) -> f64 {
    let depth = if internal {
        pitch_diameter - minor
    } else {
        major - pitch_diameter
    };
    pitch / 2.0 - depth * flank_angle.tan() - 2.0 * flank / flank_angle.cos()
}

/// The largest flank clearance that leaves the crest its minimum width
/// (`MIN_CREST` pitches) on a thread of the profile; 0 when none does.
pub(crate) fn largest_flank_clearance(
    pitch: f64,
    diameters: (f64, f64, f64),
    internal: bool,
    flank_angle: f64,
) -> f64 {
    let crest = crest_width(pitch, diameters, internal, 0.0, flank_angle);
    ((crest - MIN_CREST * pitch) * flank_angle.cos() / 2.0).max(0.0)
}

/// Whether a modelled thread's flank clearance is the printed-fit
/// parameter `thread_flank_clearance` itself (`print_fits.rs`; the Thread
/// and Hole panels' default, mitcad#691), not a number or another
/// expression.
pub(crate) fn flank_from_fit<K: Kernel>(ctx: &EvalContext<'_, K>, flank: Option<ParamId>) -> bool {
    flank.is_some_and(|id| ctx.param_name(id) == crate::print_fits::THREAD_FLANK_CLEARANCE)
}

/// The clearance (radial, flank) a modelled thread uses (mitcad#691). The
/// printed-fit parameter is a printer's fit shared by threads of every
/// size: on a pitch too fine for it, the flank clearance it gives is
/// capped at the largest that leaves the crest its minimum width (a
/// micrometre below, so that the checks here and in the geometry pass),
/// and the thread is made. A flank clearance given otherwise is used as it
/// is; [`check_clearance`] refuses it when it leaves no tooth, naming the
/// largest that fits.
pub(crate) fn fitted_clearance(
    pitch: f64,
    diameters: (f64, f64, f64),
    internal: bool,
    (radial, flank): (f64, f64),
    from_fit: bool,
    flank_angle: f64,
) -> (f64, f64) {
    if !from_fit || crest_width(pitch, diameters, internal, flank, flank_angle) >= MIN_CREST * pitch
    {
        return (radial, flank);
    }
    let largest = largest_flank_clearance(pitch, diameters, internal, flank_angle);
    (radial, (largest - 1e-6).max(0.0))
}

/// Whether extra clearance leaves a thread of the profile (`pitch` and the
/// `major`, `minor` and pitch diameters, flanks at `flank_angle` to the
/// radius) on an internal or external face: the flank clearance moves each
/// flank `flank / cos(flank_angle)` into the tooth along the axis, the
/// crest keeping its radius, and must leave the crest at least P/50 wide;
/// the radial clearance moves the whole profile away from the material and
/// must leave an external thread a core. The geometry checks the same
/// (`geometry/src/thread.cpp`).
pub(crate) fn check_clearance(
    pitch: f64,
    diameters: (f64, f64, f64),
    internal: bool,
    (radial, flank): (f64, f64),
    flank_angle: f64,
) -> Result<(), String> {
    let (_, minor, _) = diameters;
    if flank > 0.0 {
        let crest = crest_width(pitch, diameters, internal, flank, flank_angle);
        let needed = MIN_CREST * pitch;
        if crest < needed {
            // The most that fits, rounded down so that it fits as written.
            let largest = (largest_flank_clearance(pitch, diameters, internal, flank_angle) * 1e4)
                .floor()
                / 1e4;
            return Err(format!(
                "the flank clearance of {flank} mm leaves no usable tooth: the crest would be \
                 {crest:.4} mm wide, at least {needed:.4} mm is needed; this thread takes a \
                 flank clearance of at most {largest:.4} mm"
            ));
        }
    }
    if !internal && minor - 2.0 * radial <= 0.0 {
        return Err(format!(
            "the radial clearance of {radial} mm leaves the external thread no core \
             (minor diameter {minor} mm)"
        ));
    }
    Ok(())
}

/// The part of a cylinder a thread covers, for the kernel: (length,
/// offset, from the high end), None for the whole face.
pub(crate) fn thread_part<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    length: Option<ParamId>,
    offset: Option<ParamId>,
    high_end: bool,
) -> Result<Option<(f64, f64, bool)>, String> {
    let Some(length) = length else {
        return Ok(None);
    };
    let length = ctx.positive(length)?;
    let offset = match offset {
        Some(id) => {
            let value = ctx.param(id)?;
            if value < 0.0 {
                return Err(format!(
                    "{} must not be negative, got {value}",
                    ctx.param_name(id)
                ));
            }
            value
        }
        None => 0.0,
    };
    Ok(Some((length, offset, high_end)))
}

impl FeatureInfo for ThreadDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for face in &self.faces {
            face.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.faces.is_empty() {
            return Err("no faces selected".to_owned());
        }
        for (i, face) in self.faces.iter().enumerate() {
            if self.faces[..i].contains(face) {
                return Err(crate::notice::placed(
                    "a face is listed more than once",
                    crate::notice::NoticePlace::face(face.face.to_string()),
                    format!("face {} is listed more than once", face.face),
                ));
            }
            face.check(ctx)?;
        }
        if self.offset.is_some() && self.length.is_none() {
            return Err("a thread over the whole face has no offset".to_owned());
        }
        if self.taper && !self.thread.standard.is_tapered() {
            return Err(
                "only a taper pipe thread (NPT, ISO 7-1) is tapered: leave out `taper`".to_owned(),
            );
        }
        if self.modeled {
            check_modeled(self.thread.standard, self.taper)?;
        } else if self.angle.is_some() || (self.diameters.is_some() && !self.taper) {
            return Err("only a modeled thread has diameters and an angle".to_owned());
        } else if self.radial_clearance.is_some() || self.flank_clearance.is_some() {
            return Err("only a modeled thread has extra clearance".to_owned());
        }
        if self.chamfer.is_none()
            && (self.chamfer_angle.is_some() || self.chamfer_diameter.is_some())
        {
            return Err("a thread without a chamfer has no chamfer angle or diameter".to_owned());
        }
        // A fade (mitcad#3136): a modelled straight thread's, past ends of
        // its part inside the face.
        if self.fade.is_some() {
            if !self.modeled {
                return Err("only a modeled thread fades out at its end".to_owned());
            }
            if self.tapers() {
                return Err("a tapered taper pipe thread does not fade out".to_owned());
            }
            if self.length.is_none() {
                return Err(
                    "a thread over the whole face has no room to fade out: give it a length"
                        .to_owned(),
                );
            }
        }
        // An undercut (mitcad#3137): a straight metric thread's, not at an
        // end that fades.
        if let Some(asked) = &self.undercut {
            undercut::check_undercut_thread(self.thread.standard, self.tapers())?;
            if let Some(fade) = &self.fade
                && undercut::ends_meet(fade.ends, asked.ends)
            {
                return Err("an end of a thread has a fade or an undercut, not both".to_owned());
            }
        }
        // Rounded crests and roots (mitcad#4160): a modelled straight
        // Whitworth thread's, without extra clearance.
        if self.rounded {
            if !self.modeled {
                return Err("only a modeled thread has rounded crests and roots".to_owned());
            }
            // (A custom thread's basis's rounding, mitcad#4503.)
            let family = self
                .custom
                .as_ref()
                .map_or(self.thread.standard, |c| c.basis.standard());
            if family.rounding().is_none() {
                return Err(
                    "only a Whitworth thread (BSW, BSF, G) has rounded crests and roots".to_owned(),
                );
            }
            if self.radial_clearance.is_some() || self.flank_clearance.is_some() {
                return Err(
                    "a thread with rounded crests and roots takes no extra clearance".to_owned(),
                );
            }
        }
        check_custom(&self.thread, self.custom.as_ref(), None)?;
        if self.custom.is_some() {
            return Ok(());
        }
        self.thread.check(None).map(|_| ())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if let Some(length) = self.length
            && (value(length).is_nan() || value(length) <= 0.0)
        {
            return Err(format!(
                "the thread length must be greater than zero, got {}",
                value(length)
            ));
        }
        if let Some(offset) = self.offset
            && value(offset) < 0.0
        {
            return Err(format!(
                "the thread offset must not be negative, got {}",
                value(offset)
            ));
        }
        let diameters = self
            .diameters
            .as_ref()
            .map(|d| (value(d.major), value(d.minor), value(d.pitch)));
        if let Some((major, minor, pitch)) = diameters {
            check_diameters(major, minor, pitch)?;
        }
        clearance_value("radial clearance", self.radial_clearance.map(value))?;
        clearance_value("flank clearance", self.flank_clearance.map(value))?;
        if let Some(custom) = &self.custom {
            // (Diameters of its own need no core of the calculated profile,
            // mitcad#7288.)
            let data = custom.data_for(
                value(custom.major),
                value(custom.pitch),
                diameters.is_some(),
            )?;
            if let Some(diameters) = diameters.filter(|_| !self.rounded) {
                check_flanks(&data, diameters)?;
            }
        }
        if let Some(starts) = self.starts {
            let starts = starts_value(value(starts))?;
            if let Ok(data) = self.thread.data() {
                check_starts(starts, &data)?;
            }
        }
        if let Some(angle) = self.chamfer_angle {
            check_chamfer_angle(value(angle))?;
        }
        if let Some(diameter) = self.chamfer_diameter
            && (value(diameter).is_nan() || value(diameter) <= 0.0)
        {
            return Err(format!(
                "the thread's chamfer diameter must be greater than zero, got {}",
                value(diameter)
            ));
        }
        if let Some(length) = self.fade.as_ref().and_then(|fade| fade.length) {
            check_fade_length(value(length))?;
        }
        if let Some(asked) = &self.undercut {
            check_undercut_values(asked, value)?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        let faces = self.faces.iter().map(|face| face.body);
        if self.modeled {
            ChangedBodies::these(faces)
        } else {
            ChangedBodies::uses(faces)
        }
    }

    fn stored(&self) -> bool {
        true
    }
}

/// Checks an undercut's given values (mitcad#3137), each against what the
/// table's would pass (a width of 1 where none is given).
pub(crate) fn check_undercut_values(
    given: &ThreadUndercut,
    value: &dyn Fn(ParamId) -> f64,
) -> Result<(), String> {
    undercut::check_undercut_size(&undercut::UndercutSize {
        width: given.width.map_or(1.0, value),
        diameter: given.diameter.map_or(1.0, value),
        radius: given.radius.map_or(0.0, value),
        angle: given.angle.map_or(undercut::DEFAULT_UNDERCUT_ANGLE, value),
    })
}

/// A fade's length (mitcad#3136): a finite length greater than zero.
pub(crate) fn check_fade_length(length: f64) -> Result<(), String> {
    if length.is_finite() && length > 0.0 {
        Ok(())
    } else {
        Err(format!(
            "the thread's fade length must be greater than zero, got {length}"
        ))
    }
}

impl<K: Kernel> Evaluate<K> for ThreadDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let faces = self.faces.clone();
        // The faces it takes all or a part of, with their bodies as they are.
        let mut taken: Vec<(BodyUid, K::Shape, FaceName)> = Vec::new();
        let (threaded, fits) = self.threaded(ctx, ctx.uid, &mut |ctx| {
            let mut targets = Vec::new();
            for face in &faces {
                let shape = ctx.surface_body(face.body)?;
                // A face a sketch change renamed is found again (mitcad#272).
                let found = ctx.face_or((face.body, &shape), &face.face, || {
                    super::geom_ref::placed_at(
                        crate::notice::NoticePlace::face(face.face.to_string()),
                        face.body,
                        "the body has no such face",
                        format!("body {} has no face {}", face.body, face.face),
                    )
                })?;
                if self.takes_faces() {
                    taken.push((face.body, shape.clone(), found.clone()));
                }
                targets.push((face.body, shape, found, None));
            }
            Ok(targets)
        })?;
        // The holes' walls among them, by which CAM finds the holes
        // (mitcad#7247).
        let threaded_walls = taken
            .into_iter()
            .filter_map(|(body, shape, wall)| {
                let cylinder = ctx.kernel.face_cylinder(&shape, &wall).ok()?;
                cylinder.internal.then_some(ThreadedWall {
                    body,
                    wall,
                    cylinder,
                    start_high: self.location.is_high(),
                    thread: None,
                    scale: ThreadScale::NONE,
                })
            })
            .collect();
        Ok(FeatureOutput {
            changes: threaded
                .into_iter()
                .map(|(uid, shape)| BodyChange::Set(uid, shape))
                .collect(),
            // The faces that do not fit, for Auto Fix (mitcad#1632).
            thread_fits: fits,
            threaded_walls,
            ..FeatureOutput::default()
        })
    }
}

/// The faces a thread goes on: each with its body, the body's shape, and
/// for a pattern's copy the transform that took the original there
/// (mitcad#733).
type ThreadTargets<S> = Vec<(BodyUid, S, FaceName, Option<Transform>)>;

/// What [`ThreadDef::threaded`] gives: each body's new shape, and the
/// faces that do not fit the thread (mitcad#1632).
type Threaded<S> = (Vec<(BodyUid, S)>, Vec<ThreadFitMiss>);

/// What builds a thread in place of the kernel's
/// [`Kernel::modeled_thread`] (mitcad#3733): given the kernel, the body
/// and the thread's input.
pub(crate) type ApplyThread<'a, K> = &'a mut dyn FnMut(
    &K,
    &<K as Kernel>::Shape,
    &ThreadSpec<'_>,
) -> Result<<K as Kernel>::Shape, String>;

/// What the thread on a pattern's or mirror's copy of a face is scaled by
/// (mitcad#6741): the thread is cut again at the size the copy takes, as a
/// scaled copy of a tapped hole is built ([`super::hole::HoleDef`]'s
/// `scaled_tool`), not scaled itself. Its clearances stay its own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThreadScale {
    /// The copy's diameters: the thread takes the size of its series at or
    /// below its major diameter times this
    /// ([`super::hole::scaled_thread_size`]); the diameters given for its
    /// end chamfers and its undercut are multiplied by it, and those given
    /// for its profile, which are the original size's, give way to the new
    /// size's own.
    pub diameters: f64,
    /// The copy along its axis: the lengths given along it (the thread's
    /// length and offset, its fade, its undercut's width) times this.
    pub along: f64,
}

impl ThreadScale {
    /// A copy of the original's size.
    pub const NONE: Self = Self {
        diameters: 1.0,
        along: 1.0,
    };

    /// Whether the copy has the original's size.
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
}

impl Default for ThreadScale {
    fn default() -> Self {
        Self::NONE
    }
}

/// What gives a thread its faces, read once the thread's own values are
/// checked ([`ThreadDef::threaded`]).
type TargetsOf<'a, K> =
    &'a mut dyn for<'c, 'e> FnMut(
        &'c mut EvalContext<'e, K>,
    ) -> Result<ThreadTargets<<K as Kernel>::Shape>, String>;

impl ThreadDef {
    /// Whether the thread takes all or a part of the faces it is on: a
    /// modelled one, a cosmetic one that tapers (its cone), an undercut.
    pub(crate) fn takes_faces(&self) -> bool {
        self.modeled || self.tapers() || self.undercut.is_some()
    }

    /// The thread on `faces` of `shape` (a pattern's copy of the faces,
    /// mitcad#719, each with the transform that took the original there:
    /// a modelled copy is turned as the original moved there, mitcad#733),
    /// its new faces named after `feature`: the shape threaded, as it was
    /// for a cosmetic thread without chamfers.
    pub(crate) fn thread_on<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        body: BodyUid,
        shape: &K::Shape,
        faces: &[(FaceName, Option<Transform>)],
    ) -> Result<K::Shape, String> {
        self.thread_on_scaled(ctx, feature, (body, shape), faces, ThreadScale::NONE)
    }

    /// [`ThreadDef::thread_on`] on copies of another size, all scaled by
    /// `scale` (mitcad#6741). Fails, saying why in words, also where the
    /// series has no size as small as the copies, and where a modelled
    /// thread of the size they take does not fit them.
    pub(crate) fn thread_on_scaled<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        (body, shape): (BodyUid, &K::Shape),
        faces: &[(FaceName, Option<Transform>)],
        scale: ThreadScale,
    ) -> Result<K::Shape, String> {
        let targets: ThreadTargets<K::Shape> = faces
            .iter()
            .map(|(f, t)| (body, shape.clone(), f.clone(), *t))
            .collect();
        let (mut threaded, _) =
            self.threaded_by(ctx, feature, &mut |_| Ok(targets.clone()), None, scale)?;
        Ok(threaded
            .pop()
            .map_or_else(|| shape.clone(), |(_, shape)| shape))
    }

    /// As [`ThreadDef::thread_on`] without patterns' copies, the kernel's
    /// thread replaced by `apply` (given the kernel, `shape` and the
    /// thread's input for it): the Shell of a body whose wall follows its
    /// thread (mitcad#3733) builds the thread's input as the thread does.
    pub(crate) fn thread_on_by<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        body: BodyUid,
        shape: &K::Shape,
        faces: &[FaceName],
        apply: ApplyThread<'_, K>,
    ) -> Result<K::Shape, String> {
        let targets: ThreadTargets<K::Shape> = faces
            .iter()
            .map(|f| (body, shape.clone(), f.clone(), None))
            .collect();
        let (mut threaded, _) = self.threaded_by(
            ctx,
            feature,
            &mut |_| Ok(targets.clone()),
            Some(apply),
            ThreadScale::NONE,
        )?;
        Ok(threaded
            .pop()
            .map_or_else(|| shape.clone(), |(_, shape)| shape))
    }

    /// The thread's size ([`size_of`]), the faces' side not known yet. A
    /// custom thread that gives its profile's diameters is cut by those: its
    /// calculated profile needs no core (mitcad#7288).
    fn size<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<ThreadData, String> {
        match &self.custom {
            Some(custom)
                if self.diameters.is_some() && self.thread.standard == ThreadStandard::Custom =>
            {
                let major = ctx.param(custom.major)?;
                let pitch = ctx.param(custom.pitch)?;
                let data = custom.data_for(major, pitch, true)?;
                check_custom_class(&self.thread, custom.basis, None)?;
                Ok(data)
            }
            custom => size_of(ctx, &self.thread, custom.as_ref(), None),
        }
    }

    /// How deep the modelled thread cuts into the material behind a face of
    /// `cylinder` (mitcad#3703): from the face to the profile's root (moved
    /// by the radial clearance), or to the end chamfer's or the undercut's
    /// bottom diameter where that lies deeper. The Shell of a body whose last changes are
    /// modelled threads hollows the body before them and threads it again
    /// only where its wall is thicker than this.
    pub(crate) fn modelled_depth<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        cylinder: &Cylinder,
    ) -> Result<f64, String> {
        let size = self.size(ctx)?;
        let (major, minor) = match &self.diameters {
            Some(d) => (ctx.positive(d.major)?, ctx.positive(d.minor)?),
            None => {
                let (major, minor, _) = size.profile(cylinder.internal);
                (major, minor)
            }
        };
        let (radial, _) = thread_clearance(ctx, self.radial_clearance, self.flank_clearance)?;
        // The root's diameter.
        let root = if cylinder.internal {
            major + 2.0 * radial
        } else {
            minor - 2.0 * radial
        };
        let mut depth = (root / 2.0 - cylinder.radius).abs();
        if self.chamfer.is_some() {
            let chamfer = match self.chamfer_diameter {
                Some(id) => ctx.positive(id)?,
                None => default_chamfer_diameter(&size, cylinder.internal, Some(root)),
            };
            depth = depth.max((chamfer / 2.0 - cylinder.radius).abs());
        }
        // An undercut's groove (mitcad#3787) to its bottom's diameter.
        if let Some(undercut) = &self.undercut {
            let groove = undercut.size_of(ctx, &size, cylinder.internal)?;
            depth = depth.max((groove.diameter / 2.0 - cylinder.radius).abs());
        }
        Ok(depth)
    }

    /// The thread on the faces `targets` gives (read after the thread's own
    /// values are checked), its new faces named after `feature`: each
    /// body's new shape, and the faces whose diameter does not fit the
    /// thread with what sets it (mitcad#1632).
    fn threaded<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        targets: TargetsOf<'_, K>,
    ) -> Result<Threaded<K::Shape>, String> {
        self.threaded_by(ctx, feature, targets, None, ThreadScale::NONE)
    }

    /// [`ThreadDef::threaded`], each body's thread built by `apply` where
    /// given, else by the kernel's [`Kernel::modeled_thread`] (mitcad#3733),
    /// at the size copies scaled by `scale` take (mitcad#6741).
    fn threaded_by<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        targets: TargetsOf<'_, K>,
        mut apply: Option<ApplyThread<'_, K>>,
        scale: ThreadScale,
    ) -> Result<Threaded<K::Shape>, String> {
        let part = thread_part(
            ctx,
            self.length,
            self.offset,
            self.location == ThreadEnd::HighEnd,
        )?
        .map(|(length, offset, high)| (length * scale.along, offset * scale.along, high));
        // The size: the table's, or a custom thread's (mitcad#893), and its
        // number of starts.
        let size = self.size(ctx)?;
        let resized = scale.diameters != 1.0;
        let size = if resized {
            super::hole::scaled_thread_size(
                self.thread.standard,
                self.custom.as_ref(),
                &size,
                scale.diameters,
            )?
        } else {
            size
        };
        let starts = thread_starts(ctx, self.starts, &size)?;
        if self.rounded && starts != 1 {
            return Err(
                "a thread of several starts is not made with rounded crests and roots".to_owned(),
            );
        }
        let lead = size.pitch * f64::from(starts);
        // The profile's diameters: given, or the size's (`ThreadData::profile`).
        // (Those given are the original size's, not a scaled copy's.)
        let diameters = match self.diameters.as_ref().filter(|_| !resized) {
            Some(d) => {
                let (major, minor, pitch) = (
                    ctx.positive(d.major)?,
                    ctx.positive(d.minor)?,
                    ctx.positive(d.pitch)?,
                );
                check_diameters(major, minor, pitch)?;
                if self.custom.is_some() && !self.rounded {
                    check_flanks(&size, (major, minor, pitch))?;
                }
                Some((major, minor, pitch))
            }
            None => None,
        };
        let angle = match self.angle {
            Some(id) => ctx.param(id)?,
            None => 0.0,
        };
        let clearance = thread_clearance(ctx, self.radial_clearance, self.flank_clearance)?;
        let (radial, _) = clearance;
        // A tapered taper pipe thread has no end chamfers: its ends are
        // left as they are (mitcad#733).
        let ends_asked = if self.tapers() && self.chamfer.is_some() {
            ctx.warn("a tapered taper pipe thread has no end chamfers: Chamfer Ends is left out");
            None
        } else {
            self.chamfer
        };
        // The chamfer's angle (checked before the faces).
        let chamfer_angle = match (ends_asked, self.chamfer_angle) {
            (Some(_), Some(id)) => {
                let angle = ctx.param(id)?;
                check_chamfer_angle(angle)?;
                Some(angle)
            }
            (Some(_), None) => Some(DEFAULT_CHAMFER_ANGLE),
            (None, _) => None,
        };
        let chamfer_diameter = self
            .chamfer_diameter
            .filter(|_| ends_asked.is_some())
            .map(|id| ctx.positive(id))
            .transpose()?
            .map(|diameter| diameter * scale.diameters);
        // A modelled straight thread's fade (mitcad#3136): its length
        // (checked before the faces) and ends.
        let fade = match &self.fade {
            Some(fade) if self.modeled && !self.tapers() => {
                let length = fade.length_of(ctx, size.pitch)?;
                // (Without a length given it follows the size's pitch.)
                let along = fade.length.map_or(1.0, |_| scale.along);
                Some((length * along, fade.ends))
            }
            _ => None,
        };
        // The ends (low, high) of an undercut (mitcad#3137); its size is
        // read once the faces tell an internal from an external thread.
        let undercut_ends = self
            .undercut
            .as_ref()
            .filter(|_| !self.tapers())
            .map(|undercut| undercut.ends.low_high(self.location));
        let cut = undercut_ends.unwrap_or((false, false));
        // The faces by body, each a cylinder, all on one side of their
        // material, with the ends to chamfer (low, high) of each.
        let mut bodies: Vec<ThreadedBody<K::Shape>> = Vec::new();
        // The thinnest external and the widest internal face, for the
        // chamfer's check.
        let mut extreme_diameter: Option<f64> = None;
        let mut internal = None;
        // Each face with its body's shape and cylinder, for the checks of
        // the size against the face and the material behind it
        // (mitcad#1262).
        let mut placed: Vec<PlacedFace<K::Shape>> = Vec::new();
        for (body, shape, found, moved) in targets(ctx)? {
            let cylinder = ctx
                .kernel
                .face_cylinder(&shape, &found)
                .map_err(|e| e.to_string())?;
            // A pattern's copy of a modelled thread: turned as the original
            // moved there (mitcad#733).
            let turned = match moved {
                Some(t) if self.modeled => copied_angle(
                    angle,
                    &cylinder,
                    &t,
                    (size.pitch, lead),
                    // (A mirror's copy is the other way round already.)
                    self.thread.right_handed != (t.determinant() < 0.0),
                ),
                _ => angle,
            };
            if internal.is_some_and(|i| i != cylinder.internal) {
                return Err("the faces of a thread must all be internal or all external".to_owned());
            }
            internal = Some(cylinder.internal);
            // The class and an ISO 7-1 thread's side, checked for the face
            // (a custom thread's class too, mitcad#4503).
            match &self.custom {
                None => {
                    self.thread.check(internal)?;
                }
                Some(custom) => check_custom_class(&self.thread, custom.basis, internal)?,
            }
            let data = &size;
            // The size must fit the cylinder: an external thread's root lies
            // inside it, an internal thread's root outside the bore (each
            // moved by the radial clearance).
            let diameter = 2.0 * cylinder.radius;
            // (A taper pipe thread's where it starts, mitcad#733.)
            let (major, minor, _) = diameters.unwrap_or_else(|| {
                (if self.tapers() {
                    data.taper_start(cylinder.internal)
                } else {
                    None
                })
                .unwrap_or_else(|| data.profile(cylinder.internal))
            });
            let fits = if cylinder.internal {
                diameter < major + 2.0 * radial
            } else {
                diameter > minor - 2.0 * radial
            };
            if self.modeled && !fits && resized {
                return Err(scaled_misfit(data, cylinder.internal));
            }
            if self.modeled && !fits {
                return Err(modeled_misfit(
                    data,
                    cylinder.internal,
                    diameter,
                    (major, minor),
                    ctx.env.params.context().default_length_unit,
                ));
            }
            // The ends asked for that the thread reaches; the kernel
            // chamfers those with nothing beyond them. A modelled straight
            // thread runs out along the chamfer's cone at those it does not
            // reach, inside the face (mitcad#1300), unless its ends are cut
            // as before.
            let ends = match ends_asked {
                Some(chamfer) => {
                    let (low, high) = chamfer.low_high(self.location);
                    let (reaches_low, reaches_high) = part_reaches(part, cylinder.length);
                    let runs = self.modeled && !self.tapers() && !self.flat_ends();
                    (
                        (low && reaches_low, high && reaches_high),
                        (runs && low && !reaches_low, runs && high && !reaches_high),
                    )
                }
                None => ((false, false), (false, false)),
            };
            // The ends that fade out (mitcad#3136), each inside the face with
            // room for the fade past it; a fade takes the place of a
            // chamfer's run-out there.
            let fades = match fade {
                Some((length, fade_ends)) => {
                    let (low, high) = fade_ends.low_high(self.location);
                    let (from, to) = part_span(part, cylinder.length);
                    check_fade_room(low, from, length, false)?;
                    check_fade_room(high, cylinder.length - to, length, false)?;
                    (low, high)
                }
                None => (false, false),
            };
            // (An undercut takes the place of a run-out too, mitcad#3137.)
            let ends = (
                ends.0,
                (
                    ends.1.0 && !fades.0 && !cut.0,
                    ends.1.1 && !fades.1 && !cut.1,
                ),
                fades,
            );
            // The material at the face: the face, or the crest of a modelled
            // thread where that lies further into the material.
            let material = if !self.modeled {
                diameter
            } else if cylinder.internal {
                diameter.min(minor + 2.0 * radial)
            } else {
                diameter.max(major - 2.0 * radial)
            };
            extreme_diameter = Some(match extreme_diameter {
                None => material,
                Some(d) if cylinder.internal => d.max(material),
                Some(d) => d.min(material),
            });
            placed.push((body, shape.clone(), found.clone(), cylinder));
            match bodies.iter_mut().find(|(uid, _, _, _, _)| *uid == body) {
                Some((_, _, faces, all_ends, angles)) => {
                    faces.push(found);
                    all_ends.push(ends);
                    angles.push(turned);
                }
                None => bodies.push((body, shape, vec![found], vec![ends], vec![turned])),
            }
        }
        let mut output = Vec::new();
        let data = &size;
        let is_internal = internal.unwrap_or(false);
        let (major, minor, pitch_diameter) = diameters.unwrap_or_else(|| {
            (if self.tapers() {
                data.taper_start(is_internal)
            } else {
                None
            })
            .unwrap_or_else(|| data.profile(is_internal))
        });
        let flank_angle = data.flank_angle();
        // The undercut's size (mitcad#3137): given, or the table's row for
        // the pitch on an internal or an external thread; it must fit each
        // face.
        let undercut = match (&self.undercut, undercut_ends) {
            (Some(asked), Some(ends)) => {
                let size = asked.scaled_size_of(ctx, data, is_internal, scale)?;
                for (_, _, _, cylinder) in &placed {
                    undercut::check_undercut_room(
                        ends,
                        part_span(part, cylinder.length),
                        cylinder.length,
                        size.width,
                        false,
                    )?;
                }
                Some((size, ends))
            }
            _ => None,
        };
        // A tapered taper pipe thread (mitcad#733): even a cosmetic one
        // tapers the faces. Without `taper` (saved before) it is straight.
        let taper = data.taper.filter(|_| self.tapers()).map(|t| ThreadTaper {
            per_length: t.per_length,
            high_end: self.location.is_high(),
        });
        // The printed-fit flank clearance capped where the pitch is too
        // fine for it (mitcad#691); checked below with the other values.
        let clearance = if self.modeled {
            fitted_clearance(
                data.pitch,
                (major, minor, pitch_diameter),
                is_internal,
                clearance,
                flank_from_fit(ctx, self.flank_clearance),
                flank_angle,
            )
        } else {
            clearance
        };
        let (radial_clearance, flank_clearance) = clearance;
        // The end chamfers, when an end is to be chamfered or to run out
        // along a chamfer's cone (mitcad#1300).
        let chamfered = bodies
            .iter()
            .any(|(_, _, _, ends, _)| ends.iter().any(|&((l, h), _, _)| l || h));
        let runs_out = bodies
            .iter()
            .any(|(_, _, _, ends, _)| ends.iter().any(|&(_, (l, h), _)| l || h));
        let chamfer = match chamfer_angle {
            Some(angle) if chamfered || runs_out => {
                // The profile's root diameter, moved by the radial clearance.
                let root = self.modeled.then_some(if is_internal {
                    major + 2.0 * radial_clearance
                } else {
                    minor - 2.0 * radial_clearance
                });
                let diameter = chamfer_diameter
                    .unwrap_or_else(|| default_chamfer_diameter(data, is_internal, root));
                // (A run-out's cone does not take the diameter.)
                if let Some(material) = extreme_diameter.filter(|_| chamfered) {
                    // A long pitch over a thin core (mitcad#7288).
                    if diameter <= 0.0 {
                        return Err(
                            "the thread's end chamfer would leave nothing of the shaft's end: \
                             give the chamfer a diameter of its own"
                                .to_owned(),
                        );
                    }
                    if !is_internal && diameter >= material {
                        return Err(format!(
                            "the thread's chamfer diameter {diameter} must be smaller than the \
                             thread's diameter {material}"
                        ));
                    }
                    if is_internal && diameter <= material {
                        return Err(format!(
                            "the thread's chamfer diameter {diameter} must be larger than the \
                             thread's diameter {material}"
                        ));
                    }
                }
                Some((angle, diameter))
            }
            _ => None,
        };
        // The size far from a face's diameter (mitcad#1262): a warning,
        // the thread made all the same. A tapered thread's faces are cut
        // to its cone, whatever their diameter.
        let unit = ctx.env.params.context().default_length_unit;
        let fit = ThreadFit {
            name: data.designation.clone(),
            custom: data.standard == ThreadStandard::Custom,
            internal: is_internal,
            major,
            minor,
            unit,
        };
        // Each such face with what sets its diameter (mitcad#1632): Auto
        // Fix changes that; without it the warning says the face has to be
        // changed by hand.
        let mut misses = Vec::new();
        if !self.tapers() {
            let crest = if is_internal { minor } else { major };
            let (features, params, sketches) = (ctx.env.features, ctx.env.params, ctx.env.sketches);
            let frame = |uid: FeatureUid| sketches.get(&uid).map(|s| s.value.frame);
            for (body, _, face, cylinder) in &placed {
                let allowance = fit_allowance(data.pitch, radial_clearance);
                if fit.off(cylinder, allowance).is_none() {
                    continue;
                }
                let source = fit::fit_source(features, params, &frame, face, cylinder, crest);
                let by_hand = source.as_ref().err().map(String::as_str);
                if let Some(warning) = fit.diameter_warning(face, cylinder, allowance, by_hand) {
                    ctx.warn(warning.clone());
                    let (source, reason) = match source {
                        Ok(source) => (Some(source), None),
                        Err(reason) => (None, Some(reason)),
                    };
                    misses.push(ThreadFitMiss {
                        body: *body,
                        face: face.clone(),
                        diameter: 2.0 * cylinder.radius,
                        needed: crest,
                        internal: is_internal,
                        warning,
                        source,
                        reason,
                    });
                }
            }
        }
        if !self.modeled && chamfer.is_none() && taper.is_none() && undercut.is_none() {
            return Ok((output, misses));
        }
        if self.modeled {
            check_clearance(
                data.pitch,
                (major, minor, pitch_diameter),
                is_internal,
                clearance,
                flank_angle,
            )?;
        }
        let mut counts = Vec::new();
        for (uid, shape, faces, ends, angles) in bodies {
            // Faces turned otherwise (copies of a pattern, mitcad#733): their
            // own angles, in one operation.
            let face_angles: &[f64] = if angles.iter().all(|a| *a == angle) {
                &[]
            } else {
                &angles
            };
            // The ends to chamfer, and those to run out inside the faces
            // (none when no face has one).
            let runouts: Vec<(bool, bool)> = if ends.iter().any(|&(_, (l, h), _)| l || h) {
                ends.iter().map(|&(_, runout, _)| runout).collect()
            } else {
                Vec::new()
            };
            // The ends that fade out (none when no face has one,
            // mitcad#3136).
            let fade_out = fade
                .filter(|_| ends.iter().any(|&(_, _, (l, h))| l || h))
                .map(|(length, _)| ThreadFadeOut {
                    length,
                    ends: ends.iter().map(|&(_, _, fades)| fades).collect(),
                });
            let ends: Vec<(bool, bool)> = ends.iter().map(|&(chamfer, _, _)| chamfer).collect();
            let spec = ThreadSpec {
                feature,
                faces: &faces,
                pitch: data.pitch,
                major,
                minor,
                pitch_diameter,
                right_handed: self.thread.right_handed,
                angle,
                face_angles,
                part,
                radial_clearance,
                flank_clearance,
                groove: self.modeled,
                chamfer: chamfer.map(|(angle, diameter)| ThreadChamfer {
                    angle,
                    diameter,
                    ends,
                    runouts,
                }),
                taper,
                starts,
                flank_angle,
                flat_ends: self.flat_ends(),
                fade: fade_out,
                undercut: undercut.map(|(size, ends)| UndercutSpec {
                    width: size.width,
                    diameter: size.diameter,
                    radius: size.radius,
                    angle: size.angle,
                    ends: vec![ends; faces.len()],
                    // (Its grooves as cut before, mitcad#5242.)
                    flat_ends: self.modeled
                        && self.undercut.as_ref().is_some_and(|u| u.flat_grooves()),
                }),
                // Rounded crests and roots (mitcad#4160), a custom
                // thread's by its basis (mitcad#4503).
                rounding: match data.family.rounding() {
                    Some(ratio) if self.rounded && self.modeled => ratio * data.pitch,
                    _ => 0.0,
                },
                // Its faces whole (mitcad#4833).
                whole_faces: self.whole_faces && self.modeled,
            };
            if !self.modeled
                && spec.taper.is_none()
                && spec.undercut.is_none()
                && spec
                    .chamfer
                    .as_ref()
                    .is_none_or(|c| c.ends.iter().all(|&(l, h)| !l && !h))
            {
                continue;
            }
            let threaded = match apply.as_mut() {
                Some(apply) => apply(ctx.kernel, &shape, &spec)?,
                None => ctx
                    .kernel
                    .modeled_thread(&shape, &spec)
                    .map_err(|e| e.to_string())?,
            };
            // How many solids the body held and holds (mitcad#1262; none
            // where the kernel cannot count them).
            if self.modeled
                && let (Ok(before), Ok(after)) = (
                    ctx.kernel.solid_count(&shape),
                    ctx.kernel.solid_count(&threaded),
                )
            {
                counts.push((uid, before, after));
            }
            output.push((uid, threaded));
        }
        if self.modeled && !self.tapers() {
            self.warn_cut_through(ctx, &fit, &placed, part, radial_clearance, &counts);
        }
        Ok((output, misses))
    }

    /// Warns where a modelled thread's root reached through the material
    /// behind a face (mitcad#1262): the wall behind it thinner than the
    /// thread's cut, so that the thread takes the wall with it (a ring
    /// threaded down to a root inside its bore vanishes). The result is
    /// kept. The wall is measured on the body before the thread, along the
    /// radius at a few places where the thread runs ([`wall_cut_through`]);
    /// a body the thread left in more solids than it was, or none, is
    /// named too when no wall told why.
    fn warn_cut_through<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        fit: &ThreadFit,
        placed: &[PlacedFace<K::Shape>],
        part: Option<(f64, f64, bool)>,
        radial: f64,
        counts: &[(BodyUid, usize, usize)],
    ) {
        let mut cut = Vec::new();
        for (body, shape, face, cylinder) in placed {
            // (Nothing to measure on a face of no diameter the kernel told.)
            let depth = fit.cut_depth(cylinder, radial);
            if !(cylinder.radius.is_finite() && cylinder.radius > 0.0)
                || !depth.is_finite()
                || depth <= 0.0
            {
                continue;
            }
            if let Some(wall) = wall_cut_through(ctx.kernel, shape, cylinder, part, depth) {
                ctx.warn(fit.wall_warning(face, cylinder, wall));
                cut.push(*body);
            }
        }
        for &(body, before, after) in counts {
            if cut.contains(&body) {
                continue;
            }
            if after == 0 {
                ctx.warn(fit.nothing_left_warning(body));
            } else if after > before {
                ctx.warn(fit.pieces_warning(body, after));
            }
        }
    }
}

/// Why a modelled thread of size `data` cannot be made on a face of
/// `diameter` (mm), in words (mitcad#3358: a hole made wider by a
/// parameter keeps its thread's size, which no longer fits): an internal
/// thread's hole not narrower than its major diameter, an external
/// thread's shaft not thicker than its minor diameter (the radial
/// clearance moves both limits outwards). The thread's size is its own
/// and does not follow the face; the lengths in `unit`.
pub(crate) fn modeled_misfit(
    data: &ThreadData,
    internal: bool,
    diameter: f64,
    (major, minor): (f64, f64),
    unit: crate::expr::LengthUnit,
) -> String {
    // (Whole sentences, so that each translates as one, a custom thread's
    // with its word, mitcad#7742.)
    let name = &data.designation;
    let diameter = length_text(diameter, unit);
    let limit = length_text(if internal { major } else { minor }, unit);
    match (data.standard == ThreadStandard::Custom, internal) {
        (false, true) => format!(
            "the thread's size {name} does not fit its hole: the hole is Ø{diameter}, not \
             narrower than the size's major diameter Ø{limit}; the size does not follow the hole, \
             so choose one that fits"
        ),
        (false, false) => format!(
            "the thread's size {name} does not fit its shaft: the shaft is Ø{diameter}, not \
             thicker than the size's minor diameter Ø{limit}; the size does not follow the shaft, \
             so choose one that fits"
        ),
        (true, true) => format!(
            "the thread's size custom {name} does not fit its hole: the hole is Ø{diameter}, not \
             narrower than the size's major diameter Ø{limit}; the size does not follow the hole, \
             so choose one that fits"
        ),
        (true, false) => format!(
            "the thread's size custom {name} does not fit its shaft: the shaft is Ø{diameter}, \
             not thicker than the size's minor diameter Ø{limit}; the size does not follow the \
             shaft, so choose one that fits"
        ),
    }
}

/// Why a scaled copy has no modelled thread (mitcad#6741): the size `data`
/// it takes, the one of the series at or below the scaled one, is not wide
/// enough for the copy of the hole, or not thin enough for that of the
/// shaft (a series with few sizes; [`modeled_misfit`] for the original).
fn scaled_misfit(data: &ThreadData, internal: bool) -> String {
    // (Whole sentences, so that each translates as one.)
    let name = &data.designation;
    match (data.standard == ThreadStandard::Custom, internal) {
        (false, true) => format!(
            "{name}, the size of its thread's series next below the scaled one, is too small for \
             the scaled hole"
        ),
        (false, false) => format!(
            "{name}, the size of its thread's series next below the scaled one, does not fit the \
             scaled shaft"
        ),
        (true, true) => format!(
            "custom {name}, the size of its thread's series next below the scaled one, is too \
             small for the scaled hole"
        ),
        (true, false) => format!(
            "custom {name}, the size of its thread's series next below the scaled one, does not \
             fit the scaled shaft"
        ),
    }
}

/// The half millimetre by which a face's diameter may differ from a
/// thread's crest diameter beyond the class's tolerance before the thread
/// warns (mitcad#1262).
pub const FIT_MARGIN: f64 = 0.5;

/// The classes' tolerance of a thread's crest diameter, in pitches: about
/// the widest of the common classes' (6g's on an external thread's major
/// diameter is about 0.14 P, 7H's on an internal thread's minor one up to
/// about 0.3 P at fine pitches), a quarter of a pitch.
pub const CLASS_TOLERANCE: f64 = 0.25;

/// How far (mm) a face's diameter may lie from a thread's crest diameter
/// without a warning (mitcad#1262): the classes' tolerance
/// ([`CLASS_TOLERANCE`] pitches), [`FIT_MARGIN`], and twice an extra
/// radial clearance, which moves the crest away from the material.
pub fn fit_allowance(pitch: f64, radial_clearance: f64) -> f64 {
    CLASS_TOLERANCE * pitch + FIT_MARGIN + 2.0 * radial_clearance
}

/// A length as the warnings of a thread show it (mitcad#1262): in the
/// design's length unit, up to three decimals (four in units larger than
/// a millimetre), no trailing zeros, with the unit's symbol.
pub fn length_text(mm: f64, unit: crate::expr::LengthUnit) -> String {
    let decimals = if unit.millimetres() > 1.0 { 4 } else { 3 };
    let text = format!("{:.*}", decimals, mm / unit.millimetres());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let text = if text == "-0" { "0" } else { text };
    format!("{text} {}", unit.symbol())
}

/// A thread's size as its fit warnings name it (mitcad#1262): its
/// designation (a custom thread's, mitcad#893, as `custom 12x3`), the
/// profile's major and minor diameters (given, or the size's), on an
/// internal or an external face, the lengths in `unit`.
///
/// Each of its warnings is one whole message, with only the designation,
/// the lengths, the face and the reason as values (mitcad#7742: "larger",
/// "minor" and "the hole's" put in as values stayed English in every
/// language; docs/translations.md, "The model's messages").
#[derive(Debug, Clone)]
pub struct ThreadFit {
    pub name: String,
    pub custom: bool,
    pub internal: bool,
    pub major: f64,
    pub minor: f64,
    pub unit: crate::expr::LengthUnit,
}

impl ThreadFit {
    /// The warning when the face's diameter lies further than `allowance`
    /// from the thread's crest diameter: an external thread's major one,
    /// an internal thread's minor one (the bore of a tapped hole). It names
    /// the thread on its face, `M80x2 (Ø80 mm) on face F45:side(c21)
    /// (Ø87.1 mm)`, an internal thread's with its minor diameter
    /// (`M10x1.5 (Ø10 mm, minor Ø8.376 mm) on face …`). With `by_hand`, why
    /// nothing Auto Fix can change sets the face's diameter (mitcad#1632),
    /// it ends `; the hole has to be changed by hand (<why>)`.
    pub fn diameter_warning(
        &self,
        face: &FaceName,
        cylinder: &Cylinder,
        allowance: f64,
        by_hand: Option<&str>,
    ) -> Option<String> {
        let off = self.off(cylinder, allowance)?;
        let larger = off > 0.0;
        let name = &self.name;
        let major = length_text(self.major, self.unit);
        let minor = length_text(self.minor, self.unit);
        let diameter = length_text(2.0 * cylinder.radius, self.unit);
        let off = length_text(off.abs(), self.unit);
        Some(match (self.custom, self.internal, larger, by_hand) {
            (false, true, true, None) => format!(
                "{name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the hole's \
                 diameter is {off} larger than the thread's minor diameter"
            ),
            (false, true, true, Some(why)) => format!(
                "{name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the hole's \
                 diameter is {off} larger than the thread's minor diameter; the hole has to be \
                 changed by hand ({why})"
            ),
            (false, true, false, None) => format!(
                "{name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the hole's \
                 diameter is {off} smaller than the thread's minor diameter"
            ),
            (false, true, false, Some(why)) => format!(
                "{name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the hole's \
                 diameter is {off} smaller than the thread's minor diameter; the hole has to be \
                 changed by hand ({why})"
            ),
            (false, false, true, None) => format!(
                "{name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is {off} \
                 larger than the thread's major diameter"
            ),
            (false, false, true, Some(why)) => format!(
                "{name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is {off} \
                 larger than the thread's major diameter; the shaft has to be changed by hand \
                 ({why})"
            ),
            (false, false, false, None) => format!(
                "{name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is {off} \
                 smaller than the thread's major diameter"
            ),
            (false, false, false, Some(why)) => format!(
                "{name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is {off} \
                 smaller than the thread's major diameter; the shaft has to be changed by hand \
                 ({why})"
            ),
            (true, true, true, None) => format!(
                "custom {name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the \
                 hole's diameter is {off} larger than the thread's minor diameter"
            ),
            (true, true, true, Some(why)) => format!(
                "custom {name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the \
                 hole's diameter is {off} larger than the thread's minor diameter; the hole has to \
                 be changed by hand ({why})"
            ),
            (true, true, false, None) => format!(
                "custom {name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the \
                 hole's diameter is {off} smaller than the thread's minor diameter"
            ),
            (true, true, false, Some(why)) => format!(
                "custom {name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the \
                 hole's diameter is {off} smaller than the thread's minor diameter; the hole has \
                 to be changed by hand ({why})"
            ),
            (true, false, true, None) => format!(
                "custom {name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is \
                 {off} larger than the thread's major diameter"
            ),
            (true, false, true, Some(why)) => format!(
                "custom {name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is \
                 {off} larger than the thread's major diameter; the shaft has to be changed by \
                 hand ({why})"
            ),
            (true, false, false, None) => format!(
                "custom {name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is \
                 {off} smaller than the thread's major diameter"
            ),
            (true, false, false, Some(why)) => format!(
                "custom {name} (Ø{major}) on face {face} (Ø{diameter}): the face's diameter is \
                 {off} smaller than the thread's major diameter; the shaft has to be changed by \
                 hand ({why})"
            ),
        })
    }

    /// How much larger the face's diameter is than the thread's crest
    /// diameter (negative: smaller) when that is more than `allowance`;
    /// None when it fits.
    pub fn off(&self, cylinder: &Cylinder, allowance: f64) -> Option<f64> {
        // A face whose diameter the kernel did not measure warns of nothing.
        if !(cylinder.radius.is_finite() && cylinder.radius > 0.0) {
            return None;
        }
        let crest = if self.internal {
            self.minor
        } else {
            self.major
        };
        let off = 2.0 * cylinder.radius - crest;
        (off.abs() > allowance).then_some(off)
    }

    /// How deep a modelled thread cuts into the material behind a face:
    /// from the face to the profile's root (an external thread's minor
    /// diameter, an internal thread's major one, each moved by the radial
    /// clearance).
    pub fn cut_depth(&self, cylinder: &Cylinder, radial: f64) -> f64 {
        if self.internal {
            self.major / 2.0 + radial - cylinder.radius
        } else {
            cylinder.radius - (self.minor / 2.0 - radial)
        }
    }

    /// The warning when the thread cut through the `wall` behind a face.
    pub fn wall_warning(&self, face: &FaceName, cylinder: &Cylinder, wall: f64) -> String {
        let name = &self.name;
        let major = length_text(self.major, self.unit);
        let minor = length_text(self.minor, self.unit);
        let diameter = length_text(2.0 * cylinder.radius, self.unit);
        let wall = length_text(wall, self.unit);
        match (self.custom, self.internal) {
            (false, true) => format!(
                "{name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the thread cut \
                 through the {wall} wall behind the face"
            ),
            (false, false) => format!(
                "{name} (Ø{major}) on face {face} (Ø{diameter}): the thread cut through the \
                 {wall} wall behind the face"
            ),
            (true, true) => format!(
                "custom {name} (Ø{major}, minor Ø{minor}) on face {face} (Ø{diameter}): the \
                 thread cut through the {wall} wall behind the face"
            ),
            (true, false) => format!(
                "custom {name} (Ø{major}) on face {face} (Ø{diameter}): the thread cut through \
                 the {wall} wall behind the face"
            ),
        }
    }

    /// The warning when the thread left nothing of its body.
    fn nothing_left_warning(&self, body: BodyUid) -> String {
        let name = &self.name;
        if self.custom {
            format!("custom {name}: the thread left nothing of body {body}")
        } else {
            format!("{name}: the thread left nothing of body {body}")
        }
    }

    /// The warning when the thread cut its body into `pieces`.
    fn pieces_warning(&self, body: BodyUid, pieces: usize) -> String {
        let name = &self.name;
        if self.custom {
            format!("custom {name}: the thread cut body {body} into {pieces} pieces")
        } else {
            format!("{name}: the thread cut body {body} into {pieces} pieces")
        }
    }
}

/// How far off its face a probe of the wall behind it starts, in the open
/// (mm), and how near the face it must enter the material to be on the
/// face (mitcad#1262).
const WALL_PROBE: f64 = 0.1;
const PROBE_ON_FACE: f64 = 0.01;

/// The span along a face's cylinder (from its low end) that a thread's
/// part covers ([`thread_part`]: the whole face without one); None when
/// it covers nothing of the face.
pub(crate) fn thread_span(part: Option<(f64, f64, bool)>, length: f64) -> Option<(f64, f64)> {
    let (from, to) = match part {
        None => (0.0, length),
        Some((l, offset, true)) => (length - offset - l, length - offset),
        Some((l, offset, false)) => (offset, offset + l),
    };
    let (from, to) = (from.max(0.0), to.min(length));
    (to > from).then_some((from, to))
}

/// The wall behind a face that a modelled thread `depth` deep cuts through
/// (mitcad#1262), measured on the body before the thread: along the radius
/// at the middle, a quarter and three quarters of the thread's part, each
/// in four directions round the axis, from just off the face in the open
/// into the material ([`Kernel::segment_crossings`]) to where the material
/// ends. Where the thread cuts through at every direction that finds the
/// face at one of those places (a cross hole under the thread thins the
/// wall at some directions only), the thickest of those walls; None where
/// it holds, or the kernel cannot tell.
pub fn wall_cut_through<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    cylinder: &Cylinder,
    part: Option<(f64, f64, bool)>,
    depth: f64,
) -> Option<f64> {
    let along = mitcad_vec3::unit(cylinder.axis.direction)?;
    let (reference, across) = thread_reference(along)?;
    let (from, to) = thread_span(part, cylinder.length)?;
    let radius = cylinder.radius;
    // Far enough to find a wall as thin as the cut, or the axis.
    let reach = depth + 1.0;
    let (start, end) = if cylinder.internal {
        (radius - WALL_PROBE, radius + reach)
    } else {
        (radius + WALL_PROBE, (radius - reach).max(0.0))
    };
    let length = (end - start).abs();
    let directions = [reference, across, reference.map(|v| -v), across.map(|v| -v)];
    for fraction in [0.5, 0.25, 0.75] {
        let at = from + fraction * (to - from);
        let centre: [f64; 3] = std::array::from_fn(|i| cylinder.axis.origin[i] + at * along[i]);
        let mut walls = Vec::new();
        let mut through = true;
        for direction in directions {
            let point =
                |r: f64| -> [f64; 3] { std::array::from_fn(|i| centre[i] + r * direction[i]) };
            let crossings = kernel
                .segment_crossings(shape, point(start), point(end))
                .ok()?;
            // Into the material at the face, then out where the wall ends.
            let mut entered = None;
            let mut wall = None;
            for (t, entering) in crossings {
                let s = t * length;
                match entered {
                    None if entering && (s - WALL_PROBE).abs() <= PROBE_ON_FACE => {
                        entered = Some(s);
                    }
                    None => break,
                    Some(e) if !entering => {
                        wall = Some(s - e);
                        break;
                    }
                    Some(_) => {}
                }
            }
            if entered.is_none() {
                // The face is not here (a face in pieces, a slot).
                continue;
            }
            match wall {
                Some(w) if w <= depth + 1e-6 => walls.push(w),
                _ => {
                    through = false;
                    break;
                }
            }
        }
        if through && let Some(wall) = walls.into_iter().reduce(f64::max) {
            return Some(wall);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn rod(origin: [f64; 3], direction: [f64; 3]) -> Cylinder {
        Cylinder {
            axis: Axis { origin, direction },
            radius: 1.0,
            length: 10.0,
            internal: false,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        let d = (a - b).rem_euclid(std::f64::consts::TAU);
        d.min(std::f64::consts::TAU - d) < 1e-9
    }

    /// A thread's fit warnings show lengths in the design's unit
    /// (mitcad#1262), the face by its name.
    #[test]
    fn fit_warnings_show_lengths_in_the_designs_unit() {
        use crate::expr::LengthUnit;
        assert_eq!(length_text(87.1, LengthUnit::Millimetre), "87.1 mm");
        assert_eq!(length_text(80.0, LengthUnit::Millimetre), "80 mm");
        assert_eq!(length_text(87.1, LengthUnit::Inch), "3.4291 in");
        let face: FaceName = "F45:side(c21)".parse().unwrap();
        let ring = Cylinder {
            radius: 43.55,
            ..rod([0.0; 3], [0.0, 0.0, 1.0])
        };
        let fit = ThreadFit {
            name: "M80x2".to_owned(),
            custom: false,
            internal: false,
            major: 80.0,
            minor: 77.835,
            unit: LengthUnit::Millimetre,
        };
        assert_eq!(
            fit.diameter_warning(&face, &ring, fit_allowance(2.0, 0.0), None),
            Some(
                "M80x2 (Ø80 mm) on face F45:side(c21) (Ø87.1 mm): the face's diameter is 7.1 mm \
                 larger than the thread's major diameter"
                    .to_owned()
            )
        );
        assert_eq!(
            fit.wall_warning(&face, &ring, 3.5),
            "M80x2 (Ø80 mm) on face F45:side(c21) (Ø87.1 mm): the thread cut through the 3.5 mm \
             wall behind the face"
        );
        // Each case is a whole message (mitcad#7742): a hole and a shaft, too
        // large and too small, a custom thread's, and what to change by hand.
        for (custom, internal, larger, why) in [false, true].into_iter().flat_map(|custom| {
            [false, true].into_iter().flat_map(move |internal| {
                [false, true].into_iter().flat_map(move |larger| {
                    [None, Some("Hole1 is tapered")].map(|why| (custom, internal, larger, why))
                })
            })
        }) {
            let fit = ThreadFit {
                name: "10x1.5".to_owned(),
                custom,
                internal,
                major: 25.4,
                minor: 20.32,
                unit: LengthUnit::Inch,
            };
            let crest = if internal { 20.32 } else { 25.4 };
            let face_of = Cylinder {
                radius: (crest + if larger { 2.54 } else { -2.54 }) / 2.0,
                ..rod([0.0; 3], [0.0, 0.0, 1.0])
            };
            let expected = format!(
                "{}10x1.5 (Ø1 in{}) on face F45:side(c21) (Ø{}): the {} diameter is 0.1 in {} \
                 than the thread's {} diameter{}",
                if custom { "custom " } else { "" },
                if internal { ", minor Ø0.8 in" } else { "" },
                length_text(2.0 * face_of.radius, LengthUnit::Inch),
                if internal { "hole's" } else { "face's" },
                if larger { "larger" } else { "smaller" },
                if internal { "minor" } else { "major" },
                match (why, internal) {
                    (None, _) => "",
                    (_, true) => "; the hole has to be changed by hand (Hole1 is tapered)",
                    (_, false) => "; the shaft has to be changed by hand (Hole1 is tapered)",
                }
            );
            let warning = fit.diameter_warning(&face, &face_of, fit_allowance(1.5, 0.0), why);
            assert_eq!(warning.as_deref(), Some(expected.as_str()));
        }
        // Within the classes' tolerance and the margin: no warning.
        let fitting = Cylinder {
            radius: 39.9,
            ..ring
        };
        assert_eq!(
            fit.diameter_warning(&face, &fitting, fit_allowance(2.0, 0.0), None),
            None
        );
        // The parts of a face a thread covers.
        assert_eq!(thread_span(None, 9.0), Some((0.0, 9.0)));
        assert_eq!(thread_span(Some((4.0, 1.0, true)), 9.0), Some((4.0, 8.0)));
        assert_eq!(thread_span(Some((4.0, 1.0, false)), 9.0), Some((1.0, 5.0)));
        assert_eq!(thread_span(Some((4.0, 10.0, false)), 9.0), None);
    }

    /// A modelled thread's copy is turned as the original moved there
    /// (mitcad#733), not by the original's angle about its own axis.
    #[test]
    fn copies_of_modelled_threads_turn_with_the_pattern() {
        let up = [0.0, 0.0, 1.0];
        // Moved along: the same angle.
        let along = Transform::translation([20.0, 5.0, 0.0]);
        let copy = rod([20.0, 5.0, 0.0], up);
        assert!(close(
            copied_angle(0.3, &copy, &along, (1.0, 1.0), true),
            0.3
        ));
        // Turned a quarter about the Z axis: the helix a quarter on.
        let turn = Transform::rotation([0.0; 3], up, FRAC_PI_2).unwrap();
        let copy = rod([0.0, 10.0, 0.0], up);
        assert!(close(
            copied_angle(0.3, &copy, &turn, (1.0, 1.0), true),
            0.3 + FRAC_PI_2
        ));
        // Turned over about the X axis through the rod's middle: the copy's
        // axis points down, so its low end is the original's high end; the
        // groove at angle 0 a quarter pitch above the original's low end is
        // (1, 0, 9.75), where the copy's groove, 9.5 turns on, is at pi.
        let over = Transform::rotation([0.0, 0.0, 5.0], [1.0, 0.0, 0.0], PI).unwrap();
        let copy = rod([0.0, 0.0, 10.0], [0.0, 0.0, -1.0]);
        assert!(close(copied_angle(0.0, &copy, &over, (1.0, 1.0), true), PI));
        // Mirrored across x = 20: the left-handed image's groove lies
        // across the axis from the original's, at its low end.
        let mirror = Transform::mirror([20.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        let copy = rod([40.0, 0.0, 0.0], up);
        assert!(close(
            copied_angle(0.0, &copy, &mirror, (1.0, 1.0), true),
            PI
        ));
        // A scale keeps the angle.
        let scale = Transform::scale([0.0; 3], [2.0, 2.0, 2.0]);
        assert!(close(
            copied_angle(0.3, &copy, &scale, (1.0, 1.0), true),
            0.3
        ));
    }
}
