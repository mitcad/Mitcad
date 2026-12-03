// SPDX-License-Identifier: MIT
//! Gear Drive (mitcad#2608, mitcad#2827, mitcad#2932): a planetary set, a
//! gear train, a rack and pinion, a bevel pair, a worm drive or a crown
//! drive made as one placed drive, in one undo step. The drive is a component of its own (the frame its
//! shafts sit in); each moving member is a component of its own placed in
//! it, its body made by a `gear` feature (the carrier by a `cylinder`),
//! turning on a revolute joint (a rack sliding on a slider, a fixed member
//! held by a rigid joint), and motion links between the joints keep the
//! teeth in mesh, so that driving one joint turns the whole drive. An
//! optional housing (mitcad#2827) is a casing round the members, clear of
//! them, with a bore at each shaft. The first gear keeps the drive's
//! definition and what it made with the role of each (`GearDef::drive`),
//! so that `edit_gear_drive` changes the features the drive still has in
//! place (keeping their ids) and `gear_drive` gives the drive back to a
//! panel. The Bill of Materials and the Cut List name the drive a member
//! is placed in ([`drive_members`]). An edit in place keeps the driven
//! values of the joints it keeps (mitcad#2932). See `commands.md`, "Gear
//! Drive", "Gear Drive: housing, lists, edit in place and the worm drive"
//! and "Gear Drive: the crown drive and driven values kept by an edit".

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::features::gear::{self, GearDef};
use mitcad_model::features::gear_profile::crown;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureStatus, ParamId};
use mitcad_vec3::{add_scaled, combine, cross, dot, norm, sub, unit};

/// What kind of drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DriveKind {
    Planetary,
    GearTrain,
    RackPinion,
    BevelPair,
    /// A worm and its wheel (mitcad#2827).
    WormDrive,
    /// A spur pinion and a crown gear at 90 degrees (mitcad#2932).
    CrownDrive,
}

impl DriveKind {
    /// The name of the drive's component when none is given.
    fn component_name(self) -> &'static str {
        match self {
            Self::Planetary => "Planetary Drive",
            Self::GearTrain => "Gear Train",
            Self::RackPinion => "Rack and Pinion",
            Self::BevelPair => "Bevel Pair",
            Self::WormDrive => "Worm Drive",
            Self::CrownDrive => "Crown Drive",
        }
    }

    /// The fields of the definition besides the common ones that this
    /// kind takes.
    fn takes(self) -> &'static [&'static str] {
        match self {
            Self::Planetary => &[
                "sun_teeth",
                "planet_teeth",
                "planets",
                "fixed",
                "sun_bore",
                "planet_bore",
                "rim",
                "carrier_thickness",
            ],
            Self::GearTrain => &["teeth", "compound", "stage_gap", "bore"],
            Self::RackPinion => &["pinion_teeth", "rack_teeth", "rack_height", "bore"],
            Self::BevelPair => &["teeth", "shaft_angle"],
            Self::WormDrive => &[
                "starts",
                "wheel_teeth",
                "lead_angle",
                "worm_length",
                "left_handed",
                "bore",
                "worm_bore",
            ],
            Self::CrownDrive => &["pinion_teeth", "crown_teeth", "rim", "bore", "crown_bore"],
        }
    }
}

/// The member of a planetary set held still.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Fixed {
    #[default]
    Ring,
    Sun,
    Carrier,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A Gear Drive's definition: lengths in millimetres, angles in radians,
/// tooth counts whole numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DriveDef {
    #[serde(rename = "type")]
    kind: DriveKind,
    /// A worm drive's: the worm's axial module, the wheel's transverse.
    module: f64,
    /// 20 degrees without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pressure_angle: Option<f64>,
    /// A worm drive's: the wheel's.
    face_width: f64,
    /// Helical teeth (not a bevel pair's nor a worm drive's), the hands set
    /// so that the gears mesh; spur teeth without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    helix_angle: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backlash: Option<f64>,
    // A planetary set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sun_teeth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planet_teeth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planets: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fixed: Option<Fixed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sun_bore: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planet_bore: Option<f64>,
    /// The ring's rim outside its roots (a crown drive's crown gear's disc
    /// below its roots), three modules without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rim: Option<f64>,
    /// Twice the module, at least 3 mm, without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carrier_thickness: Option<f64>,
    // A gear train's gears in order (a bevel pair's two).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    teeth: Option<Vec<f64>>,
    /// The teeth in pairs, a stage each: the driven gear of a stage and the
    /// driving gear of the next on one shaft.
    #[serde(default, skip_serializing_if = "is_false")]
    compound: bool,
    /// Between the stages of a compound train along the shafts, the module
    /// without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stage_gap: Option<f64>,
    /// A plain bore through every gear of a train, the pinion (a rack's or
    /// a crown gear's) or a worm drive's wheel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bore: Option<f64>,
    // A rack and pinion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pinion_teeth: Option<f64>,
    /// The pinion's teeth without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rack_teeth: Option<f64>,
    /// From its back to its tips, four modules without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rack_height: Option<f64>,
    // A bevel pair: 90 degrees without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shaft_angle: Option<f64>,
    // A worm drive (mitcad#2827): the worm's starts (1 without them), the
    // wheel's teeth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    starts: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wheel_teeth: Option<f64>,
    /// A worm of diameter factor 10's without it: atan(starts / 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lead_angle: Option<f64>,
    /// Along its axis, (11 + 0.06 wheel teeth) modules without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worm_length: Option<f64>,
    /// The worm and the wheel left-handed; right-handed without it.
    #[serde(default, skip_serializing_if = "is_false")]
    left_handed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worm_bore: Option<f64>,
    // A crown drive (mitcad#2932): the crown gear's teeth (the pinion's are
    // `pinion_teeth`) and its plain bore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crown_teeth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crown_bore: Option<f64>,
    /// A contact set of the drive's members.
    #[serde(default, skip_serializing_if = "is_false")]
    contact_set: bool,
    /// A housing (mitcad#2827): a casing round the members with a bore at
    /// each shaft.
    #[serde(default, skip_serializing_if = "is_false")]
    housing: bool,
    /// Its walls' thickness: twice the module, at least 3 mm, without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    housing_wall: Option<f64>,
    /// Between its inside and the members: the module, at least 1 mm,
    /// without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    housing_clearance: Option<f64>,
}

/// The most of a count.
const MOST_PLANETS: f64 = 24.0;
const MOST_GEARS: f64 = 24.0;
const MOST_STARTS: f64 = 8.0;

/// A whole number of at least `least`; else the refusal `message`, a whole
/// message (so that it is translated as one).
fn whole(value: Option<f64>, least: f64, message: &str) -> Result<f64, String> {
    match value {
        Some(v) if v.is_finite() && v.fract() == 0.0 && v >= least => Ok(v),
        _ => Err(message.to_owned()),
    }
}

/// A length greater than zero, when given; else the refusal `message`.
fn positive(value: Option<f64>, message: &str) -> Result<(), String> {
    match value {
        Some(v) if !(v.is_finite() && v > 0.0) => Err(message.to_owned()),
        _ => Ok(()),
    }
}

impl DriveDef {
    fn helix(&self) -> f64 {
        self.helix_angle.unwrap_or(0.0)
    }

    /// The transverse module: the module over the helix angle's cosine.
    fn transverse(&self) -> f64 {
        self.module / self.helix().cos()
    }

    fn pitch_radius(&self, teeth: f64) -> f64 {
        self.transverse() * teeth / 2.0
    }

    /// An external gear's root diameter (dedendum 1.25 modules).
    fn root_diameter(&self, teeth: f64) -> f64 {
        self.transverse() * teeth - 2.5 * self.module
    }

    /// An external gear's tip diameter (addendum one module).
    fn tip_diameter(&self, teeth: f64) -> f64 {
        self.transverse() * teeth + 2.0 * self.module
    }

    /// `helical` with a helix angle, else `spur`.
    fn external_kind(&self) -> &'static str {
        if self.helix() > 0.0 {
            "helical"
        } else {
            "spur"
        }
    }

    fn rim(&self) -> f64 {
        self.rim.unwrap_or(3.0 * self.module)
    }

    fn carrier_thickness(&self) -> f64 {
        self.carrier_thickness
            .unwrap_or((2.0 * self.module).max(3.0))
    }

    /// Between the carrier and the gears: a quarter module, at least
    /// 0.5 mm.
    fn carrier_gap(&self) -> f64 {
        (0.25 * self.module).max(0.5)
    }

    fn stage_gap(&self) -> f64 {
        self.stage_gap.unwrap_or(self.module)
    }

    fn rack_teeth(&self) -> f64 {
        self.rack_teeth.or(self.pinion_teeth).unwrap_or(0.0)
    }

    fn rack_height(&self) -> f64 {
        self.rack_height.unwrap_or(4.0 * self.module)
    }

    fn shaft_angle(&self) -> f64 {
        self.shaft_angle.unwrap_or(PI / 2.0)
    }

    fn starts(&self) -> f64 {
        self.starts.unwrap_or(1.0)
    }

    fn wheel_teeth(&self) -> f64 {
        self.wheel_teeth.unwrap_or(0.0)
    }

    /// The worm's lead angle: given, or a diameter factor of 10's.
    fn lead_angle(&self) -> f64 {
        self.lead_angle
            .unwrap_or_else(|| (self.starts() / 10.0).atan())
    }

    fn worm_length(&self) -> f64 {
        self.worm_length
            .unwrap_or((11.0 + 0.06 * self.wheel_teeth()) * self.module)
    }

    /// The worm's pitch radius: starts m / (2 tan gamma).
    fn worm_pitch_radius(&self) -> f64 {
        self.starts() * self.module / (2.0 * self.lead_angle().tan())
    }

    /// The worm's outside radius (addendum one normal module).
    fn worm_tip_radius(&self) -> f64 {
        self.worm_pitch_radius() + self.module * self.lead_angle().cos()
    }

    /// The worm's root radius (dedendum 1.25 normal modules).
    fn worm_root_radius(&self) -> f64 {
        self.worm_pitch_radius() - 1.25 * self.module * self.lead_angle().cos()
    }

    /// The wheel's pitch radius: its transverse module is the worm's axial
    /// one.
    fn wheel_pitch_radius(&self) -> f64 {
        self.module * self.wheel_teeth() / 2.0
    }

    /// A crown drive's pinion's face width: the crown gear's teeth's length
    /// and two modules, so that it reaches a module past both their ends.
    fn crown_pinion_width(&self) -> f64 {
        self.face_width + 2.0 * self.module
    }

    /// The height of a crown gear's pitch plane above its back: its rim
    /// and its teeth's dedendum.
    fn crown_pitch_height(&self) -> f64 {
        self.rim() + 1.25 * self.module
    }

    fn housing_wall(&self) -> f64 {
        self.housing_wall.unwrap_or((2.0 * self.module).max(3.0))
    }

    fn housing_clearance(&self) -> f64 {
        self.housing_clearance.unwrap_or(self.module.max(1.0))
    }

    /// The fields of a kind that are given.
    fn given(&self) -> Vec<&'static str> {
        [
            ("sun_teeth", self.sun_teeth.is_some()),
            ("planet_teeth", self.planet_teeth.is_some()),
            ("planets", self.planets.is_some()),
            ("fixed", self.fixed.is_some()),
            ("sun_bore", self.sun_bore.is_some()),
            ("planet_bore", self.planet_bore.is_some()),
            ("rim", self.rim.is_some()),
            ("carrier_thickness", self.carrier_thickness.is_some()),
            ("teeth", self.teeth.is_some()),
            ("compound", self.compound),
            ("stage_gap", self.stage_gap.is_some()),
            ("bore", self.bore.is_some()),
            ("pinion_teeth", self.pinion_teeth.is_some()),
            ("rack_teeth", self.rack_teeth.is_some()),
            ("rack_height", self.rack_height.is_some()),
            ("shaft_angle", self.shaft_angle.is_some()),
            ("starts", self.starts.is_some()),
            ("wheel_teeth", self.wheel_teeth.is_some()),
            ("lead_angle", self.lead_angle.is_some()),
            ("worm_length", self.worm_length.is_some()),
            ("left_handed", self.left_handed),
            ("worm_bore", self.worm_bore.is_some()),
            ("crown_teeth", self.crown_teeth.is_some()),
            ("crown_bore", self.crown_bore.is_some()),
        ]
        .into_iter()
        .filter(|(_, given)| *given)
        .map(|(name, _)| name)
        .collect()
    }

    /// Refuses in words a definition that makes no drive: values out of
    /// range, and a set that cannot be assembled.
    fn check(&self) -> Result<(), String> {
        let degrees = PI / 180.0;
        positive(Some(self.module), "the module must be greater than zero")?;
        positive(
            Some(self.face_width),
            "the face width must be greater than zero",
        )?;
        if let Some(angle) = self.pressure_angle
            && !(10.0 * degrees - 1.0e-12..=35.0 * degrees + 1.0e-12).contains(&angle)
        {
            return Err("the pressure angle must be between 10 and 35 degrees".to_owned());
        }
        if let Some(angle) = self.helix_angle
            && !(0.0..=45.0 * degrees + 1.0e-12).contains(&angle)
        {
            return Err("the helix angle must be between 0 and 45 degrees".to_owned());
        }
        if let Some(backlash) = self.backlash
            && !(backlash.is_finite() && backlash >= 0.0)
        {
            return Err("the backlash must not be negative".to_owned());
        }
        if let Some(name) = self
            .given()
            .into_iter()
            .find(|name| !self.kind.takes().contains(name))
        {
            return Err(format!("the drive's type takes no {name}"));
        }
        if !self.housing && (self.housing_wall.is_some() || self.housing_clearance.is_some()) {
            return Err(
                "the wall thickness and the clearance are a housing's: the drive has no housing"
                    .to_owned(),
            );
        }
        positive(
            self.housing_wall,
            "the housing's wall thickness must be greater than zero",
        )?;
        positive(
            self.housing_clearance,
            "the housing's clearance must be greater than zero",
        )?;
        match self.kind {
            DriveKind::Planetary => self.check_planetary(),
            DriveKind::GearTrain => self.check_train(),
            DriveKind::RackPinion => self.check_rack(),
            DriveKind::BevelPair => self.check_bevel(),
            DriveKind::WormDrive => self.check_worm(),
            DriveKind::CrownDrive => self.check_crown(),
        }
    }

    fn check_planetary(&self) -> Result<(), String> {
        let zs = whole(
            self.sun_teeth,
            5.0,
            "the sun's teeth must be a whole number of at least 5",
        )?;
        let zp = whole(
            self.planet_teeth,
            5.0,
            "the planets' teeth must be a whole number of at least 5",
        )?;
        let n = whole(
            self.planets,
            1.0,
            "the number of planets must be a whole number of at least 1",
        )?;
        if n > MOST_PLANETS {
            return Err(format!(
                "a planetary drive has at most {MOST_PLANETS} planets"
            ));
        }
        let zr = zs + 2.0 * zp;
        if (zs + zr) % n != 0.0 {
            return Err(
                "the planets cannot be spaced evenly: the sun's and the ring's teeth together \
                 must divide by the number of planets"
                    .to_owned(),
            );
        }
        let distance = self.pitch_radius(zs) + self.pitch_radius(zp);
        if n >= 2.0 && 2.0 * distance * (PI / n).sin() <= self.tip_diameter(zp) {
            return Err(
                "the planets touch each other: use fewer planets, or smaller planets on a larger sun"
                    .to_owned(),
            );
        }
        positive(self.sun_bore, "the sun's bore must be greater than zero")?;
        positive(
            self.planet_bore,
            "the planets' bore must be greater than zero",
        )?;
        if self
            .sun_bore
            .is_some_and(|bore| bore >= self.root_diameter(zs))
        {
            return Err("the sun's bore reaches its tooth roots: make it smaller".to_owned());
        }
        if self
            .planet_bore
            .is_some_and(|bore| bore >= self.root_diameter(zp))
        {
            return Err("the planets' bore reaches their tooth roots: make it smaller".to_owned());
        }
        positive(self.rim, "the ring's rim must be greater than zero")?;
        positive(
            self.carrier_thickness,
            "the carrier's thickness must be greater than zero",
        )?;
        Ok(())
    }

    fn check_train(&self) -> Result<(), String> {
        let teeth = self
            .teeth
            .as_deref()
            .ok_or("a gear train needs the teeth of its gears")?;
        if teeth.len() < 2 || teeth.len() as f64 > MOST_GEARS {
            return Err(format!("a gear train has from 2 to {MOST_GEARS} gears"));
        }
        for &z in teeth {
            whole(
                Some(z),
                5.0,
                "every gear's teeth must be a whole number of at least 5",
            )?;
        }
        if self.compound && teeth.len() % 2 != 0 {
            return Err(
                "a compound train's gears come in pairs, a driving and a driven gear per stage"
                    .to_owned(),
            );
        }
        if self.stage_gap.is_some() && !self.compound {
            return Err("only a compound train has gaps between its stages".to_owned());
        }
        positive(
            self.stage_gap,
            "the gap between the stages must be greater than zero",
        )?;
        positive(self.bore, "the bore must be greater than zero")?;
        let least = teeth.iter().copied().fold(f64::INFINITY, f64::min);
        if self
            .bore
            .is_some_and(|bore| bore >= self.root_diameter(least))
        {
            return Err(
                "the bore reaches the tooth roots of the smallest gear: make it smaller".to_owned(),
            );
        }
        Ok(())
    }

    fn check_rack(&self) -> Result<(), String> {
        let zp = whole(
            self.pinion_teeth,
            5.0,
            "the pinion's teeth must be a whole number of at least 5",
        )?;
        whole(
            Some(self.rack_teeth()),
            1.0,
            "the rack's teeth must be a whole number of at least 1",
        )?;
        if self.rack_height() <= 2.25 * self.module {
            return Err("the rack's height must be more than the depth of its teeth".to_owned());
        }
        positive(self.bore, "the bore must be greater than zero")?;
        if self.bore.is_some_and(|bore| bore >= self.root_diameter(zp)) {
            return Err("the pinion's bore reaches its tooth roots: make it smaller".to_owned());
        }
        Ok(())
    }

    fn check_bevel(&self) -> Result<(), String> {
        if self.helix_angle.is_some_and(|angle| angle != 0.0) {
            return Err("a bevel pair has straight teeth: it takes no helix angle".to_owned());
        }
        let teeth = self
            .teeth
            .as_deref()
            .ok_or("a bevel pair needs the teeth of its two gears")?;
        let [z1, z2] = teeth else {
            return Err("a bevel pair has two gears".to_owned());
        };
        whole(
            Some(*z1),
            5.0,
            "the first gear's teeth must be a whole number of at least 5",
        )?;
        whole(
            Some(*z2),
            5.0,
            "the second gear's teeth must be a whole number of at least 5",
        )?;
        let shaft = self.shaft_angle();
        if !(shaft > 0.0 && shaft < PI) {
            return Err("the shaft angle must be between 0 and 180 degrees".to_owned());
        }
        let (delta, _) = bevel_angles(*z1, *z2, shaft);
        let cone = self.module * z1 / 2.0 / delta.sin();
        if self.face_width >= cone / 2.0 {
            return Err(
                "the face width must be less than half the gears' cone distance".to_owned(),
            );
        }
        Ok(())
    }

    /// A worm drive (mitcad#2827): its own values, then what the worm and
    /// the wheel need as gears.
    fn check_worm(&self) -> Result<(), String> {
        if self.helix_angle.is_some_and(|angle| angle != 0.0) {
            return Err(
                "a worm drive takes no helix angle: its lead angle slopes the teeth".to_owned(),
            );
        }
        let starts = whole(
            Some(self.starts()),
            1.0,
            "the worm's starts must be a whole number from 1 to 8",
        )?;
        if starts > MOST_STARTS {
            return Err("the worm's starts must be a whole number from 1 to 8".to_owned());
        }
        whole(
            self.wheel_teeth,
            5.0,
            "the wheel's teeth must be a whole number of at least 5",
        )?;
        let degrees = PI / 180.0;
        let gamma = self.lead_angle();
        if !(gamma.is_finite() && (degrees - 1.0e-12..=45.0 * degrees + 1.0e-12).contains(&gamma)) {
            return Err("the lead angle must be between 1 and 45 degrees".to_owned());
        }
        positive(
            self.worm_length,
            "the worm's length must be greater than zero",
        )?;
        positive(self.bore, "the wheel's bore must be greater than zero")?;
        positive(self.worm_bore, "the worm's bore must be greater than zero")?;
        if self.face_width >= 2.0 * self.worm_tip_radius() {
            return Err(
                "the wheel's face width must be less than the worm's outside diameter".to_owned(),
            );
        }
        // What the worm and the wheel need as gears (their threads, their
        // bores).
        for kind in ["worm", "worm_wheel"] {
            let mut def = worm_gear_def(self, kind);
            def["plane"] = json!("xy");
            gear_values(&def)?.check()?;
        }
        Ok(())
    }

    /// A crown drive (mitcad#2932): its own values, then what the crown
    /// gear and its pinion need as gears (the crown's teeth along the
    /// radius, their bores).
    fn check_crown(&self) -> Result<(), String> {
        if self.helix_angle.is_some_and(|angle| angle != 0.0) {
            return Err("a crown drive has straight teeth: it takes no helix angle".to_owned());
        }
        let zp = whole(
            self.pinion_teeth,
            5.0,
            "the pinion's teeth must be a whole number of at least 5",
        )?;
        let zc = whole(
            self.crown_teeth,
            5.0,
            "the crown gear's teeth must be a whole number of at least 5",
        )?;
        if zc <= zp {
            return Err("the crown gear needs more teeth than its pinion".to_owned());
        }
        positive(self.rim, "the crown gear's rim must be greater than zero")?;
        positive(self.bore, "the pinion's bore must be greater than zero")?;
        positive(
            self.crown_bore,
            "the crown gear's bore must be greater than zero",
        )?;
        for mut def in [crown_gear_def(self), crown_pinion_def(self)] {
            def["plane"] = json!("xy");
            gear_values(&def)?.check()?;
        }
        Ok(())
    }

    /// Where a drive's teeth's turns come out (mitcad#2932): the joint of
    /// the member the input drives, by its role, and its motion.
    fn output(&self) -> (String, Motion) {
        let turn = |role: &str| (role.to_owned(), Motion::Rz);
        match self.kind {
            DriveKind::Planetary if self.fixed == Some(Fixed::Carrier) => turn("Ring Joint"),
            DriveKind::Planetary => turn("Carrier Joint"),
            DriveKind::GearTrain => {
                let gears = self.teeth.as_ref().map_or(0, Vec::len);
                let shafts = if self.compound { gears / 2 + 1 } else { gears };
                turn(&format!("Shaft {shafts} Joint"))
            }
            DriveKind::RackPinion => ("Rack Joint".to_owned(), Motion::Tx),
            DriveKind::BevelPair => turn("Bevel Gear 2 Joint"),
            DriveKind::WormDrive => turn("Wheel Joint"),
            DriveKind::CrownDrive => turn("Crown Joint"),
        }
    }
}

/// A bevel pair's pitch angles: the first gear's and its mate's.
fn bevel_angles(z1: f64, z2: f64, shaft: f64) -> (f64, f64) {
    let delta = shaft.sin().atan2(z2 / z1 + shaft.cos());
    (delta, shaft - delta)
}

/// What the panel shows of a drive (the `gear_drive_values` query): its
/// derived values, or `error` with the reason it makes no drive.
fn values(d: &DriveDef) -> Value {
    let mut result = json!({"type": d.kind});
    if let Err(error) = d.check() {
        result["error"] = json!(error);
        return result;
    }
    match d.kind {
        DriveKind::Planetary => {
            let (zs, zp) = (d.sun_teeth.unwrap_or(0.0), d.planet_teeth.unwrap_or(0.0));
            let zr = zs + 2.0 * zp;
            let fixed = d.fixed.unwrap_or_default();
            let (input, output, ratio) = match fixed {
                Fixed::Ring => ("sun", "carrier", 1.0 + zr / zs),
                Fixed::Sun => ("ring", "carrier", 1.0 + zs / zr),
                Fixed::Carrier => ("sun", "ring", -zr / zs),
            };
            result["ring_teeth"] = json!(zr);
            result["centre_distance"] = json!(d.pitch_radius(zs) + d.pitch_radius(zp));
            result["ratios"] = json!({
                "ring_fixed": 1.0 + zr / zs,
                "sun_fixed": 1.0 + zs / zr,
                "carrier_fixed": -zr / zs,
            });
            result["fixed"] = json!(fixed);
            result["input"] = json!(input);
            result["output"] = json!(output);
            result["ratio"] = json!(ratio);
            result["pitch_diameters"] = json!({
                "sun": 2.0 * d.pitch_radius(zs),
                "planet": 2.0 * d.pitch_radius(zp),
                "ring": 2.0 * d.pitch_radius(zr),
            });
            result["outside_diameter"] =
                json!(2.0 * (d.pitch_radius(zr) + 1.25 * d.module + d.rim()));
        }
        DriveKind::GearTrain => {
            let teeth = d.teeth.clone().unwrap_or_default();
            let pairs: Vec<(f64, f64)> = if d.compound {
                teeth.chunks(2).map(|p| (p[0], p[1])).collect()
            } else {
                teeth.windows(2).map(|p| (p[0], p[1])).collect()
            };
            let ratio = pairs.iter().fold(1.0, |r, (a, b)| -r * b / a);
            result["ratio"] = json!(ratio);
            result["centre_distances"] = json!(
                pairs
                    .iter()
                    .map(|(a, b)| d.pitch_radius(*a) + d.pitch_radius(*b))
                    .collect::<Vec<_>>()
            );
            result["shafts"] = json!(pairs.len() + 1);
            result["pitch_diameters"] = json!(
                teeth
                    .iter()
                    .map(|z| 2.0 * d.pitch_radius(*z))
                    .collect::<Vec<_>>()
            );
        }
        DriveKind::RackPinion => {
            let zp = d.pinion_teeth.unwrap_or(0.0);
            let radius = d.pitch_radius(zp);
            result["pitch_diameter"] = json!(2.0 * radius);
            result["travel_per_turn"] = json!(TAU * radius);
            result["rack_teeth"] = json!(d.rack_teeth());
            result["rack_length"] = json!(d.rack_teeth() * PI * d.transverse());
        }
        DriveKind::BevelPair => {
            let teeth = d.teeth.clone().unwrap_or_default();
            let (z1, z2) = (teeth[0], teeth[1]);
            let shaft = d.shaft_angle();
            let (delta, mate) = bevel_angles(z1, z2, shaft);
            result["ratio"] = json!(z2 / z1);
            result["pitch_angles"] = json!([delta, mate]);
            result["shaft_angle"] = json!(shaft);
            result["cone_distance"] = json!(d.module * z1 / 2.0 / delta.sin());
            result["pitch_diameters"] = json!([d.module * z1, d.module * z2]);
        }
        DriveKind::WormDrive => {
            // The worm turns as many times as the wheel has teeth per
            // start for one turn of the wheel.
            result["ratio"] = json!(d.wheel_teeth() / d.starts());
            result["centre_distance"] = json!(d.worm_pitch_radius() + d.wheel_pitch_radius());
            result["lead_angle"] = json!(d.lead_angle());
            result["pitch_diameters"] = json!({
                "worm": 2.0 * d.worm_pitch_radius(),
                "wheel": 2.0 * d.wheel_pitch_radius(),
            });
            result["worm_outside_diameter"] = json!(2.0 * d.worm_tip_radius());
            result["worm_length"] = json!(d.worm_length());
        }
        DriveKind::CrownDrive => {
            // The pinion turns as many times as the crown gear has teeth
            // per tooth of its own for one turn of the crown gear.
            let (zp, zc) = (d.pinion_teeth.unwrap_or(0.0), d.crown_teeth.unwrap_or(0.0));
            result["ratio"] = json!(zc / zp);
            result["pitch_diameters"] = json!({"pinion": d.module * zp, "crown": d.module * zc});
            if let Ok(limits) = crown_limits(d) {
                result["crown_inside_diameter"] = json!(2.0 * limits.inner);
                result["crown_outside_diameter"] = json!(2.0 * limits.outer);
                result["max_face_width"] = json!(limits.max_face_width);
            }
            result["pinion_axis_height"] = json!(d.crown_pitch_height() + d.module * zp / 2.0);
            result["pinion_face_width"] = json!(d.crown_pinion_width());
        }
    }
    if d.housing {
        result["housing"] = json!({"wall": d.housing_wall(), "clearance": d.housing_clearance()});
    }
    result
}

// ---------------------------------------------------------------------------
// Commands and queries

/// `add_gear_drive`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddDrive {
    drive: DriveDef,
    /// The drive's component (made free with ` (2)` when taken).
    #[serde(default)]
    name: Option<String>,
    /// Where the drive goes in the active component, as
    /// `create_component` takes it.
    #[serde(default)]
    transform: Option<Value>,
}

/// `edit_gear_drive`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditDrive {
    /// The drive's component, or one of its members (uid or name).
    component: String,
    drive: DriveDef,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(crate) enum GearDriveCommand {
        "add_gear_drive" => Add(Box<AddDrive>),
        "edit_gear_drive" => Edit(Box<EditDrive>),
    }
}

/// The `gear_drive_values` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ValuesQuery {
    drive: DriveDef,
}

/// The `gear_drive` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DriveQuery {
    component: String,
}

pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: GearDriveCommand,
) -> Result<Value, ApiError> {
    match command {
        GearDriveCommand::Add(c) => add(doc, *c),
        GearDriveCommand::Edit(c) => edit(doc, *c),
    }
}

pub(super) fn values_query(query: &ValuesQuery) -> Value {
    values(&query.drive)
}

/// The `gear_drive` query: the drive a component is (or is in), with its
/// definition, what it made and its values.
pub(super) fn drive_query<K: Kernel>(
    doc: &Document<K>,
    query: &DriveQuery,
) -> Result<Value, ApiError> {
    let component = doc.component_ref(&query.component)?;
    let found = find_drive(doc, component)?;
    let def: DriveDef = serde_json::from_value(found.record["def"].clone())
        .map_err(|e| ApiError(format!("the drive's definition: {e}")))?;
    let a = doc.assembly();
    Ok(json!({
        "component": found.frame.to_string(),
        "name": a.component(found.frame).map(|c| c.name.clone()),
        "occurrence": a.occurrences_of(found.frame).next().map(|o| o.uid.to_string()),
        "feature": found.lead.to_string(),
        "drive": def,
        "made": found.record["made"].clone(),
        "contact_set": found.record["contact_set"].clone(),
        "values": values(&def),
    }))
}

/// The members of the design's gear drives (mitcad#2827): each component
/// placed in a drive's component (its gears, carrier, rack and housing),
/// with that drive's component and name, for the Bill of Materials and the
/// Cut List.
pub(crate) fn drive_members<K: Kernel>(
    doc: &Document<K>,
) -> BTreeMap<ComponentUid, (ComponentUid, String)> {
    let a = doc.assembly();
    let frames: BTreeSet<ComponentUid> = doc
        .features()
        .filter(|entry| matches!(&entry.def, FeatureDef::Gear(def) if def.drive.is_some()))
        .map(|entry| entry.component)
        .collect();
    let mut members = BTreeMap::new();
    for frame in frames {
        let name = a
            .component(frame)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        for occurrence in a.children(frame) {
            members
                .entry(occurrence.component)
                .or_insert_with(|| (frame, name.clone()));
        }
    }
    members
}

fn add<K: Kernel>(doc: &mut Document<K>, c: AddDrive) -> Result<Value, ApiError> {
    c.drive.check().map_err(ApiError)?;
    // Nothing of the drive stays when a step is refused (mitcad#2527).
    doc.all_or_nothing(|doc| {
        let depth = doc.undo_depth();
        let base = c
            .name
            .clone()
            .unwrap_or_else(|| c.drive.kind.component_name().to_owned());
        let mut create = json!({"cmd": "create_component", "name": free_name(doc, &base),
                                "activate": false});
        if let Some(transform) = &c.transform {
            create["transform"] = transform.clone();
        }
        let created = doc.run_command(create)?;
        let frame: ComponentUid = uid_of(&created["component"])?;
        let mut result = build(doc, frame, &c.drive, BTreeMap::new(), Driven::default())?;
        result["occurrence"] = created["occurrence"].clone();
        result["name"] = created["name"].clone();
        doc.merge_undo(depth, "Add Gear Drive");
        Ok(result)
    })
}

/// Changes a drive in place (mitcad#2827): each feature the changed
/// definition still makes (by its role: `Sun`, `Planet 2 Joint`,
/// `Housing Bore 1`, …) is edited and keeps its id, so that what other
/// features build on a member follows the change; what the definition no
/// longer makes is deleted (refused while other features use it) and what
/// it newly makes is added. One undo step.
fn edit<K: Kernel>(doc: &mut Document<K>, c: EditDrive) -> Result<Value, ApiError> {
    c.drive.check().map_err(ApiError)?;
    let component = doc.component_ref(&c.component)?;
    let found = find_drive(doc, component)?;
    let made: Vec<FeatureUid> = serde_json::from_value(found.record["made"].clone())
        .map_err(|e| ApiError(format!("what the drive made: {e}")))?;
    // A copy of a drive keeps the original's record: it names features
    // that are not its own.
    if !made.contains(&found.lead) {
        return Err(ApiError(
            "this drive is a copy of another one and cannot be edited: make it again".to_owned(),
        ));
    }
    // Each feature's role; a drive made before roles were kept: its
    // features' names, the bevel gears' moves by their order.
    let roles: Vec<String> =
        serde_json::from_value(found.record["roles"].clone()).unwrap_or_default();
    let a = doc.assembly();
    let in_drive = |entry: &mitcad_model::FeatureEntry| {
        entry.component == found.frame
            || a.occurrences_of(entry.component)
                .any(|o| o.parent == found.frame)
    };
    let mut old = BTreeMap::new();
    let mut moved = 0;
    for (k, uid) in made.iter().enumerate() {
        let Some(entry) = doc.feature(*uid) else {
            continue;
        };
        if !in_drive(entry) {
            continue;
        }
        let role = match roles.get(k) {
            Some(role) => role.clone(),
            None if matches!(entry.def, FeatureDef::ComponentFromBodies(_)) => {
                moved += 1;
                format!("Bevel Gear {moved}")
            }
            None => entry.name.clone(),
        };
        old.entry(role).or_insert(*uid);
    }
    let contact = found.record["contact_set"].as_str().map(str::to_owned);
    let frame = found.frame;
    // Where the drive was driven to, kept by the edit (mitcad#2932).
    let driven = Driven::of(doc, &old, &found.record["def"]);
    doc.all_or_nothing(|doc| {
        let depth = doc.undo_depth();
        if let Some(name) = contact {
            // A set the user deleted is gone already.
            let _ = doc.run_command(json!({"cmd": "delete_contact_set", "name": name}));
        }
        let mut result = build(doc, frame, &c.drive, old, driven)?;
        let a = doc.assembly();
        result["occurrence"] = json!(a.occurrences_of(frame).next().map(|o| o.uid.to_string()));
        result["name"] = json!(a.component(frame).map(|def| def.name.clone()));
        doc.merge_undo(depth, "Edit Gear Drive");
        Ok(result)
    })
}

/// Where an edited drive was driven to (mitcad#2932): each driven value of
/// its joints by the joint's role (a number in mm or radians, or the
/// expression when it names parameters), and the motion of its output
/// (`DriveDef::output`) with its value.
#[derive(Debug, Default)]
struct Driven {
    values: Vec<(String, Motion, Value)>,
    output: Option<(Motion, f64)>,
}

impl Driven {
    /// The driven values of the joints the drive made (`old`: by role) and
    /// where the output of its definition `def` is.
    fn of<K: Kernel>(doc: &Document<K>, old: &BTreeMap<String, FeatureUid>, def: &Value) -> Self {
        let mut values = Vec::new();
        for (role, uid) in old {
            if let Some(FeatureDef::Joint(joint)) = doc.feature(*uid).map(|entry| &entry.def) {
                for (motion, id) in &joint.position {
                    values.push((role.clone(), *motion, position_value(doc, *uid, *id)));
                }
            }
        }
        let output = serde_json::from_value::<DriveDef>(def.clone())
            .ok()
            .and_then(|d| {
                let (role, motion) = d.output();
                old.get(&role)
                    .map(|uid| (motion, doc.joint_value(*uid, motion)))
            });
        Self { values, output }
    }
}

/// A joint's driven value as `drive_joint` takes it again: a parameter of
/// the design the joint was driven by (the joint refers to it, it does not
/// own it) by its name; the joint's own value by its expression when that
/// names parameters, else by its value (mm, radians).
fn position_value<K: Kernel>(doc: &Document<K>, joint: FeatureUid, id: ParamId) -> Value {
    let params = doc.parameters();
    match params.get(id) {
        Some(p) if params.owner(id) != Some(joint) => json!(p.name()),
        Some(p) if !p.dependencies().is_empty() => json!(p.expression()),
        _ => json!(params.value(id).unwrap_or(0.0)),
    }
}

/// A joint's free motions; none for another feature.
fn free_motions<K: Kernel>(doc: &Document<K>, joint: FeatureUid) -> Vec<Motion> {
    match doc.feature(joint).map(|entry| &entry.def) {
        Some(FeatureDef::Joint(j)) => j.kind.motions(j.slide_axis),
        _ => Vec::new(),
    }
}

/// A motion's name in a command (`rz`, `tx`).
fn motion_key(motion: Motion) -> String {
    serde_json::to_value(motion)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A drive found: its component, its first gear and the record that gear
/// keeps.
struct Found {
    frame: ComponentUid,
    lead: FeatureUid,
    record: Value,
}

/// The drive `component` is, or the drive it is placed in.
fn find_drive<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Result<Found, ApiError> {
    let a = doc.assembly();
    let mut at = Some(component);
    for _ in 0..64 {
        let Some(c) = at else {
            break;
        };
        for entry in doc.features() {
            if entry.component == c
                && let FeatureDef::Gear(def) = &entry.def
                && let Some(record) = &def.drive
            {
                return Ok(Found {
                    frame: c,
                    lead: entry.uid,
                    record: record.clone(),
                });
            }
        }
        if c == ComponentUid::ROOT {
            break;
        }
        at = a.occurrences_of(c).next().map(|o| o.parent);
    }
    Err(ApiError(
        "the component is not a gear drive, nor placed in one".to_owned(),
    ))
}

/// A component name not taken: `base`, else `base (2)`, `base (3)`, ….
fn free_name<K: Kernel>(doc: &Document<K>, base: &str) -> String {
    let a = doc.assembly();
    let taken = |name: &str| a.root_name == name || a.components.iter().any(|c| c.name == name);
    if !taken(base) {
        return base.to_owned();
    }
    (2..10_000)
        .map(|k| format!("{base} ({k})"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// The uid a step of the drive answered with.
fn uid_of<T: std::str::FromStr>(value: &Value) -> Result<T, ApiError> {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| ApiError("a step of the drive made nothing".to_owned()))
}

/// A feature recomputed without failing; else its failure after its name.
fn ensure_ok<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Result<(), ApiError> {
    let name = doc
        .feature(uid)
        .map_or_else(|| uid.to_string(), |entry| entry.name.clone());
    match doc.status(uid) {
        Some(FeatureStatus::Ok) => Ok(()),
        Some(FeatureStatus::Failed(error)) => {
            Err(ApiError(format!("{name}: {}", error.agent_text())))
        }
        _ => Err(ApiError(format!("{name} was not made"))),
    }
}

/// The path of uids from the root to an occurrence (`O1/O4`).
fn root_path<K: Kernel>(doc: &Document<K>, occurrence: OccurrenceUid) -> String {
    let a = doc.assembly();
    let mut path = vec![occurrence];
    let mut parent = a.occurrence(occurrence).map(|o| o.parent);
    for _ in 0..64 {
        let Some(p) = parent.filter(|p| *p != ComponentUid::ROOT) else {
            break;
        };
        let Some(up) = a.occurrences_of(p).next() else {
            break;
        };
        path.push(up.uid);
        parent = Some(up.parent);
    }
    path.iter()
        .rev()
        .map(|o| o.to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// A gear's frame where it is built (its mount `gear`), in its feature's
/// component: the origin on its axis where its teeth start (a rack's start
/// on its reference line), its x axis and its axis (z).
#[derive(Debug, Clone, Copy)]
struct Frame {
    origin: [f64; 3],
    x: [f64; 3],
    z: [f64; 3],
}

impl Frame {
    fn y(&self) -> [f64; 3] {
        cross(self.z, self.x)
    }
}

fn gear_frame<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Result<Frame, ApiError> {
    let t = doc
        .last_result()
        .result(uid)
        .filter(|r| r.status.is_ok())
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o.mounts.as_ref())
        .and_then(|m| m.get(gear::MOUNT).copied())
        .ok_or_else(|| ApiError("a gear of the drive was not made".to_owned()))?;
    let column = |c: usize| -> [f64; 3] { std::array::from_fn(|r| t.linear[r][c]) };
    Ok(Frame {
        origin: t.translation,
        x: column(0),
        z: column(2),
    })
}

/// A fixed plane: a joint's origin, a primitive's plane.
fn plane(origin: [f64; 3], normal: [f64; 3], x_axis: [f64; 3]) -> Value {
    json!({"origin": origin, "normal": normal, "x_axis": x_axis})
}

/// A joint's origin at a gear's frame.
fn at(frame: &Frame) -> Value {
    plane(frame.origin, frame.z, frame.x)
}

/// A unit direction square to `axis`.
fn square_to(axis: [f64; 3]) -> [f64; 3] {
    let other = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    unit(cross(other, axis)).unwrap_or([1.0, 0.0, 0.0])
}

/// A gear's definition with the drive's tooth values, made as a component
/// of its own.
fn gear_def(d: &DriveDef, kind: &str, teeth: f64, left_handed: bool) -> Value {
    let mut def = json!({"type": "gear", "kind": kind, "module": d.module, "teeth": teeth,
                         "face_width": d.face_width, "operation": "new_component"});
    if let Some(angle) = d.pressure_angle {
        def["pressure_angle"] = json!(angle);
    }
    if d.helix() > 0.0 {
        def["helix_angle"] = json!(d.helix());
        if left_handed {
            def["left_handed"] = json!(true);
        }
    }
    if let Some(backlash) = d.backlash {
        def["backlash"] = json!(backlash);
    }
    def
}

/// A worm drive's worm (`worm`) or wheel (`worm_wheel`) as a gear made as
/// a component of its own: the drive's module, lead angle, hand, pressure
/// angle and backlash; the worm's starts and length, the wheel's teeth,
/// face width and bore.
fn worm_gear_def(d: &DriveDef, kind: &str) -> Value {
    let worm = kind == "worm";
    let mut def = json!({"type": "gear", "kind": kind, "module": d.module,
                         "teeth": if worm { d.starts() } else { d.wheel_teeth() },
                         "face_width": if worm { d.worm_length() } else { d.face_width },
                         "lead_angle": d.lead_angle(), "operation": "new_component"});
    if let Some(angle) = d.pressure_angle {
        def["pressure_angle"] = json!(angle);
    }
    if d.left_handed {
        def["left_handed"] = json!(true);
    }
    if let Some(backlash) = d.backlash {
        def["backlash"] = json!(backlash);
    }
    put_bore(&mut def, if worm { d.worm_bore } else { d.bore });
    def
}

/// A crown drive's crown gear (`crown`, mitcad#2607) made as a component of
/// its own: the drive's module, pressure angle and backlash, its teeth and
/// its pinion's, its teeth's length along the radius (the face width), its
/// rim and bore (mitcad#2932).
fn crown_gear_def(d: &DriveDef) -> Value {
    let mut def = json!({"type": "gear", "kind": "crown", "module": d.module,
                         "teeth": d.crown_teeth.unwrap_or(0.0),
                         "mate_teeth": d.pinion_teeth.unwrap_or(0.0),
                         "face_width": d.face_width, "rim": d.rim(),
                         "operation": "new_component"});
    if let Some(angle) = d.pressure_angle {
        def["pressure_angle"] = json!(angle);
    }
    if let Some(backlash) = d.backlash {
        def["backlash"] = json!(backlash);
    }
    put_bore(&mut def, d.crown_bore);
    def
}

/// A crown drive's pinion: a straight spur gear of the drive's tooth
/// values, a module longer than the crown gear's teeth at each end, with
/// the drive's bore (mitcad#2932).
fn crown_pinion_def(d: &DriveDef) -> Value {
    let mut def = gear_def(d, "spur", d.pinion_teeth.unwrap_or(0.0), false);
    def["face_width"] = json!(d.crown_pinion_width());
    put_bore(&mut def, d.bore);
    def
}

/// Where a crown drive's crown gear's teeth lie along its radius.
fn crown_limits(d: &DriveDef) -> Result<crown::Limits, String> {
    let mut def = crown_gear_def(d);
    def["plane"] = json!("xy");
    gear_values(&def)?.crown().limits()
}

fn put_bore(def: &mut Value, bore: Option<f64>) {
    if let Some(diameter) = bore {
        def["bore"] = json!({"type": "plain", "diameter": diameter});
    }
}

/// A gear's values as its feature takes them (numbers only), so that its
/// own checks can refuse a drive before anything is made.
fn gear_values(def: &Value) -> Result<GearDef<f64>, String> {
    let mut fields = def.clone();
    if let Some(object) = fields.as_object_mut() {
        object.remove("type");
    }
    let gear: GearDef<ValueInput> =
        serde_json::from_value(fields).map_err(|e| format!("the gear: {e}"))?;
    gear.map_params(&mut |slot, value| match value {
        ValueInput::Number(n) => Ok(*n),
        ValueInput::Name(_) => Err(format!("the gear's {slot} is no number")),
    })
}

/// The gear coupling of two meshing gears' turns by their teeth.
fn mesh(ra: f64, rb: f64, internal: bool) -> Value {
    json!({"type": "gear", "ra": ra, "rb": rb, "internal": internal})
}

/// A member of the drive: the feature that made its body, its component
/// and its occurrence in the drive's component.
#[derive(Debug, Clone)]
struct Member {
    name: String,
    feature: FeatureUid,
    component: ComponentUid,
    occurrence: OccurrenceUid,
}

/// A shaft the housing holds (mitcad#2827): a bore along its axis through
/// the point, through both walls it meets, or only the one ahead of the
/// point along the axis.
#[derive(Debug, Clone)]
struct Shaft {
    point: [f64; 3],
    axis: [f64; 3],
    diameter: f64,
    through: bool,
}

/// An axis-aligned box in the drive's coordinates: its least and its
/// greatest corner.
type Room = ([f64; 3], [f64; 3]);

/// The box round boxes (infinite without any).
fn bounds(rooms: impl Iterator<Item = Room> + Clone) -> Room {
    let low = std::array::from_fn(|i| rooms.clone().map(|r| r.0[i]).fold(f64::INFINITY, f64::min));
    let high = std::array::from_fn(|i| {
        rooms
            .clone()
            .map(|r| r.1[i])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    (low, high)
}

/// What a drive made, in timeline order.
#[derive(Default)]
struct Made {
    /// The first gear and its definition as added.
    lead: Option<(FeatureUid, Value)>,
    features: Vec<FeatureUid>,
    /// Each feature's role, as `features` (mitcad#2827).
    roles: Vec<String>,
    members: Vec<Member>,
    joints: Vec<(String, FeatureUid)>,
    links: Vec<(String, FeatureUid)>,
    /// The joint to drive: the input's.
    input: Option<FeatureUid>,
    contact_set: Option<String>,
    /// The housing's member, inside, outside and bores (mitcad#2827).
    housing: Option<Value>,
}

struct Builder<'a, K: Kernel> {
    doc: &'a mut Document<K>,
    /// The drive's component.
    frame: ComponentUid,
    made: Made,
    /// An edit in place (mitcad#2827): the features the drive made before,
    /// by role, not yet taken again.
    old: BTreeMap<String, FeatureUid>,
    /// The shafts the housing holds and the room the members take.
    shafts: Vec<Shaft>,
    room: Vec<Room>,
    /// An edit in place (mitcad#2932): where the drive was driven to.
    driven: Driven,
}

impl<K: Kernel> Builder<'_, K> {
    /// The feature the drive made before in the role `role`, of the type
    /// `kind` in `component`, taken for the edit; none when there is no
    /// such feature.
    fn reuse(&mut self, role: &str, kind: &str, component: ComponentUid) -> Option<FeatureUid> {
        let uid = *self.old.get(role)?;
        let entry = self.doc.feature(uid)?;
        if entry.def.type_name() != kind || entry.component != component {
            return None;
        }
        self.old.remove(role);
        Some(uid)
    }

    /// A feature made again from `def`, keeping its id.
    fn edit(&mut self, uid: FeatureUid, def: Value) -> Result<(), ApiError> {
        self.doc
            .run_command(json!({"cmd": "edit_feature", "uid": uid.to_string(), "def": def}))?;
        Ok(())
    }

    fn made_feature(&mut self, uid: FeatureUid, role: &str) {
        self.made.features.push(uid);
        self.made.roles.push(role.to_owned());
    }

    /// Adds a feature to `component` (edits the one of its role in an edit
    /// in place); refused when it fails. Whether it was kept.
    fn add_step(
        &mut self,
        def: Value,
        name: &str,
        component: ComponentUid,
    ) -> Result<(FeatureUid, bool), ApiError> {
        let kind = def["type"].as_str().unwrap_or_default().to_owned();
        let (uid, kept) = match self.reuse(name, &kind, component) {
            Some(uid) => {
                self.edit(uid, def)?;
                (uid, true)
            }
            None => {
                let added = self
                    .doc
                    .run_command(json!({"cmd": "add_feature", "def": def,
                                                        "name": name,
                                                        "component": component.to_string()}))?;
                (uid_of(&added["uid"])?, false)
            }
        };
        self.made_feature(uid, name);
        ensure_ok(self.doc, uid)?;
        Ok((uid, kept))
    }

    fn add(
        &mut self,
        def: Value,
        name: &str,
        component: ComponentUid,
    ) -> Result<FeatureUid, ApiError> {
        Ok(self.add_step(def, name, component)?.0)
    }

    /// Adds a member made as a component of its own (a gear or the
    /// carrier) and names its component; the first gear leads.
    fn member(&mut self, def: Value, name: &str) -> Result<Member, ApiError> {
        let lead = self.made.lead.is_none() && def["type"] == "gear";
        let frame = self.frame;
        let (feature, kept) = self.add_step(def.clone(), name, frame)?;
        if lead {
            self.made.lead = Some((feature, def));
        }
        let component = self
            .doc
            .assembly()
            .created_by(feature)
            .ok_or_else(|| ApiError(format!("{name} was made in no component of its own")))?;
        let member = self.placed(feature, component, name, kept)?;
        self.made.members.push(member.clone());
        Ok(member)
    }

    /// A member's component placed in the drive's, named `name` (one kept
    /// by an edit keeps its name).
    fn placed(
        &mut self,
        feature: FeatureUid,
        component: ComponentUid,
        name: &str,
        kept: bool,
    ) -> Result<Member, ApiError> {
        let occurrence = self
            .doc
            .assembly()
            .occurrences_of(component)
            .find(|o| o.parent == self.frame)
            .map(|o| o.uid)
            .ok_or_else(|| {
                ApiError("the drive's component takes no components of its own".to_owned())
            })?;
        let current = self
            .doc
            .assembly()
            .component(component)
            .map(|c| c.name.clone());
        let name = match current {
            Some(current) if kept => current,
            _ => {
                let name = free_name(self.doc, name);
                self.doc.run_command(json!({"cmd": "rename_component",
                                            "component": component.to_string(), "name": name}))?;
                name
            }
        };
        Ok(Member {
            name,
            feature,
            component,
            occurrence,
        })
    }

    /// A joint of `a` on `b` (the drive's own geometry without it), both
    /// origins the plane `origin`; a slider slides along its x axis.
    fn joint(
        &mut self,
        name: &str,
        kind: &str,
        a: &Member,
        b: Option<&Member>,
        origin: Value,
    ) -> Result<FeatureUid, ApiError> {
        let frame = self.frame;
        let uid = match self.reuse(name, "joint", frame) {
            Some(uid) => {
                let mut def = json!({"type": "joint", "kind": kind,
                                     "a": {"occurrence": a.occurrence.to_string(),
                                           "geometry": origin.clone()},
                                     "b": {"geometry": origin}});
                if let Some(b) = b {
                    def["b"]["occurrence"] = json!(b.occurrence.to_string());
                }
                if kind == "slider" {
                    def["slide_axis"] = json!("x");
                }
                self.drop_links_of(uid, kind)?;
                self.edit(uid, def)?;
                uid
            }
            None => {
                let mut side_b = json!({"geometry": origin.clone()});
                if let Some(b) = b {
                    side_b["occurrence"] = json!(b.occurrence.to_string());
                }
                let mut command = json!({"cmd": "add_joint", "kind": kind,
                                         "a": {"occurrence": a.occurrence.to_string(),
                                               "geometry": origin},
                                         "b": side_b, "name": name,
                                         "component": frame.to_string()});
                if kind == "slider" {
                    command["slide_axis"] = json!("x");
                }
                let added = self.doc.run_command(command)?;
                uid_of(&added["uid"])?
            }
        };
        self.made_feature(uid, name);
        ensure_ok(self.doc, uid)?;
        self.made.joints.push((name.to_owned(), uid));
        Ok(uid)
    }

    /// An edit in place (mitcad#2932): before the drive's joint `joint`
    /// becomes one of `kind`, the links the drive made before and has not
    /// taken again that move a motion `kind` does not have are deleted (a
    /// planetary set's sun held still now: its link to the carrier),
    /// as `drop_unused` would delete them later; the joint's edit is
    /// refused while they use that motion.
    fn drop_links_of(&mut self, joint: FeatureUid, kind: &str) -> Result<(), ApiError> {
        let free: &[Motion] = match kind {
            "revolute" => &[Motion::Rz],
            "slider" => &[Motion::Tx],
            _ => &[],
        };
        let moved = |m: &mitcad_model::features::LinkedMotion| {
            m.joint == joint && !free.contains(&m.motion)
        };
        let stale: Vec<(String, FeatureUid)> = self
            .old
            .iter()
            .filter(|(_, uid)| {
                matches!(
                    self.doc.feature(**uid).map(|entry| &entry.def),
                    Some(FeatureDef::MotionLink(link)) if moved(&link.a) || moved(&link.b)
                )
            })
            .map(|(role, uid)| (role.clone(), *uid))
            .collect();
        for (role, uid) in stale {
            self.doc
                .run_command(json!({"cmd": "delete_feature", "uid": uid.to_string()}))
                .map_err(|e| {
                    ApiError(format!(
                        "the changed drive leaves out a part that other features use: {}",
                        e.0
                    ))
                })?;
            self.old.remove(&role);
        }
        Ok(())
    }

    /// A motion link: joint `b`'s motion follows joint `a`'s turn.
    fn link(
        &mut self,
        name: &str,
        a: FeatureUid,
        b: FeatureUid,
        b_motion: &str,
        coupling: Value,
        reverse: bool,
    ) -> Result<FeatureUid, ApiError> {
        let frame = self.frame;
        let uid = match self.reuse(name, "motion_link", frame) {
            Some(uid) => {
                let mut def = json!({"type": "motion_link",
                                     "a": {"joint": a.to_string(), "motion": "rz"},
                                     "b": {"joint": b.to_string(), "motion": b_motion},
                                     "coupling": coupling});
                if reverse {
                    def["reverse"] = json!(true);
                }
                self.edit(uid, def)?;
                uid
            }
            None => {
                // The members are made in mesh at their joints' rest: no
                // offset, also when an edit adds the link while another
                // joint is driven (mitcad#2932).
                let mut command = json!({"cmd": "add_motion_link",
                                         "a": {"joint": a.to_string(), "motion": "rz"},
                                         "b": {"joint": b.to_string(), "motion": b_motion},
                                         "coupling": coupling, "name": name,
                                         "as_built": false,
                                         "component": frame.to_string()});
                if reverse {
                    command["reverse"] = json!(true);
                }
                let added = self.doc.run_command(command)?;
                uid_of(&added["uid"])?
            }
        };
        self.made_feature(uid, name);
        ensure_ok(self.doc, uid)?;
        self.made.links.push((name.to_owned(), uid));
        Ok(uid)
    }

    /// The room a member takes: a cylinder from `origin` along the unit
    /// `axis` by `length`, of `radius`.
    fn room_cylinder(&mut self, origin: [f64; 3], axis: [f64; 3], length: f64, radius: f64) {
        let end = add_scaled(origin, axis, length);
        let across = |i: usize| radius * (1.0 - axis[i] * axis[i]).max(0.0).sqrt();
        let low = std::array::from_fn(|i| origin[i].min(end[i]) - across(i));
        let high = std::array::from_fn(|i| origin[i].max(end[i]) + across(i));
        self.room.push((low, high));
    }

    /// The room of points.
    fn room_points(&mut self, points: &[[f64; 3]]) {
        self.room.push(bounds(points.iter().map(|p| (*p, *p))));
    }

    fn shaft(&mut self, point: [f64; 3], axis: [f64; 3], diameter: f64, through: bool) {
        self.shafts.push(Shaft {
            point,
            axis,
            diameter,
            through,
        });
    }

    /// The contact set of the drive's members.
    fn contact_set(&mut self) -> Result<(), ApiError> {
        let paths: Vec<String> = self
            .made
            .members
            .iter()
            .map(|m| root_path(self.doc, m.occurrence))
            .collect();
        let added = self
            .doc
            .run_command(json!({"cmd": "add_contact_set", "occurrences": paths}))?;
        self.made.contact_set = added["name"].as_str().map(str::to_owned);
        Ok(())
    }

    /// An edit in place: deletes what the drive made before and does not
    /// make now, the latest first.
    fn drop_unused(&mut self) -> Result<(), ApiError> {
        let left: BTreeSet<FeatureUid> = self.old.values().copied().collect();
        let order: Vec<FeatureUid> = self
            .doc
            .features()
            .filter(|entry| left.contains(&entry.uid))
            .map(|entry| entry.uid)
            .collect();
        for uid in order.into_iter().rev() {
            if self.doc.feature(uid).is_none() {
                continue;
            }
            self.doc
                .run_command(json!({"cmd": "delete_feature", "uid": uid.to_string()}))
                .map_err(|e| {
                    ApiError(format!(
                        "the changed drive leaves out a part that other features use: {}",
                        e.0
                    ))
                })?;
        }
        self.old.clear();
        Ok(())
    }

    /// An edit in place (mitcad#2932): each joint the drive keeps (by its
    /// role) is driven again to the values it was driven to, for the
    /// motions it still has, and the joints linked to it follow by the new
    /// ratios. When no driven value fits a kept joint (the driven member is
    /// gone, or held still now), the drive's output is driven back to where
    /// it was and the input to where that puts it: its value scaled by the
    /// new ratio.
    fn restore(&mut self, d: &DriveDef) -> Result<(), ApiError> {
        let driven = std::mem::take(&mut self.driven);
        if driven.values.is_empty() {
            return Ok(());
        }
        let mut kept = false;
        for (role, uid) in self.made.joints.clone() {
            let free = free_motions(self.doc, uid);
            let values: serde_json::Map<String, Value> = driven
                .values
                .iter()
                .filter(|(r, motion, _)| *r == role && free.contains(motion))
                .map(|(_, motion, value)| (motion_key(*motion), value.clone()))
                .collect();
            if !values.is_empty() {
                self.drive(uid, values)?;
                kept = true;
            }
        }
        if kept {
            return Ok(());
        }
        let (role, motion) = d.output();
        let output = self
            .made
            .joints
            .iter()
            .find(|(name, _)| *name == role)
            .map(|(_, uid)| *uid);
        let (Some((was, value)), Some(output), Some(input)) =
            (driven.output, output, self.made.input)
        else {
            return Ok(());
        };
        if was != motion || !free_motions(self.doc, output).contains(&motion) {
            return Ok(());
        }
        self.drive(
            output,
            serde_json::Map::from_iter([(motion_key(motion), json!(value))]),
        )?;
        if input != output
            && let Some(turn) = free_motions(self.doc, input).first().copied()
        {
            let at = self.doc.joint_value(input, turn);
            self.drive(
                input,
                serde_json::Map::from_iter([(motion_key(turn), json!(at))]),
            )?;
        }
        Ok(())
    }

    /// Drives a joint of the drive to `values` (`drive_joint`).
    fn drive(
        &mut self,
        joint: FeatureUid,
        values: serde_json::Map<String, Value>,
    ) -> Result<(), ApiError> {
        self.doc.run_command(
            json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": values}),
        )?;
        ensure_ok(self.doc, joint)
    }

    /// Keeps the definition, what was made and the role of each with the
    /// first gear.
    fn record(&mut self, d: &DriveDef) -> Result<(), ApiError> {
        let (lead, mut def) = self
            .made
            .lead
            .clone()
            .ok_or_else(|| ApiError("the drive made no gear".to_owned()))?;
        def["drive"] = json!({"def": d, "made": self.made.features, "roles": self.made.roles,
                              "contact_set": self.made.contact_set});
        self.doc
            .run_command(json!({"cmd": "edit_feature", "uid": lead.to_string(), "def": def}))?;
        ensure_ok(self.doc, lead)
    }

    fn result(&self, d: &DriveDef) -> Value {
        let named = |list: &[(String, FeatureUid)]| -> Vec<Value> {
            list.iter()
                .map(|(name, uid)| json!({"name": name, "uid": uid.to_string()}))
                .collect()
        };
        json!({
            "component": self.frame.to_string(),
            "feature": self.made.lead.as_ref().map(|(uid, _)| uid.to_string()),
            "members": self.made.members.iter().map(|m| json!({
                "name": m.name, "component": m.component.to_string(),
                "occurrence": m.occurrence.to_string(), "feature": m.feature.to_string(),
            })).collect::<Vec<_>>(),
            "joints": named(&self.made.joints),
            "links": named(&self.made.links),
            "input": self.made.input.map(|uid| uid.to_string()),
            "contact_set": self.made.contact_set,
            "housing": self.made.housing,
            "made": self.made.features,
            "values": values(d),
        })
    }
}

/// Makes the drive's members, joints, links and housing in its component
/// `frame`; with `old` (an edit in place) the features of those roles are
/// edited instead of added, and the rest of them deleted, and the joints
/// are driven again where `driven` says (mitcad#2932).
fn build<K: Kernel>(
    doc: &mut Document<K>,
    frame: ComponentUid,
    d: &DriveDef,
    old: BTreeMap<String, FeatureUid>,
    driven: Driven,
) -> Result<Value, ApiError> {
    let mut b = Builder {
        doc,
        frame,
        made: Made::default(),
        old,
        shafts: Vec::new(),
        room: Vec::new(),
        driven,
    };
    match d.kind {
        DriveKind::Planetary => planetary(&mut b, d)?,
        DriveKind::GearTrain if d.compound => compound_train(&mut b, d)?,
        DriveKind::GearTrain => simple_train(&mut b, d)?,
        DriveKind::RackPinion => rack_pinion(&mut b, d)?,
        DriveKind::BevelPair => bevel_pair(&mut b, d)?,
        DriveKind::WormDrive => worm_drive(&mut b, d)?,
        DriveKind::CrownDrive => crown_drive(&mut b, d)?,
    }
    if d.housing {
        housing(&mut b, d)?;
    }
    b.drop_unused()?;
    // Driven again before the contact set is made: the values are set as
    // they were, not swept towards and stopped at a contact.
    b.restore(d)?;
    if d.contact_set {
        b.contact_set()?;
    }
    b.record(d)?;
    Ok(b.result(d))
}

/// A planetary set: the sun at the drive's origin, the planets evenly
/// round it (planet k at k turns / n from the x axis) meshing with it, the
/// carrier a disc below the gears (with pins in the planets' bores when
/// they have bores), the ring meshing with the first planet. The fixed
/// member's joint is rigid; the links follow the carrier (the sun with
/// the carrier fixed):
///
/// - ring fixed: sun = (1 + zr/zs) carrier, planet = -(zr/zp) carrier;
/// - sun fixed: ring = (1 + zs/zr) carrier, planet = (zs/zp) carrier;
/// - carrier fixed: planet = -(zs/zp) sun, ring = (zp/zr) planet 1;
///
/// the planets' turns on the carrier. A housing holds the shaft of the
/// sun and the carrier.
fn planetary<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let (zs, zp) = (d.sun_teeth.unwrap_or(0.0), d.planet_teeth.unwrap_or(0.0));
    let n = d.planets.unwrap_or(1.0) as usize;
    let zr = zs + 2.0 * zp;
    let fixed = d.fixed.unwrap_or_default();
    let kind = d.external_kind();
    // Sun and planets of opposite hands, planets and ring of the same.
    let mut sun = gear_def(d, kind, zs, false);
    sun["plane"] = json!("xy");
    put_bore(&mut sun, d.sun_bore);
    let sun = b.member(sun, "Sun")?;
    let mut planets = Vec::with_capacity(n);
    for k in 0..n {
        let mut planet = gear_def(d, kind, zp, true);
        planet["mesh_with"] = json!({"gear": sun.feature.to_string(),
                                     "angle": TAU * k as f64 / n as f64});
        put_bore(&mut planet, d.planet_bore);
        planets.push(b.member(planet, &format!("Planet {}", k + 1))?);
    }
    let centre = gear_frame(b.doc, sun.feature)?;
    let planet_frames = planets
        .iter()
        .map(|p| gear_frame(b.doc, p.feature))
        .collect::<Result<Vec<_>, _>>()?;
    let distance = norm(sub(planet_frames[0].origin, centre.origin));
    // The carrier below the gears, reaching past the planets' axes.
    let gap = d.carrier_gap();
    let base = add_scaled(centre.origin, centre.z, -gap);
    let carrier_plane = plane(base, centre.z, centre.x);
    let reach = distance + d.root_diameter(zp) / 4.0;
    let carrier = b.member(
        json!({"type": "cylinder", "plane": carrier_plane, "center": [0.0, 0.0],
               "diameter": 2.0 * reach, "height": -d.carrier_thickness(),
               "operation": "new_component"}),
        "Carrier",
    )?;
    if let Some(bore) = d.planet_bore {
        let body = format!("{}.b0", carrier.feature);
        for (k, f) in planet_frames.iter().enumerate() {
            let r = sub(f.origin, base);
            let center = [dot(r, centre.x), dot(r, centre.y())];
            b.add(
                json!({"type": "cylinder", "plane": carrier_plane, "center": center,
                       "diameter": bore, "height": gap + d.face_width,
                       "operation": "join", "participants": [body]}),
                &format!("Pin {}", k + 1),
                carrier.component,
            )?;
        }
    }
    let mut ring = gear_def(d, "ring", zr, true);
    ring["rim"] = json!(d.rim());
    ring["mesh_with"] = json!({"gear": planets[0].feature.to_string(), "angle": PI});
    let ring = b.member(ring, "Ring")?;
    let ring_frame = gear_frame(b.doc, ring.feature)?;
    // The room the members take; the shaft of the sun and the carrier.
    let fw = d.face_width;
    b.room_cylinder(centre.origin, centre.z, fw, d.tip_diameter(zs) / 2.0);
    for f in &planet_frames {
        b.room_cylinder(f.origin, f.z, fw, d.tip_diameter(zp) / 2.0);
    }
    let thickness = d.carrier_thickness();
    b.room_cylinder(
        add_scaled(base, centre.z, -thickness),
        centre.z,
        thickness,
        reach,
    );
    b.room_cylinder(
        ring_frame.origin,
        ring_frame.z,
        fw,
        d.pitch_radius(zr) + 1.25 * d.module + d.rim(),
    );
    b.shaft(
        centre.origin,
        centre.z,
        d.sun_bore.unwrap_or(d.root_diameter(zs) / 3.0),
        true,
    );
    let turns = |member: Fixed| if member == fixed { "rigid" } else { "revolute" };
    let sun_joint = b.joint("Sun Joint", turns(Fixed::Sun), &sun, None, at(&centre))?;
    let carrier_joint = b.joint(
        "Carrier Joint",
        turns(Fixed::Carrier),
        &carrier,
        None,
        at(&centre),
    )?;
    let ring_joint = b.joint(
        "Ring Joint",
        turns(Fixed::Ring),
        &ring,
        None,
        at(&ring_frame),
    )?;
    let mut planet_joints = Vec::with_capacity(n);
    for (k, (planet, f)) in planets.iter().zip(&planet_frames).enumerate() {
        planet_joints.push(b.joint(
            &format!("Planet {} Joint", k + 1),
            "revolute",
            planet,
            Some(&carrier),
            at(f),
        )?);
    }
    match fixed {
        Fixed::Ring => {
            b.link(
                "Sun Link",
                carrier_joint,
                sun_joint,
                "rz",
                json!({"type": "ratio", "ratio": 1.0 + zr / zs}),
                false,
            )?;
            for (k, joint) in planet_joints.iter().enumerate() {
                // The ring turns back against the carrier.
                b.link(
                    &format!("Planet {} Mesh", k + 1),
                    carrier_joint,
                    *joint,
                    "rz",
                    mesh(zr, zp, true),
                    true,
                )?;
            }
            b.made.input = Some(sun_joint);
        }
        Fixed::Sun => {
            b.link(
                "Ring Link",
                carrier_joint,
                ring_joint,
                "rz",
                json!({"type": "ratio", "ratio": 1.0 + zs / zr}),
                false,
            )?;
            for (k, joint) in planet_joints.iter().enumerate() {
                // The sun turns back against the carrier.
                b.link(
                    &format!("Planet {} Mesh", k + 1),
                    carrier_joint,
                    *joint,
                    "rz",
                    mesh(zs, zp, false),
                    true,
                )?;
            }
            b.made.input = Some(ring_joint);
        }
        Fixed::Carrier => {
            for (k, joint) in planet_joints.iter().enumerate() {
                b.link(
                    &format!("Planet {} Mesh", k + 1),
                    sun_joint,
                    *joint,
                    "rz",
                    mesh(zs, zp, false),
                    false,
                )?;
            }
            b.link(
                "Ring Mesh",
                planet_joints[0],
                ring_joint,
                "rz",
                mesh(zp, zr, true),
                false,
            )?;
            b.made.input = Some(sun_joint);
        }
    }
    Ok(())
}

/// Gears in series in one plane along the x axis, each on a shaft of its
/// own, each meshing with the one before.
fn simple_train<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let teeth = d.teeth.clone().unwrap_or_default();
    let kind = d.external_kind();
    let mut gears: Vec<Member> = Vec::with_capacity(teeth.len());
    for (k, &z) in teeth.iter().enumerate() {
        let mut gear = gear_def(d, kind, z, k % 2 == 1);
        match gears.last() {
            None => gear["plane"] = json!("xy"),
            Some(before) => {
                gear["mesh_with"] = json!({"gear": before.feature.to_string(), "angle": 0.0});
            }
        }
        put_bore(&mut gear, d.bore);
        gears.push(b.member(gear, &format!("Gear {}", k + 1))?);
    }
    let mut joints = Vec::with_capacity(gears.len());
    for (k, gear) in gears.iter().enumerate() {
        let f = gear_frame(b.doc, gear.feature)?;
        b.room_cylinder(f.origin, f.z, d.face_width, d.tip_diameter(teeth[k]) / 2.0);
        b.shaft(
            f.origin,
            f.z,
            d.bore.unwrap_or(d.root_diameter(teeth[k]) / 3.0),
            true,
        );
        joints.push(b.joint(
            &format!("Shaft {} Joint", k + 1),
            "revolute",
            gear,
            None,
            at(&f),
        )?);
    }
    for (k, pair) in joints.windows(2).enumerate() {
        b.link(
            &format!("Mesh {}", k + 1),
            pair[0],
            pair[1],
            "rz",
            mesh(teeth[k], teeth[k + 1], false),
            false,
        )?;
    }
    b.made.input = joints.first().copied();
    Ok(())
}

/// Stages of a driving and a driven gear, stacked along the shafts: stage
/// s at s times (face width + gap) along z, its driving gear on the shaft
/// of the stage before's driven gear (joined to it rigidly), its driven
/// gear on the next shaft along the x axis.
fn compound_train<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let teeth = d.teeth.clone().unwrap_or_default();
    let kind = d.external_kind();
    let step = d.face_width + d.stage_gap();
    // The shaft the next stage's driving gear goes on: its joint, the
    // driven gear on it and where it is.
    let mut shaft: Option<(FeatureUid, Member, [f64; 3])> = None;
    let stages = teeth.len() / 2;
    for (s, pair) in teeth.chunks(2).enumerate() {
        let (z1, z2) = (pair[0], pair[1]);
        let height = s as f64 * step;
        let mut driver = gear_def(d, kind, z1, false);
        match &shaft {
            None => driver["plane"] = json!("xy"),
            Some((_, _, axis)) => {
                driver["plane"] = plane([0.0, 0.0, height], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
                driver["center"] = json!([axis[0], axis[1]]);
            }
        }
        put_bore(&mut driver, d.bore);
        let driver = b.member(driver, &format!("Gear {}", 2 * s + 1))?;
        let mut driven = gear_def(d, kind, z2, true);
        driven["mesh_with"] = json!({"gear": driver.feature.to_string(), "angle": 0.0});
        put_bore(&mut driven, d.bore);
        let driven = b.member(driven, &format!("Gear {}", 2 * s + 2))?;
        let driver_frame = gear_frame(b.doc, driver.feature)?;
        let driven_frame = gear_frame(b.doc, driven.feature)?;
        b.room_cylinder(
            driver_frame.origin,
            driver_frame.z,
            d.face_width,
            d.tip_diameter(z1) / 2.0,
        );
        b.room_cylinder(
            driven_frame.origin,
            driven_frame.z,
            d.face_width,
            d.tip_diameter(z2) / 2.0,
        );
        // A shaft for the first driving gear, and one for each driven gear
        // and the next stage's driving gear on it: the bore of the smaller.
        if shaft.is_none() {
            b.shaft(
                driver_frame.origin,
                driver_frame.z,
                d.bore.unwrap_or(d.root_diameter(z1) / 3.0),
                true,
            );
        }
        let next = if s + 1 < stages { teeth[2 * s + 2] } else { z2 };
        b.shaft(
            driven_frame.origin,
            driven_frame.z,
            d.bore.unwrap_or(d.root_diameter(z2.min(next)) / 3.0),
            true,
        );
        let driver_joint = match &shaft {
            None => {
                let joint = b.joint(
                    "Shaft 1 Joint",
                    "revolute",
                    &driver,
                    None,
                    at(&driver_frame),
                )?;
                b.made.input = Some(joint);
                joint
            }
            Some((joint, on, _)) => {
                b.joint(
                    &format!("Gear {} on Shaft {}", 2 * s + 1, s + 1),
                    "rigid",
                    &driver,
                    Some(on),
                    at(&driver_frame),
                )?;
                *joint
            }
        };
        let driven_joint = b.joint(
            &format!("Shaft {} Joint", s + 2),
            "revolute",
            &driven,
            None,
            at(&driven_frame),
        )?;
        b.link(
            &format!("Stage {} Mesh", s + 1),
            driver_joint,
            driven_joint,
            "rz",
            mesh(z1, z2, false),
            false,
        )?;
        shaft = Some((driven_joint, driven, driven_frame.origin));
    }
    Ok(())
}

/// The pinion about the drive's z axis (on the axis a placement picked),
/// the rack meshing with it below it (towards -y), along the x axis, its
/// teeth towards the pinion and centred on it. The rack slides along its
/// length by the pinion's pitch radius per radian.
fn rack_pinion<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let zp = d.pinion_teeth.unwrap_or(0.0);
    // A rack and its pinion of the same hand.
    let mut pinion = gear_def(d, d.external_kind(), zp, false);
    pinion["plane"] = json!("xy");
    put_bore(&mut pinion, d.bore);
    let pinion = b.member(pinion, "Pinion")?;
    let mut rack = gear_def(d, "rack", d.rack_teeth(), false);
    rack["height"] = json!(d.rack_height());
    rack["mesh_with"] = json!({"gear": pinion.feature.to_string(), "angle": -PI / 2.0});
    let rack = b.member(rack, "Rack")?;
    let rack_frame = gear_frame(b.doc, rack.feature)?;
    let pinion_frame = gear_frame(b.doc, pinion.feature)?;
    b.room_cylinder(
        pinion_frame.origin,
        pinion_frame.z,
        d.face_width,
        d.tip_diameter(zp) / 2.0,
    );
    // The rack from its start along its length (a module more each way),
    // from its back to its tips towards the pinion, across its face width.
    let length = d.rack_teeth() * PI * d.transverse();
    let mut corners = Vec::with_capacity(8);
    for along in [-d.module, length + d.module] {
        for up in [d.module - d.rack_height(), d.module] {
            for across in [0.0, d.face_width] {
                let p = add_scaled(rack_frame.origin, rack_frame.x, along);
                let p = add_scaled(p, rack_frame.y(), up);
                corners.push(add_scaled(p, rack_frame.z, across));
            }
        }
    }
    b.room_points(&corners);
    b.shaft(
        pinion_frame.origin,
        pinion_frame.z,
        d.bore.unwrap_or(d.root_diameter(zp) / 3.0),
        true,
    );
    let rack_joint = b.joint("Rack Joint", "slider", &rack, None, at(&rack_frame))?;
    let pinion_joint = b.joint("Pinion Joint", "revolute", &pinion, None, at(&pinion_frame))?;
    b.link(
        "Rack Mesh",
        pinion_joint,
        rack_joint,
        "tx",
        json!({"type": "rack_pinion", "radius": d.pitch_radius(zp)}),
        false,
    )?;
    b.made.input = Some(pinion_joint);
    Ok(())
}

/// A bevel gear on the drive's xy plane (its back on it, its apex along
/// z) and its mate, made by one gear feature (`pair`) and each moved into
/// a component of its own. Both joints' axes point towards the apex, so
/// that the mate turns back: mate = -(z1/z2) gear. A housing holds each
/// gear's shaft behind its back.
fn bevel_pair<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let teeth = d.teeth.clone().unwrap_or_default();
    let (z1, z2) = (teeth[0], teeth[1]);
    let mut def = json!({"type": "gear", "kind": "bevel", "plane": "xy", "module": d.module,
                         "teeth": z1, "mate_teeth": z2, "face_width": d.face_width,
                         "pair": true, "operation": "new_body"});
    if let Some(angle) = d.pressure_angle {
        def["pressure_angle"] = json!(angle);
    }
    if let Some(angle) = d.shaft_angle {
        def["shaft_angle"] = json!(angle);
    }
    if let Some(backlash) = d.backlash {
        def["backlash"] = json!(backlash);
    }
    let (apex, reach) = bevel_reach(&def)?;
    // The mate's apex above its own back and its reach: as the first
    // gear's with the teeth the other way round.
    let mut mate_def = def.clone();
    mate_def["teeth"] = json!(z2);
    mate_def["mate_teeth"] = json!(z1);
    let (mate_apex, mate_reach) = bevel_reach(&mate_def)?;
    let frame = b.frame;
    let feature = b.add(def.clone(), "Bevel Pair", frame)?;
    b.made.lead = Some((feature, def));
    // The two gears moved into components of their own; an edit keeps the
    // moves it made before.
    let roles = ["Bevel Gear 1", "Bevel Gear 2"];
    let before: Vec<FeatureUid> = roles
        .iter()
        .filter_map(|role| b.old.get(*role).copied())
        .filter(|uid| {
            matches!(
                b.doc.feature(*uid).map(|entry| &entry.def),
                Some(FeatureDef::ComponentFromBodies(_))
            )
        })
        .collect();
    let moves: Vec<(FeatureUid, ComponentUid, bool)> = if before.len() == roles.len() {
        for role in roles {
            b.old.remove(role);
        }
        before
            .iter()
            .map(|uid| {
                b.doc
                    .assembly()
                    .created_by(*uid)
                    .map(|component| (*uid, component, true))
                    .ok_or_else(|| ApiError("the bevel pair was not made as two gears".to_owned()))
            })
            .collect::<Result<_, _>>()?
    } else {
        let split = b.doc.run_command(json!({"cmd": "components_from_bodies",
            "bodies": [format!("{feature}.b0"), format!("{feature}.b1")]}))?;
        split["components"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|made| {
                Ok((
                    uid_of(&made["feature"])?,
                    uid_of(&made["component"])?,
                    false,
                ))
            })
            .collect::<Result<_, ApiError>>()?
    };
    let mut members = Vec::with_capacity(2);
    for ((moved, component, kept), role) in moves.into_iter().zip(roles) {
        b.made_feature(moved, role);
        let member = b.placed(moved, component, role, kept)?;
        b.made.members.push(member.clone());
        members.push(member);
    }
    let [first, second] = members.as_slice() else {
        return Err(ApiError(
            "the bevel pair was not made as two gears".to_owned(),
        ));
    };
    let gear = gear_frame(b.doc, feature)?;
    let shaft = d.shaft_angle();
    // The mate's axis from the apex towards its heel is x sin + -z cos;
    // its joint's axis points back towards the apex.
    let mate_axis = combine(gear.z, shaft.cos(), gear.x, -shaft.sin());
    let apex_point = add_scaled(gear.origin, gear.z, apex);
    // The room: each gear between its back and the apex, out past its
    // tips (and three modules past the pitch circle at least); each shaft
    // from the apex out through its gear's back.
    let outside = |z: f64, reach: f64| reach.max(d.module * z / 2.0 + 3.0 * d.module);
    b.room_cylinder(gear.origin, gear.z, apex, outside(z1, reach));
    let heel = mate_axis.map(|v| -v);
    b.room_cylinder(
        add_scaled(apex_point, heel, mate_apex),
        mate_axis,
        mate_apex,
        outside(z2, mate_reach),
    );
    let bore = |z: f64| (d.module * z - 2.5 * d.module) / 3.0;
    b.shaft(apex_point, gear.z.map(|v| -v), bore(z1), false);
    b.shaft(apex_point, heel, bore(z2), false);
    let first_joint = b.joint("Bevel Gear 1 Joint", "revolute", first, None, at(&gear))?;
    let second_joint = b.joint(
        "Bevel Gear 2 Joint",
        "revolute",
        second,
        None,
        plane(apex_point, mate_axis, gear.y()),
    )?;
    b.link(
        "Bevel Mesh",
        first_joint,
        second_joint,
        "rz",
        mesh(z1, z2, false),
        false,
    )?;
    b.made.input = Some(first_joint);
    Ok(())
}

/// The apex's height above a bevel gear's back, as the gear feature makes
/// it, and how far out from its axis its teeth reach there: the virtual
/// gear's tip circle on the back cone, carried along the cone from the apex
/// onto the section plane past the heel (the farthest any tooth reaches;
/// the blank trims the solid inside it).
fn bevel_reach(def: &Value) -> Result<(f64, f64), ApiError> {
    let gear = gear_values(def).map_err(|e| ApiError(format!("the bevel pair: {e}")))?;
    let (bevel, _, _) = gear.bevel();
    let section = bevel.section(0.0).map_err(ApiError)?;
    let (sin_d, cos_d) = bevel.pitch_angle.sin_cos();
    let mut virtual_tooth = bevel.tooth;
    virtual_tooth.teeth = bevel.tooth.teeth / cos_d;
    let back_apex = bevel.cone_distance() * cos_d + virtual_tooth.pitch_radius() * sin_d;
    let tip = virtual_tooth.tip_radius();
    let reach = tip * cos_d * section.apex / (back_apex - tip * sin_d);
    Ok((section.apex, reach))
}

/// A worm drive (mitcad#2827): the wheel on the drive's xy plane about
/// the z axis, the worm meshing with it below it (towards -y) at their
/// centre distance, its axis along x through the wheel's middle plane,
/// each on a revolute joint of its own shaft. The worm turns the wheel's
/// teeth per start times as far as the wheel: a right-handed worm turning
/// forward about its axis turns the wheel back about its own,
/// worm = -(z2/z1) wheel (a left-handed one the other way).
fn worm_drive<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let (z1, z2) = (d.starts(), d.wheel_teeth());
    let mut wheel = worm_gear_def(d, "worm_wheel");
    wheel["plane"] = json!("xy");
    let wheel = b.member(wheel, "Wheel")?;
    let mut worm = worm_gear_def(d, "worm");
    worm["mesh_with"] = json!({"gear": wheel.feature.to_string(), "angle": -PI / 2.0});
    let worm = b.member(worm, "Worm")?;
    let wheel_frame = gear_frame(b.doc, wheel.feature)?;
    let worm_frame = gear_frame(b.doc, worm.feature)?;
    // The room: the wheel out past its tips, the worm out past its
    // threads along its length; a shaft through each.
    let (r2, m) = (d.wheel_pitch_radius(), d.module);
    b.room_cylinder(wheel_frame.origin, wheel_frame.z, d.face_width, r2 + m);
    b.room_cylinder(
        worm_frame.origin,
        worm_frame.z,
        d.worm_length(),
        d.worm_tip_radius(),
    );
    b.shaft(
        wheel_frame.origin,
        wheel_frame.z,
        d.bore.unwrap_or((2.0 * r2 - 2.5 * m) / 3.0),
        true,
    );
    b.shaft(
        worm_frame.origin,
        worm_frame.z,
        d.worm_bore.unwrap_or(2.0 * d.worm_root_radius() / 3.0),
        true,
    );
    let wheel_joint = b.joint("Wheel Joint", "revolute", &wheel, None, at(&wheel_frame))?;
    let worm_joint = b.joint("Worm Joint", "revolute", &worm, None, at(&worm_frame))?;
    let hand = if d.left_handed { -1.0 } else { 1.0 };
    b.link(
        "Worm Mesh",
        wheel_joint,
        worm_joint,
        "rz",
        json!({"type": "ratio", "ratio": -hand * z2 / z1}),
        false,
    )?;
    b.made.input = Some(worm_joint);
    Ok(())
}

/// A crown drive (mitcad#2932): the crown gear on the drive's xy plane
/// about the z axis, its back on the plane and its teeth up, the spur
/// pinion meshing with it towards -y (`mesh_with`, angle -90 degrees): its
/// axis along the crown gear's radius at its pitch radius above the crown
/// gear's pitch plane, pointing out, its face centred on the crown gear's
/// teeth; each on a revolute joint of its own shaft. The pinion's pitch
/// circle rolls on the crown gear's pitch circle: the crown gear turning
/// forward about its axis turns the pinion forward about its own, by the
/// ratio of their teeth, pinion = (z2/z1) crown. A housing holds each shaft
/// on the side away from the other gear: the crown gear's behind its back,
/// the pinion's out along the radius.
fn crown_drive<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let (z1, z2) = (d.pinion_teeth.unwrap_or(0.0), d.crown_teeth.unwrap_or(0.0));
    let limits = crown_limits(d).map_err(ApiError)?;
    let mut crown = crown_gear_def(d);
    crown["plane"] = json!("xy");
    let crown = b.member(crown, "Crown")?;
    let mut pinion = crown_pinion_def(d);
    pinion["mesh_with"] = json!({"gear": crown.feature.to_string(), "angle": -PI / 2.0});
    let pinion = b.member(pinion, "Pinion")?;
    let crown_frame = gear_frame(b.doc, crown.feature)?;
    let pinion_frame = gear_frame(b.doc, pinion.feature)?;
    // The room: the crown gear from its back to its tips, a module round
    // its teeth's outer ends; the pinion along its face out to its tips.
    let m = d.module;
    b.room_cylinder(
        crown_frame.origin,
        crown_frame.z,
        d.crown_pitch_height() + m,
        limits.outer + m,
    );
    b.room_cylinder(
        pinion_frame.origin,
        pinion_frame.z,
        d.crown_pinion_width(),
        d.tip_diameter(z1) / 2.0,
    );
    b.shaft(
        crown_frame.origin,
        crown_frame.z.map(|v| -v),
        d.crown_bore.unwrap_or(2.0 * limits.inner / 3.0),
        false,
    );
    b.shaft(
        pinion_frame.origin,
        pinion_frame.z,
        d.bore.unwrap_or(d.root_diameter(z1) / 3.0),
        false,
    );
    let crown_joint = b.joint("Crown Joint", "revolute", &crown, None, at(&crown_frame))?;
    let pinion_joint = b.joint("Pinion Joint", "revolute", &pinion, None, at(&pinion_frame))?;
    b.link(
        "Crown Mesh",
        crown_joint,
        pinion_joint,
        "rz",
        json!({"type": "ratio", "ratio": z2 / z1}),
        false,
    )?;
    b.made.input = Some(pinion_joint);
    Ok(())
}

/// The housing (mitcad#2827): a closed box round the room every member
/// takes, the clearance inside it and the wall thickness outside, open at
/// both ends of a rack's travel, with a bore at each shaft; a component of
/// its own placed in the drive's, held by a rigid joint.
fn housing<K: Kernel>(b: &mut Builder<'_, K>, d: &DriveDef) -> Result<(), ApiError> {
    let (low, high) = bounds(b.room.iter().copied());
    if !low.iter().chain(&high).all(|v| v.is_finite()) {
        return Err(ApiError("the drive made no member to house".to_owned()));
    }
    let (clearance, wall) = (d.housing_clearance(), d.housing_wall());
    let inside: Room = (low.map(|v| v - clearance), high.map(|v| v + clearance));
    let outside: Room = (inside.0.map(|v| v - wall), inside.1.map(|v| v + wall));
    let size = |r: &Room| -> [f64; 3] { std::array::from_fn(|i| r.1[i] - r.0[i]) };
    let along = |r: &Room| {
        let s = size(r);
        json!({"plane": plane(r.0, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), "corner": [0.0, 0.0],
               "length": s[0], "width": s[1], "height": s[2]})
    };
    let mut def = along(&outside);
    def["type"] = json!("box");
    def["operation"] = json!("new_component");
    let frame = b.frame;
    let (feature, kept) = b.add_step(def, "Housing", frame)?;
    let component =
        b.doc.assembly().created_by(feature).ok_or_else(|| {
            ApiError("the housing was made in no component of its own".to_owned())
        })?;
    let member = b.placed(feature, component, "Housing", kept)?;
    let body = format!("{feature}.b0");
    // The inside, through the walls at both ends of a rack's travel.
    let mut hollow = inside;
    if d.kind == DriveKind::RackPinion {
        hollow.0[0] = outside.0[0] - wall;
        hollow.1[0] = outside.1[0] + wall;
    }
    let mut def = along(&hollow);
    def["type"] = json!("box");
    def["operation"] = json!("cut");
    def["participants"] = json!([body]);
    b.add(def, "Housing Inside", component)?;
    // A bore at each shaft, out through the wall ahead (both walls of a
    // shaft through).
    let reach = norm(size(&outside)) + wall;
    let mut bores = Vec::with_capacity(b.shafts.len());
    for (k, shaft) in b.shafts.clone().into_iter().enumerate() {
        let (start, height) = if shaft.through {
            (add_scaled(shaft.point, shaft.axis, -reach), 2.0 * reach)
        } else {
            (shaft.point, reach)
        };
        b.add(
            json!({"type": "cylinder", "plane": plane(start, shaft.axis, square_to(shaft.axis)),
                   "center": [0.0, 0.0], "diameter": shaft.diameter, "height": height,
                   "operation": "cut", "participants": [body]}),
            &format!("Housing Bore {}", k + 1),
            component,
        )?;
        bores.push(json!({"point": shaft.point, "axis": shaft.axis,
                          "diameter": shaft.diameter, "through": shaft.through}));
    }
    b.joint(
        "Housing Joint",
        "rigid",
        &member,
        None,
        plane([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    )?;
    b.made.housing = Some(json!({
        "name": member.name, "component": member.component.to_string(),
        "occurrence": member.occurrence.to_string(), "feature": feature.to_string(),
        "inside": {"min": inside.0, "max": inside.1},
        "outside": {"min": outside.0, "max": outside.1},
        "bores": bores,
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(value: Value) -> DriveDef {
        serde_json::from_value(value).expect("a drive")
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-9
    }

    #[test]
    fn a_planetary_sets_its_ring_and_shows_its_ratios() {
        let v = values(&def(
            json!({"type": "planetary", "module": 1, "face_width": 8,
                                   "sun_teeth": 18, "planet_teeth": 30, "planets": 3}),
        ));
        assert!(v.get("error").is_none(), "{v}");
        assert_eq!(v["ring_teeth"], json!(78.0));
        assert!(near(v["centre_distance"].as_f64().unwrap(), 24.0));
        assert!(near(
            v["ratios"]["ring_fixed"].as_f64().unwrap(),
            1.0 + 78.0 / 18.0
        ));
        assert!(near(
            v["ratios"]["sun_fixed"].as_f64().unwrap(),
            1.0 + 18.0 / 78.0
        ));
        assert!(near(
            v["ratios"]["carrier_fixed"].as_f64().unwrap(),
            -78.0 / 18.0
        ));
        assert_eq!(v["input"], json!("sun"));
        assert_eq!(v["output"], json!("carrier"));
        assert!(near(v["ratio"].as_f64().unwrap(), 1.0 + 78.0 / 18.0));
    }

    #[test]
    fn a_planetary_that_cannot_be_assembled_is_refused_in_words() {
        let base = json!({"type": "planetary", "module": 1, "face_width": 8,
                          "sun_teeth": 18, "planet_teeth": 30, "planets": 3});
        let with = |key: &str, value: Value| {
            let mut v = base.clone();
            v[key] = value;
            values(&def(v))["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        // 19 + 79 = 98 does not divide by 3.
        assert!(with("sun_teeth", json!(19)).contains("cannot be spaced evenly"));
        // Six planets of 30 teeth round a sun of 18 overlap.
        assert!(with("planets", json!(6)).contains("touch each other"));
        assert!(with("sun_bore", json!(16)).contains("sun's bore reaches"));
        assert!(with("planet_bore", json!(28)).contains("planets' bore reaches"));
        assert!(with("planets", json!(2.5)).contains("whole number"));
        assert!(with("teeth", json!([20, 30])).contains("takes no teeth"));
    }

    #[test]
    fn a_gear_train_gives_its_total_ratio() {
        let simple = values(&def(
            json!({"type": "gear_train", "module": 2, "face_width": 10,
                                        "teeth": [20, 40, 30]}),
        ));
        // Two meshes: the last gear turns as the first, 30 / 20 slower.
        assert!(near(simple["ratio"].as_f64().unwrap(), 1.5), "{simple}");
        assert_eq!(simple["shafts"], json!(3));
        let compound = values(&def(
            json!({"type": "gear_train", "module": 2, "face_width": 10,
                                          "teeth": [20, 40, 15, 45], "compound": true}),
        ));
        assert!(near(compound["ratio"].as_f64().unwrap(), 6.0), "{compound}");
        assert_eq!(compound["centre_distances"], json!([60.0, 60.0]));
        let odd = values(&def(
            json!({"type": "gear_train", "module": 2, "face_width": 10,
                                     "teeth": [20, 40, 15], "compound": true}),
        ));
        assert!(odd["error"].as_str().unwrap().contains("come in pairs"));
    }

    #[test]
    fn a_rack_and_a_bevel_pair_give_their_values() {
        let rack = values(&def(
            json!({"type": "rack_pinion", "module": 2, "face_width": 10,
                                      "pinion_teeth": 20}),
        ));
        assert!(
            near(rack["travel_per_turn"].as_f64().unwrap(), TAU * 20.0),
            "{rack}"
        );
        assert_eq!(rack["rack_teeth"], json!(20.0));
        let bevel = values(&def(
            json!({"type": "bevel_pair", "module": 2, "face_width": 8,
                                       "teeth": [20, 20]}),
        ));
        let angles = bevel["pitch_angles"].as_array().unwrap();
        assert!(near(angles[0].as_f64().unwrap(), PI / 4.0), "{bevel}");
        assert!(near(bevel["ratio"].as_f64().unwrap(), 1.0));
        let helical = values(&def(
            json!({"type": "bevel_pair", "module": 2, "face_width": 8,
                                         "teeth": [20, 20], "helix_angle": 0.3}),
        ));
        assert!(
            helical["error"]
                .as_str()
                .unwrap()
                .contains("straight teeth")
        );
    }

    #[test]
    fn a_worm_drive_gives_its_ratio_and_centre_distance() {
        // One start, 30 teeth, module 2, the lead angle of a diameter
        // factor of 10: the worm's pitch diameter 20, the wheel's 60.
        let worm = values(&def(
            json!({"type": "worm_drive", "module": 2, "face_width": 10,
                                      "wheel_teeth": 30}),
        ));
        assert!(worm.get("error").is_none(), "{worm}");
        assert!(near(worm["ratio"].as_f64().unwrap(), 30.0), "{worm}");
        assert!(
            near(worm["centre_distance"].as_f64().unwrap(), 40.0),
            "{worm}"
        );
        assert!(near(worm["lead_angle"].as_f64().unwrap(), 0.1f64.atan()));
        assert!(near(
            worm["worm_length"].as_f64().unwrap(),
            (11.0 + 1.8) * 2.0
        ));
        let with = |key: &str, value: Value| {
            let mut v = json!({"type": "worm_drive", "module": 2, "face_width": 10,
                               "wheel_teeth": 30});
            v[key] = value;
            values(&def(v))["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        assert!(with("starts", json!(9)).contains("from 1 to 8"));
        assert!(with("wheel_teeth", json!(30.5)).contains("whole number"));
        assert!(with("lead_angle", json!(0.9)).contains("between 1 and 45"));
        assert!(with("face_width", json!(30)).contains("outside diameter"));
        assert!(with("helix_angle", json!(0.2)).contains("no helix angle"));
        assert!(with("teeth", json!([20, 30])).contains("takes no teeth"));
        assert!(with("housing_wall", json!(4)).contains("has no housing"));
    }

    #[test]
    fn a_crown_drive_gives_its_ratio_and_where_its_pinion_lies() {
        // A pinion of 20 teeth on a crown gear of 40, module 2, its teeth
        // 4 mm along the radius on the default rim of 6: the pinion's axis
        // 6 + 2.5 + 20 above the crown gear's back, the pinion 8 mm long.
        let crown = values(&def(
            json!({"type": "crown_drive", "module": 2, "face_width": 4,
                   "pinion_teeth": 20, "crown_teeth": 40}),
        ));
        assert!(crown.get("error").is_none(), "{crown}");
        assert!(near(crown["ratio"].as_f64().unwrap(), 2.0), "{crown}");
        assert_eq!(
            crown["pitch_diameters"],
            json!({"pinion": 40.0, "crown": 80.0})
        );
        assert!(near(crown["pinion_axis_height"].as_f64().unwrap(), 28.5));
        assert!(near(crown["pinion_face_width"].as_f64().unwrap(), 8.0));
        let (inside, outside) = (
            crown["crown_inside_diameter"].as_f64().unwrap(),
            crown["crown_outside_diameter"].as_f64().unwrap(),
        );
        assert!(near(outside - inside, 8.0), "{crown}");
        assert!(crown["max_face_width"].as_f64().unwrap() > 4.0, "{crown}");
        let with = |key: &str, value: Value| {
            let mut v = json!({"type": "crown_drive", "module": 2, "face_width": 4,
                               "pinion_teeth": 20, "crown_teeth": 40});
            v[key] = value;
            values(&def(v))["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        assert!(with("crown_teeth", json!(20)).contains("more teeth than its pinion"));
        assert!(with("crown_teeth", json!(40.5)).contains("whole number"));
        assert!(with("pinion_teeth", json!(4)).contains("at least 5"));
        assert!(with("helix_angle", json!(0.2)).contains("straight teeth"));
        assert!(with("face_width", json!(20)).contains("make the face width at most"));
        assert!(with("rim", json!(0)).contains("rim must be greater than zero"));
        assert!(with("crown_bore", json!(80)).contains("the bore reaches the teeth"));
        assert!(with("starts", json!(2)).contains("takes no starts"));
        // Where each drive's output is.
        let output = |v: Value| def(v).output();
        assert_eq!(
            output(json!({"type": "crown_drive", "module": 2, "face_width": 4,
                          "pinion_teeth": 20, "crown_teeth": 40})),
            ("Crown Joint".to_owned(), Motion::Rz)
        );
        assert_eq!(
            output(json!({"type": "gear_train", "module": 2, "face_width": 10,
                          "teeth": [20, 40, 15, 45], "compound": true})),
            ("Shaft 3 Joint".to_owned(), Motion::Rz)
        );
        assert_eq!(
            output(json!({"type": "planetary", "module": 1, "face_width": 8,
                          "sun_teeth": 18, "planet_teeth": 30, "planets": 3,
                          "fixed": "carrier"})),
            ("Ring Joint".to_owned(), Motion::Rz)
        );
        assert_eq!(
            output(json!({"type": "rack_pinion", "module": 2, "face_width": 10,
                          "pinion_teeth": 20})),
            ("Rack Joint".to_owned(), Motion::Tx)
        );
    }
}
