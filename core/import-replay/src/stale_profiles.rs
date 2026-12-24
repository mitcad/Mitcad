// SPDX-License-Identifier: MIT
//! The note of an extrusion or revolution whose profile names curves its
//! sketch no longer has (mitcad#379, mitcad#4649).
//!
//! A profile made before a later edit of its sketch keeps records of the
//! curves it was made with. Where the edit took such a curve away, the
//! file keeps no geometry of it, only its ids in the profile's records
//! ([`crate::profiles::stale_curves`]), while the history keeps the item's
//! result. The import tries the sketch's regions as they are now: the
//! decoded selection and the regions the history suggests, alone and
//! together. Where none of them gives the result the file stores, no
//! profile in the file rebuilds it: the item keeps the bodies the file
//! stores for it (the fallback), and its note says why in words, naming
//! what is missing. The rule holds for
//! every such extrusion and revolution, a cut, a join or a new body. An
//! extrusion none of whose profile's curves its sketch still has also
//! tries its profile read from its result in the history, in the sketch's
//! plane (mitcad#5091, `features/history_profiles.rs`), before this note
//! is its cause.
//!
//! Where a definition failed otherwise (the geometry kernel failed on it,
//! its time ran out, a decoded definition built another result), that
//! error stays the note's cause: a profile none of whose curves the sketch
//! has is said before it, as before (mitcad#379); a profile that lost only
//! some of its curves leaves the note as it was.
//!
//! A profile can also lose its closure with every curve still in the sketch
//! (mitcad#5112, [`crate::profiles::opened`]): a curve of it was shortened,
//! or a projected one follows an edge that a later change of the model cut.
//! The import closes the gap with a line and turns or extrudes that; where
//! the result is not the file's, the item is broken in the design itself:
//! the file's result is from before that change and no profile in it gives
//! that result. The note says so ([`OPENED`]) instead of what the guesses
//! failed on.

use crate::{halts, symptom};

/// The note of an item whose decoded definition built a result that is not
/// the file's and whose profile no longer closes (mitcad#5112).
pub(crate) const OPENED: &str = "the item is broken in the design itself: its profile no \
     longer closes, because its sketch or the model changed after the item was made, and the \
     result the file stores is from before that change";

/// The note of an item whose definitions gave no state (`last_error`)
/// and whose profile names `all` curves, `gone` of which its sketch no
/// longer has.
pub(crate) fn cause(gone: usize, all: usize, last_error: String) -> String {
    if gone == 0 || halts(&last_error) {
        return last_error;
    }
    let missing = missing(gone, all);
    // Every definition built a result that is not the file's, or none
    // reached a body: the sketch's regions do not give the stored result.
    // (Definitions that failed in different ways put "; the other
    // definitions: " between the first one's error and the others',
    // `decoded_cause`; its last word is enough to tell it.)
    if symptom(&last_error) && !last_error.contains("definitions: ") {
        return format!(
            "no profile in the file rebuilds its stored result: {missing} (the sketch was \
             edited after the item was made), and no region of the sketch the import tried, \
             alone or with others, gives that result"
        );
    }
    if gone == all {
        format!(
            "{missing} (the sketch was edited after the item was made, so no region of the \
             sketch is its profile); {last_error}"
        )
    } else {
        last_error
    }
}

/// Which of the profile's curves its sketch no longer has, in words.
fn missing(gone: usize, all: usize) -> String {
    match (gone, all) {
        (1, 1) => "the curve its profile names is no longer in its sketch".to_owned(),
        (n, a) if n >= a => {
            format!("the {n} curves its profile names are no longer in its sketch")
        }
        (1, a) => format!("1 of the {a} curves its profile names is no longer in its sketch"),
        (n, a) => format!("{n} of the {a} curves its profile names are no longer in its sketch"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NOT_IN_HISTORY, STOPPED};

    #[test]
    fn a_profile_whose_one_curve_is_gone_says_no_profile_rebuilds_the_result() {
        // mitcad#4649: a revolution whose one profile record names a curve
        // its sketch no longer has; its decoded definition and the
        // sketch's regions each built a result that is not the file's.
        let note = cause(1, 1, NOT_IN_HISTORY.to_owned());
        assert_eq!(
            note,
            "no profile in the file rebuilds its stored result: the curve its profile names \
             is no longer in its sketch (the sketch was edited after the item was made), and \
             no region of the sketch the import tried, alone or with others, gives that result"
        );
        // The same where the last region tried reached no body.
        let note = cause(
            1,
            1,
            "the revolution does not cut into any participant body".to_owned(),
        );
        assert!(
            note.starts_with("no profile in the file rebuilds its stored result: "),
            "{note}"
        );
    }

    #[test]
    fn the_curves_that_are_gone_are_counted_in_words() {
        let note = cause(2, 2, NOT_IN_HISTORY.to_owned());
        assert!(
            note.contains(": the 2 curves its profile names are no longer in its sketch ("),
            "{note}"
        );
        let note = cause(1, 4, NOT_IN_HISTORY.to_owned());
        assert!(
            note.contains(": 1 of the 4 curves its profile names is no longer in its sketch ("),
            "{note}"
        );
        let note = cause(3, 5, NOT_IN_HISTORY.to_owned());
        assert!(
            note.contains(": 3 of the 5 curves its profile names are no longer in its sketch ("),
            "{note}"
        );
    }

    #[test]
    fn another_failure_stays_the_cause() {
        // The kernel failed on a definition: its error is the cause; a
        // profile none of whose curves the sketch has is said before it.
        let kernel = "the boolean operation produced an invalid shape".to_owned();
        assert_eq!(
            cause(1, 1, kernel.clone()),
            format!(
                "the curve its profile names is no longer in its sketch (the sketch was edited \
                 after the item was made, so no region of the sketch is its profile); {kernel}"
            )
        );
        assert_eq!(cause(1, 3, kernel.clone()), kernel);
        // A decoded definition that failed so, before the guesses that only
        // missed the state.
        let mixed = format!("{kernel}; the other definitions: {NOT_IN_HISTORY}");
        assert_eq!(cause(1, 3, mixed.clone()), mixed);
        let all_gone = cause(2, 2, mixed.clone());
        assert_eq!(
            all_gone,
            format!(
                "the 2 curves its profile names are no longer in its sketch (the sketch was \
                 edited after the item was made, so no region of the sketch is its profile); \
                 {mixed}"
            )
        );
        // A stopped import says only that; no curve gone, nothing added.
        assert_eq!(cause(1, 1, STOPPED.to_owned()), STOPPED);
        assert_eq!(cause(0, 2, NOT_IN_HISTORY.to_owned()), NOT_IN_HISTORY);
    }
}
