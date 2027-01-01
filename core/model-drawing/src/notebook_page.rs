// SPDX-License-Identifier: MIT
//! A page of the Notebook on a sheet laid out (mitcad#8137): its headings,
//! lines, lists, to-dos with their boxes, tables, code blocks, note boxes and
//! pictures, one under the other in the note's frame, in the drawing's font at
//! the note's text height and style. Lines are broken between words at the
//! frame's width. What does not fit the frame's height is left out from the
//! first line that does not, and [`LaidPage::overflows`] says so.
//!
//! The words come as they are to be read ([`PageContent`]): the caller has
//! written each link by its name and each value as it is now.

use std::collections::BTreeMap;

use super::P2;
use super::sheet::{Anchor, Group, Item, Pen, face_of, text_width_in};
use mitcad_model::CommentStatus;
use mitcad_model::appearance::ImageData;
use mitcad_model::drawing::template_def::{ImageKind, image_kind, image_size};
use mitcad_model::drawing::text_style::TextStyle;
use mitcad_model::notebook::{Block, BlockKind, Span};

/// The pitch of a text's lines per height of capitals (a note's).
const LINE_PITCH: f64 = 1.6;
/// How much of a line is under its baseline, per height of capitals.
const DESCENT: f64 = 0.3;
/// How far a list's text stands in from its sign, per height of capitals.
const HANG: f64 = 1.7;
/// How far each level of a list stands in, per height of capitals.
const INDENT: f64 = 2.0;
/// How wide a sign of a code line's indentation is, per height of capitals.
const CODE_SPACE: f64 = 0.5;
/// How large a picture's pixel is, mm: 96 to an inch, as the page shows it.
const PIXEL: f64 = 25.4 / 96.0;

/// A page's words and pictures as they are now.
#[derive(Debug, Clone, Default)]
pub struct PageContent {
    /// Its blocks; a span that is a picture is an `embed` with the picture's
    /// name as its `address`, every other span only words.
    pub blocks: Vec<Block>,
    pub pictures: BTreeMap<String, ImageData>,
}

/// A page laid out.
#[derive(Debug, Clone)]
pub struct LaidPage {
    /// The group `notebook-page`, `A<id>`.
    pub group: Group,
    /// Whether some of the page did not fit its frame.
    pub overflows: bool,
}

/// Words of one style on a line.
struct Run {
    style: TextStyle,
    text: String,
}

fn width_of(runs: &[Run], height: f64) -> f64 {
    runs.iter()
        .map(|r| text_width_in(&r.text, height, face_of(r.style)))
        .sum()
}

fn push(runs: &mut Vec<Run>, style: TextStyle, c: char) {
    match runs.last_mut() {
        Some(last) if last.style == style => last.text.push(c),
        _ => runs.push(Run {
            style,
            text: c.to_string(),
        }),
    }
}

fn is_picture(span: &Span) -> bool {
    span.embed && span.address.is_some()
}

/// `span`'s style in a text of `style`.
fn style_of(span: &Span, style: TextStyle) -> TextStyle {
    TextStyle {
        bold: style.bold || span.bold,
        italic: style.italic || span.italic,
        underline: style.underline,
    }
}

/// The words of `spans` in lines no wider than `room`: broken where a span
/// has a line end and between words, a word wider than the room between its
/// letters.
fn lines_of(spans: &[Span], height: f64, style: TextStyle, room: f64) -> Vec<Vec<Run>> {
    let mut lines: Vec<Vec<Run>> = vec![Vec::new()];
    let mut word: Vec<Run> = Vec::new();
    let mut spaced = false;
    let place = |word: &mut Vec<Run>, spaced: bool, lines: &mut Vec<Vec<Run>>| {
        if word.is_empty() {
            return;
        }
        let word = std::mem::take(word);
        let line = lines.last_mut().expect("there is always a line");
        let between = match line.last() {
            Some(last) if spaced => text_width_in(" ", height, face_of(last.style)),
            _ => 0.0,
        };
        let wide = width_of(&word, height);
        if !line.is_empty() && width_of(line, height) + between + wide > room + 1e-9 {
            lines.push(Vec::new());
        } else if spaced && let Some(last) = line.last_mut() {
            last.text.push(' ');
        }
        let breaks = wide > room + 1e-9;
        for run in word {
            for c in run.text.chars() {
                let line = lines.last_mut().expect("there is always a line");
                let letter = text_width_in(c.encode_utf8(&mut [0; 4]), height, face_of(run.style));
                if breaks && !line.is_empty() && width_of(line, height) + letter > room + 1e-9 {
                    lines.push(Vec::new());
                }
                push(
                    lines.last_mut().expect("there is always a line"),
                    run.style,
                    c,
                );
            }
        }
    };
    for span in spans {
        let own = style_of(span, style);
        for c in span.text.chars() {
            if c == '\n' {
                place(&mut word, spaced, &mut lines);
                lines.push(Vec::new());
                spaced = false;
            } else if c.is_whitespace() && c != '\u{a0}' {
                place(&mut word, spaced, &mut lines);
                spaced = true;
            } else {
                if word.is_empty() && lines.last().is_some_and(Vec::is_empty) {
                    // No space at the start of a line.
                    spaced = false;
                }
                push(&mut word, own, c);
            }
        }
    }
    place(&mut word, spaced, &mut lines);
    lines
}

/// Plain words as a span.
fn plain(text: impl Into<String>, bold: bool) -> Span {
    Span {
        text: text.into(),
        bold,
        ..Span::default()
    }
}

struct Writer<'a> {
    group: Group,
    pictures: &'a BTreeMap<String, ImageData>,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    /// Where the free room begins.
    y: f64,
    height: f64,
    style: TextStyle,
    full: bool,
}

impl Writer<'_> {
    /// Room of this height, and the free room begins `pitch` lower; its top,
    /// or None when the frame is full.
    fn take(&mut self, high: f64, pitch: f64) -> Option<f64> {
        if self.full || self.y - high < self.bottom - 1e-6 {
            self.full = true;
            return None;
        }
        let top = self.y;
        self.y -= pitch;
        Some(top)
    }

    /// Free room before what comes, not at the top of the frame.
    fn gap(&mut self, high: f64) {
        if self.y < self.top {
            self.y -= high;
        }
    }

    /// A line's words from `x` on.
    fn write(&mut self, runs: Vec<Run>, x: f64, baseline: f64, height: f64) {
        let mut x = x;
        for run in runs {
            let wide = text_width_in(&run.text, height, face_of(run.style));
            self.group.text_in_style(
                [x, baseline],
                height,
                0.0,
                Anchor::Start,
                run.text,
                run.style,
            );
            x += wide;
        }
    }

    /// A block's words and pictures from `left` on; the first line's
    /// baseline, None when it did not fit.
    fn words(&mut self, spans: &[Span], left: f64, height: f64, style: TextStyle) -> Option<f64> {
        let mut first = None;
        let mixed = spans.iter().any(is_picture);
        for part in spans.chunk_by(|a, b| !is_picture(a) && !is_picture(b)) {
            if is_picture(&part[0]) {
                let below = self.picture(&part[0], left);
                first = first.or(below);
                continue;
            }
            for line in lines_of(part, height, style, self.right - left) {
                if mixed && line.is_empty() {
                    continue;
                }
                let Some(top) = self.take(height * (1.0 + DESCENT), height * LINE_PITCH) else {
                    return first;
                };
                first = first.or(Some(top - height));
                self.write(line, left, top - height, height);
            }
        }
        if spans.is_empty() {
            let top = self.take(height * (1.0 + DESCENT), height * LINE_PITCH)?;
            first = Some(top - height);
        }
        first
    }

    /// A picture as large as the page shows it, smaller where the frame is
    /// narrower or lower; one that is not there by its words. The baseline a
    /// sign beside it takes.
    fn picture(&mut self, span: &Span, left: f64) -> Option<f64> {
        let shown = span
            .address
            .as_ref()
            .and_then(|name| self.pictures.get(name))
            .and_then(|data| {
                let bytes = mitcad_model::internal::base64::decode(data.base64()).ok()?;
                let kind = image_kind(&bytes).filter(|k| *k != ImageKind::Svg)?;
                Some((data.clone(), kind, image_size(&bytes, kind)?))
            });
        let Some((data, kind, [wide, high])) = shown else {
            return self.words(
                &[plain(span.text.clone(), false)],
                left,
                self.height,
                self.style,
            );
        };
        let scale = PIXEL
            .min((self.right - left) / wide)
            .min((self.top - self.bottom) / high);
        let size = [wide * scale, high * scale];
        let top = self.take(size[1], size[1] + self.height * (LINE_PITCH - 1.0))?;
        self.group.items.push(Item::Image {
            at: [left, top - size[1]],
            size,
            kind,
            data,
        });
        Some(top - self.height)
    }

    /// A to-do's box on its line: empty, with a question mark while it is to
    /// be checked, ticked when it is done.
    fn todo_box(&mut self, x: f64, baseline: f64, status: CommentStatus) {
        let h = self.height;
        self.group
            .rect(Pen::Thin, [x, baseline], [x + h, baseline + h]);
        match status {
            CommentStatus::Open => {}
            CommentStatus::Addressed => self.group.text(
                [x + h / 2.0, baseline + 0.15 * h],
                0.7 * h,
                0.0,
                Anchor::Middle,
                "?",
            ),
            CommentStatus::Resolved => {
                let corner = [x + 0.42 * h, baseline + 0.2 * h];
                self.group
                    .line(Pen::Thin, [x + 0.2 * h, baseline + 0.45 * h], corner);
                self.group
                    .line(Pen::Thin, corner, [x + 0.82 * h, baseline + 0.82 * h]);
            }
        }
    }

    fn item(&mut self, block: &Block) {
        let h = self.height;
        // Never so far in that no letter has room.
        let most = (self.right - self.left) / 2.0;
        let x = self.left + (block.level as f64 * INDENT * h).min(most);
        let sign = block.number.clone().unwrap_or_else(|| "•".to_owned());
        let hang = match block.kind {
            BlockKind::Todo => HANG * h,
            _ => (HANG * h)
                .max(text_width_in(&sign, h, face_of(self.style)) + 0.5 * h)
                .min(most),
        };
        let Some(baseline) = self.words(&block.spans, x + hang, h, self.style) else {
            return;
        };
        match block.kind {
            BlockKind::Todo => {
                self.todo_box(x, baseline, block.status.unwrap_or(CommentStatus::Open));
            }
            _ => {
                self.group
                    .text_in_style([x, baseline], h, 0.0, Anchor::Start, sign, self.style);
            }
        }
    }

    fn table(&mut self, rows: &[Vec<Vec<Span>>]) {
        let h = self.height;
        let pad = 0.5 * h;
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let head = TextStyle {
            bold: true,
            ..self.style
        };
        let style = |row: usize| if row == 0 { head } else { self.style };
        let own = style_widths(rows, columns, h, &style);
        let room = self.right - self.left - 2.0 * pad * columns as f64;
        let widths = shared_widths(own, room.max(h * columns as f64));
        let mut x = vec![self.left];
        for w in &widths {
            x.push(x[x.len() - 1] + w + 2.0 * pad);
        }
        let ends = [self.left, x[columns]];
        let styles = [head, self.style];
        for (r, row) in rows.iter().enumerate() {
            let style = styles[usize::from(r > 0)];
            let cells: Vec<Vec<Vec<Run>>> = row
                .iter()
                .zip(&widths)
                .map(|(cell, w)| lines_of(cell, h, style, *w))
                .collect();
            let lines = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let high = ((lines - 1) as f64 * LINE_PITCH + 1.0 + DESCENT) * h + 2.0 * pad;
            let Some(top) = self.take(high, high) else {
                break;
            };
            if r == 0 {
                self.group.line(Pen::Thin, [ends[0], top], [ends[1], top]);
            }
            let low = top - high;
            self.group.line(Pen::Thin, [ends[0], low], [ends[1], low]);
            for x in &x {
                self.group.line(Pen::Thin, [*x, low], [*x, top]);
            }
            for (cell, x) in cells.into_iter().zip(&x) {
                for (i, line) in cell.into_iter().enumerate() {
                    let baseline = top - pad - h - i as f64 * h * LINE_PITCH;
                    self.write(line, x + pad, baseline, h);
                }
            }
        }
        self.gap(0.6 * h);
    }

    /// A code block's lines in a frame, each as far in as it is written.
    fn code(&mut self, block: &Block) {
        let h = self.height;
        let pad = 0.5 * h;
        let ends = [self.left, self.right];
        let Some(top) = self.take(2.0 * pad + h * (1.0 + DESCENT), pad) else {
            return;
        };
        for span in &block.spans {
            let line = span.text.trim_start_matches([' ', '\t']);
            let signs: usize = span.text[..span.text.len() - line.len()]
                .chars()
                .map(|c| if c == '\t' { 4 } else { 1 })
                .sum();
            let most = (ends[1] - ends[0]) / 2.0;
            let x = self.left + pad + (signs as f64 * CODE_SPACE * h).min(most);
            let words = [plain(line, false)];
            for line in lines_of(&words, h, self.style, ends[1] - pad - x) {
                let Some(top) = self.take(h * (1.0 + DESCENT), h * LINE_PITCH) else {
                    break;
                };
                self.write(line, x, top - h, h);
            }
        }
        let low = (self.y + (LINE_PITCH - 1.0 - DESCENT) * h - pad).max(self.bottom);
        self.group.rect(Pen::Thin, [ends[0], low], [ends[1], top]);
        self.y = low;
        self.gap(0.6 * h);
    }

    /// The lines of a quotation or a note box beside one line down their
    /// left; a note box's first line is its title.
    fn note(&mut self, blocks: &[Block]) {
        let h = self.height;
        let (left, top) = (self.left + h, self.y);
        let mut low = None;
        for block in blocks {
            let title;
            let (spans, style) = match &block.note {
                Some(kind) => {
                    let bold = TextStyle {
                        bold: true,
                        ..self.style
                    };
                    if block.spans.is_empty() {
                        let mut letters = kind.chars();
                        let first: String = letters
                            .next()
                            .into_iter()
                            .flat_map(char::to_uppercase)
                            .collect();
                        title = [plain(first + letters.as_str(), true)];
                        (title.as_slice(), bold)
                    } else {
                        (block.spans.as_slice(), bold)
                    }
                }
                None => (block.spans.as_slice(), self.style),
            };
            if self.words(spans, left, h, style).is_some() {
                low = Some(self.y + (LINE_PITCH - 1.0 - DESCENT) * h);
            }
        }
        if let Some(low) = low {
            self.group
                .line(Pen::Thick, [self.left, low], [self.left, top]);
        }
    }

    fn block(&mut self, block: &Block, first: bool) {
        let h = self.height;
        match block.kind {
            BlockKind::Blank => self.gap(0.8 * h),
            BlockKind::Heading => {
                if !first {
                    self.gap(0.5 * h);
                }
                let size = match block.level {
                    1 => 1.6 * h,
                    2 => 1.3 * h,
                    _ => h,
                };
                let bold = TextStyle {
                    bold: true,
                    ..self.style
                };
                self.words(&block.spans, self.left, size, bold);
            }
            BlockKind::Paragraph => {
                self.words(&block.spans, self.left, h, self.style);
            }
            BlockKind::ListItem | BlockKind::Todo => self.item(block),
            BlockKind::Table => self.table(&block.rows),
            BlockKind::Code => self.code(block),
            BlockKind::Note => self.note(std::slice::from_ref(block)),
            BlockKind::Rule => {
                if let Some(top) = self.take(h, h * LINE_PITCH) {
                    let y = top - h / 2.0;
                    self.group.line(Pen::Thin, [self.left, y], [self.right, y]);
                }
            }
            BlockKind::Properties => {
                for row in &block.rows {
                    let name = row.first().map(|c| c.as_slice()).unwrap_or_default();
                    // What the page is told, not what it says.
                    if matches!(name, [only] if only.text == "todos") {
                        continue;
                    }
                    let mut spans = name.to_vec();
                    spans.push(plain(": ", false));
                    spans.extend(row.get(1).into_iter().flatten().cloned());
                    self.words(&spans, self.left, h, self.style);
                }
            }
        }
    }
}

/// How wide each column's longest line is.
fn style_widths(
    rows: &[Vec<Vec<Span>>],
    columns: usize,
    height: f64,
    style: &impl Fn(usize) -> TextStyle,
) -> Vec<f64> {
    let mut widths = vec![height; columns];
    for (r, row) in rows.iter().enumerate() {
        for (width, cell) in widths.iter_mut().zip(row) {
            for line in lines_of(cell, height, style(r), f64::INFINITY) {
                *width = width.max(width_of(&line, height));
            }
        }
    }
    widths
}

/// The columns' widths in `room`: their own when they fit; else the narrow
/// ones keep theirs and the others share what is left.
fn shared_widths(own: Vec<f64>, room: f64) -> Vec<f64> {
    if own.iter().sum::<f64>() <= room + 1e-9 {
        return own;
    }
    let mut widths = own.clone();
    let mut open: Vec<usize> = (0..own.len()).collect();
    let mut left = room;
    loop {
        let share = left / open.len() as f64;
        let (fits, wide): (Vec<usize>, Vec<usize>) = open.iter().partition(|i| own[**i] <= share);
        if fits.is_empty() || wide.is_empty() {
            for i in open {
                widths[i] = share;
            }
            return widths;
        }
        left -= fits.iter().map(|i| own[*i]).sum::<f64>();
        open = wide;
    }
}

/// The page in its frame, whose upper left corner is `at`, its text `height`
/// high in `style`.
pub fn lay_out(
    id: u32,
    content: &PageContent,
    at: P2,
    size: P2,
    height: f64,
    style: TextStyle,
) -> LaidPage {
    let mut group = Group::new("notebook-page");
    group.id = Some(format!("A{id}"));
    let mut writer = Writer {
        group,
        pictures: &content.pictures,
        left: at[0],
        right: at[0] + size[0],
        top: at[1],
        bottom: at[1] - size[1],
        y: at[1],
        height,
        style,
        full: false,
    };
    let mut first = true;
    for run in content
        .blocks
        .chunk_by(|a, b| a.kind == BlockKind::Note && b.kind == BlockKind::Note && b.note.is_none())
    {
        if writer.full {
            break;
        }
        if run[0].kind == BlockKind::Note {
            writer.note(run);
        } else {
            writer.block(&run[0], first);
        }
        first = false;
    }
    LaidPage {
        group: writer.group,
        overflows: writer.full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::notebook::blocks;

    fn page(text: &str, size: P2) -> LaidPage {
        let content = PageContent {
            blocks: blocks(text, true),
            pictures: BTreeMap::new(),
        };
        lay_out(7, &content, [10.0, 100.0], size, 3.0, TextStyle::NORMAL)
    }

    fn texts(laid: &LaidPage) -> Vec<(P2, String)> {
        laid.group
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { at, text, .. } => Some((*at, text.trim_end().to_owned())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_kind_of_block_stands_in_the_frame() {
        let laid = page(
            "# Loads\nA **bold** word\n- one\n- [ ] open\n- [x] done\n\n| A | B |\n|---|---|\n\
             | 1 | 2 |\n\n```\nx = 1\n```\n> [!warning] Hot\n> Wait.\n---\nend",
            [80.0, 90.0],
        );
        assert!(!laid.overflows);
        let words: Vec<String> = texts(&laid).into_iter().map(|(_, t)| t).collect();
        for word in [
            "Loads", "bold", "•", "one", "open", "done", "A", "2", "x = 1", "Hot", "end",
        ] {
            assert!(words.iter().any(|w| w == word), "{word}: {words:?}");
        }
        let bounds = crate::annotate::group_bounds(&laid.group);
        assert!(bounds.min[0] >= 10.0 - 1e-6 && bounds.max[0] <= 90.0 + 1e-6);
        assert!(bounds.min[1] >= 10.0 - 1e-6 && bounds.max[1] <= 100.0 + 1e-6);
        // Under each other, none on another.
        let y = |word: &str| {
            texts(&laid)
                .into_iter()
                .find(|(_, t)| t == word)
                .map(|(at, _)| at[1])
                .unwrap()
        };
        assert!(y("Loads") > y("one") && y("one") > y("open") && y("2") > y("x = 1"));
        assert!(y("x = 1") > y("Hot") && y("Hot") > y("end"));
    }

    #[test]
    fn a_line_is_broken_at_the_frame_and_what_does_not_fit_is_told() {
        let text = "a fairly long line of words that goes over the frame's width twice at least";
        let laid = page(text, [40.0, 40.0]);
        assert!(!laid.overflows);
        let lines = texts(&laid);
        assert!(lines.len() > 2, "{lines:?}");
        assert_eq!(
            lines
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            text
        );
        // A word with no room is broken between its letters, none is lost.
        let long = "W".repeat(60);
        let laid = page(&long, [40.0, 60.0]);
        assert_eq!(texts(&laid).iter().map(|(_, t)| t.len()).sum::<usize>(), 60);
        // Too low: the first lines stand, the rest is told.
        let laid = page("one\ntwo\nthree\nfour", [40.0, 10.0]);
        assert!(laid.overflows);
        assert_eq!(texts(&laid).len(), 2);
    }

    #[test]
    fn a_wide_table_shares_the_frame() {
        assert_eq!(shared_widths(vec![10.0, 20.0], 40.0), [10.0, 20.0]);
        assert_eq!(shared_widths(vec![10.0, 90.0], 50.0), [10.0, 40.0]);
        assert_eq!(shared_widths(vec![90.0, 80.0], 50.0), [25.0, 25.0]);
    }
}
