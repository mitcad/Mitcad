// SPDX-License-Identifier: MIT
//! The hatch pattern library (mitcad#4746): MitCad's own patterns
//! (`patterns.pat`: the section linings of the standard names `ANSI31` to
//! `ANSI38`, ISO 128's `ISO02W100` to `ISO15W100` and a few plain ones, in
//! millimetres), the patterns of the user's own definition file over them
//! ([`set_user_patterns`]), a solid fill (`SOLID`) and a user-defined
//! pattern of parallel lines (`_USER`, DXF's name for one: an angle, a
//! spacing and crossed lines, the sheets' hatch among them).
//!
//! A pattern's lengths are millimetres: on a drawing of another unit they
//! are scaled to it (an inch drawing's ANSI31 lines are 1/8 inch apart).

use std::sync::{OnceLock, RwLock};

use super::pat::{PatternDef, parse};
use crate::entity::PatternLine;

/// A solid fill's pattern name.
pub const SOLID: &str = "SOLID";

/// A user-defined pattern's name (DXF's).
pub const USER: &str = "_USER";

/// The sheets' hatch spacing, millimetres: a user-defined pattern's
/// default (the sheets' `HATCH_SPACING`).
pub const DEFAULT_SPACING: f64 = 2.5;

static BUILT_IN_TEXT: &str = include_str!("patterns.pat");

fn built_in() -> &'static [PatternDef] {
    static PATTERNS: OnceLock<Vec<PatternDef>> = OnceLock::new();
    PATTERNS.get_or_init(|| parse(BUILT_IN_TEXT).patterns)
}

fn user() -> &'static RwLock<Vec<PatternDef>> {
    static PATTERNS: OnceLock<RwLock<Vec<PatternDef>>> = OnceLock::new();
    PATTERNS.get_or_init(|| RwLock::new(Vec::new()))
}

/// Takes the patterns of the user's own definition file (the app reads it
/// at start): they are found before the built-in ones of the same name.
/// Returns what could not be read, a line each.
pub fn set_user_patterns(text: &str) -> Vec<String> {
    let file = parse(text);
    let mut patterns = match user().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *patterns = file.patterns;
    file.problems
}

/// A pattern by name, in any case: the user's own first, then the
/// built-in ones; with whether it is the user's (DXF's custom pattern).
pub fn find(name: &str) -> Option<(PatternDef, bool)> {
    let name = name.trim();
    let users = match user().read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(p) = users.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        return Some((p.clone(), true));
    }
    built_in()
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .map(|p| (p.clone(), false))
}

/// The names of the patterns there are, `SOLID` and `_USER` first, then
/// the built-in ones in the file's order, then the user's own that are
/// not built in.
pub fn names() -> Vec<String> {
    let mut out = vec![SOLID.to_string(), USER.to_string()];
    out.extend(built_in().iter().map(|p| p.name.clone()));
    let users = match user().read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for p in users.iter() {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&p.name)) {
            out.push(p.name.clone());
        }
    }
    out
}

/// A named pattern's lines on a drawing whose unit is `mm_per_unit`
/// millimetres, turned by `angle` (radians) and scaled by `scale`; None
/// for a name the library does not have.
pub fn pattern_lines(
    name: &str,
    angle: f64,
    scale: f64,
    mm_per_unit: f64,
) -> Option<Vec<PatternLine>> {
    let (def, _) = find(name)?;
    let unit = if mm_per_unit > 0.0 && mm_per_unit.is_finite() {
        1.0 / mm_per_unit
    } else {
        1.0
    };
    Some(def.pattern_lines(angle, scale * unit))
}

/// A user-defined pattern's lines: continuous lines at `angle` (radians),
/// `spacing` apart (in the drawing's unit), and as many again a quarter
/// turn on when `double`.
pub fn user_lines(angle: f64, spacing: f64, double: bool) -> Vec<PatternLine> {
    let family = |a: f64| {
        let (s, c) = a.sin_cos();
        PatternLine {
            angle: a,
            base: [0.0, 0.0],
            offset: [-s * spacing, c * spacing],
            dashes: Vec::new(),
        }
    };
    let mut out = vec![family(angle)];
    if double {
        out.push(family(angle + std::f64::consts::FRAC_PI_2));
    }
    out
}

/// Whether a name is a solid fill's.
pub fn is_solid(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(SOLID)
}

/// Whether a name is a user-defined pattern's (`_USER`, or `USER` or `U`
/// typed).
pub fn is_user(name: &str) -> bool {
    let n = name.trim();
    n.eq_ignore_ascii_case(USER) || n.eq_ignore_ascii_case("USER") || n.eq_ignore_ascii_case("U")
}
