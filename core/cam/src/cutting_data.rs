// SPDX-License-Identifier: MIT
//! The speeds and feeds calculator (docs/cam.md, "Speeds and feeds
//! calculator"): conservative starting values (spindle speed, feed, plunge
//! feed, and where the cut has them a stepdown and a stepover) for a tool
//! cutting a work material on a machine, wet (flood or mist).
//!
//! The relations are the textbook milling ones: n = Vc x 1000 / (pi D),
//! vf = fz x z x n, the radial chip thinning of a light stepover
//! hex / fz = 2 sqrt(ae/D - (ae/D)^2), the mean chip thickness
//! hm = fz (2 ae/D) / phi with phi = acos(1 - 2 ae/D), the specific
//! cutting force kc = kc1.1 x hm^-mc and the power
//! Pc = ae ap vf kc / (60e6 x 0.8); a drill's Pc = f vc D kc / 240e3.
//! Every number in the table is MitCad's own conservative starting value,
//! at the low side of what public machining handbooks print for the
//! material; no vendor or other program's table was copied.
//!
//! Two uses: a suggestion ([`calculate`]), of which the model writes what the
//! user accepts into the tool or the operation, and what an operation's empty
//! fields take ([`calculate_auto`]). The second is worked out afresh each
//! time and never stored; the values count in the toolpath's fingerprint, so
//! a change of this table shows the operations as out of date.

use crate::program::Coolant;
use crate::tool::Cutting;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// A work material of the table, as a file writes it: a **cutting group**
/// (mitcad#7215). The user picks a design material, whose `machining` block
/// names its group; the words stay the keys of the table, of the tools'
/// `cutting_data` rows and of the shop's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkMaterial {
    #[serde(rename = "steel_1040")]
    Steel1040,
    #[serde(rename = "steel_4140")]
    Steel4140,
    #[serde(rename = "stainless_304")]
    Stainless304,
    #[serde(rename = "stainless_316")]
    Stainless316,
    #[serde(rename = "aluminium_6061")]
    Aluminium6061,
    #[serde(rename = "aluminium_7075")]
    Aluminium7075,
    /// Free-cutting brass (C360).
    #[serde(rename = "brass_c360")]
    BrassC360,
    /// Pure copper (C110): gummy.
    #[serde(rename = "copper_c110")]
    CopperC110,
    Plastic,
    Softwood,
    Hardwood,
    Mdf,
    Plywood,
    /// The common titanium alloy Ti-6Al-4V, annealed (mitcad#7215).
    #[serde(rename = "titanium_6al4v")]
    Titanium6Al4V,
    /// Gray cast iron (mitcad#7215).
    #[serde(rename = "cast_iron_gray")]
    CastIronGray,
}

impl WorkMaterial {
    pub const ALL: [WorkMaterial; 15] = [
        WorkMaterial::Steel1040,
        WorkMaterial::Steel4140,
        WorkMaterial::Stainless304,
        WorkMaterial::Stainless316,
        WorkMaterial::Aluminium6061,
        WorkMaterial::Aluminium7075,
        WorkMaterial::BrassC360,
        WorkMaterial::CopperC110,
        WorkMaterial::Plastic,
        WorkMaterial::Softwood,
        WorkMaterial::Hardwood,
        WorkMaterial::Mdf,
        WorkMaterial::Plywood,
        WorkMaterial::Titanium6Al4V,
        WorkMaterial::CastIronGray,
    ];

    /// The word a file writes (`steel_4140`).
    pub fn word(self) -> &'static str {
        match self {
            WorkMaterial::Steel1040 => "steel_1040",
            WorkMaterial::Steel4140 => "steel_4140",
            WorkMaterial::Stainless304 => "stainless_304",
            WorkMaterial::Stainless316 => "stainless_316",
            WorkMaterial::Aluminium6061 => "aluminium_6061",
            WorkMaterial::Aluminium7075 => "aluminium_7075",
            WorkMaterial::BrassC360 => "brass_c360",
            WorkMaterial::CopperC110 => "copper_c110",
            WorkMaterial::Plastic => "plastic",
            WorkMaterial::Softwood => "softwood",
            WorkMaterial::Hardwood => "hardwood",
            WorkMaterial::Mdf => "mdf",
            WorkMaterial::Plywood => "plywood",
            WorkMaterial::Titanium6Al4V => "titanium_6al4v",
            WorkMaterial::CastIronGray => "cast_iron_gray",
        }
    }

    pub fn from_word(word: &str) -> Option<WorkMaterial> {
        WorkMaterial::ALL.into_iter().find(|m| m.word() == word)
    }

    /// The name people read ("Alloy steel 4140").
    pub fn label(self) -> &'static str {
        match self {
            WorkMaterial::Steel1040 => "Steel 1040",
            WorkMaterial::Steel4140 => "Alloy steel 4140",
            WorkMaterial::Stainless304 => "Stainless 304",
            WorkMaterial::Stainless316 => "Stainless 316",
            WorkMaterial::Aluminium6061 => "Aluminum 6061",
            WorkMaterial::Aluminium7075 => "Aluminum 7075",
            WorkMaterial::BrassC360 => "Brass C360",
            WorkMaterial::CopperC110 => "Copper C110",
            WorkMaterial::Plastic => "Plastic (POM, nylon, PE)",
            WorkMaterial::Softwood => "Softwood",
            WorkMaterial::Hardwood => "Hardwood",
            WorkMaterial::Mdf => "MDF",
            WorkMaterial::Plywood => "Plywood",
            WorkMaterial::Titanium6Al4V => "Titanium 6Al-4V",
            WorkMaterial::CastIronGray => "Gray cast iron",
        }
    }

    /// Wood and wood boards: chip loads by the router curve.
    pub fn wood(self) -> bool {
        matches!(
            self,
            WorkMaterial::Softwood
                | WorkMaterial::Hardwood
                | WorkMaterial::Mdf
                | WorkMaterial::Plywood
        )
    }

    /// The tough materials, which take 70 % of the stepover.
    fn tough(self) -> bool {
        matches!(
            self,
            WorkMaterial::Steel4140
                | WorkMaterial::Stainless304
                | WorkMaterial::Stainless316
                | WorkMaterial::Titanium6Al4V
        )
    }

    /// The material's row of the table.
    pub fn row(self) -> &'static MaterialRow {
        TABLE
            .iter()
            .find(|r| r.material == self)
            .expect("every material has its row")
    }
}

/// What a cutting edge is made of (the model's tool material).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutterMaterial {
    Hss,
    Cobalt,
    Carbide,
    Insert,
}

/// How stiff a machine is: how deep and wide its suggested cuts go. Not
/// its speed: the rpm and the feed come from the machine's own limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rigidity {
    /// A CNC router: ER collets, a light frame.
    Router,
    /// A small mill: Tormach-size, BT30.
    Small,
    /// A medium machining centre (a Haas VF-size machine).
    Medium,
    /// A heavy mill (BT50).
    Heavy,
}

impl Rigidity {
    pub fn word(self) -> &'static str {
        match self {
            Rigidity::Router => "router",
            Rigidity::Small => "small",
            Rigidity::Medium => "medium",
            Rigidity::Heavy => "heavy",
        }
    }
}

/// A cutting speed (m/min) and a feed per tooth at a 10 mm tool (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speeds {
    pub vc: f64,
    pub fz10: f64,
}

/// One work material's starting values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialRow {
    pub material: WorkMaterial,
    pub carbide: Speeds,
    pub hss: Speeds,
    /// Specific cutting force at a 1 mm x 1 mm chip (N/mm^2).
    pub kc11: f64,
    /// A drill's feed per revolution at 10 mm (mm/rev): carbide, HSS;
    /// none for wood (not drilled with the table's numbers).
    pub drill_f10: Option<(f64, f64)>,
    /// A peck's depth as a share of the drill's diameter.
    pub peck: f64,
    /// An HSS tap's cutting speed (m/min).
    pub tap_vc: f64,
    /// An HSS or HSS-Co (cobalt) drill's cutting speed (m/min): the shop's
    /// own drilling numbers, not a share of the milling
    /// speed; HSS spot drills run at it too, HSS reamers at half of it.
    pub hss_drill_vc: f64,
}

// One table row per material: its numbers in the order of the struct.
#[allow(clippy::too_many_arguments)]
const fn row(
    material: WorkMaterial,
    carbide: (f64, f64),
    hss: (f64, f64),
    kc11: f64,
    drill_f10: Option<(f64, f64)>,
    peck: f64,
    tap_vc: f64,
    hss_drill_vc: f64,
) -> MaterialRow {
    MaterialRow {
        material,
        carbide: Speeds {
            vc: carbide.0,
            fz10: carbide.1,
        },
        hss: Speeds {
            vc: hss.0,
            fz10: hss.1,
        },
        kc11,
        drill_f10,
        peck,
        tap_vc,
        hss_drill_vc,
    }
}

/// The table: MitCad's own conservative numbers for wet cutting. Carbide
/// in steel from the shop's own numbers: 1040 at 150
/// m/min, 4140 at 130, stainless in the old ratio to 1040 (304 at 100, 316
/// at 85). The last number of a row is the HSS / HSS-Co drill's speed: 30 in
/// soft steel, 23 in 4140, 10 in stainless, 40
/// in everything else but titanium (8) and gray cast iron (20). The ranges
/// that titanium's and cast iron's numbers were compared with are in
/// docs/cam.md, "The numbers for titanium and gray cast iron".
pub const TABLE: [MaterialRow; 15] = [
    row(
        WorkMaterial::Steel1040,
        (150.0, 0.05),
        (25.0, 0.04),
        1700.0,
        Some((0.20, 0.15)),
        1.0,
        10.0,
        30.0,
    ),
    row(
        WorkMaterial::Steel4140,
        (130.0, 0.04),
        (15.0, 0.03),
        2000.0,
        Some((0.15, 0.10)),
        1.0,
        6.0,
        23.0,
    ),
    row(
        WorkMaterial::Stainless304,
        (100.0, 0.04),
        (12.0, 0.025),
        2200.0,
        Some((0.12, 0.08)),
        0.75,
        5.0,
        10.0,
    ),
    row(
        WorkMaterial::Stainless316,
        (85.0, 0.035),
        (10.0, 0.025),
        2300.0,
        Some((0.12, 0.08)),
        0.75,
        4.0,
        10.0,
    ),
    row(
        WorkMaterial::Aluminium6061,
        (300.0, 0.07),
        (90.0, 0.05),
        800.0,
        Some((0.25, 0.20)),
        1.5,
        20.0,
        40.0,
    ),
    row(
        WorkMaterial::Aluminium7075,
        (250.0, 0.06),
        (75.0, 0.05),
        900.0,
        Some((0.25, 0.20)),
        1.5,
        15.0,
        40.0,
    ),
    // Brass and copper: free-cutting brass breaks
    // its chips; copper is gummy (shorter pecks, slower tap).
    row(
        WorkMaterial::BrassC360,
        (200.0, 0.06),
        (60.0, 0.05),
        780.0,
        Some((0.20, 0.15)),
        1.5,
        15.0,
        40.0,
    ),
    row(
        WorkMaterial::CopperC110,
        (150.0, 0.04),
        (45.0, 0.035),
        1100.0,
        Some((0.15, 0.10)),
        0.75,
        8.0,
        40.0,
    ),
    row(
        WorkMaterial::Plastic,
        (250.0, 0.08),
        (150.0, 0.06),
        300.0,
        Some((0.25, 0.20)),
        1.5,
        15.0,
        40.0,
    ),
    row(
        WorkMaterial::Softwood,
        (400.0, 0.25),
        (250.0, 0.18),
        100.0,
        None,
        2.0,
        0.0,
        40.0,
    ),
    row(
        WorkMaterial::Hardwood,
        (350.0, 0.20),
        (200.0, 0.14),
        150.0,
        None,
        2.0,
        0.0,
        40.0,
    ),
    row(
        WorkMaterial::Mdf,
        (400.0, 0.25),
        (250.0, 0.17),
        130.0,
        None,
        2.0,
        0.0,
        40.0,
    ),
    row(
        WorkMaterial::Plywood,
        (350.0, 0.22),
        (200.0, 0.15),
        130.0,
        None,
        2.0,
        0.0,
        40.0,
    ),
    // Titanium keeps its heat at the edge: slow, never a thin rubbing chip,
    // short pecks (mitcad#7215).
    row(
        WorkMaterial::Titanium6Al4V,
        (40.0, 0.035),
        (8.0, 0.025),
        2100.0,
        Some((0.08, 0.06)),
        0.5,
        3.0,
        8.0,
    ),
    // Gray cast iron breaks into dust: the pecks only clear it.
    row(
        WorkMaterial::CastIronGray,
        (120.0, 0.05),
        (20.0, 0.04),
        1300.0,
        Some((0.20, 0.15)),
        1.0,
        8.0,
        20.0,
    ),
];

/// The Kienzle exponent, one for every material of the table.
const MC: f64 = 0.25;
/// The spindle drive's efficiency the power is divided by.
const EFFICIENCY: f64 = 0.8;
/// The share of the spindle's power a suggestion may take.
const POWER_SHARE: f64 = 0.8;
/// A cut past this (kW) on a machine whose spindle power is not given is
/// said: about what a small mill's spindle gives.
const UNKNOWN_POWER_NOTE_KW: f64 = 1.5;
/// The most a light stepover may raise the feed.
const MAX_THINNING: f64 = 2.0;
/// Below this stepover (share of D) the thinning stays at its value here.
const MIN_THINNING_LOAD: f64 = 0.05;

/// A metal or plastic chip load's scale by diameter, relative to 10 mm:
/// small tools take thinner chips. MitCad's own conservative points,
/// straight lines between them, held from 32 mm up.
const METAL_CURVE: [(f64, f64); 7] = [
    (0.0, 0.0),
    (3.0, 0.3),
    (6.0, 0.6),
    (10.0, 1.0),
    (12.0, 1.0),
    (20.0, 1.4),
    (32.0, 1.7),
];

/// Wood's chip load by diameter (router bits), held from 12 mm up.
const WOOD_CURVE: [(f64, f64); 5] = [
    (0.0, 0.0),
    (3.0, 0.3),
    (6.0, 0.65),
    (10.0, 1.0),
    (12.0, 1.1),
];

fn curve(points: &[(f64, f64)], d: f64) -> f64 {
    for pair in points.windows(2) {
        let ((d0, s0), (d1, s1)) = (pair[0], pair[1]);
        if d <= d1 {
            return s0 + (d - d0) / (d1 - d0) * (s1 - s0);
        }
    }
    points[points.len() - 1].1
}

/// The chip-load scale for a tool of diameter `d` in `material`.
pub fn chip_scale(material: WorkMaterial, d: f64) -> f64 {
    if !(d.is_finite() && d > 0.0) {
        return 0.0;
    }
    if material.wood() {
        curve(&WOOD_CURVE, d)
    } else {
        curve(&METAL_CURVE, d)
    }
}

/// How much a light stepover (ae/D under a half) raises the feed for the
/// same chip: 1 / (2 sqrt(r - r^2)), at most [`MAX_THINNING`].
pub fn thinning(load: f64) -> f64 {
    if load >= 0.5 {
        return 1.0;
    }
    let r = load.max(MIN_THINNING_LOAD);
    (1.0 / (2.0 * (r - r * r).sqrt())).min(MAX_THINNING)
}

/// The mean chip thickness (mm) of a side cut at feed per tooth `fz` and
/// stepover `load` (ae/D, at most 1).
fn mean_chip(fz: f64, load: f64) -> f64 {
    let r = load.clamp(1e-6, 1.0);
    let phi = (1.0 - 2.0 * r).clamp(-1.0, 1.0).acos();
    fz * 2.0 * r / phi
}

fn kc(row: &MaterialRow, hm: f64) -> f64 {
    row.kc11 * hm.max(1e-4).powf(-MC)
}

/// The kind of tool, as far as the calculator tells them apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalcToolKind {
    /// Flat, bull nose and ball end mills, and straight router bits.
    EndMill,
    /// A face mill (inserts): ae 70 % of D, shallow.
    FaceMill,
    /// A chamfer mill, countersink or engraving cutter: a light chip at
    /// its full diameter.
    Chamfer,
    Drill,
    SpotDrill,
    /// A tap of this pitch (mm).
    Tap {
        pitch: f64,
    },
    Reamer,
}

/// The tool the calculator works for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalcTool {
    pub kind: CalcToolKind,
    pub diameter: f64,
    pub flutes: u32,
    /// How deep it can cut (mm): the flute length.
    pub flute_length: f64,
    /// None: carbide is assumed and said.
    pub material: Option<CutterMaterial>,
}

/// The machine's limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalcMachine {
    pub min_rpm: f64,
    pub max_rpm: f64,
    pub max_feed: f64,
    /// The fastest feed straight up or down (mm/min); none: `max_feed`.
    pub max_feed_z: Option<f64>,
    /// Spindle power (kW); none: no power check.
    pub power_kw: Option<f64>,
    /// None: cuts sized for a small machine, and said.
    pub rigidity: Option<Rigidity>,
}

/// What the cut is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutKind {
    /// Full width (a slot, a pocket's first cut).
    Slot,
    /// Down the side of a wall (Contour roughing).
    SideCut,
    /// Adaptive clearing: deep and light.
    Adaptive,
    /// Pocket clearing.
    Pocket,
    /// A finishing pass.
    Finish,
    /// Facing (a face mill or an end mill across the top).
    Face,
    /// Drilling, tapping or reaming (by the tool).
    Hole,
}

/// The shop's own numbers for one material (calculator C1): each one given
/// replaces the table's; none: the table's.
/// End mills: cutting speed (m/min) and chip load at a 10 mm tool (mm);
/// drills: cutting speed and feed per revolution at a 10 mm drill (mm);
/// taps: cutting speed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopNumbers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carbide_vc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carbide_fz10: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hss_vc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hss_fz10: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carbide_drill_vc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carbide_drill_f10: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hss_drill_vc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hss_drill_f10: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap_vc: Option<f64>,
}

/// The question.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalcRequest {
    pub material: WorkMaterial,
    pub tool: CalcTool,
    pub machine: CalcMachine,
    pub cut: CutKind,
    /// The operation's own stepover / stepdown (mm), kept as they are.
    pub stepover: Option<f64>,
    pub stepdown: Option<f64>,
    /// The shop's own numbers for the material, where it has some.
    pub shop: Option<ShopNumbers>,
    /// The coolant the cut runs with: Flood gives the table's speeds;
    /// Mist, Air and none slow steel and stainless down (calculator C1b).
    pub coolant: Coolant,
}

/// The speed factor of a coolant for a material, with its note: Flood
/// 1.0; Mist 0.9 and Air or none 0.8 in steel and stainless (MitCad's own
/// numbers, calculator C1b); other materials 1.0.
fn coolant_factor(material: WorkMaterial, coolant: Coolant) -> (f64, Option<String>) {
    let steel = matches!(
        material,
        WorkMaterial::Steel1040
            | WorkMaterial::Steel4140
            | WorkMaterial::Stainless304
            | WorkMaterial::Stainless316
    );
    match coolant {
        Coolant::Mist if steel => (
            0.9,
            Some("Mist coolant: the cutting speed is 0.9 of flood's in steel.".into()),
        ),
        Coolant::Air if steel => (
            0.8,
            Some("Air blast, no coolant: the cutting speed is 0.8 of flood's in steel.".into()),
        ),
        Coolant::Off if steel => (
            0.8,
            Some("No coolant: the cutting speed is 0.8 of flood's in steel.".into()),
        ),
        _ => (1.0, None),
    }
}

/// The answer: what to run, and why in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalcResult {
    pub spindle_rpm: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Axial depth per level, or a peck's depth (mm); none for a cut
    /// without levels.
    pub stepdown: Option<f64>,
    /// Radial width (mm); none for a cut without one.
    pub stepover: Option<f64>,
    /// The cutting speed the rpm gives (m/min).
    pub vc: f64,
    /// The feed per tooth (a drill's, a reamer's or a tap's: per
    /// revolution), mm.
    pub chip_load: f64,
    /// The power the cut takes (kW), where it is worked out.
    pub power_kw: Option<f64>,
    /// The caps and cut-backs, in words.
    pub notes: Vec<String>,
    /// Whether a shop number of the material was used (calculator C1).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shop: bool,
}

/// (slot stepdown, side cut stepdown, side cut stepover, adaptive
/// stepdown, adaptive stepover, pocket stepover, face depth mm) as shares
/// of D, by rigidity.
fn shares(rigidity: Rigidity) -> [f64; 7] {
    match rigidity {
        Rigidity::Router => [0.25, 0.5, 0.1, 1.0, 0.08, 0.35, 0.5],
        Rigidity::Small => [0.4, 1.0, 0.15, 1.5, 0.10, 0.4, 1.0],
        Rigidity::Medium => [0.5, 1.5, 0.2, 2.0, 0.12, 0.45, 2.0],
        Rigidity::Heavy => [0.75, 2.0, 0.25, 2.5, 0.15, 0.5, 3.0],
    }
}

/// `value` rounded down to a whole number of `step`s (10 rpm, 1 mm/min,
/// 0.1 mm), as a clean decimal.
fn floor_to(value: f64, step: f64) -> f64 {
    if step >= 1.0 {
        (value / step + 1e-9).floor() * step
    } else {
        let per = (1.0 / step).round();
        (value * per + 1e-9).floor() / per
    }
}

fn rpm_text(v: f64) -> String {
    let n = v.round() as i64;
    if n >= 1_000 {
        format!("{},{:03}", n / 1000, n % 1000)
    } else {
        n.to_string()
    }
}

fn short(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// What an operation sets itself of its cutting values, and the most its
/// tool may run at, for [`calculate_auto`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Held {
    /// The operation's own values: kept, and the rest worked out for them.
    pub spindle_rpm: Option<f64>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
    /// The tool's row for the material: no worked out value goes over it.
    pub ceiling: Option<Cutting>,
}

/// What held an automatic value under the one the table gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Limit {
    /// The tool's row for the material.
    ToolRow,
    MaxRpm,
    /// Raised to the machine's slowest speed.
    MinRpm,
    MaxFeed,
    /// The machine's maximum Z feed.
    MaxFeedZ,
    Flutes,
    /// The spindle's power.
    Power,
}

/// What held each of [`calculate_auto`]'s values.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limits {
    pub spindle_rpm: Option<Limit>,
    pub feed: Option<Limit>,
    pub plunge_feed: Option<Limit>,
    pub stepdown: Option<Limit>,
    /// The operation's own values take more than the spindle's share, with
    /// nothing left to cut back: said in words.
    pub over_power: Option<String>,
}

/// The values an operation's empty fields take: as [`calculate`], but the
/// operation's own speeds are kept and the others worked out for them, no
/// value goes over the tool's row, and a cut that is over the spindle's power
/// comes down until it is not (the stepdown first where it is not the
/// operation's own, then the feed). An adaptive clearing whose load is wider
/// than a pocket's stepover is no light cut: it goes as deep as a pocket.
pub fn calculate_auto(request: &CalcRequest, held: &Held) -> Result<(CalcResult, Limits), String> {
    work_out(request, Some(held))
}

/// Works out the starting values, or says in words why it cannot.
pub fn calculate(request: &CalcRequest) -> Result<CalcResult, String> {
    work_out(request, None).map(|(result, _)| result)
}

/// Both of them: with `held` for an operation's empty fields, without it for
/// a suggestion.
fn work_out(request: &CalcRequest, held: Option<&Held>) -> Result<(CalcResult, Limits), String> {
    let mut limits = Limits::default();
    let own = held.copied().unwrap_or_default();
    let CalcRequest {
        material,
        tool,
        machine,
        cut,
        ..
    } = *request;
    let d = tool.diameter;
    if !(d.is_finite() && d > 0.0) {
        return Err("The tool's diameter must be more than zero.".into());
    }
    if !(machine.max_rpm.is_finite() && machine.max_rpm > 0.0) {
        return Err("The machine's top spindle speed must be more than zero.".into());
    }
    if !(machine.max_feed.is_finite() && machine.max_feed > 0.0) {
        return Err("The machine's fastest feed must be more than zero.".into());
    }
    if machine
        .max_feed_z
        .is_some_and(|z| !(z.is_finite() && z > 0.0))
    {
        return Err("The machine's maximum Z feed must be more than zero.".into());
    }
    let hole = matches!(
        tool.kind,
        CalcToolKind::Drill
            | CalcToolKind::SpotDrill
            | CalcToolKind::Tap { .. }
            | CalcToolKind::Reamer
    );
    if hole != (cut == CutKind::Hole) {
        return Err(if hole {
            "A drill, a tap or a reamer makes holes: calculate it for a hole.".into()
        } else {
            "Only drills, taps and reamers are calculated for a hole.".into()
        });
    }
    if !hole && tool.flutes == 0 {
        return Err("The tool's number of flutes must be given.".into());
    }
    let row = material.row();
    let mut notes = Vec::new();
    let cutter = tool.material.unwrap_or_else(|| {
        notes.push("The tool's material is not given: worked out as carbide.".into());
        CutterMaterial::Carbide
    });
    // The shop's number where it has one, else the table's.
    let shop = request.shop.unwrap_or_default();
    let mut used_shop = false;
    let mut pick = |own: Option<f64>, table: f64| match own {
        Some(v) if v.is_finite() && v > 0.0 => {
            used_shop = true;
            v
        }
        _ => table,
    };
    // Only the numbers of the tool's own material count as used.
    let base = match cutter {
        CutterMaterial::Carbide | CutterMaterial::Insert => Speeds {
            vc: pick(shop.carbide_vc, row.carbide.vc),
            fz10: pick(shop.carbide_fz10, row.carbide.fz10),
        },
        CutterMaterial::Hss => Speeds {
            vc: pick(shop.hss_vc, row.hss.vc),
            fz10: pick(shop.hss_fz10, row.hss.fz10),
        },
        CutterMaterial::Cobalt => Speeds {
            vc: pick(shop.hss_vc, row.hss.vc) * 1.15,
            fz10: pick(shop.hss_fz10, row.hss.fz10),
        },
    };
    let (speed_factor, coolant_note) = coolant_factor(material, request.coolant);
    if hole {
        let mut result = hole_values(request, row, cutter, base, speed_factor, notes)?;
        if let Some(note) = coolant_note {
            result.notes.push(note);
        }
        result.shop |= used_shop;
        return Ok((result, limits));
    }
    notes.extend(coolant_note);
    let base = Speeds {
        vc: base.vc * speed_factor,
        fz10: base.fz10,
    };
    let rigidity = machine.rigidity.unwrap_or_else(|| {
        notes.push("The machine's rigidity is not given: cuts sized for a small machine.".into());
        Rigidity::Small
    });
    let [
        slot_ap,
        side_ap,
        side_ae,
        adaptive_ap,
        adaptive_ae,
        pocket_ae,
        face_ap,
    ] = shares(rigidity);
    let tough = if material.tough() { 0.7 } else { 1.0 };
    let face_mill = tool.kind == CalcToolKind::FaceMill;
    if face_mill && material.wood() {
        return Err("A face mill is not calculated for wood.".into());
    }
    // An operation's load wider than a pocket's stepover is no light cut.
    let cut = if held.is_some()
        && cut == CutKind::Adaptive
        && request.stepover.is_some_and(|ae| ae > pocket_ae * d + 1e-9)
    {
        CutKind::Pocket
    } else {
        cut
    };
    // The cut's size before the flutes and the power: (ae, ap), mm.
    let (ae, ap) = match (cut, face_mill) {
        (CutKind::Face, true) => (0.7 * d, face_ap),
        (CutKind::Face, false) => (0.6 * d * tough, face_ap.min(0.25 * d)),
        (_, true) => return Err("A face mill is calculated for facing.".into()),
        (CutKind::Slot, _) => (d, slot_ap * d),
        (CutKind::SideCut, _) => (side_ae * d * tough, side_ap * d),
        // A light stepover the whole flute deep (at most 3 x D), the way a
        // mill cuts with chip thinning (a small mill
        // like a Tormach roughs so, almost never full slots); the power
        // check below holds it to what the spindle gives. A router's from
        // its share.
        (CutKind::Adaptive, _) => {
            let deep = if rigidity != Rigidity::Router && tool.flute_length > 0.0 {
                tool.flute_length.min(3.0 * d)
            } else {
                adaptive_ap * d
            };
            (adaptive_ae * d * tough, deep)
        }
        (CutKind::Pocket, _) => (pocket_ae * d * tough, slot_ap * d),
        (CutKind::Finish, _) => (0.05 * d, side_ap * d),
        (CutKind::Hole, _) => unreachable!("holes are worked out above"),
    };
    let ae = request.stepover.unwrap_or(ae).min(d);
    let mut ap = request.stepdown.unwrap_or(ap);
    // (A suggestion leaves a face mill's depth to the user.)
    if tool.flute_length > 0.0 && ap > tool.flute_length && (!face_mill || held.is_some()) {
        if request.stepdown.is_some() {
            return Err(format!(
                "The stepdown {} mm is deeper than the tool's {} mm flutes.",
                short(ap),
                short(tool.flute_length)
            ));
        }
        ap = tool.flute_length;
        limits.stepdown = Some(Limit::Flutes);
        notes.push(format!(
            "The stepdown is held at the flute length, {} mm.",
            short(tool.flute_length)
        ));
    }

    // The spindle speed, in the machine's range.
    let wanted_rpm = base.vc * 1000.0 / (PI * d);
    let mut rpm = own.spindle_rpm.unwrap_or(wanted_rpm);
    if own.spindle_rpm.is_some() {
        // The operation's own: kept, and checked with the machine's limits
        // where every typed speed is.
    } else if rpm > machine.max_rpm {
        rpm = machine.max_rpm;
        limits.spindle_rpm = Some(Limit::MaxRpm);
        notes.push(format!(
            "{} rpm is the machine's top speed: this {} mm tool runs at {} m/min instead of {}; the feed follows.",
            rpm_text(machine.max_rpm),
            short(d),
            short((PI * d * rpm / 1000.0).round()),
            short(base.vc)
        ));
    } else if rpm < machine.min_rpm {
        rpm = machine.min_rpm;
        limits.spindle_rpm = Some(Limit::MinRpm);
        notes.push(format!(
            "{} rpm is the machine's slowest speed: this {} mm tool runs at {} m/min instead of {}, so it wears faster.",
            rpm_text(machine.min_rpm),
            short(d),
            short((PI * d * rpm / 1000.0).round()),
            short(base.vc)
        ));
    }
    let mut rpm = match own.spindle_rpm {
        Some(rpm) => rpm,
        None => floor_to(rpm, 10.0).max(10.0),
    };
    if own.spindle_rpm.is_none()
        && let Some(row) = own.ceiling
        && row.spindle_rpm > 0.0
        && row.spindle_rpm <= rpm
    {
        rpm = row.spindle_rpm;
        limits.spindle_rpm = Some(Limit::ToolRow);
    }

    // The chip and the feed.
    let mut fz = base.fz10 * chip_scale(material, d);
    if tool.kind == CalcToolKind::Chamfer {
        fz *= 0.5;
    }
    let load = ae / d;
    let raise = if cut == CutKind::Finish {
        0.7
    } else {
        thinning(load)
    };
    let mut fz_run = fz * raise;
    let mut feed = fz_run * f64::from(tool.flutes) * rpm;
    if feed > machine.max_feed {
        feed = machine.max_feed;
        limits.feed = Some(Limit::MaxFeed);
        fz_run = feed / (f64::from(tool.flutes) * rpm);
        notes.push(format!(
            "{} mm/min is the machine's fastest feed: the chip is thinner than the table's.",
            rpm_text(machine.max_feed)
        ));
    }

    // The plunge feed follows the chip the table gives, not a feed typed or
    // held by the tool's row.
    let mut plunge_from = feed;
    // Whole mm/min, but for a feed that is the operation's or the row's.
    let mut whole = true;
    if let Some(typed) = own.feed {
        feed = typed;
        limits.feed = None;
        whole = false;
    } else if let Some(row) = own.ceiling
        && row.feed <= feed
    {
        feed = row.feed;
        limits.feed = Some(Limit::ToolRow);
        whole = false;
    }
    let teeth = f64::from(tool.flutes) * rpm;
    if !whole {
        fz_run = feed / teeth;
    }

    // The power: the stepdown comes down first, then the feed when the
    // stepdown is the operation's own.
    let hm = mean_chip(fz_run, load);
    // A thinner chip takes more force for its size: an empty field's feed is
    // held to the spindle with it.
    let chip = |feed: f64| match held {
        Some(_) => mean_chip(feed / teeth, load),
        None => hm,
    };
    let power = |ap: f64, feed: f64| ae * ap * feed * kc(row, chip(feed)) / (60.0e6 * EFFICIENCY);
    let mut used = power(ap, feed);
    if let Some(kw) = machine.power_kw.filter(|k| *k > 0.0) {
        let limit = POWER_SHARE * kw;
        if used > limit {
            // A face mill's feed comes down before its depth.
            let less_deep = request.stepdown.is_none() && (!face_mill || own.feed.is_some());
            if less_deep {
                ap *= limit / used;
                if held.is_some() {
                    // No less than the thinnest pass there is.
                    ap = ap.max(0.1);
                }
                limits.stepdown = Some(Limit::Power);
                notes.push(format!(
                    "The stepdown is cut back to {} mm to stay within the spindle's {} kW.",
                    short(floor_to(ap, 0.1)),
                    short(kw)
                ));
                used = power(ap, feed);
            }
            let over = used > limit * (1.0 + 1e-9);
            if over && own.feed.is_some() {
                limits.over_power = Some(format!(
                    "This cut takes about {} kW, more than {} % of the spindle's {} kW: make the step down or the feed smaller.",
                    short(used),
                    (POWER_SHARE * 100.0).round(),
                    short(kw)
                ));
            } else if over {
                let back = match held {
                    Some(_) => (limit / used).powf(1.0 / (1.0 - MC)),
                    None => limit / used,
                };
                feed *= back;
                plunge_from *= back;
                whole = true;
                limits.feed = Some(Limit::Power);
                fz_run = feed / teeth;
                notes.push(format!(
                    "The feed is cut back to stay within the spindle's {} kW.",
                    short(kw)
                ));
            }
            used = power(ap, feed);
        }
    }
    // No spindle power given: a heavy cut is said, as
    // nothing holds it to the spindle.
    if machine.power_kw.is_none_or(|k| k <= 0.0) && used > UNKNOWN_POWER_NOTE_KW {
        notes.push(format!(
            "This cut takes about {} kW and the machine's spindle power is not given: check your spindle gives it, or give its power in Edit Machine to have the cut held to it.",
            short((used * 10.0).round() / 10.0)
        ));
    }
    if whole {
        feed = floor_to(feed, 1.0).max(1.0);
    }
    let plunge_share = if material.wood() { 0.5 } else { 0.3 };
    let plunge_from = floor_to(plunge_from, 1.0).max(1.0);
    let mut plunge_feed = floor_to(plunge_from * plunge_share, 1.0).max(1.0);
    if held.is_some() {
        // Never faster down than across.
        plunge_feed = plunge_feed.min(feed);
    }
    let held_z = machine.max_feed_z.filter(|z| plunge_feed > *z);
    if let Some(z) = held_z {
        plunge_feed = z;
        limits.plunge_feed = Some(Limit::MaxFeedZ);
    }
    if let Some(typed) = own.plunge_feed {
        limits.plunge_feed = None;
        plunge_feed = typed;
    } else if let Some(row) = own.ceiling
        && row.plunge_feed <= plunge_feed
    {
        plunge_feed = row.plunge_feed;
        limits.plunge_feed = Some(Limit::ToolRow);
    }
    if let Some(z) = held_z {
        notes.push(format!(
            "{} mm/min is the machine's maximum Z feed: the plunge feed is held to it.",
            rpm_text(z)
        ));
    }
    let levels = cut != CutKind::Finish;
    let result = CalcResult {
        spindle_rpm: rpm,
        feed,
        plunge_feed,
        stepdown: levels.then(|| floor_to(ap, 0.1).max(0.1)),
        stepover: (!matches!(cut, CutKind::Slot | CutKind::Finish))
            .then(|| floor_to(ae, 0.1).max(0.1)),
        vc: (PI * d * rpm / 1000.0 * 10.0).round() / 10.0,
        chip_load: (fz_run * 10_000.0).round() / 10_000.0,
        power_kw: Some((used * 100.0).round() / 100.0),
        notes,
        shop: used_shop,
    };
    Ok((result, limits))
}

/// Drills, spot drills, taps and reamers.
fn hole_values(
    request: &CalcRequest,
    row: &MaterialRow,
    cutter: CutterMaterial,
    base: Speeds,
    speed_factor: f64,
    mut notes: Vec<String>,
) -> Result<CalcResult, String> {
    let CalcRequest {
        material,
        tool,
        machine,
        ..
    } = *request;
    let d = tool.diameter;
    let carbide = matches!(cutter, CutterMaterial::Carbide | CutterMaterial::Insert);
    // The shop's numbers where it has them (calculator C1).
    let shop = request.shop.unwrap_or_default();
    let mut used_shop = false;
    let mut own = |value: Option<f64>| match value {
        Some(v) if v.is_finite() && v > 0.0 => {
            used_shop = true;
            Some(v)
        }
        _ => None,
    };
    let tap = matches!(tool.kind, CalcToolKind::Tap { .. });
    // Only the numbers this tool uses count as used: a tap's speed, else
    // the drill numbers of its material.
    let (own_f10, own_carbide_vc, own_hss_vc, own_tap_vc) = if tap {
        (None, None, None, own(shop.tap_vc))
    } else if carbide {
        (
            own(shop.carbide_drill_f10),
            own(shop.carbide_drill_vc),
            None,
            None,
        )
    } else {
        (own(shop.hss_drill_f10), None, own(shop.hss_drill_vc), None)
    };
    let f10 = match (own_f10, row.drill_f10) {
        (Some(f), _) => f,
        (None, Some((f_carbide, f_hss))) => {
            if carbide {
                f_carbide
            } else {
                f_hss
            }
        }
        (None, None) => {
            return Err(format!(
                "Holes in {} are not in the table: give the speeds by hand.",
                material.label()
            ));
        }
    };
    let hss_drill_vc = own_hss_vc.unwrap_or(row.hss_drill_vc);
    let f_drill = f10 * (d / 10.0).clamp(0.3, 2.0);
    let (vc, per_rev, peck) = match tool.kind {
        // Carbide at 70 % of its milling speed; HSS and HSS-Co at the
        // shop's drilling speed (no cobalt bonus: those are cobalt drills'
        // numbers).
        CalcToolKind::Drill | CalcToolKind::SpotDrill => {
            let vc = if carbide {
                own_carbide_vc.unwrap_or(0.7 * base.vc)
            } else {
                hss_drill_vc
            };
            let (per_rev, peck) = if tool.kind == CalcToolKind::Drill {
                (f_drill, Some(row.peck * d))
            } else {
                (0.5 * f_drill, None)
            };
            (vc, per_rev, peck)
        }
        CalcToolKind::Reamer => {
            let vc = if carbide {
                0.35 * base.vc
            } else {
                0.5 * hss_drill_vc
            };
            (vc, 2.5 * f_drill, None)
        }
        CalcToolKind::Tap { pitch } => {
            if !(pitch.is_finite() && pitch > 0.0) {
                return Err("The tap's pitch must be more than zero.".into());
            }
            let scale = match cutter {
                CutterMaterial::Hss => 1.0,
                CutterMaterial::Cobalt => 1.15,
                CutterMaterial::Carbide | CutterMaterial::Insert => 2.0,
            };
            (own_tap_vc.unwrap_or(row.tap_vc) * scale, pitch, None)
        }
        _ => unreachable!("only hole tools come here"),
    };
    // The coolant's speed factor (calculator C1b).
    let vc = vc * speed_factor;
    let mut rpm = vc * 1000.0 / (PI * d);
    if rpm > machine.max_rpm {
        rpm = machine.max_rpm;
        notes.push(format!(
            "{} rpm is the machine's top speed: this {} mm tool runs at {} m/min instead of {}; the feed follows.",
            rpm_text(machine.max_rpm),
            short(d),
            short((PI * d * rpm / 1000.0).round()),
            short(vc.round())
        ));
    } else if rpm < machine.min_rpm {
        if tap {
            return Err(format!(
                "This tap should run at {} rpm, under the machine's slowest speed, {} rpm.",
                rpm_text(rpm.round()),
                rpm_text(machine.min_rpm)
            ));
        }
        rpm = machine.min_rpm;
        notes.push(format!(
            "{} rpm is the machine's slowest speed: this {} mm tool runs faster than the table's {} m/min, so it wears faster.",
            rpm_text(machine.min_rpm),
            short(d),
            short(vc.round())
        ));
    }
    let rpm = floor_to(rpm, 10.0).max(10.0);
    // A tap's feed is its pitch times the speed exactly: anything else
    // breaks it.
    let mut feed = if tap {
        per_rev * rpm
    } else {
        floor_to(per_rev * rpm, 1.0).max(1.0)
    };
    let mut per_rev = per_rev;
    // A hole is cut straight down: the Z axis's maximum counts too.
    let of_z = machine.max_feed_z.filter(|z| *z < machine.max_feed);
    let fastest = of_z.unwrap_or(machine.max_feed);
    if feed > fastest {
        if tap {
            let needed = rpm_text(feed.round());
            return Err(match of_z {
                Some(_) => format!(
                    "This tap needs {needed} mm/min, more than the machine's maximum Z feed."
                ),
                None => {
                    format!("This tap needs {needed} mm/min, more than the machine's fastest feed.")
                }
            });
        }
        feed = fastest;
        per_rev = feed / rpm;
        let most = rpm_text(fastest);
        notes.push(match of_z {
            Some(_) => format!(
                "{most} mm/min is the machine's maximum Z feed: the feed per turn is less than the table's."
            ),
            None => format!(
                "{most} mm/min is the machine's fastest feed: the feed per turn is less than the table's."
            ),
        });
    }
    let power = (!tap).then(|| {
        let vc_run = PI * d * rpm / 1000.0;
        let hm = per_rev / 2.0 * (59.0_f64).to_radians().sin();
        f_power(per_rev, vc_run, d, kc(row, hm))
    });
    if let (Some(p), Some(kw)) = (power, machine.power_kw.filter(|k| *k > 0.0))
        && p > POWER_SHARE * kw
    {
        notes.push(format!(
            "This takes {} kW, more than {} % of the spindle's {} kW: drill a smaller hole first.",
            short((p * 10.0).round() / 10.0),
            (POWER_SHARE * 100.0).round(),
            short(kw)
        ));
    }
    Ok(CalcResult {
        spindle_rpm: rpm,
        feed,
        plunge_feed: feed,
        stepdown: peck.map(|p| floor_to(p, 0.1).max(0.1)),
        stepover: None,
        vc: (PI * d * rpm / 1000.0 * 10.0).round() / 10.0,
        chip_load: (per_rev * 10_000.0).round() / 10_000.0,
        power_kw: power.map(|p| (p * 100.0).round() / 100.0),
        notes,
        shop: used_shop,
    })
}

/// A drill's power (kW): f vc D kc / 240e3.
fn f_power(per_rev: f64, vc: f64, d: f64, kc: f64) -> f64 {
    per_rev * vc * d * kc / (240.0e3 * EFFICIENCY)
}

#[cfg(test)]
#[path = "cutting_data_tests.rs"]
mod tests;
