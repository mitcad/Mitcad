// SPDX-License-Identifier: MIT
//! Sheet templates and revisions (mitcad#707 phase 4).
//!
//! A **sheet template** is data, not code: the frame's margins, the title
//! block's size, its lines and its fields, where ISO 5456-2's projection
//! symbol goes, and whether a revision table sits above the block or in the
//! frame's upper right corner. A field
//! is a cell with a small label and a text whose names in braces are filled
//! in from the design when the sheet is drawn (`{title}`, `{material}`,
//! `{mass}`, `{Set/Key}`: `model-api/src/drawing_templates.rs`), so the block follows
//! the design.
//!
//! Templates come from three places: the built-in ones (ISO, ANSI and
//! Blank, which draws neither frame nor title block: the JSON files under
//! `templates/`), the user's (`drawing-templates/` in the
//! user's library folder, beside its materials and print profiles,
//! [`mitcad_model::print_library::user_library`]) and a project's (the same
//! folder in the project's library, [`mitcad_model::print_library::project_library`]).
//! A sheet keeps a complete copy of the template it was given, so that a
//! drawing travels with its design and a library change never changes it.
//!
//! A drawing's **revisions** are rows of its revision table: a letter, a
//! description, a date and who made it; the title block's `{revision}` is
//! the latest one's letter.

use std::path::{Path, PathBuf};

// The stored templates and revisions (mitcad#777: a part of the model's
// drawing definitions), under their old paths.
pub use mitcad_model::drawing::template_def::*;

use super::annotate::sketch_pen;
use super::compose::{fitted, fitted_in, projection_symbol};
use super::sheet::{Anchor, Group, Item, Pen, face_of};
use super::{P2, Projection, SheetSize};
use mitcad_model::drawing::zones::{ZONE_BAND, ZONE_TEXT, ZoneGrid};

/// The folder of templates in a user's or a project's library.
pub const TEMPLATES_DIR: &str = "drawing-templates";
/// The largest template file read: its images' base64 makes it large
/// (mitcad#1625).
const MAX_FILE: u64 = 16 << 20;

/// The built-in templates' data: ISO, ANSI and Blank (mitcad#2325: no
/// frame, no title block).
const BUILT_IN: [&str; 3] = [
    include_str!("templates/iso.json"),
    include_str!("templates/ansi.json"),
    include_str!("templates/blank.json"),
];

/// The height of a field's label and of a value without its own, mm.
const LABEL_TEXT: f64 = 2.0;
const VALUE_TEXT: f64 = 3.5;
/// A revision table's texts, mm.
const REVISION_TEXT: f64 = 2.5;

/// The letter of the revision after these: the one after the latest in
/// A, B, … Z, AA, AB, … (I, O and Q left out, as they read as digits), A
/// for the first; the first one none has after a letter of another kind.
pub fn next_revision_letter(revisions: &[Revision]) -> String {
    let letters: Vec<char> = super::def::LETTERS.chars().collect();
    let sequence: Vec<String> = letters
        .iter()
        .map(|c| c.to_string())
        .chain(
            letters
                .iter()
                .flat_map(|a| letters.iter().map(move |b| format!("{a}{b}"))),
        )
        .collect();
    let used = |l: &str| revisions.iter().any(|r| r.letter == l);
    let Some(last) = revisions.last() else {
        return "A".to_owned();
    };
    let after = sequence
        .iter()
        .position(|l| *l == last.letter)
        .map_or(sequence.len(), |i| i + 1);
    sequence[after..]
        .iter()
        .find(|l| !used(l))
        .or_else(|| sequence.iter().find(|l| !used(l)))
        .cloned()
        .unwrap_or_else(|| format!("{}1", last.letter))
}

/// A template with its fields filled in, as a sheet draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Filled {
    pub template: SheetTemplate,
    /// Each field's value, in the template's order.
    pub values: Vec<String>,
    /// The drawing's revisions, the latest last.
    pub revisions: Vec<Revision>,
    pub projection: Projection,
}

/// The groups a filled template draws on a sheet of this size: `frame`,
/// `zones` when it marks its frame with them (mitcad#6959), `title-block`
/// and, once the drawing has a revision, `revision-table`; a template
/// without a frame or a title block leaves its group out, the zones going
/// with the frame and the revision table with the block (mitcad#2325).
pub fn draw(filled: &Filled, size: SheetSize, width: f64, height: f64) -> Vec<Group> {
    let t = &filled.template;
    let mut out = Vec::new();
    if t.show_frame {
        let (frame_min, frame_max) = t.frame(width, height);
        let mut frame = Group::new("frame");
        frame.rect(Pen::Frame, frame_min, frame_max);
        out.push(frame);
        out.extend(zones(t, size, width, height));
    }
    if t.show_title_block {
        out.extend(title_block(filled, width, height));
    }
    out
}

/// The marks of a template's zones (mitcad#6959) in the margins, off the
/// frame: a tick where two fields meet, and each field's number or letter in
/// its middle, along every edge the sheet's size marks; None for a template
/// that marks none.
fn zones(t: &SheetTemplate, size: SheetSize, width: f64, height: f64) -> Option<Group> {
    let grid = ZoneGrid::of(t, size, width, height)?;
    let (min, max) = t.frame(width, height);
    let [left, bottom, right, top] = t.margins;
    let mut g = Group::new("zones");
    // Each edge's axis (the numbers' x, the letters' y), its place across
    // it, its margin, the way out of the frame, and whether it is marked.
    for (k, fields, edge, margin, out, marked) in [
        (0, &grid.columns, max[1], top, 1.0, true),
        (0, &grid.columns, min[1], bottom, -1.0, grid.all_sides),
        (1, &grid.rows, max[0], right, 1.0, true),
        (1, &grid.rows, min[0], left, -1.0, grid.all_sides),
    ] {
        if !marked {
            continue;
        }
        let band = ZONE_BAND.min(margin);
        let letters = ZONE_TEXT * band / ZONE_BAND;
        let at = |along: f64, off: f64| {
            let across = edge + out * off;
            if k == 0 {
                [along, across]
            } else {
                [across, along]
            }
        };
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                g.line(Pen::Thin, at(field.from, 0.0), at(field.from, band));
            }
            let [x, y] = at((field.from + field.to) / 2.0, band / 2.0);
            g.text(
                [x, y - letters / 2.0],
                letters,
                0.0,
                Anchor::Middle,
                field.name.clone(),
            );
        }
    }
    Some(g)
}

/// A filled template's title block and, once the drawing has a revision,
/// its revision table.
fn title_block(filled: &Filled, width: f64, height: f64) -> Vec<Group> {
    let t = &filled.template;
    let (min, max) = t.title_box(width, height);
    let mut block = Group::new("title-block");
    let at = |p: P2| [min[0] + p[0], min[1] + p[1]];
    // Its images first, under its lines and texts (mitcad#1625); one
    // that is no image (the template's check refuses it) is left out.
    for image in &t.title_block.images {
        let Ok((bytes, kind)) = image.decoded() else {
            continue;
        };
        let (lo, size) = fitted_box(at(image.at), image.size, image_aspect(&bytes, kind));
        block.items.push(Item::Image {
            at: lo,
            size,
            kind,
            data: image.data.clone(),
        });
    }
    block.rect(Pen::Frame, min, max);
    // Each line with its Width and Pattern, as a line drawn on the sheet
    // takes them, its dashes by its Pattern Scale (mitcad#6007); a bare
    // line thin and continuous, as before.
    for l in &t.title_block.lines {
        let [x0, y0, x1, y1] = l.points;
        block.scaled_line(
            sketch_pen(l.pen()),
            at([x0, y0]),
            at([x1, y1]),
            l.pattern_scale,
        );
    }
    for (field, value) in t.title_block.fields.iter().zip(&filled.values) {
        let lo = at(field.at);
        let top = lo[1] + field.size[1];
        // Across the cell (mitcad#4505): 1.5 mm off its left or right
        // edge, or in its middle; the label as the value.
        let (x, anchor) = field_x(field, lo[0]);
        // Each in its own style (mitcad#5430), the value fitted to the
        // cell in its face.
        if !field.label.is_empty() {
            let letters = field.label_height.unwrap_or(LABEL_TEXT);
            block.text_in_style(
                [x, top - 1.5 - letters],
                letters,
                0.0,
                anchor,
                field.label.clone(),
                field.label_style,
            );
        }
        if !value.trim().is_empty() {
            let letters = field.height.unwrap_or(VALUE_TEXT);
            let (text, h) = fitted_in(value, letters, field.size[0] - 3.0, face_of(field.style));
            block.text_in_style([x, lo[1] + 2.0], h, 0.0, anchor, text, field.style);
        }
    }
    if let Some(p) = t.title_block.projection_symbol {
        projection_symbol(&mut block, filled.projection, at(p));
    }
    let mut out = vec![block];
    if let Some(layout) = &t.revision_table
        && !filled.revisions.is_empty()
    {
        let columns = layout.widths(max[0] - min[0]);
        let place = match t.corner_table(width, height) {
            // In the frame's upper right corner (mitcad#6259): its header
            // on the frame's top.
            Some((lo, hi)) => TablePlace {
                left: lo[0],
                right: hi[0],
                header: hi[1],
                down: true,
            },
            // Above the block: its header on the block's top, its right
            // edge on the block's.
            None => TablePlace {
                left: layout.own_width().map_or(min[0], |w| max[0] - w),
                right: max[0],
                header: max[1],
                down: false,
            },
        };
        out.push(revision_table(&filled.revisions, layout, columns, &place));
    }
    out
}

/// Where a revision table is drawn on a sheet.
struct TablePlace {
    left: f64,
    right: f64,
    /// The y its header row starts from.
    header: f64,
    /// Whether its rows run down from there (in the frame's corner,
    /// mitcad#6259) or up (above the title block).
    down: bool,
}

/// Where a field's texts start across its cell whose left edge is at
/// `left` on the sheet, and how they hang from there (mitcad#4505).
fn field_x(field: &TemplateField, left: f64) -> (f64, Anchor) {
    match field.align {
        FieldAlign::Left => (left + 1.5, Anchor::Start),
        FieldAlign::Center => (left + field.size[0] / 2.0, Anchor::Middle),
        FieldAlign::Right => (left + field.size[0] - 1.5, Anchor::End),
    }
}

/// A revision table at its place: its header (the layout's headings, REV,
/// DESCRIPTION, DATE, BY when it has none), then the latest `rows`
/// revisions in order, the latest farthest from the header: above a title
/// block the header at the bottom and the latest on top, in the frame's
/// corner the header on top and the latest at the bottom (mitcad#6259).
/// Its `columns` are the layout's (mitcad#5159), else MitCad's; it spans
/// the block's width while the description takes the rest, else it is as
/// wide as its columns.
fn revision_table(
    revisions: &[Revision],
    layout: &RevisionLayout,
    columns: [f64; 4],
    place: &TablePlace,
) -> Group {
    let (left, right) = (place.left, place.right);
    let headings = layout.headings();
    let shown = &revisions[revisions.len().saturating_sub(layout.rows.max(1))..];
    let lines = shown.len() + 1;
    let full = REVISION_ROW * lines as f64;
    let (bottom, top) = if place.down {
        (place.header - full, place.header)
    } else {
        (place.header, place.header + full)
    };
    // The bottom of a row, the header row 0.
    let row_bottom = |i: usize| {
        if place.down {
            top - REVISION_ROW * (i + 1) as f64
        } else {
            bottom + REVISION_ROW * i as f64
        }
    };
    let mut g = Group::new("revision-table");
    g.rect(Pen::Thin, [left, bottom], [right, top]);
    let mut x = left;
    for w in &columns[..3] {
        x += w;
        g.line(Pen::Thin, [x, bottom], [x, top]);
    }
    for i in 1..lines {
        let y = bottom + REVISION_ROW * i as f64;
        g.line(Pen::Thin, [left, y], [right, y]);
    }
    let mut row = |y: f64, cells: [&str; 4]| {
        let mut x = left;
        for (cell, w) in cells.iter().zip(columns) {
            if !cell.trim().is_empty() {
                let (text, h) = fitted(cell, REVISION_TEXT, w - 3.0);
                g.text([x + 1.5, y + 1.5], h, 0.0, Anchor::Start, text);
            }
            x += w;
        }
    };
    row(
        row_bottom(0),
        [
            headings[0].as_str(),
            headings[1].as_str(),
            headings[2].as_str(),
            headings[3].as_str(),
        ],
    );
    for (i, r) in shown.iter().enumerate() {
        row(
            row_bottom(i + 1),
            [
                r.letter.as_str(),
                r.description.as_str(),
                r.date.as_deref().unwrap_or(""),
                r.author.as_deref().unwrap_or(""),
            ],
        );
    }
    g
}

// --- Where templates come from ----------------------------------------------

/// The built-in templates: ISO (A sizes), ANSI and Blank (mitcad#2325).
pub fn built_in() -> Vec<SheetTemplate> {
    BUILT_IN
        .iter()
        .map(|text| {
            let mut t: SheetTemplate = serde_json::from_str(text).expect("a built-in template");
            t.format = None;
            t.library = Some("builtin".to_owned());
            t
        })
        .collect()
}

/// The folder of a library's templates: the user's (`user`) or the
/// project's (`project`, given its folder).
pub fn library_folder(library: &str, project: Option<&Path>) -> Result<PathBuf, String> {
    match library {
        "user" => mitcad_model::print_library::user_library()
            .map(|folder| folder.join(TEMPLATES_DIR))
            .ok_or_else(|| "no user library folder is set".to_owned()),
        "project" => project
            .map(|p| mitcad_model::print_library::project_library(p).join(TEMPLATES_DIR))
            .ok_or_else(|| "the design is in no project".to_owned()),
        other => Err(format!(
            "templates are saved to the 'user' or the 'project' library, not “{other}”"
        )),
    }
}

/// A template file's data read, its id from its file's name.
pub fn parse_file(path: &Path, data: &[u8], library: &str) -> Result<SheetTemplate, String> {
    let name = path.display();
    let mut t: SheetTemplate =
        serde_json::from_slice(data).map_err(|e| format!("{name}: not a sheet template: {e}"))?;
    if t.format.as_deref() != Some(TEMPLATE_FORMAT) {
        return Err(format!("{name}: its format is not {TEMPLATE_FORMAT}"));
    }
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        t.id = stem.to_owned();
    }
    t.check().map_err(|e| format!("{name}: {e}"))?;
    t.format = None;
    t.library = Some(library.to_owned());
    Ok(t)
}

/// The templates of a library's folder, sorted by name; what could not be
/// read goes to `problems`.
fn read_folder(folder: &Path, library: &str, problems: &mut Vec<String>) -> Vec<SheetTemplate> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.metadata().is_ok_and(|m| m.len() <= MAX_FILE))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        match std::fs::read(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|data| parse_file(&path, &data, library))
        {
            Ok(t) => out.push(t),
            Err(problem) => problems.push(problem),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

/// Every template a design can choose from: the built-in ones, the
/// user's, the project's (its folder given); and what could not be read.
pub fn list(project: Option<&Path>) -> (Vec<SheetTemplate>, Vec<String>) {
    let user = library_folder("user", None).ok();
    let project = library_folder("project", project).ok();
    list_in(user.as_deref(), project.as_deref())
}

/// [`list`] from these folders of the user's and the project's templates
/// (a test's own, mitcad#722).
fn list_in(user: Option<&Path>, project: Option<&Path>) -> (Vec<SheetTemplate>, Vec<String>) {
    let mut problems = Vec::new();
    let mut out = built_in();
    for (library, folder) in [("user", user), ("project", project)] {
        if let Some(folder) = folder {
            out.extend(read_folder(folder, library, &mut problems));
        }
    }
    (out, problems)
}

/// Writes a template to a library (`user` or `project`) as
/// `drawing-templates/<id>.json`, replacing one of its id; returns the
/// file's path.
pub fn save(
    template: &SheetTemplate,
    library: &str,
    project: Option<&Path>,
) -> Result<PathBuf, String> {
    template.check()?;
    let folder = library_folder(library, project)?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut file = template.clone();
    file.format = Some(TEMPLATE_FORMAT.to_owned());
    file.library = None;
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    let path = folder.join(format!("{}.json", template.id));
    std::fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Item;

    #[test]
    fn the_built_in_templates_read_and_check() {
        let all = built_in();
        let ids: Vec<&str> = all.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["iso", "ansi", "blank"]);
        for t in &all {
            t.check().unwrap();
            assert_eq!(t.choice(), t.id);
            // Every field inside its block.
            let b = &t.title_block;
            for f in &b.fields {
                assert!(
                    f.at[0] >= 0.0
                        && f.at[1] >= 0.0
                        && f.at[0] + f.size[0] <= b.width + 1e-9
                        && f.at[1] + f.size[1] <= b.height + 1e-9,
                    "{}: {f:?}",
                    t.id
                );
            }
        }
        let iso = &all[0];
        for key in [
            "title", "number", "material", "mass", "scale", "revision", "sheet",
        ] {
            assert!(iso.keys().iter().any(|k| k == key), "{key}");
        }
        assert_eq!(iso.size, Some(SheetSize::A3));
        assert_eq!(all[1].size, Some(SheetSize::AnsiB));
        // Their projection methods (mitcad#725).
        assert_eq!(iso.projection, Some(Projection::FirstAngle));
        assert_eq!(all[1].projection, Some(Projection::ThirdAngle));
    }

    #[test]
    fn fields_are_filled_and_names_found() {
        let mut value = |key: &str| match key {
            "title" => "Bracket".to_owned(),
            "sheet_number" => "1".to_owned(),
            "sheets" => "2".to_owned(),
            other => format!("<{other}>"),
        };
        assert_eq!(fill("{title}", &mut value), "Bracket");
        assert_eq!(fill("{sheet_number} OF {sheets}", &mut value), "1 OF 2");
        assert_eq!(fill("{ Shop/Supplier }", &mut value), "<Shop/Supplier>");
        assert_eq!(fill("open { brace", &mut value), "open { brace");
        assert_eq!(fill("plain", &mut value), "plain");
        assert_eq!(keys("{a} and {b}"), ["a", "b"]);
    }

    #[test]
    fn revision_letters_follow_the_latest() {
        let rev = |letter: &str| Revision {
            letter: letter.to_owned(),
            description: "x".to_owned(),
            date: None,
            author: None,
        };
        assert_eq!(next_revision_letter(&[]), "A");
        assert_eq!(next_revision_letter(&[rev("A")]), "B");
        assert_eq!(next_revision_letter(&[rev("A"), rev("H")]), "J");
        assert_eq!(next_revision_letter(&[rev("Z")]), "AA");
        assert_eq!(next_revision_letter(&[rev("B"), rev("1")]), "A");
        assert!(rev(" ").check().is_err());
        assert!(
            Revision {
                description: " ".to_owned(),
                ..rev("A")
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn a_filled_template_draws_its_frame_block_and_revisions() {
        let iso = built_in().remove(0);
        let values: Vec<String> = iso
            .title_block
            .fields
            .iter()
            .map(|f| fill(&f.text, &mut |k| format!("<{k}>")))
            .collect();
        let mut filled = Filled {
            template: iso,
            values,
            revisions: Vec::new(),
            projection: Projection::ThirdAngle,
        };
        let texts = |groups: &[Group]| -> Vec<String> {
            groups
                .iter()
                .flat_map(|g| &g.items)
                .filter_map(|i| match i {
                    Item::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        let groups = draw(&filled, SheetSize::A3, 420.0, 297.0);
        let classes: Vec<&str> = groups.iter().map(|g| g.class).collect();
        assert_eq!(classes, ["frame", "title-block"]);
        let all = texts(&groups);
        // Each field's label and its value.
        for text in [
            "TITLE",
            "<title>",
            "MATERIAL",
            "<material>",
            "MASS",
            "<mass>",
            "REV",
            "<revision>",
        ] {
            assert!(all.iter().any(|t| t == text), "{text}: {all:?}");
        }
        // The frame inside the margins; the block in its lower right corner.
        let (min, max) = filled.template.title_box(420.0, 297.0);
        assert_eq!(min, [230.0, 10.0]);
        assert_eq!(max, [410.0, 46.0]);
        // With revisions, the latest four above the block.
        filled.revisions = (0..6)
            .map(|i| Revision {
                letter: ["A", "B", "C", "D", "E", "F"][i].to_owned(),
                description: format!("change {i}"),
                date: Some("2026-10-26".to_owned()),
                author: Some("JD".to_owned()),
            })
            .collect();
        let groups = draw(&filled, SheetSize::A3, 420.0, 297.0);
        let table = groups
            .iter()
            .find(|g| g.class == "revision-table")
            .expect("a revision table");
        let all = texts(std::slice::from_ref(table));
        assert!(all.iter().any(|t| t == "DESCRIPTION"));
        for (i, there) in [false, false, true, true, true, true]
            .into_iter()
            .enumerate()
        {
            let change = format!("change {i}");
            assert_eq!(all.contains(&change), there, "{change}: {all:?}");
        }
    }

    #[test]
    fn blank_and_a_template_without_a_frame_leave_their_groups_out() {
        // mitcad#2325: Blank draws neither frame nor title block, nor a
        // revision table once the drawing has a revision.
        let all = built_in();
        let blank = all.iter().find(|t| t.id == "blank").unwrap().clone();
        assert!(!blank.show_frame && !blank.show_title_block);
        assert_eq!(blank.name, "Blank");
        assert_eq!(blank.size, None);
        assert_eq!(blank.revision_room(), 0.0);
        assert_eq!(blank.title_room(), 0.0);
        assert!(blank.keys().is_empty());
        let revision = Revision {
            letter: "A".to_owned(),
            description: "first".to_owned(),
            date: None,
            author: None,
        };
        let filled = Filled {
            template: blank.clone(),
            values: Vec::new(),
            revisions: vec![revision.clone()],
            projection: Projection::FirstAngle,
        };
        assert!(draw(&filled, SheetSize::A3, 420.0, 297.0).is_empty());
        // ISO without its frame: the block and the revision table only.
        let mut iso = all[0].clone();
        iso.show_frame = false;
        let values = vec![String::new(); iso.title_block.fields.len()];
        let filled = Filled {
            template: iso.clone(),
            values,
            revisions: vec![revision],
            projection: Projection::FirstAngle,
        };
        let classes: Vec<&str> = draw(&filled, SheetSize::A3, 420.0, 297.0)
            .iter()
            .map(|g| g.class)
            .collect();
        assert_eq!(classes, ["title-block", "revision-table"]);
        // Its block and the views' clearance as before.
        assert_eq!(iso.title_box(420.0, 297.0), ([230.0, 10.0], [410.0, 46.0]));
        assert_eq!(iso.title_room(), 36.0 + 25.0);
        // The options are left out of the JSON while they are true, so
        // that an old template reads and writes as before.
        let old = serde_json::to_value(&all[0]).unwrap();
        assert!(old.get("show_frame").is_none() && old.get("show_title_block").is_none());
        let back: SheetTemplate = serde_json::from_value(old).unwrap();
        assert!(back.show_frame && back.show_title_block);
        assert_eq!(back, all[0]);
        let written = serde_json::to_value(&blank).unwrap();
        assert_eq!(written["show_frame"], false);
        assert_eq!(written["show_title_block"], false);
    }

    #[test]
    fn a_template_without_a_frame_or_a_block_skips_their_checks() {
        // mitcad#2325: no title block, no block size and no block higher
        // than the frame to refuse; no frame, no frame to leave.
        let mut t = built_in().remove(0);
        t.show_title_block = false;
        t.title_block.width = 0.0;
        t.title_block.height = 500.0;
        t.check().unwrap();
        t.fits(210.0, 297.0).unwrap();
        t.margins = [150.0, 10.0, 150.0, 10.0];
        assert!(t.fits(297.0, 210.0).unwrap_err().contains("leave no frame"));
        t.show_frame = false;
        t.fits(297.0, 210.0).unwrap();
        // The block drawn again: its checks are back.
        t.show_title_block = true;
        assert!(t.check().unwrap_err().contains("has a size"));
        t.title_block.width = 180.0;
        assert!(t.fits(420.0, 297.0).unwrap_err().contains("do not fit"));
        // Blank fits any sheet, its own margins and all.
        let blank = built_in().remove(2);
        blank.check().unwrap();
        blank.fits(10.0, 10.0).unwrap();
    }

    /// The revision table's group of a template on an A3 sheet with two
    /// revisions: its texts, and the x of its upright lines with its
    /// outline's left and right edges.
    fn drawn_table(t: &SheetTemplate) -> (Vec<String>, Vec<f64>) {
        let revision = |letter: &str| Revision {
            letter: letter.to_owned(),
            description: format!("change {letter}"),
            date: Some("2026-12-16".to_owned()),
            author: Some("JD".to_owned()),
        };
        let filled = Filled {
            template: t.clone(),
            values: vec![String::new(); t.title_block.fields.len()],
            revisions: vec![revision("A"), revision("B")],
            projection: Projection::FirstAngle,
        };
        let groups = draw(&filled, SheetSize::A3, 420.0, 297.0);
        let table = groups
            .iter()
            .find(|g| g.class == "revision-table")
            .expect("a revision table");
        let mut texts = Vec::new();
        let mut xs = Vec::new();
        for item in &table.items {
            match item {
                Item::Text { text, .. } => texts.push(text.clone()),
                Item::Line { a, b, .. } if (a[0] - b[0]).abs() < 1e-9 => xs.push(a[0]),
                Item::Polyline { points, .. } => {
                    xs.push(points[0][0]);
                    xs.push(points[1][0]);
                }
                _ => {}
            }
        }
        xs.sort_by(f64::total_cmp);
        (texts, xs)
    }

    #[test]
    fn a_revision_table_draws_its_own_headings_and_widths() {
        // mitcad#5159. Without columns, as every table before: REV 12 mm,
        // DESCRIPTION the rest, DATE 24 mm and BY 28 mm across the ISO
        // block (230 to 410 on A3).
        let iso = built_in().remove(0);
        assert_eq!(iso.revision_table, Some(RevisionLayout::new(4)));
        let (texts, xs) = drawn_table(&iso);
        assert_eq!(&texts[..4], ["REV", "DESCRIPTION", "DATE", "BY"]);
        assert_eq!(xs, [230.0, 242.0, 358.0, 382.0, 410.0]);
        // A company's headings and widths, the description the rest.
        let mut own = iso.clone();
        let column = |heading: &str, width: Option<f64>| RevisionColumn {
            heading: heading.to_owned(),
            width,
        };
        own.revision_table = Some(RevisionLayout {
            columns: vec![
                column("REV.", Some(15.0)),
                column("CHANGE", None),
                column("DATE", Some(30.0)),
                column("APPROVED", Some(35.0)),
            ],
            ..RevisionLayout::new(3)
        });
        own.check().unwrap();
        let (texts, xs) = drawn_table(&own);
        assert_eq!(&texts[..4], ["REV.", "CHANGE", "DATE", "APPROVED"]);
        assert!(texts.iter().any(|t| t == "change B"), "{texts:?}");
        assert_eq!(xs, [230.0, 245.0, 345.0, 375.0, 410.0]);
        // The description's width given: as wide as its columns, its right
        // edge on the block's.
        if let Some(table) = own.revision_table.as_mut() {
            table.columns[1].width = Some(60.0);
        }
        assert_eq!(
            own.revision_table.as_ref().and_then(|t| t.own_width()),
            Some(140.0)
        );
        let (_, xs) = drawn_table(&own);
        assert_eq!(xs, [270.0, 285.0, 345.0, 375.0, 410.0]);
        // Wider than the frame: refused; three columns or a width of none
        // refused.
        if let Some(table) = own.revision_table.as_mut() {
            table.columns[1].width = Some(400.0);
        }
        assert!(
            own.fits(420.0, 297.0)
                .unwrap_err()
                .contains("revision table")
        );
        if let Some(table) = own.revision_table.as_mut() {
            table.columns[1].width = Some(-1.0);
        }
        assert!(own.check().unwrap_err().contains("0 and at most 2000 mm"));
        if let Some(table) = own.revision_table.as_mut() {
            table.columns.pop();
        }
        assert!(own.check().unwrap_err().contains("four columns"));
        // Columns are left out of the JSON while there are none.
        let written = serde_json::to_value(&iso).unwrap();
        assert_eq!(written["revision_table"], serde_json::json!({"rows": 4}));
        let read: RevisionLayout = serde_json::from_value(serde_json::json!({
            "rows": 2,
            "columns": [{"heading": "R", "width": 10}, {"heading": "WHAT"},
                        {"heading": "WHEN"}, {"heading": "WHO", "width": 20}]
        }))
        .unwrap();
        assert_eq!(read.headings(), ["R", "WHAT", "WHEN", "WHO"]);
        assert_eq!(read.widths(180.0), [10.0, 126.0, 24.0, 20.0]);
        assert_eq!(read.own_width(), None);
    }

    #[test]
    fn a_template_must_fit_its_sheet() {
        // mitcad#722: large margins on A4 gave a frame of negative width.
        let iso = built_in().remove(0);
        // Its block fits A4 upright, just.
        iso.fits(210.0, 297.0).unwrap();
        let mut wide = iso.clone();
        wide.margins = [150.0, 10.0, 150.0, 10.0];
        let error = wide.fits(297.0, 210.0).unwrap_err();
        assert!(error.contains("leave no frame"), "{error}");
        // Checked against its own size.
        wide.size = Some(SheetSize::A4);
        assert!(wide.check().unwrap_err().contains("leave no frame"));
        // A block (with the revision table's room) higher than the frame.
        let mut high = iso.clone();
        high.title_block.height = 260.0;
        let error = high.fits(420.0, 297.0).unwrap_err();
        assert!(error.contains("do not fit"), "{error}");
        high.revision_table = None;
        high.fits(420.0, 297.0).unwrap();
        // Its rows alone higher than the frame: no block goes under them,
        // so fewer rows is what fits (mitcad#6259).
        let mut rows = iso.clone();
        rows.revision_table = Some(RevisionLayout::new(50));
        let error = rows.fits(297.0, 210.0).unwrap_err();
        assert!(
            error.ends_with(
                "on a 297\u{a0}×\u{a0}210\u{a0}mm sheet. Show at most 29 revision rows."
            ),
            "{error}"
        );
        rows.revision_table = Some(RevisionLayout::new(29));
        rows.fits(297.0, 210.0).unwrap();
        // A block wider than the frame.
        let mut broad = iso;
        broad.title_block.width = 300.0;
        broad.size = Some(SheetSize::A4);
        assert!(broad.check().unwrap_err().contains("do not fit"));
    }

    #[test]
    fn a_corner_table_leaves_the_views_the_band_under_it() {
        // mitcad#6259. ISO on A3 (its frame 20 to 410 by 10 to 287, its
        // block 180 x 36): the table above the block, then in the corner.
        let mut t = built_in().remove(0);
        assert_eq!(t.corner_table(420.0, 297.0), None);
        assert_eq!(t.free_band(420.0, 297.0), (71.0, 287.0));
        let place = |t: &mut SheetTemplate, place: RevisionPlace| {
            if let Some(table) = t.revision_table.as_mut() {
                table.place = place;
            }
        };
        place(&mut t, RevisionPlace::FrameTopRight);
        let corner = Some(([230.0, 262.0], [410.0, 287.0]));
        assert_eq!(t.corner_table(420.0, 297.0), corner);
        assert_eq!(t.free_band(420.0, 297.0), (46.0, 262.0));
        assert_eq!((t.revision_room(), t.title_room()), (0.0, 36.0));
        t.fits(420.0, 297.0).unwrap();
        // A block 255 mm high fits under none above it, and its top edge
        // would run through the table in the corner.
        t.title_block.height = 255.0;
        let error = t.fits(420.0, 297.0).unwrap_err();
        assert!(
            error.ends_with(
                "its revision table (180\u{a0}×\u{a0}25\u{a0}mm) in the frame's upper right \
                 corner overlaps its title block (180\u{a0}×\u{a0}255\u{a0}mm). Make the title \
                 block at most 252\u{a0}mm high, or show at most 3 revision rows."
            ),
            "{error}"
        );
        // As high as the frame, its cells along the bottom: nothing drawn
        // there, and the views' band from the cells to the table.
        t.title_block.height = 277.0;
        t.fits(420.0, 297.0).unwrap();
        assert_eq!(t.free_band(420.0, 297.0), (46.0, 262.0));
        // A cell under the table: refused.
        t.title_block.fields[0].at = [100.0, 250.0];
        let error = t.fits(420.0, 297.0).unwrap_err();
        assert!(error.contains("overlaps its title block"), "{error}");
        // A line through it too.
        t.title_block.fields[0].at = [0.0, 0.0];
        t.title_block
            .lines
            .push(BlockLine::plain([90.0, 0.0, 90.0, 277.0]));
        assert!(t.fits(420.0, 297.0).is_err());
        // Without its title block the table goes too.
        t.show_title_block = false;
        assert_eq!(t.corner_table(420.0, 297.0), None);
        assert_eq!(t.free_band(420.0, 297.0), (10.0, 287.0));
    }

    #[test]
    fn templates_are_checked_and_saved_to_a_library() {
        let mut t = built_in().remove(0);
        t.id = "bad id".to_owned();
        assert!(t.check().unwrap_err().contains("id is letters"));
        t.id = "company-a3".to_owned();
        t.title_block.width = 0.0;
        assert!(t.check().unwrap_err().contains("has a size"));
        t.title_block.width = 180.0;
        t.revision_table = Some(RevisionLayout::new(0));
        assert!(t.check().unwrap_err().contains("1 to 50"));
        t.revision_table = None;
        t.check().unwrap();
        // Saved to a project's library and read back from it; the user's
        // library a folder of the test's own, so that a developer's own
        // templates (`MITCAD_PRINT_LIBRARY_DIR`) play no part (mitcad#722).
        let own = own_folder("templates");
        let project = own.join("project");
        let user = own.join("user");
        std::fs::create_dir_all(&user).unwrap();
        let path = save(&t, "project", Some(project.as_path())).unwrap();
        assert!(
            path.ends_with("drawing-templates/company-a3.json"),
            "{path:?}"
        );
        let folder = library_folder("project", Some(project.as_path())).unwrap();
        let (all, problems) = list_in(Some(user.as_path()), Some(folder.as_path()));
        assert!(problems.is_empty(), "{problems:?}");
        let read = all.iter().find(|r| r.id == "company-a3").expect("listed");
        assert_eq!(read.library.as_deref(), Some("project"));
        assert_eq!(read.choice(), "project:company-a3");
        assert_eq!(read.title_block, t.title_block);
        // A file that is no template is a problem, not a template.
        std::fs::write(path.with_file_name("broken.json"), "{}").unwrap();
        let (_, problems) = list_in(Some(user.as_path()), Some(folder.as_path()));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            save(&t, "builtin", Some(project.as_path()))
                .unwrap_err()
                .contains("'user' or the 'project'")
        );
        std::fs::remove_dir_all(&own).ok();
    }

    #[test]
    fn custom_sheet_sizes_read_and_write_as_their_json() {
        // mitcad#1625: a name, or a width and a height.
        let size: SheetSize = serde_json::from_str(r#"{"width": 500, "height": 300}"#).unwrap();
        assert_eq!(
            size,
            SheetSize::Custom {
                width: 500.0,
                height: 300.0
            }
        );
        assert_eq!(size.key(), "custom");
        assert_eq!(size.name(), "500 x 300 mm");
        assert_eq!(
            serde_json::to_value(size).unwrap(),
            serde_json::json!({"width": 500.0, "height": 300.0})
        );
        // As it lies, whatever the orientation.
        assert_eq!(size.oriented(crate::Orientation::Portrait), (500.0, 300.0));
        assert_eq!(size.landscape(), (500.0, 300.0));
        let a3: SheetSize = serde_json::from_str(r#""A3""#).unwrap();
        assert_eq!(a3, SheetSize::A3);
        assert_eq!(serde_json::to_string(&a3).unwrap(), r#""A3""#);
        assert_eq!(a3.oriented(crate::Orientation::Portrait), (297.0, 420.0));
        assert!(serde_json::from_str::<SheetSize>(r#""A9""#).is_err());
        assert!(serde_json::from_str::<SheetSize>(r#"{"width": 1, "height": 300}"#).is_err());
        assert!(serde_json::from_str::<SheetSize>("12").is_err());
    }

    #[test]
    fn images_are_known_by_their_bytes_and_fitted_in_their_box() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\nrest"), Some(ImageKind::Png));
        assert_eq!(image_kind(&[0xff, 0xd8, 0xff, 0xe0]), Some(ImageKind::Jpeg));
        let svg = br#"<?xml version="1.0"?>
<!-- a logo -->
<svg xmlns="http://www.w3.org/2000/svg" stroke-width="2" width="40mm" height="10mm"><g/></svg>"#;
        assert_eq!(image_kind(svg), Some(ImageKind::Svg));
        assert_eq!(image_kind(b"<svgfoo/>"), None);
        assert_eq!(image_kind(b"plain text"), None);
        // An SVG's width and height without a viewBox; its viewBox first.
        assert_eq!(image_aspect(svg, ImageKind::Svg), Some(4.0));
        let boxed = br#"<svg viewBox="0,0,30,60" width="10" height="10"/>"#;
        assert_eq!(image_aspect(boxed, ImageKind::Svg), Some(0.5));
        assert_eq!(
            image_aspect(br#"<svg width="100%"/>"#, ImageKind::Svg),
            None
        );
        // Whole in its box, in the middle, its proportions kept.
        assert_eq!(
            fitted_box([10.0, 20.0], [40.0, 40.0], Some(2.0)),
            ([10.0, 30.0], [40.0, 20.0])
        );
        assert_eq!(
            fitted_box([0.0, 0.0], [40.0, 10.0], Some(2.0)),
            ([10.0, 0.0], [20.0, 10.0])
        );
        assert_eq!(
            fitted_box([1.0, 2.0], [3.0, 4.0], None),
            ([1.0, 2.0], [3.0, 4.0])
        );
    }

    /// A fresh folder of a test's own beside the test program in the build
    /// tree, not in the system's temporary folder.
    fn own_folder(name: &str) -> PathBuf {
        let exe = std::env::current_exe().expect("the test program's path");
        let dir = exe
            .parent()
            .expect("the test program's folder")
            .join("test-folders")
            .join(format!("{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
