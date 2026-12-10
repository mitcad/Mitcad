// SPDX-License-Identifier: MIT
//! Tool holders (the tool library's holders, TL6a): a milling tool's
//! holder as a revolved outline, for the simulation's picture and later
//! the holder's collision check. A holder turns with the spindle, so the
//! room it sweeps is exactly its largest radius at each height: the
//! revolved outline is its true shape for a check, not an approximation.
//!
//! The library holders are made from a spindle taper (BT30, BT40, BT50,
//! Tormach's TTS) and a system on its nose (ER collet chucks ER11 to ER50,
//! a DC16 slim collet chuck, APU13 and APU16 drill chucks) with a gauge
//! length: a name such as `BT40-ER32-70` gives one, any gauge length from
//! the shortest the parts fit in. [`standard_holders`] are the common ones.
//!
//! The outlines are envelopes from the standards' and catalogues' sizes,
//! never smaller than the steel: the nut (or a drill chuck's sleeve) at its
//! outside diameter, the body as wide as the nut, a 45° cone up to the
//! flange (a slim chuck straight up to it) and the flange as a whole cylinder up to the gauge line (its
//! gripper groove and drive slots filled).
//!
//! An outline is `[r, h]` points: `r` from the axis, `h` up from the
//! holder's nose (the face the tool's stick-out is measured from) to the
//! gauge line (the spindle's face) at the gauge length, starting and
//! ending on the axis.

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::toolpath::P3;

use crate::tool::fmt_mm;

/// What sits on the holder's nose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HolderKind {
    /// A collet chuck: a nut on the nose grips the collet.
    ColletChuck,
    /// A drill chuck: jaws in a sleeve.
    DrillChuck,
}

/// A spindle taper: its flange.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Taper {
    pub name: &'static str,
    /// The flange's outside diameter (mm); 0 for a taper without one.
    pub flange_diameter: f64,
    /// From the gauge line down to the flange's front face (mm).
    pub flange_height: f64,
    /// The systems the library has on it.
    pub systems: &'static [&'static str],
}

/// A system on a holder's nose: a collet's nut or a drill chuck's sleeve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NoseSystem {
    pub name: &'static str,
    pub kind: HolderKind,
    /// The nut's or the sleeve's outside diameter (mm).
    pub nose_diameter: f64,
    /// The nut's or the sleeve's length (mm).
    pub nose_length: f64,
    /// The smallest and largest shank it grips (mm).
    pub grips: [f64; 2],
    /// A slim chuck: as wide as its nose straight up to the flange (no
    /// cone), `nose_length` the whole length under the flange.
    pub slim: bool,
}

/// The tapers the library makes holders for.
pub const TAPERS: [Taper; 4] = [
    Taper {
        name: "BT30",
        flange_diameter: 46.0,
        flange_height: 22.0,
        systems: &["ER11", "ER16", "ER20", "ER25", "ER32", "APU13"],
    },
    Taper {
        name: "BT40",
        flange_diameter: 63.0,
        flange_height: 27.0,
        systems: &[
            "ER11", "ER16", "ER20", "ER25", "ER32", "ER40", "DC16", "APU13", "APU16",
        ],
    },
    Taper {
        name: "BT50",
        flange_diameter: 100.0,
        flange_height: 38.0,
        systems: &[
            "ER16", "ER20", "ER25", "ER32", "ER40", "ER50", "APU13", "APU16",
        ],
    },
    // Tormach's TTS: a straight shank in an R8 collet, its collar's face
    // at the spindle nose; the holder is as wide as its nut all the way.
    Taper {
        name: "TTS",
        flange_diameter: 0.0,
        flange_height: 0.0,
        systems: &["ER16", "ER20"],
    },
];

const fn collet(name: &'static str, d: f64, l: f64, min: f64, max: f64) -> NoseSystem {
    NoseSystem {
        name,
        kind: HolderKind::ColletChuck,
        nose_diameter: d,
        nose_length: l,
        grips: [min, max],
        slim: false,
    }
}

const fn slim(name: &'static str, d: f64, l: f64, min: f64, max: f64) -> NoseSystem {
    NoseSystem {
        slim: true,
        ..collet(name, d, l, min, max)
    }
}

const fn chuck(name: &'static str, d: f64, l: f64, min: f64, max: f64) -> NoseSystem {
    NoseSystem {
        name,
        kind: HolderKind::DrillChuck,
        nose_diameter: d,
        nose_length: l,
        grips: [min, max],
        slim: false,
    }
}

/// The systems the library puts on a taper's nose.
pub const SYSTEMS: [NoseSystem; 10] = [
    collet("ER11", 19.0, 18.0, 1.0, 7.0),
    collet("ER16", 32.0, 22.0, 1.0, 10.0),
    collet("ER20", 35.0, 25.0, 1.0, 13.0),
    collet("ER25", 42.0, 26.0, 1.0, 16.0),
    collet("ER32", 50.0, 30.0, 2.0, 20.0),
    collet("ER40", 63.0, 34.0, 3.0, 26.0),
    collet("ER50", 78.0, 42.0, 6.0, 34.0),
    // The shop's DC16 slim chucks on BT40 (user, 2026-12-08): Ø32 and 55
    // mm long under the flange.
    slim("DC16", 32.0, 55.0, 3.0, 16.0),
    chuck("APU13", 54.0, 60.0, 1.0, 13.0),
    chuck("APU16", 60.0, 70.0, 3.0, 16.0),
];

/// The common holders, in the order the library lists them: taper,
/// system and gauge length.
const STANDARD: [(&str, &str, f64); 31] = [
    ("BT30", "ER16", 60.0),
    ("BT30", "ER20", 60.0),
    ("BT30", "ER25", 60.0),
    ("BT30", "ER32", 60.0),
    ("BT30", "APU13", 100.0),
    ("BT40", "ER16", 70.0),
    ("BT40", "ER16", 100.0),
    ("BT40", "ER25", 70.0),
    ("BT40", "ER25", 100.0),
    ("BT40", "ER32", 70.0),
    ("BT40", "ER32", 100.0),
    ("BT40", "ER40", 70.0),
    ("BT40", "ER40", 100.0),
    ("BT40", "DC16", 82.0),
    ("BT40", "APU13", 110.0),
    ("BT40", "APU16", 120.0),
    ("BT50", "ER16", 100.0),
    ("BT50", "ER25", 100.0),
    ("BT50", "ER32", 100.0),
    ("BT50", "ER40", 100.0),
    ("BT50", "ER40", 150.0),
    ("BT50", "ER50", 100.0),
    ("BT50", "APU13", 130.0),
    ("BT50", "APU16", 140.0),
    ("TTS", "ER16", 48.0),
    ("TTS", "ER20", 52.0),
    // The smaller ER collets on the other tapers.
    ("BT40", "ER11", 100.0),
    ("BT40", "ER20", 70.0),
    ("BT50", "ER20", 100.0),
    ("BT30", "ER11", 60.0),
    ("BT40", "ER20", 100.0),
];

/// The longest gauge length the library makes (mm).
pub const MAX_GAUGE_LENGTH: f64 = 400.0;

/// A tool holder of the library.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Holder {
    /// `BT40-ER32-70`: taper, system and gauge length.
    pub name: String,
    pub taper: String,
    pub system: String,
    pub kind: HolderKind,
    /// From the nose's face up to the gauge line (mm).
    pub gauge_length: f64,
    /// The smallest and largest shank it grips (mm).
    pub grips: [f64; 2],
    /// The nut's or the drill chuck's sleeve's length (mm), the part a
    /// picture may draw apart.
    pub nose_length: f64,
    /// The revolved outline (the module's documentation).
    pub profile: Vec<[f64; 2]>,
}

impl Holder {
    /// Why a shank of `diameter` (mm) does not fit, in words; none when it
    /// does.
    pub fn fit(&self, diameter: f64) -> Option<String> {
        let [min, max] = self.grips;
        if diameter < min - 1e-9 || diameter > max + 1e-9 {
            Some(format!(
                "{} grips shanks of {} to {} mm, not {} mm.",
                self.name,
                fmt_mm(min),
                fmt_mm(max),
                fmt_mm(diameter)
            ))
        } else {
            None
        }
    }

    /// The largest radius of the outline (mm).
    pub fn radius(&self) -> f64 {
        self.profile.iter().fold(0.0, |m, p| m.max(p[0]))
    }
}

fn taper(name: &str) -> Option<&'static Taper> {
    TAPERS.iter().find(|t| t.name == name)
}

fn system(name: &str) -> Option<&'static NoseSystem> {
    SYSTEMS.iter().find(|s| s.name == name)
}

/// The shortest gauge length a system fits on a taper (mm): its nose, the
/// cone up to the flange and the flange.
pub fn min_gauge_length(taper: &Taper, system: &NoseSystem) -> f64 {
    let cone = if taper.flange_height > 0.0 && !system.slim {
        ((taper.flange_diameter - system.nose_diameter) / 2.0).max(0.0)
    } else {
        0.0
    };
    system.nose_length + cone + taper.flange_height
}

/// The outline of a system on a taper at a gauge length (the module's
/// documentation); the gauge length is at least [`min_gauge_length`].
fn outline(taper: &Taper, system: &NoseSystem, gauge: f64) -> Vec<[f64; 2]> {
    let rn = system.nose_diameter / 2.0;
    let mut p = vec![[0.0, 0.0], [rn, 0.0]];
    if taper.flange_height > 0.0 {
        let rf = taper.flange_diameter / 2.0;
        let front = gauge - taper.flange_height;
        if rf > rn && !system.slim {
            // The body as wide as the nut, then 45° out to the flange.
            p.push([rn, front - (rf - rn)]);
        } else {
            // A slim chuck, or a nut wider than the flange: the body
            // steps out or in at it.
            p.push([rn, front]);
        }
        p.push([rf, front]);
        p.push([rf, gauge]);
    } else {
        p.push([rn, gauge]);
    }
    p.push([0.0, gauge]);
    p.dedup_by(|b, a| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    p
}

/// A holder of the library from its taper, system and gauge length.
pub fn make_holder(taper_name: &str, system_name: &str, gauge: f64) -> Result<Holder, String> {
    let t = taper(taper_name).ok_or_else(|| {
        format!(
            "{taper_name} is not a spindle taper of the holder library ({}).",
            TAPERS.map(|t| t.name).join(", ")
        )
    })?;
    let s = system(system_name)
        .filter(|s| t.systems.contains(&s.name))
        .ok_or_else(|| {
            format!(
                "The holder library has no {system_name} on {}: it has {}.",
                t.name,
                t.systems.join(", ")
            )
        })?;
    let min = min_gauge_length(t, s);
    if !(gauge.is_finite() && gauge >= min - 1e-9 && gauge <= MAX_GAUGE_LENGTH) {
        return Err(format!(
            "A {} {} holder needs a gauge length of {} to {} mm.",
            t.name,
            s.name,
            fmt_mm(min),
            fmt_mm(MAX_GAUGE_LENGTH)
        ));
    }
    Ok(Holder {
        name: format!("{}-{}-{}", t.name, s.name, fmt_mm(gauge)),
        taper: t.name.to_owned(),
        system: s.name.to_owned(),
        kind: s.kind,
        gauge_length: gauge,
        grips: s.grips,
        nose_length: s.nose_length,
        profile: outline(t, s, gauge),
    })
}

/// The common holders ([`STANDARD`]'s order, by taper).
pub fn standard_holders() -> Vec<Holder> {
    let mut list: Vec<Holder> = STANDARD
        .iter()
        .filter_map(|(t, s, g)| make_holder(t, s, *g).ok())
        .collect();
    let rank = |h: &Holder| TAPERS.iter().position(|t| t.name == h.taper);
    let order = |h: &Holder| SYSTEMS.iter().position(|s| s.name == h.system);
    list.sort_by(|a, b| {
        (rank(a), order(a))
            .cmp(&(rank(b), order(b)))
            .then(a.gauge_length.total_cmp(&b.gauge_length))
    });
    list
}

/// The library holder a name gives (`BT40-ER32-70`, `bt40 er32 70mm`, `BT
/// 40 ER 32`): a taper, a nose system and a gauge length in millimetres,
/// or without the gauge length the first of the common holders' for that
/// taper and system, else the shortest rounded up to 5 mm. None when the
/// name is not written so (another holder named in words, such as `BT40
/// shell mill arbor`); refused in words when it is but the library makes
/// no such holder (a system not on that taper, a gauge length too short).
pub fn library_holder(name: &str) -> Option<Result<Holder, String>> {
    let mut tokens: Vec<String> = name
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '/'))
        .filter(|t| !t.is_empty())
        .map(str::to_uppercase)
        .collect();
    // "BT 40" and "ER 32": a prefix and its number written apart.
    let mut i = 0;
    while i + 1 < tokens.len() {
        let prefix = matches!(tokens[i].as_str(), "BT" | "ER" | "DC" | "APU");
        if prefix && tokens[i + 1].chars().all(|c| c.is_ascii_digit()) {
            let number = tokens.remove(i + 1);
            tokens[i].push_str(&number);
        }
        i += 1;
    }
    if !(2..=3).contains(&tokens.len()) {
        return None;
    }
    let t = taper(&tokens[0])?;
    let s = system(&tokens[1])?;
    let gauge = match tokens.get(2) {
        Some(text) => text
            .strip_suffix("MM")
            .unwrap_or(text)
            .parse::<f64>()
            .ok()?,
        None => first_gauge(t, s),
    };
    Some(make_holder(t.name, s.name, gauge))
}

/// The gauge length of the first common holder of a taper and system;
/// else the shortest the parts fit in, rounded up to 5 mm.
fn first_gauge(t: &Taper, s: &NoseSystem) -> f64 {
    STANDARD
        .iter()
        .find(|(tn, sn, _)| *tn == t.name && *sn == s.name)
        .map_or_else(|| (min_gauge_length(t, s) / 5.0).ceil() * 5.0, |h| h.2)
}

/// The most triangles a holder made from a part keeps for its picture.
pub const MAX_PART_HOLDER_TRIANGLES: usize = 100_000;

/// A holder made from a part (TL6b): the user's own model of a holder,
/// placed as it sits in the spindle (the axis on Z, the gauge line on the
/// XY plane, the holder hanging down along -Z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartHolder {
    /// From the nose's face (the part's lowest point) up to the gauge line
    /// (mm).
    pub gauge_length: f64,
    /// The revolved outline below the gauge line, as a library holder's
    /// (`[r, h]`, h up from the nose's face, from the axis to the axis).
    pub outline: Vec<[f64; 2]>,
    /// The part's triangles for the picture, in the outline's frame (h
    /// up from the nose's face; what is above the gauge line, a taper or
    /// a pull stud, is kept).
    pub mesh: HolderMesh,
}

/// A holder's picture: vertices (mm) and triangles of their indices.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HolderMesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// A holder from a part's mesh (TL6b): the part as it sits in the spindle
/// (a part drawn the other way up, all of it above the gauge line, is
/// turned over about X), its revolved outline below the gauge line, never
/// smaller than the mesh's vertices (meshed within `deviation` mm), and
/// the mesh for the picture. Refused in words when the part is not round
/// about Z, has nothing below the gauge line or has too many triangles.
pub fn holder_from_mesh(
    vertices: &[P3],
    triangles: &[[u32; 3]],
    deviation: f64,
) -> Result<PartHolder, CamError> {
    if triangles.is_empty()
        || triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= vertices.len())
        || vertices.iter().flatten().any(|v| !v.is_finite())
    {
        return Err(CamError::new(
            "The holder's body has no mesh that can be read.",
        ));
    }
    if triangles.len() > MAX_PART_HOLDER_TRIANGLES {
        return Err(CamError::new(format!(
            "The holder's body has {} triangles: at most {MAX_PART_HOLDER_TRIANGLES} are kept for its picture.",
            triangles.len()
        )));
    }
    let used = || triangles.iter().flatten().map(|&i| vertices[i as usize]);
    let lowest = used().map(|v| v[2]).fold(f64::INFINITY, f64::min);
    let highest = used().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max);
    // All of it above the gauge line: drawn nose up, turned over.
    let turned = lowest > -GAUGE_EPS && highest > GAUGE_EPS;
    let placed: Vec<P3> = vertices
        .iter()
        .map(|v| if turned { [v[0], -v[1], -v[2]] } else { *v })
        .collect();
    let gauge = if turned { highest } else { -lowest };
    if gauge <= GAUGE_EPS {
        return Err(CamError::new(
            "The holder's body has nothing below the gauge line: model it with the gauge line on the XY plane and the holder down along -Z.",
        ));
    }
    let sections = crate::spindle::revolved_sections(&placed, triangles, deviation).ok_or_else(|| {
        CamError::new(
            "The holder's body is not round about the Z axis: a holder turns with the spindle, so model it about Z with the gauge line on the XY plane.",
        )
    })?;
    // The slices below the gauge line, cut at it; h up from the nose.
    let mut outline: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    for f in &sections {
        if f.z0 >= -GAUGE_EPS {
            break;
        }
        let (z1, r1) = if f.z1 > 0.0 {
            (0.0, f.r0 + (f.r1 - f.r0) * (0.0 - f.z0) / (f.z1 - f.z0))
        } else {
            (f.z1, f.r1)
        };
        outline.push([f.r0, f.z0 + gauge]);
        outline.push([r1, z1 + gauge]);
    }
    let top = outline.last().map_or(0.0, |p| p[1]);
    if top < gauge - GAUGE_EPS {
        // A gap up to the gauge line (nothing there): closed on the axis.
        outline.push([0.0, top]);
    }
    outline.push([0.0, gauge]);
    outline.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    let mesh = HolderMesh {
        vertices: placed
            .iter()
            .map(|v| [v[0] as f32, v[1] as f32, (v[2] + gauge) as f32])
            .collect(),
        triangles: triangles.to_vec(),
    };
    Ok(PartHolder {
        gauge_length: gauge,
        outline,
        mesh,
    })
}

/// Heights within this of the gauge line are on it (mm).
const GAUGE_EPS: f64 = 1e-6;

#[cfg(test)]
#[path = "holder_tests.rs"]
mod tests;
