// SPDX-License-Identifier: MIT
//! Assembly instructions (mitcad#7285): what a drawing made from an
//! exploded view as a picture manual keeps, so that its pages can follow
//! the design and the exploded view.
//!
//! The drawing is an ordinary one: its pages are its sheets, their
//! pictures base and detail views, their texts sheet notes. The drawing
//! keeps what it was made with ([`Instructions`]), and each page what of
//! it the program made ([`InstructionPage`]) as it was made last: an item
//! that is still so follows the design, one the user moved, scaled, turned
//! or wrote anew keeps what they gave it, and one they deleted stays
//! deleted. What a page holds besides is the user's own. The pages are
//! brought up to date in the command that changes the design or the
//! exploded view, in its own undo step
//! (`model-api/src/assembly_instructions.rs`).

use serde::{Deserialize, Serialize};

use super::def::{SubjectBody, ViewKind};
use super::{Orientation, P2, SheetSize};

/// How many steps a page can show.
pub const STEPS_PER_PAGE: [u8; 4] = [1, 2, 4, 6];
/// The longest text of the pages' words, in characters.
const MAX_WORD: usize = 200;

fn one() -> u8 {
    1
}

fn is_one(value: &u8) -> bool {
    *value == 1
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// The words of the pages' texts, in the language the drawing was made in:
/// the application gives them in its own. `{n}` stands for the number, the
/// count or the scale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstructionWords {
    /// Over a step: `Step {n}`.
    pub step: String,
    /// Over the parts page: `Parts needed`.
    pub parts: String,
    /// At a page's foot: `Page {n}`.
    pub page: String,
    /// How many of a part: `{n} x`.
    pub count: String,
    /// A part's number in the Bill of Materials: `No. {n}`.
    pub number: String,
    /// On a parts page with fasteners: they are drawn at 1:1.
    pub actual_size: String,
    /// Under a fastener too large for the page at 1:1: `Scale {n}`.
    pub scale: String,
    /// The cover's name among the sheets: `Cover`.
    pub cover: String,
}

impl Default for InstructionWords {
    fn default() -> Self {
        Self {
            step: "Step {n}".to_owned(),
            parts: "Parts needed".to_owned(),
            page: "Page {n}".to_owned(),
            count: "{n} x".to_owned(),
            number: "No. {n}".to_owned(),
            actual_size: "Fasteners are drawn at actual size (1:1): lay yours on the page to \
                          tell them apart"
                .to_owned(),
            scale: "Scale {n}".to_owned(),
            cover: "Cover".to_owned(),
        }
    }
}

impl InstructionWords {
    /// A word with its number.
    pub fn with(word: &str, n: impl std::fmt::Display) -> String {
        word.replace("{n}", &n.to_string())
    }

    fn check(&self) -> Result<(), String> {
        for (word, numbered) in [
            (&self.step, true),
            (&self.parts, false),
            (&self.page, true),
            (&self.count, true),
            (&self.number, true),
            (&self.actual_size, false),
            (&self.scale, true),
            (&self.cover, false),
        ] {
            if word.trim().is_empty() {
                return Err("a text of the instructions' pages is empty".to_owned());
            }
            if word.chars().count() > MAX_WORD {
                return Err(format!(
                    "a text of the instructions' pages has at most {MAX_WORD} characters"
                ));
            }
            if numbered && !word.contains("{n}") {
                return Err(format!(
                    "the text “{word}” has no place for its number, {{n}}"
                ));
            }
        }
        Ok(())
    }
}

/// What a drawing of assembly instructions was made with, and what of the
/// design it knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instructions {
    /// The explode view, by its name; it follows a rename.
    pub explode: String,
    /// The size and the orientation a new page gets.
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: SheetSize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub orientation: Orientation,
    /// 1, 2, 4 or 6 ([`STEPS_PER_PAGE`]).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub steps_per_page: u8,
    /// Off too once the user deleted the pages.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub parts_page: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub cover: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub words: InstructionWords,
    /// The steps that got a page, by their identities: one of them on no
    /// page is one whose page the user deleted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u32>,
    /// The bodies the pages show: those shown in the 3D view when they
    /// were made, and those shown since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<SubjectBody>,
    /// Of them, those added to the design after the pages were made that no
    /// step moves: shown in place from the start, and told so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced: Vec<SubjectBody>,
    /// Bodies of the design the 3D view hid when the pages were made, or
    /// when they were added: left out until a step moves them, so that
    /// showing one for a moment does not bring it to the pages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<SubjectBody>,
}

impl Instructions {
    pub fn check(&self) -> Result<(), String> {
        if self.explode.trim().is_empty() {
            return Err("assembly instructions need an exploded view".to_owned());
        }
        if !STEPS_PER_PAGE.contains(&self.steps_per_page) {
            return Err("a page of assembly instructions shows 1, 2, 4 or 6 steps".to_owned());
        }
        self.words.check()
    }
}

/// What a page of assembly instructions is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    Cover,
    Parts,
    Steps,
}

impl PageKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Parts => "parts",
            Self::Steps => "steps",
        }
    }
}

/// A view the program made on a page, as it made it last: a value of the
/// view that is another now is the user's and stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeView {
    /// What of the page it is: `cover`, `part/C3`, `step/4`,
    /// `step/4/detail`, `step/4/part/C3`.
    pub key: String,
    /// The view; gone from the sheet, the user deleted it.
    pub id: u32,
    pub kind: ViewKind,
    pub place: P2,
    pub scale: f64,
    /// The user gave it a direction (a detail its circle) of their own,
    /// which `kind` then is: it is placed and scaled for that one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub turned: bool,
}

/// A text the program made on a page, as it made it last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeText {
    /// What of the page it is, as a view's: `page`, `cover/name`,
    /// `step/4/number`, `step/4/note`, `part/C3/name`, …
    pub key: String,
    /// The note; gone from the sheet, the user deleted it.
    pub id: u32,
    pub text: String,
    pub at: P2,
    pub height: f64,
}

/// What of a sheet the program made as a page of assembly instructions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstructionPage {
    pub kind: PageKind,
    /// The name its sheet was given last: another one is the user's.
    pub name: String,
    /// A step page's steps, by their identities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<MadeView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<MadeText>,
    /// The boxes round what each step adds, by their lower left and upper
    /// right corners: drawn with the sheet, thin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<[P2; 2]>,
    /// Its steps are gone from the exploded view: it stays for what the
    /// user added to it, until they delete it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub gone: bool,
}

impl InstructionPage {
    pub fn new(kind: PageKind, steps: Vec<u32>) -> Self {
        Self {
            kind,
            name: String::new(),
            steps,
            views: Vec::new(),
            texts: Vec::new(),
            boxes: Vec::new(),
            gone: false,
        }
    }

    /// Whether the program made the view `id`.
    pub fn made_view(&self, id: u32) -> bool {
        self.views.iter().any(|v| v.id == id)
    }

    /// Whether the program made the note `id`.
    pub fn made_text(&self, id: u32) -> bool {
        self.texts.iter().any(|t| t.id == id)
    }

    pub fn check(&self) -> Result<(), String> {
        let numbers = self
            .boxes
            .iter()
            .flatten()
            .chain(self.views.iter().map(|v| &v.place))
            .chain(self.texts.iter().map(|t| &t.at))
            .flatten();
        if numbers.into_iter().any(|v| !v.is_finite()) {
            return Err("a place on a page of the instructions is not a number".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_take_their_number_and_are_checked() {
        let words = InstructionWords::default();
        assert_eq!(InstructionWords::with(&words.step, 3), "Step 3");
        words.check().unwrap();
        let bad = InstructionWords {
            count: "times".to_owned(),
            ..InstructionWords::default()
        };
        assert!(bad.check().unwrap_err().contains("{n}"));
        // Words of a language are read over the English ones.
        let read: InstructionWords = serde_json::from_str(r#"{"step": "Schritt {n}"}"#).unwrap();
        assert_eq!(
            (read.step.as_str(), read.page.as_str()),
            ("Schritt {n}", "Page {n}")
        );
    }

    #[test]
    fn a_page_shows_one_two_four_or_six_steps() {
        let mut made = Instructions {
            explode: "Explode1".to_owned(),
            size: SheetSize::default(),
            orientation: Orientation::default(),
            steps_per_page: 1,
            parts_page: true,
            cover: true,
            words: InstructionWords::default(),
            steps: Vec::new(),
            bodies: Vec::new(),
            unplaced: Vec::new(),
            hidden: Vec::new(),
        };
        made.check().unwrap();
        made.steps_per_page = 3;
        assert!(made.check().is_err());
        // Written short: only what is not as at first.
        made.steps_per_page = 1;
        assert_eq!(
            serde_json::to_string(&made).unwrap(),
            r#"{"explode":"Explode1"}"#
        );
    }
}
