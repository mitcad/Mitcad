// SPDX-License-Identifier: MIT
//! The zones of a sheet (mitcad#6959): the grid of fields its frame is
//! marked with, letters along the upright edges and numbers along the level
//! ones, which name a place on the sheet (`A2`) in annotations, parts lists
//! and inspection reports.
//!
//! The sheet's size decides the rule:
//!
//! - **ISO 5457** for the A sizes and a size of the user's: fields 50 mm
//!   long from the sheet's middle lines, what is left over going to the
//!   fields in the corners; letters from the top down without I and O,
//!   numbers from the left. A4 has its marks at the top and on the right
//!   only.
//! - **ASME Y14.1** for the ANSI sizes: equal fields, as many as its table
//!   of flat sizes gives for each edge; letters from the bottom up and
//!   numbers from the right, so that the title block is in A1.
//!
//! The one rule for every zone MitCad names: a sheet whose frame has no
//! marks names its places by the same fields over the whole sheet
//! ([`ZoneGrid::of_sheet`], mitcad#7074).

use super::template_def::SheetTemplate;
use super::{P2, SheetSize};

/// How far the marks reach out of the frame, sheet mm (ISO 5457's grid
/// reference border); less in a narrower margin.
pub const ZONE_BAND: f64 = 5.0;
/// The height of the letters and numbers, sheet mm (ISO 5457); less in a
/// margin narrower than [`ZONE_BAND`].
pub const ZONE_TEXT: f64 = 3.5;
/// The narrowest margin the marks are drawn in, mm.
pub const ZONE_MARGIN: f64 = 2.0;
/// The length of an ISO 5457 field, mm.
const ISO_FIELD: f64 = 50.0;
/// The letters of the fields, without I and O (ISO 5457); after them AA,
/// AB, ….
const ZONE_LETTERS: [char; 24] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L', 'M', 'N', 'P', 'Q', 'R', 'S', 'T', 'U',
    'V', 'W', 'X', 'Y', 'Z',
];

/// A field along an edge of the frame: its name and where it runs along the
/// sheet's axis, mm, inside the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneField {
    pub name: String,
    pub from: f64,
    pub to: f64,
}

/// The zones of a sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneGrid {
    /// The numbered fields, from the left.
    pub columns: Vec<ZoneField>,
    /// The lettered fields, from the bottom.
    pub rows: Vec<ZoneField>,
    /// Marked along all four edges; else along the top and the right only
    /// (ISO 5457's A4).
    pub all_sides: bool,
}

/// The letters of the field `index`, from 0.
fn letters(index: usize) -> String {
    let n = ZONE_LETTERS.len();
    let last = ZONE_LETTERS[index % n];
    match index / n {
        0 => last.to_string(),
        before => format!("{}{last}", letters(before - 1)),
    }
}

/// How many equal fields ASME Y14.1's table of flat sizes gives the longer
/// and the shorter edge of an ANSI size; None for another size.
fn asme_fields(size: SheetSize) -> Option<(usize, usize)> {
    match size {
        SheetSize::AnsiA => Some((2, 2)),
        SheetSize::AnsiB => Some((4, 2)),
        SheetSize::AnsiC => Some((4, 4)),
        SheetSize::AnsiD => Some((8, 4)),
        SheetSize::AnsiE => Some((8, 8)),
        SheetSize::A4
        | SheetSize::A3
        | SheetSize::A2
        | SheetSize::A1
        | SheetSize::A0
        | SheetSize::Custom { .. } => None,
    }
}

/// Where the fields of an edge `length` long meet by ISO 5457, from its
/// start: every 50 mm both ways from its middle, an even number of fields
/// (24 on A0's long edge, 4 on A4's short one), at least two.
fn iso_cuts(length: f64) -> Vec<f64> {
    let half = (length / (2.0 * ISO_FIELD)).round().max(1.0) as i32;
    (1 - half..half)
        .map(|k| length / 2.0 + ISO_FIELD * f64::from(k))
        .collect()
}

/// Where `count` equal fields of an edge `length` long meet.
fn equal_cuts(length: f64, count: usize) -> Vec<f64> {
    (1..count)
        .map(|k| length * k as f64 / count as f64)
        .collect()
}

/// The fields that `cuts` leave of the frame's edge from `from` to `to`,
/// each named by its place counted from the edge's start, or from its end.
fn fields(
    cuts: &[f64],
    from: f64,
    to: f64,
    from_end: bool,
    name: impl Fn(usize) -> String,
) -> Vec<ZoneField> {
    let mut ends: Vec<f64> = vec![from];
    ends.extend(cuts.iter().copied().filter(|c| *c > from && *c < to));
    ends.push(to);
    let count = ends.len() - 1;
    ends.windows(2)
        .enumerate()
        .map(|(i, w)| ZoneField {
            name: name(if from_end { count - 1 - i } else { i }),
            from: w[0],
            to: w[1],
        })
        .collect()
}

impl ZoneGrid {
    /// The zones a template marks on a sheet of this size lying `width` x
    /// `height`; None when it marks none.
    pub fn of(template: &SheetTemplate, size: SheetSize, width: f64, height: f64) -> Option<Self> {
        if !template.zones_shown() {
            return None;
        }
        let (min, max) = template.frame(width, height);
        if min[0] >= max[0] || min[1] >= max[1] {
            return None;
        }
        Some(Self::within(size, width, height, min, max))
    }

    /// The zones of a whole sheet of this size lying `width` x `height`,
    /// whatever its margins: for a sheet that marks none (mitcad#7074).
    pub fn of_sheet(size: SheetSize, width: f64, height: f64) -> Self {
        Self::within(size, width, height, [0.0; 2], [width, height])
    }

    /// The fields of a sheet by its size's rule, those inside the box from
    /// `min` to `max`.
    fn within(size: SheetSize, width: f64, height: f64, min: P2, max: P2) -> Self {
        let asme = asme_fields(size);
        let (across, up) = match asme {
            Some((long, short)) => {
                let (columns, rows) = if width >= height {
                    (long, short)
                } else {
                    (short, long)
                };
                (equal_cuts(width, columns), equal_cuts(height, rows))
            }
            None => (iso_cuts(width), iso_cuts(height)),
        };
        Self {
            columns: fields(&across, min[0], max[0], asme.is_some(), |i| {
                (i + 1).to_string()
            }),
            rows: fields(&up, min[1], max[1], asme.is_none(), letters),
            all_sides: size != SheetSize::A4,
        }
    }

    /// The zone a place on the sheet is in, `A2`; the nearest one for a
    /// place outside the frame, the one below or on the right for a place
    /// where two meet.
    pub fn zone(&self, at: P2) -> String {
        let row = self.rows.iter().find(|f| at[1] <= f.to);
        let column = self.columns.iter().find(|f| at[0] < f.to);
        let name = |field: Option<&ZoneField>| field.map_or("", |f| f.name.as_str()).to_owned();
        format!(
            "{}{}",
            name(row.or(self.rows.last())),
            name(column.or(self.columns.last()))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::Orientation;
    use super::*;

    /// A template of these margins that marks its zones.
    fn zoned(margins: [f64; 4]) -> SheetTemplate {
        serde_json::from_value(serde_json::json!({
            "id": "zoned", "name": "Zoned", "margins": margins, "zones": true,
            "title_block": {"width": 100, "height": 20},
        }))
        .unwrap()
    }

    fn grid(size: SheetSize, orientation: Orientation, margins: [f64; 4]) -> ZoneGrid {
        let (w, h) = size.oriented(orientation);
        ZoneGrid::of(&zoned(margins), size, w, h).unwrap()
    }

    fn names(fields: &[ZoneField]) -> String {
        let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
        names.join(" ")
    }

    const ISO: [f64; 4] = [20.0, 10.0, 10.0, 10.0];
    const ANSI: [f64; 4] = [12.7; 4];

    #[test]
    fn iso_sizes_have_the_fields_of_iso_5457() {
        for (size, long, short) in [
            (SheetSize::A0, 24, 16),
            (SheetSize::A1, 16, 12),
            (SheetSize::A2, 12, 8),
            (SheetSize::A3, 8, 6),
            (SheetSize::A4, 6, 4),
        ] {
            let g = grid(size, Orientation::Landscape, ISO);
            assert_eq!((g.columns.len(), g.rows.len()), (long, short), "{size:?}");
            let g = grid(size, Orientation::Portrait, ISO);
            assert_eq!((g.columns.len(), g.rows.len()), (short, long), "{size:?}");
            assert_eq!(g.all_sides, size != SheetSize::A4);
        }
        // A3: 50 mm fields from the middle, the corners the rest inside the
        // frame; A at the top and 1 on the left.
        let g = grid(SheetSize::A3, Orientation::Landscape, ISO);
        assert_eq!(names(&g.columns), "1 2 3 4 5 6 7 8");
        assert_eq!(names(&g.rows), "F E D C B A");
        let ends: Vec<f64> = g.columns.iter().map(|f| f.to).collect();
        assert_eq!(
            ends,
            [60.0, 110.0, 160.0, 210.0, 260.0, 310.0, 360.0, 410.0]
        );
        assert_eq!(g.columns[0].from, 20.0);
        assert_eq!((g.rows[0].from, g.rows[0].to), (10.0, 48.5));
        // I and O are left out.
        let g = grid(SheetSize::A0, Orientation::Landscape, ISO);
        assert_eq!(names(&g.rows), "R Q P N M L K J H G F E D C B A");
    }

    #[test]
    fn ansi_sizes_have_the_fields_of_asme_y14_1() {
        for (size, long, short) in [
            (SheetSize::AnsiA, 2, 2),
            (SheetSize::AnsiB, 4, 2),
            (SheetSize::AnsiC, 4, 4),
            (SheetSize::AnsiD, 8, 4),
            (SheetSize::AnsiE, 8, 8),
        ] {
            let g = grid(size, Orientation::Landscape, ANSI);
            assert_eq!((g.columns.len(), g.rows.len()), (long, short), "{size:?}");
            let g = grid(size, Orientation::Portrait, ANSI);
            assert_eq!((g.columns.len(), g.rows.len()), (short, long), "{size:?}");
            assert!(g.all_sides);
        }
        // B: 4.25 in and 5.5 in fields of the sheet; A at the bottom and 1
        // on the right.
        let g = grid(SheetSize::AnsiB, Orientation::Landscape, ANSI);
        assert_eq!(names(&g.columns), "4 3 2 1");
        assert_eq!(names(&g.rows), "A B");
        assert!((g.columns[0].to - 4.25 * 25.4).abs() < 1e-9);
        assert!((g.rows[0].to - 5.5 * 25.4).abs() < 1e-9);
    }

    #[test]
    fn a_place_is_in_one_zone_and_outside_the_frame_in_the_nearest() {
        let g = grid(SheetSize::A3, Orientation::Landscape, ISO);
        assert_eq!(g.zone([30.0, 280.0]), "A1");
        assert_eq!(g.zone([85.0, 220.0]), "B2");
        assert_eq!(g.zone([400.0, 20.0]), "F8");
        assert_eq!(g.zone([-50.0, 400.0]), "A1");
        assert_eq!(g.zone([900.0, -3.0]), "F8");
        // The title block of an ANSI sheet in A1.
        let g = grid(SheetSize::AnsiD, Orientation::Landscape, ANSI);
        assert_eq!(g.zone([840.0, 20.0]), "A1");
        assert_eq!(g.zone([20.0, 540.0]), "D8");
    }

    #[test]
    fn a_sheet_without_marks_has_the_same_fields_over_the_whole_sheet() {
        let a3 = ZoneGrid::of_sheet(SheetSize::A3, 420.0, 297.0);
        assert_eq!((a3.columns[0].from, a3.columns[7].to), (0.0, 420.0));
        assert_eq!(a3.zone([100.0, 200.0]), "B2");
        assert_eq!(a3.zone([0.0, 297.0]), "A1");
        assert_eq!(a3.zone([420.0, 0.0]), "F8");
        assert_eq!(a3.zone([211.0, 148.0]), "D5");
        // The margins of the built-in templates change no name.
        for size in SheetSize::ALL {
            let margins = if asme_fields(size).is_some() {
                ANSI
            } else {
                ISO
            };
            for orientation in [Orientation::Landscape, Orientation::Portrait] {
                let (w, h) = size.oriented(orientation);
                let whole = ZoneGrid::of_sheet(size, w, h);
                let marked = grid(size, orientation, margins);
                assert_eq!(names(&whole.columns), names(&marked.columns), "{size:?}");
                assert_eq!(names(&whole.rows), names(&marked.rows), "{size:?}");
            }
        }
    }

    #[test]
    fn a_place_where_two_fields_meet_is_in_the_one_below_and_on_the_right() {
        // The middle of an A4 sheet lies on both of its middle lines.
        let a4 = ZoneGrid::of_sheet(SheetSize::A4, 297.0, 210.0);
        assert_eq!(a4.zone([148.5, 105.0]), "C4");
        assert_eq!(a4.zone([148.4, 105.1]), "B3");
    }

    #[test]
    fn a_size_of_its_own_and_wide_margins_keep_their_fields_in_the_frame() {
        // By ISO 5457, at least two fields each way.
        let small = SheetSize::Custom {
            width: 60.0,
            height: 40.0,
        };
        let g = grid(small, Orientation::Landscape, [5.0; 4]);
        assert_eq!(
            (names(&g.columns), names(&g.rows)),
            ("1 2".into(), "B A".into())
        );
        // A field wholly in a margin is none, and the names start at the
        // frame.
        let g = grid(
            SheetSize::A3,
            Orientation::Landscape,
            [120.0, 10.0, 10.0, 10.0],
        );
        assert_eq!(names(&g.columns), "1 2 3 4 5 6");
        assert_eq!((g.columns[0].from, g.columns[0].to), (120.0, 160.0));
        // Past Z, on a sheet several metres high.
        assert_eq!([letters(23), letters(24), letters(48)], ["Z", "AA", "BA"]);
    }

    #[test]
    fn no_zones_without_the_option_or_without_the_frame() {
        let (w, h) = (420.0, 297.0);
        let mut t = zoned(ISO);
        assert!(ZoneGrid::of(&t, SheetSize::A3, w, h).is_some());
        t.show_frame = false;
        assert!(ZoneGrid::of(&t, SheetSize::A3, w, h).is_none());
        t.show_frame = true;
        t.zones = false;
        assert!(ZoneGrid::of(&t, SheetSize::A3, w, h).is_none());
        assert!(serde_json::to_value(&t).unwrap().get("zones").is_none());
        // A margin with no room for the marks is refused only with them.
        t.margins[3] = 1.0;
        t.check().unwrap();
        t.zones = true;
        assert!(t.check().unwrap_err().contains("zones need margins"));
    }
}
