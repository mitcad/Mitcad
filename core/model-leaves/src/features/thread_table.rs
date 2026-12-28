// SPDX-License-Identifier: MIT
//! Screw thread sizes from `core/model-leaves/data/threads.json`: designations
//! such as `M10x1.5`, `M10` (the coarse pitch; ISO 261's pitches, and after
//! them the fine pitches of optics `M42x1`, `M50x0.75`, …, mitcad#3869,
//! and `M36x1`, mitcad#3908; and the finer pitches of ISO 261's clause 5.4,
//! `M10x0.5`, `M50x1`, `M160x2`, …, mitcad#7006),
//! `1/4-20 UNC`, `1/4-20 BSW`,
//! `G 1/4` and `1/4-18 NPT`, with the basic dimensions of the standard's
//! profile, in millimetres: the 60-degree profile of ISO 68-1 (ISO metric
//! and Unified), the 55-degree Whitworth profile (BSW, BSF and the parallel
//! pipe threads G of ISO 228-1, with G 1 3/8, G 3 1/4 and G 3 3/4 of the
//! older British Standard Pipe series, mitcad#3569, and G 2 3/8, which no
//! standard defines, derived from a pipe fitting supplier's chart by the
//! Whitworth profile, mitcad#3676), the taper pipe
//! threads tapered 1:16 on the diameter (mitcad#733): NPT's 60-degree
//! profile (ASME B1.20.1, its size at the pipe's outside diameter) and
//! the 55-degree one of ISO 7-1 (`R 1/2` external, `Rc 1/2` internal),
//! ISO 7-1's parallel internal pipe threads (`Rp 1/2`, mitcad#6297), the
//! tyre valve threads of ISO 4570 (`5V1`, `8V1`; the 60-degree profile)
//! and the metric trapezoidal threads of ISO 2904 (`Tr8x1.5`, a
//! multi-start one by its lead and pitch `Tr10x4(P2)`; the 30-degree
//! profile of ISO 2901). A custom thread
//! (mitcad#893) is not in the table: its major diameter and pitch are given
//! ([`ThreadData::custom`]), on the 60-degree profile, or on the profile of
//! the standard it is based on ([`ThreadBasis`], mitcad#4503:
//! [`ThreadData::custom_on`]), with a designation of its own.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The thread standards (the thread types `ISO Metric profile`, `ANSI
/// Unified Screw Threads`, British Standard Whitworth and NPT).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadStandard {
    #[default]
    IsoMetric,
    Unified,
    /// British Standard Whitworth (BSW), Fine (BSF) and Pipe (G, parallel):
    /// the 55-degree profile (mitcad#4), modelled with flat crests and
    /// roots (mitcad#3606).
    Whitworth,
    /// American National Standard taper pipe threads (mitcad#4), tapered
    /// 1:16 on the diameter (mitcad#733).
    Npt,
    /// Tyre valve threads (ISO 4570): `5V1`, `8V1`, … (mitcad#59).
    TyreValve,
    /// Metric forming (tapping) screw threads (ISO 1478): `ST3.5x1.3`. The
    /// 60-degree profile; a modelled one takes its diameters from the
    /// design that stores them.
    FormingScrew,
    /// Metric trapezoidal threads (ISO 2904): `Tr8x1.5`, multi-start
    /// `Tr10x4(P2)` (lead 4, pitch 2), the lead screws of linear drives
    /// (mitcad#449). The 30-degree profile, modelled with the crest
    /// clearance of ISO 2901 (mitcad#893).
    Trapezoidal,
    /// ISO 7-1 taper pipe threads (BSPT): `R 1/2` external, `Rc 1/2`
    /// internal, the 55-degree profile tapered 1:16 on the diameter
    /// (mitcad#733); modelled only tapered, with flat crests and roots
    /// (mitcad#3606).
    IsoTaper,
    /// ISO 7-1's parallel internal pipe threads (mitcad#6297): `Rp 1/2`,
    /// the 55-degree profile at `Rc`'s gauge diameters without the taper.
    /// Internal only: the outside thread that goes into it is the taper
    /// `R` of [`Self::IsoTaper`].
    IsoParallel,
    /// A thread of a major diameter and pitch of one's own (mitcad#893):
    /// not in the table, the 60-degree profile of ISO 68-1 at that size
    /// (3D-printed parts often want a longer pitch than any standard has).
    /// The feature gives the size (`custom`); no designation, no classes.
    /// Since mitcad#4503 the size may be based on another standard's
    /// profile ([`ThreadBasis`]), and have a designation and a class of
    /// that standard, both only labels.
    Custom,
}

/// Basic dimensions of a thread size.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadData {
    pub standard: ThreadStandard,
    /// The standard whose profile rules the size follows (its depths, its
    /// flank angle, a trapezoidal thread's crest clearance, a Whitworth
    /// thread's rounding): its own standard, a custom thread's basis
    /// (mitcad#4503; ISO metric for a custom thread without one).
    pub family: ThreadStandard,
    /// The canonical designation: `M10x1.5`, `1/4-20 UNC`.
    pub designation: String,
    /// The basic major diameter D (NPT: the pipe's outside diameter).
    pub major: f64,
    pub pitch: f64,
    /// The basic minor diameter D1 = D - 2 h: the crests of an internal
    /// thread, the bore of a tapped hole.
    pub minor: f64,
    /// The basic pitch diameter D2 = D - h.
    pub pitch_diameter: f64,
    /// The basic profile's radial depth h: 5H/8 = 0.541266 P of the
    /// 60-degree profile (ISO 68-1), 0.640327 P of the Whitworth profile,
    /// 0.8 P of the taper pipe profile.
    pub depth: f64,
    /// A taper pipe thread's taper (mitcad#733); None for a straight one.
    pub taper: Option<Taper>,
    /// The number of starts its designation gives (a multi-start
    /// trapezoidal thread's lead over its pitch, `Tr10x4(P2)`: 2); 1
    /// otherwise (mitcad#893).
    pub starts: u32,
}

/// The taper of a taper pipe thread (NPT, ISO 7-1; mitcad#733): its
/// diameters change by `per_length` per length along the axis (1/16), and
/// where a thread starts (an internal thread at its opening, an external
/// one at its free, small end) its pitch diameter is `internal_start` or
/// `external_start`, its major and minor diameters `depth` above and below
/// that.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Taper {
    pub per_length: f64,
    /// NPT's E1 = E0 + L1/16 at the hand-tight plane; ISO 7-1's gauge
    /// diameter less h at the gauge plane, at the opening of an `Rc`
    /// thread.
    pub internal_start: f64,
    /// NPT's E0; ISO 7-1's gauge diameter less h, less the gauge length's
    /// taper.
    pub external_start: f64,
    /// The internal thread's length a tap drill serves: NPT's effective
    /// thread length L2 = (0.8 D + 6.8) P, ISO 7-1's gauge length.
    pub length: f64,
}

/// The taper of every taper pipe thread: 1:16 on the diameter.
pub const PIPE_TAPER: f64 = 1.0 / 16.0;

/// A straight thread's tap drill: its major diameter less its pitch (an
/// M8's 6.75 mm). For a thread known only by its sizes, such as a tap's;
/// one with its data asks [`ThreadData::tap_drill`].
pub fn straight_tap_drill(major: f64, pitch: f64) -> f64 {
    major - pitch
}

impl ThreadData {
    /// A taper pipe thread's diameters where it starts (major, minor,
    /// pitch; see [`Taper`]); None for a straight thread.
    pub fn taper_start(&self, internal: bool) -> Option<(f64, f64, f64)> {
        let taper = self.taper?;
        let pitch = if internal {
            taper.internal_start
        } else {
            taper.external_start
        };
        Some((pitch + self.depth, pitch - self.depth, pitch))
    }

    /// The drill a hole tapped with this thread is drilled with first: a
    /// straight thread's major diameter less its pitch
    /// ([`straight_tap_drill`]), a taper pipe thread's internal minor
    /// diameter `length` into it (0.6879 in for 1/2-14 NPT). The one rule
    /// of the Hole panel and of CAM (mitcad#7220).
    pub fn tap_drill(&self) -> f64 {
        match (self.taper, self.taper_start(true)) {
            (Some(taper), Some((_, minor, _))) => minor - taper.length * taper.per_length,
            _ => straight_tap_drill(self.major, self.pitch),
        }
    }

    /// The diameters (major, minor, pitch) of a modelled thread's profile
    /// of this size on an internal or an external face when none are
    /// given: the basic ones, but for a trapezoidal thread ISO 2901's
    /// design profile with its crest clearance `ac` (mitcad#893): an
    /// external thread's root d3 = d - 2 (H1 + ac), an internal thread's
    /// root D4 = d + 2 ac, the crests and the pitch diameter the basic
    /// ones, so that a nut and a screw of a size clear each other at the
    /// roots. A custom thread based on the trapezoidal profile has it too
    /// (mitcad#4503), applied once.
    pub fn profile(&self, internal: bool) -> (f64, f64, f64) {
        if self.family != ThreadStandard::Trapezoidal {
            return (self.major, self.minor, self.pitch_diameter);
        }
        let ac = trapezoidal_crest_clearance(self.pitch);
        if internal {
            (self.major + 2.0 * ac, self.minor, self.pitch_diameter)
        } else {
            (self.major, self.minor - 2.0 * ac, self.pitch_diameter)
        }
    }

    /// The flanks' angle to the radial direction, radians: half the
    /// profile's included angle (30 degrees for the 60-degree profile, 15
    /// for the trapezoidal one, 27.5 for the 55-degree Whitworth one; a
    /// custom thread's basis's, mitcad#4503).
    pub fn flank_angle(&self) -> f64 {
        self.family.flank_angle()
    }

    /// A custom thread's size (mitcad#893): a major diameter and a pitch of
    /// one's own on the 60-degree profile of ISO 68-1 (D1 = D - 5H/4, D2 =
    /// D - 3H/4), designated `<major>x<pitch>` (`12x3`). The pitch must
    /// leave the profile a minor diameter (P < 0.9238 D).
    pub fn custom(major: f64, pitch: f64) -> Result<Self, String> {
        Self::custom_on(ThreadBasis::IsoMetric, major, pitch, "")
    }

    /// A custom thread's size on the profile of the standard it is based on
    /// (mitcad#4503): the basis's formulas at the given major diameter and
    /// pitch (`ThreadData::new`), its flank angle, a trapezoidal basis's
    /// crest clearance ([`ThreadData::profile`]) and a Whitworth basis's
    /// rounding; the ISO metric basis is [`ThreadData::custom`]'s 60-degree
    /// profile. The size is never looked up by its designation, which is
    /// only its name: `designation` without its outer spaces when it is not
    /// empty, else `<major>x<pitch>` (`12x3`). The pitch must leave the
    /// basis's profile a core past its allowances.
    pub fn custom_on(
        basis: ThreadBasis,
        major: f64,
        pitch: f64,
        designation: &str,
    ) -> Result<Self, String> {
        let data = Self::custom_with_profile(basis, major, pitch, designation)?;
        if !data.has_core() {
            return Err(match basis {
                ThreadBasis::IsoMetric | ThreadBasis::Unified => format!(
                    "a custom thread's pitch of {pitch} mm is too coarse for its diameter of \
                     {major} mm: the 60-degree profile leaves no core (the pitch must be under \
                     {:.4} mm)",
                    major / (1.25 * 3f64.sqrt() / 2.0)
                ),
                ThreadBasis::Whitworth => format!(
                    "a custom thread's pitch of {pitch} mm is too coarse for its diameter of \
                     {major} mm: the Whitworth profile leaves no core (the pitch must be under \
                     {:.4} mm)",
                    major / (2.0 * WHITWORTH_DEPTH)
                ),
                ThreadBasis::Trapezoidal => format!(
                    "a custom thread's pitch of {pitch} mm is too coarse for its diameter of \
                     {major} mm: the trapezoidal profile with its crest clearance leaves no core"
                ),
            });
        }
        Ok(data)
    }

    /// Whether the size's calculated profile leaves a core: its basic minor
    /// diameter and the deepest root, an external thread's, below that by a
    /// trapezoidal thread's crest clearance, are above zero. Only a custom
    /// thread that gives its profile's diameters may be without
    /// ([`ThreadData::custom_with_profile`]).
    pub fn has_core(&self) -> bool {
        let (_, root, _) = self.profile(false);
        self.minor > 0.0 && root > 0.0
    }

    /// [`ThreadData::custom_on`] for a thread that gives the diameters of
    /// its profile itself (mitcad#7288): the major diameter is then the
    /// basic size's only and the calculated profile is not cut, so the
    /// pitch may be too coarse for it. Its `minor` and `pitch_diameter` are
    /// no diameters of anything then ([`ThreadData::has_core`]).
    pub fn custom_with_profile(
        basis: ThreadBasis,
        major: f64,
        pitch: f64,
        designation: &str,
    ) -> Result<Self, String> {
        if !(major.is_finite() && major > 0.0) {
            return Err(format!(
                "a custom thread's major diameter must be greater than zero, got {major}"
            ));
        }
        if !(pitch.is_finite() && pitch > 0.0) {
            return Err(format!(
                "a custom thread's pitch must be greater than zero, got {pitch}"
            ));
        }
        let designation = match designation.trim() {
            "" => format!("{}x{}", short(major), short(pitch)),
            given => given.to_owned(),
        };
        let mut data = Self::new(basis.standard(), designation, major, pitch);
        data.standard = ThreadStandard::Custom;
        Ok(data)
    }
}

/// The Whitworth profile's depth h in pitches (0.640327 P).
const WHITWORTH_DEPTH: f64 = 0.640_327;

/// The standard a custom thread is based on (mitcad#4503, the panels'
/// Based On): it gives the thread its profile's rules (the depths, the
/// flank angle, a trapezoidal thread's crest clearance, a Whitworth
/// thread's Rounded Crests and Roots) and its class labels. ISO metric
/// without (custom threads saved before, whose 60-degree profile it is).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadBasis {
    #[default]
    IsoMetric,
    Unified,
    Whitworth,
    Trapezoidal,
}

impl ThreadBasis {
    /// The bases in the order the panels offer them, ISO metric first.
    pub const ALL: [Self; 4] = [
        Self::IsoMetric,
        Self::Unified,
        Self::Whitworth,
        Self::Trapezoidal,
    ];

    /// The standard whose rules and classes it takes.
    pub fn standard(self) -> ThreadStandard {
        match self {
            Self::IsoMetric => ThreadStandard::IsoMetric,
            Self::Unified => ThreadStandard::Unified,
            Self::Whitworth => ThreadStandard::Whitworth,
            Self::Trapezoidal => ThreadStandard::Trapezoidal,
        }
    }

    /// Whether it is the default, ISO metric (not written to a design).
    pub fn is_iso(&self) -> bool {
        *self == Self::IsoMetric
    }

    /// The designation the panels' Use Suggested Designation fills in from
    /// a major diameter and a pitch (mm): `M10x0.5` on the ISO metric
    /// basis, `Tr12x3` on the trapezoidal one; none on the Unified and the
    /// Whitworth basis, whose designations name inch sizes and series.
    pub fn suggested_designation(self, major: f64, pitch: f64) -> Option<String> {
        if !(major.is_finite() && major > 0.0 && pitch.is_finite() && pitch > 0.0) {
            return None;
        }
        let prefix = self.designation_prefix()?;
        Some(format!("{prefix}{}x{}", short(major), short(pitch)))
    }

    /// What a suggested designation starts with, before `<major>x<pitch>`
    /// in millimetres with up to four decimals: `M`, `Tr`; none where none
    /// is suggested.
    pub fn designation_prefix(self) -> Option<&'static str> {
        match self {
            Self::IsoMetric => Some("M"),
            Self::Trapezoidal => Some("Tr"),
            Self::Unified | Self::Whitworth => None,
        }
    }
}

/// The most characters a custom thread's designation may have
/// (mitcad#4503).
pub const MAX_DESIGNATION_CHARS: usize = 128;

/// Checks a custom thread's designation (mitcad#4503): one line of text
/// without control characters, at most [`MAX_DESIGNATION_CHARS`] characters
/// without its outer spaces (which a command takes off). Its case is kept;
/// nothing is read from it.
pub fn check_designation(text: &str) -> Result<(), String> {
    if text.chars().any(char::is_control) {
        return Err(
            "a thread's designation must be one line of text without control characters".to_owned(),
        );
    }
    let count = text.trim().chars().count();
    if count > MAX_DESIGNATION_CHARS {
        return Err(format!(
            "a thread's designation may have at most {MAX_DESIGNATION_CHARS} characters, got \
             {count}"
        ));
    }
    Ok(())
}

/// A length as a designation writes it: up to four decimals, no trailing
/// zeros (`12`, `2.5`, `1.3333`).
fn short(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// ISO 2901's crest clearance `ac` of a trapezoidal thread's pitch: 0.15
/// mm for P 1.5, 0.25 mm for P 2 to 5, 0.5 mm for P 6 to 12, 1 mm for P 14
/// to 44 (mitcad#893).
pub fn trapezoidal_crest_clearance(pitch: f64) -> f64 {
    if pitch < 1.75 {
        0.15
    } else if pitch < 5.5 {
        0.25
    } else if pitch < 13.0 {
        0.5
    } else {
        1.0
    }
}

impl ThreadData {
    fn new(standard: ThreadStandard, designation: String, major: f64, pitch: f64) -> Self {
        // ISO 68-1: D1 = D - 5H/4, D2 = D - 3H/4, the depth 5H/8; the
        // other profiles are as deep as the pitch diameter is below D.
        let (below_minor, below_pitch, depth) = match standard {
            ThreadStandard::IsoMetric
            | ThreadStandard::Unified
            | ThreadStandard::TyreValve
            | ThreadStandard::FormingScrew
            | ThreadStandard::Custom => {
                let h = 3f64.sqrt() / 2.0 * pitch;
                (1.25 * h, 0.75 * h, 0.625 * h)
            }
            ThreadStandard::Whitworth | ThreadStandard::IsoTaper | ThreadStandard::IsoParallel => {
                let h = WHITWORTH_DEPTH * pitch;
                (2.0 * h, h, h)
            }
            ThreadStandard::Npt => {
                let h = 0.8 * pitch;
                (2.0 * h, h, h)
            }
            // ISO 2901's basic profile: H1 = P/2, D1 = d - P, D2 = d - P/2.
            ThreadStandard::Trapezoidal => (pitch, 0.5 * pitch, 0.5 * pitch),
        };
        Self {
            standard,
            family: standard,
            designation,
            major,
            pitch,
            minor: major - below_minor,
            pitch_diameter: major - below_pitch,
            depth,
            taper: None,
            starts: 1,
        }
    }
}

#[derive(Deserialize)]
struct Table {
    iso_metric: IsoTable,
    unified: UnifiedTable,
    whitworth: WhitworthTable,
    npt: NptTable,
    iso_taper: IsoTaperTable,
    tyre_valve: TyreValveTable,
    forming_screw: IsoTable,
    trapezoidal: IsoTable,
}

#[derive(Deserialize)]
struct TyreValveTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<TyreValveSize>,
}

#[derive(Deserialize)]
struct TyreValveSize {
    /// The designation, `5V1`.
    size: String,
    d: f64,
    pitch: f64,
}

#[derive(Deserialize)]
struct WhitworthTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<WhitworthSize>,
    /// The parallel pipe threads (G).
    pipe: Vec<PipeSize>,
}

#[derive(Deserialize)]
struct WhitworthSize {
    size: String,
    d_in: f64,
    #[serde(rename = "BSW")]
    bsw: Option<f64>,
    #[serde(rename = "BSF")]
    bsf: Option<f64>,
}

#[derive(Deserialize)]
struct PipeSize {
    size: String,
    /// The major diameter, millimetres.
    d: f64,
    tpi: f64,
}

#[derive(Deserialize)]
struct NptTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<NptSize>,
}

#[derive(Deserialize)]
struct NptSize {
    size: String,
    /// The pipe's outside diameter, inches.
    d_in: f64,
    tpi: f64,
    /// The hand-tight engagement L1, inches.
    l1_in: f64,
}

#[derive(Deserialize)]
struct IsoTaperTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<IsoTaperSize>,
}

#[derive(Deserialize)]
struct IsoTaperSize {
    size: String,
    /// The gauge diameter: the major diameter at the gauge plane, mm.
    d: f64,
    tpi: f64,
    /// The gauge length, mm.
    gauge_length: f64,
}

#[derive(Deserialize)]
struct IsoTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<IsoSize>,
}

#[derive(Deserialize)]
struct IsoSize {
    d: f64,
    /// The coarse pitch first.
    pitches: Vec<f64>,
    /// Those of `pitches` that ISO 261's clause 5.4 added (mitcad#7006; see
    /// [`by_clause_5_4`]).
    #[serde(default)]
    clause_5_4: Vec<f64>,
}

#[derive(Deserialize)]
struct UnifiedTable {
    classes_external: Vec<String>,
    classes_internal: Vec<String>,
    sizes: Vec<UnifiedSize>,
}

#[derive(Deserialize)]
struct UnifiedSize {
    size: String,
    d_in: f64,
    #[serde(rename = "UNC")]
    unc: Option<f64>,
    #[serde(rename = "UNF")]
    unf: Option<f64>,
    #[serde(rename = "UNEF")]
    unef: Option<f64>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/threads.json"))
            .expect("the thread table is valid JSON")
    })
}

const INCH: f64 = 25.4;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(1.0)
}

/// Whether a size is one of the finer ISO metric pitches of ISO 261's
/// clause 5.4 (mitcad#7006). They are sizes like the others, but what is
/// worked out from the table for a thread that does not name one stays as
/// it was before them: a scaled copy's size ([`size_at_most`]) and a custom
/// thread's name ([`custom_name`]).
fn by_clause_5_4(data: &ThreadData) -> bool {
    data.standard == ThreadStandard::IsoMetric
        && table()
            .iso_metric
            .sizes
            .iter()
            .any(|s| same(s.d, data.major) && s.clause_5_4.iter().any(|p| same(*p, data.pitch)))
}

/// A trapezoidal designation: `Tr8x1.5`, `Tr 8 x 1.5`, `Tr8` (the
/// preferred pitch), multi-start `Tr10x4(P2)` or `Tr10x4P2` (lead 4,
/// pitch 2): the diameter, the lead and the pitch.
fn trapezoidal_parts(text: &str) -> Option<(f64, Option<f64>, Option<f64>)> {
    let text = text.trim();
    let rest = match text.get(..2) {
        Some(prefix) if prefix.eq_ignore_ascii_case("Tr") => text[2..].trim(),
        _ => return None,
    };
    let Some((size, pitch)) = rest.split_once(['x', 'X', '×']) else {
        return Some((rest.parse().ok()?, None, None));
    };
    let d: f64 = size.trim().parse().ok()?;
    match pitch.split_once(['P', 'p']) {
        Some((lead, pitch)) => {
            let lead = lead.trim().trim_end_matches('(').trim();
            let pitch = pitch.trim().trim_end_matches(')').trim();
            Some((d, Some(lead.parse().ok()?), Some(pitch.parse().ok()?)))
        }
        None => Some((d, Some(pitch.trim().parse().ok()?), None)),
    }
}

/// The size of a designation, or why there is none.
pub fn lookup(standard: ThreadStandard, designation: &str) -> Result<ThreadData, String> {
    let unknown = || format!("no {} thread {designation}", standard_name(standard));
    match standard {
        ThreadStandard::IsoMetric => {
            let text = designation.trim();
            let rest = text
                .strip_prefix('M')
                .or_else(|| text.strip_prefix('m'))
                .ok_or_else(unknown)?;
            let (size, pitch) = match rest.split_once(['x', 'X', '×']) {
                Some((size, pitch)) => (size.trim(), Some(pitch.trim())),
                None => (rest.trim(), None),
            };
            let d: f64 = size.parse().map_err(|_| unknown())?;
            let entry = table()
                .iso_metric
                .sizes
                .iter()
                .find(|s| same(s.d, d))
                .ok_or_else(unknown)?;
            let p = match pitch {
                None => entry.pitches[0],
                Some(pitch) => {
                    let p: f64 = pitch.parse().map_err(|_| unknown())?;
                    *entry
                        .pitches
                        .iter()
                        .find(|q| same(**q, p))
                        .ok_or_else(unknown)?
                }
            };
            Ok(ThreadData::new(standard, format!("M{d}x{p}"), d, p))
        }
        ThreadStandard::FormingScrew => {
            // `ST3.5x1.3`; designs also store it without the `ST`
            // (`2.9x1.4`) and a size alone (`ST3.5`) takes its first pitch.
            let text = designation.trim();
            let rest = match text.get(..2) {
                Some(prefix) if prefix.eq_ignore_ascii_case("ST") => &text[2..],
                _ => text,
            };
            let (size, pitch) = match rest.split_once(['x', 'X', '×']) {
                Some((size, pitch)) => (size.trim(), Some(pitch.trim())),
                None => (rest.trim(), None),
            };
            let d: f64 = size.parse().map_err(|_| unknown())?;
            let entry = table()
                .forming_screw
                .sizes
                .iter()
                .find(|s| same(s.d, d))
                .ok_or_else(unknown)?;
            let p = match pitch {
                None => entry.pitches[0],
                Some(pitch) => {
                    let p: f64 = pitch.parse().map_err(|_| unknown())?;
                    *entry
                        .pitches
                        .iter()
                        .find(|q| same(**q, p))
                        .ok_or_else(unknown)?
                }
            };
            Ok(ThreadData::new(standard, format!("ST{d}x{p}"), d, p))
        }
        ThreadStandard::Unified => {
            let text = designation.trim();
            let (thread, series) = text.rsplit_once(' ').ok_or_else(unknown)?;
            let (size, tpi) = thread.rsplit_once('-').ok_or_else(unknown)?;
            let tpi: f64 = tpi.trim().parse().map_err(|_| unknown())?;
            let entry = table()
                .unified
                .sizes
                .iter()
                .find(|s| s.size == size.trim())
                .ok_or_else(unknown)?;
            let listed = match series.trim() {
                "UNC" => entry.unc,
                "UNF" => entry.unf,
                "UNEF" => entry.unef,
                _ => None,
            };
            if !listed.is_some_and(|t| same(t, tpi)) {
                return Err(unknown());
            }
            Ok(ThreadData::new(
                standard,
                format!("{}-{tpi} {}", entry.size, series.trim()),
                entry.d_in * INCH,
                INCH / tpi,
            ))
        }
        ThreadStandard::Whitworth => {
            let text = designation.trim();
            // A pipe thread: `G 1/4`.
            if let Some(size) = text.strip_prefix('G') {
                let entry = table()
                    .whitworth
                    .pipe
                    .iter()
                    .find(|s| s.size == size.trim())
                    .ok_or_else(unknown)?;
                return Ok(ThreadData::new(
                    standard,
                    format!("G {}", entry.size),
                    entry.d,
                    INCH / entry.tpi,
                ));
            }
            let (thread, series) = text.rsplit_once(' ').ok_or_else(unknown)?;
            let (size, tpi) = thread.rsplit_once('-').ok_or_else(unknown)?;
            let tpi: f64 = tpi.trim().parse().map_err(|_| unknown())?;
            let entry = table()
                .whitworth
                .sizes
                .iter()
                .find(|s| s.size == size.trim())
                .ok_or_else(unknown)?;
            let listed = match series.trim() {
                "BSW" => entry.bsw,
                "BSF" => entry.bsf,
                _ => None,
            };
            if !listed.is_some_and(|t| same(t, tpi)) {
                return Err(unknown());
            }
            Ok(ThreadData::new(
                standard,
                format!("{}-{tpi} {}", entry.size, series.trim()),
                entry.d_in * INCH,
                INCH / tpi,
            ))
        }
        ThreadStandard::Npt => {
            let text = designation.trim();
            let thread = text.strip_suffix("NPT").ok_or_else(unknown)?;
            let (size, tpi) = thread.trim().rsplit_once('-').ok_or_else(unknown)?;
            let tpi: f64 = tpi.trim().parse().map_err(|_| unknown())?;
            let entry = table()
                .npt
                .sizes
                .iter()
                .find(|s| s.size == size.trim() && same(s.tpi, tpi))
                .ok_or_else(unknown)?;
            let mut data = ThreadData::new(
                standard,
                format!("{}-{} NPT", entry.size, entry.tpi),
                entry.d_in * INCH,
                INCH / entry.tpi,
            );
            // ASME B1.20.1: E0 = D - (0.05 D + 1.1) P, E1 = E0 + L1/16.
            let e0 = (entry.d_in - (0.05 * entry.d_in + 1.1) / entry.tpi) * INCH;
            data.taper = Some(Taper {
                per_length: PIPE_TAPER,
                internal_start: e0 + entry.l1_in * INCH * PIPE_TAPER,
                external_start: e0,
                length: (0.8 * entry.d_in + 6.8) / entry.tpi * INCH,
            });
            Ok(data)
        }
        ThreadStandard::IsoTaper => {
            // `R 1/2` (external) or `Rc 1/2` (internal).
            let text = designation.trim();
            let (prefix, size) = if let Some(size) = text.strip_prefix("Rc") {
                ("Rc", size)
            } else if let Some(size) = text.strip_prefix('R') {
                ("R", size)
            } else {
                return Err(unknown());
            };
            let entry = table()
                .iso_taper
                .sizes
                .iter()
                .find(|s| s.size == size.trim())
                .ok_or_else(unknown)?;
            let mut data = ThreadData::new(
                standard,
                format!("{prefix} {}", entry.size),
                entry.d,
                INCH / entry.tpi,
            );
            // The gauge plane: at the opening of an internal thread, the
            // gauge length from the small end of an external one.
            let gauge = data.pitch_diameter;
            data.taper = Some(Taper {
                per_length: PIPE_TAPER,
                internal_start: gauge,
                external_start: gauge - entry.gauge_length * PIPE_TAPER,
                length: entry.gauge_length,
            });
            Ok(data)
        }
        ThreadStandard::IsoParallel => {
            // `Rp 1/2`: ISO 7-1's sizes, those of its taper threads.
            let text = designation.trim();
            let size = text.strip_prefix("Rp").ok_or_else(unknown)?;
            let entry = table()
                .iso_taper
                .sizes
                .iter()
                .find(|s| s.size == size.trim())
                .ok_or_else(unknown)?;
            Ok(ThreadData::new(
                standard,
                format!("Rp {}", entry.size),
                entry.d,
                INCH / entry.tpi,
            ))
        }
        ThreadStandard::Trapezoidal => {
            let (d, lead, pitch) = trapezoidal_parts(designation).ok_or_else(unknown)?;
            let entry = table()
                .trapezoidal
                .sizes
                .iter()
                .find(|s| same(s.d, d))
                .ok_or_else(unknown)?;
            // A single-start thread's lead is its pitch; a multi-start
            // one's a whole number (2 or more) of its pitches.
            let p = pitch.or(lead).unwrap_or(entry.pitches[0]);
            let p = *entry
                .pitches
                .iter()
                .find(|q| same(**q, p))
                .ok_or_else(unknown)?;
            let lead = lead.unwrap_or(p);
            let starts = lead / p;
            if !(starts >= 1.0 - 1e-9 && same(starts, starts.round())) {
                return Err(unknown());
            }
            let designation = if same(lead, p) {
                format!("Tr{d}x{p}")
            } else {
                format!("Tr{d}x{lead}(P{p})")
            };
            let mut data = ThreadData::new(standard, designation, d, p);
            // (A whole number, checked above.)
            data.starts = starts.round() as u32;
            Ok(data)
        }
        ThreadStandard::Custom => Err(
            "a custom thread has no designation: its major diameter and pitch are given (`custom`)"
                .to_owned(),
        ),
        ThreadStandard::TyreValve => {
            let text = designation.trim();
            let entry = table()
                .tyre_valve
                .sizes
                .iter()
                .find(|s| s.size.eq_ignore_ascii_case(text))
                .ok_or_else(unknown)?;
            Ok(ThreadData::new(
                standard,
                entry.size.clone(),
                entry.d,
                entry.pitch,
            ))
        }
    }
}

/// Checks a tolerance class: lower case for external threads, upper case
/// for internal ones (`6g`, `6H`; `2A`, `2B`; Whitworth's by name). `internal`
/// None accepts either. A class of the other side names the class to use
/// instead, the standard's default of the face's side (mitcad#691: "class
/// 6g is for external threads; use 6H for a hole").
pub fn check_class(
    standard: ThreadStandard,
    class: &str,
    internal: Option<bool>,
) -> Result<(), String> {
    let (external_classes, internal_classes) = classes(standard);
    let external = external_classes.iter().any(|c| c == class);
    let inside = internal_classes.iter().any(|c| c == class);
    match internal {
        _ if !external && !inside => Err(format!(
            "unknown {} thread class {class}",
            standard_name(standard)
        )),
        Some(true) if !inside => Err(format!(
            "class {class} is for external threads; use {} for a hole",
            standard.default_class(true)
        )),
        Some(false) if !external => Err(format!(
            "class {class} is for internal threads; use {} for a shaft",
            standard.default_class(false)
        )),
        _ => Ok(()),
    }
}

/// The side an ISO 7-1 thread's designation names: true for a hole's (`Rc`
/// and the parallel `Rp`), false for a shaft's (`R`; mitcad#733,
/// mitcad#6297). None for the other standards, whose sizes go on either
/// side.
pub fn named_side(standard: ThreadStandard, designation: &str) -> Option<bool> {
    if !matches!(
        standard,
        ThreadStandard::IsoTaper | ThreadStandard::IsoParallel
    ) {
        return None;
    }
    match designation.split_whitespace().next()? {
        "R" => Some(false),
        "Rc" | "Rp" => Some(true),
        _ => None,
    }
}

/// Checks the side a thread's designation names ([`named_side`]): the other
/// side's is refused with the thread to use.
pub fn check_side(data: &ThreadData, internal: bool) -> Result<(), String> {
    let size = data
        .designation
        .split_once(' ')
        .map_or("", |(_, size)| size);
    match (named_side(data.standard, &data.designation), internal) {
        (Some(false), true) => Err(format!(
            "{} is an external thread; use Rc {size} for a hole",
            data.designation
        )),
        (Some(true), false) => Err(format!(
            "{} is an internal thread; use R {size} for a shaft",
            data.designation
        )),
        _ => Ok(()),
    }
}

/// The class label of the sizes whose standard has no tolerance classes
/// (NPT, ISO 7-1, the tyre valve threads): the panels' only choice, not a
/// class that a drawing writes (mitcad#6297).
pub const NO_CLASS: &str = "Standard";

fn standard_name(standard: ThreadStandard) -> &'static str {
    match standard {
        ThreadStandard::IsoMetric => "ISO metric",
        ThreadStandard::Unified => "Unified",
        ThreadStandard::Whitworth => "Whitworth",
        ThreadStandard::Npt => "NPT",
        ThreadStandard::TyreValve => "tire valve",
        ThreadStandard::FormingScrew => "forming screw",
        ThreadStandard::Trapezoidal => "trapezoidal",
        ThreadStandard::IsoTaper => "ISO 7-1 taper pipe",
        ThreadStandard::IsoParallel => "ISO 7-1 parallel pipe",
        ThreadStandard::Custom => "custom",
    }
}

impl ThreadStandard {
    /// The standards in the order a size table lists them: ISO metric
    /// first, the default (metric defaults, `docs/architecture.md`; inch
    /// sizes only by choice). [`Self::Custom`] has no table and is not
    /// among them.
    pub const ALL: [Self; 9] = [
        Self::IsoMetric,
        Self::Unified,
        Self::Whitworth,
        Self::Npt,
        Self::TyreValve,
        Self::FormingScrew,
        Self::Trapezoidal,
        Self::IsoTaper,
        Self::IsoParallel,
    ];

    /// The name of the thread type (as .f3d designs store it for ISO metric
    /// and Unified threads).
    pub fn title(self) -> &'static str {
        match self {
            Self::IsoMetric => "ISO Metric profile",
            Self::Unified => "ANSI Unified Screw Threads",
            Self::Whitworth => "British Standard Whitworth",
            Self::Npt => "ANSI Taper Pipe Threads (NPT)",
            Self::TyreValve => "ISO Tyre Valve Threads",
            Self::FormingScrew => "Metric Forming Screw Threads",
            Self::Trapezoidal => "ISO Metric Trapezoidal Threads",
            Self::IsoTaper => "ISO Taper Pipe Threads (R, Rc)",
            Self::IsoParallel => "ISO Parallel Pipe Threads (Rp)",
            Self::Custom => "Custom",
        }
    }

    /// The flanks' angle to the radial direction, radians: half the
    /// profile's included angle, 30 degrees for the 60-degree profile
    /// (ISO metric, Unified, NPT, tyre valve, forming screw and custom
    /// threads), 15 for the trapezoidal one (ISO 2901), 27.5 for the
    /// 55-degree Whitworth one (Whitworth, ISO 7-1's taper and parallel
    /// ones).
    pub fn flank_angle(self) -> f64 {
        match self {
            Self::Trapezoidal => 15f64.to_radians(),
            Self::Whitworth | Self::IsoTaper | Self::IsoParallel => 27.5f64.to_radians(),
            Self::IsoMetric
            | Self::Unified
            | Self::Npt
            | Self::TyreValve
            | Self::FormingScrew
            | Self::Custom => 30f64.to_radians(),
        }
    }

    /// The radius of the rounded crests and roots of the standard's profile,
    /// in pitches, where a modelled thread may have them (mitcad#4160): the
    /// Whitworth profile's r = 0.137329 P (BSW, BSF and the parallel pipe
    /// threads G). None for the others (the tapered ISO 7-1 threads are cut
    /// with flat crests and roots).
    pub fn rounding(self) -> Option<f64> {
        matches!(self, Self::Whitworth).then_some(0.137329)
    }

    /// The tolerance class a new thread gets: 6H/6g, 2B/2A, Medium.
    pub fn default_class(self, internal: bool) -> &'static str {
        match (self, internal) {
            (Self::IsoMetric | Self::FormingScrew, true) => "6H",
            (Self::IsoMetric | Self::FormingScrew, false) => "6g",
            (Self::Unified, true) => "2B",
            (Self::Unified, false) => "2A",
            (Self::Whitworth, _) => "Medium",
            (Self::Npt | Self::TyreValve | Self::IsoTaper | Self::IsoParallel, _) => NO_CLASS,
            (Self::Trapezoidal, true) => "7H",
            (Self::Trapezoidal, false) => "7e",
            // (No classes.)
            (Self::Custom, _) => "",
        }
    }

    /// Whether a modelled thread of the standard can be cut, `taper` when
    /// it is to taper (mitcad#733). The geometry cuts every standard's
    /// profile at its [`flank_angle`](Self::flank_angle): the 60-degree
    /// one, the 30-degree trapezoidal one (mitcad#893) and the 55-degree
    /// one of the Whitworth and ISO 7-1 threads (mitcad#3606), each with
    /// flat crests and roots on its diameters. A taper pipe thread (NPT,
    /// ISO 7-1) is cut only tapered: without `taper` (threads saved before)
    /// it is straight, which its standard does not know.
    pub fn check_modeled(self, taper: bool) -> Result<(), String> {
        match self {
            Self::Npt if !taper => Err(
                "an NPT thread cannot be modeled straight: Mitcad cuts it tapered (`taper`); make \
                 it cosmetic or tapered"
                    .to_owned(),
            ),
            Self::IsoTaper if !taper => Err(
                "an ISO 7-1 thread cannot be modeled straight: MitCad cuts it tapered; make it \
                 cosmetic or tapered"
                    .to_owned(),
            ),
            _ => Ok(()),
        }
    }

    /// Whether its threads are taper pipe threads (mitcad#733).
    pub fn is_tapered(self) -> bool {
        matches!(self, Self::Npt | Self::IsoTaper)
    }

    /// Whether it has internal threads only (mitcad#6297: `Rp`), so that
    /// the panels do not offer it for a shaft.
    pub fn is_internal_only(self) -> bool {
        matches!(self, Self::IsoParallel)
    }
}

/// A nominal size of a standard with its designations (P9: the size table
/// of the Hole and Thread panels).
#[derive(Debug, Clone, PartialEq)]
pub struct SizeEntry {
    /// The nominal size as the table names it: `10`, `1/4`, `#10`.
    pub size: String,
    /// The major diameter in millimetres.
    pub major: f64,
    /// The designations of the size, the coarse pitch (UNC) first; each is
    /// accepted by [`lookup`].
    pub designations: Vec<String>,
}

/// The sizes of a standard, smallest first.
pub fn sizes(standard: ThreadStandard) -> Vec<SizeEntry> {
    match standard {
        ThreadStandard::IsoMetric => table()
            .iso_metric
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: format!("{}", s.d),
                major: s.d,
                designations: s.pitches.iter().map(|p| format!("M{}x{p}", s.d)).collect(),
            })
            .collect(),
        ThreadStandard::Unified => table()
            .unified
            .sizes
            .iter()
            .map(|s| {
                let series = [("UNC", s.unc), ("UNF", s.unf), ("UNEF", s.unef)];
                SizeEntry {
                    size: s.size.clone(),
                    major: s.d_in * INCH,
                    designations: series
                        .iter()
                        .filter_map(|(name, tpi)| tpi.map(|t| format!("{}-{t} {name}", s.size)))
                        .collect(),
                }
            })
            .collect(),
        // The bolt sizes (BSW first), then the pipe sizes (`G 1/4`).
        ThreadStandard::Whitworth => {
            let whitworth = &table().whitworth;
            let bolts = whitworth.sizes.iter().map(|s| {
                let series = [("BSW", s.bsw), ("BSF", s.bsf)];
                SizeEntry {
                    size: s.size.clone(),
                    major: s.d_in * INCH,
                    designations: series
                        .iter()
                        .filter_map(|(name, tpi)| tpi.map(|t| format!("{}-{t} {name}", s.size)))
                        .collect(),
                }
            });
            let pipes = whitworth.pipe.iter().map(|s| SizeEntry {
                size: format!("G {}", s.size),
                major: s.d,
                designations: vec![format!("G {}", s.size)],
            });
            bolts.chain(pipes).collect()
        }
        ThreadStandard::Npt => table()
            .npt
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: s.size.clone(),
                major: s.d_in * INCH,
                designations: vec![format!("{}-{} NPT", s.size, s.tpi)],
            })
            .collect(),
        ThreadStandard::IsoTaper => table()
            .iso_taper
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: s.size.clone(),
                major: s.d,
                designations: vec![format!("R {}", s.size), format!("Rc {}", s.size)],
            })
            .collect(),
        ThreadStandard::IsoParallel => table()
            .iso_taper
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: s.size.clone(),
                major: s.d,
                designations: vec![format!("Rp {}", s.size)],
            })
            .collect(),
        ThreadStandard::TyreValve => {
            let mut sizes: Vec<SizeEntry> = table()
                .tyre_valve
                .sizes
                .iter()
                .map(|s| SizeEntry {
                    size: s.size.clone(),
                    major: s.d,
                    designations: vec![s.size.clone()],
                })
                .collect();
            sizes.sort_by(|a, b| a.major.total_cmp(&b.major));
            sizes
        }
        ThreadStandard::FormingScrew => table()
            .forming_screw
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: format!("ST{}", s.d),
                major: s.d,
                designations: s.pitches.iter().map(|p| format!("ST{}x{p}", s.d)).collect(),
            })
            .collect(),
        ThreadStandard::Trapezoidal => table()
            .trapezoidal
            .sizes
            .iter()
            .map(|s| SizeEntry {
                size: format!("Tr{}", s.d),
                major: s.d,
                designations: s.pitches.iter().map(|p| format!("Tr{}x{p}", s.d)).collect(),
            })
            .collect(),
        // (Not in the table.)
        ThreadStandard::Custom => Vec::new(),
    }
}

/// The basic minor diameter of a thread of a standard's profile, mm: the
/// bore of a tapped hole (mitcad#6920).
pub fn basic_minor(standard: ThreadStandard, major: f64, pitch: f64) -> f64 {
    ThreadData::new(standard, String::new(), major, pitch).minor
}

/// The name of a custom thread (mitcad#6716): the designation of the size of
/// its basis that has its major diameter and pitch (`M6x1`, `1/4-20 UNC`:
/// a library's screw takes them from its row), when it was given none of its
/// own; its designation otherwise. The sizes of ISO 261's clause 5.4 give no
/// name: a custom 50 x 1 thread is `50x1`, as before the table had M50x1
/// (mitcad#7006).
pub fn custom_name(basis: ThreadStandard, major: f64, pitch: f64, designation: &str) -> String {
    // Closer than two standard sizes ever are, wider than the rounding of an
    // inch size written in millimetres.
    const SAME_SIZE: f64 = 1e-3;
    if designation != format!("{}x{}", short(major), short(pitch)) {
        return designation.to_owned();
    }
    sizes(basis)
        .iter()
        .filter(|size| (size.major - major).abs() <= SAME_SIZE)
        .flat_map(|size| &size.designations)
        .filter_map(|name| lookup(basis, name).ok())
        .find(|size| (size.pitch - pitch).abs() <= SAME_SIZE && !by_clause_5_4(size))
        .map_or_else(|| designation.to_owned(), |size| size.designation)
}

/// The designation of the size of a standard that has a major diameter and
/// a pitch (mitcad#6920: the thread a hole has, for a message); the numbers
/// (`10x1.1`) where no size has them.
pub fn size_name(standard: ThreadStandard, major: f64, pitch: f64) -> String {
    let numbers = format!("{}x{}", short(major), short(pitch));
    custom_name(standard, major, pitch, &numbers)
}

/// The tolerance classes of a standard: (external, internal).
pub fn classes(standard: ThreadStandard) -> (&'static [String], &'static [String]) {
    let t = table();
    match standard {
        ThreadStandard::IsoMetric => (
            &t.iso_metric.classes_external,
            &t.iso_metric.classes_internal,
        ),
        ThreadStandard::Unified => (&t.unified.classes_external, &t.unified.classes_internal),
        ThreadStandard::Whitworth => (&t.whitworth.classes_external, &t.whitworth.classes_internal),
        ThreadStandard::Npt => (&t.npt.classes_external, &t.npt.classes_internal),
        ThreadStandard::IsoTaper | ThreadStandard::IsoParallel => {
            (&t.iso_taper.classes_external, &t.iso_taper.classes_internal)
        }
        ThreadStandard::TyreValve => (
            &t.tyre_valve.classes_external,
            &t.tyre_valve.classes_internal,
        ),
        ThreadStandard::FormingScrew => (
            &t.forming_screw.classes_external,
            &t.forming_screw.classes_internal,
        ),
        ThreadStandard::Trapezoidal => (
            &t.trapezoidal.classes_external,
            &t.trapezoidal.classes_internal,
        ),
        // (None.)
        ThreadStandard::Custom => (&[], &[]),
    }
}

/// The size a smaller or larger copy of a thread takes (a Size per Step's
/// copy of a tapped hole, mitcad#5645): of `data`'s standard, the largest
/// size whose major diameter is at most `major` (the copy's, the thread's
/// times the copy's factor), in the same series: UNC stays UNC, BSW BSW,
/// a pipe thread a pipe thread, `Rc` `Rc`, `Rp` `Rp`; a metric, trapezoidal or
/// forming screw thread at its size's first (coarse) pitch takes the new
/// size's first pitch, one at a fine pitch the new size's fine pitch
/// nearest its own. The finer pitches of ISO 261's clause 5.4 are taken only
/// by a copy of a thread at one of them (M50x1 to 45 mm: M45x1); the copies
/// of the others keep the size they had before those were in the table
/// (M50x0.75 to 45 mm: M45x1.5; mitcad#7006). None when no size of the
/// series is that small (and for a custom thread, which is not in the
/// table).
pub fn size_at_most(data: &ThreadData, major: f64) -> Option<ThreadData> {
    let standard = data.standard;
    let key = series(&data.designation);
    let entries = sizes(standard);
    let pitched = matches!(
        standard,
        ThreadStandard::IsoMetric | ThreadStandard::Trapezoidal | ThreadStandard::FormingScrew
    );
    // Whether the thread is its size's first designation (the coarse pitch).
    let first = entries.iter().any(|entry| {
        entry.designations.first().is_some_and(|d| {
            lookup(standard, d).is_ok_and(|own| own.designation == data.designation)
        })
    });
    let finer = by_clause_5_4(data);
    let mut best: Option<ThreadData> = None;
    // (A factor's rounding does not drop a size the copy is exactly.)
    let at_most = major + 1e-9 * major.abs().max(1.0);
    for entry in entries.iter().filter(|e| e.major <= at_most) {
        let candidates: Vec<ThreadData> = entry
            .designations
            .iter()
            .filter(|d| series(d) == key)
            .filter_map(|d| lookup(standard, d).ok())
            .filter(|size| finer || !by_clause_5_4(size))
            .collect();
        let pick = if pitched && !first {
            let fine = if candidates.len() > 1 {
                &candidates[1..]
            } else {
                &candidates[..]
            };
            fine.iter().min_by(|a, b| {
                (a.pitch - data.pitch)
                    .abs()
                    .total_cmp(&(b.pitch - data.pitch).abs())
            })
        } else {
            candidates.first()
        };
        if let Some(pick) = pick
            && best.as_ref().is_none_or(|b| pick.major > b.major)
        {
            best = Some(pick.clone());
        }
    }
    best
}

/// A designation's series (for [`size_at_most`]): its last word where that
/// is letters (`UNC`, `BSW`, `NPT`), else its first where it has more than
/// one (`G`, `R`, `Rc`, `Rp`), else none (`M10x1.5`, `8V1`).
fn series(designation: &str) -> &str {
    let words: Vec<&str> = designation.split_whitespace().collect();
    match words.as_slice() {
        [] | [_] => "",
        [first, .., last] => {
            if last.chars().all(|c| c.is_ascii_alphabetic()) {
                last
            } else {
                first
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_custom_thread_of_a_table_size_has_its_name() {
        let metric =
            |major, pitch, given: &str| custom_name(ThreadStandard::IsoMetric, major, pitch, given);
        assert_eq!(metric(6.0, 1.0, "6x1"), "M6x1");
        assert_eq!(metric(8.0, 1.0, "8x1"), "M8x1");
        // No such size, and a name of its own.
        assert_eq!(metric(6.0, 1.3, "6x1.3"), "6x1.3");
        assert_eq!(metric(6.0, 1.0, "ROD-A"), "ROD-A");
        let quarter = ThreadData::custom_on(ThreadBasis::Unified, 6.35, 25.4 / 20.0, "").unwrap();
        assert_eq!(
            custom_name(
                quarter.family,
                quarter.major,
                quarter.pitch,
                &quarter.designation
            ),
            "1/4-20 UNC"
        );
    }

    #[test]
    fn iso_metric_sizes_follow_the_basic_profile() {
        let m6 = lookup(ThreadStandard::IsoMetric, "M6x1").unwrap();
        assert_eq!(m6.designation, "M6x1");
        assert!(close(m6.major, 6.0) && close(m6.pitch, 1.0));
        assert!(close(m6.minor, 4.917468), "{}", m6.minor);
        assert!(close(m6.pitch_diameter, 5.350481), "{}", m6.pitch_diameter);
        assert!(close(m6.depth, 0.541266), "{}", m6.depth);
        // Without a pitch: the coarse one.
        let m10 = lookup(ThreadStandard::IsoMetric, "M10").unwrap();
        assert_eq!(m10.designation, "M10x1.5");
        assert!(close(m10.minor, 8.376202), "{}", m10.minor);
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, " m10 X 1.25 ")
                .unwrap()
                .designation,
            "M10x1.25"
        );
        for bad in ["M10x2", "M13", "10x1.5", "Mx1", "M100x5", ""] {
            let error = lookup(ThreadStandard::IsoMetric, bad).unwrap_err();
            assert!(error.contains("no ISO metric thread"), "{error}");
        }
    }

    #[test]
    fn iso_metric_sizes_reach_the_large_fine_threads() {
        // Above M64 only fine pitches exist: the largest comes first.
        let m100 = lookup(ThreadStandard::IsoMetric, "M100x4").unwrap();
        assert_eq!(m100.designation, "M100x4");
        assert!(close(m100.major, 100.0) && close(m100.pitch, 4.0));
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, "M100")
                .unwrap()
                .designation,
            "M100x6"
        );
        for ok in ["M5.5x0.9", "M28x1.5", "M40x3", "M72x2", "M150x6", "M300x3"] {
            assert!(lookup(ThreadStandard::IsoMetric, ok).is_ok(), "{ok}");
        }
        // 2 mm is the finest pitch of 160 to 200 mm (mitcad#7006).
        assert!(lookup(ThreadStandard::IsoMetric, "M160x2").is_ok());
        for bad in ["M160x1.5", "M220x2"] {
            assert!(lookup(ThreadStandard::IsoMetric, bad).is_err(), "{bad}");
        }
        let sizes = sizes(ThreadStandard::IsoMetric);
        assert!(sizes.windows(2).all(|w| w[0].major < w[1].major));
    }

    #[test]
    fn iso_metric_sizes_take_the_fine_pitches_of_optics() {
        // mitcad#3869: M30x1 as before, and the fine pitches of lens
        // mounts and filter threads on ISO 261's own nominal diameters,
        // on the basic profile.
        for (designation, d, p) in [
            ("M30x1", 30.0, 1.0),
            ("M42x1", 42.0, 1.0),
            ("M42x0.75", 42.0, 0.75),
            ("M48x0.75", 48.0, 0.75),
            ("M50x0.75", 50.0, 0.75),
            ("M52x0.75", 52.0, 0.75),
            ("M55x0.75", 55.0, 0.75),
        ] {
            let data = lookup(ThreadStandard::IsoMetric, designation).unwrap();
            assert_eq!(data.designation, designation);
            assert!(
                close(data.major, d) && close(data.pitch, p),
                "{designation}"
            );
            assert!(close(data.minor, d - 1.082532 * p), "{designation}");
            assert!(
                close(data.pitch_diameter, d - 0.649519 * p),
                "{designation}"
            );
        }
        // Written as people write them.
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, " m50 X 0.75 ")
                .unwrap()
                .designation,
            "M50x0.75"
        );
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, "M42×1.0")
                .unwrap()
                .designation,
            "M42x1"
        );
        // No other pitch and no new nominal diameter came with them (M50x1
        // came with mitcad#7006).
        assert!(lookup(ThreadStandard::IsoMetric, "M50x1").is_ok());
        for bad in ["M42x0.5", "M45x0.75", "M49x0.75", "M58x0.75", "M62x0.75"] {
            assert!(lookup(ThreadStandard::IsoMetric, bad).is_err(), "{bad}");
        }
        // The size alone is still the coarse (or first) pitch, listed
        // first; the finest comes last.
        let sizes = sizes(ThreadStandard::IsoMetric);
        for (size, first, last) in [
            ("30", "M30x3.5", "M30x0.75"),
            ("42", "M42x4.5", "M42x0.75"),
            ("48", "M48x5", "M48x0.75"),
            ("50", "M50x3", "M50x0.75"),
            ("52", "M52x5", "M52x0.75"),
            ("55", "M55x4", "M55x0.75"),
        ] {
            let entry = sizes.iter().find(|s| s.size == size).unwrap();
            assert_eq!(entry.designations.first().unwrap(), first);
            assert_eq!(entry.designations.last().unwrap(), last);
            assert_eq!(
                lookup(ThreadStandard::IsoMetric, &format!("M{size}"))
                    .unwrap()
                    .designation,
                first
            );
        }
        let m42 = sizes.iter().find(|s| s.size == "42").unwrap();
        assert_eq!(
            m42.designations,
            [
                "M42x4.5", "M42x4", "M42x3", "M42x2", "M42x1.5", "M42x1", "M42x0.75"
            ]
        );
        // The 1 mm of mitcad#7006 goes before the 0.75 mm.
        for (size, wanted) in [
            ("48", "M48x5 M48x4 M48x3 M48x2 M48x1.5 M48x1 M48x0.75"),
            ("50", "M50x3 M50x2 M50x1.5 M50x1 M50x0.75"),
            ("52", "M52x5 M52x4 M52x3 M52x2 M52x1.5 M52x1 M52x0.75"),
            ("55", "M55x4 M55x3 M55x2 M55x1.5 M55x1 M55x0.75"),
        ] {
            let entry = sizes.iter().find(|s| s.size == size).unwrap();
            assert_eq!(entry.designations.join(" "), wanted);
        }
    }

    #[test]
    fn iso_metric_size_36_takes_the_fine_pitch_of_1_mm() {
        // mitcad#3908: M36x1, a large diameter at a very fine pitch, after
        // ISO 261's pitches of size 36, on the basic profile.
        let data = lookup(ThreadStandard::IsoMetric, "M36x1").unwrap();
        assert_eq!(data.designation, "M36x1");
        assert!(close(data.major, 36.0) && close(data.pitch, 1.0));
        assert!(close(data.minor, 36.0 - 1.082532));
        assert!(close(data.pitch_diameter, 36.0 - 0.649519));
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, " m36 X 1.0 ")
                .unwrap()
                .designation,
            "M36x1"
        );
        // The size alone is still the coarse pitch, listed first; the
        // added pitch comes last. M30x1 is as it was, M30x0.75 after it
        // (mitcad#7006).
        let sizes = sizes(ThreadStandard::IsoMetric);
        let m36 = sizes.iter().find(|s| s.size == "36").unwrap();
        assert_eq!(
            m36.designations,
            ["M36x4", "M36x3", "M36x2", "M36x1.5", "M36x1"]
        );
        assert_eq!(
            lookup(ThreadStandard::IsoMetric, "M36")
                .unwrap()
                .designation,
            "M36x4"
        );
        let m30 = sizes.iter().find(|s| s.size == "30").unwrap();
        assert_eq!(
            m30.designations,
            ["M30x3.5", "M30x3", "M30x2", "M30x1.5", "M30x1", "M30x0.75"]
        );
        // No other pitch of 36 and no new nominal diameter came with it
        // (M38x1 came with mitcad#7006).
        assert!(lookup(ThreadStandard::IsoMetric, "M38x1").is_ok());
        for bad in ["M36x0.75", "M36x1.25", "M35x1", "M37x1"] {
            assert!(lookup(ThreadStandard::IsoMetric, bad).is_err(), "{bad}");
        }
        // The custom size of the same pair is the same thread.
        let custom = ThreadData::custom(36.0, 1.0).unwrap();
        assert!(
            close(custom.minor, data.minor) && close(custom.pitch_diameter, data.pitch_diameter)
        );
    }

    /// The 64 sizes of ISO 261's clause 5.4 (mitcad#7006): each pitch with
    /// its diameters and the largest diameter of Table 1 for it.
    const CLAUSE_5_4: [(f64, f64, &[u32]); 6] = [
        (
            0.5,
            22.0,
            &[6, 7, 8, 9, 10, 11, 12, 14, 15, 16, 17, 18, 20, 22],
        ),
        (
            0.75,
            33.0,
            &[
                12, 14, 15, 16, 17, 18, 20, 22, 24, 25, 26, 27, 28, 30, 32, 33,
            ],
        ),
        (
            1.0,
            80.0,
            &[
                26, 32, 33, 38, 39, 40, 45, 48, 50, 52, 55, 56, 60, 64, 68, 72, 76,
            ],
        ),
        (
            1.5,
            150.0,
            &[85, 90, 95, 100, 105, 110, 115, 120, 125, 130, 140, 150],
        ),
        (2.0, 200.0, &[160, 170, 180, 190, 200]),
        (3.0, 300.0, &[]),
    ];

    #[test]
    fn iso_metric_sizes_take_the_finer_pitches_of_clause_5_4() {
        let mut wanted: Vec<String> = Vec::new();
        for (p, _, diameters) in CLAUSE_5_4 {
            wanted.extend(diameters.iter().map(|d| format!("M{d}x{p}")));
        }
        assert_eq!(wanted.len(), 64);
        // The table names these as the clause's, and has no others.
        let rows = &table().iso_metric.sizes;
        let mut added: Vec<String> = Vec::new();
        for row in rows {
            added.extend(row.clause_5_4.iter().map(|p| format!("M{}x{p}", row.d)));
        }
        let sorted = |names: &[String]| {
            let mut names = names.to_vec();
            names.sort();
            names
        };
        assert_eq!(sorted(&added), sorted(&wanted));
        // They are the rule's: finer than ISO 261's finest pitch of the
        // size (not counting the seven pairs added earlier), up to Table
        // 1's diameter, none at 35 mm.
        let earlier = [
            "M36x1", "M42x1", "M42x0.75", "M48x0.75", "M50x0.75", "M52x0.75", "M55x0.75",
        ];
        for row in rows {
            let name = |p: f64| format!("M{}x{p}", row.d);
            let finest = row
                .pitches
                .iter()
                .copied()
                .filter(|p| !row.clause_5_4.contains(p))
                .filter(|p| !earlier.contains(&name(*p).as_str()))
                .fold(f64::INFINITY, f64::min);
            for (p, largest, _) in CLAUSE_5_4 {
                let provided = !same(row.d, 35.0) && row.d <= largest && p < finest;
                let is_earlier = earlier.contains(&name(p).as_str());
                assert_eq!(
                    row.clause_5_4.contains(&p),
                    provided && !is_earlier,
                    "{}",
                    name(p)
                );
            }
        }
        // 328 designations, none twice, each size's from its coarsest
        // pitch to its finest; without the clause's, the 264 of before.
        let all: Vec<String> = sizes(ThreadStandard::IsoMetric)
            .into_iter()
            .flat_map(|size| size.designations)
            .collect();
        assert_eq!(all.len(), 328);
        assert_eq!(all.iter().filter(|d| !wanted.contains(*d)).count(), 264);
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), all.len());
        for row in rows {
            assert!(row.pitches.windows(2).all(|w| w[0] > w[1]), "{}", row.d);
            // The size alone, and a picked face's suggestion, stay the
            // first pitch, never one of the clause's.
            assert!(!row.clause_5_4.contains(&row.pitches[0]), "{}", row.d);
        }
        // On the basic profile of their pitch.
        let m10 = lookup(ThreadStandard::IsoMetric, "M10x0.5").unwrap();
        assert!(close(m10.minor, 9.458734), "{}", m10.minor);
        assert!(
            close(m10.pitch_diameter, 9.675240),
            "{}",
            m10.pitch_diameter
        );
        for ok in ["M12x0.5", "M12x0.75", "M38x1", "M50x1", "M160x2"] {
            let data = lookup(ThreadStandard::IsoMetric, ok).unwrap();
            assert_eq!(data.designation, ok);
        }
        // Past the limits, at 35 mm and at the pitches not asked for.
        for bad in [
            "M24x0.5", "M35x0.75", "M35x1", "M36x0.75", "M85x1", "M160x1.5", "M220x2", "M10x0.35",
        ] {
            assert!(lookup(ThreadStandard::IsoMetric, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_pitches_of_clause_5_4_leave_the_other_threads_as_they_were() {
        let scaled = |designation: &str, major: f64| {
            let data = lookup(ThreadStandard::IsoMetric, designation).unwrap();
            size_at_most(&data, major).map(|d| d.designation)
        };
        // A copy of a thread the table had before keeps its size, though a
        // pitch nearer its own is listed now.
        for (designation, major, wanted) in [
            ("M50x0.75", 45.0, "M45x1.5"),
            ("M42x0.75", 40.0, "M40x1.5"),
            ("M42x1", 33.0, "M33x1.5"),
            ("M10x0.75", 9.0, "M9x0.75"),
            ("M5x0.5", 6.0, "M6x0.75"),
            ("M150x2", 160.0, "M160x3"),
            ("M10", 12.0, "M12x1.75"),
        ] {
            assert_eq!(
                scaled(designation, major).as_deref(),
                Some(wanted),
                "{designation}"
            );
        }
        // A copy of one of the new sizes takes the nearest of them all.
        for (designation, major, wanted) in [
            ("M50x1", 45.0, "M45x1"),
            ("M10x0.5", 9.0, "M9x0.5"),
            ("M10x0.5", 12.0, "M12x0.5"),
            ("M180x2", 162.0, "M160x2"),
        ] {
            assert_eq!(
                scaled(designation, major).as_deref(),
                Some(wanted),
                "{designation}"
            );
        }
        // A custom thread of a new size keeps its own name.
        assert_eq!(
            custom_name(ThreadStandard::IsoMetric, 50.0, 1.0, "50x1"),
            "50x1"
        );
        assert_eq!(
            custom_name(ThreadStandard::IsoMetric, 42.0, 1.0, "42x1"),
            "M42x1"
        );
    }

    #[test]
    fn forming_screw_threads_take_the_st_sizes() {
        let st = lookup(ThreadStandard::FormingScrew, "ST3.5x1.3").unwrap();
        assert_eq!(st.designation, "ST3.5x1.3");
        assert!(close(st.major, 3.5) && close(st.pitch, 1.3));
        // Designs also store it without the `ST`, or a size alone.
        for same in ["3.5x1.3", "st3.5 X 1.3", "ST3.5"] {
            assert_eq!(
                lookup(ThreadStandard::FormingScrew, same)
                    .unwrap()
                    .designation,
                "ST3.5x1.3",
                "{same}"
            );
        }
        assert_eq!(
            lookup(ThreadStandard::FormingScrew, "2.9x1.4")
                .unwrap()
                .designation,
            "ST2.9x1.4"
        );
        for bad in ["ST3.5x1.4", "ST3", "M3.5x1.3", "ST", ""] {
            let error = lookup(ThreadStandard::FormingScrew, bad).unwrap_err();
            assert!(error.contains("no forming screw thread"), "{error}");
        }
        assert_eq!(
            ThreadStandard::FormingScrew.title(),
            "Metric Forming Screw Threads"
        );
        assert!(check_class(ThreadStandard::FormingScrew, "6g", Some(false)).is_ok());
        assert!(ThreadStandard::FormingScrew.check_modeled(false).is_ok());
    }

    #[test]
    fn trapezoidal_threads_take_the_iso_2904_sizes() {
        // ISO 2901's basic profile: D1 = d - P, D2 = d - P/2.
        let tr8 = lookup(ThreadStandard::Trapezoidal, "Tr8x1.5").unwrap();
        assert_eq!(tr8.designation, "Tr8x1.5");
        assert!(close(tr8.major, 8.0) && close(tr8.pitch, 1.5));
        assert!(close(tr8.minor, 6.5) && close(tr8.pitch_diameter, 7.25));
        assert!(close(tr8.depth, 0.75));
        for same in ["TR8x1.5", "Tr 8 x 1.5", "tr8X1.5", "Tr8"] {
            assert_eq!(
                lookup(ThreadStandard::Trapezoidal, same)
                    .unwrap()
                    .designation,
                "Tr8x1.5",
                "{same}"
            );
        }
        // A multi-start thread: its lead, then its pitch.
        for same in ["Tr10x4(P2)", "TR10x4P2", "Tr10 x 4 (P 2)"] {
            let tr10 = lookup(ThreadStandard::Trapezoidal, same).unwrap();
            assert_eq!(tr10.designation, "Tr10x4(P2)", "{same}");
            assert!(close(tr10.pitch, 2.0) && close(tr10.minor, 8.0), "{same}");
        }
        assert_eq!(
            lookup(ThreadStandard::Trapezoidal, "Tr12x6(P3)")
                .unwrap()
                .designation,
            "Tr12x6(P3)"
        );
        for ok in ["Tr10x2", "Tr12x3", "Tr16x4", "Tr40x7", "Tr80x16"] {
            assert!(lookup(ThreadStandard::Trapezoidal, ok).is_ok(), "{ok}");
        }
        for bad in ["Tr10x3", "Tr10x3(P2)", "Tr13x3", "M8x1.5", "Tr", ""] {
            let error = lookup(ThreadStandard::Trapezoidal, bad).unwrap_err();
            assert!(error.contains("no trapezoidal thread"), "{bad}: {error}");
        }
        assert_eq!(
            ThreadStandard::Trapezoidal.title(),
            "ISO Metric Trapezoidal Threads"
        );
        assert!(check_class(ThreadStandard::Trapezoidal, "7e", Some(false)).is_ok());
        assert!(check_class(ThreadStandard::Trapezoidal, "7H", Some(true)).is_ok());
        assert!(check_class(ThreadStandard::Trapezoidal, "6g", None).is_err());
        // Modelled with ISO 2901's profile (mitcad#893).
        assert!(ThreadStandard::Trapezoidal.check_modeled(false).is_ok());
        assert!(close(
            ThreadStandard::Trapezoidal.flank_angle(),
            15f64.to_radians()
        ));
    }

    #[test]
    fn trapezoidal_threads_are_modelled_with_their_crest_clearance() {
        // ISO 2901: ac 0.15 for P 1.5, 0.25 for P 2-5, 0.5 for P 6-12, 1
        // for P 14 and up.
        for (pitch, ac) in [
            (1.5, 0.15),
            (2.0, 0.25),
            (5.0, 0.25),
            (6.0, 0.5),
            (12.0, 0.5),
        ] {
            assert!(close(trapezoidal_crest_clearance(pitch), ac), "{pitch}");
        }
        assert!(close(trapezoidal_crest_clearance(14.0), 1.0));
        // Tr10x2: d3 = 10 - 2 (1 + 0.25) = 7.5 outside, D4 = 10.5 inside;
        // the crests and the pitch diameter the basic ones.
        let tr10 = lookup(ThreadStandard::Trapezoidal, "Tr10x2").unwrap();
        assert_eq!(tr10.starts, 1);
        let (major, minor, pitch) = tr10.profile(false);
        assert!(close(major, 10.0) && close(minor, 7.5) && close(pitch, 9.0));
        let (major, minor, pitch) = tr10.profile(true);
        assert!(close(major, 10.5) && close(minor, 8.0) && close(pitch, 9.0));
        // A multi-start one: its starts from the lead over the pitch.
        let multi = lookup(ThreadStandard::Trapezoidal, "Tr10x4(P2)").unwrap();
        assert_eq!(multi.starts, 2);
        assert_eq!(multi.profile(false), tr10.profile(false));
        assert_eq!(
            lookup(ThreadStandard::Trapezoidal, "Tr12x6(P3)")
                .unwrap()
                .starts,
            2
        );
        // Other threads keep their basic profile.
        let m10 = lookup(ThreadStandard::IsoMetric, "M10").unwrap();
        assert_eq!(m10.starts, 1);
        assert_eq!(
            m10.profile(false),
            (m10.major, m10.minor, m10.pitch_diameter)
        );
        assert_eq!(
            m10.profile(true),
            (m10.major, m10.minor, m10.pitch_diameter)
        );
        assert!(close(m10.flank_angle(), 30f64.to_radians()));
    }

    #[test]
    fn custom_threads_take_their_own_size_on_the_60_degree_profile() {
        // 12 x 3 (mitcad#893): no ISO metric thread has that pitch.
        assert!(lookup(ThreadStandard::IsoMetric, "M12x3").is_err());
        let custom = ThreadData::custom(12.0, 3.0).unwrap();
        assert_eq!(custom.standard, ThreadStandard::Custom);
        assert_eq!(custom.designation, "12x3");
        let h = 3f64.sqrt() / 2.0 * 3.0;
        assert!(close(custom.major, 12.0) && close(custom.pitch, 3.0));
        assert!(close(custom.minor, 12.0 - 1.25 * h), "{}", custom.minor);
        assert!(close(custom.pitch_diameter, 12.0 - 0.75 * h));
        assert!(close(custom.depth, 0.625 * h));
        assert_eq!(custom.starts, 1);
        assert!(custom.taper.is_none());
        assert_eq!(
            custom.profile(false),
            (custom.major, custom.minor, custom.pitch_diameter)
        );
        assert!(close(custom.flank_angle(), 30f64.to_radians()));
        assert_eq!(
            ThreadData::custom(10.5, 1.25).unwrap().designation,
            "10.5x1.25"
        );
        assert_eq!(
            ThreadData::custom(10.0, 4.0 / 3.0).unwrap().designation,
            "10x1.3333"
        );
        // Sizes that are none, and a pitch that leaves no core.
        for (major, pitch) in [(0.0, 1.0), (10.0, 0.0), (-1.0, 1.0), (f64::NAN, 1.0)] {
            assert!(ThreadData::custom(major, pitch).is_err(), "{major} {pitch}");
        }
        let error = ThreadData::custom(10.0, 9.5).unwrap_err();
        assert!(error.contains("too coarse"), "{error}");
        // Not in the table: no designation, sizes or classes; modelled.
        let error = lookup(ThreadStandard::Custom, "12x3").unwrap_err();
        assert!(
            error.contains("custom thread has no designation"),
            "{error}"
        );
        assert!(sizes(ThreadStandard::Custom).is_empty());
        let (external, internal) = classes(ThreadStandard::Custom);
        assert!(external.is_empty() && internal.is_empty());
        assert!(ThreadStandard::Custom.check_modeled(false).is_ok());
        assert!(!ThreadStandard::ALL.contains(&ThreadStandard::Custom));
        assert_eq!(ThreadStandard::Custom.title(), "Custom");
        // Without a basis: the ISO metric family, as before mitcad#4503.
        assert_eq!(custom.family, ThreadStandard::IsoMetric);
        assert_eq!(
            custom,
            ThreadData::custom_on(ThreadBasis::IsoMetric, 12.0, 3.0, "").unwrap()
        );
    }

    /// Within 0.000001 mm, the ticket's tolerance (mitcad#4503).
    fn within(value: f64, wanted: f64) -> bool {
        (value - wanted).abs() < 1e-6
    }

    #[test]
    fn custom_threads_take_the_rules_of_their_basis() {
        // ISO metric: M10x0.5, the 60-degree profile; the designation only
        // names it.
        let iso = ThreadData::custom_on(ThreadBasis::IsoMetric, 10.0, 0.5, "M10x0.5").unwrap();
        assert_eq!(iso.standard, ThreadStandard::Custom);
        assert_eq!(iso.family, ThreadStandard::IsoMetric);
        assert_eq!(iso.designation, "M10x0.5");
        assert!(within(iso.minor, 9.458734), "{}", iso.minor);
        assert!(
            within(iso.pitch_diameter, 9.675240),
            "{}",
            iso.pitch_diameter
        );
        assert!(close(iso.flank_angle(), 30f64.to_radians()));
        let plain = ThreadData::custom(10.0, 0.5).unwrap();
        assert_eq!(
            (iso.minor, iso.pitch_diameter, iso.depth, iso.profile(true)),
            (
                plain.minor,
                plain.pitch_diameter,
                plain.depth,
                plain.profile(true)
            )
        );
        assert_eq!(plain.designation, "10x0.5");

        // Whitworth: the RMS thread, 0.8 in, 36 threads per inch, the
        // 55-degree profile and its rounding.
        let pitch = 25.4 / 36.0;
        let rms = ThreadData::custom_on(ThreadBasis::Whitworth, 20.32, pitch, " RMS 0.8 in - 36 ")
            .unwrap();
        assert_eq!(rms.designation, "RMS 0.8 in - 36");
        assert_eq!(rms.family, ThreadStandard::Whitworth);
        assert!(within(rms.depth, 0.451786), "{}", rms.depth);
        assert!(within(rms.minor, 19.416427), "{}", rms.minor);
        assert!(
            within(rms.pitch_diameter, 19.868214),
            "{}",
            rms.pitch_diameter
        );
        let radius = rms.family.rounding().unwrap() * rms.pitch;
        assert!(within(radius, 0.096893), "{radius}");
        assert!(close(rms.flank_angle(), 27.5f64.to_radians()));

        // Trapezoidal: Tr12x3, the crest clearance applied once, as the
        // table's Tr12x3.
        let tr = ThreadData::custom_on(ThreadBasis::Trapezoidal, 12.0, 3.0, "Tr12x3").unwrap();
        assert!(within(tr.pitch_diameter, 10.5));
        let (crest, root, _) = tr.profile(false);
        assert!(within(crest, 12.0) && within(root, 8.5), "{crest} {root}");
        let (root, crest, _) = tr.profile(true);
        assert!(within(crest, 9.0) && within(root, 12.5), "{crest} {root}");
        let table = lookup(ThreadStandard::Trapezoidal, "Tr12x3").unwrap();
        for internal in [false, true] {
            assert_eq!(tr.profile(internal), table.profile(internal));
        }
        assert_eq!(tr.flank_angle(), table.flank_angle());
        assert_eq!((tr.depth, tr.starts), (table.depth, table.starts));

        // Unified: 1-32 UN.
        let un = ThreadData::custom_on(ThreadBasis::Unified, 25.4, 25.4 / 32.0, "1-32 UN").unwrap();
        assert!(within(un.minor, 24.540740), "{}", un.minor);
        assert!(
            within(un.pitch_diameter, 24.884444),
            "{}",
            un.pitch_diameter
        );
        assert!(check_class(ThreadStandard::Unified, "2A", Some(false)).is_ok());
        let error = check_class(ThreadStandard::Unified, "2B", Some(false)).unwrap_err();
        assert!(error.contains("use 2A for a shaft"), "{error}");

        // The name is only a name: `M10x1` at a pitch of 0.5 is 0.5.
        let named = ThreadData::custom_on(ThreadBasis::IsoMetric, 10.0, 0.5, "M10x1").unwrap();
        assert_eq!(named.pitch, 0.5);
        assert_eq!(named.minor, plain.minor);

        // A pitch that leaves no core after the basis's allowances.
        let error = ThreadData::custom_on(ThreadBasis::Whitworth, 10.0, 8.0, "").unwrap_err();
        assert!(
            error.contains("Whitworth profile leaves no core"),
            "{error}"
        );
        let error = ThreadData::custom_on(ThreadBasis::Trapezoidal, 10.0, 9.6, "").unwrap_err();
        assert!(error.contains("trapezoidal profile"), "{error}");
        assert!(ThreadData::custom_on(ThreadBasis::Trapezoidal, 10.0, 8.5, "").is_ok());
        // Not cut where the thread gives its own diameters (mitcad#7288):
        // the size stands, its calculated profile without a core.
        for (basis, pitch) in [
            (ThreadBasis::Whitworth, 8.0),
            (ThreadBasis::Trapezoidal, 9.6),
        ] {
            let size = ThreadData::custom_with_profile(basis, 10.0, pitch, "").unwrap();
            assert_eq!((size.major, size.pitch), (10.0, pitch));
            assert!(!size.has_core());
        }
        let same = ThreadData::custom_with_profile(ThreadBasis::IsoMetric, 10.0, 0.5, "M10x0.5");
        assert_eq!(same.unwrap(), iso);
        assert!(iso.has_core());
        for (major, pitch) in [(0.0, 1.0), (10.0, 0.0), (f64::INFINITY, 1.0)] {
            let refused = ThreadData::custom_with_profile(ThreadBasis::IsoMetric, major, pitch, "");
            assert!(refused.is_err(), "{major} {pitch}");
        }
    }

    #[test]
    fn custom_designations_are_one_line_of_at_most_128_characters() {
        assert!(check_designation("RMS 0.8 in - 36").is_ok());
        assert!(check_designation(&"x".repeat(128)).is_ok());
        assert!(check_designation(&format!("  {}  ", "x".repeat(128))).is_ok());
        let error = check_designation(&"x".repeat(129)).unwrap_err();
        assert!(error.contains("at most 128"), "{error}");
        for text in ["M10\nx1", "M10\tx1", "M10\u{7}"] {
            assert!(check_designation(text).is_err(), "{text:?}");
        }
        // Suggested from the values: ISO metric and trapezoidal only.
        assert_eq!(
            ThreadBasis::IsoMetric
                .suggested_designation(10.0, 0.5)
                .as_deref(),
            Some("M10x0.5")
        );
        assert_eq!(
            ThreadBasis::Trapezoidal
                .suggested_designation(12.0, 3.0)
                .as_deref(),
            Some("Tr12x3")
        );
        assert_eq!(
            ThreadBasis::Unified.suggested_designation(25.4, 0.79375),
            None
        );
        assert_eq!(
            ThreadBasis::Whitworth.suggested_designation(20.32, 0.7),
            None
        );
        assert_eq!(ThreadBasis::IsoMetric.suggested_designation(0.0, 0.5), None);
        // Its serde names are the standards'.
        for basis in ThreadBasis::ALL {
            assert_eq!(
                serde_json::to_value(basis).unwrap(),
                serde_json::to_value(basis.standard()).unwrap()
            );
        }
    }

    #[test]
    fn unified_sizes_are_in_inches() {
        let quarter = lookup(ThreadStandard::Unified, "1/4-20 UNC").unwrap();
        assert!(close(quarter.major, 6.35) && close(quarter.pitch, 1.27));
        assert_eq!(quarter.designation, "1/4-20 UNC");
        let ten = lookup(ThreadStandard::Unified, "#10-32 UNF").unwrap();
        assert!(close(ten.major, 4.826));
        assert!(lookup(ThreadStandard::Unified, "1 1/2-6 UNC").is_ok());
        assert!(lookup(ThreadStandard::Unified, "1/4-24 UNC").is_err());
        assert!(lookup(ThreadStandard::Unified, "1/4-20").is_err());
    }

    #[test]
    fn every_listed_designation_is_found() {
        for standard in ThreadStandard::ALL {
            let sizes = sizes(standard);
            assert!(sizes.len() > 10, "{standard:?}");
            for size in &sizes {
                assert!(!size.designations.is_empty(), "{}", size.size);
                for designation in &size.designations {
                    let data = lookup(standard, designation).unwrap();
                    assert_eq!(&data.designation, designation);
                    assert!(close(data.major, size.major), "{designation}");
                }
            }
            let (external, internal) = classes(standard);
            assert!(external.iter().any(|c| c == standard.default_class(false)));
            assert!(internal.iter().any(|c| c == standard.default_class(true)));
        }
        let iso = sizes(ThreadStandard::IsoMetric);
        let m10 = iso.iter().find(|s| s.size == "10").unwrap();
        assert_eq!(m10.designations[0], "M10x1.5");
        let unified = sizes(ThreadStandard::Unified);
        let quarter = unified.iter().find(|s| s.size == "1/4").unwrap();
        assert_eq!(quarter.designations[0], "1/4-20 UNC");
    }

    #[test]
    fn classes_tell_internal_from_external() {
        assert!(check_class(ThreadStandard::IsoMetric, "6g", Some(false)).is_ok());
        assert!(check_class(ThreadStandard::IsoMetric, "6H", Some(true)).is_ok());
        assert!(check_class(ThreadStandard::IsoMetric, "6H", None).is_ok());
        let error = check_class(ThreadStandard::IsoMetric, "6g", Some(true)).unwrap_err();
        assert!(error.contains("external"), "{error}");
        // The message names the class to use instead (mitcad#691).
        assert_eq!(error, "class 6g is for external threads; use 6H for a hole");
        assert_eq!(
            check_class(ThreadStandard::IsoMetric, "6H", Some(false)).unwrap_err(),
            "class 6H is for internal threads; use 6g for a shaft"
        );
        assert_eq!(
            check_class(ThreadStandard::Unified, "2A", Some(true)).unwrap_err(),
            "class 2A is for external threads; use 2B for a hole"
        );
        assert!(check_class(ThreadStandard::IsoMetric, "9z", None).is_err());
        assert!(check_class(ThreadStandard::Unified, "2B", Some(true)).is_ok());
        assert!(check_class(ThreadStandard::Whitworth, "Normal", Some(true)).is_ok());
        assert!(check_class(ThreadStandard::Whitworth, "Close", Some(true)).is_err());
        // A pipe thread's class A is on internal threads in the stored designs.
        assert!(check_class(ThreadStandard::Whitworth, "A", Some(true)).is_ok());
        assert!(check_class(ThreadStandard::Whitworth, "A", Some(false)).is_ok());
    }

    #[test]
    fn whitworth_and_npt_sizes_follow_their_profiles() {
        let quarter = lookup(ThreadStandard::Whitworth, "1/4-20 BSW").unwrap();
        assert!(close(quarter.major, 6.35) && close(quarter.pitch, 1.27));
        // The 55-degree profile: h = 0.640327 P.
        assert!(close(quarter.depth, 0.813215), "{}", quarter.depth);
        assert!(
            close(quarter.minor, 6.35 - 2.0 * 0.813215),
            "{}",
            quarter.minor
        );
        assert_eq!(
            lookup(ThreadStandard::Whitworth, "5/16-22 BSF")
                .unwrap()
                .designation,
            "5/16-22 BSF"
        );
        assert!(lookup(ThreadStandard::Whitworth, "1/4-26 BSW").is_err());
        assert!(lookup(ThreadStandard::Whitworth, "1/8-28 BSF").is_err());
        // Pipe threads by their own major diameters.
        let pipe = lookup(ThreadStandard::Whitworth, "G1/4").unwrap();
        assert_eq!(pipe.designation, "G 1/4");
        assert!(close(pipe.major, 13.157) && close(pipe.pitch, 25.4 / 19.0));
        // The three sizes of the older British Standard Pipe series that
        // fitting catalogues still list beside ISO 228-1's (mitcad#3569),
        // 11 threads per inch, their basic minor diameters D - 2 h.
        for (designation, major, minor) in [
            ("G 1 3/8", 44.323, 41.366),
            ("G 3 1/4", 93.980, 91.023),
            ("G 3 3/4", 106.680, 103.723),
        ] {
            let g = lookup(ThreadStandard::Whitworth, designation).unwrap();
            assert_eq!(g.designation, designation);
            assert!(close(g.major, major), "{designation}: {}", g.major);
            assert!(close(g.pitch, 25.4 / 11.0), "{designation}: {}", g.pitch);
            assert!((g.minor - minor).abs() < 1e-3, "{designation}: {}", g.minor);
            assert!(
                close(g.minor, major - 2.0 * 0.640327 * 25.4 / 11.0),
                "{designation}: {}",
                g.minor
            );
        }
        // Listed in nominal size order among the pipe sizes, each with its
        // own designation.
        let pipes: Vec<SizeEntry> = sizes(ThreadStandard::Whitworth)
            .into_iter()
            .filter(|s| s.size.starts_with("G "))
            .collect();
        let names: Vec<&str> = pipes.iter().map(|s| s.size.as_str()).collect();
        for (before, size, after) in [
            ("G 1 1/4", "G 1 3/8", "G 1 1/2"),
            ("G 3", "G 3 1/4", "G 3 1/2"),
            ("G 3 1/2", "G 3 3/4", "G 4"),
        ] {
            let at = names.iter().position(|n| *n == size).unwrap();
            assert_eq!((names[at - 1], names[at + 1]), (before, after), "{names:?}");
            assert_eq!(pipes[at].designations, [size]);
        }
        assert!(pipes.windows(2).all(|w| w[0].major < w[1].major));
        // G 2 3/8 (mitcad#3676), which no standard defines: a supplier's
        // chart gives it 11 threads per inch and the internal thread's
        // largest minor diameter 67.080 mm, as it gives every ISO 228-1
        // size its basic minor diameter plus 0.640 mm (G 2: 56.656 +
        // 0.640 = 57.296; G 2 1/4: 62.752 + 0.640 = 63.392). So its basic
        // minor diameter is 66.440 mm, its major diameter 69.397 mm and its
        // pitch diameter 67.918 mm, between G 2 1/4 and G 2 1/2.
        let g = lookup(ThreadStandard::Whitworth, "G2 3/8").unwrap();
        assert_eq!(g.designation, "G 2 3/8");
        assert!(close(g.major, 69.397) && close(g.pitch, 25.4 / 11.0));
        assert!((g.minor - 66.440).abs() < 1e-3, "{}", g.minor);
        assert!((g.minor + 0.640 - 67.080).abs() < 1e-3, "{}", g.minor);
        assert!(
            (g.pitch_diameter - 67.918).abs() < 1e-3,
            "{}",
            g.pitch_diameter
        );
        assert!(close(g.depth, 0.640327 * 25.4 / 11.0));
        for (size, chart_minor) in [("G 2", 57.296), ("G 2 1/4", 63.392), ("G 2 1/2", 72.866)] {
            let standard = lookup(ThreadStandard::Whitworth, size).unwrap();
            assert!(
                (standard.minor + 0.640 - chart_minor).abs() < 2e-3,
                "{size}: {}",
                standard.minor
            );
        }
        let at = names.iter().position(|n| *n == "G 2 3/8").unwrap();
        assert_eq!((names[at - 1], names[at + 1]), ("G 2 1/4", "G 2 1/2"));
        assert_eq!(pipes[at].designations, ["G 2 3/8"]);
        // NPT at the pipe's outside diameter, h = 0.8 P.
        let npt = lookup(ThreadStandard::Npt, "1 1/4-11.5 NPT").unwrap();
        assert!(close(npt.major, 1.66 * 25.4) && close(npt.depth, 0.8 * 25.4 / 11.5));
        assert!(lookup(ThreadStandard::Npt, "1/4-20 NPT").is_err());
        // Tyre valve threads (ISO 4570) on the 60-degree profile.
        let valve = lookup(ThreadStandard::TyreValve, "8v1").unwrap();
        assert_eq!(valve.designation, "8V1");
        assert!(close(valve.major, 7.798) && close(valve.pitch, 0.794));
        assert!(close(valve.depth, 0.625 * 3f64.sqrt() / 2.0 * 0.794));
        assert!(lookup(ThreadStandard::TyreValve, "8V9").is_err());
        assert!(ThreadStandard::TyreValve.check_modeled(false).is_ok());
        // The geometry cuts 60-degree threads, straight or tapered, and the
        // 55-degree Whitworth and ISO 7-1 ones (mitcad#3606); a taper pipe
        // thread only tapered.
        assert!(ThreadStandard::Unified.check_modeled(false).is_ok());
        assert!(ThreadStandard::Whitworth.check_modeled(false).is_ok());
        assert!(ThreadStandard::Npt.check_modeled(true).is_ok());
        assert!(ThreadStandard::IsoTaper.check_modeled(true).is_ok());
        let straight = ThreadStandard::Npt.check_modeled(false).unwrap_err();
        assert!(
            straight.contains("cannot be modeled straight"),
            "{straight}"
        );
        let straight = ThreadStandard::IsoTaper.check_modeled(false).unwrap_err();
        assert!(
            straight.contains("an ISO 7-1 thread cannot be modeled straight"),
            "{straight}"
        );
        // 55 degrees: flanks at 27.5 degrees to the radius, h = 0.640327 P
        // deep, half a pitch wide at the pitch diameter, so that the flat
        // crests and roots are P/6 wide, the standard's truncation
        // (3/4-12 BSF: d 19.050, d2 17.695, d1 16.339, flats 0.353).
        let bsf = lookup(ThreadStandard::Whitworth, "3/4-12 BSF").unwrap();
        let flank = bsf.flank_angle();
        assert!((flank - 27.5f64.to_radians()).abs() < 1e-12);
        assert!((bsf.major - 19.05).abs() < 1e-9);
        assert!((bsf.pitch_diameter - 17.6946).abs() < 1e-4);
        assert!((bsf.minor - 16.3393).abs() < 1e-4);
        let flat = bsf.pitch / 2.0 - (bsf.major - bsf.minor) / 2.0 * flank.tan();
        assert!((flat - bsf.pitch / 6.0).abs() < 1e-6, "{flat}");
        assert!((flat - 0.3528).abs() < 1e-4, "{flat}");
    }

    #[test]
    fn taper_pipe_threads_start_at_their_gauge_diameters() {
        // ASME B1.20.1, 1/2-14 NPT: E0 = 0.75843 in, E1 = E0 + L1/16 =
        // 0.77843 in, h = 0.8 P.
        let npt = lookup(ThreadStandard::Npt, "1/2 - 14 NPT").unwrap();
        assert_eq!(npt.designation, "1/2-14 NPT");
        let taper = npt.taper.unwrap();
        assert!(close(taper.per_length, 1.0 / 16.0));
        assert!((taper.external_start - 0.758_43 * 25.4).abs() < 1e-4);
        assert!((taper.internal_start - 0.778_43 * 25.4).abs() < 1e-4);
        let (major, minor, pitch) = npt.taper_start(true).unwrap();
        assert!(close(pitch, taper.internal_start));
        assert!(close(major - pitch, 0.8 * 25.4 / 14.0) && close(pitch - minor, major - pitch));
        // The bore's minor diameter at the opening: 0.72129 in.
        assert!((minor - 0.721_29 * 25.4).abs() < 1e-3, "{minor}");
        assert!(close(
            npt.taper_start(false).unwrap().2,
            taper.external_start
        ));
        // Its tap drill: the minor diameter L2 = 0.5337 in into the hole.
        assert!((npt.tap_drill() - 0.687_93 * 25.4).abs() < 1e-3);
        // A straight thread's: the major diameter less the pitch.
        let m10 = lookup(ThreadStandard::IsoMetric, "M10").unwrap();
        assert!(m10.taper.is_none() && close(m10.tap_drill(), 8.5));
        let custom = ThreadData::custom(12.0, 3.0).unwrap();
        assert!(close(custom.tap_drill(), 9.0));
        assert!(ThreadStandard::Npt.is_tapered() && !ThreadStandard::Whitworth.is_tapered());

        // ISO 7-1, Rc 1/2: the gauge diameter 20.955 at the opening, the
        // 55-degree profile's h = 0.640327 P; R 1/2 starts the gauge length
        // (8.2) before the gauge plane.
        let rc = lookup(ThreadStandard::IsoTaper, "Rc1/2").unwrap();
        assert_eq!(rc.designation, "Rc 1/2");
        let h = 0.640_327 * 25.4 / 14.0;
        let (major, minor, _) = rc.taper_start(true).unwrap();
        assert!(close(major, 20.955) && close(minor, 20.955 - 2.0 * h));
        let r = lookup(ThreadStandard::IsoTaper, "R 1/2").unwrap();
        assert_eq!(r.designation, "R 1/2");
        let (major, _, _) = r.taper_start(false).unwrap();
        assert!(close(major, 20.955 - 8.2 / 16.0), "{major}");
        for bad in ["Rp 1/2", "R 5/8", "G 1/2", ""] {
            assert!(lookup(ThreadStandard::IsoTaper, bad).is_err(), "{bad}");
        }
        assert_eq!(
            ThreadStandard::IsoTaper.title(),
            "ISO Taper Pipe Threads (R, Rc)"
        );
    }

    #[test]
    fn npt_sizes_14_to_24_od_have_the_standards_dimensions() {
        // ASME B1.20.1's table (mitcad#6754), inches: the size, D, E0, L1,
        // E1 and L2 as printed (E1 to five decimals), 8 threads per inch.
        const ROWS: [(&str, f64, f64, f64, f64, f64); 5] = [
            ("14", 14.0, 13.775, 1.562, 13.87262, 2.25),
            ("16", 16.0, 15.7625, 1.812, 15.87575, 2.45),
            ("18", 18.0, 17.75, 2.0, 17.875, 2.65),
            ("20", 20.0, 19.7375, 2.125, 19.87031, 2.85),
            ("24", 24.0, 23.7125, 2.375, 23.86094, 3.25),
        ];
        let printed = |mm: f64, inches: f64| (mm / 25.4 - inches).abs() < 6e-6;
        for (size, d, e0, l1, e1, l2) in ROWS {
            let designation = format!("{size}-8 NPT");
            let npt = lookup(ThreadStandard::Npt, &designation).unwrap();
            assert_eq!(npt.designation, designation);
            assert!(printed(npt.major, d), "{designation}: {}", npt.major);
            assert!(close(npt.pitch, 3.175) && close(npt.depth, 0.8 * 3.175));
            let taper = npt.taper.unwrap();
            assert!(close(taper.per_length, 1.0 / 16.0));
            assert!(
                printed(taper.external_start, e0),
                "{designation}: {taper:?}"
            );
            assert!(
                printed(taper.internal_start, e1),
                "{designation}: {taper:?}"
            );
            assert!(printed(taper.length, l2), "{designation}: {taper:?}");
            let hand_tight = (taper.internal_start - taper.external_start) * 16.0;
            assert!(printed(hand_tight, l1), "{designation}: {hand_tight}");
            // The tap drill: the minor diameter L2 into the hole.
            let drill = e1 - 0.1 - l2 / 16.0;
            assert!(printed(npt.tap_drill(), drill), "{designation}");
        }
        // After 12-8 NPT in the panels' list, the last ones.
        let listed = sizes(ThreadStandard::Npt);
        assert_eq!(listed.len(), 24);
        assert!(listed.windows(2).all(|w| w[0].major < w[1].major));
        let last: Vec<&str> = listed[18..]
            .iter()
            .map(|s| s.designations[0].as_str())
            .collect();
        assert_eq!(
            last,
            [
                "12-8 NPT", "14-8 NPT", "16-8 NPT", "18-8 NPT", "20-8 NPT", "24-8 NPT"
            ]
        );
    }

    #[test]
    fn parallel_pipe_threads_take_the_gauge_diameters_of_iso_7_1() {
        // ISO 7-1, Rp 1/2 (mitcad#6297): 14 threads per inch, D 20.955, D2
        // 19.793, D1 18.631, without a taper.
        let rp = lookup(ThreadStandard::IsoParallel, " Rp1/2 ").unwrap();
        assert_eq!(rp.designation, "Rp 1/2");
        assert!(close(rp.major, 20.955) && close(rp.pitch, 25.4 / 14.0));
        assert!((rp.minor - 18.631).abs() < 1e-3, "{}", rp.minor);
        assert!((rp.pitch_diameter - 19.793).abs() < 1e-3);
        assert!(close(rp.flank_angle(), 27.5f64.to_radians()));
        assert!(rp.taper.is_none() && close(rp.tap_drill(), rp.major - rp.pitch));
        assert!(!ThreadStandard::IsoParallel.is_tapered());
        assert!(ThreadStandard::IsoParallel.check_modeled(false).is_ok());
        assert_eq!(
            ThreadStandard::IsoParallel.title(),
            "ISO Parallel Pipe Threads (Rp)"
        );
        // Rp 1/16 to Rp 6, the major, pitch and minor diameters of ISO 7-1's
        // table (rounded there to a thousandth).
        let standard = [
            ("Rp 1/16", 28.0, 7.723, 7.142, 6.561),
            ("Rp 1/8", 28.0, 9.728, 9.147, 8.566),
            ("Rp 1/4", 19.0, 13.157, 12.301, 11.445),
            ("Rp 3/8", 19.0, 16.662, 15.806, 14.950),
            ("Rp 1/2", 14.0, 20.955, 19.793, 18.631),
            ("Rp 3/4", 14.0, 26.441, 25.279, 24.117),
            ("Rp 1", 11.0, 33.249, 31.770, 30.291),
            ("Rp 1 1/4", 11.0, 41.910, 40.431, 38.952),
            ("Rp 1 1/2", 11.0, 47.803, 46.324, 44.845),
            ("Rp 2", 11.0, 59.614, 58.135, 56.656),
            ("Rp 2 1/2", 11.0, 75.184, 73.705, 72.226),
            ("Rp 3", 11.0, 87.884, 86.405, 84.926),
            ("Rp 4", 11.0, 113.030, 111.551, 110.072),
            ("Rp 5", 11.0, 138.430, 136.951, 135.472),
            ("Rp 6", 11.0, 163.830, 162.351, 160.872),
        ];
        let listed: Vec<String> = sizes(ThreadStandard::IsoParallel)
            .into_iter()
            .flat_map(|s| s.designations)
            .collect();
        assert_eq!(listed, standard.map(|row| row.0));
        for (designation, tpi, major, pitch, minor) in standard {
            let data = lookup(ThreadStandard::IsoParallel, designation).unwrap();
            assert!(close(data.pitch, 25.4 / tpi), "{designation}");
            assert!((data.major - major).abs() < 1e-9, "{designation}");
            assert!((data.pitch_diameter - pitch).abs() < 2e-3, "{designation}");
            assert!((data.minor - minor).abs() < 2e-3, "{designation}");
        }
        for bad in ["Rc 1/2", "R 1/2", "Rp 5/8", "Rp", ""] {
            let error = lookup(ThreadStandard::IsoParallel, bad).unwrap_err();
            assert!(error.contains("ISO 7-1 parallel pipe"), "{bad}: {error}");
        }
        // An internal thread only: outside it is R.
        assert!(ThreadStandard::IsoParallel.is_internal_only());
        assert!(!ThreadStandard::IsoTaper.is_internal_only());
        assert!(check_side(&rp, true).is_ok());
        assert_eq!(
            check_side(&rp, false).unwrap_err(),
            "Rp 1/2 is an internal thread; use R 1/2 for a shaft"
        );
        let r = lookup(ThreadStandard::IsoTaper, "R 1 1/4").unwrap();
        assert!(check_side(&r, false).is_ok());
        assert_eq!(
            check_side(&r, true).unwrap_err(),
            "R 1 1/4 is an external thread; use Rc 1 1/4 for a hole"
        );
        // The side each designation names (mitcad#6306).
        assert_eq!(named_side(ThreadStandard::IsoTaper, "R 1/4"), Some(false));
        assert_eq!(named_side(ThreadStandard::IsoTaper, "Rc 1/4"), Some(true));
        assert_eq!(
            named_side(ThreadStandard::IsoParallel, "Rp 1/4"),
            Some(true)
        );
        assert_eq!(named_side(ThreadStandard::Whitworth, "G 1/4"), None);
        assert_eq!(named_side(ThreadStandard::IsoMetric, "M10x1.5"), None);
        // A smaller copy stays an Rp.
        let smaller = size_at_most(&rp, 0.9 * rp.major).unwrap();
        assert_eq!(smaller.designation, "Rp 3/8");
    }

    #[test]
    fn a_scaled_thread_keeps_its_series() {
        // A Size per Step copy's thread (mitcad#5645).
        let size = |standard, designation: &str, factor: f64| {
            let data = lookup(standard, designation).unwrap();
            size_at_most(&data, data.major * factor).map(|d| d.designation)
        };
        let iso = ThreadStandard::IsoMetric;
        // Coarse stays coarse, a fine pitch the nearest fine pitch.
        assert_eq!(size(iso, "M10", 0.9).as_deref(), Some("M9x1.25"));
        assert_eq!(size(iso, "M10x1", 0.9).as_deref(), Some("M9x1"));
        assert_eq!(size(iso, "M10x1.5", 1.2).as_deref(), Some("M12x1.75"));
        assert_eq!(size(iso, "M1", 0.9), None);
        // UNC stays UNC, a pipe thread a pipe thread.
        let unc = size(ThreadStandard::Unified, "1/2-13 UNC", 0.9).unwrap();
        assert!(unc.ends_with(" UNC"), "{unc}");
        let pipe = size(ThreadStandard::Whitworth, "G 1/2", 0.9).unwrap();
        assert!(pipe.starts_with("G "), "{pipe}");
    }
}
