// SPDX-License-Identifier: MIT
//! Clearance holes and screw head recesses for ISO metric screws from
//! `core/model-leaves/data/hole_sizes.json` (mitcad#903): the clearance hole
//! diameters of ISO 273 (fine, medium and coarse series), the counterbores
//! for ISO 4762 heads of DIN 974-1 (series 1; the depth the head height
//! with an allowance), the countersinks for ISO 10642 and ISO 7721 heads
//! (ISO 10642's head diameter, ISO 15065's countersink) and a tapped
//! hole's countersink just over the thread. The Hole panel fills its
//! fields from them (the `hole_sizes` query); a hole stores the values as
//! plain values, and a clearance hole names its size and fit
//! ([`HoleClearance`](super::hole::HoleClearance)) so that the panel can
//! show them again.
//!
//! Inch screws (mitcad#3034) have their own section, in inches, given in
//! millimetres ([`InchSize`]): ASME B18.2.8's clearance holes (close,
//! normal and loose fit), the counterbores of ASME B18.3 for its socket
//! head cap screws and the 82-degree countersinks for its flat
//! countersunk heads. [`clearance_lookup`] finds a clearance hole's size of
//! either standard ([`ScrewFamily`]).
//!
//! For printed parts (mitcad#1518) the table also has ISO 4032's nuts,
//! whose hex pockets ([`ScrewSize::nut_pocket`]) are the nut with a
//! clearance, and a series of heat-set threaded inserts: the hole diameter
//! and depth per screw size ([`ScrewSize::insert`]) from an insert's
//! published dimensions, the source named in the data file: M2 to M10 and
//! the inch 1/4 and 3/8 ([`InchSize::insert`], mitcad#3865), each with the
//! Fit's tighter and looser holes ([`InsertHole::hole`]).
//!
//! Blind rivet nuts (mitcad#4346, [`RivetNut`]): the mounting hole, the
//! heads and the grip ranges of M4 to M10, for the Hole's Rivet Nut option,
//! Mount Component's tube walls and the component library's rivet nuts.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::thread_table::{self, ThreadStandard};

// Blind rivet nuts (mitcad#4346): their mounting holes, heads and grips.
mod rivet_nut;
pub use rivet_nut::{
    RIVET_NUT_GRIP_TOLERANCE, RivetNut, RivetNutGrip, RivetNutHead, RivetNutMaterial, rivet_nut,
    rivet_nut_sizes, rivet_nut_source, rivet_nuts,
};

/// ISO 273's series of clearance holes: Fine, Normal (the medium series)
/// and Coarse. An inch screw's (mitcad#3034) are ASME B18.2.8's close,
/// normal and loose fits, stored as Fine, Normal and Coarse (`close` and
/// `loose` are read as them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearanceFit {
    #[serde(alias = "close")]
    Fine,
    #[default]
    Normal,
    #[serde(alias = "loose")]
    Coarse,
}

impl ClearanceFit {
    pub const ALL: [ClearanceFit; 3] = [Self::Fine, Self::Normal, Self::Coarse];

    /// The name the Hole panel shows.
    pub fn title(self) -> &'static str {
        self.title_in(ScrewFamily::Metric)
    }

    /// The name the Hole panel shows for a screw standard's sizes
    /// (mitcad#3034): an inch screw's fits are Close, Normal and Loose.
    pub fn title_in(self, family: ScrewFamily) -> &'static str {
        match (self, family) {
            (Self::Fine, ScrewFamily::Metric) => "Fine",
            (Self::Fine, ScrewFamily::Inch) => "Close",
            (Self::Normal, _) => "Normal",
            (Self::Coarse, ScrewFamily::Metric) => "Coarse",
            (Self::Coarse, ScrewFamily::Inch) => "Loose",
        }
    }
}

/// The screw standards of the clearance holes (mitcad#3034): ISO metric
/// screws ([`ScrewSize`]) and inch screws ([`InchSize`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrewFamily {
    #[default]
    Metric,
    Inch,
}

impl ScrewFamily {
    pub const ALL: [ScrewFamily; 2] = [Self::Metric, Self::Inch];

    /// The name the Hole panel shows.
    pub fn title(self) -> &'static str {
        match self {
            Self::Metric => "Metric",
            Self::Inch => "Inch",
        }
    }

    /// The size a new clearance hole of the standard starts at.
    pub fn default_size(self) -> &'static str {
        match self {
            Self::Metric => "M6",
            Self::Inch => "1/4",
        }
    }

    /// The full angle of the standard's countersinks, in degrees: 90 for
    /// the metric heads, 82 for the inch flat heads.
    pub fn countersink_angle(self) -> f64 {
        match self {
            Self::Metric => COUNTERSINK_ANGLE_DEGREES,
            Self::Inch => INCH_COUNTERSINK_ANGLE_DEGREES,
        }
    }
}

/// The full angle of the countersinks of the table (90 degrees), in
/// degrees.
pub const COUNTERSINK_ANGLE_DEGREES: f64 = 90.0;

/// The full angle of an inch flat head's countersink (mitcad#3034), in
/// degrees.
pub const INCH_COUNTERSINK_ANGLE_DEGREES: f64 = 82.0;

/// An inch screw size's clearance holes and head recesses (mitcad#3034),
/// in millimetres (the table's inches times 25.4): ASME B18.2.8's
/// clearance holes, the counterbore for an ASME B18.3 socket head cap
/// screw (a counterdrill's too) and the 82-degree countersink for an ASME
/// B18.3 flat countersunk head. Over 1 in (mitcad#3078) a table can lack a
/// size: B18.3's counterbores have no 1 1/8 and 1 3/8, and its socket heads
/// go on past B18.2.8's end (1 1/2) to 2, those sizes only a tapped hole's
/// ([`inch_of_thread`]).
#[derive(Debug, Clone, PartialEq)]
pub struct InchSize {
    /// `1/4`, `#10`, `1 1/8`: the Unified thread size, as the thread table
    /// names it.
    pub size: String,
    /// The basic major diameter d.
    pub diameter: f64,
    /// The close, normal and loose fit's hole (stored as Fine, Normal and
    /// Coarse); None for a socket head size past B18.2.8's end.
    pub clearance: Option<[f64; 3]>,
    /// The socket head's counterbore: diameter and depth (the head's
    /// height); None for a size B18.3's counterbores lack.
    pub counterbore: Option<(f64, f64)>,
    /// The flat head's countersink diameter at
    /// [`INCH_COUNTERSINK_ANGLE_DEGREES`]; None for a size B18.3's flat
    /// heads lack.
    pub countersink: Option<f64>,
    /// The heat-set insert of the size (mitcad#3865: 1/4 and 3/8), when
    /// the series has one.
    pub insert: Option<InsertHole>,
}

impl InchSize {
    /// The clearance hole's diameter of a fit; None for a size without
    /// clearance holes.
    pub fn clearance_hole(&self, fit: ClearanceFit) -> Option<f64> {
        let [close, normal, loose] = self.clearance?;
        Some(match fit {
            ClearanceFit::Fine => close,
            ClearanceFit::Normal => normal,
            ClearanceFit::Coarse => loose,
        })
    }
}

/// A screw size's holes and recesses, in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrewSize {
    /// `M6`.
    pub size: String,
    /// The nominal thread diameter d.
    pub diameter: f64,
    /// ISO 273's clearance hole: fine, medium (Normal), coarse.
    pub clearance: [f64; 3],
    /// DIN 974-1's counterbore for an ISO 4762 head: diameter and depth.
    pub counterbore: Option<(f64, f64)>,
    /// The countersink at 90 degrees: the larger of ISO 10642's head
    /// diameter and ISO 15065's countersink; None for a size neither has.
    pub countersink: Option<f64>,
    /// ISO 10642's head diameter dk (theoretical, max), when it has the
    /// size.
    pub iso_10642_head: Option<f64>,
    /// ISO 15065's countersink diameter d2, when it has the size.
    pub iso_15065: Option<f64>,
    /// ISO 4032's nut (mitcad#1518): its width across flats s and its
    /// height m (max).
    pub nut: (f64, f64),
    /// ISO 4035 thin nut's width across flats and maximum height, where listed.
    pub thin_nut: Option<(f64, f64)>,
    /// The heat-set insert of the size (mitcad#1518), when the series has
    /// one.
    pub insert: Option<InsertHole>,
}

/// A heat-set insert's hole (mitcad#1518), in millimetres: the published
/// hole diameter, the insert's length, and the hole's depth (the length
/// with the table's allowance); the hole of each Fit (mitcad#3865) is
/// [`InsertHole::hole`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InsertHole {
    pub diameter: f64,
    pub length: f64,
    pub depth: f64,
    /// The hole's diameter of the Fine (Close) and Coarse (Loose) fits:
    /// the published one less and plus the table's insert allowances.
    pub fine: f64,
    pub coarse: f64,
}

impl InsertHole {
    /// The hole's diameter of a fit (mitcad#3865): Normal the published
    /// one, Fine tighter and Coarse looser by the table's allowances.
    pub fn hole(&self, fit: ClearanceFit) -> f64 {
        match fit {
            ClearanceFit::Fine => self.fine,
            ClearanceFit::Normal => self.diameter,
            ClearanceFit::Coarse => self.coarse,
        }
    }
}

impl ScrewSize {
    /// The clearance hole's diameter of a fit.
    pub fn clearance_hole(&self, fit: ClearanceFit) -> f64 {
        match fit {
            ClearanceFit::Fine => self.clearance[0],
            ClearanceFit::Normal => self.clearance[1],
            ClearanceFit::Coarse => self.clearance[2],
        }
    }

    /// The hex pocket of the size's ISO 4032 nut (mitcad#1518): its width
    /// across flats and its depth, the nut's across flats and height each
    /// with `clearance` (rounded to a micrometre: 5.5 + 0.3 is 5.8).
    pub fn nut_pocket(&self, clearance: f64) -> (f64, f64) {
        pocket_dimensions(self.nut, clearance)
    }

    pub fn thin_nut_pocket(&self, clearance: f64) -> Option<(f64, f64)> {
        self.thin_nut.map(|nut| pocket_dimensions(nut, clearance))
    }
}

fn pocket_dimensions((across_flats, height): (f64, f64), clearance: f64) -> (f64, f64) {
    let round = |v: f64| (v * 1e6).round() / 1e6;
    (round(across_flats + clearance), round(height + clearance))
}

#[derive(Deserialize)]
struct Table {
    sizes: Vec<String>,
    iso_273: Section<ClearanceRow>,
    din_974_1: Section<CounterboreRow>,
    iso_10642: Section<HeadRow>,
    iso_15065: Section<CountersinkRow>,
    tapped_countersink: TappedCountersink,
    iso_4032: Section<NutRow>,
    iso_4035: Section<NutRow>,
    nut_pocket: NutPocket,
    heat_set_insert: InsertSection,
    inch: InchSection,
}

#[derive(Deserialize)]
struct NutRow {
    size: String,
    across_flats: f64,
    height: f64,
}

#[derive(Deserialize)]
struct NutPocket {
    clearance: f64,
}

#[derive(Deserialize)]
struct InsertSection {
    title: String,
    allowance: f64,
    /// The Fine and Coarse fits' allowances on the diameter (mitcad#3865).
    fits: InsertFits,
    rows: Vec<InsertRow>,
    /// The inch inserts (mitcad#3865), in millimetres, by inch screw size.
    inch_rows: Vec<InsertRow>,
}

#[derive(Deserialize)]
struct InsertFits {
    fine: f64,
    coarse: f64,
}

impl InsertSection {
    /// The insert hole of a size (`M3`, `1/4`) of `rows`, when it has one.
    fn hole(&self, rows: &[InsertRow], size: &str) -> Option<InsertHole> {
        let round = |v: f64| (v * 1e6).round() / 1e6;
        rows.iter()
            .find(|row| row.size == size)
            .map(|row| InsertHole {
                diameter: row.diameter,
                length: row.length,
                depth: round(row.length + self.allowance),
                fine: round(row.diameter - self.fits.fine),
                coarse: round(row.diameter + self.fits.coarse),
            })
    }
}

#[derive(Deserialize)]
struct InsertRow {
    size: String,
    diameter: f64,
    length: f64,
}

#[derive(Deserialize)]
struct Section<R> {
    title: String,
    rows: Vec<R>,
}

#[derive(Deserialize)]
struct ClearanceRow {
    size: String,
    d: f64,
    fine: f64,
    medium: f64,
    coarse: f64,
}

#[derive(Deserialize)]
struct CounterboreRow {
    size: String,
    diameter: f64,
    depth: f64,
}

#[derive(Deserialize)]
struct HeadRow {
    size: String,
    head_diameter: f64,
}

#[derive(Deserialize)]
struct CountersinkRow {
    size: String,
    diameter: f64,
}

#[derive(Deserialize)]
struct TappedCountersink {
    factor: f64,
}

struct Sizes {
    sizes: Vec<ScrewSize>,
    titles: [String; 4],
    tapped_factor: f64,
    /// The titles of ISO 4032 and of the insert series (mitcad#1518).
    printed_titles: [String; 2],
    thin_nut_title: String,
    nut_clearance: f64,
    /// The inch screws' sizes (mitcad#3034).
    inch: InchSizes,
}

struct InchSizes {
    /// The sizes with clearance holes.
    sizes: Vec<InchSize>,
    /// The socket head sizes past the clearance holes' end (mitcad#3078):
    /// their counterbore only, for a tapped hole.
    thread_sizes: Vec<InchSize>,
    /// The titles of ASME B18.2.8, of B18.3's counterbores and of its flat
    /// heads.
    titles: [String; 3],
}

/// The inch section (mitcad#3034), in inches.
#[derive(Deserialize)]
struct InchSection {
    sizes: Vec<String>,
    /// The socket head sizes past B18.2.8's end (mitcad#3078).
    thread_sizes: Vec<InchThreadSize>,
    asme_b18_2_8: Section<InchClearanceRow>,
    asme_b18_3_counterbore: Section<CounterboreRow>,
    asme_b18_3_flat_head: FlatHeadSection,
}

#[derive(Deserialize)]
struct InchClearanceRow {
    size: String,
    d: f64,
    close: f64,
    normal: f64,
    loose: f64,
}

#[derive(Deserialize)]
struct InchThreadSize {
    size: String,
    d: f64,
}

#[derive(Deserialize)]
struct FlatHeadSection {
    title: String,
    angle: f64,
    rows: Vec<HeadRow>,
}

fn table() -> &'static Sizes {
    static SIZES: OnceLock<Sizes> = OnceLock::new();
    SIZES.get_or_init(|| {
        let table: Table = serde_json::from_str(include_str!("../../data/hole_sizes.json"))
            .expect("the hole size table is valid JSON");
        let sizes = table
            .sizes
            .iter()
            .map(|size| {
                let clearance = table
                    .iso_273
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .expect("every size has a clearance hole");
                let counterbore = table
                    .din_974_1
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .map(|row| (row.diameter, row.depth));
                let head = table
                    .iso_10642
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .map(|row| row.head_diameter);
                let sink = table
                    .iso_15065
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .map(|row| row.diameter);
                let countersink = match (head, sink) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                let nut = table
                    .iso_4032
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .expect("every size has an ISO 4032 nut");
                let thin_nut = table
                    .iso_4035
                    .rows
                    .iter()
                    .find(|row| &row.size == size)
                    .map(|row| (row.across_flats, row.height));
                let insert = table
                    .heat_set_insert
                    .hole(&table.heat_set_insert.rows, size);
                ScrewSize {
                    size: size.clone(),
                    diameter: clearance.d,
                    clearance: [clearance.fine, clearance.medium, clearance.coarse],
                    counterbore,
                    countersink,
                    iso_10642_head: head,
                    iso_15065: sink,
                    nut: (nut.across_flats, nut.height),
                    thin_nut,
                    insert,
                }
            })
            .collect();
        // (Before the titles move out of the insert section.)
        let inch = inch_sizes_of(table.inch, &table.heat_set_insert);
        Sizes {
            sizes,
            titles: [
                table.iso_273.title,
                table.din_974_1.title,
                table.iso_10642.title,
                table.iso_15065.title,
            ],
            tapped_factor: table.tapped_countersink.factor,
            printed_titles: [table.iso_4032.title, table.heat_set_insert.title],
            thin_nut_title: table.iso_4035.title,
            nut_clearance: table.nut_pocket.clearance,
            inch,
        }
    })
}

/// The inch section's sizes in millimetres (mitcad#3034).
fn inch_sizes_of(section: InchSection, inserts: &InsertSection) -> InchSizes {
    let mm = |inches: f64| (inches * 25.4 * 1e6).round() / 1e6;
    assert_eq!(
        section.asme_b18_3_flat_head.angle, INCH_COUNTERSINK_ANGLE_DEGREES,
        "the inch flat heads' countersinks are 82 degrees"
    );
    // A size's recesses, where B18.3's tables have it (mitcad#3078: the
    // counterbores lack 1 1/8 and 1 3/8, the flat heads end at 1 1/2).
    let counterbore = |size: &str| {
        section
            .asme_b18_3_counterbore
            .rows
            .iter()
            .find(|row| row.size == size)
            .map(|row| (mm(row.diameter), mm(row.depth)))
    };
    let countersink = |size: &str| {
        section
            .asme_b18_3_flat_head
            .rows
            .iter()
            .find(|row| row.size == size)
            .map(|row| mm(row.head_diameter))
    };
    let sizes = section
        .sizes
        .iter()
        .map(|size| {
            let clearance = section
                .asme_b18_2_8
                .rows
                .iter()
                .find(|row| &row.size == size)
                .expect("every inch size has a clearance hole");
            InchSize {
                size: size.clone(),
                diameter: mm(clearance.d),
                clearance: Some([
                    mm(clearance.close),
                    mm(clearance.normal),
                    mm(clearance.loose),
                ]),
                counterbore: counterbore(size),
                countersink: countersink(size),
                insert: inserts.hole(&inserts.inch_rows, size),
            }
        })
        .collect();
    // The socket heads past the clearance holes' end: a tapped hole's
    // counterbore.
    let thread_sizes = section
        .thread_sizes
        .iter()
        .map(|thread| {
            let bore = counterbore(&thread.size);
            assert!(bore.is_some(), "every inch thread size has a counterbore");
            InchSize {
                size: thread.size.clone(),
                diameter: mm(thread.d),
                clearance: None,
                counterbore: bore,
                countersink: countersink(&thread.size),
                insert: None,
            }
        })
        .collect();
    InchSizes {
        sizes,
        thread_sizes,
        titles: [
            section.asme_b18_2_8.title,
            section.asme_b18_3_counterbore.title,
            section.asme_b18_3_flat_head.title,
        ],
    }
}

/// The sizes, smallest first.
pub fn sizes() -> &'static [ScrewSize] {
    &table().sizes
}

/// The size of a designation (`M6`, `m6`, ` M6 `), or why there is none.
pub fn lookup(size: &str) -> Result<&'static ScrewSize, String> {
    let wanted = size.trim();
    sizes()
        .iter()
        .find(|s| s.size.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| {
            format!(
                "no clearance hole for the screw size {wanted}: the sizes are {}",
                sizes()
                    .iter()
                    .map(|s| s.size.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

/// The titles of the standards the table comes from: the clearance holes,
/// the counterbores, the ISO 10642 heads and the ISO 15065 countersinks.
pub fn sources() -> &'static [String; 4] {
    &table().titles
}

/// The titles of the printed parts' sections (mitcad#1518): ISO 4032's
/// nuts and the heat-set insert series (naming its source).
pub fn printed_sources() -> &'static [String; 2] {
    &table().printed_titles
}

pub fn thin_nut_source() -> &'static str {
    &table().thin_nut_title
}

/// The clearance a nut pocket has over its nut when none is given
/// (mitcad#1518), on the width across flats and on the depth.
pub fn nut_clearance() -> f64 {
    table().nut_clearance
}

/// The heat-set insert hole of a size (`M3`; an inch size, `1/4` or
/// `1/4-20`, mitcad#3865), or why there is none (mitcad#1518).
pub fn insert(size: &str) -> Result<InsertHole, String> {
    let wanted = size.trim();
    let found = clearance_lookup(wanted)
        .ok()
        .and_then(|found| found.insert());
    found.ok_or_else(|| {
        format!(
            "no heat-set insert for the screw size {wanted}: the sizes are {}",
            insert_sizes().join(", ")
        )
    })
}

/// The sizes of the heat-set insert series (mitcad#3865): the metric ones,
/// then the inch ones, smallest first.
pub fn insert_sizes() -> Vec<&'static str> {
    let metric = sizes()
        .iter()
        .filter(|s| s.insert.is_some())
        .map(|s| s.size.as_str());
    let inch = inch_sizes()
        .iter()
        .filter(|s| s.insert.is_some())
        .map(|s| s.size.as_str());
    metric.chain(inch).collect()
}

/// A tapped hole's countersink diameter for a thread's major diameter:
/// just over it (the table's factor times it, rounded to 0.1 mm, at least
/// 0.1 mm over it), at [`COUNTERSINK_ANGLE_DEGREES`].
pub fn tapped_countersink(major: f64) -> f64 {
    let rounded = (major * table().tapped_factor * 10.0).round() / 10.0;
    // (Less a little for the rounding of the sum: 6 + 0.1 is 6.1.)
    rounded.max(((major + 0.1) * 10.0 - 1e-9).ceil() / 10.0)
}

/// The screw size of a tapped hole's thread size (mitcad#980): an ISO
/// metric thread's size (`6`, its nominal diameter in mm, whatever its
/// pitch) is the screw size of that nominal diameter (`M6`), whose
/// counterbore and counterdrill the tapped hole takes; None for a size the
/// table has no row for (`5.5`) and for every other standard.
pub fn of_thread(standard: ThreadStandard, size: &str) -> Option<&'static ScrewSize> {
    if standard != ThreadStandard::IsoMetric {
        return None;
    }
    let d: f64 = size.trim().parse().ok()?;
    sizes().iter().find(|s| (s.diameter - d).abs() < 1e-9)
}

/// The inch screw size of a tapped hole's Unified thread size
/// (mitcad#3034): the size of the same name (`1/4`, `#10`), whose socket
/// head counterbore and counterdrill the tapped hole takes; None for a
/// size the inch table has no row for (`#12`) and for every other
/// standard. Past the clearance holes' end (mitcad#3078) the socket head
/// sizes `1 3/4` and `2` have their counterbore too.
pub fn inch_of_thread(standard: ThreadStandard, size: &str) -> Option<&'static InchSize> {
    if standard != ThreadStandard::Unified {
        return None;
    }
    let wanted = size.trim();
    inch_sizes()
        .iter()
        .chain(inch_thread_sizes())
        .find(|s| s.size == wanted)
}

/// The inch screw sizes with clearance holes (mitcad#3034), smallest
/// first: #0 to 1 1/2 (mitcad#3078).
pub fn inch_sizes() -> &'static [InchSize] {
    &table().inch.sizes
}

/// The inch socket head sizes past the clearance holes' end (mitcad#3078):
/// `1 3/4` and `2`, with their counterbore only (a tapped hole's).
pub fn inch_thread_sizes() -> &'static [InchSize] {
    &table().inch.thread_sizes
}

/// The titles of the standards the inch sizes come from (mitcad#3034):
/// the clearance holes, the socket head counterbores and the flat heads.
pub fn inch_sources() -> &'static [String; 3] {
    &table().inch.titles
}

/// An inch size's name as the table has it: `1/4` for `1/4`, ` 1/4" `,
/// `1/4 in`, `1/4-20` and `1/4-28 UNF` (a size is the screw's whatever
/// its pitch), `#10` for `#10-24`, `1` for `1-8`; a size over 1 in
/// (mitcad#3078) as the thread table writes it, `1 1/8` for `1 1/8`,
/// `1-1/8`, `1 1/8-7 UNC`, `1-1/8-7` and `1 1/8"`. None for a name it
/// cannot read (`1/4-x`).
fn inch_name(size: &str) -> Option<String> {
    let mut words = size.split_whitespace();
    let first = words.next()?;
    // `1 1/8-7 UNC`: a whole number and a fraction, written apart; the
    // series or unit after the size (`UNC`, `in`) is not the size's.
    let written = match words.next() {
        Some(second) if first.chars().all(|c| c.is_ascii_digit()) && second.contains('/') => {
            format!("{first}-{second}")
        }
        _ => first.to_owned(),
    };
    let written = written.trim_end_matches('"');
    let parts: Vec<&str> = written.split('-').collect();
    // `1-1/8`: the whole number's dash.
    let mixed = parts.len() >= 2
        && !parts[0].is_empty()
        && parts[0].chars().all(|c| c.is_ascii_digit())
        && parts[1].contains('/');
    let (name, rest) = if mixed {
        (format!("{} {}", parts[0], parts[1]), &parts[2..])
    } else {
        (parts[0].to_owned(), &parts[1..])
    };
    // At most the pitch, threads per inch (`20`, `4.5`), after the size.
    let pitch = |p: &str| {
        !p.is_empty()
            && p.chars().all(|c| c.is_ascii_digit() || c == '.')
            && p.parse::<f64>().is_ok()
    };
    match rest {
        [] => Some(name),
        [p] if pitch(p) => Some(name),
        _ => None,
    }
}

/// The inch size of a designation (`1/4`, `1/4-20`, `#10`, `1-1/8-7`), or
/// why there is none (mitcad#3034): a size with clearance holes.
pub fn inch_lookup(size: &str) -> Result<&'static InchSize, String> {
    let wanted = inch_name(size);
    inch_sizes()
        .iter()
        .find(|s| Some(&s.size) == wanted.as_ref())
        .ok_or_else(|| {
            format!(
                "no clearance hole for the inch screw size {}: the sizes are {}",
                size.trim(),
                inch_sizes()
                    .iter()
                    .map(|s| s.size.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

/// A clearance hole's size of either screw standard (mitcad#3034): a
/// metric size (`M6`) or an inch one (`1/4`, `1/4-20`, `#10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClearanceSize {
    Metric(&'static ScrewSize),
    Inch(&'static InchSize),
}

impl ClearanceSize {
    pub fn family(self) -> ScrewFamily {
        match self {
            Self::Metric(_) => ScrewFamily::Metric,
            Self::Inch(_) => ScrewFamily::Inch,
        }
    }

    /// The size's name as the table has it (`M6`, `1/4`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Metric(size) => &size.size,
            Self::Inch(size) => &size.size,
        }
    }

    /// The clearance hole's diameter of a fit, mm (every size
    /// [`clearance_lookup`] gives has them).
    pub fn clearance_hole(self, fit: ClearanceFit) -> Option<f64> {
        match self {
            Self::Metric(size) => Some(size.clearance_hole(fit)),
            Self::Inch(size) => size.clearance_hole(fit),
        }
    }

    /// The counterbore (diameter, depth), mm, when the size has one.
    pub fn counterbore(self) -> Option<(f64, f64)> {
        match self {
            Self::Metric(size) => size.counterbore,
            Self::Inch(size) => size.counterbore,
        }
    }

    /// The countersink's diameter (mm) at the family's angle, when the
    /// size has one.
    pub fn countersink(self) -> Option<f64> {
        match self {
            Self::Metric(size) => size.countersink,
            Self::Inch(size) => size.countersink,
        }
    }

    /// The heat-set insert's hole (mm), when the series has the size
    /// (mitcad#3865).
    pub fn insert(self) -> Option<InsertHole> {
        match self {
            Self::Metric(size) => size.insert,
            Self::Inch(size) => size.insert,
        }
    }
}

/// A clearance hole's screw size of either standard (mitcad#3034), or why
/// there is none: the metric sizes and the inch sizes.
pub fn clearance_lookup(size: &str) -> Result<ClearanceSize, String> {
    if let Ok(metric) = lookup(size) {
        return Ok(ClearanceSize::Metric(metric));
    }
    if let Ok(inch) = inch_lookup(size) {
        return Ok(ClearanceSize::Inch(inch));
    }
    let names = |list: Vec<&str>| list.join(", ");
    Err(format!(
        "no clearance hole for the screw size {}: the metric sizes are {}; the inch sizes are {}",
        size.trim(),
        names(sizes().iter().map(|s| s.size.as_str()).collect()),
        names(inch_sizes().iter().map(|s| s.size.as_str()).collect()),
    ))
}

/// A thread size's major diameter in mm (mitcad#980: a tapped hole's
/// countersink from its size); None for a size the standard lacks.
pub fn thread_major(standard: ThreadStandard, size: &str) -> Option<f64> {
    let wanted = size.trim();
    thread_table::sizes(standard)
        .into_iter()
        .find(|s| s.size == wanted)
        .map(|s| s.major)
}

/// The bore of a tapped hole of a thread designation (mitcad#980): its
/// basic minor diameter D1 in mm; None for a designation the standard
/// lacks.
pub fn thread_bore(standard: ThreadStandard, designation: &str) -> Option<f64> {
    thread_table::lookup(standard, designation)
        .ok()
        .map(|data| data.minor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_has_its_clearance_holes_and_recesses() {
        assert_eq!(sizes().len(), 14);
        assert_eq!(sizes()[0].size, "M1.6");
        assert_eq!(sizes()[13].size, "M24");
        for size in sizes() {
            let [fine, medium, coarse] = size.clearance;
            assert!(
                size.diameter < fine && fine < medium && medium < coarse,
                "{size:?}"
            );
            let (bore, depth) = size.counterbore.expect("a counterbore");
            assert!(bore > coarse && depth > 0.0, "{size:?}");
            if let Some(sink) = size.countersink {
                assert!(sink > coarse, "{size:?}");
            }
        }
        let m6 = lookup(" m6 ").unwrap();
        assert_eq!(m6.clearance_hole(ClearanceFit::Normal), 6.6);
        assert_eq!(m6.counterbore, Some((11.0, 6.4)));
        assert_eq!(m6.countersink, Some(13.44));
        assert_eq!(lookup("M24").unwrap().countersink, None);
        assert!(lookup("M7").unwrap_err().contains("M1.6, M2"));
    }

    #[test]
    fn a_tapped_countersink_is_just_over_the_major_diameter() {
        assert_eq!(tapped_countersink(6.0), 6.6);
        assert_eq!(tapped_countersink(10.0), 11.0);
        // At least 0.1 over a small thread's.
        assert_eq!(tapped_countersink(1.0), 1.1);
        assert!((tapped_countersink(6.35) - 7.0).abs() < 1e-12);
    }

    #[test]
    fn a_tapped_hole_takes_the_screw_size_of_its_thread() {
        let metric = ThreadStandard::IsoMetric;
        // Any pitch of an ISO metric size is the size's screw.
        assert_eq!(of_thread(metric, "6").unwrap().size, "M6");
        assert_eq!(of_thread(metric, " 1.6 ").unwrap().size, "M1.6");
        let m10 = of_thread(metric, "10").unwrap();
        assert_eq!(m10.counterbore, Some((18.0, 10.6)));
        // ISO 261's sizes the table has no screw for, and other standards.
        assert!(of_thread(metric, "5.5").is_none());
        assert!(of_thread(metric, "30").is_none());
        assert!(of_thread(ThreadStandard::Unified, "1/4").is_none());
        assert!(of_thread(ThreadStandard::Custom, "6").is_none());
        assert_eq!(thread_major(metric, "6"), Some(6.0));
        assert_eq!(thread_major(metric, "7.5"), None);
        let bore = thread_bore(metric, "M6x1").unwrap();
        assert!((bore - (6.0 - 1.082532)).abs() < 1e-4, "{bore}");
        assert_eq!(thread_bore(metric, "M7x3"), None);
    }

    #[test]
    fn nut_pockets_are_iso_4032_nuts_with_the_clearance() {
        // mitcad#1518: every size has its nut, wider across the flats than
        // the counterbore's screw and lower than wide.
        for size in sizes() {
            let (s, m) = size.nut;
            assert!(s > size.diameter && m > 0.0 && m < s, "{size:?}");
        }
        let m3 = lookup("M3").unwrap();
        assert_eq!(m3.nut, (5.5, 2.4));
        assert_eq!(nut_clearance(), 0.3);
        assert_eq!(m3.nut_pocket(nut_clearance()), (5.8, 2.7));
        assert_eq!(m3.nut_pocket(0.0), (5.5, 2.4));
        assert_eq!(lookup("M10").unwrap().nut, (16.0, 8.4));
        assert!(printed_sources()[0].contains("ISO 4032"));
    }

    #[test]
    fn insert_holes_come_from_the_series() {
        // mitcad#1518: the published hole diameter, the insert's length and
        // the depth 1 mm over it.
        // mitcad#3865: the Fine and Coarse fits 0.1 mm tighter and looser.
        let m3 = insert(" m3 ").unwrap();
        assert_eq!(
            m3,
            InsertHole {
                diameter: 4.0,
                length: 5.7,
                depth: 6.7,
                fine: 3.9,
                coarse: 4.1,
            }
        );
        assert_eq!(m3.hole(ClearanceFit::Normal), 4.0);
        assert_eq!(m3.hole(ClearanceFit::Fine), 3.9);
        assert_eq!(m3.hole(ClearanceFit::Coarse), 4.1);
        assert_eq!(insert("M6").unwrap().depth, 13.7);
        // mitcad#3865: M2 to M10, and the inch 1/4 and 3/8 (in mm), also
        // named with their pitch.
        assert_eq!(
            insert_sizes(),
            [
                "M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10", "1/4", "3/8"
            ]
        );
        let m8 = insert("M8").unwrap();
        assert_eq!((m8.diameter, m8.length, m8.depth), (9.6, 12.7, 13.7));
        let m10 = insert("M10").unwrap();
        assert_eq!(
            (m10.diameter, m10.depth, m10.fine, m10.coarse),
            (12.0, 13.7, 11.9, 12.1)
        );
        let quarter = insert("1/4-20").unwrap();
        assert_eq!((quarter.diameter, quarter.depth), (8.0, 13.7));
        assert_eq!(insert("3/8").unwrap().diameter, 11.9);
        let screws = sizes()
            .iter()
            .filter_map(|s| s.insert.map(|i| (s.diameter, i)));
        let inch = inch_sizes()
            .iter()
            .filter_map(|s| s.insert.map(|i| (s.diameter, i)));
        for (screw, hole) in screws.chain(inch) {
            assert!(hole.fine > screw && hole.depth > hole.length, "{hole:?}");
            assert!(hole.fine < hole.diameter && hole.diameter < hole.coarse);
        }
        for missing in ["M12", "M1.6", "#10", "M7"] {
            let error = insert(missing).unwrap_err();
            assert!(
                error.contains(&format!("no heat-set insert for the screw size {missing}"))
                    && error.contains("M2, M2.5, M3, M4, M5, M6, M8, M10, 1/4, 3/8"),
                "{error}"
            );
        }
        assert!(printed_sources()[1].contains("ruthex"));
    }

    #[test]
    fn inch_sizes_have_their_clearance_holes_and_recesses() {
        // mitcad#3034: #0 to 1, and over 1 in to B18.2.8's end, 1 1/2
        // (mitcad#3078); ASME B18.2.8's holes in mm, wider than the screw,
        // the socket head's counterbore wider than the loose fit's hole, the
        // flat head's countersink too.
        let names: Vec<&str> = inch_sizes().iter().map(|s| s.size.as_str()).collect();
        assert_eq!(
            names,
            [
                "#0", "#1", "#2", "#3", "#4", "#5", "#6", "#8", "#10", "1/4", "5/16", "3/8",
                "7/16", "1/2", "5/8", "3/4", "7/8", "1", "1 1/8", "1 1/4", "1 3/8", "1 1/2"
            ]
        );
        for size in inch_sizes() {
            let [close, normal, loose] = size.clearance.expect("clearance holes");
            assert!(
                size.diameter < close && close < normal && normal < loose,
                "{size:?}"
            );
            // B18.3's counterbores lack 1 1/8 and 1 3/8.
            let lacks_bore = size.size == "1 1/8" || size.size == "1 3/8";
            assert_eq!(size.counterbore.is_none(), lacks_bore, "{size:?}");
            if let Some((bore, depth)) = size.counterbore {
                assert!(bore > loose && depth > 0.0, "{size:?}");
            }
            assert!(size.countersink.expect("a flat head") > loose, "{size:?}");
        }
        // 1/4: 0.266, 0.281 and 0.297 in; the counterbore 7/16 in, 1/4 in
        // deep; the 82-degree countersink 0.531 in.
        let quarter = inch_lookup("1/4-20").unwrap();
        assert_eq!(quarter.size, "1/4");
        assert_eq!(quarter.diameter, 6.35);
        assert_eq!(quarter.clearance_hole(ClearanceFit::Fine), Some(6.7564));
        assert_eq!(quarter.clearance_hole(ClearanceFit::Normal), Some(7.1374));
        assert_eq!(quarter.clearance_hole(ClearanceFit::Coarse), Some(7.5438));
        assert_eq!(quarter.counterbore, Some((11.1125, 6.35)));
        assert_eq!(quarter.countersink, Some(13.4874));
        // mitcad#3078: 1 1/4: 1.281, 1.344 and 1.438 in; the counterbore
        // 2 in, 1 1/4 in deep; the countersink 2.438 in.
        let one_quarter = inch_lookup("1 1/4-7 UNC").unwrap();
        assert_eq!(one_quarter.size, "1 1/4");
        assert_eq!(one_quarter.diameter, 31.75);
        assert_eq!(one_quarter.clearance, Some([32.5374, 34.1376, 36.5252]));
        assert_eq!(one_quarter.counterbore, Some((50.8, 31.75)));
        assert_eq!(one_quarter.countersink, Some(61.9252));
        // 1 1/8: no socket head counterbore; its flat head's 2.188 in.
        let one_eighth = inch_lookup("1-1/8").unwrap();
        assert_eq!(one_eighth.size, "1 1/8");
        assert_eq!(one_eighth.clearance, Some([29.3624, 30.9626, 33.3248]));
        assert_eq!(one_eighth.counterbore, None);
        assert_eq!(one_eighth.countersink, Some(55.5752));
        // 1 1/2, B18.2.8's and the flat heads' last.
        let one_half = inch_lookup("1 1/2").unwrap();
        assert_eq!(one_half.clearance, Some([39.6748, 41.275, 44.0436]));
        assert_eq!(one_half.counterbore, Some((60.325, 38.1)));
        assert_eq!(one_half.countersink, Some(74.6252));
        // The socket heads past it, 1 3/4 and 2: a tapped hole's
        // counterbore only, no clearance size.
        let names: Vec<&str> = inch_thread_sizes()
            .iter()
            .map(|s| s.size.as_str())
            .collect();
        assert_eq!(names, ["1 3/4", "2"]);
        let two = &inch_thread_sizes()[1];
        assert_eq!(two.diameter, 50.8);
        assert_eq!(two.clearance, None);
        assert_eq!(two.clearance_hole(ClearanceFit::Normal), None);
        assert_eq!(two.counterbore, Some((79.375, 50.8)));
        assert_eq!(two.countersink, None);
        assert!(
            inch_lookup("2")
                .unwrap_err()
                .contains("no clearance hole for the inch screw size 2")
        );
        assert_eq!(ScrewFamily::Inch.countersink_angle(), 82.0);
        assert_eq!(ScrewFamily::Metric.countersink_angle(), 90.0);
        assert!(inch_sources()[0].contains("B18.2.8"));
        assert!(inch_sources()[2].contains("82 degrees"));
        // The names a size is written with.
        for written in ["1/4", " 1/4\" ", "1/4 in", "1/4-28 UNF", "1/4-20"] {
            assert_eq!(inch_lookup(written).unwrap().size, "1/4", "{written}");
        }
        assert_eq!(inch_lookup("#10-24").unwrap().size, "#10");
        assert_eq!(inch_lookup("1-8").unwrap().size, "1");
        assert_eq!(inch_lookup("1 in").unwrap().size, "1");
        // A size over 1 in as it is written (mitcad#3078).
        for written in [
            "1 3/8",
            " 1-3/8 ",
            "1 3/8-6",
            "1 3/8-6 UNC",
            "1-3/8-12",
            "1 3/8\"",
            "1-3/8\" UNF",
        ] {
            assert_eq!(inch_lookup(written).unwrap().size, "1 3/8", "{written}");
        }
        assert!(inch_lookup("#12").is_err());
        for unreadable in ["", "1/4-x", "1/4-20-28", "1 3/8-6-6"] {
            assert!(inch_lookup(unreadable).is_err(), "{unreadable}");
        }
        // The thread's series and class after the size are not the size's.
        assert_eq!(inch_name("1/4-20 UNC-2B").as_deref(), Some("1/4"));
    }

    #[test]
    fn a_clearance_size_is_metric_or_inch() {
        // mitcad#3034: one lookup for both standards; the fits' names.
        let m6 = clearance_lookup("m6").unwrap();
        assert_eq!((m6.family(), m6.name()), (ScrewFamily::Metric, "M6"));
        assert_eq!(m6.clearance_hole(ClearanceFit::Normal), Some(6.6));
        assert_eq!(m6.countersink(), Some(13.44));
        let quarter = clearance_lookup("1/4-20").unwrap();
        assert_eq!(
            (quarter.family(), quarter.name()),
            (ScrewFamily::Inch, "1/4")
        );
        assert_eq!(quarter.counterbore(), Some((11.1125, 6.35)));
        let error = clearance_lookup("M7").unwrap_err();
        assert!(
            error.contains("no clearance hole for the screw size M7")
                && error.contains("the metric sizes are M1.6, M2")
                && error.contains("the inch sizes are #0, #1"),
            "{error}"
        );
        assert_eq!(ClearanceFit::Fine.title_in(ScrewFamily::Inch), "Close");
        assert_eq!(ClearanceFit::Coarse.title_in(ScrewFamily::Inch), "Loose");
        assert_eq!(ClearanceFit::Coarse.title(), "Coarse");
        let close: ClearanceFit = serde_json::from_str("\"close\"").unwrap();
        let loose: ClearanceFit = serde_json::from_str("\"loose\"").unwrap();
        assert_eq!((close, loose), (ClearanceFit::Fine, ClearanceFit::Coarse));
        // A tapped hole's Unified size takes the inch screw's recesses.
        let unified = ThreadStandard::Unified;
        assert_eq!(inch_of_thread(unified, "1/4").unwrap().size, "1/4");
        assert_eq!(inch_of_thread(unified, " #10 ").unwrap().size, "#10");
        assert!(inch_of_thread(unified, "#12").is_none());
        assert!(inch_of_thread(ThreadStandard::IsoMetric, "1/4").is_none());
        // mitcad#3078: the sizes over 1 in as the thread table names them,
        // the socket heads past the clearance holes' end too; a size
        // B18.3's counterbores lack has none.
        let one_quarter = inch_of_thread(unified, "1 1/4").unwrap();
        assert_eq!(one_quarter.counterbore, Some((50.8, 31.75)));
        assert_eq!(inch_of_thread(unified, "1 1/8").unwrap().counterbore, None);
        let three_quarters = inch_of_thread(unified, "1 3/4").unwrap();
        assert_eq!(three_quarters.counterbore, Some((69.85, 44.45)));
        assert_eq!(three_quarters.clearance, None);
        assert!(clearance_lookup("1 3/4").is_err());
        let big = clearance_lookup("1-1/2-6").unwrap();
        assert_eq!((big.family(), big.name()), (ScrewFamily::Inch, "1 1/2"));
        assert_eq!(big.clearance_hole(ClearanceFit::Coarse), Some(44.0436));
    }
}
