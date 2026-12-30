// SPDX-License-Identifier: MIT
//! A saw plan's work sheets (`saw_plan_def.rs`): a page for each different
//! sheet, the sheet to scale with its long side level, its parts by name
//! and size, what is left over, the measures the fence is set to and the
//! cuts as numbered steps in words. The same pages are shown on the screen
//! and written to the PDF.

use std::f64::consts::FRAC_PI_2;

use super::P2;
use super::annotate_def::AnnotationColor;
use super::saw_plan_def::{SawnOf, SawnPiece};
use super::sheet::{Anchor, Group, Pen, Sheet, text_width};
use super::trim_number;

/// A page: A4 landscape, mm.
pub const PAGE: P2 = [297.0, 210.0];
const MARGIN: f64 = 10.0;
/// Room for the measures left of and below the sheet.
const MEASURES: f64 = 13.0;
const TITLE: f64 = 6.0;
const TEXT: f64 = 3.0;
const SMALL: f64 = 2.2;
/// The least height of a text in a part.
const SMALLEST: f64 = 1.5;
const LINE: f64 = 4.8;
/// The scales a sheet is drawn in, 1 to these.
const SCALES: [f64; 15] = [
    1.0, 2.0, 2.5, 4.0, 5.0, 7.5, 10.0, 12.5, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 100.0,
];
/// A piece left over at least this much of the sheet is worth keeping.
const WORTH_KEEPING: f64 = 0.1;

/// The unit the lengths are written in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lengths {
    pub millimetres: f64,
    pub symbol: &'static str,
}

impl Lengths {
    pub const MM: Self = Self {
        millimetres: 1.0,
        symbol: "mm",
    };

    /// A length without its unit.
    pub fn number(&self, mm: f64) -> String {
        let decimals = if self.millimetres > 1.0 { 3 } else { 1 };
        trim_number(mm / self.millimetres, decimals)
    }

    pub fn text(&self, mm: f64) -> String {
        format!("{} {}", self.number(mm), self.symbol)
    }

    /// `605 × 405`, the way a part lies.
    pub fn size(&self, size: P2) -> String {
        format!("{} × {}", self.number(size[0]), self.number(size[1]))
    }
}

/// A sheet on its page.
#[derive(Debug, Clone, PartialEq)]
pub struct SawPage {
    /// `Sheets 2–4 (3 pcs)`.
    pub title: String,
    /// The material, the sheet and the saw.
    pub info: String,
    /// What else the page says of the plan, on a line of its own; empty
    /// for none.
    pub other: String,
    /// The sheet's shorter and longer side, mm.
    pub size: P2,
    pub trim: f64,
    pub kerf: f64,
    /// A strip left over narrower than this is told by a note, not in the
    /// steps.
    pub narrow: f64,
    /// The sheet inside its trimmed edges.
    pub piece: SawnPiece,
    /// The parts' names by their kind, each with its longer and shorter
    /// side.
    pub kinds: Vec<(String, P2)>,
    /// Whether a part's grain is bound to the sheet's.
    pub grain: bool,
    /// Warnings and hints under the steps.
    pub notes: Vec<String>,
}

/// Each sheet on a page of its own.
pub fn pages(sheets: &[SawPage], lengths: Lengths) -> Vec<Sheet> {
    let total = sheets.len();
    sheets
        .iter()
        .enumerate()
        .map(|(n, s)| page(s, n + 1, total, lengths))
        .collect()
}

/// Whether two pieces are cut the same way, wherever they lie.
fn same_cuts(a: &SawnPiece, b: &SawnPiece) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    if !near(a.size[0], b.size[0]) || !near(a.size[1], b.size[1]) {
        return false;
    }
    match (&a.of, &b.of) {
        (SawnOf::Part(a), SawnOf::Part(b)) => a == b,
        (SawnOf::Waste, SawnOf::Waste) => true,
        (SawnOf::Lengthwise(a), SawnOf::Lengthwise(b)) | (SawnOf::Across(a), SawnOf::Across(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_cuts(a, b))
        }
        _ => false,
    }
}

/// The pieces a piece is cut into and the axis they lie along (0: the
/// sheet's shorter side).
fn cut(piece: &SawnPiece) -> Option<(usize, &[SawnPiece])> {
    match &piece.of {
        SawnOf::Lengthwise(pieces) => Some((0, pieces)),
        SawnOf::Across(pieces) => Some((1, pieces)),
        _ => None,
    }
}

/// The cuts of a sheet in words, in the order they are made.
pub fn steps(page: &SawPage, lengths: Lengths) -> Vec<String> {
    let mut out = Vec::new();
    if page.trim > 0.0 {
        out.push(format!(
            "Trim {} off each edge of the sheet.",
            lengths.text(page.trim)
        ));
    }
    if let SawnOf::Part(kind) = page.piece.of {
        out.push(format!(
            "The whole sheet is one component: {}.",
            page.kinds.get(kind).map_or("", |(name, _)| name)
        ));
        return out;
    }
    let mut level: Vec<(String, &SawnPiece)> = vec![("the sheet".to_owned(), &page.piece)];
    while !level.is_empty() {
        let mut next: Vec<(usize, usize, &SawnPiece)> = Vec::new();
        for (what, piece) in &level {
            let Some((axis, pieces)) = cut(piece) else {
                continue;
            };
            out.push(sentence(what, axis, pieces, page, lengths));
            for inner in pieces.iter().filter(|p| cut(p).is_some()) {
                // One of several alike, cut alike.
                match next
                    .iter_mut()
                    .find(|(a, _, other)| *a == axis && same_cuts(other, inner))
                {
                    Some((_, count, _)) => *count += 1,
                    None => next.push((axis, 1, inner)),
                }
            }
        }
        // How many times each piece of this level is made is told by the
        // piece before it: alike pieces of alike pieces count once.
        let widths: Vec<(usize, f64)> = next.iter().map(|(a, _, p)| (*a, p.size[*a])).collect();
        level = next
            .into_iter()
            .map(|(axis, count, piece)| {
                let width = piece.size[axis];
                let noun = if axis == 0 { "strip" } else { "piece" };
                let size = lengths.text(width);
                let others = widths
                    .iter()
                    .filter(|(a, w)| *a == axis && (w - width).abs() < 1e-6)
                    .count()
                    > 1;
                let what = match (count, others) {
                    (1, false) => format!("the {size} {noun}"),
                    (1, true) => format!("one {size} {noun}"),
                    (2, false) => format!("both {size} {noun}s"),
                    (n, false) => format!("each of the {n} {noun}s of {size}"),
                    (n, true) => format!("{n} of the {size} {noun}s"),
                };
                (what, piece)
            })
            .collect();
    }
    out
}

/// One piece cut into others.
fn sentence(
    what: &str,
    axis: usize,
    pieces: &[SawnPiece],
    page: &SawPage,
    lengths: Lengths,
) -> String {
    // Alike pieces together, in the order they come.
    let mut made: Vec<(u32, f64, Option<usize>)> = Vec::new();
    let mut left: Vec<String> = Vec::new();
    for piece in pieces {
        let length = piece.size[axis];
        let kind = match piece.of {
            SawnOf::Waste => {
                if length >= page.narrow {
                    left.push(lengths.text(length));
                }
                continue;
            }
            SawnOf::Part(kind) => Some(kind),
            _ => None,
        };
        match made
            .iter_mut()
            .find(|(_, l, k)| (*l - length).abs() < 1e-6 && *k == kind)
        {
            Some((count, _, _)) => *count += 1,
            None => made.push((1, length, kind)),
        }
    }
    let made: Vec<String> = made
        .into_iter()
        .map(|(count, length, kind)| {
            let name = kind
                .and_then(|k| page.kinds.get(k))
                .map(|(name, _)| format!(" ({name})"))
                .unwrap_or_default();
            if count == 1 {
                format!("{}{name}", lengths.text(length))
            } else {
                format!("{count} × {}{name}", lengths.text(length))
            }
        })
        .collect();
    let left = if left.is_empty() {
        String::new()
    } else {
        format!("; {} left over", left.join(" and "))
    };
    let (verb, way) = if axis == 0 {
        ("Rip", "lengthwise")
    } else {
        ("Cut", "across")
    };
    format!("{verb} {what} {way} into {}{left}.", made.join(", "))
}

/// How much of a piece its parts take along an axis, with the kerfs between
/// them.
pub fn needed(piece: &SawnPiece, axis: usize, kerf: f64) -> f64 {
    match &piece.of {
        SawnOf::Waste => 0.0,
        SawnOf::Part(_) => piece.size[axis],
        SawnOf::Lengthwise(pieces) | SawnOf::Across(pieces) => {
            let along = cut(piece).is_some_and(|(a, _)| a == axis);
            let taken = pieces
                .iter()
                .map(|p| needed(p, axis, kerf))
                .filter(|taken| *taken > 0.0);
            if along {
                let (count, sum) = taken.fold((0u32, 0.0), |(n, sum), t| (n + 1, sum + t));
                sum + f64::from(count.saturating_sub(1)) * kerf
            } else {
                taken.fold(0.0, f64::max)
            }
        }
    }
}

/// What is over of a sheet along an axis beside its parts and the kerfs
/// between them; none where nothing is cut along it.
pub fn spare(piece: &SawnPiece, axis: usize, kerf: f64) -> Option<f64> {
    fn is_cut(piece: &SawnPiece, axis: usize) -> bool {
        cut(piece).is_some_and(|(a, pieces)| a == axis || pieces.iter().any(|p| is_cut(p, axis)))
    }
    is_cut(piece, axis).then(|| piece.size[axis] - needed(piece, axis, kerf))
}

/// A text cut to a width.
fn fitted(text: &str, height: f64, width: f64) -> String {
    if text_width(text, height) <= width {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while kept.pop().is_some() {
        let short = format!("{}…", kept.iter().collect::<String>().trim_end());
        if text_width(&short, height) <= width {
            return short;
        }
    }
    String::new()
}

/// Lines of at most `width`.
fn wrapped(text: &str, height: f64, width: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if text_width(&longer, height) <= width || line.is_empty() {
            line = longer;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    lines.push(line);
    lines
}

fn colored(class: &'static str, color: AnnotationColor) -> Group {
    let mut group = Group::new(class);
    group.color = Some(color);
    group.text_color = Some(color);
    group
}

/// Lines of text centred in a box on the page, level or, in a narrow
/// upright box, reading upwards; smaller, then fewer, until they fit.
fn label(group: &mut Group, lines: &[String], lo: P2, hi: P2, height: f64) {
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    // Fewer lines: the last one, a size, says the most.
    for from in 0..lines.len() {
        let lines = &lines[from..];
        let wide = lines
            .iter()
            .map(|t| text_width(t, 1.0))
            .fold(1e-9, f64::max);
        let high = 1.6 * lines.len() as f64;
        let level = (0.92 * w / wide).min(0.92 * h / high);
        let upright = (0.92 * h / wide).min(0.92 * w / high);
        let turned = upright > level && level < height;
        let fit = level.max(if turned { upright } else { 0.0 }).min(height);
        if fit < SMALLEST {
            continue;
        }
        for (k, text) in lines.iter().enumerate() {
            let off = 1.6 * fit * ((lines.len() as f64 - 1.0) / 2.0 - k as f64) - fit / 2.0;
            if turned {
                group.text(
                    [middle[0] - off, middle[1]],
                    fit,
                    FRAC_PI_2,
                    Anchor::Middle,
                    text.clone(),
                );
            } else {
                group.text(
                    [middle[0], middle[1] + off],
                    fit,
                    0.0,
                    Anchor::Middle,
                    text.clone(),
                );
            }
        }
        return;
    }
}

/// A measure between two points on a level (`upright` false) or an upright
/// line, its text beside it where there is room.
fn measure(group: &mut Group, from: f64, to: f64, at: f64, upright: bool, text: &str) {
    let point = |along: f64, off: f64| {
        if upright {
            [at + off, along]
        } else {
            [along, at + off]
        }
    };
    group.line(Pen::Thin, point(from, 0.0), point(to, 0.0));
    for end in [from, to] {
        group.line(Pen::Thin, point(end, -1.2), point(end, 1.2));
    }
    let room = (to - from).abs();
    let height = SMALL.min(0.95 * room / text_width(text, 1.0).max(1e-9));
    if height < SMALLEST {
        return;
    }
    let middle = (from + to) / 2.0;
    if upright {
        group.text([at - 0.9, middle], height, FRAC_PI_2, Anchor::Middle, text);
    } else {
        group.text([middle, at + 0.9], height, 0.0, Anchor::Middle, text);
    }
}

fn page(s: &SawPage, number: usize, total: usize, lengths: Lengths) -> Sheet {
    let width = PAGE[0] - 2.0 * MARGIN;
    let mut words: Vec<Vec<String>> = steps(s, lengths)
        .iter()
        .enumerate()
        .map(|(n, step)| wrapped(&format!("{}. {step}", n + 1), TEXT, width))
        .collect();
    words.extend(s.notes.iter().map(|note| wrapped(note, TEXT, width)));
    let rows: usize = words.iter().map(Vec::len).sum();
    // A long list of steps takes smaller letters, at most 40 % of the page.
    let row = LINE.min(0.4 * PAGE[1] / rows.max(1) as f64);
    let text = TEXT * row / LINE;

    let other = if s.other.is_empty() {
        Vec::new()
    } else {
        wrapped(&s.other, TEXT, width)
    };
    let top = PAGE[1] - MARGIN - TITLE - 10.5 - other.len() as f64 * LINE;
    let room = [
        width - MEASURES,
        top - MARGIN - MEASURES - rows as f64 * row - 2.0,
    ];
    // The sheet's long side level.
    let [short, long] = s.size;
    let scale = SCALES
        .into_iter()
        .find(|n| long / n <= room[0] && short / n <= room[1])
        .unwrap_or_else(|| (long / room[0]).max(short / room[1]).max(1.0).ceil());
    let left = MARGIN + MEASURES;
    let to_page = |p: P2| [left + p[1] / scale, top - p[0] / scale];
    let bottom = top - short / scale;
    let right = left + long / scale;

    let mut groups = Vec::new();
    let mut head = Group::new("title-block");
    head.text(
        [MARGIN, PAGE[1] - MARGIN - TITLE],
        TITLE,
        0.0,
        Anchor::Start,
        fitted(&s.title, TITLE, width - 30.0),
    );
    head.text(
        [PAGE[0] - MARGIN, PAGE[1] - MARGIN - TITLE],
        TEXT,
        0.0,
        Anchor::End,
        format!("Page {number}/{total}"),
    );
    let info = format!(
        "{} Scale 1:{}, dimensions {}.",
        s.info,
        trim_number(scale, 1),
        lengths.symbol
    );
    head.text(
        [MARGIN, PAGE[1] - MARGIN - TITLE - 5.5],
        TEXT,
        0.0,
        Anchor::Start,
        fitted(&info, TEXT, width),
    );
    for (k, line) in other.into_iter().enumerate() {
        head.text(
            [
                MARGIN,
                PAGE[1] - MARGIN - TITLE - 5.5 - (k as f64 + 1.0) * LINE,
            ],
            TEXT,
            0.0,
            Anchor::Start,
            line,
        );
    }
    groups.push(head);

    let mut outline = Group::new("view");
    outline.id = Some("sheet".to_owned());
    outline.rect(Pen::Thick, [left, bottom], [right, top]);
    groups.push(outline);

    let leaves = s.piece.leaves();
    let largest = leaves
        .iter()
        .filter(|p| p.of == SawnOf::Waste)
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .filter(|p| p.area() >= WORTH_KEEPING * short * long);
    let mut parts = Group::new("view");
    parts.id = Some("components".to_owned());
    let mut names = Group::new("view-label");
    let mut waste = colored("waste", AnnotationColor::Gray);
    for leaf in &leaves {
        let a = to_page(leaf.at);
        let b = to_page([leaf.at[0] + leaf.size[0], leaf.at[1] + leaf.size[1]]);
        let (lo, hi) = ([a[0], b[1]], [b[0], a[1]]);
        match leaf.of {
            SawnOf::Part(kind) => {
                parts.rect(Pen::Thin, lo, hi);
                let name = s.kinds.get(kind).map_or("", |(name, _)| name.as_str());
                // As it lies: along the sheet's long side first.
                let size = lengths.size([leaf.size[1], leaf.size[0]]);
                label(&mut names, &[name.to_owned(), size], lo, hi, TEXT);
            }
            _ => {
                waste.rect(Pen::Thin, lo, hi);
                let size = lengths.size([leaf.size[1], leaf.size[0]]);
                let said = if largest.is_some_and(|p| std::ptr::eq(*p, *leaf)) {
                    vec!["Left over in one piece:".to_owned(), size]
                } else {
                    vec![format!(
                        "waste {}",
                        lengths.number(leaf.size[0].min(leaf.size[1]))
                    )]
                };
                label(&mut waste, &said, lo, hi, SMALL);
            }
        }
    }
    groups.extend([waste, parts, names]);

    let mut sizes = colored("dimension", AnnotationColor::Blue);
    measure(
        &mut sizes,
        bottom,
        top,
        MARGIN + 3.0,
        true,
        &lengths.number(short),
    );
    measure(
        &mut sizes,
        left,
        right,
        bottom - 10.0,
        false,
        &lengths.number(long),
    );
    let mut along = |piece: &SawnPiece, axis: usize| {
        let Some((_, pieces)) = cut(piece).filter(|(a, _)| *a == axis) else {
            return;
        };
        for p in pieces.iter().filter(|p| p.of != SawnOf::Waste) {
            let a = to_page(p.at);
            let b = to_page([p.at[0] + p.size[0], p.at[1] + p.size[1]]);
            let text = lengths.number(p.size[axis]);
            if axis == 0 {
                measure(&mut sizes, b[1], a[1], left - 3.5, true, &text);
            } else {
                measure(&mut sizes, a[0], b[0], bottom - 4.5, false, &text);
            }
        }
    };
    // The first cuts' measures, and across them those of the piece next to
    // the edge the measures stand at.
    if let Some((axis, pieces)) = cut(&s.piece) {
        along(&s.piece, axis);
        let mut cut_again = pieces.iter().filter(|p| cut(p).is_some());
        let next = if axis == 0 {
            cut_again.next_back()
        } else {
            cut_again.next()
        };
        if let Some(next) = next {
            along(next, 1 - axis);
        }
    }
    groups.push(sizes);

    if s.grain {
        // Along the sheet's long side.
        let mut grain = colored("grain", AnnotationColor::Gray);
        let (y, end) = (top + 1.8, right);
        let start = end - 22.0;
        grain.line(Pen::Thin, [start, y], [end, y]);
        for (tip, back) in [(start, 1.6), (end, -1.6)] {
            grain.line(Pen::Thin, [tip, y], [tip + back, y + 0.7]);
            grain.line(Pen::Thin, [tip, y], [tip + back, y - 0.7]);
        }
        grain.text(
            [start - 1.5, y - SMALL / 2.0],
            SMALL,
            0.0,
            Anchor::End,
            "Grain",
        );
        groups.push(grain);
    }

    let mut list = Group::new("steps");
    let mut y = bottom - MEASURES - row;
    for line in words.iter().flatten() {
        list.text([MARGIN, y], text, 0.0, Anchor::Start, line.clone());
        y -= row;
    }
    groups.push(list);
    Sheet {
        width: PAGE[0],
        height: PAGE[1],
        title: s.title.clone(),
        groups,
        widths: Default::default(),
    }
}

#[cfg(test)]
#[path = "saw_pages_tests.rs"]
mod tests;
