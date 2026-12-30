// SPDX-License-Identifier: MIT
//! The unfinished features (mitcad#7998): in the program, shown only with
//! `--experimental`.
//!
//! [`UNFINISHED`] is the one list. A row there hides everything the row
//! names, in the application, for its agents and in `mitcad-cli`; a feature
//! is made public by taking its row out. There is no preference and no other
//! switch.
//!
//! The application and `mitcad-cli` say at their start whether they were
//! given the option ([`start`]). A library of these crates that never says
//! so hides nothing: the list is about what a program offers, and a file
//! keeps what it holds either way.

use std::sync::atomic::{AtomicU8, Ordering};

/// An unfinished feature and what of it a program would offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unfinished {
    /// Its name in the code.
    pub id: &'static str,
    /// True for a feature with a rule of its own for when it shows: without
    /// the option that rule stands, with it the feature always shows.
    pub own_rule: bool,
    /// The application's commands, by id.
    pub ui_commands: &'static [&'static str],
    /// The toolbar's tabs, by layout name.
    pub tabs: &'static [&'static str],
    /// The kinds of simulation studies.
    pub study_kinds: &'static [&'static str],
    /// The commands and the queries of the API.
    pub api_commands: &'static [&'static str],
    pub api_queries: &'static [&'static str],
    /// The fields only it has in the commands of simulation studies.
    pub api_fields: &'static [&'static str],
}

/// The features that only `--experimental` shows, a row each.
pub const UNFINISHED: &[Unfinished] = &[
    // Loudspeaker studies and the driver data of components.
    Unfinished {
        id: "loudspeaker",
        own_rule: false,
        ui_commands: &[
            "simulate.driver_data",
            "simulate.loudspeaker_drivers",
            "simulate.loudspeaker_box",
            "simulate.loudspeaker_settings",
            "simulate.loudspeaker_crossover",
            "simulate.loudspeaker_fit",
            "simulate.loudspeaker_results",
            "simulate.loudspeaker_save",
        ],
        tabs: &["SIMULATE_LOUDSPEAKER"],
        study_kinds: &["loudspeaker"],
        api_commands: &[
            "tune_loudspeaker",
            "fit_loudspeaker",
            "list_loudspeaker_parts",
            "save_loudspeaker_response",
            "set_driver_data",
            "edit_driver_data",
            "set_driver_cone",
            "remove_driver_data",
        ],
        api_queries: &[
            "loudspeaker_box",
            "loudspeaker_crossover",
            "loudspeaker_estimate",
            "loudspeaker_picture",
            "driver_data",
            "driver_file",
        ],
        api_fields: &["loudspeaker", "stop_after"],
    },
    // Piping (mitcad#7161): without the option it shows while a piping
    // library is at hand (`app/cloud/PipingLibraries.hpp`).
    Unfinished {
        id: "piping",
        own_rule: true,
        ui_commands: &["build.piping", "build.piping_component"],
        tabs: &[],
        study_kinds: &[],
        api_commands: &[],
        api_queries: &[],
        api_fields: &[],
    },
];

const UNSAID: u8 = 0;
const HIDDEN: u8 = 1;
const SHOWN: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNSAID);

/// Says whether this program was started with `--experimental`: once, at its
/// start, before anything asks what it offers.
pub fn start(experimental: bool) {
    STATE.store(if experimental { SHOWN } else { HIDDEN }, Ordering::Relaxed);
}

fn state() -> u8 {
    #[cfg(any(test, feature = "testing"))]
    if let Some(state) = testing::current() {
        return state;
    }
    STATE.load(Ordering::Relaxed)
}

/// Whether this program was started with `--experimental`.
pub fn experimental() -> bool {
    state() == SHOWN
}

/// The features hidden in this program now.
pub fn hidden() -> impl Iterator<Item = &'static Unfinished> {
    let hides = state() == HIDDEN;
    UNFINISHED
        .iter()
        .filter(move |feature| hides && !feature.own_rule)
}

/// Whether `--experimental` shows this feature: false for one that is not in
/// the list (any more), which shows by its own rules.
pub fn shown_by_option(id: &str) -> bool {
    experimental() && UNFINISHED.iter().any(|feature| feature.id == id)
}

/// Whether this feature is hidden now.
pub fn is_hidden(id: &str) -> bool {
    hidden().any(|feature| feature.id == id)
}

/// Whether studies of this kind are hidden now.
pub fn study_kind_hidden(kind: &str) -> bool {
    hidden().any(|feature| feature.study_kinds.contains(&kind))
}

/// Whether the API's command of this name is hidden now.
pub fn api_command_hidden(name: &str) -> bool {
    hidden().any(|feature| feature.api_commands.contains(&name))
}

/// Whether the API's query of this name is hidden now.
pub fn api_query_hidden(name: &str) -> bool {
    hidden().any(|feature| feature.api_queries.contains(&name))
}

/// `text` without what belongs to the hidden features: the lines from
/// `<!-- unfinished: <id> -->` to `<!-- /unfinished -->`. The marks
/// themselves go in either case.
pub fn without_hidden_parts(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut leaves_out = false;
    for line in text.split_inclusive('\n') {
        let mark = line.trim();
        if mark == "<!-- /unfinished -->" {
            leaves_out = false;
        } else if let Some(id) = mark
            .strip_prefix("<!-- unfinished: ")
            .and_then(|rest| rest.strip_suffix(" -->"))
        {
            leaves_out = is_hidden(id);
        } else if !leaves_out {
            kept.push_str(line);
        }
    }
    kept
}

/// A program with or without the option for a part of one test, on its
/// thread.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use std::cell::Cell;

    use super::{HIDDEN, SHOWN};

    std::thread_local! {
        static CURRENT: Cell<Option<u8>> = const { Cell::new(None) };
    }

    pub(super) fn current() -> Option<u8> {
        CURRENT.get()
    }

    /// Runs `work` as a program started with or without `--experimental`.
    pub fn started<R>(experimental: bool, work: impl FnOnce() -> R) -> R {
        struct Back(Option<u8>);
        impl Drop for Back {
            fn drop(&mut self) {
                CURRENT.set(self.0);
            }
        }
        let _back = Back(CURRENT.replace(Some(if experimental { SHOWN } else { HIDDEN })));
        work()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::testing::started;
    use super::*;

    #[test]
    fn the_option_shows_every_feature_and_its_absence_hides_them() {
        // A library no program has told anything hides nothing.
        assert_eq!(hidden().count(), 0);
        assert!(!experimental());
        for feature in UNFINISHED {
            started(true, || {
                assert!(experimental());
                assert!(shown_by_option(feature.id) && !is_hidden(feature.id));
            });
            // One with its own rule keeps that: neither shown nor hidden here.
            started(false, || {
                assert!(!shown_by_option(feature.id));
                assert_eq!(is_hidden(feature.id), !feature.own_rule);
                for name in feature.api_commands {
                    assert_eq!(api_command_hidden(name), !feature.own_rule, "{name}");
                }
                for name in feature.api_queries {
                    assert_eq!(api_query_hidden(name), !feature.own_rule, "{name}");
                }
                for kind in feature.study_kinds {
                    assert_eq!(study_kind_hidden(kind), !feature.own_rule, "{kind}");
                }
            });
        }
        started(false, || {
            assert!(!api_command_hidden("add_simulation_study"));
            assert!(!study_kind_hidden("static"));
        });
        // One that is made public is not in the list: its own rules show it.
        started(true, || assert!(!shown_by_option("extrude")));
    }

    #[test]
    fn a_name_is_in_the_list_once() {
        let mut names = BTreeSet::new();
        for feature in UNFINISHED {
            assert!(names.insert(feature.id), "{}", feature.id);
            for list in [
                feature.ui_commands,
                feature.tabs,
                feature.api_commands,
                feature.api_queries,
            ] {
                assert!(list.iter().all(|name| names.insert(*name)), "{list:?}");
            }
        }
    }

    #[test]
    fn marked_lines_are_there_only_with_their_feature() {
        let text = "a\n<!-- unfinished: loudspeaker -->\nb\n<!-- /unfinished -->\nc\n";
        assert_eq!(started(false, || without_hidden_parts(text)), "a\nc\n");
        assert_eq!(started(true, || without_hidden_parts(text)), "a\nb\nc\n");
        // One made public before its marks are taken out.
        let public = text.replace("loudspeaker", "extrude");
        assert_eq!(
            started(false, || without_hidden_parts(&public)),
            "a\nb\nc\n"
        );
    }
}
