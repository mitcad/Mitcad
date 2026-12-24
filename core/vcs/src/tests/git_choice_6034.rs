// SPDX-License-Identifier: MIT
//! The git program chosen in the application (mitcad#6034): held under a
//! lock instead of in the process environment, so that Preferences' OK may
//! change it while remote work on another thread looks git up. A lookup
//! sees a whole path, the old or the new one, and a run found before the
//! change goes on with the program it was started with. No git is run:
//! the programs are plain files, which is all the lookup asks of them.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;

use super::*;
use crate::remote::{GitChoice, GitCli};

/// Two programs to choose between, in `scratch`.
fn two_programs(scratch: &Scratch) -> (PathBuf, PathBuf) {
    let first = scratch.join("first-git");
    let second = scratch.join("second-git");
    fs::write(&first, "not run").unwrap();
    fs::write(&second, "not run").unwrap();
    (first, second)
}

#[test]
fn a_run_keeps_the_program_it_was_started_with() {
    let scratch = Scratch::new("git-choice-run");
    let (first, second) = two_programs(&scratch);
    let choice = GitChoice::new();
    choice.set(Some(first.clone()));
    let started = GitCli::find_with(&choice).unwrap();
    assert_eq!(started.program(), first.as_path());

    // Preferences' OK chooses another while the run goes on.
    choice.set(Some(second.clone()));
    assert_eq!(started.program(), first.as_path());
    assert_eq!(
        GitCli::find_with(&choice).unwrap().program(),
        second.as_path()
    );
}

#[test]
fn an_empty_choice_is_none() {
    let choice = GitChoice::new();
    choice.set(Some(PathBuf::new()));
    assert_eq!(choice.get(), None);
    let scratch = Scratch::new("git-choice-empty");
    let (first, _) = two_programs(&scratch);
    choice.set(Some(first.clone()));
    assert_eq!(choice.get(), Some(first));
    choice.set(None);
    assert_eq!(choice.get(), None);
}

#[test]
fn a_missing_chosen_program_is_reported_not_replaced() {
    let scratch = Scratch::new("git-choice-missing");
    let choice = GitChoice::new();
    choice.set(Some(scratch.join("no-such-git")));
    let error = GitCli::find_with(&choice).unwrap_err();
    assert_eq!(error.class, crate::remote::ErrorClass::GitMissing);
}

#[test]
fn a_lookup_while_the_choice_changes_sees_a_whole_path() {
    let scratch = Scratch::new("git-choice-threads");
    let (first, second) = two_programs(&scratch);
    let choice = Arc::new(GitChoice::new());
    choice.set(Some(first.clone()));
    let done = Arc::new(AtomicBool::new(false));

    // The UI thread: Preferences' OK, again and again.
    let setter = {
        let choice = Arc::clone(&choice);
        let done = Arc::clone(&done);
        let (first, second) = (first.clone(), second.clone());
        thread::spawn(move || {
            let mut flip = false;
            while !done.load(Ordering::Relaxed) {
                choice.set(Some(if flip { first.clone() } else { second.clone() }));
                flip = !flip;
            }
        })
    };
    // Remote work on other threads: each lookup gets one of the two.
    let lookups: Vec<_> = (0..4)
        .map(|_| {
            let choice = Arc::clone(&choice);
            let (first, second) = (first.clone(), second.clone());
            thread::spawn(move || {
                for _ in 0..500 {
                    let git = GitCli::find_with(&choice).unwrap();
                    assert!(
                        git.program() == first || git.program() == second,
                        "a lookup found {}",
                        git.program().display()
                    );
                }
            })
        })
        .collect();
    for lookup in lookups {
        lookup.join().unwrap();
    }
    done.store(true, Ordering::Relaxed);
    setter.join().unwrap();
}
