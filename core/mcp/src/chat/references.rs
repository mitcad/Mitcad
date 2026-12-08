// SPDX-License-Identifier: MIT
//! References of the user's own that are no PNG or JPEG pictures
//! (mitcad#3550): a WebP photo, an SVG drawing and chosen pages of a PDF
//! file attached in the chat panel. The panel decodes or renders each one
//! into a PNG or JPEG picture (`app/agent/ChatReferences.cpp`), which then
//! goes as any attached picture, within the limits of [`super::pictures`].
//! This module holds the limits of the files and of their conversion, and
//! reads the pages the user chose of a PDF file (the op
//! `reference_pages`):
//!
//! | limit | value |
//! |---|---|
//! | a WebP, SVG or PDF file's size | [`MAX_REFERENCE_FILE_BYTES`] (32 MiB), checked before it is read |
//! | a WebP's pixels | [`MAX_REFERENCE_DECODE_PIXELS`], read from its header before it is decoded |
//! | an SVG drawing's or a PDF page's resolution | [`REFERENCE_DPI`] dots per inch |
//! | a converted picture's longer side | at most [`REFERENCE_SIDE`] pixels; a drawing at least [`REFERENCE_MIN_SIDE`] |
//!
//! A converted picture is PNG, or JPEG when the PNG would be larger than a
//! picture may be.

use serde_json::{Value, json};

/// The most bytes a WebP, SVG or PDF file may have: a larger one is not
/// read at all.
pub const MAX_REFERENCE_FILE_BYTES: usize = 32 << 20;
/// The most pixels (width times height) a WebP may have to be decoded.
pub const MAX_REFERENCE_DECODE_PIXELS: u64 = 64_000_000;
/// The resolution an SVG drawing or a PDF page is rendered at, in dots per
/// inch: 2.5 mm text is about 20 pixels high.
pub const REFERENCE_DPI: u64 = 200;
/// The most pixels a converted picture's longer side has: a larger photo
/// is scaled down, a larger drawing rendered at a lower resolution.
pub const REFERENCE_SIDE: u64 = 4096;
/// The fewest pixels a rendered drawing's longer side has: a drawing whose
/// size says it is small is rendered larger, so that its text stays
/// legible.
pub const REFERENCE_MIN_SIDE: u64 = 1600;

/// The limits as the op `pictures_check` lists them beside the pictures'.
pub fn limits() -> Value {
    json!({
        "reference_bytes": MAX_REFERENCE_FILE_BYTES,
        "reference_pixels": MAX_REFERENCE_DECODE_PIXELS,
        "reference_dpi": REFERENCE_DPI,
        "reference_side": REFERENCE_SIDE,
        "reference_min_side": REFERENCE_MIN_SIDE,
    })
}

/// Why the pages typed for a PDF file cannot be attached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PagesProblem {
    /// Nothing but separators was typed.
    NoPages,
    /// A part that is neither a page number nor a range of them.
    Syntax { part: String },
    /// A page the file does not have (pages count from 1).
    OutOfRange { page: usize, count: usize },
    /// More pages than the message has room for.
    TooMany { pages: usize, free: usize },
}

impl PagesProblem {
    pub fn to_json(&self) -> Value {
        match self {
            PagesProblem::NoPages => json!({"problem": "no_pages"}),
            PagesProblem::Syntax { part } => json!({"problem": "syntax", "part": part}),
            PagesProblem::OutOfRange { page, count } => {
                json!({"problem": "out_of_range", "page": page, "count": count})
            }
            PagesProblem::TooMany { pages, free } => {
                json!({"problem": "too_many", "pages": pages, "free": free})
            }
        }
    }
}

/// The pages `text` names of a file of `count` pages, in the order typed,
/// each once: page numbers and ranges (`1, 3-5`; an en dash too, a range
/// may run down) between commas, semicolons or spaces. At most `free`
/// pages: the pictures the message still has room for.
pub fn pages(text: &str, count: usize, free: usize) -> Result<Vec<usize>, PagesProblem> {
    let mut chosen: Vec<usize> = Vec::new();
    let normalized = text.replace(['\u{2013}', '\u{2014}'], "-");
    // "3 - 5" is one range: the spaces around a dash go.
    let mut compact = String::with_capacity(normalized.len());
    for (index, part) in normalized.split('-').enumerate() {
        if index == 0 {
            compact.push_str(part.trim_end());
        } else {
            compact.push('-');
            compact.push_str(part.trim_start());
        }
    }
    for part in compact
        .split([',', ';', ' ', '\t', '\n'])
        .filter(|part| !part.is_empty())
    {
        let syntax = || PagesProblem::Syntax {
            part: crate::echoed(part).into_owned(),
        };
        let number = |piece: &str| -> Result<usize, PagesProblem> {
            if piece.is_empty() || !piece.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(syntax());
            }
            piece.parse::<usize>().map_err(|_| syntax())
        };
        let (first, last) = match part.split_once('-') {
            Some((from, to)) => (number(from)?, number(to)?),
            None => {
                let page = number(part)?;
                (page, page)
            }
        };
        for page in [first, last] {
            if page == 0 || page > count {
                return Err(PagesProblem::OutOfRange { page, count });
            }
        }
        let range: Box<dyn Iterator<Item = usize>> = if first <= last {
            Box::new(first..=last)
        } else {
            Box::new((last..=first).rev())
        };
        for page in range {
            if !chosen.contains(&page) {
                chosen.push(page);
                if chosen.len() > free {
                    // Counted no further: the whole choice is too long.
                    return Err(PagesProblem::TooMany {
                        pages: chosen.len().max(first.abs_diff(last) + 1),
                        free,
                    });
                }
            }
        }
    }
    if chosen.is_empty() {
        return Err(PagesProblem::NoPages);
    }
    Ok(chosen)
}

/// The op `reference_pages`: `text` (what the user typed), `count` (the
/// file's pages), `free` (pictures the message still has room for) → `ok`,
/// `pages` (from 1, in the order typed); or `ok: false` with the problem
/// ([`PagesProblem::to_json`]).
pub fn pages_request(request: &Value) -> Value {
    let text = request
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let number = |key: &str| {
        request
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0)
    };
    match pages(text, number("count"), number("free")) {
        Ok(pages) => json!({"ok": true, "pages": pages}),
        Err(problem) => {
            let mut answer = problem.to_json();
            answer["ok"] = json!(false);
            answer
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_ranges_in_the_order_typed() {
        assert_eq!(pages("1", 4, 10), Ok(vec![1]));
        assert_eq!(pages("1, 3-4", 4, 10), Ok(vec![1, 3, 4]));
        assert_eq!(pages(" 3 - 4 ;1 ", 4, 10), Ok(vec![3, 4, 1]));
        assert_eq!(pages("2\u{2013}4", 4, 10), Ok(vec![2, 3, 4]));
        assert_eq!(pages("4-2", 4, 10), Ok(vec![4, 3, 2]));
        // Each page once, where it came first.
        assert_eq!(pages("2, 1-3", 4, 10), Ok(vec![2, 1, 3]));
    }

    #[test]
    fn what_cannot_be_attached_is_named() {
        assert_eq!(pages("", 4, 10), Err(PagesProblem::NoPages));
        assert_eq!(pages(" , ;", 4, 10), Err(PagesProblem::NoPages));
        assert_eq!(
            pages("1, x", 4, 10),
            Err(PagesProblem::Syntax {
                part: "x".to_owned()
            })
        );
        assert_eq!(
            pages("1-", 4, 10),
            Err(PagesProblem::Syntax {
                part: "1-".to_owned()
            })
        );
        assert_eq!(
            pages("1-2-3", 4, 10),
            Err(PagesProblem::Syntax {
                part: "1-2-3".to_owned()
            })
        );
        assert_eq!(
            pages("+2", 4, 10),
            Err(PagesProblem::Syntax {
                part: "+2".to_owned()
            })
        );
        assert_eq!(
            pages("0", 4, 10),
            Err(PagesProblem::OutOfRange { page: 0, count: 4 })
        );
        assert_eq!(
            pages("2-5", 4, 10),
            Err(PagesProblem::OutOfRange { page: 5, count: 4 })
        );
        assert_eq!(
            pages("99999999999999999999999", 4, 10),
            Err(PagesProblem::Syntax {
                part: "99999999999999999999999".to_owned()
            })
        );
        // A long range is refused without going through it.
        assert_eq!(
            pages("1-1000000", 1_000_000, 3),
            Err(PagesProblem::TooMany {
                pages: 1_000_000,
                free: 3
            })
        );
        assert_eq!(pages("1-3", 9, 3), Ok(vec![1, 2, 3]));
        assert_eq!(
            pages("1, 2, 3, 4", 9, 3),
            Err(PagesProblem::TooMany { pages: 4, free: 3 })
        );
        assert_eq!(
            pages("1", 9, 0),
            Err(PagesProblem::TooMany { pages: 1, free: 0 })
        );
    }

    #[test]
    fn the_op_answers_the_pages_or_the_problem() {
        let answer = pages_request(&json!({"text": "3, 1", "count": 3, "free": 9}));
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["pages"], json!([3, 1]));
        let refused = pages_request(&json!({"text": "4", "count": 3, "free": 9}));
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["problem"], "out_of_range");
        assert_eq!(refused["page"], 4);
        assert_eq!(refused["count"], 3);
        let many = pages_request(&json!({"text": "1-3", "count": 3, "free": 2}));
        assert_eq!(many["problem"], "too_many");
        assert_eq!(many["free"], 2);
    }

    #[test]
    fn the_limits_are_listed() {
        let limits = limits();
        assert_eq!(limits["reference_bytes"], MAX_REFERENCE_FILE_BYTES);
        assert_eq!(limits["reference_pixels"], MAX_REFERENCE_DECODE_PIXELS);
        assert_eq!(limits["reference_dpi"], REFERENCE_DPI);
        assert_eq!(limits["reference_side"], REFERENCE_SIDE);
        assert_eq!(limits["reference_min_side"], REFERENCE_MIN_SIDE);
        // A converted picture fits the pictures' own side limit.
        const _: () = assert!(REFERENCE_SIDE <= super::super::pictures::MAX_PICTURE_SIDE);
        const _: () = assert!(REFERENCE_MIN_SIDE <= REFERENCE_SIDE);
    }
}
