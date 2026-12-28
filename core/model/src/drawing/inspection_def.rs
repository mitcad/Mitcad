// SPDX-License-Identifier: MIT
//! The inspection items of a drawing (mitcad#6963): the **inspection
//! balloons** that number dimensions and other annotations of its sheets
//! for a report, the **fiducials** that show an item's number wherever it
//! helps, and the **inspection tables** that list the items for the
//! inspector to fill in.
//!
//! An item's number runs once per drawing, over all its sheets, in the
//! order the annotations were picked. Its balloon names the annotation it
//! stands beside by the annotation's id ([`InspectionBalloon::of`]), so it
//! follows the annotation when it moves; when the annotation is deleted
//! the balloon stays, broken, with what was typed for it, until it is
//! deleted or the items are renumbered ([`Drawing::renumber_inspection`]).
//! What is typed in an inspection table (an item's name, a value where the
//! annotation writes none, the table's own columns) is kept with the item's
//! balloon ([`InspectionBalloon::cells`]), by the column's key: it stays
//! with its row however the table is sorted, and every inspection table of
//! the drawing shows it.
//!
//! They are kept by the sheet they are on ([`SheetInspection`]); their ids
//! are of the drawing's annotations' kind. They are laid out by the drawing
//! crate (`mitcad-model-drawing`, its `inspection`), above the model.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::P2;
use super::annotate_def::{AnnotationColor, MAX_TEXT_HEIGHT, TextColor};
use super::def::Drawing;
use super::tables_def::{COLUMN_HEADER_MAX, TableSettings};

/// The columns of an inspection table, in their order.
pub const INSPECTION_COLUMNS: [&str; 8] = [
    "item",
    "name",
    "dimension",
    "tolerance",
    "fiducial",
    "inspected_value",
    "inspection_date",
    "inspector",
];
/// Its columns filled in by hand on the printed sheet, or in the PDF's
/// fields: their cells are always blank on the sheet.
pub const HAND_COLUMNS: [&str; 3] = ["inspected_value", "inspection_date", "inspector"];
/// The labels of the final sign-off row's cells, in their order; the last
/// is signed.
pub const SIGN_OFF_LABELS: [&str; 6] = [
    "Serial Number",
    "Purchase Order",
    "Company Name",
    "Signatory",
    "Date-Time",
    "Signature",
];
/// What the key of a column of a table's own starts with; the rest is the
/// name it was added by.
const OWN_PREFIX: &str = "own:";
/// The most columns of its own an inspection table has.
pub const OWN_COLUMNS_MAX: usize = 50;
/// The longest text typed in a cell, in characters.
pub const INSPECTION_CELL_MAX: usize = 2000;
/// The largest number an item takes.
pub const INSPECTION_ITEM_MAX: u32 = 1_000_000;

/// The key of a table's own column of this name.
pub fn own_column(name: &str) -> String {
    format!("{OWN_PREFIX}{}", name.trim())
}

/// The name a table's own column was added by, from its key; None for one
/// of [`INSPECTION_COLUMNS`].
pub fn own_column_name(column: &str) -> Option<&str> {
    column.strip_prefix(OWN_PREFIX)
}

/// The header of a column of an inspection table without a header typed
/// for it.
pub fn inspection_header(column: &str) -> String {
    match column {
        "item" => "Item Number",
        "name" => "Name",
        "dimension" => "Dimension",
        "tolerance" => "Tolerance",
        "fiducial" => "Fiducial",
        "inspected_value" => "Inspected Value",
        "inspection_date" => "Inspection Date",
        "inspector" => "Inspector",
        other => own_column_name(other).unwrap_or(other),
    }
    .to_owned()
}

/// Whether a cell of this column is typed in the table: the name, the
/// dimension and the tolerance (where the annotation writes none of its
/// own) and the table's own columns.
pub fn is_typed_column(column: &str) -> bool {
    matches!(column, "name" | "dimension" | "tolerance") || own_column_name(column).is_some()
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn check_point(at: P2, what: &str) -> Result<(), String> {
    if at.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{what} is not a point"))
    }
}

fn check_height(height: Option<f64>) -> Result<(), String> {
    match height {
        Some(h) if !(h.is_finite() && h > 0.0 && h <= MAX_TEXT_HEIGHT) => Err(format!(
            "a text height is more than 0 and at most {MAX_TEXT_HEIGHT} mm"
        )),
        _ => Ok(()),
    }
}

/// An inspection item's balloon: its number in a hexagon on a short leader
/// from the annotation it numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionBalloon {
    /// Unique among the drawing's annotations.
    pub id: u32,
    /// Its item number, unique among the drawing's inspection balloons,
    /// from 1.
    pub item: u32,
    /// The annotation it numbers, on its own sheet.
    pub of: u32,
    /// Its middle from the middle of the annotation's text, paper mm.
    pub offset: P2,
    /// What was typed for it in the inspection tables, by the columns'
    /// keys.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cells: BTreeMap<String, String>,
    /// Its letters' height, paper mm; the drawing's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
}

impl InspectionBalloon {
    pub fn check(&self) -> Result<(), String> {
        if !(1..=INSPECTION_ITEM_MAX).contains(&self.item) {
            return Err(format!(
                "an inspection item's number is from 1 to {INSPECTION_ITEM_MAX}"
            ));
        }
        check_point(self.offset, "an inspection balloon's place")?;
        for (column, text) in &self.cells {
            if !is_typed_column(column) {
                return Err(NOT_TYPED.to_owned());
            }
            if text.chars().count() > INSPECTION_CELL_MAX {
                return Err(format!(
                    "a cell's text is {INSPECTION_CELL_MAX} characters at most"
                ));
            }
        }
        check_height(self.height)
    }

    /// A cell's text typed, or cleared when it is blank or none; refused
    /// in a column that takes none.
    pub fn type_cell(&mut self, column: &str, text: Option<&str>) -> Result<(), String> {
        if !is_typed_column(column) {
            return Err(NOT_TYPED.to_owned());
        }
        match text.map(str::trim).filter(|t| !t.is_empty()) {
            Some(text) => {
                self.cells.insert(column.to_owned(), text.to_owned());
            }
            None => {
                self.cells.remove(column);
            }
        }
        Ok(())
    }
}

/// Why a cell takes no typed text.
const NOT_TYPED: &str = "an inspection table's name, dimension, tolerance and own columns are \
                         typed: the others are worked out, or filled in by the inspector";

/// An inspection item's number in a triangle, placed freely on a sheet: a
/// mark the table refers to, with no datum behind it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fiducial {
    /// Unique among the drawing's annotations.
    pub id: u32,
    /// The inspection balloon whose number it shows, on any sheet.
    pub balloon: u32,
    /// The view of its sheet it is placed on and moves with; none on the
    /// sheet itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<u32>,
    /// Its middle on the sheet, mm; from its view's place on a view.
    pub at: P2,
    /// Its letters' height, paper mm; the drawing's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
}

impl Fiducial {
    pub fn check(&self) -> Result<(), String> {
        check_point(self.at, "a fiducial's place")?;
        check_height(self.height)
    }
}

/// An inspection table: one row per inspection balloon of the drawing, on
/// whatever sheet, and the final sign-off row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionTable {
    /// Unique among the drawing's annotations.
    pub id: u32,
    /// Its place, columns, sort, title, formats, split and dock, as every
    /// table's; its columns are [`INSPECTION_COLUMNS`] and its own
    /// ([`own_column`]).
    pub table: TableSettings,
    /// The names of its own columns, shown or not, in the order they were
    /// added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_columns: Vec<String>,
    /// Whether the final sign-off row is under its rows.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub sign_off: bool,
    /// Its letters' height, paper mm (3.5 draws a table at its usual
    /// size); the drawing's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
}

/// Why its own columns cannot be, if they cannot: each has a name, once.
fn check_own_columns(names: &[String]) -> Result<(), String> {
    if names.len() > OWN_COLUMNS_MAX {
        return Err(format!(
            "an inspection table has {OWN_COLUMNS_MAX} columns of its own at most"
        ));
    }
    for (i, name) in names.iter().enumerate() {
        if name.trim().is_empty() || name.trim() != name {
            return Err("each column added to an inspection table has a name".to_owned());
        }
        if name.chars().count() > COLUMN_HEADER_MAX {
            return Err(format!(
                "a column's name is {COLUMN_HEADER_MAX} characters at most"
            ));
        }
        if names[..i].contains(name) {
            return Err(format!("the table already has the column {name}"));
        }
    }
    Ok(())
}

/// The columns an inspection table can show: MitCad's, then its own.
pub fn known_columns(own: &[String]) -> Vec<String> {
    INSPECTION_COLUMNS
        .iter()
        .map(|c| (*c).to_owned())
        .chain(own.iter().map(|name| own_column(name)))
        .collect()
}

/// The columns it shows, in order: those chosen, else all it can show.
pub fn shown_columns(table: &TableSettings, own: &[String]) -> Vec<String> {
    if table.columns.is_empty() {
        known_columns(own)
    } else {
        table.columns.clone()
    }
}

/// Why an inspection table's settings and own columns cannot be kept, if
/// they cannot.
pub fn check_table(table: &TableSettings, own: &[String]) -> Result<(), String> {
    check_own_columns(own)?;
    let known = known_columns(own);
    let knows = |c: &str| known.iter().any(|k| k == c);
    for (i, column) in table.columns.iter().enumerate() {
        if !knows(column) {
            return Err(format!(
                "an inspection table has no column {}: add it to its own columns first",
                own_column_name(column).unwrap_or(column)
            ));
        }
        if table.columns[..i].contains(column) {
            return Err(format!(
                "the column {} is there twice",
                own_column_name(column).unwrap_or(column)
            ));
        }
    }
    if let Some(sort) = &table.sort
        && !knows(sort)
    {
        return Err(format!(
            "the table has no column {} to sort by",
            own_column_name(sort).unwrap_or(sort)
        ));
    }
    table.check_inspection(knows)
}

impl InspectionTable {
    /// A new one there with every column and the sign-off row.
    pub fn at(id: u32, place: P2) -> Self {
        Self {
            id,
            table: TableSettings::at(place),
            own_columns: Vec::new(),
            sign_off: true,
            height: None,
            color: None,
            text_color: None,
        }
    }

    pub fn check(&self) -> Result<(), String> {
        check_table(&self.table, &self.own_columns)?;
        check_height(self.height)
    }

    /// The columns it shows, in order.
    pub fn shown_columns(&self) -> Vec<String> {
        shown_columns(&self.table, &self.own_columns)
    }

    /// Its own columns' names given anew: a new one is shown after the
    /// others, one left out goes from the table with its format (its cells'
    /// texts stay with their items, and come back with the column).
    pub fn set_own_columns(&mut self, names: &[String]) {
        let names: Vec<String> = names.iter().map(|n| n.trim().to_owned()).collect();
        let before = std::mem::replace(&mut self.own_columns, names);
        let table = &mut self.table;
        let gone: Vec<String> = before
            .iter()
            .filter(|n| !self.own_columns.contains(n))
            .map(|n| own_column(n))
            .collect();
        table.column_formats.retain(|c, _| !gone.contains(c));
        if table.sort.as_ref().is_some_and(|c| gone.contains(c)) {
            table.sort = None;
        }
        // No columns chosen: all of them are shown, whichever they are.
        if !table.columns.is_empty() {
            table.columns.retain(|c| !gone.contains(c));
            for name in self.own_columns.iter().filter(|n| !before.contains(n)) {
                table.columns.push(own_column(name));
            }
        }
    }
}

/// The inspection items on one sheet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetInspection {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub balloons: Vec<InspectionBalloon>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fiducials: Vec<Fiducial>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<InspectionTable>,
}

impl SheetInspection {
    pub fn is_empty(&self) -> bool {
        self.balloons.is_empty() && self.fiducials.is_empty() && self.tables.is_empty()
    }

    /// The ids of its balloons, fiducials and tables.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.balloons
            .iter()
            .map(|b| b.id)
            .chain(self.fiducials.iter().map(|f| f.id))
            .chain(self.tables.iter().map(|t| t.id))
    }

    /// Why it cannot be kept, if it cannot. A balloon whose annotation is
    /// gone is kept, broken.
    pub fn check(&self) -> Result<(), String> {
        for b in &self.balloons {
            b.check()
                .map_err(|e| format!("inspection balloon {}: {e}", b.id))?;
        }
        for f in &self.fiducials {
            f.check().map_err(|e| format!("fiducial {}: {e}", f.id))?;
        }
        for t in &self.tables {
            t.check()
                .map_err(|e| format!("inspection table {}: {e}", t.id))?;
        }
        Ok(())
    }
}

/// What an inspection item's annotation id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectionKind {
    Balloon,
    Fiducial,
    Table,
}

impl InspectionKind {
    /// Its `type` in the `drawing` query.
    pub fn key(self) -> &'static str {
        match self {
            Self::Balloon => "inspection_balloon",
            Self::Fiducial => "fiducial",
            Self::Table => "inspection_table",
        }
    }

    /// Its name in an undo step.
    pub fn words(self) -> &'static str {
        match self {
            Self::Balloon => "inspection balloon",
            Self::Fiducial => "fiducial",
            Self::Table => "inspection table",
        }
    }
}

/// What Renumber Inspection Balloons did ([`Drawing::renumber_inspection`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renumbered {
    /// How many balloons took another number.
    pub renumbered: usize,
    /// The balloons taken away, and the fiducials that went with them:
    /// their annotations were deleted.
    pub removed: Vec<u32>,
}

impl Drawing {
    /// Its inspection balloons in the order of their items, each with the
    /// index of its sheet.
    pub fn inspection_balloons(&self) -> Vec<(usize, &InspectionBalloon)> {
        let mut out: Vec<(usize, &InspectionBalloon)> = self
            .sheets
            .iter()
            .enumerate()
            .flat_map(|(i, s)| s.inspection.balloons.iter().map(move |b| (i, b)))
            .collect();
        out.sort_by_key(|(_, b)| (b.item, b.id));
        out
    }

    /// The number the next inspection balloon takes: after the largest.
    pub fn next_inspection_item(&self) -> u32 {
        self.sheets
            .iter()
            .flat_map(|s| &s.inspection.balloons)
            .map(|b| b.item)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// The sheet and the kind of the inspection balloon, fiducial or
    /// inspection table of this id.
    pub fn find_inspection(&self, id: u32) -> Option<(usize, InspectionKind)> {
        self.sheets.iter().enumerate().find_map(|(i, s)| {
            let own = &s.inspection;
            if own.balloons.iter().any(|b| b.id == id) {
                Some((i, InspectionKind::Balloon))
            } else if own.fiducials.iter().any(|f| f.id == id) {
                Some((i, InspectionKind::Fiducial))
            } else if own.tables.iter().any(|t| t.id == id) {
                Some((i, InspectionKind::Table))
            } else {
                None
            }
        })
    }

    /// The balloon of the item of this number, if there is one.
    pub fn inspection_item(&self, item: u32) -> Option<&InspectionBalloon> {
        self.sheets
            .iter()
            .flat_map(|s| &s.inspection.balloons)
            .find(|b| b.item == item)
    }

    /// Whether the annotation a balloon numbers was deleted: it is no
    /// longer on the balloon's sheet.
    pub fn inspection_lost(&self, sheet: usize, balloon: &InspectionBalloon) -> bool {
        self.find_annotation(balloon.of)
            .is_none_or(|(on, _)| on != sheet)
    }

    /// Takes away the fiducials of items that are gone and of views that
    /// are gone from their sheets: a view's fiducials go with it as its
    /// annotations do. The ids of those taken away.
    pub fn drop_lost_fiducials(&mut self) -> Vec<u32> {
        // Nothing to look for in a drawing without fiducials: its sheets
        // stay shared.
        if self
            .sheets
            .iter()
            .all(|s| s.inspection.fiducials.is_empty())
        {
            return Vec::new();
        }
        let items: BTreeSet<u32> = self
            .sheets
            .iter()
            .flat_map(|s| &s.inspection.balloons)
            .map(|b| b.id)
            .collect();
        let mut gone = Vec::new();
        for i in 0..self.sheets.len() {
            let sheet = &self.sheets[i];
            let lost: Vec<u32> = sheet
                .inspection
                .fiducials
                .iter()
                .filter(|f| {
                    !items.contains(&f.balloon) || f.view.is_some_and(|v| sheet.view(v).is_none())
                })
                .map(|f| f.id)
                .collect();
            if lost.is_empty() {
                continue;
            }
            self.sheets[i]
                .inspection
                .fiducials
                .retain(|f| !lost.contains(&f.id));
            gone.extend(lost);
        }
        gone
    }

    /// Numbers its inspection balloons again from 1 without gaps, in the
    /// order of their numbers now. A balloon whose annotation was deleted
    /// is taken away first, with its row and its fiducials: its number is
    /// the gap that closes. One whose annotation is only broken stays.
    pub fn renumber_inspection(&mut self) -> Renumbered {
        let mut out = Renumbered::default();
        let mut lost: Vec<u32> = Vec::new();
        let mut kept: Vec<(usize, u32, u32)> = Vec::new();
        for (i, b) in self.inspection_balloons() {
            if self.inspection_lost(i, b) {
                lost.push(b.id);
            } else {
                kept.push((i, b.id, b.item));
            }
        }
        if !lost.is_empty() {
            for i in 0..self.sheets.len() {
                let has = |b: &InspectionBalloon| lost.contains(&b.id);
                if self.sheets[i].inspection.balloons.iter().any(has) {
                    self.sheets[i].inspection.balloons.retain(|b| !has(b));
                }
            }
            out.removed = lost;
            out.removed.extend(self.drop_lost_fiducials());
        }
        for (number, (sheet, id, item)) in (1..).zip(kept) {
            if number == item {
                continue;
            }
            if let Some(b) = self.sheets[sheet]
                .inspection
                .balloons
                .iter_mut()
                .find(|b| b.id == id)
            {
                b.item = number;
                out.renumbered += 1;
            }
        }
        out
    }

    /// Why its inspection items cannot be kept together, if they cannot:
    /// each number is one item's.
    pub(crate) fn check_inspection(&self) -> Result<(), String> {
        let mut items = BTreeSet::new();
        for b in self.sheets.iter().flat_map(|s| &s.inspection.balloons) {
            if !items.insert(b.item) {
                return Err(format!("inspection item {} is there twice", b.item));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::annotate_def::SheetNote;
    use super::super::def::{DrawingSheet, DrawingUid};
    use super::*;

    fn balloon(id: u32, item: u32, of: u32) -> InspectionBalloon {
        InspectionBalloon {
            id,
            item,
            of,
            offset: [0.0, 8.0],
            cells: BTreeMap::new(),
            height: None,
            color: None,
            text_color: None,
        }
    }

    /// Two sheets: notes 1 and 2 on the first, 3 on the second, items 1 to
    /// 3 on them and a fiducial of item 2 on the second sheet.
    fn drawing() -> Drawing {
        let mut first = DrawingSheet::new("Sheet1");
        first.notes.push(SheetNote::text(1, "A", [10.0, 10.0]));
        first.notes.push(SheetNote::text(2, "B", [10.0, 20.0]));
        first.inspection.balloons = vec![balloon(4, 1, 1), balloon(5, 2, 2)];
        let mut second = DrawingSheet::new("Sheet2");
        second.notes.push(SheetNote::text(3, "C", [10.0, 10.0]));
        second.inspection.balloons = vec![balloon(6, 3, 3)];
        second.inspection.fiducials = vec![Fiducial {
            id: 7,
            balloon: 5,
            view: None,
            at: [50.0, 50.0],
            height: None,
            color: None,
            text_color: None,
        }];
        let mut drawing: Drawing = serde_json::from_value(serde_json::json!({
            "uid": DrawingUid(1), "name": "Drawing1",
            "sheets": [{"name": "Sheet1"}, {"name": "Sheet2"}]
        }))
        .unwrap();
        drawing.sheets = vec![first.into(), second.into()];
        drawing
    }

    #[test]
    fn a_deleted_annotation_leaves_its_balloon_until_the_items_are_renumbered() {
        let mut d = drawing();
        d.check().unwrap();
        assert_eq!(d.next_inspection_item(), 4);
        assert_eq!(d.next_annotation_id(), 8);
        assert_eq!(d.renumber_inspection(), Renumbered::default());
        d.sheets[0].notes.retain(|n| n.id != 2);
        assert!(d.inspection_lost(0, &balloon(5, 2, 2)));
        assert!(!d.inspection_lost(0, &balloon(4, 1, 1)));
        // On another sheet than its annotation it is lost too.
        assert!(d.inspection_lost(1, &balloon(4, 1, 1)));
        let done = d.renumber_inspection();
        assert_eq!(done.removed, [5, 7]);
        assert_eq!(done.renumbered, 1);
        let items: Vec<(usize, u32, u32)> = d
            .inspection_balloons()
            .iter()
            .map(|(i, b)| (*i, b.id, b.item))
            .collect();
        assert_eq!(items, [(0, 4, 1), (1, 6, 2)]);
        assert!(d.sheets[1].inspection.fiducials.is_empty());
        d.check().unwrap();
    }

    #[test]
    fn an_item_number_is_one_balloons_and_old_files_read_the_same() {
        let mut d = drawing();
        d.sheets[1].inspection.balloons[0].item = 2;
        assert_eq!(
            d.check().unwrap_err(),
            "Drawing1: inspection item 2 is there twice"
        );
        let plain = serde_json::to_value(DrawingSheet::new("Sheet1")).unwrap();
        assert!(plain.get("inspection").is_none(), "{plain}");
        let kept = drawing();
        let written = serde_json::to_value(&kept).unwrap();
        let read: Drawing = serde_json::from_value(written).unwrap();
        assert_eq!(read, kept);
    }

    #[test]
    fn a_tables_own_columns_come_and_go_with_their_formats() {
        let mut t = InspectionTable::at(1, [10.0, 100.0]);
        assert_eq!(t.shown_columns(), INSPECTION_COLUMNS);
        t.set_own_columns(&["Notes ".to_owned()]);
        t.check().unwrap();
        assert_eq!(t.shown_columns().last().unwrap(), "own:Notes");
        assert_eq!(inspection_header("own:Notes"), "Notes");
        t.table.columns = vec!["item".to_owned(), "own:Notes".to_owned()];
        t.table.sort = Some("own:Notes".to_owned());
        t.table
            .column_formats
            .entry("own:Notes".to_owned())
            .or_default()
            .width = Some(40.0);
        t.check().unwrap();
        t.set_own_columns(&["Gauge".to_owned()]);
        assert_eq!(t.table.columns, ["item", "own:Gauge"]);
        assert!(t.table.sort.is_none() && t.table.column_formats.is_empty());
        t.check().unwrap();
        t.own_columns.push("Gauge".to_owned());
        assert!(t.check().is_err());
        t.own_columns.clear();
        assert!(t.check().is_err(), "a column no longer its own");
    }

    #[test]
    fn a_cell_is_typed_only_where_the_table_takes_a_text() {
        let mut b = balloon(1, 1, 2);
        b.type_cell("name", Some(" Shaft ")).unwrap();
        assert_eq!(b.cells["name"], "Shaft");
        b.type_cell("own:Notes", Some("x")).unwrap();
        b.type_cell("name", Some("  ")).unwrap();
        assert_eq!(b.cells.len(), 1);
        for column in ["item", "fiducial", "inspected_value", "inspector"] {
            assert!(b.type_cell(column, Some("1")).is_err(), "{column}");
        }
        b.check().unwrap();
    }
}
