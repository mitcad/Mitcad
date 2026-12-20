// SPDX-License-Identifier: MIT
//! The formatting codes of drafting texts (mitcad#4744), read from the DXF
//! reference: a multiline text's (`MTEXT`: `\P` a new paragraph, braces
//! around a format, `\f`/`\F` a font, `\H` a height, `\W` a width factor,
//! `\Q` an oblique angle, `\T` tracking, `\C` a color, `\L`, `\O`, `\K`
//! lines under, over and through, `\S` a stack, `\A` the vertical
//! alignment of stacks, `\p` a paragraph's properties, `\N` a column
//! break, `^I` a tab) and a single-line text's (`TEXT`: `%%u` and `%%o`
//! toggles); both take `%%c`, `%%d`, `%%p`, `%%%`, `%%nnn` and `\U+XXXX`.
//!
//! A paragraph's properties (mitcad#5222) are `\p` followed by its
//! fields, `x` first in the extended form, separated by commas: `i` the
//! first line's indent from the left one (negative for a hanging indent,
//! as a list's markers have), `l` the left indent, `r` the right one, `b`
//! and `a` the space before and after it, `s` its own line spacing (`sa`
//! or `sm` at least, `se` exactly, then the factor), `q` its alignment
//! (`l`, `c`, `r`, `j`, `d`) and `t` its tab stops (`t4,c8,r12,d16`: left,
//! center, right and decimal; `tz` none). Lengths are in heights of the
//! text. They hold for the paragraphs after it until the braces round
//! them close, as the other codes do. A list's markers (`•`, `1.`, `a)`)
//! are the paragraph's own letters before a tab.

use crate::entity::Color;
use crate::text::frame::SpacingStyle;

/// How a piece of a text is written: what its formatting codes set over
/// its text style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    /// `\f` or `\F`: a font of its own (a family or a font file).
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    /// `\H`: the height of its capitals, as a factor of the text's own
    /// height (`\H2x;` is 2, `\H5;` is 5 over the text's).
    pub height: f64,
    /// `\W`: a width factor of its own, over the style's.
    pub width_factor: Option<f64>,
    /// `\Q`: an oblique angle of its own, radians.
    pub oblique: Option<f64>,
    /// `\T`: the space between letters, as a factor (1 none added).
    pub tracking: f64,
    /// `\C`: a color of its own.
    pub color: Option<Color>,
    pub underline: bool,
    pub overline: bool,
    pub strike: bool,
    /// `\A`: how a stack lies on the line: 0 on the baseline, 1 centered
    /// (also when not given), 2 at the capitals' top.
    pub valign: Option<u8>,
}

impl Format {
    /// No formatting of its own: the text's own height and spacing.
    fn base() -> Format {
        Format {
            height: 1.0,
            tracking: 1.0,
            ..Format::default()
        }
    }
}

/// What a stack is (`\S`'s separator).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StackKind {
    /// `/`: a fraction, its parts over and under a horizontal bar.
    #[default]
    Bar,
    /// `#`: a diagonal fraction, its upper part before a slash and its
    /// lower one after it.
    Diagonal,
    /// `^`: a tolerance, its parts one over the other without a bar.
    Tolerance,
}

impl StackKind {
    /// Its separator in the codes.
    pub fn separator(self) -> char {
        match self {
            StackKind::Bar => '/',
            StackKind::Diagonal => '#',
            StackKind::Tolerance => '^',
        }
    }

    fn of(separator: char) -> StackKind {
        match separator {
            '#' => StackKind::Diagonal,
            '^' => StackKind::Tolerance,
            _ => StackKind::Bar,
        }
    }
}

/// `\S`: a stack's parts and kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub top: String,
    pub bottom: String,
    pub kind: StackKind,
}

impl Stack {
    /// Its code's value (`1/2`).
    pub fn code(&self) -> String {
        format!("{}{}{}", self.top, self.kind.separator(), self.bottom)
    }
}

/// A piece of a paragraph in one format.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub format: Format,
    /// `\S`: a stack (a fraction or a tolerance); `text` is its parts as
    /// one line writes them (`1/2`).
    pub stack: Option<Stack>,
}

/// How a paragraph's lines lie across the text's width (`\pxq…;`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphAlign {
    Left,
    Center,
    Right,
}

/// How a tab stop places the letters after the tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabKind {
    /// They start at the stop.
    #[default]
    Left,
    /// They are centered on it.
    Center,
    /// They end at it.
    Right,
    /// Their decimal point is at it.
    Decimal,
}

/// A tab stop: where (in heights of the text, from the column's left
/// side) and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabStop {
    pub at: f64,
    pub kind: TabKind,
}

/// A paragraph's properties (`\p`), lengths in heights of the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphProps {
    /// `i`: the first line's indent from the left one (negative: a
    /// hanging indent).
    pub first: f64,
    /// `l`: the left indent.
    pub left: f64,
    /// `r`: the right indent.
    pub right: f64,
    /// `t`: its tab stops, in order.
    pub tabs: Vec<TabStop>,
    /// `b`: the space before it.
    pub before: f64,
    /// `a`: the space after it.
    pub after: f64,
    /// `s`: its own line spacing: its style and factor.
    pub spacing: Option<(SpacingStyle, f64)>,
}

/// A paragraph: its spans, its alignment when it sets one, its
/// properties, and whether it starts a new column (`\N`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    pub spans: Vec<Span>,
    pub align: Option<ParagraphAlign>,
    pub props: ParagraphProps,
    pub column_break: bool,
}

impl Paragraph {
    /// Its letters without formatting.
    pub fn plain(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// The special characters `%%c` (diameter), `%%d` (degree), `%%p`
/// (plus-minus), `%%%` and `%%nnn` (a character by its number), if `rest`
/// starts with one after `%%`: the character and how many bytes it takes.
fn special(rest: &str) -> Option<(char, usize)> {
    let mut chars = rest.chars();
    match chars.next()? {
        'c' | 'C' => Some(('Ø', 1)),
        'd' | 'D' => Some(('°', 1)),
        'p' | 'P' => Some(('±', 1)),
        '%' => Some(('%', 1)),
        d if d.is_ascii_digit() => {
            let digits: String = rest
                .chars()
                .take(3)
                .take_while(char::is_ascii_digit)
                .collect();
            let c = digits.parse::<u32>().ok().and_then(char::from_u32)?;
            Some((c, digits.len()))
        }
        _ => None,
    }
}

/// A `\U+XXXX` escape at the start of `rest` (after the backslash).
fn unicode(rest: &str) -> Option<(char, usize)> {
    let hex = rest.strip_prefix("U+")?.get(..4)?;
    let c = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?;
    Some((c, 6))
}

/// A single-line text's pieces: its letters with the specials replaced,
/// split where `%%u` and `%%o` turn underlining and overlining on or off.
pub fn parse_line(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut format = Format::base();
    let mut current = String::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if let Some(after) = rest.strip_prefix("%%") {
            let toggle = after.chars().next().map(|c| c.to_ascii_lowercase());
            if matches!(toggle, Some('u' | 'o')) {
                if !current.is_empty() {
                    spans.push(Span {
                        text: std::mem::take(&mut current),
                        format: format.clone(),
                        stack: None,
                    });
                }
                if toggle == Some('u') {
                    format.underline = !format.underline;
                } else {
                    format.overline = !format.overline;
                }
                i += 3;
                continue;
            }
            if let Some((c, used)) = special(after) {
                current.push(c);
                i += 2 + used;
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('\\')
            && let Some((c, used)) = unicode(after)
        {
            current.push(c);
            i += 1 + used;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        current.push(c);
        i += c.len_utf8();
    }
    if !current.is_empty() || spans.is_empty() {
        spans.push(Span {
            text: current,
            format,
            stack: None,
        });
    }
    spans
}

/// The value of a code up to its `;` (or the text's end), and the bytes
/// it takes with the `;`.
fn value(rest: &str) -> (&str, usize) {
    match rest.find(';') {
        Some(end) => (&rest[..end], end + 1),
        None => (rest, rest.len()),
    }
}

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A `\f` font's value: `Family|b1|i0|c0|p34`.
fn font_value(value: &str, format: &mut Format) {
    let mut parts = value.split('|');
    let name = parts.next().unwrap_or("").trim();
    format.font = (!name.is_empty()).then(|| name.to_string());
    for part in parts {
        let mut chars = part.chars();
        match (chars.next(), chars.as_str().trim()) {
            (Some('b'), v) => format.bold = v == "1",
            (Some('i'), v) => format.italic = v == "1",
            _ => {}
        }
    }
}

/// A paragraph's alignment from a `\p` alignment field's letter.
fn align_of(letter: Option<char>) -> Option<ParagraphAlign> {
    match letter? {
        'l' | 'j' | 'd' => Some(ParagraphAlign::Left),
        'c' => Some(ParagraphAlign::Center),
        'r' => Some(ParagraphAlign::Right),
        _ => None,
    }
}

/// A tab stop's field (`4`, `c8`, `r12`, `d16`).
fn tab_stop(field: &str) -> Option<TabStop> {
    let (kind, at) = match field.chars().next()? {
        'c' => (TabKind::Center, &field[1..]),
        'r' => (TabKind::Right, &field[1..]),
        'd' => (TabKind::Decimal, &field[1..]),
        'l' => (TabKind::Left, &field[1..]),
        _ => (TabKind::Left, field),
    };
    let at = number(at).filter(|v| *v >= 0.0)?;
    Some(TabStop { at, kind })
}

/// A `\p` value's fields into a paragraph's properties and alignment;
/// the fields it does not name keep their values.
fn paragraph_value(value: &str, props: &mut ParagraphProps, align: &mut Option<ParagraphAlign>) {
    let fields = value.strip_prefix('x').unwrap_or(value);
    let mut tabs = false;
    for field in fields.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        let mut chars = field.chars();
        let head = chars.next().unwrap_or(' ');
        let rest = chars.as_str();
        // After `t` the fields are tab stops (`r12` a right one, not the
        // right indent) until one that is no stop.
        if tabs && let Some(stop) = tab_stop(field) {
            props.tabs.push(stop);
            continue;
        }
        tabs = false;
        match head {
            'i' => props.first = number(rest).unwrap_or(0.0),
            'l' => props.left = number(rest).unwrap_or(0.0).max(0.0),
            'r' => props.right = number(rest).unwrap_or(0.0).max(0.0),
            'b' => props.before = number(rest).unwrap_or(0.0).max(0.0),
            'a' => props.after = number(rest).unwrap_or(0.0).max(0.0),
            'q' => *align = align_of(rest.chars().next()),
            's' => {
                let (style, factor) = match rest.chars().next() {
                    Some('e') => (SpacingStyle::Exactly, &rest[1..]),
                    Some('a' | 'm') => (SpacingStyle::AtLeast, &rest[1..]),
                    _ => (SpacingStyle::AtLeast, rest),
                };
                props.spacing = number(factor).filter(|f| *f > 0.0).map(|f| (style, f));
            }
            't' => {
                props.tabs.clear();
                if rest != "z" {
                    tabs = true;
                    props.tabs.extend(tab_stop(rest));
                }
            }
            _ => {}
        }
    }
    props
        .tabs
        .sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
}

/// What braces keep and give back: the format and the paragraph
/// properties.
#[derive(Clone)]
struct State {
    format: Format,
    props: ParagraphProps,
    align: Option<ParagraphAlign>,
}

/// A multiline text's paragraphs with their spans (newlines are new
/// paragraphs too, as an editor types them; `\N` starts a paragraph in
/// the next column).
pub fn parse_mtext(text: &str) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = vec![Paragraph::default()];
    let mut stack: Vec<State> = Vec::new();
    let mut state = State {
        format: Format::base(),
        props: ParagraphProps::default(),
        align: None,
    };
    let mut current = String::new();
    // Ends the span being written in the current format.
    fn flush(paragraphs: &mut [Paragraph], current: &mut String, format: &Format) {
        if current.is_empty() {
            return;
        }
        if let Some(p) = paragraphs.last_mut() {
            p.spans.push(Span {
                text: std::mem::take(current),
                format: format.clone(),
                stack: None,
            });
        }
    }
    // A new paragraph with the properties that hold.
    fn new_paragraph(paragraphs: &mut Vec<Paragraph>, state: &State, column_break: bool) {
        paragraphs.push(Paragraph {
            spans: Vec::new(),
            align: state.align,
            props: state.props.clone(),
            column_break,
        });
    }
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        match c {
            '{' => {
                flush(&mut paragraphs, &mut current, &state.format);
                stack.push(state.clone());
                i += 1;
            }
            '}' => {
                flush(&mut paragraphs, &mut current, &state.format);
                state = stack.pop().unwrap_or_else(|| State {
                    format: Format::base(),
                    props: ParagraphProps::default(),
                    align: None,
                });
                i += 1;
            }
            '\n' => {
                flush(&mut paragraphs, &mut current, &state.format);
                new_paragraph(&mut paragraphs, &state, false);
                i += 1;
            }
            '\r' => i += 1,
            '^' if rest.starts_with("^I") => {
                current.push('\t');
                i += 2;
            }
            '%' if rest.starts_with("%%") => match special(&rest[2..]) {
                Some((s, used)) => {
                    current.push(s);
                    i += 2 + used;
                }
                None => {
                    current.push('%');
                    i += 1;
                }
            },
            '\\' => {
                let after = &rest[1..];
                let Some(code) = after.chars().next() else {
                    current.push('\\');
                    i += 1;
                    continue;
                };
                let body = &after[code.len_utf8()..];
                let mut used = 1 + code.len_utf8();
                match code {
                    'P' | 'X' | 'N' => {
                        flush(&mut paragraphs, &mut current, &state.format);
                        new_paragraph(&mut paragraphs, &state, code == 'N');
                    }
                    '\\' | '{' | '}' => current.push(code),
                    '~' => current.push('\u{a0}'),
                    'U' => match unicode(after) {
                        Some((u, n)) => {
                            current.push(u);
                            used = 1 + n;
                        }
                        None => current.push('U'),
                    },
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => {
                        flush(&mut paragraphs, &mut current, &state.format);
                        let on = code.is_ascii_uppercase();
                        match code.to_ascii_uppercase() {
                            'L' => state.format.underline = on,
                            'O' => state.format.overline = on,
                            _ => state.format.strike = on,
                        }
                    }
                    'f' | 'F' | 'H' | 'h' | 'W' | 'w' | 'Q' | 'q' | 'T' | 't' | 'C' | 'c' | 'A'
                    | 'a' | 'p' => {
                        let (v, n) = value(body);
                        used += n;
                        if code != 'p' {
                            flush(&mut paragraphs, &mut current, &state.format);
                        }
                        let format = &mut state.format;
                        match code {
                            'f' | 'F' => font_value(v, format),
                            'H' | 'h' => {
                                if let Some(factor) = v.strip_suffix(['x', 'X']).and_then(number) {
                                    format.height *= factor;
                                } else if let Some(h) = number(v) {
                                    // An absolute height, kept as a factor
                                    // of the text's own: marked negative.
                                    format.height = -h;
                                }
                            }
                            'W' | 'w' => {
                                let v = v.strip_suffix(['x', 'X']).unwrap_or(v);
                                format.width_factor = number(v).filter(|w| *w > 0.0);
                            }
                            'Q' | 'q' => format.oblique = number(v).map(f64::to_radians),
                            'T' | 't' => {
                                let v = v.strip_suffix(['x', 'X']).unwrap_or(v);
                                format.tracking = number(v).filter(|t| *t > 0.0).unwrap_or(1.0);
                            }
                            'A' | 'a' => {
                                format.valign = number(v)
                                    .map(|a| a as i64)
                                    .filter(|a| (0..=2).contains(a))
                                    .map(|a| a as u8);
                            }
                            'C' => {
                                format.color = number(v).and_then(|i| match i as i64 {
                                    0 => Some(Color::ByBlock),
                                    256 => Some(Color::ByLayer),
                                    i @ 1..=255 => Some(Color::Index(i as u8)),
                                    _ => None,
                                });
                            }
                            'c' => {
                                // A true color: its red, green and blue
                                // as one number, red the lowest byte.
                                format.color = number(v).map(|n| {
                                    let n = n as u32;
                                    Color::Rgb([
                                        (n & 0xFF) as u8,
                                        ((n >> 8) & 0xFF) as u8,
                                        ((n >> 16) & 0xFF) as u8,
                                    ])
                                });
                            }
                            'p' => {
                                paragraph_value(v, &mut state.props, &mut state.align);
                                if let Some(p) = paragraphs.last_mut() {
                                    p.props = state.props.clone();
                                    p.align = state.align;
                                }
                            }
                            _ => {}
                        }
                    }
                    'S' => {
                        let (v, n) = value(body);
                        used += n;
                        flush(&mut paragraphs, &mut current, &state.format);
                        let split = v.find(['^', '/', '#']).unwrap_or(v.len());
                        let top = v[..split].trim_end().to_string();
                        let bottom = v.get(split + 1..).unwrap_or("").trim().to_string();
                        let separator = v[split..].chars().next().unwrap_or('/');
                        let shown = if separator == '^' {
                            format!("{top} {bottom}")
                        } else {
                            format!("{top}/{bottom}")
                        };
                        if let Some(p) = paragraphs.last_mut() {
                            p.spans.push(Span {
                                text: shown.trim().to_string(),
                                format: state.format.clone(),
                                stack: Some(Stack {
                                    top,
                                    bottom,
                                    kind: StackKind::of(separator),
                                }),
                            });
                        }
                    }
                    other => {
                        // Not a code: the letters as they are.
                        current.push('\\');
                        current.push(other);
                    }
                }
                i += used;
            }
            _ => {
                current.push(c);
                i += c.len_utf8();
            }
        }
    }
    flush(&mut paragraphs, &mut current, &state.format);
    paragraphs
}

/// A multiline text's letters: its paragraphs as lines, without codes.
pub fn plain_mtext(text: &str) -> String {
    parse_mtext(text)
        .iter()
        .map(Paragraph::plain)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text typed in an editor as a multiline text keeps it: its new lines as
/// paragraphs (`\P`), its own backslashes and braces as they were typed
/// only where they start no code.
pub fn typed_to_mtext(typed: &str) -> String {
    typed.replace("\r\n", "\n").replace('\n', "\\P")
}

/// A multiline text as an editor shows it: its paragraphs on lines, its
/// other codes as they are.
pub fn mtext_to_typed(text: &str) -> String {
    text.replace("\\P", "\n")
}
