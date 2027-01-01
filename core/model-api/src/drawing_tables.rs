// SPDX-License-Identifier: MIT
//! Tables on drawings' views (mitcad#707 phase 3, `mitcad_model_drawing::tables`;
//! reference/drawing-annotations.md, "Tables on drawing views"): the rows of a hole table and of
//! a parts list worked out from the model whenever a sheet is drawn, and
//! the numbers of balloons.
//!
//! A **hole table** lists the round holes of the bodies its view shows
//! that the view sees end on (`Kernel::round_holes`, with their threads,
//! as File › Export Drawing's), where the view shows them: in a detail's
//! circle, beside breaks, behind a section's plane. Its holes are tagged in
//! the view, by size (a letter per size, numbered along the view's x then
//! y) or by number, and their X and Y are measured along the view's axes
//! from its origin: a pick (a point of the model, so it follows it), the
//! view's lower left corner, or the drawing's component's origin.
//!
//! A **parts list** lists the components of the occurrences its view shows
//! right below its subject (or, with `parts`, the components with bodies
//! at any depth), each once with how many of its occurrences the view
//! shows; the bodies of the drawing's own component are rows of their own.
//! Its columns are its own (item, quantity, name, part number, description,
//! material) or any property of the components (`Key`, `Set/Key`), as the
//! `parts_list` query has them; rows are sorted by a column and numbered in
//! that order. A **balloon** picks an edge or a face of a component's body
//! on a view and shows that component's number: in a parts list of its own
//! view, else of another view of the sheet. A balloon whose component is
//! gone, or that no parts list lists, is broken.
//!
//! A parts list lists the parts to buy as the `parts_list` query does
//! (mitcad#2941): the purchased items of the designs its view shows and a
//! printable bearing's balls, each a row of its own (`Hinge pin, 98 mm`)
//! with the quantity per placement times the placements of its component
//! the view shows at any depth (the subject's own once), its part number
//! and supplier; sorted and numbered with the other rows, without a
//! balloon. Grouping identical parts, one article is one row whichever
//! components it is in.
//!
//! The components' BOM Structures act on both (mitcad#1985): a Phantom's
//! children are listed and numbered at its level; at `parts` a Purchased
//! or Inseparable component is one item, its children not listed; a
//! Reference is listed without a number, `REF` for its quantity, and gets
//! no balloon.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::annotations::present;
use super::bearings::Purchased;
use super::drawing::ThreadOf;
use super::drawing_annotations::ViewAt;
use super::drawings::Shown;
use super::prelude::*;
use mitcad_model::assembly::Assembly;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{BomStructure, Document, PartsListRow};
use mitcad_model_drawing::annotate::{AnnotationType, ViewAnnotation};
use mitcad_model_drawing::internal::hole_text;
use mitcad_model_drawing::tables::{
    CellAlign, HeaderRow, Levels, SplitSide, TAG_TEXT, TableData, TableDock, TableOrigin,
    TableSettings, TagStyle, compare_cells,
};
use mitcad_model_drawing::{DecimalSeparator, Units};

/// A table's settings as `add_drawing_annotation` and
/// `edit_drawing_annotation` take them: what is given changes; `null`
/// sets `sort` and `title` back to their defaults, and an empty `title`
/// leaves the table without one (mitcad#5427).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TableEdit {
    #[serde(default)]
    columns: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    sort: Option<Option<String>>,
    #[serde(default)]
    descending: Option<bool>,
    #[serde(default)]
    tags: Option<TagStyle>,
    #[serde(default)]
    origin: Option<TableOrigin>,
    #[serde(default)]
    levels: Option<Levels>,
    #[serde(default)]
    group_identical: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    title: Option<Option<String>>,
    /// Columns' own formatting by their keys (mitcad#4704): what is given
    /// of a column changes, `null` for a column sets all of it back.
    #[serde(default)]
    column_formats: Option<BTreeMap<String, Option<ColumnFormatEdit>>>,
    /// The body rows' least height, mm; `null`: Auto (mitcad#4704).
    #[serde(default, deserialize_with = "present")]
    row_height: Option<Option<f64>>,
    /// Where its header row lies (mitcad#5247): `top` or `bottom`; the
    /// edit keeps the grid's lower left corner where it is.
    #[serde(default)]
    header_row: Option<HeaderRow>,
    /// How its headers are lettered (mitcad#5247): what is given changes.
    #[serde(default)]
    header_style: Option<HeaderStyleEdit>,
    /// After how many body rows it continues in a new block (mitcad#5522);
    /// `null`: not split.
    #[serde(default, deserialize_with = "present")]
    split_rows: Option<Option<u32>>,
    /// Whether each block has the header row (mitcad#5522).
    #[serde(default)]
    repeat_header: Option<bool>,
    /// The side the next block goes (mitcad#5522): `left` or `right`.
    #[serde(default)]
    split_side: Option<SplitSide>,
    /// The gap between the blocks, mm on the paper (mitcad#5522); `null`:
    /// none.
    #[serde(default, deserialize_with = "present")]
    split_gap: Option<Option<f64>>,
    /// The outline and its corner or side it is docked to (mitcad#5473);
    /// `null`: free, where the sheet draws it now.
    #[serde(default, deserialize_with = "present")]
    dock: Option<Option<TableDock>>,
}

/// A table's header style as `table.header_style` takes it (mitcad#5247):
/// what is given changes.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeaderStyleEdit {
    #[serde(default)]
    bold: Option<bool>,
    #[serde(default)]
    italic: Option<bool>,
    #[serde(default)]
    underline: Option<bool>,
}

/// A column's formatting as `table.column_formats` takes it (mitcad#4704):
/// what is given changes; `null` sets `width` and `header` back to Auto
/// and the column's own.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnFormatEdit {
    #[serde(default, deserialize_with = "present")]
    width: Option<Option<f64>>,
    #[serde(default)]
    align: Option<CellAlign>,
    #[serde(default, deserialize_with = "present")]
    header: Option<Option<String>>,
}

impl TableEdit {
    /// Whether it changes a column's width or the row height: those the
    /// table's text height must fit (mitcad#4704, `tables::check_fit`).
    pub(super) fn sizes(&self) -> bool {
        self.row_height.is_some()
            || self.column_formats.as_ref().is_some_and(|f| {
                f.values()
                    .any(|e| e.as_ref().is_some_and(|e| e.width.is_some()))
            })
    }

    /// The side it puts the header row on, if it gives one (mitcad#5247).
    pub(super) fn header_row(&self) -> Option<HeaderRow> {
        self.header_row
    }

    /// Whether it docks the table or sets it free (mitcad#5473).
    pub(super) fn sets_dock(&self) -> bool {
        self.dock.is_some()
    }

    /// Whether it gives the dock and nothing else (mitcad#5473: a drag
    /// dropped on a snap of the frame or the title block, still a move).
    pub(super) fn only_docks(&self) -> bool {
        self.sets_dock()
            && self.columns.is_none()
            && self.sort.is_none()
            && self.descending.is_none()
            && self.tags.is_none()
            && self.origin.is_none()
            && self.levels.is_none()
            && self.group_identical.is_none()
            && self.title.is_none()
            && self.column_formats.is_none()
            && self.row_height.is_none()
            && self.header_row.is_none()
            && self.header_style.is_none()
            && self.split_rows.is_none()
            && self.repeat_header.is_none()
            && self.split_side.is_none()
            && self.split_gap.is_none()
    }

    /// The edit that gives a table (now `current`) the settings of a
    /// template's format (mitcad#5676, Apply Template Format): every one
    /// of them, a column format the format lacks cleared; its dock only
    /// when the format is docked (a free table keeps its place).
    pub(super) fn whole(format: &TableSettings, current: &TableSettings) -> Self {
        let mut column_formats: BTreeMap<String, Option<ColumnFormatEdit>> = current
            .column_formats
            .keys()
            .map(|column| (column.clone(), None))
            .collect();
        for (column, own) in &format.column_formats {
            column_formats.insert(
                column.clone(),
                Some(ColumnFormatEdit {
                    width: Some(own.width),
                    align: Some(own.align),
                    header: Some(own.header.clone()),
                }),
            );
        }
        Self {
            columns: Some(format.columns.clone()),
            sort: Some(format.sort.clone()),
            descending: Some(format.descending),
            tags: Some(format.tags),
            origin: Some(format.origin),
            levels: Some(format.levels),
            group_identical: Some(format.group_identical),
            title: Some(format.title.clone()),
            column_formats: Some(column_formats),
            row_height: Some(format.row_height),
            header_row: Some(format.header_row),
            header_style: Some(HeaderStyleEdit {
                bold: Some(format.header_style.bold),
                italic: Some(format.header_style.italic),
                underline: Some(format.header_style.underline),
            }),
            split_rows: Some(format.split_rows),
            repeat_header: Some(format.repeat_header),
            split_side: Some(format.split_side),
            split_gap: Some(Some(format.split_gap)),
            dock: format.dock.map(Some),
        }
    }

    /// The settings changed as it says.
    pub(super) fn apply(&self, table: &mut TableSettings) {
        if let Some(columns) = &self.columns {
            table.columns = columns.iter().map(|c| c.trim().to_owned()).collect();
        }
        if let Some(sort) = &self.sort {
            table.sort = sort
                .as_ref()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
        }
        if let Some(descending) = self.descending {
            table.descending = descending;
        }
        if let Some(tags) = self.tags {
            table.tags = tags;
        }
        if let Some(origin) = self.origin {
            table.origin = origin;
        }
        if let Some(group_identical) = self.group_identical {
            table.group_identical = group_identical;
        }
        if let Some(levels) = self.levels {
            table.levels = levels;
        }
        // `null`: its type's own title; a blank one (mitcad#5427): no title.
        if let Some(title) = &self.title {
            table.title = title.as_ref().map(|t| t.trim().to_owned());
        }
        if let Some(formats) = &self.column_formats {
            for (column, edit) in formats {
                let column = column.trim().to_owned();
                let Some(edit) = edit else {
                    table.column_formats.remove(&column);
                    continue;
                };
                let format = table.column_formats.entry(column.clone()).or_default();
                if let Some(width) = edit.width {
                    format.width = width;
                }
                if let Some(align) = edit.align {
                    format.align = align;
                }
                if let Some(header) = &edit.header {
                    // As typed, its case and accents kept; empty: the
                    // column's own.
                    format.header = header
                        .as_ref()
                        .map(|h| h.trim().to_owned())
                        .filter(|h| !h.is_empty());
                }
                if format.is_unset() {
                    table.column_formats.remove(&column);
                }
            }
        }
        if let Some(height) = self.row_height {
            table.row_height = height;
        }
        if let Some(side) = self.header_row {
            table.header_row = side;
        }
        if let Some(style) = &self.header_style {
            let own = &mut table.header_style;
            own.bold = style.bold.unwrap_or(own.bold);
            own.italic = style.italic.unwrap_or(own.italic);
            own.underline = style.underline.unwrap_or(own.underline);
        }
        // Its blocks side by side (mitcad#5522).
        if let Some(rows) = self.split_rows {
            table.split_rows = rows;
        }
        if let Some(repeat) = self.repeat_header {
            table.repeat_header = repeat;
        }
        if let Some(side) = self.split_side {
            table.split_side = side;
        }
        if let Some(gap) = self.split_gap {
            table.split_gap = gap.unwrap_or(0.0);
        }
        // Its dock (mitcad#5473).
        if let Some(dock) = self.dock {
            table.dock = dock;
        }
    }
}

/// A Reference's quantity cell in a parts list: it counts for none
/// (mitcad#1985).
const REFERENCE_QUANTITY: &str = "REF";

/// What a row of a parts list stands for: a component, a body of the
/// drawing's own component, or a part to buy (mitcad#2941: a purchased
/// item of a design, a printable bearing's balls), by its place in the
/// list's purchased parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RowKey {
    Component(ComponentUid),
    Body(BodyUid),
    Purchased(usize),
}

/// A parts list worked out: its view, its levels, each row's key with its
/// number, its table, and its rows in words (`1 Plate x2; 2 Pin x4`).
pub(super) struct PartsList {
    pub(super) view: u32,
    pub(super) levels: Levels,
    /// How many occurrences below the drawing's component its view's
    /// subject lies.
    pub(super) depth: usize,
    /// The components' BOM Structures it was worked out with (mitcad#1985).
    pub(super) structures: Structures,
    pub(super) items: Vec<(RowKey, Vec<OccurrenceUid>, u32)>,
    /// Its References' rows: listed without a number (mitcad#1985).
    pub(super) references: Vec<RowKey>,
    pub(super) data: TableData,
    pub(super) label: String,
}

/// Each component's BOM Structure (mitcad#1985); Normal when left out.
pub(super) type Structures = BTreeMap<ComponentUid, BomStructure>;

impl PartsList {
    /// The row a pick's body is in, in this list ([`row_of`]).
    pub(super) fn row_of(
        &self,
        assembly: &Assembly,
        body: BodyUid,
        path: &[OccurrenceUid],
    ) -> Option<(RowKey, Vec<OccurrenceUid>)> {
        row_of(
            assembly,
            &self.structures,
            body,
            path,
            self.levels,
            self.depth,
        )
    }

    /// The number of the row this key has at this placement (as
    /// [`row_of`] gives them), if it has one.
    pub(super) fn item(&self, key: RowKey, placement: &[OccurrenceUid]) -> Option<u32> {
        if let Some((_, _, number)) = self
            .items
            .iter()
            .find(|(k, p, _)| *k == key && p == placement)
        {
            return Some(*number);
        }
        // Another view can show a different placement of the same part.
        // Preserve that legacy lookup only when its row is unambiguous.
        let mut numbers = self
            .items
            .iter()
            .filter(|(k, _, _)| *k == key)
            .map(|(_, _, n)| *n);
        let first = numbers.next()?;
        numbers.all(|n| n == first).then_some(first)
    }
}

/// The row a pick's body is in, in a parts list of these levels whose
/// view's subject lies `depth` occurrences below the drawing's component
/// (`path` starts there), with the placement it counts (the path to the
/// row's occurrence; none for a body): the component of the occurrence
/// right below the subject (`top`), or of the body's own occurrence
/// (`parts`); the body itself when no occurrence below the subject places
/// it. The BOM Structures act on it (mitcad#1985): at `top` a Phantom
/// gives way to its child on the path (its children are listed at its
/// level); at `parts` the first Purchased, Inseparable or Reference on the
/// path below the subject is the row, as one item.
pub(super) fn row_of(
    assembly: &Assembly,
    structures: &Structures,
    body: BodyUid,
    path: &[OccurrenceUid],
    levels: Levels,
    depth: usize,
) -> Option<(RowKey, Vec<OccurrenceUid>)> {
    if path.len() <= depth {
        return Some((RowKey::Body(body), Vec::new()));
    }
    let component_at = |i: usize| assembly.occurrence(path[i]).map(|o| o.component);
    let structure = |c: ComponentUid| structures.get(&c).copied().unwrap_or_default();
    let at = match levels {
        Levels::Top => {
            let mut i = depth;
            while i + 1 < path.len() && structure(component_at(i)?) == BomStructure::Phantom {
                i += 1;
            }
            i
        }
        Levels::Parts => {
            let mut found = path.len() - 1;
            for i in depth..path.len() {
                if matches!(
                    structure(component_at(i)?),
                    BomStructure::Purchased | BomStructure::Inseparable | BomStructure::Reference
                ) {
                    found = i;
                    break;
                }
            }
            found
        }
    };
    let component = component_at(at)?;
    Some((RowKey::Component(component), path[..=at].to_vec()))
}

/// A table's own title, which it shows while its title is left out
/// (mitcad#5427: the panel's Title field shows it then): a hole table's
/// and a bend table's in the drawing's unit, a parts list's.
pub(super) fn own_title(kind: AnnotationType, units: Units) -> String {
    match kind {
        AnnotationType::HoleTable => format!("HOLES ({})", units.symbol),
        AnnotationType::BendTable => format!("BENDS ({})", units.symbol),
        _ => "BILL OF MATERIALS".to_owned(),
    }
}

/// The rows of a table sorted by a column (its index in `columns`, if the
/// table shows it) and in which way.
pub(super) fn sorted<T>(rows: &mut [(T, Vec<String>)], at: Option<usize>, descending: bool) {
    if let Some(at) = at {
        rows.sort_by(|a, b| {
            let order = compare_cells(&a.1[at], &b.1[at]);
            if descending { order.reverse() } else { order }
        });
    } else if descending {
        rows.reverse();
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DrawingTablesOps<K: Kernel> {
    /// A hole table on its view worked out: its rows, its holes' tags on
    /// the view and its origin.
    fn hole_table(
        &self,
        annotation: &ViewAnnotation,
        origin_at: Option<[f64; 2]>,
        view: &ViewAt<'_>,
        units: Units,
        threads: &[ThreadOf],
    ) -> Result<(TableData, Vec<String>), String>;

    /// The bodies a view shows something of: on a section, a detail or a
    /// broken view, those whose own projection keeps a line behind the
    /// plane, in the circle or beside the breaks (mitcad#718: a parts list
    /// counted what the section took away); all its bodies on other views.
    /// A body whose projection fails counts as seen. Each body's answer is
    /// kept on its own (`body_in_view`, mitcad#722).
    fn bodies_seen(&self, view: &ViewAt<'_>) -> Vec<Shown>;

    /// A parts list of its view (`view_id`) worked out: its rows sorted
    /// and numbered, each row's key with its number.
    fn parts_list_of(
        &self,
        annotation: &ViewAnnotation,
        view_id: u32,
        view: &ViewAt<'_>,
    ) -> Result<PartsList, String>;
}

impl<K: Kernel> DrawingTablesOps<K> for Document<K> {
    fn hole_table(
        &self,
        annotation: &ViewAnnotation,
        origin_at: Option<[f64; 2]>,
        view: &ViewAt<'_>,
        units: Units,
        threads: &[ThreadOf],
    ) -> Result<(TableData, Vec<String>), String> {
        let settings = annotation
            .table
            .as_ref()
            .ok_or_else(|| "a hole table needs its settings".to_owned())?;
        let spec = &view.placed.spec;
        let map = &view.placed.map;
        let eye = spec.toward_eye;
        let mut warnings = Vec::new();
        // The holes the view sees end on, where it shows them: each with its
        // place in the view and its words.
        struct Seen {
            at: [f64; 2],
            radius: f64,
            size: String,
            depth: String,
            thread: String,
        }
        let mut holes: Vec<Seen> = Vec::new();
        for s in &view.shown {
            for h in self.shown_holes(s, threads, &mut warnings) {
                let hole = &h.hole;
                let far = mitcad_vec3::add_scaled(hole.opening, hole.direction, hole.depth);
                // Where the view draws it: turned with the leg of an angled
                // section that shows it (mitcad#6999).
                let Some(turn) = view.turn_of_hole(self, s, hole.opening, far) else {
                    continue;
                };
                let along = mitcad_vec3::dot(turn.apply_vector(hole.direction), eye);
                if along.abs() < 1.0 - 1e-6 || !(hole.through || along < 0.0) {
                    continue;
                }
                let at = spec.project(turn.apply_point(hole.opening));
                if !view.sees(at) {
                    continue;
                }
                if holes
                    .iter()
                    .any(|o| (o.at[0] - at[0]).abs() < 1e-6 && (o.at[1] - at[1]).abs() < 1e-6)
                {
                    continue;
                }
                let text = hole_text(&h, units);
                holes.push(Seen {
                    at,
                    radius: hole.diameter / 2.0,
                    size: match &text.extra {
                        Some(extra) => format!("{} {extra}", text.size),
                        None => text.size,
                    },
                    depth: text.depth,
                    thread: text.thread.unwrap_or_else(|| "-".to_owned()),
                });
            }
        }
        // Tagged along the view's x, then its y.
        // Their x on a grid of 1e-6 mm, so that holes in one column count
        // as one x and the order stays a total one.
        holes.sort_by(|a, b| {
            let column = |p: f64| (p / 1e-6).round();
            column(a.at[0])
                .total_cmp(&column(b.at[0]))
                .then(a.at[1].total_cmp(&b.at[1]))
        });
        let mut sizes: Vec<(String, u32)> = Vec::new();
        let mut tags: Vec<String> = Vec::new();
        for (i, h) in holes.iter().enumerate() {
            tags.push(match settings.tags {
                TagStyle::Numbers => (i + 1).to_string(),
                TagStyle::BySize => {
                    let key = format!("{}|{}|{}", h.size, h.depth, h.thread);
                    let k = match sizes.iter().position(|(s, _)| *s == key) {
                        Some(k) => k,
                        None => {
                            sizes.push((key, 0));
                            sizes.len() - 1
                        }
                    };
                    sizes[k].1 += 1;
                    format!("{}{}", size_letters(k), sizes[k].1)
                }
            });
        }
        let origin = match (origin_at, settings.origin) {
            (Some(at), _) => at,
            (None, TableOrigin::Model) => [0.0, 0.0],
            (None, TableOrigin::Corner) => view.placed.bounds.min,
        };
        let mut columns = settings.shown_columns(true);
        let shown = columns.len();
        // Sorted by a column it does not show too: its cells, left off
        // (mitcad#718, as a parts list does).
        let sort = settings.sort_column(true);
        if !columns.contains(&sort) {
            columns.push(sort.clone());
        }
        let mut rows: Vec<(usize, Vec<String>)> = holes
            .iter()
            .zip(&tags)
            .enumerate()
            .map(|(i, (h, tag))| {
                let cells = columns
                    .iter()
                    .map(|c| match c.as_str() {
                        "tag" => tag.clone(),
                        "x" => units.length(h.at[0] - origin[0]),
                        "y" => units.length(h.at[1] - origin[1]),
                        "size" => h.size.clone(),
                        "depth" => h.depth.clone(),
                        _ => h.thread.clone(),
                    })
                    .collect();
                (i, cells)
            })
            .collect();
        sorted(
            &mut rows,
            columns.iter().position(|c| *c == sort),
            settings.descending,
        );
        columns.truncate(shown);
        for (_, cells) in &mut rows {
            cells.truncate(shown);
        }
        let scale = map.scale;
        let data = TableData {
            title: settings
                .title
                .clone()
                .unwrap_or_else(|| own_title(AnnotationType::HoleTable, units)),
            rows: rows.into_iter().map(|(_, cells)| cells).collect(),
            // Below right of each hole, as the export tags them.
            tags: holes
                .iter()
                .zip(&tags)
                .map(|(h, tag)| {
                    let p = map.at(h.at);
                    let r = h.radius * scale * std::f64::consts::FRAC_1_SQRT_2;
                    ([p[0] + r + 0.5, p[1] - r - 0.5 - TAG_TEXT], tag.clone())
                })
                .collect(),
            origin: Some(map.at(origin)),
            ..TableData::default()
        }
        // Its columns' own widths, alignment and headers (mitcad#4704).
        .formatted(Some(settings), &columns);
        Ok((data, warnings))
    }

    fn bodies_seen(&self, view: &ViewAt<'_>) -> Vec<Shown> {
        let placed = view.placed;
        let partial =
            placed.spec.section.is_some() || view.circle.is_some() || !placed.map.breaks.is_empty();
        // With what the view alone hides (mitcad#6258): it hides the lines,
        // not the parts.
        let listed: Vec<Shown> = if view.listed.is_empty() {
            view.shown.clone()
        } else {
            view.listed.iter().map(|l| l.shown.clone()).collect()
        };
        if !partial {
            return listed;
        }
        listed
            .into_iter()
            .filter(|s| match self.body_in_view(view, s) {
                Ok(own) => own.seen,
                Err(_) => true,
            })
            .collect()
    }

    fn parts_list_of(
        &self,
        annotation: &ViewAnnotation,
        view_id: u32,
        view: &ViewAt<'_>,
    ) -> Result<PartsList, String> {
        let settings = annotation
            .table
            .as_ref()
            .ok_or_else(|| "a parts list needs its settings".to_owned())?;
        let assembly = self.assembly();
        // Each row's key with the placements counted (an occurrence's path
        // once, however many bodies it has).
        // Below the view's subject: an occurrence's view lists what is in
        // it, not the occurrence itself.
        let depth = view.subject_depth;
        // The BOM Structures act on its rows (mitcad#1985).
        let structures = self.bom_structures();
        let structure = |key: &RowKey| match key {
            RowKey::Component(c) => structures.get(c).copied().unwrap_or_default(),
            RowKey::Body(_) => BomStructure::Normal,
            RowKey::Purchased(_) => BomStructure::Purchased,
        };
        let mut keys: Vec<(RowKey, Vec<Vec<OccurrenceUid>>)> = Vec::new();
        // (A wing that only shows where its structure is is no part,
        // mitcad#7196.)
        let seen = self.bodies_seen(view);
        for s in seen.iter().filter(|s| !self.is_reference_body(s.body)) {
            let Some((key, placement)) = row_of(
                assembly,
                &structures,
                s.body,
                &s.path,
                settings.levels,
                depth,
            ) else {
                continue;
            };
            match keys.iter_mut().find(|(k, _)| *k == key) {
                Some((_, placements)) => {
                    if !placements.contains(&placement) {
                        placements.push(placement);
                    }
                }
                None => keys.push((key, vec![placement])),
            }
        }
        let list: Vec<PartsListRow> = self.parts_list();
        // Equal library parts count as one, however they were inserted
        // (mitcad#7319), with modeled threads or without (mitcad#6716).
        let same = self.counted_as(&list);
        let counted = |key: &RowKey| match key {
            RowKey::Component(c) => RowKey::Component(same.get(c).copied().unwrap_or(*c)),
            other => *other,
        };
        // Measured equal, a changed library part is not the standard one
        // (mitcad#8163).
        let modified = |key: &RowKey| match key {
            RowKey::Component(c) => list
                .iter()
                .find(|row| row.component == *c)
                .and_then(|row| row.modified.as_ref()),
            RowKey::Body(_) | RowKey::Purchased(_) => None,
        };
        // Every grouped source key keeps the same item number, including
        // balloons attached to a component other than the representative.
        type Group = (
            RowKey,
            Vec<(RowKey, Vec<OccurrenceUid>)>,
            usize,
            Option<mitcad_model::PartSignature>,
            Vec<String>,
        );
        let mut groups: Vec<Group> = Vec::new();
        for (key, placements) in &keys {
            let bodies = match key {
                RowKey::Body(body) => vec![*body],
                RowKey::Component(component) => self.physical_component_bodies(*component),
                RowKey::Purchased(_) => Vec::new(),
            };
            // A row of a whole component with what it holds: at `top`, and
            // a Purchased, Inseparable or Reference one at `parts`
            // (mitcad#1985).
            let whole = match key {
                RowKey::Component(component) => {
                    settings.levels == Levels::Top
                        || (matches!(
                            structure(key),
                            BomStructure::Purchased
                                | BomStructure::Inseparable
                                | BomStructure::Reference
                        ) && self.assembly().children(*component).next().is_some())
                }
                RowKey::Body(_) | RowKey::Purchased(_) => false,
            };
            for placement in placements {
                let mut signature = if !settings.group_identical {
                    None
                } else if let (RowKey::Component(component), true) = (counted(key), whole) {
                    self.component_part_signature(component, view.component, placement)
                } else if let RowKey::Component(component) = counted(key) {
                    self.part_signature(&self.physical_component_bodies(component))
                } else {
                    self.part_signature(&bodies)
                };
                let mut materials = if let (RowKey::Component(component), true) = (key, whole) {
                    if let Some(signature) = &signature {
                        signature.materials.clone()
                    } else {
                        self.component_part_materials(*component, view.component, placement)
                            .unwrap_or_default()
                    }
                } else {
                    bodies
                        .iter()
                        .map(|body| {
                            let path = if matches!(key, RowKey::Body(_)) {
                                seen.iter()
                                    .find(|s| s.body == *body)
                                    .map(|s| s.path.as_slice())
                                    .unwrap_or(placement)
                            } else {
                                placement
                            };
                            self.body_material_under(*body, view.component, path)
                                .0
                                .id
                                .clone()
                        })
                        .collect()
                };
                materials.sort();
                materials.dedup();
                if let Some(signature) = &mut signature {
                    signature.materials = materials.clone();
                }
                let group = if settings.group_identical {
                    match signature.as_ref() {
                        // A row groups with rows of its own BOM Structure
                        // only, a Reference with References (mitcad#2215).
                        Some(s) => groups.iter_mut().find(|g| {
                            structure(&g.0) == structure(key)
                                && g.3.as_ref().is_some_and(|other| other.matches(s))
                                && mitcad_model::same_modification(modified(&g.0), modified(key))
                        }),
                        // Not measured: its own row still counts each of its
                        // placements, merged with no other (mitcad#1315) but
                        // an equal library part's.
                        None => groups.iter_mut().find(|g| {
                            g.3.is_none()
                                && (g.0 == *key
                                    || (counted(&g.0) == counted(key) && g.4 == materials))
                        }),
                    }
                } else {
                    groups.iter_mut().find(|g| {
                        g.0 == *key || (counted(&g.0) == counted(key) && g.4 == materials)
                    })
                };
                if let Some(group) = group {
                    group.1.push((*key, placement.clone()));
                    group.2 += 1;
                    group.4.extend(materials);
                    group.4.sort();
                    group.4.dedup();
                } else {
                    groups.push((
                        *key,
                        vec![(*key, placement.clone())],
                        1,
                        signature,
                        materials,
                    ));
                }
            }
        }
        // The parts to buy of what the view shows (mitcad#2941), as the
        // parts list has them: each of its component's placements the
        // view shows times the quantity per placement; the subject's own
        // once. Grouping identical parts, one row per article.
        let purchased =
            self.shown_purchased(&seen, view.component, depth, settings.group_identical);
        for (index, (_, quantity)) in purchased.iter().enumerate() {
            groups.push((
                RowKey::Purchased(index),
                Vec::new(),
                *quantity,
                None,
                Vec::new(),
            ));
        }
        let cell = |key: RowKey, column: &str, quantity: usize| match key {
            RowKey::Purchased(index) => purchased
                .get(index)
                .map(|(part, _)| purchased_cell(part, column, quantity))
                .unwrap_or_default(),
            _ => self.parts_cell(key, column, quantity, &list, view.separator),
        };
        let mut columns = settings.shown_columns(false);
        let shown = columns.len();
        // Sorted by a column it does not show too: its cells, left off.
        // The items are numbered in the order of the rows, so sorted by
        // item the rows are numbered by name and `descending` lists them
        // from the last number up (mitcad#718: it did nothing).
        let by_item = settings.sort_column(false) == "item";
        let sort = if by_item {
            "name".to_owned()
        } else {
            settings.sort_column(false)
        };
        if !columns.contains(&sort) {
            columns.push(sort.clone());
        }
        let mut rows: Vec<(usize, Vec<String>)> = groups
            .iter()
            .enumerate()
            .map(|(index, (key, _, quantity, _, materials))| {
                let cells = columns
                    .iter()
                    .map(|c| {
                        // A Reference counts for no quantity (mitcad#1985).
                        if c == "quantity" && structure(key) == BomStructure::Reference {
                            return REFERENCE_QUANTITY.to_owned();
                        }
                        if super::libraries::physical_material_column(c) && !materials.is_empty() {
                            return materials
                                .iter()
                                .filter_map(|id| self.material(id))
                                .map(|m| m.name.clone())
                                .collect::<Vec<_>>()
                                .join(", ");
                        }
                        cell(*key, c, *quantity)
                    })
                    .collect();
                (index, cells)
            })
            .collect();
        sorted(
            &mut rows,
            columns.iter().position(|c| *c == sort),
            settings.descending && !by_item,
        );
        columns.truncate(shown);
        for (_, cells) in &mut rows {
            cells.truncate(shown);
        }
        // Numbered in that order; a Reference gets no number (mitcad#1985).
        let item = columns.iter().position(|c| c == "item");
        let mut items = Vec::new();
        let mut references = Vec::new();
        let mut words = Vec::new();
        let count = rows
            .iter()
            .filter(|(index, _)| structure(&groups[*index].0) != BomStructure::Reference)
            .count();
        if by_item && settings.descending {
            rows.reverse();
        }
        let mut n = 0;
        for (index, cells) in rows.iter_mut() {
            let group = &groups[*index];
            if structure(&group.0) == BomStructure::Reference {
                if let Some(i) = item {
                    cells[i] = String::new();
                }
                references.extend(group.1.iter().map(|(key, _)| *key));
                words.push(format!(
                    "{REFERENCE_QUANTITY} {}",
                    cell(group.0, "name", group.2)
                ));
                continue;
            }
            let number = if by_item && settings.descending {
                (count - n) as u32
            } else {
                n as u32 + 1
            };
            n += 1;
            if let Some(i) = item {
                cells[i] = number.to_string();
            }
            items.extend(
                group
                    .1
                    .iter()
                    .map(|(key, path)| (*key, path.clone(), number)),
            );
            let quantity = group.2;
            words.push(format!(
                "{number} {} x{quantity}",
                cell(group.0, "name", quantity)
            ));
        }
        Ok(PartsList {
            view: view_id,
            levels: settings.levels,
            depth,
            items,
            references,
            structures,
            label: if words.is_empty() {
                "no components".to_owned()
            } else {
                words.join("; ")
            },
            data: TableData {
                title: settings
                    .title
                    .clone()
                    .unwrap_or_else(|| own_title(AnnotationType::PartsList, Units::MM)),
                rows: rows.into_iter().map(|(_, cells)| cells).collect(),
                ..TableData::default()
            }
            // Its columns' own widths, alignment and headers (mitcad#4704).
            .formatted(Some(settings), &columns),
        })
    }
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait DrawingTablesLocal<K: Kernel> {
    /// A parts list's cell: its own columns, or a property of the
    /// component (none of a body's). Its numbers worked out (a mass, a
    /// material's property) with the drawing's decimal `separator`
    /// (mitcad#4118); its texts as typed.
    fn parts_cell(
        &self,
        key: RowKey,
        column: &str,
        quantity: usize,
        list: &[PartsListRow],
        separator: DecimalSeparator,
    ) -> String;

    /// A parts list's cell of a material's property (mitcad#1213: its key or
    /// name, `density`), in the design's units, temperatures in the
    /// preferred unit, with the drawing's decimal `separator`
    /// (mitcad#4118); empty for another column or a value not given.
    fn material_cell(
        &self,
        material: &mitcad_model::material::Material,
        column: &str,
        separator: DecimalSeparator,
    ) -> String;

    /// The parts to buy a parts list lists (mitcad#2941), each with its
    /// quantity: those of the components of the bodies `seen` below the
    /// subject (`depth` occurrences below the drawing's `component`), per
    /// placement the view shows, and the subject's own once when the view
    /// shows anything; one row per article and component, or per article
    /// when `grouped`. A part whose quantity comes to 0 is left out.
    fn shown_purchased(
        &self,
        seen: &[Shown],
        component: ComponentUid,
        depth: usize,
        grouped: bool,
    ) -> Vec<(Purchased, usize)>;
}

/// A parts list's cell of a part to buy (mitcad#2941): its quantity, its
/// name (`Hinge pin, 98 mm`), its part number and supplier; empty for
/// another column.
fn purchased_cell(part: &Purchased, column: &str, quantity: usize) -> String {
    match column {
        "quantity" => quantity.to_string(),
        "name" => part.name(),
        "part_number" => part.part_number.clone(),
        "supplier" | "Supplier" => part.supplier.clone(),
        "supplier_url" => part.supplier_url.clone(),
        _ => String::new(),
    }
}

impl<K: Kernel> DrawingTablesLocal<K> for Document<K> {
    fn parts_cell(
        &self,
        key: RowKey,
        column: &str,
        quantity: usize,
        list: &[PartsListRow],
        separator: DecimalSeparator,
    ) -> String {
        match key {
            RowKey::Body(body) => match column {
                "quantity" => quantity.to_string(),
                "name" => self.body_name(body),
                // A body listed on its own has its own Part number and
                // Supplier, as the bill of materials lists it (mitcad#3538).
                "part_number" => self
                    .owner_property_text(
                        mitcad_model::properties::PropertyOwner::Body(body),
                        "Part number",
                    )
                    .unwrap_or_default(),
                "supplier" | "Supplier" => self
                    .owner_property_text(
                        mitcad_model::properties::PropertyOwner::Body(body),
                        "Supplier",
                    )
                    .unwrap_or_default(),
                // None for a body without a material (mitcad#1817), never steel.
                "material" => self
                    .body_material_named(body, None)
                    .map(|m| m.name.clone())
                    .unwrap_or_default(),
                // How its component is made (mitcad#7292).
                key if mitcad_model::is_method_column(key) => self
                    .body_component(body)
                    .map(|component| self.manufacturing_method(component, None).text())
                    .unwrap_or_default(),
                // A property of its material (mitcad#1213).
                other => self
                    .body_material_named(body, None)
                    .map(|m| self.material_cell(m, other, separator))
                    .unwrap_or_default(),
            },
            RowKey::Component(component) => {
                let row = list.iter().find(|r| r.component == component);
                match (column, row) {
                    ("item", _) => String::new(),
                    ("quantity", _) => quantity.to_string(),
                    ("name", Some(row)) => row.designation.clone(),
                    ("name", None) => self.assembly().name(component),
                    ("part_number", Some(row)) => row.part_number.clone(),
                    ("description", Some(row)) => self
                        .component_property_text(component, row, "Description")
                        .unwrap_or_default(),
                    ("material", Some(row)) => self
                        .component_property_text(component, row, "Material")
                        .unwrap_or_default(),
                    // A property of the component, else of the material its
                    // bodies are made of (mitcad#1213); a mass, area or
                    // volume number with the design's decimals
                    // (mitcad#3370); a number with the drawing's decimal
                    // separator (mitcad#4118).
                    (key, Some(row)) => self
                        .component_property_text_for_list(component, row, key, separator)
                        .filter(|text| !text.is_empty())
                        .or_else(|| {
                            super::materials::component_made_of(self, component)
                                .map(|m| self.material_cell(m, key, separator))
                        })
                        .unwrap_or_default(),
                    (key, None) => super::materials::component_made_of(self, component)
                        .map(|m| self.material_cell(m, key, separator))
                        .unwrap_or_default(),
                }
            }
            // A part to buy's cells come from its part (`purchased_cell`).
            RowKey::Purchased(_) => String::new(),
        }
    }

    fn shown_purchased(
        &self,
        seen: &[Shown],
        component: ComponentUid,
        depth: usize,
        grouped: bool,
    ) -> Vec<(Purchased, usize)> {
        if seen.is_empty() {
            return Vec::new();
        }
        let assembly = self.live_assembly();
        let component_at = |o: &OccurrenceUid| assembly.occurrence(*o).map(|o| o.component);
        // The view's subject: the drawing's component, or the occurrence
        // its view shows.
        let subject = match depth {
            0 => Some(component),
            _ => seen
                .iter()
                .find_map(|s| s.path.get(depth - 1))
                .and_then(component_at),
        };
        let mut out: Vec<(Purchased, usize)> = Vec::new();
        for part in self.purchased_parts() {
            let placed = if Some(part.component) == subject {
                1
            } else if self.is_drawing_container(part.component) {
                // A Drawing Only design's container (mitcad#5815) shows no
                // body: each of its placements within what the view shows
                // counts, as the Bill of Materials counts them.
                let mut prefixes: Vec<&[OccurrenceUid]> = Vec::new();
                for s in seen {
                    if let Some(prefix) = s.path.get(..depth)
                        && !prefixes.contains(&prefix)
                    {
                        prefixes.push(prefix);
                    }
                }
                assembly
                    .paths_to(part.component)
                    .iter()
                    .filter(|p| {
                        p.len() > depth && prefixes.iter().any(|prefix| p[..depth] == **prefix)
                    })
                    .count()
            } else {
                // Each placement once, however many bodies it shows.
                let mut paths: Vec<&[OccurrenceUid]> = Vec::new();
                for s in seen {
                    for i in depth..s.path.len() {
                        if component_at(&s.path[i]) == Some(part.component) {
                            let path = &s.path[..=i];
                            if !paths.contains(&path) {
                                paths.push(path);
                            }
                        }
                    }
                }
                paths.len()
            };
            let quantity = part.quantity.saturating_mul(placed);
            if quantity == 0 {
                continue;
            }
            let same = |other: &Purchased| {
                other.same_article(&part) && (grouped || other.component == part.component)
            };
            match out.iter_mut().find(|(other, _)| same(other)) {
                Some((_, total)) => *total = total.saturating_add(quantity),
                None => out.push((part, quantity)),
            }
        }
        out
    }

    fn material_cell(
        &self,
        material: &mitcad_model::material::Material,
        column: &str,
        separator: DecimalSeparator,
    ) -> String {
        // Lengths, stresses and densities in the design's system,
        // temperatures in the preferred unit (mitcad#1213); numbers all,
        // with the drawing's decimal separator (mitcad#4118).
        let system = super::materials::MaterialsOps::material_system(self);
        let temperature = mitcad_model::material_units::preferred_temperature();
        super::materials::material_value_text(material, column, system, temperature)
            .map(|text| separator.write(&text))
            .unwrap_or_default()
    }
}

/// The letters of the `k`-th size of a hole table: A, B, …, Z, then AA, AB,
/// … (I, O and Q left out, as they read as digits).
fn size_letters(k: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRSTUVWXYZ";
    let n = LETTERS.len();
    if k < n {
        (LETTERS[k] as char).to_string()
    } else {
        let k = k - n;
        format!("{}{}", LETTERS[(k / n) % n] as char, LETTERS[k % n] as char)
    }
}
