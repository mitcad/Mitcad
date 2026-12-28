// SPDX-License-Identifier: MIT
//! Where things go on a page of assembly instructions (mitcad#7285): plain
//! numbers of paper millimetres, without the document.

use mitcad_model_drawing::P2;
use mitcad_model_drawing::sheet::text_width;

/// Kept free round a page, and above its foot, where its number stands.
const MARGIN: f64 = 12.0;
const FOOT: f64 = 18.0;
/// Where the page's number stands: its line's height over the edge, and
/// its letters'.
pub(super) const PAGE_NUMBER: [f64; 2] = [9.0, 3.5];
/// Between two steps on a page, and between a step's parts.
const GAP: f64 = 6.0;
/// The share of a step's place its picture keeps, however long its note
/// and its list of parts are.
const LEAST_PICTURE: f64 = 0.4;
/// The share of a step's picture that a detail of a small part takes.
const DETAIL_SHARE: f64 = 0.34;
/// A picture's room is not filled to the last tenth of a millimetre.
const FILL: f64 = 0.96;
/// Between two lines of a note, of its letters' height
/// (`annotate::lay_out_note`).
const LINE: f64 = 1.6;

/// A rectangle on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub min: P2,
    pub max: P2,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    pub fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    pub fn center(&self) -> P2 {
        std::array::from_fn(|k| (self.min[k] + self.max[k]) / 2.0)
    }

    /// The largest scale at which a box of this size fits it.
    pub fn fit(&self, size: P2) -> f64 {
        let along = |room: f64, size: f64| {
            if size > 1e-9 {
                room / size
            } else {
                f64::INFINITY
            }
        };
        let scale = along(self.width(), size[0]).min(along(self.height(), size[1])) * FILL;
        if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        }
    }
}

/// The part of a page its contents may take.
pub(super) fn content(page: P2) -> Rect {
    Rect {
        min: [MARGIN, FOOT],
        max: [page[0] - MARGIN, page[1] - MARGIN],
    }
}

/// A scale of two digits not above `scale`: the pictures keep their size
/// through a small change of the design.
pub(super) fn steady(scale: f64) -> f64 {
    let step = 10f64.powf(scale.log10().floor() - 1.0);
    let rounded = (scale / step + 1e-9).floor() * step;
    // Without the digits the multiplication adds.
    let rounded: f64 = format!("{rounded:.3e}").parse().unwrap_or(scale);
    if rounded > 0.0 { rounded } else { scale }
}

/// The reduction of ISO 5455 at which something fits that does not at 1:1.
pub(super) fn reduction(fit: f64) -> f64 {
    [0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001]
        .into_iter()
        .find(|s| *s <= fit)
        .unwrap_or(fit)
}

/// The columns and rows of steps on a page.
fn grid(per_page: u8, page: P2) -> (usize, usize) {
    let wide = page[0] > page[1];
    match (per_page, wide) {
        (2, false) => (1, 2),
        (2, true) => (2, 1),
        (4, _) => (2, 2),
        (6, false) => (2, 3),
        (6, true) => (3, 2),
        _ => (1, 1),
    }
}

/// The place of the step `slot` (from 0, in reading order) of a page.
pub(super) fn slot(page: P2, per_page: u8, slot: usize) -> Rect {
    let area = content(page);
    let (columns, rows) = grid(per_page, page);
    let width = (area.width() - GAP * (columns - 1) as f64) / columns as f64;
    let height = (area.height() - GAP * (rows - 1) as f64) / rows as f64;
    let (column, row) = (slot % columns, slot / columns);
    let left = area.min[0] + column as f64 * (width + GAP);
    let top = area.max[1] - row as f64 * (height + GAP);
    Rect {
        min: [left, top - height],
        max: [left + width, top],
    }
}

/// The sizes of a step's items by how many steps a page has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sizes {
    /// Its number's and its name's letters.
    pub number: f64,
    pub name: f64,
    /// Its note's letters.
    pub note: f64,
    /// A part's cell in its box, and its letters.
    pub cell: P2,
    pub part: f64,
}

pub(super) fn sizes(per_page: u8) -> Sizes {
    let (number, name, note, cell, part) = match per_page {
        1 => (14.0, 5.0, 5.0, [38.0, 38.0], 3.0),
        2 => (10.0, 4.0, 4.0, [32.0, 31.0], 2.5),
        4 => (8.0, 3.5, 3.5, [27.0, 27.0], 2.2),
        _ => (7.0, 3.0, 3.0, [24.0, 24.0], 2.0),
    };
    Sizes {
        number,
        name,
        note,
        cell,
        part,
    }
}

/// A cell of a grid of parts: the part's picture over its texts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cell {
    pub picture: Rect,
    /// Where its count's line starts, and its letters' height.
    pub count: P2,
    pub count_height: f64,
    /// Where its number's line starts.
    pub number: P2,
    /// Where its name starts, and how wide it may be.
    pub name: P2,
    pub width: f64,
    pub text: f64,
}

/// The room of a cell's texts: its count's line and two of its name.
fn text_room(text: f64) -> f64 {
    text * (1.5 + 1.3) + 2.0 * text * LINE + 1.0
}

fn cell(at: Rect, text: f64) -> Cell {
    let left = at.min[0] + 1.5;
    let room = text_room(text);
    let count_height = text * 1.5;
    let base = at.min[1] + room - count_height - 0.5;
    Cell {
        picture: Rect {
            min: [left, at.min[1] + room],
            max: [at.max[0] - 1.5, at.max[1] - 1.5],
        },
        count: [left, base],
        count_height,
        number: [at.min[0] + at.width() * 0.45, base],
        name: [left, base - text * LINE - 0.3],
        width: at.width() - 3.0,
        text,
    }
}

/// The box of what a step adds, in the upper right corner of its place,
/// beside its number: the box, and a cell for each of `count` parts.
/// Cells grow smaller where there are many.
pub(super) fn parts_box(
    place: Rect,
    beside: f64,
    count: usize,
    sizes: &Sizes,
) -> Option<(Rect, Vec<Cell>)> {
    if count == 0 {
        return None;
    }
    let room = (place.width() - beside - GAP).max(sizes.cell[0]);
    let (mut cell_size, mut text) = (sizes.cell, sizes.part);
    let (mut columns, mut rows);
    loop {
        columns = ((room / cell_size[0]) as usize).clamp(1, count);
        rows = count.div_ceil(columns);
        if rows as f64 * cell_size[1] <= 0.45 * place.height() || cell_size[0] < 13.0 {
            break;
        }
        cell_size = cell_size.map(|v| v * 0.85);
        text = (text * 0.9).max(1.8);
    }
    let max = place.max;
    let min = [
        max[0] - columns as f64 * cell_size[0],
        max[1] - rows as f64 * cell_size[1],
    ];
    let cells = (0..count)
        .map(|i| {
            let left = min[0] + (i % columns) as f64 * cell_size[0];
            let top = max[1] - (i / columns) as f64 * cell_size[1];
            let at = Rect {
                min: [left, top - cell_size[1]],
                max: [left + cell_size[0], top],
            };
            cell(at, text)
        })
        .collect();
    Some((Rect { min, max }, cells))
}

/// The room of a step's picture under a heading of `head` and over a note
/// of `note` millimetres.
pub(super) fn picture(place: Rect, head: f64, note: f64) -> Rect {
    let gap = GAP / 2.0;
    let top = place.max[1] - head - gap;
    let bottom = place.min[1] + if note > 0.0 { note + gap } else { 0.0 };
    let least = LEAST_PICTURE * place.height();
    let bottom = if top - bottom < least {
        (top - least).max(place.min[1])
    } else {
        bottom
    };
    Rect {
        min: [place.min[0], bottom],
        max: [place.max[0], top.max(bottom + least)],
    }
}

/// A step's picture with room for a detail on its right: the picture's and
/// the detail's.
pub(super) fn with_detail(picture: Rect) -> (Rect, Rect) {
    let split = picture.max[0] - DETAIL_SHARE * picture.width();
    (
        Rect {
            min: picture.min,
            max: [split - GAP / 2.0, picture.max[1]],
        },
        Rect {
            min: [split + GAP / 2.0, picture.min[1]],
            max: picture.max,
        },
    )
}

/// How large a part of the parts page is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Picture {
    /// Its size in the model as its picture sees it, mm.
    pub size: P2,
    /// Drawn at 1:1 where the page has the room.
    pub actual: bool,
}

/// A part's cell on the parts pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placed {
    pub page: usize,
    pub cell: Cell,
    /// None: as it fits the cell.
    pub scale: Option<f64>,
}

/// The letters of a parts page.
const PARTS_TEXT: f64 = 3.2;
/// A parts page's column is about this wide, and a picture this high.
const PARTS_CELL: P2 = [58.0, 40.0];
/// The heading of a parts page: its letters, and what it takes with the
/// line on the actual size under it.
pub(super) const PARTS_HEADING: f64 = 9.0;
const PARTS_HEAD: f64 = 26.0;

/// The parts pages' cells: as many columns as fit, a part drawn at 1:1
/// over as many of them as it needs, on as many pages as it takes.
pub(super) fn parts_pages(page: P2, parts: &[Picture]) -> Vec<Placed> {
    let area = content(page);
    let top = area.max[1] - PARTS_HEAD;
    let columns = ((area.width() / PARTS_CELL[0] + 1e-9) as usize).max(1);
    let column = area.width() / columns as f64;
    let texts = text_room(PARTS_TEXT) + 1.5;
    let mut out: Vec<Placed> = Vec::with_capacity(parts.len());
    let (mut at, mut used, mut y) = (0, 0, top);
    // The parts of the row under way, with their columns and heights.
    let mut row: Vec<(usize, usize, f64, Option<f64>)> = Vec::new();
    let mut flush =
        |row: &mut Vec<(usize, usize, f64, Option<f64>)>, at: &mut usize, y: &mut f64| {
            let Some(height) = row.iter().map(|r| r.2).reduce(f64::max) else {
                return;
            };
            if *y - height < area.min[1] && *y < top {
                *at += 1;
                *y = top;
            }
            for (first, span, _, scale) in row.drain(..) {
                let left = area.min[0] + first as f64 * column;
                let place = Rect {
                    min: [left, *y - height],
                    max: [left + span as f64 * column, *y],
                };
                out.push(Placed {
                    page: *at,
                    cell: cell(place, PARTS_TEXT),
                    scale,
                });
            }
            *y -= height + GAP / 2.0;
        };
    for part in parts {
        // At 1:1, else at the reduction that leaves half the page free.
        let room = Rect {
            min: [0.0; 2],
            max: [area.width() - 3.0, (top - area.min[1]) * 0.6 - texts],
        };
        let actual = part.size[0] <= room.width() && part.size[1] <= room.height();
        let scale = match (part.actual, actual) {
            (false, _) => None,
            (true, true) => Some(1.0),
            (true, false) => Some(reduction(room.fit(part.size))),
        };
        let shown = part.size.map(|v| v * scale.unwrap_or(0.0));
        let span = (((shown[0] + 4.0) / column).ceil() as usize).clamp(1, columns);
        let height = PARTS_CELL[1].max(shown[1] + 2.0) + texts;
        if used + span > columns {
            flush(&mut row, &mut at, &mut y);
            used = 0;
        }
        row.push((used, span, height, scale));
        used += span;
    }
    flush(&mut row, &mut at, &mut y);
    out
}

/// A text's lines no wider than `width` in letters of `height`, split at
/// its spaces; at most `most` lines, the last one ending in `…` when there
/// are more. A word wider than the room stays whole.
pub(super) fn wrapped(text: &str, height: f64, width: f64, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for given in text.lines() {
        let mut line = String::new();
        for word in given.split_whitespace() {
            let longer = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if line.is_empty() || text_width(&longer, height) <= width {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        lines.push(line);
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    lines
}

/// The height of a text of so many lines.
pub(super) fn lines_height(lines: usize, height: f64) -> f64 {
    if lines == 0 {
        0.0
    } else {
        height * (1.0 + LINE * (lines - 1) as f64) + 0.4 * height
    }
}

/// The letters' height at which one line fits a width, `height` at most.
pub(super) fn fitting_height(text: &str, height: f64, width: f64) -> f64 {
    let wide = text_width(text, height);
    if wide <= width {
        height
    } else {
        ((height * width / wide) * 10.0).floor() / 10.0
    }
    .max(3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: P2 = [210.0, 297.0];

    fn apart(a: &Rect, b: &Rect) -> bool {
        (0..2).any(|k| a.max[k] <= b.min[k] + 1e-9 || b.max[k] <= a.min[k] + 1e-9)
    }

    #[test]
    fn the_steps_of_a_page_lie_apart_inside_it() {
        for page in [A4, [297.0, 210.0]] {
            for per_page in [1u8, 2, 4, 6] {
                let slots: Vec<Rect> = (0..usize::from(per_page))
                    .map(|i| slot(page, per_page, i))
                    .collect();
                for (i, a) in slots.iter().enumerate() {
                    assert!(a.min[0] >= 0.0 && a.min[1] >= FOOT - 1e-9);
                    assert!(a.max[0] <= page[0] && a.max[1] <= page[1]);
                    assert!(slots[..i].iter().all(|b| apart(a, b)), "{per_page}");
                }
                // In reading order: the first is the upper left one.
                assert!(slots.iter().all(|s| s.max[1] <= slots[0].max[1] + 1e-9));
            }
        }
    }

    #[test]
    fn a_step_with_many_parts_keeps_room_for_its_picture() {
        for per_page in [1, 2, 4, 6] {
            let place = slot(A4, per_page, 0);
            let sizes = sizes(per_page);
            for count in [1, 3, 9, 30] {
                let (frame, cells) = parts_box(place, 30.0, count, &sizes).unwrap();
                assert_eq!(cells.len(), count);
                let shown = picture(place, frame.height(), 60.0);
                assert!(shown.height() >= LEAST_PICTURE * place.height() - 1e-9);
                assert!(shown.min[1] >= place.min[1] - 1e-9 || count == 30);
            }
        }
        assert!(parts_box(slot(A4, 1, 0), 30.0, 0, &sizes(1)).is_none());
    }

    #[test]
    fn fasteners_are_drawn_at_actual_size_over_the_columns_they_need() {
        let plain = Picture {
            size: [600.0, 400.0],
            actual: false,
        };
        let screw = |length| Picture {
            size: [length, 9.0],
            actual: true,
        };
        let placed = parts_pages(A4, &[plain, screw(20.0), screw(100.0), plain, screw(900.0)]);
        assert_eq!(placed.len(), 5);
        assert_eq!(placed[0].scale, None);
        assert_eq!(placed[1].scale, Some(1.0));
        assert_eq!(placed[2].scale, Some(1.0));
        assert!(placed[2].cell.picture.width() >= 100.0);
        // A threaded rod does not fit the page at 1:1.
        assert_eq!(placed[4].scale, Some(0.1));
        // Many parts take several pages, each cell inside its page.
        let many = parts_pages(A4, &[plain; 40]);
        assert!(many.last().unwrap().page >= 2);
        assert!(many.iter().all(|p| p.cell.name[1] >= FOOT - 1e-9));
        assert_eq!(many.iter().filter(|p| p.page == 0).count() % 3, 0);
    }

    #[test]
    fn scales_are_steady_and_texts_wrap() {
        assert_eq!(steady(0.12345), 0.12);
        assert_eq!(steady(0.1299), 0.12);
        assert_eq!(steady(3.0), 3.0);
        assert_eq!(steady(27.9), 27.0);
        assert_eq!(reduction(0.3), 0.2);
        let lines = wrapped("Tighten only after step 6", 3.5, 25.0, 9);
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), "Tighten only after step 6");
        let cut = wrapped("one two three four five six", 3.5, 12.0, 2);
        assert_eq!(cut.len(), 2);
        assert!(cut[1].ends_with('…'));
        assert!(wrapped("", 3.5, 10.0, 2).len() <= 1);
        assert!(fitting_height("A long name of a design", 14.0, 60.0) < 14.0);
    }
}
