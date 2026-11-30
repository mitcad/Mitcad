// SPDX-License-Identifier: MIT
//! The time scale of a slower machine (MITCAD_TEST_TIME_SCALE, mitcad#2683;
//! the crate mitcad-test-time parses it).
//!
//! ctest takes no factor of its own, and a test's TIMEOUT wins over every
//! default: the build multiplies the timeouts when it is configured
//! (cmake/TestTimeScale.cmake) and writes the factor it applied to
//! `<build>/test-time-scale.txt`. The runner reads both: the variable of
//! its own run (which the tests that check their own speed and the corpus
//! children read too) and the factor the build's timeouts carry, names
//! them in its report's head, and says when they differ, as the timeouts
//! are then not those of this run.

use std::fs;
use std::path::Path;

/// The file the build's configuration writes its factor to.
pub const CONFIGURED: &str = "test-time-scale.txt";

/// The factors of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeScale {
    /// MITCAD_TEST_TIME_SCALE of this run.
    pub run: u32,
    /// The factor the build's ctest timeouts were configured with (1 when
    /// the build wrote none).
    pub configured: u32,
}

impl TimeScale {
    /// This run's variable and the build's configured factor; an error for
    /// a malformed variable or file.
    pub fn read(build: &Path) -> Result<TimeScale, String> {
        let run = mitcad_test_time::factor_of_environment()?;
        let configured = match fs::read_to_string(build.join(CONFIGURED)) {
            Ok(text) => mitcad_test_time::parse(Some(text.trim()))
                .map_err(|e| format!("{}: {e}", build.join(CONFIGURED).display()))?,
            Err(_) => 1,
        };
        Ok(TimeScale { run, configured })
    }

    /// The report head's line: none when both are 1.
    pub fn line(self) -> Option<String> {
        let TimeScale { run, configured } = self;
        if run == configured {
            return (run != 1).then(|| {
                format!(
                    "Time scale {run} (MITCAD_TEST_TIME_SCALE): the ctests' timeouts and the tests' own \
                     speed checks {run} times as long"
                )
            });
        }
        Some(format!(
            "Time scale {run} (MITCAD_TEST_TIME_SCALE), but the build's ctest timeouts were configured with \
             time scale {configured}: configure the build again with the variable of this run"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_line_without_a_scale() {
        let one = TimeScale {
            run: 1,
            configured: 1,
        };
        assert_eq!(one.line(), None);
    }

    #[test]
    fn a_scale_the_build_has_is_named() {
        let three = TimeScale {
            run: 3,
            configured: 3,
        };
        assert_eq!(
            three.line().unwrap(),
            "Time scale 3 (MITCAD_TEST_TIME_SCALE): the ctests' timeouts and the tests' own speed checks \
             3 times as long"
        );
    }

    #[test]
    fn a_build_of_another_scale_is_named() {
        let unset = TimeScale {
            run: 1,
            configured: 3,
        };
        assert_eq!(
            unset.line().unwrap(),
            "Time scale 1 (MITCAD_TEST_TIME_SCALE), but the build's ctest timeouts were configured with \
             time scale 3: configure the build again with the variable of this run"
        );
    }

    #[test]
    fn the_build_s_factor_is_read_from_its_file() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-time-scale-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CONFIGURED);
        let _ = fs::remove_file(&path);
        let without = TimeScale::read(&dir).unwrap();
        assert_eq!(without.configured, 1);
        fs::write(&path, "3\n").unwrap();
        assert_eq!(TimeScale::read(&dir).unwrap().configured, 3);
        fs::write(&path, "x\n").unwrap();
        let error = TimeScale::read(&dir).unwrap_err();
        assert!(
            error.ends_with(
                "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"x\""
            ),
            "{error}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
