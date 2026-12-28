// SPDX-License-Identifier: MIT
//! What every page of a setup sheet is headed with (mitcad#7224): the
//! design's name and its version, so that an old print is known from a new
//! one beside the program's code.

use super::Document;
use super::setup_sheet::{Words, esc};
use crate::cam::sheet_version::SheetVersion;
use crate::kernel::Kernel;

/// The design a sheet is of, as its pages name it.
pub(crate) struct SheetHead {
    /// The design's name; none for a design without a file.
    pub(super) design: Option<String>,
    /// Its version in the sheet's words.
    version: String,
}

impl SheetHead {
    /// `version`: as the application gives it; without one what the design
    /// itself knows, the day its file was last saved.
    pub(super) fn new<K: Kernel>(
        doc: &Document<K>,
        design: Option<&str>,
        version: Option<&SheetVersion>,
        w: &Words<'_>,
    ) -> SheetHead {
        let version = match version {
            Some(version) => version.clone(),
            None => SheetVersion {
                number: None,
                date: (!doc.is_modified())
                    .then(|| doc.design_statistics().last_saved)
                    .flatten()
                    // `2026-12-26T10:15:00Z`: the day.
                    .and_then(|at| at.split('T').next().map(str::to_owned)),
            },
        };
        SheetHead {
            design: design
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_owned),
            version: version_words(&version, w),
        }
    }

    /// A setup's title: the design's name and the setup's.
    pub(super) fn title(&self, setup: &str) -> String {
        match &self.design {
            Some(design) => format!("{design} - {setup}"),
            None => setup.to_owned(),
        }
    }

    /// The version within a page's heading, beside the program's code.
    pub(super) fn version_in_heading(&self) -> String {
        format!(" <span class=\"version\">{}</span>", esc(&self.version))
    }

    /// The version on a line of its own, for a page without a code.
    pub(super) fn version_line(&self) -> String {
        format!("<p class=\"version\">{}</p>\n", esc(&self.version))
    }

    /// The style that repeats `title`, the program's `code` and the version
    /// at the foot of every sheet of paper the page is printed on.
    pub(super) fn paper_foot(&self, title: &str, code: Option<&str>) -> String {
        let text = [Some(title), code, Some(self.version.as_str())]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        format!(
            "@page{{@bottom-right{{content:\"{}\";font:8pt sans-serif}}}}\n",
            css_text(&text)
        )
    }
}

/// A version in words: its number and day, its day alone, or that the
/// design as it is now is saved nowhere.
fn version_words(version: &SheetVersion, w: &Words<'_>) -> String {
    let date = version
        .date
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    match (version.number, date) {
        (Some(number), Some(date)) => format!("{} {number}, {date}", w.t("Design version")),
        (Some(number), None) => format!("{} {number}", w.t("Design version")),
        (None, Some(date)) => format!("{} {date}", w.t("Design saved on")),
        (None, None) => w.t("Design not saved"),
    }
}

/// Text inside a quoted string of a style sheet in the page: what would
/// end the string or the style is written by its number.
fn css_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' | '\\' | '<' | '>' | '&' => out.push_str(&format!("\\{:x} ", c as u32)),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_in_words() {
        let w = Words::english();
        let words = |number: Option<u32>, date: Option<&str>| {
            version_words(
                &SheetVersion {
                    number,
                    date: date.map(str::to_owned),
                },
                &w,
            )
        };
        assert_eq!(
            words(Some(4), Some("2026-12-20")),
            "Design version 4, 2026-12-20"
        );
        assert_eq!(words(Some(4), None), "Design version 4");
        assert_eq!(
            words(None, Some("2026-12-20")),
            "Design saved on 2026-12-20"
        );
        assert_eq!(words(None, Some(" ")), "Design not saved");
        assert_eq!(words(None, None), "Design not saved");
    }

    #[test]
    fn a_name_cannot_leave_the_style() {
        assert_eq!(
            css_text("A \"1\" </style>\n\\"),
            "A \\22 1\\22  \\3c /style\\3e  \\5c "
        );
    }
}
