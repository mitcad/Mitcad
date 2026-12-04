// SPDX-License-Identifier: MIT
//! Why a converted solid is not valid, in words (mitcad#3085): the
//! geometry kernel's checker gives its problems as keys
//! ([`Kernel::validity_problems`]: `<sub-shape kind> <problem>`), which
//! are said here as a person reads them, without names, ids or places.

use crate::kernel::Kernel;

/// The problems in words, the most telling first, each once: a phrase and
/// the problem keys it says. A wire that is not closed is a broken loop
/// (`not_closed` of other kinds: the solid is open).
const PHRASES: &[(&str, &[&str])] = &[
    (
        "it is open: an edge is on one face only",
        &["free_edge", "not_closed"],
    ),
    (
        "an edge is on more than two faces",
        &["invalid_multi_connexity"],
    ),
    (
        "a face's boundary crosses itself",
        &["self_intersecting_wire"],
    ),
    (
        "a face's boundary loops cross or lie outside one another",
        &[
            "intersecting_wires",
            "invalid_imbrication_of_wires",
            "redundant_wire",
        ],
    ),
    (
        "a face's boundary loop is broken",
        &[
            "wire_not_closed",
            "empty_wire",
            "redundant_edge",
            "invalid_wire",
            "enclosed_region",
        ],
    ),
    (
        "a cavity does not lie inside its solid",
        &["invalid_imbrication_of_shells"],
    ),
    (
        "its faces do not agree on which side is inside",
        &[
            "unorientable_shape",
            "bad_orientation",
            "bad_orientation_of_subshape",
        ],
    ),
    ("a shell's faces are not all joined", &["not_connected"]),
    (
        "a shell is empty or has a face twice",
        &["empty_shell", "redundant_face"],
    ),
    (
        "a corner lies off its edges or faces by more than the geometry kernel's tolerance",
        &[
            "invalid_point_on_curve",
            "invalid_point_on_curve_on_surface",
            "invalid_point_on_surface",
        ],
    ),
    (
        "an edge does not lie on its faces within the geometry kernel's tolerance",
        &[
            "no_3d_curve",
            "multiple_3d_curve",
            "invalid_3d_curve",
            "no_curve_on_surface",
            "invalid_curve_on_surface",
            "invalid_curve_on_closed_surface",
            "invalid_same_range_flag",
            "invalid_same_parameter_flag",
            "invalid_range",
        ],
    ),
    ("an edge has no length", &["invalid_degenerated_flag"]),
    ("a face has no surface", &["no_surface"]),
    (
        "a tolerance of its geometry is not valid",
        &["invalid_tolerance_value"],
    ),
];

/// What the checker found that no phrase says.
const UNNAMED: &str = "the geometry kernel's checker found a fault it does not name";

/// The problem keys in words, joined with commas, the most telling first.
pub(super) fn problems_in_words(problems: &[String]) -> String {
    let keys: Vec<&str> = problems
        .iter()
        .map(|p| {
            let (kind, problem) = p.split_once(' ').unwrap_or(("", p.as_str()));
            if kind == "wire" && problem == "not_closed" {
                "wire_not_closed"
            } else {
                problem
            }
        })
        .collect();
    let mut words: Vec<&str> = PHRASES
        .iter()
        .filter(|(_, said)| keys.iter().any(|k| said.contains(k)))
        .map(|(phrase, _)| *phrase)
        .collect();
    let known = |k: &&str| PHRASES.iter().any(|(_, s)| s.contains(k));
    if words.is_empty() || keys.iter().any(|k| !known(k)) {
        words.push(UNNAMED);
    }
    words.join(", ")
}

/// What the geometry kernel's builder could not build, in words, the most
/// telling first (mitcad#3166): its notes number the faces, edges and
/// geometry they are about (`face 12: none of its loops could be built`).
const NOTE_PHRASES: &[&str] = &[
    "no boundary loop of a face could be built",
    "a face could not be built",
    "a face lost edges that could not be built",
    "an edge could not be built",
    "the line of an edge could not be built",
    "the plane of a face could not be built",
];

/// The phrase of [`NOTE_PHRASES`] that says one of the builder's notes
/// about a part it left out; None for any other note (a time, what was
/// kept or healed, the checker's keys, which its own words say better).
fn note_phrase(note: &str) -> Option<&'static str> {
    let (kind, rest) = note.split_once(' ')?;
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    if after.len() == rest.len() {
        return None;
    }
    // Its words, so that the builder's texts are matched without being
    // listed as model messages (`face 12: none of its loops could be
    // built`, `face 12 has edges that could not be built`).
    let words: Vec<&str> = after
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let says = |word: &str| words.contains(&word);
    let phrase = match kind {
        "face" if after.starts_with(':') && says("none") && says("loops") => 0,
        "face" if after.starts_with(' ') && says("has") && says("edges") => 2,
        "face" => 1,
        "edge" => 3,
        "curve" => 4,
        "surface" => 5,
        _ => return None,
    };
    Some(NOTE_PHRASES[phrase])
}

/// The builder's notes in words, each phrase once, the most telling
/// first; no names, numbers or the geometry kernel's own texts.
pub(super) fn notes_in_words(notes: &[String]) -> Vec<&'static str> {
    NOTE_PHRASES
        .iter()
        .copied()
        .filter(|phrase| notes.iter().any(|n| note_phrase(n) == Some(*phrase)))
        .collect()
}

/// Why the geometry kernel's checker finds `shape` invalid, in words: None
/// when it finds it valid or cannot tell; an empty text when it finds it
/// invalid without saying why.
pub(super) fn invalid_reasons<K: Kernel>(kernel: &K, shape: &K::Shape) -> Option<String> {
    match kernel.validity_problems(shape) {
        Ok(problems) if problems.is_empty() => None,
        Ok(problems) => Some(problems_in_words(&problems)),
        Err(_) => matches!(kernel.is_valid(shape), Ok(false)).then(String::new),
    }
}
