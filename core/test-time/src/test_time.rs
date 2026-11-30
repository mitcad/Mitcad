// SPDX-License-Identifier: MIT
//! The time scale's parsing, limits and messages (the crate's documentation
//! in lib.rs). The file's name keeps its texts out of the model messages'
//! scan (tools/translations: sources whose names start with `test`).

use std::sync::OnceLock;
use std::time::Duration;

/// The environment variable.
pub const VARIABLE: &str = "MITCAD_TEST_TIME_SCALE";

/// The largest factor taken.
pub const MAX: u32 = 100;

/// The factor a value of the variable gives: 1 for none or an empty one;
/// an error for anything but a whole number from 1 to [`MAX`] written
/// without a sign, spaces or leading zeros.
pub fn parse(value: Option<&str>) -> Result<u32, String> {
    let Some(text) = value.filter(|t| !t.is_empty()) else {
        return Ok(1);
    };
    let digits = text.bytes().all(|b| b.is_ascii_digit()) && !text.starts_with('0');
    match text.parse::<u32>() {
        Ok(n) if digits && n <= MAX => Ok(n),
        _ => Err(format!(
            "{VARIABLE} must be a whole number from 1 to {MAX}, not \"{text}\""
        )),
    }
}

/// The factor from an environment read through `lookup` (the variable's
/// value, None when it is not set).
pub fn factor_from(lookup: impl FnOnce(&str) -> Option<String>) -> Result<u32, String> {
    parse(lookup(VARIABLE).as_deref())
}

/// The factor of this process's environment, read once; an error for a
/// value [`parse`] does not take.
pub fn factor_of_environment() -> Result<u32, String> {
    static FACTOR: OnceLock<Result<u32, String>> = OnceLock::new();
    FACTOR
        .get_or_init(|| {
            factor_from(|name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()))
        })
        .clone()
}

/// The factor of this process's environment; panics with the reason on a
/// value [`parse`] does not take (a test then fails with it).
pub fn factor() -> u32 {
    factor_of_environment().unwrap_or_else(|message| panic!("{message}"))
}

/// A limit as written in a test, times the factor of the environment.
pub fn limit(written: Duration) -> Duration {
    written * factor()
}

/// Seconds as a short number: 8, 0.25, 1.5.
fn seconds(d: Duration) -> String {
    format!("{}", d.as_secs_f64())
}

/// Whether `took` is under the limit as written times `factor`; else the
/// message that names what took how long and which limit applied.
pub fn check(what: &str, took: Duration, written: Duration, factor: u32) -> Result<(), String> {
    let applied = written * factor;
    if took < applied {
        return Ok(());
    }
    Err(format!(
        "{what} took {:.3} s, over its limit of {} s ({} s times the time scale {factor} of {VARIABLE})",
        took.as_secs_f64(),
        seconds(applied),
        seconds(written),
    ))
}

/// Asserts that `took` is under the limit as written times the factor of
/// the environment; the panic message says which limit applied.
#[track_caller]
pub fn assert_within(what: &str, took: Duration, written: Duration) {
    if let Err(message) = check(what, took, written, factor()) {
        panic!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unset_or_empty_variable_is_one() {
        assert_eq!(parse(None), Ok(1));
        assert_eq!(parse(Some("")), Ok(1));
        assert_eq!(factor_from(|_| None), Ok(1));
    }

    #[test]
    fn a_set_variable_is_its_whole_number() {
        assert_eq!(parse(Some("1")), Ok(1));
        assert_eq!(parse(Some("3")), Ok(3));
        assert_eq!(parse(Some("100")), Ok(100));
        assert_eq!(
            factor_from(|name| (name == VARIABLE).then(|| "3".to_owned())),
            Ok(3)
        );
    }

    #[test]
    fn other_values_are_refused_with_the_reason() {
        for bad in [
            "0",
            "101",
            "03",
            "1.5",
            "-2",
            "+2",
            " 3",
            "3 ",
            "three",
            "99999999999",
        ] {
            let error = parse(Some(bad)).unwrap_err();
            assert_eq!(
                error,
                format!(
                    "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"{bad}\""
                )
            );
        }
    }

    #[test]
    fn the_limit_is_the_written_one_times_the_factor() {
        let written = Duration::from_secs(8);
        assert_eq!(check("x", Duration::from_secs_f64(7.9), written, 1), Ok(()));
        assert_eq!(check("x", Duration::from_secs(20), written, 3), Ok(()));
        // Under the limit, not at it, as the tests' own `<` checks were.
        assert!(check("x", Duration::from_secs(24), written, 3).is_err());
    }

    #[test]
    fn the_failure_says_which_limit_applied() {
        let unset = check(
            "the face's check",
            Duration::from_secs_f64(9.5),
            Duration::from_secs(8),
            1,
        );
        assert_eq!(
            unset.unwrap_err(),
            "the face's check took 9.500 s, over its limit of 8 s \
             (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)"
        );
        let set = check(
            "the boxing",
            Duration::from_secs_f64(0.8),
            Duration::from_millis(250),
            3,
        );
        assert_eq!(
            set.unwrap_err(),
            "the boxing took 0.800 s, over its limit of 0.75 s \
             (0.25 s times the time scale 3 of MITCAD_TEST_TIME_SCALE)"
        );
    }
}
