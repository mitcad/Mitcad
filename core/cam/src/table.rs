// SPDX-License-Identifier: MIT
//! The machine's table (docs/cam.md, "The machine's table"): a T-slot
//! table, a plate with a grid of holes, a router's bed or the shape of a
//! part file, with its size
//! and, when known, where it is on the machine. It is drawn under the
//! stock in Simulate; nothing is checked against it.
//!
//! The table's own coordinates: the origin at the top's front left corner,
//! X to the right, Y to the back, Z up, so the table is below Z0. A
//! milling setup's work axes are taken along them.

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::machine::{Bounds, Placement};
use crate::toolpath::P3;

/// The longest side a table may have (mm).
const MAX_SIZE: f64 = 20_000.0;
/// The most holes a grid may have.
const MAX_HOLES: usize = 10_000;
/// The most T-slots a table may have.
const MAX_SLOTS: u32 = 100;

/// The most triangles a part's table may have.
pub const MAX_PART_TRIANGLES: usize = 60_000;
/// A face this near to level is the table's top (its normal's Z).
const LEVEL: f64 = 0.9999;
/// Level faces this close in height are one top (mm).
const SAME_HEIGHT: f64 = 0.01;

/// A part's mesh as files keep it: the vertices' little-endian f32 and the
/// triangles' u32, each base64 (the model packs and reads them).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PackedMesh {
    pub vertices: String,
    pub triangles: String,
}

/// What kind of table it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TableKind {
    /// T-slots along X, in the middle of the table's depth.
    TSlot {
        slots: u32,
        /// From one slot's middle to the next.
        pitch: f64,
        /// The slot's opening at the top; below it the usual wider part
        /// for the T-nut's head.
        width: f64,
    },
    /// A plate with a grid of holes.
    GridPlate {
        /// From one hole to the next, along X and Y.
        pitch: f64,
        /// The first hole (A1) from the front left corner.
        first: [f64; 2],
        hole_diameter: f64,
        /// A counterbore round each hole (a dowel's or a stud's seat):
        /// its diameter and depth.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counterbore: Option<[f64; 2]>,
    },
    /// A flat bed (a router's).
    Bed,
    /// The shape of a part file, in the table's coordinates: its top at
    /// Z0, the top's front left corner at the origin.
    Part {
        /// The file's name (shown, not read).
        file: String,
        mesh: PackedMesh,
    },
}

impl TableKind {
    /// Its name in files and queries.
    pub fn id(&self) -> &'static str {
        match self {
            TableKind::TSlot { .. } => "t_slot",
            TableKind::GridPlate { .. } => "grid_plate",
            TableKind::Bed => "bed",
            TableKind::Part { .. } => "part",
        }
    }
}

/// A machine's table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// Along X, along Y and the thickness (mm).
    pub size: P3,
    #[serde(flatten)]
    pub kind: TableKind,
    /// The top's front left corner in machine coordinates: where the gauge
    /// line would touch it. None: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<P3>,
}

/// The way that is up in a part file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartUp {
    #[default]
    Z,
    Y,
    X,
}

/// A triangle looking straight up: its height, area and corners.
type LevelFace = (f64, f64, [P3; 3]);

/// A table's shape from a part's mesh: the vertices turned so that `up` is
/// Z and moved into the table's coordinates, and the table's size. The top
/// is the height with the most flat area facing up, so that stops or a vise
/// left on the table do not count; the size along X and Y is that top's,
/// the thickness from it down to the part's lowest point.
pub fn table_from_mesh(
    vertices: &[P3],
    triangles: &[[u32; 3]],
    up: PartUp,
) -> Result<(P3, Vec<P3>), CamError> {
    let no = |why: &str| Err(CamError::new(why.to_owned()));
    if triangles.len() > MAX_PART_TRIANGLES {
        return no(
            "The part has too much detail for a table: take the small screws, threads and texts out of it.",
        );
    }
    let turned: Vec<P3> = vertices
        .iter()
        .map(|&[x, y, z]| match up {
            PartUp::Z => [x, y, z],
            PartUp::Y => [x, -z, y],
            PartUp::X => [y, z, x],
        })
        .collect();
    let mut level: Vec<LevelFace> = Vec::new();
    for t in triangles {
        let mut p = [[0.0; 3]; 3];
        for (corner, &i) in p.iter_mut().zip(t) {
            match turned.get(i as usize) {
                Some(v) if v.iter().all(|c| c.is_finite()) => *corner = *v,
                _ => return no("The part's shape cannot be read."),
            }
        }
        let [u, w] = [1, 2].map(|k| [0, 1, 2].map(|c| p[k][c] - p[0][c]));
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        let length = n.iter().map(|c| c * c).sum::<f64>().sqrt();
        if length > 0.0 && n[2] >= LEVEL * length {
            level.push((p[0][2], length / 2.0, p));
        }
    }
    level.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The heights with their areas; of equal ones the higher.
    let mut best: Option<(f64, &[LevelFace])> = None;
    for group in level.chunk_by(|a, b| b.0 - a.0 <= SAME_HEIGHT) {
        let area: f64 = group.iter().map(|f| f.1).sum();
        if best.is_none_or(|(most, _)| area >= most * (1.0 - 1e-9)) {
            best = Some((area, group));
        }
    }
    let Some((_, top)) = best else {
        return no(
            "The part has no flat face looking up to be the table's top: choose which way is up in the file.",
        );
    };
    let height = top.last().map_or(0.0, |f| f.0);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in top.iter().flat_map(|f| f.2) {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let lowest = turned.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let size = [hi[0] - lo[0], hi[1] - lo[1], height - lowest];
    if !size.iter().all(|s| *s > 0.0 && *s <= MAX_SIZE) {
        return no("The part is no table: it has no length, width or thickness, or is over 20 m.");
    }
    let moved = turned
        .iter()
        .map(|p| [p[0] - lo[0], p[1] - lo[1], p[2] - height])
        .collect();
    Ok((size, moved))
}

/// A hole of a grid plate.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableHole {
    /// Its column as a letter along X and its row as a number along Y:
    /// `A1` is the first, `C2` the third along X in the second row.
    pub name: String,
    /// In the table's coordinates.
    pub at: [f64; 2],
}

/// A column's letters: A to Z, then AA, AB ...
fn column_name(mut column: usize) -> String {
    let mut name = Vec::new();
    loop {
        name.insert(0, b'A' + (column % 26) as u8);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    String::from_utf8_lossy(&name).into_owned()
}

/// How many holes of `pitch` fit from `first` to the far edge.
fn count(first: f64, pitch: f64, size: f64) -> usize {
    ((size - first) / pitch + 1e-9).floor() as usize + 1
}

impl Table {
    /// What is wrong with it, in words.
    pub fn validate(&self) -> Result<(), CamError> {
        let no = |why: &str| Err(CamError::new(why.to_owned()));
        let size = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_SIZE;
        if !self.size.iter().all(|v| size(*v)) {
            return no("The table's length, depth and thickness must be above zero, at most 20 m.");
        }
        if self
            .position
            .is_some_and(|p| !p.iter().all(|v| v.is_finite()))
        {
            return no("The table's position must be numbers.");
        }
        match self.kind {
            TableKind::TSlot {
                slots,
                pitch,
                width,
            } => {
                if !(1..=MAX_SLOTS).contains(&slots) {
                    return no("A T-slot table has 1 to 100 slots.");
                }
                if !size(width) || !size(pitch) {
                    return no("The T-slots' width and spacing must be above zero.");
                }
                let [_, head, _] = slot_shape(width);
                if slots > 1 && pitch <= head {
                    return no("The T-slots stand too close together for their width.");
                }
                if f64::from(slots - 1) * pitch + head >= self.size[1] {
                    return no("The T-slots do not fit on the table's depth.");
                }
                if slot_depth(width) >= self.size[2] {
                    return no("The table is too thin for its T-slots.");
                }
            }
            TableKind::GridPlate {
                pitch,
                first,
                hole_diameter,
                counterbore,
            } => {
                if !size(pitch) || !size(hole_diameter) {
                    return no("The holes' spacing and diameter must be above zero.");
                }
                let widest = counterbore.map_or(hole_diameter, |c| c[0].max(hole_diameter));
                if let Some([diameter, depth]) = counterbore
                    && !(size(diameter) && size(depth) && diameter > hole_diameter)
                {
                    return no("A counterbore is wider than its hole and deeper than zero.");
                }
                if counterbore.is_some_and(|c| c[1] >= self.size[2]) {
                    return no("The counterbores are deeper than the plate is thick.");
                }
                if widest >= pitch {
                    return no("The holes stand too close together for their diameter.");
                }
                if !(0..2)
                    .all(|k| first[k].is_finite() && first[k] >= 0.0 && first[k] <= self.size[k])
                {
                    return no("The first hole must be on the plate.");
                }
                let holes = count(first[0], pitch, self.size[0]).saturating_mul(count(
                    first[1],
                    pitch,
                    self.size[1],
                ));
                if holes > MAX_HOLES {
                    return no("A plate has at most 10000 holes: the spacing is too small.");
                }
            }
            TableKind::Bed | TableKind::Part { .. } => {}
        }
        Ok(())
    }

    /// The holes of a grid plate, row by row; none for another kind.
    pub fn holes(&self) -> Vec<TableHole> {
        let TableKind::GridPlate { pitch, first, .. } = self.kind else {
            return Vec::new();
        };
        let along = count(first[0], pitch, self.size[0]);
        let rows = count(first[1], pitch, self.size[1]);
        (0..rows)
            .flat_map(|row| {
                (0..along).map(move |column| TableHole {
                    name: format!("{}{}", column_name(column), row + 1),
                    at: [
                        first[0] + column as f64 * pitch,
                        first[1] + row as f64 * pitch,
                    ],
                })
            })
            .collect()
    }

    /// The table's material as boxes in its own coordinates: one for a
    /// plate or a bed (its holes are left to [`Self::holes`]), the pieces
    /// round the slots for a T-slot table; none for a part's, which has its
    /// own shape.
    pub fn boxes(&self) -> Vec<Bounds> {
        if matches!(self.kind, TableKind::Part { .. }) {
            return Vec::new();
        }
        let [x, y, t] = self.size;
        let piece = |y0: f64, y1: f64, z0: f64, z1: f64| Bounds {
            min: [0.0, y0, z0],
            max: [x, y1, z1],
        };
        let TableKind::TSlot {
            slots,
            pitch,
            width,
        } = self.kind
        else {
            return vec![piece(0.0, y, -t, 0.0)];
        };
        let [neck, head, head_height] = slot_shape(width);
        let mut out = vec![piece(0.0, y, -t, -(neck + head_height))];
        let first = (y - f64::from(slots - 1) * pitch) / 2.0;
        // The material between the slots, in the wide part and in the neck.
        for (wide, low, high) in [(head, -(neck + head_height), -neck), (width, -neck, 0.0)] {
            let mut from = 0.0;
            for k in 0..slots {
                let middle = first + f64::from(k) * pitch;
                out.push(piece(from, middle - wide / 2.0, low, high));
                from = middle + wide / 2.0;
            }
            out.push(piece(from, y, low, high));
        }
        out
    }

    /// Where the table's origin is in the work coordinates: by its
    /// position when that and the work zero's place on the machine are
    /// known; otherwise under the middle of the stock, touching its
    /// bottom. With it whether it is the known place.
    pub fn origin_in_work(&self, placement: Option<&Placement>, stock: &Bounds) -> (P3, bool) {
        if let (Some(at), Some(zero)) = (self.position, placement) {
            let o = zero.work_origin;
            return ([at[0] - o[0], at[1] - o[1], at[2] - o[2]], true);
        }
        let middle = |k: usize| (stock.min[k] + stock.max[k] - self.size[k]) / 2.0;
        ([middle(0), middle(1), stock.min[2]], false)
    }
}

/// A T-slot's neck depth, its head's width and height for an opening, near
/// the usual proportions of the standard slots.
fn slot_shape(width: f64) -> P3 {
    [1.2 * width, 1.75 * width, 0.75 * width]
}

/// A T-slot's whole depth.
fn slot_depth(width: f64) -> f64 {
    let [neck, _, head_height] = slot_shape(width);
    neck + head_height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate() -> Table {
        Table {
            size: [1400.0, 500.0, 50.0],
            kind: TableKind::GridPlate {
                pitch: 50.0,
                first: [25.0, 25.0],
                hole_diameter: 12.0,
                counterbore: Some([14.0, 5.0]),
            },
            position: None,
        }
    }

    fn slots() -> Table {
        Table {
            size: [900.0, 400.0, 60.0],
            kind: TableKind::TSlot {
                slots: 3,
                pitch: 100.0,
                width: 16.0,
            },
            position: None,
        }
    }

    #[test]
    fn a_plates_holes_are_named_by_column_and_row() {
        let holes = plate().holes();
        assert_eq!(holes.len(), 28 * 10);
        assert_eq!((holes[0].name.as_str(), holes[0].at), ("A1", [25.0, 25.0]));
        let c3 = holes.iter().find(|h| h.name == "C3").unwrap();
        assert_eq!(c3.at, [125.0, 125.0]);
        // Past Z the columns go on with two letters.
        let last = holes.last().unwrap();
        assert_eq!((last.name.as_str(), last.at), ("AB10", [1375.0, 475.0]));
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
        assert!(slots().holes().is_empty());
        // A hole right on the far edge counts, whatever the rounding.
        assert_eq!(count(0.1, 0.1, 0.3), 3);
    }

    #[test]
    fn a_t_slot_tables_boxes_leave_the_slots_open() {
        let boxes = slots().boxes();
        assert_eq!(boxes.len(), 1 + 4 + 4);
        let solid = |p: P3| boxes.iter().any(|b| b.contains(p));
        // The middle slot at Y200: open at the top and wider below.
        assert!(!solid([450.0, 200.0, -1.0]));
        assert!(solid([450.0, 210.0, -1.0]));
        assert!(!solid([450.0, 210.0, -25.0]));
        assert!(solid([450.0, 200.0, -40.0]));
        // Nothing stands out of the table's size.
        for b in &boxes {
            assert!((0..3).all(|k| b.min[k] < b.max[k]), "{b:?}");
            assert!(b.min[1] >= 0.0 && b.max[1] <= 400.0 && b.min[2] >= -60.0 && b.max[2] <= 0.0);
        }
        assert_eq!(plate().boxes().len(), 1);
    }

    #[test]
    fn the_table_is_where_it_is_known_to_be_or_under_the_stock() {
        let stock = Bounds {
            min: [-50.0, -30.0, -20.0],
            max: [50.0, 30.0, 0.0],
        };
        let zero = Placement {
            work_origin: [-400.0, -250.0, -300.0],
        };
        let mut table = plate();
        // Under the middle of the stock, touching it.
        let under = ([-700.0, -250.0, -20.0], false);
        assert_eq!(table.origin_in_work(Some(&zero), &stock), under);
        table.position = Some([-900.0, -480.0, -420.0]);
        assert_eq!(table.origin_in_work(None, &stock), under);
        let known = ([-500.0, -230.0, -120.0], true);
        assert_eq!(table.origin_in_work(Some(&zero), &stock), known);
    }

    #[test]
    fn a_table_that_cannot_be_is_refused_in_words() {
        assert!(plate().validate().is_ok());
        assert!(slots().validate().is_ok());
        let refused = |change: &dyn Fn(&mut Table), table: Table, why: &str| {
            let mut t = table;
            change(&mut t);
            let said = t.validate().unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
        };
        refused(&|t| t.size[2] = 0.0, plate(), "above zero");
        refused(&|t| t.size[0] = f64::NAN, plate(), "above zero");
        refused(
            &|t| t.position = Some([f64::INFINITY; 3]),
            plate(),
            "position",
        );
        refused(&|t| t.size[2] = 20.0, slots(), "too thin");
        refused(&|t| t.size[1] = 200.0, slots(), "do not fit");
        let grid = |pitch: f64, first: [f64; 2], counterbore: Option<[f64; 2]>| {
            move |t: &mut Table| {
                t.kind = TableKind::GridPlate {
                    pitch,
                    first,
                    hole_diameter: 12.0,
                    counterbore,
                };
            }
        };
        refused(&grid(12.0, [25.0; 2], None), plate(), "too close together");
        refused(&grid(50.0, [-1.0, 25.0], None), plate(), "on the plate");
        refused(
            &grid(50.0, [25.0; 2], Some([10.0, 5.0])),
            plate(),
            "wider than its hole",
        );
        refused(
            &grid(50.0, [25.0; 2], Some([14.0, 50.0])),
            plate(),
            "deeper than the plate",
        );
        refused(
            &grid(12.5, [25.0; 2], None),
            Table {
                size: [5000.0, 5000.0, 50.0],
                ..plate()
            },
            "at most 10000",
        );
    }

    /// A box's triangles, wound to look out.
    fn solid(lo: P3, hi: P3, vertices: &mut Vec<P3>, triangles: &mut Vec<[u32; 3]>) {
        let at = u32::try_from(vertices.len()).unwrap();
        for k in 0..8 {
            vertices.push([0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] }));
        }
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            triangles.push([at + a, at + b, at + c]);
            triangles.push([at + a, at + c, at + d]);
        }
    }

    #[test]
    fn a_parts_top_is_its_largest_level_face_whatever_stands_on_it() {
        // A table 400 x 200 x 40 away from the origin, a stop 30 high on it
        // and a narrow foot below.
        let (mut v, mut t) = (Vec::new(), Vec::new());
        solid([100.0, 50.0, 10.0], [500.0, 250.0, 50.0], &mut v, &mut t);
        solid([100.0, 50.0, 50.0], [120.0, 90.0, 80.0], &mut v, &mut t);
        solid([200.0, 100.0, 0.0], [300.0, 200.0, 10.0], &mut v, &mut t);
        let (size, moved) = table_from_mesh(&v, &t, PartUp::Z).unwrap();
        assert_eq!(size, [400.0, 200.0, 50.0]);
        // The stop stands up from Z0, the corner is the origin.
        assert_eq!(moved[7], [400.0, 200.0, 0.0]);
        assert_eq!(moved[15], [20.0, 40.0, 30.0]);
        // The same part drawn with Y or X up.
        let y_up: Vec<P3> = v.iter().map(|p| [p[0], p[2], -p[1]]).collect();
        assert_eq!(
            table_from_mesh(&y_up, &t, PartUp::Y).unwrap(),
            (size, moved.clone())
        );
        let x_up: Vec<P3> = v.iter().map(|p| [p[2], p[0], p[1]]).collect();
        assert_eq!(
            table_from_mesh(&x_up, &t, PartUp::X).unwrap(),
            (size, moved)
        );
    }

    #[test]
    fn a_part_that_is_no_table_is_refused_in_words() {
        let refused = |v: &[P3], t: &[[u32; 3]], why: &str| {
            let said = table_from_mesh(v, t, PartUp::Z).unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
        };
        let flat = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        refused(&flat, &[], "no flat face");
        refused(&flat, &[[0, 2, 1]], "no flat face");
        refused(&flat, &[[0, 1, 2]], "no table");
        refused(&flat, &[[0, 1, 9]], "cannot be read");
        refused(&flat, &vec![[0, 1, 2]; MAX_PART_TRIANGLES + 1], "too much");
    }

    #[test]
    fn a_table_is_kept_as_written() {
        let part = Table {
            size: [400.0, 200.0, 50.0],
            kind: TableKind::Part {
                file: "Table.step".to_owned(),
                mesh: PackedMesh {
                    vertices: "AAAA".to_owned(),
                    triangles: "AAAA".to_owned(),
                },
            },
            position: None,
        };
        assert!(part.boxes().is_empty() && part.holes().is_empty());
        for table in [plate(), slots(), part] {
            let text = serde_json::to_string(&table).unwrap();
            assert!(!text.contains("position"), "{text}");
            assert_eq!(serde_json::from_str::<Table>(&text).unwrap(), table);
        }
        let bed: Table =
            serde_json::from_str(r#"{"kind": "bed", "size": [1300, 2500, 30]}"#).unwrap();
        assert_eq!(bed.kind, TableKind::Bed);
    }
}
