// SPDX-License-Identifier: MIT
//! The adaptive planner's settings that no operation has a field for: each
//! as 3D Adaptive has it settled ([`SETTLED`]), else its own default. For
//! trying others out, tests and builds with the feature `adaptive-knobs`
//! read each by its name in the environment first; any other build never
//! does, so that nothing outside a design changes its toolpaths. An operation planned by the settled
//! ones says so for the thread it is planned on ([`On`]); every thread
//! started for it takes that over ([`carried`]).

use std::cell::Cell;
use std::env::VarError;
use std::sync::OnceLock;

/// What the paths of 3D Adaptive are planned with, as tried out on real
/// parts; 2D Adaptive keeps its defaults.
const SETTLED: &[(&str, &str)] = &[
    ("MITCAD_ADAPTIVE_ALLOW", "1.10"),
    ("MITCAD_ADAPTIVE_ARCTILT", "0.7"),
    ("MITCAD_ADAPTIVE_BIGSIM", "1"),
    ("MITCAD_ADAPTIVE_BRIEF", "1.5"),
    ("MITCAD_ADAPTIVE_CRUMBF", "0.6"),
    ("MITCAD_ADAPTIVE_CRUMBLIFT", "1"),
    ("MITCAD_ADAPTIVE_CRUMBS", "1"),
    ("MITCAD_ADAPTIVE_EASE", "4"),
    ("MITCAD_ADAPTIVE_EASEKINKS", "0.0125"),
    ("MITCAD_ADAPTIVE_FASTDOWN", "1"),
    ("MITCAD_ADAPTIVE_FINE", "0.5"),
    ("MITCAD_ADAPTIVE_FRONTSTART", "5000"),
    ("MITCAD_ADAPTIVE_INAROW", "2.5"),
    ("MITCAD_ADAPTIVE_KEEPLEFT", "1"),
    ("MITCAD_ADAPTIVE_KEEPLEFTD", "1"),
    ("MITCAD_ADAPTIVE_LANDCUT", "0.5"),
    ("MITCAD_ADAPTIVE_LEFTR", "2"),
    ("MITCAD_ADAPTIVE_LINKR", "0.5"),
    ("MITCAD_ADAPTIVE_LIVE", "1"),
    ("MITCAD_ADAPTIVE_LIVEARC", "1"),
    ("MITCAD_ADAPTIVE_LIVECAPF", "0.95"),
    ("MITCAD_ADAPTIVE_LIVEE", "1.0"),
    ("MITCAD_ADAPTIVE_LIVEIDLE", "1"),
    ("MITCAD_ADAPTIVE_LIVERETURN", "1"),
    ("MITCAD_ADAPTIVE_LIVESLIDE", "1"),
    ("MITCAD_ADAPTIVE_LIVEWALL", "1"),
    ("MITCAD_ADAPTIVE_LUMPPATH", "1"),
    ("MITCAD_ADAPTIVE_NEARMISS", "10"),
    ("MITCAD_ADAPTIVE_ONLYWAVE", "1"),
    ("MITCAD_ADAPTIVE_RECHECK", "4"),
    ("MITCAD_ADAPTIVE_REFUSE", "1"),
    ("MITCAD_ADAPTIVE_RISE", "1"),
    ("MITCAD_ADAPTIVE_ROUNDLINKS", "1"),
    ("MITCAD_ADAPTIVE_SPECTRY", "2"),
    ("MITCAD_ADAPTIVE_SPIRAL", "2"),
    ("MITCAD_ADAPTIVE_SPLITLIFT", "4"),
    ("MITCAD_ADAPTIVE_SPLITLONG", "6"),
    ("MITCAD_ADAPTIVE_SPLITTHIN", "12"),
    ("MITCAD_ADAPTIVE_THINBEST", "1"),
    ("MITCAD_ADAPTIVE_WALLLINE", "0.25"),
    ("MITCAD_ADAPTIVE_WALLSTART", "0.5,1.5,0.8,3.0,0.8"),
    ("MITCAD_ADAPTIVE_WEB", "0"),
];

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// The settled settings on this thread, or not, until it goes.
pub(in crate::ops) struct On(bool);

impl On {
    pub fn set(on: bool) -> On {
        On(ON.replace(on))
    }

    fn here() -> bool {
        ON.get()
    }
}

/// `work` for another thread, by the settings of this one, and stopped as
/// this one is.
pub(in crate::ops) fn carried<R>(work: impl FnOnce() -> R) -> impl FnOnce() -> R {
    let on = On::here();
    let asking = crate::stop::asking();
    move || {
        let _settled = On::set(on);
        let _stop = crate::stop::stop_when(asking);
        work()
    }
}

impl Drop for On {
    fn drop(&mut self) {
        ON.set(self.0);
    }
}

/// What the environment has under `name`, where it is read at all.
fn knob(name: &str) -> Result<String, VarError> {
    if cfg!(any(test, feature = "adaptive-knobs")) {
        std::env::var(name)
    } else {
        Err(VarError::NotPresent)
    }
}

/// Whether the environment asks for `name` (what is traced or timed).
pub(in crate::ops) fn asked(name: &str) -> bool {
    knob(name).is_ok()
}

/// The setting `name` as text.
pub(super) fn setting(name: &str) -> Result<String, VarError> {
    knob(name).or_else(|none| {
        SETTLED
            .iter()
            .find(|(n, _)| On::here() && *n == name)
            .map_or(Err(none), |(_, value)| Ok((*value).to_owned()))
    })
}

/// A setting read once: as it is by default, and as it is settled.
pub(super) struct Once<T>([OnceLock<T>; 2]);

impl<T> Once<T> {
    pub const fn new() -> Once<T> {
        Once([OnceLock::new(), OnceLock::new()])
    }

    pub fn get_or_init(&self, read: impl FnOnce() -> T) -> &T {
        self.0[usize::from(On::here())].get_or_init(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settled_settings_are_an_operations_own() {
        static ONCE: Once<Option<String>> = Once::new();
        let name = SETTLED[0].0;
        let read = || ONCE.get_or_init(|| setting(name).ok()).clone();
        let before = read();
        {
            let _on = On::set(true);
            let settled = read();
            assert!(settled.is_some());
            std::thread::scope(|scope| {
                assert_eq!(scope.spawn(read).join().unwrap(), before);
                assert_eq!(scope.spawn(carried(read)).join().unwrap(), settled);
            });
            {
                let _off = On::set(false);
                assert_eq!(read(), before);
            }
            assert_eq!(read(), settled);
        }
        assert_eq!(read(), before);
    }

    /// A thread that does not take them over would plan its part of the
    /// path by the others.
    #[test]
    fn every_thread_takes_the_settings_over() {
        for source in [
            include_str!("../adaptive.rs"),
            include_str!("walk.rs"),
            include_str!("../roughing.rs"),
        ] {
            let source = source.split("mod tests {").next().unwrap_or_default();
            for (at, _) in source.match_indices(".spawn(") {
                let work = &source[at + ".spawn(".len()..];
                assert!(
                    work.starts_with("carried("),
                    "{}",
                    work.chars().take(60).collect::<String>()
                );
            }
        }
    }
}
