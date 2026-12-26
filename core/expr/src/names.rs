// SPDX-License-Identifier: MIT
//! Why a text cannot name a parameter, in words (mitcad#6560, GitHub
//! mitcad/Mitcad#1916): a space, another character, a digit first, or a
//! name the language keeps. The application's name fields say the same
//! words (`parameterNameProblem` in `app/framework/ParameterSuggest.cpp`).

use super::ast::{Constant, Function};
use super::{Span, is_name_char, is_name_start, is_unsupported_name, units};

/// What is wrong with a name that cannot name a parameter
/// ([`name_problem`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    /// No name at all.
    Empty,
    /// It starts with a digit or another character that is no letter.
    Start,
    /// It has spaces; every other character is right.
    Spaces,
    /// It has this character, which no name has.
    Character(char),
    /// A unit, as written (`mm`).
    Unit,
    /// A function's name, in any case (`sin`, `Max`).
    Function,
    /// `PI` (in any case) or `E`.
    Constant,
    /// A name the language keeps without evaluating it (`random`).
    Reserved,
}

impl NameProblem {
    /// Why `name`, which has this problem, is no parameter name.
    pub fn describe(self, name: &str) -> String {
        match self {
            Self::Empty => "a parameter needs a name".to_owned(),
            Self::Start => {
                format!("{name} is not a parameter name: a name starts with a letter or _")
            }
            Self::Spaces => format!(
                "{name} is not a parameter name: a name has no spaces, use letters, digits and _"
            ),
            Self::Character(c) => format!(
                "{name} is not a parameter name: a name has no “{c}”, use letters, digits and _"
            ),
            Self::Unit => format!("{name} is a unit, not a parameter name"),
            Self::Function => format!("{name} is a function, not a parameter name"),
            Self::Constant => format!("{name} is a constant, not a parameter name"),
            Self::Reserved => format!("{name} is a reserved word, not a parameter name"),
        }
    }
}

/// Why `name` cannot name a parameter; `None` when it can
/// ([`is_valid_name`](super::is_valid_name)).
pub fn name_problem(name: &str) -> Option<NameProblem> {
    let Some(first) = name.chars().next() else {
        return Some(NameProblem::Empty);
    };
    if !is_name_start(first) {
        return Some(NameProblem::Start);
    }
    // A character that is wrong everywhere is told before the spaces.
    let wrong = |c: &char| !is_name_char(*c);
    if let Some(c) = name.chars().filter(wrong).find(|c| !c.is_whitespace()) {
        return Some(NameProblem::Character(c));
    }
    if name.chars().any(char::is_whitespace) {
        return Some(NameProblem::Spaces);
    }
    if units::is_unit_name(name) {
        Some(NameProblem::Unit)
    } else if Function::from_name(name).is_some_and(Function::is_reserved) {
        Some(NameProblem::Function)
    } else if Constant::from_name(name).is_some() {
        Some(NameProblem::Constant)
    } else if is_unsupported_name(name) {
        Some(NameProblem::Reserved)
    } else {
        None
    }
}

/// The left side of `name = value` when it is no parameter name
/// (`Pattern Extent = 5 mm`), where it is and why. `None` without a single
/// `=` outside parentheses and quotes, after another comparison, with
/// nothing before the `=`, or with a valid name there.
pub(crate) fn misnamed_value(text: &str) -> Option<(Span, NameProblem)> {
    let left = &text[..naming_equals(text)?];
    let name = left.trim();
    if name.is_empty() {
        return None;
    }
    let start = left.len() - left.trim_start().len();
    let problem = name_problem(name)?;
    Some((Span::new(start, start + name.len()), problem))
}

/// Where the first `=` outside parentheses and quotes is, when it is a
/// single one and no comparison (`==`, `<=`, `>=`, `!=`) comes before it.
fn naming_equals(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = None;
    for (at, c) in text.char_indices() {
        if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            }
            continue;
        }
        let equals_follows = text[at + c.len_utf8()..].starts_with('=');
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '<' | '>' | '!' | '=' if depth == 0 && equals_follows => return None,
            '=' if depth == 0 => return Some(at),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::{Expr, ParseErrorKind, is_valid_name};
    use super::*;

    fn refusal(text: &str) -> String {
        Expr::parse(text).unwrap_err().message()
    }

    #[test]
    fn a_bad_name_says_why() {
        for (name, problem, words) in [
            (
                "Pattern Extent",
                NameProblem::Spaces,
                "Pattern Extent is not a parameter name: a name has no spaces, use letters, digits and _",
            ),
            (
                "1a",
                NameProblem::Start,
                "1a is not a parameter name: a name starts with a letter or _",
            ),
            (
                "Pattern-Extent 2",
                NameProblem::Character('-'),
                "Pattern-Extent 2 is not a parameter name: a name has no “-”, use letters, digits and _",
            ),
            ("", NameProblem::Empty, "a parameter needs a name"),
            (
                "mm",
                NameProblem::Unit,
                "mm is a unit, not a parameter name",
            ),
            (
                "Max",
                NameProblem::Function,
                "Max is a function, not a parameter name",
            ),
            (
                "pi",
                NameProblem::Constant,
                "pi is a constant, not a parameter name",
            ),
            (
                "random",
                NameProblem::Reserved,
                "random is a reserved word, not a parameter name",
            ),
        ] {
            assert_eq!(name_problem(name), Some(problem), "{name}");
            assert_eq!(problem.describe(name), words);
            assert!(!is_valid_name(name), "{name}");
        }
        for name in ["PatternExtent", "_a1", "breite_ä", "MM", "Left", "Index"] {
            assert_eq!(name_problem(name), None, "{name}");
            assert!(is_valid_name(name), "{name}");
        }
    }

    /// mitcad#6560: `Pattern Extent = 5 mm` is a bad name, not a comparison.
    #[test]
    fn a_value_with_a_bad_name_is_told_so() {
        assert_eq!(
            refusal("Pattern Extent = 5 mm"),
            NameProblem::Spaces.describe("Pattern Extent")
        );
        assert_eq!(refusal("1a = 5"), NameProblem::Start.describe("1a"));
        assert_eq!(refusal("mm = 5"), NameProblem::Unit.describe("mm"));
        assert_eq!(
            refusal("Pattern#Extent = 5"),
            NameProblem::Character('#').describe("Pattern#Extent")
        );
        let error = Expr::parse("  a b = 5").unwrap_err();
        assert_eq!(error.span, Span::new(2, 5));
        assert_eq!(
            error.to_string(),
            "a b is not a parameter name: a name has no spaces, use letters, digits and _ at byte 2"
        );
        // A left side that is an expression may be a comparison: both.
        assert_eq!(
            refusal("a * 2 = 5"),
            "a * 2 is not a parameter name: a name has no “*”, use letters, digits and _; \
             to compare, use '=='"
        );
    }

    #[test]
    fn comparisons_and_valid_names_are_as_before() {
        for text in ["a = 1", "= 5"] {
            assert_eq!(
                Expr::parse(text).unwrap_err().kind,
                ParseErrorKind::SingleEquals,
                "{text}"
            );
        }
        for text in [
            "a * 2 == 5",
            "if(a b = 1; 2; 3) == 2",
            "a <= 2",
            "'a b = 5' & c",
        ] {
            assert_eq!(misnamed_value(text), None, "{text}");
        }
        assert!(Expr::parse("if(a = 1; 2; 3)").is_ok());
        assert!(Expr::parse("'a b = 5' & c").is_ok());
    }
}
