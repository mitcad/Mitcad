// SPDX-License-Identifier: MIT
//! The geometry's notes listed as message templates (`GEOMETRY_NOTES` of the
//! shell, the fillet, the chamfer, the rib and the flex route, mitcad#6130)
//! against the geometry's C++: each list is put together here from the string
//! literals the source has, as the source puts them together, and is that
//! exactly. A note reworded in the geometry fails here until its list says
//! the new words.

use super::{chamfer, fillet, flex, rib, shell};

const SHELL: &str = include_str!("../../../../geometry/src/shell_cavity.cpp");
const DRESSUP: &str = include_str!("../../../../geometry/src/dressup.cpp");
const DRESSUP_CHECK: &str = include_str!("../../../../geometry/src/dressup_check.cpp");
const RIB: &str = include_str!("../../../../geometry/src/rib.cpp");
const FLEX: &str = include_str!("../../../../geometry/src/flex_route.cpp");

/// The geometry's source with its adjacent string literals joined
/// (`"a " "b"` across lines read as `"a b"`).
pub(super) fn joined_literals(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b'"' {
                i = j + 1;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The string literals of one C++ source, its adjacent ones joined.
struct Words {
    file: &'static str,
    source: String,
}

impl Words {
    fn of(file: &'static str, source: &str) -> Self {
        Self {
            file,
            source: joined_literals(source),
        }
    }

    /// `literal`, which the source must have as a whole string literal.
    fn says(&self, literal: &'static str) -> &'static str {
        assert!(
            self.source.contains(&format!("\"{literal}\"")),
            "{} no longer says \"{literal}\"",
            self.file
        );
        literal
    }
}

/// `note_missing_walls`, `faces_counted` and `thinning_amounts`.
#[test]
fn the_shells_notes_are_the_geometrys() {
    let words = Words::of("shell_cavity.cpp", SHELL);
    let one = words.says("a face").to_owned();
    let several = format!("{{plural_count}}{}", words.says(" faces"));
    let under = words.says("the wall does not fit under ");
    let solid = words.says(" left solid there");
    let past = words.says("the inside of the wall runs past ");
    let small = words.says(" too small or too tightly curved for it to follow");
    let thinner = words
        .says("the wall is thinner than %g mm beside ")
        .replace("%g", "{wall}");
    let unmeasured = words.says("the wall could not be measured beside ");
    let as_given = words.says("; it may not be as thick as given there");
    let amounts = words
        .says(": down to %.*f mm (%.*f mm less)")
        .replacen("%.*f", "{thinnest}", 1)
        .replacen("%.*f", "{shortfall}", 1);
    let notes = [
        format!("{under}{one}{}{solid}", words.says("; it is")),
        format!("{under}{several}{}{solid}", words.says("; the body is")),
        format!("{past}{one}{}{small}", words.says(", which is")),
        format!("{past}{several}{}{small}", words.says(", which are")),
        words
            .says(
                "a rounding closes up at this wall thickness, which is not less than its radius; \
                 the inside of the wall meets in an edge there",
            )
            .to_owned(),
        format!(
            "{}{several}{}",
            words.says("a rounding over "),
            words.says(
                " closes up at this wall thickness, which is not less than its radius; the \
                 inside of the wall meets in an edge there"
            )
        ),
        format!("{thinner}{one}{amounts}"),
        format!("{thinner}{several}{amounts}"),
        format!("{unmeasured}{one}{as_given}"),
        format!("{unmeasured}{several}{as_given}"),
    ];
    assert_eq!(notes.as_slice(), shell::GEOMETRY_NOTES.as_slice());
}

/// The notes a fillet and a chamfer share: `dressup_check` and `ring_check`
/// of one face, `without_remnants` and `with_shrink_retry`.
fn dressup_notes(role: &str) -> Vec<String> {
    let check = Words::of("dressup_check.cpp", DRESSUP_CHECK);
    let dressup = Words::of("dressup.cpp", DRESSUP);
    // (Listed without the full stop and the advice: `fillet::DRESSUP_FINDINGS`.)
    let end = "";
    let subjects = [
        format!("{}{role}", check.says("The ")),
        format!("{}{role}", check.says("A face of the ")),
        format!("{}{role}", check.says("The corner of the ")),
    ];
    let (reaches, mm) = (check.says(" reaches "), check.says(" mm "));
    let folds = check.says(": it folds back on itself or ends in a spike there");
    let mut notes = Vec::new();
    for subject in &subjects {
        for (way, only) in [
            (
                check.says("out of the body, where a "),
                check.says(" of convex edges only takes material away"),
            ),
            (
                check.says("into the body, where a "),
                check.says(" of concave edges only adds material"),
            ),
        ] {
            notes.push(format!(
                "{subject}{reaches}{{reach}}{mm}{way}{role}{only}{folds}{end}"
            ));
        }
    }
    for subject in &subjects {
        notes.push(format!(
            "{subject}{}{{reach}}{}{role}{}{end}",
            check.says(" hangs "),
            check.says(" mm past the edge of the face beside it, where a "),
            check.says(" of concave edges only fills the corner between its faces"),
        ));
    }
    notes.push(format!(
        "{}{role}{}{role}{}{end}",
        check.says("A face beside the "),
        check.says(" is turned over on its surface (it faces into the body), where the "),
        check.says(" hangs out past it"),
    ));
    // (A bevel meets the faces beside it at an angle: no edge left.)
    if role == "fillet" {
        notes.push(format!(
            "{}{}{{angle}}{}{end}",
            subjects[0],
            check.says(" runs onto a face beside it and leaves an edge there, "),
            check.says(" degrees between the faces"),
        ));
    }
    let notch = check.says(" cuts a face it runs over down to a sliver: it leaves a notch there");
    let (and, more) = (check.says(" (and "), check.says(" more)"));
    notes.push(format!("{}{notch}{end}", subjects[0]));
    notes.push(format!("{}{notch}{and}{{more}}{more}{end}", subjects[0]));
    let the = format!("{}{role}", dressup.says("the "));
    let leaves = dressup.says(" leaves ");
    let left =
        dressup.says(" of a face it takes away, which could not be removed: check the result");
    notes.push(format!(
        "{the}{leaves}{}{left}",
        dressup.says("a small piece")
    ));
    notes.push(format!(
        "{the}{leaves}{{plural_count}}{}{left}",
        dressup.says(" small pieces")
    ));
    notes.push(format!(
        "{the}{}",
        dressup.says(
            " is built 0.1 % smaller than asked and leaves a sliver of a face it should take \
             away: at its exact size the geometry kernel cannot build it"
        )
    ));
    notes
}

#[test]
fn the_fillets_notes_are_the_geometrys() {
    let notes = dressup_notes("fillet");
    assert_eq!(notes.len(), fillet::GEOMETRY_NOTES.len());
    for note in notes {
        assert!(fillet::GEOMETRY_NOTES.contains(&note.as_str()), "{note}");
    }
}

#[test]
fn the_chamfers_notes_are_the_geometrys() {
    let dressup = Words::of("dressup.cpp", DRESSUP);
    let mut notes = dressup_notes("chamfer");
    for corner in ["miter", "blend"] {
        notes.push(format!(
            "{}{}{}",
            dressup.says("the "),
            dressup.says(corner),
            dressup
                .says(" corner type shapes nothing here: no three beveled edges meet at a vertex")
        ));
    }
    assert_eq!(notes.len(), chamfer::GEOMETRY_NOTES.len());
    for note in notes {
        assert!(chamfer::GEOMETRY_NOTES.contains(&note.as_str()), "{note}");
    }
}

/// `stays`, with the ends' labels and the reasons `extension` gives.
#[test]
fn the_ribs_notes_are_the_geometrys() {
    let words = Words::of("rib.cpp", RIB);
    let curves = words.says(" of the rib's curves");
    let the = words.says("the ");
    let mut notes = Vec::new();
    for (label, what) in [
        (format!("{the}{}{curves}", words.says("start")), "rib"),
        (format!("{the}{}{curves}", words.says("end")), "rib"),
        (words.says("an end of the web's curves").to_owned(), "web"),
    ] {
        let along = format!(
            "{}{what}{}",
            words.says("runs along the "),
            words.says("'s direction there and cannot be continued")
        );
        for why in [
            words.says("has no bodies to be continued to"),
            along.as_str(),
            words.says("meets no face of the bodies when continued along its curve"),
        ] {
            notes.push(format!(
                "{label} {why}{}",
                words.says("; it stays where it is drawn")
            ));
        }
    }
    assert_eq!(notes, rib::GEOMETRY_NOTES);
}

#[test]
fn the_flex_routes_note_is_the_geometrys() {
    let words = Words::of("flex_route.cpp", FLEX);
    for note in flex::GEOMETRY_NOTES {
        words.says(note);
    }
}
