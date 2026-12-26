// SPDX-License-Identifier: MIT
//! The sizes of retaining ring grooves and keyways (mitcad#6397), from
//! `core/model-leaves/data/shaft_grooves.json`: DIN 471 and DIN 472 (rings on
//! shafts and in bores), DIN 6799 (E-clips), DIN 6885-1 (parallel keys) and
//! ASME B17.1 (square keys, the file's inches given here in millimetres).
//! The file names each table's two sources and the rows left out.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Millimetres in an inch.
const INCH: f64 = 25.4;

/// How far a face's diameter may be from a ring's nominal one, mm: DIN 471
/// and DIN 472 have a ring for exact diameters only.
pub const RING_DIAMETER_TOLERANCE: f64 = 0.01;

/// The standards of the grooves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrooveStandard {
    /// Retaining rings on shafts.
    #[serde(rename = "din_471")]
    Din471,
    /// Retaining rings in bores.
    #[serde(rename = "din_472")]
    Din472,
    /// E-clips on shafts.
    #[serde(rename = "din_6799")]
    Din6799,
    /// Parallel keys.
    #[serde(rename = "din_6885_1")]
    Din6885,
    /// Square inch keys.
    #[serde(rename = "asme_b17_1")]
    AsmeB17,
}

impl GrooveStandard {
    pub const ALL: [Self; 5] = [
        Self::Din471,
        Self::Din472,
        Self::Din6799,
        Self::Din6885,
        Self::AsmeB17,
    ];

    /// As definitions and mount frames write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Din471 => "din_471",
            Self::Din472 => "din_472",
            Self::Din6799 => "din_6799",
            Self::Din6885 => "din_6885_1",
            Self::AsmeB17 => "asme_b17_1",
        }
    }

    /// As a person writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Din471 => "DIN 471",
            Self::Din472 => "DIN 472",
            Self::Din6799 => "DIN 6799",
            Self::Din6885 => "DIN 6885-1",
            Self::AsmeB17 => "ASME B17.1",
        }
    }

    /// A retaining ring's standard (else a key's).
    pub fn is_ring(self) -> bool {
        matches!(self, Self::Din471 | Self::Din472 | Self::Din6799)
    }

    /// Whether it has grooves for a bore (`hole`) or a shaft; a keyway is
    /// in both.
    pub fn fits(self, hole: bool) -> bool {
        match self {
            Self::Din471 | Self::Din6799 => !hole,
            Self::Din472 => hole,
            Self::Din6885 | Self::AsmeB17 => true,
        }
    }

    /// Its sizes are inches.
    pub fn is_inch(self) -> bool {
        self == Self::AsmeB17
    }
}

/// A retaining ring's groove, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct RingRow {
    /// The size that names the ring: the nominal shaft's or bore's
    /// diameter; DIN 6799's the groove's.
    pub size: f64,
    /// The diameters it fits (the same for a ring of one diameter).
    pub from: f64,
    pub to: f64,
    /// The ring's thickness s.
    pub thickness: f64,
    /// The groove's diameter d2, and its tolerance class.
    pub bottom: f64,
    pub bottom_class: String,
    /// The groove's width m, and its tolerance (a class or limits).
    pub width: f64,
    pub width_class: String,
    /// The least margin n between the groove and the end.
    pub margin: f64,
}

impl RingRow {
    /// Whether the ring is for a face of `diameter`.
    pub fn fits(&self, diameter: f64) -> bool {
        diameter >= self.from - RING_DIAMETER_TOLERANCE - 1.0e-9
            && diameter <= self.to + RING_DIAMETER_TOLERANCE + 1.0e-9
    }
}

/// A key and its keyway, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyRow {
    /// The shafts: over, and to (included).
    pub over: f64,
    pub to: f64,
    /// The key's width b, which names it, and its height h.
    pub width: f64,
    pub height: f64,
    /// The depths below the round surface's highest point, in the shaft and
    /// in the hub, where the table gives them (DIN 6885-1).
    depths: Option<(f64, f64)>,
    /// The depths' limits; empty where the table gives none.
    pub depth_tolerance: String,
    /// The shortest and the longest standard key; None without lengths.
    pub lengths: Option<(f64, f64)>,
    /// What the hub's depth has above the key (ASME B17.1).
    clearance: f64,
}

impl KeyRow {
    /// Whether the key is for a shaft or a bore of `diameter`.
    pub fn fits(&self, diameter: f64) -> bool {
        diameter > self.over + 1.0e-9 && diameter <= self.to + 1.0e-9
    }

    /// The keyway's depth from the round surface's highest point, in a
    /// shaft or a hub (`hole`) of `diameter`. ASME B17.1 measures half the
    /// key's height from the key's side, where the surface is lower by the
    /// height of the arc over the key.
    pub fn depth(&self, diameter: f64, hole: bool) -> f64 {
        if let Some((shaft, hub)) = self.depths {
            return if hole { hub } else { shaft };
        }
        let chord = (diameter * diameter - self.width * self.width).max(0.0);
        let arc = (diameter - chord.sqrt()) / 2.0;
        if hole {
            self.height / 2.0 - arc + self.clearance
        } else {
            self.height / 2.0 + arc
        }
    }
}

struct Tables {
    din_471: Vec<RingRow>,
    din_472: Vec<RingRow>,
    din_6799: Vec<RingRow>,
    din_6885: Vec<KeyRow>,
    asme_b17: Vec<KeyRow>,
    key_lengths: Vec<f64>,
}

#[derive(Deserialize)]
struct File {
    din_471: Section<FileRing>,
    din_472: Section<FileRing>,
    din_6799: Section<FileClip>,
    din_6885_1: KeySection,
    asme_b17_1: SquareSection,
}

#[derive(Deserialize)]
struct Section<R> {
    rows: Vec<R>,
}

#[derive(Deserialize)]
struct FileRing {
    d1: f64,
    s: f64,
    d2: f64,
    d2_class: String,
    m: f64,
    n: f64,
}

#[derive(Deserialize)]
struct FileClip {
    d2: f64,
    from: f64,
    to: f64,
    s: f64,
    m: f64,
    m_tolerance: String,
    n: f64,
}

#[derive(Deserialize)]
struct KeySection {
    lengths: Vec<f64>,
    rows: Vec<FileKey>,
}

#[derive(Deserialize)]
struct FileKey {
    over: f64,
    to: f64,
    b: f64,
    h: f64,
    t1: f64,
    t2: f64,
    t_tolerance: String,
    l_min: f64,
    l_max: f64,
}

#[derive(Deserialize)]
struct SquareSection {
    hub_clearance: f64,
    rows: Vec<FileSquare>,
}

#[derive(Deserialize)]
struct FileSquare {
    over: f64,
    to: f64,
    w: f64,
}

const SOURCE: &str = include_str!("../../../data/shaft_grooves.json");

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let file: File = serde_json::from_str(SOURCE).expect("shaft_grooves.json is valid");
        let rings = |rows: Vec<FileRing>| {
            rows.into_iter()
                .map(|r| RingRow {
                    size: r.d1,
                    from: r.d1,
                    to: r.d1,
                    thickness: r.s,
                    bottom: r.d2,
                    bottom_class: r.d2_class,
                    width: r.m,
                    width_class: "H13".to_owned(),
                    margin: r.n,
                })
                .collect()
        };
        let clearance = file.asme_b17_1.hub_clearance * INCH;
        Tables {
            din_471: rings(file.din_471.rows),
            din_472: rings(file.din_472.rows),
            din_6799: file
                .din_6799
                .rows
                .into_iter()
                .map(|r| RingRow {
                    size: r.d2,
                    from: r.from,
                    to: r.to,
                    thickness: r.s,
                    bottom: r.d2,
                    bottom_class: "h11".to_owned(),
                    width: r.m,
                    width_class: r.m_tolerance,
                    margin: r.n,
                })
                .collect(),
            din_6885: file
                .din_6885_1
                .rows
                .into_iter()
                .map(|r| KeyRow {
                    over: r.over,
                    to: r.to,
                    width: r.b,
                    height: r.h,
                    depths: Some((r.t1, r.t2)),
                    depth_tolerance: r.t_tolerance,
                    lengths: Some((r.l_min, r.l_max)),
                    clearance: 0.0,
                })
                .collect(),
            asme_b17: file
                .asme_b17_1
                .rows
                .into_iter()
                .map(|r| KeyRow {
                    over: r.over * INCH,
                    to: r.to * INCH,
                    width: r.w * INCH,
                    height: r.w * INCH,
                    depths: None,
                    depth_tolerance: String::new(),
                    lengths: None,
                    clearance,
                })
                .collect(),
            key_lengths: file.din_6885_1.lengths,
        }
    })
}

/// The rings of a standard by size; empty for a key's standard.
pub fn rings(standard: GrooveStandard) -> &'static [RingRow] {
    match standard {
        GrooveStandard::Din471 => &tables().din_471,
        GrooveStandard::Din472 => &tables().din_472,
        GrooveStandard::Din6799 => &tables().din_6799,
        GrooveStandard::Din6885 | GrooveStandard::AsmeB17 => &[],
    }
}

/// The keys of a standard by size; empty for a ring's standard.
pub fn keys(standard: GrooveStandard) -> &'static [KeyRow] {
    match standard {
        GrooveStandard::Din6885 => &tables().din_6885,
        GrooveStandard::AsmeB17 => &tables().asme_b17,
        _ => &[],
    }
}

/// The ring By Diameter takes: of those that fit the one with the largest
/// groove diameter, whose shallower groove weakens the shaft least.
pub fn ring_for(standard: GrooveStandard, diameter: f64) -> Option<&'static RingRow> {
    rings(standard)
        .iter()
        .filter(|r| r.fits(diameter))
        .max_by(|a, b| a.bottom.total_cmp(&b.bottom))
}

/// The key By Diameter takes.
pub fn key_for(standard: GrooveStandard, diameter: f64) -> Option<&'static KeyRow> {
    keys(standard).iter().find(|r| r.fits(diameter))
}

fn same_size(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.0e-4
}

/// The ring of a size.
pub fn ring_of(standard: GrooveStandard, size: f64) -> Option<&'static RingRow> {
    rings(standard).iter().find(|r| same_size(r.size, size))
}

/// The key of a width.
pub fn key_of(standard: GrooveStandard, width: f64) -> Option<&'static KeyRow> {
    keys(standard).iter().find(|r| same_size(r.width, width))
}

/// A size as a person reads it: `25`, an inch key's `1/4 in`.
pub fn size_label(standard: GrooveStandard, size: f64) -> String {
    if !standard.is_inch() {
        return super::mm(size);
    }
    // The table's widths are whole 32nds.
    let parts = (size / INCH * 32.0).round().max(0.0) as u64;
    let (whole, mut top, mut bottom) = (parts / 32, parts % 32, 32);
    while top > 0 && top.is_multiple_of(2) {
        top /= 2;
        bottom /= 2;
    }
    match (whole, top) {
        (whole, 0) => format!("{whole} in"),
        (0, top) => format!("{top}/{bottom} in"),
        (whole, top) => format!("{whole} {top}/{bottom} in"),
    }
}

/// The nearest of `sizes` below and above `value`.
pub fn nearest(sizes: impl Iterator<Item = f64>, value: f64) -> (Option<f64>, Option<f64>) {
    let (mut below, mut above) = (None, None);
    for size in sizes {
        if size <= value {
            below = Some(below.map_or(size, |b: f64| b.max(size)));
        } else {
            above = Some(above.map_or(size, |a: f64| a.min(size)));
        }
    }
    (below, above)
}

/// The standard lengths of a key, shortest first.
pub fn key_lengths(row: &KeyRow) -> Vec<f64> {
    let Some((shortest, longest)) = row.lengths else {
        return Vec::new();
    };
    tables()
        .key_lengths
        .iter()
        .copied()
        .filter(|l| *l >= shortest && *l <= longest)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_follows_its_depth() {
        let file: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
        for (section, sign, count) in [("din_471", -1.0, 86), ("din_472", 1.0, 88)] {
            let rows = file[section]["rows"].as_array().unwrap();
            assert_eq!(rows.len(), count, "{section}");
            for row in rows {
                let value = |key: &str| row[key].as_f64().unwrap();
                let follows = value("d1") + sign * 2.0 * value("t");
                assert!((value("d2") - follows).abs() < 1.0e-9, "{section}: {row}");
                assert!(value("m") > value("s"), "{section}: {row}");
            }
        }
        for clip in rings(GrooveStandard::Din6799) {
            assert!(clip.bottom < clip.from && clip.from < clip.to, "{clip:?}");
            assert!(clip.width > clip.thickness, "{clip:?}");
        }
        // Each key's shafts go on where the one before ends.
        for standard in [GrooveStandard::Din6885, GrooveStandard::AsmeB17] {
            for pair in keys(standard).windows(2) {
                assert_eq!(pair[0].to, pair[1].over, "{standard:?}");
                assert!(pair[0].width < pair[1].width, "{standard:?}");
            }
        }
    }

    /// The smallest, a middle and the largest row of each table, typed from
    /// its second source, and the rows a source misprints.
    #[test]
    fn the_second_source_agrees() {
        use GrooveStandard::{AsmeB17, Din471, Din472, Din6799, Din6885};
        // Standard, size, groove diameter, width, margin.
        for (standard, size, bottom, width, margin) in [
            (Din471, 3.0, 2.8, 0.5, 0.3),
            (Din471, 34.0, 32.3, 1.6, 2.6),
            (Din471, 60.0, 57.0, 2.15, 4.5),
            (Din471, 90.0, 86.5, 3.15, 5.3),
            (Din471, 300.0, 292.0, 5.15, 12.0),
            (Din472, 8.0, 8.4, 0.9, 0.6),
            (Din472, 62.0, 65.0, 2.15, 4.5),
            (Din472, 78.0, 81.0, 2.65, 4.5),
            (Din472, 300.0, 308.0, 5.15, 12.0),
            (Din6799, 0.8, 0.8, 0.24, 0.4),
            (Din6799, 7.0, 7.0, 0.94, 1.5),
            (Din6799, 30.0, 30.0, 2.55, 4.5),
        ] {
            let row = ring_of(standard, size).unwrap();
            assert_eq!(
                (row.bottom, row.width, row.margin),
                (bottom, width, margin),
                "{standard:?} {size}"
            );
        }
        // Over, to, width, height, depth in the shaft and in the hub.
        for (over, to, width, height, shaft, hub) in [
            (6.0, 8.0, 2.0, 2.0, 1.2, 1.0),
            (85.0, 95.0, 25.0, 14.0, 9.0, 5.4),
            (440.0, 500.0, 100.0, 50.0, 31.0, 19.5),
        ] {
            let row = key_of(Din6885, width).unwrap();
            assert_eq!((row.over, row.to, row.height), (over, to, height));
            assert_eq!((row.depth(to, false), row.depth(to, true)), (shaft, hub));
        }
        // Shafts over and to and the key, inches.
        for (over, to, width) in [
            (0.3125, 0.4375, 0.09375),
            (2.25, 2.75, 0.625),
            (5.5, 6.5, 1.5),
        ] {
            let row = key_of(AsmeB17, width * INCH).unwrap();
            assert_eq!((row.over, row.to), (over * INCH, to * INCH));
        }
        // The 92 mm shaft has one source: it is left out.
        assert!(ring_for(Din471, 92.0).is_none());
    }

    #[test]
    fn a_diameter_takes_its_size() {
        use GrooveStandard::{AsmeB17, Din471, Din6799, Din6885};
        assert_eq!(ring_for(Din471, 24.995).unwrap().size, 25.0);
        assert!(ring_for(Din471, 24.98).is_none());
        // 28 mm fits the clips 19 and 24: the shallower groove.
        assert_eq!(ring_for(Din6799, 28.0).unwrap().size, 24.0);
        assert_eq!(key_for(Din6885, 30.0).unwrap().width, 8.0);
        assert_eq!(key_for(Din6885, 30.1).unwrap().width, 10.0);
        assert!(key_for(Din6885, 6.0).is_none());
        // A 1 in shaft: S = 0.8591 in and, with the clearance, T = 1.1141.
        let quarter = key_for(AsmeB17, INCH).unwrap();
        assert!((INCH - quarter.depth(INCH, false) - 0.8591 * INCH).abs() < 2.0e-3);
        assert!((INCH + quarter.depth(INCH, true) - 1.1141 * INCH).abs() < 2.0e-3);
        let lengths = key_lengths(key_for(Din6885, 25.0).unwrap());
        assert_eq!((lengths[0], *lengths.last().unwrap()), (18.0, 90.0));
        assert_eq!(size_label(Din471, 25.0), "25");
        assert_eq!(size_label(AsmeB17, 0.09375 * INCH), "3/32 in");
        assert_eq!(size_label(AsmeB17, 1.25 * INCH), "1 1/4 in");
        let sizes = || rings(Din471).iter().map(|r| r.size);
        assert_eq!(nearest(sizes(), 23.0), (Some(22.0), Some(24.0)));
        assert_eq!(nearest(sizes(), 2.0), (None, Some(3.0)));
    }
}
