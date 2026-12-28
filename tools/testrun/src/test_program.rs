// SPDX-License-Identifier: MIT
//! Programs the crate's unit tests write and then start (mitcad#5265), and
//! files that no other test's child process may hold open (mitcad#7040).
//!
//! The unit tests run on parallel threads of one process, and many of them
//! start child processes. Linux refuses to start a program while any process
//! holds it open for writing (`Text file busy`, ETXTBSY). A child started on
//! another thread gets a copy of each descriptor this process has open at
//! that moment and holds it until it starts its own program (close-on-exec
//! closes it only then). A test that wrote its stand-in program with
//! `fs::write` and started it right after its own descriptor was closed
//! could meet such a child, started while the write was open, and fail to
//! start the program.
//!
//! [`write_program`] writes the program from a process of its own, waited
//! for: this process never holds the program open for writing, so no child
//! of it ever gets a copy, and when the function returns the only writer
//! has ended. The program can be started at once, whatever the other
//! threads start meanwhile. The integration tests (`tests/`) are not
//! concerned: ctest runs each of them in a process of its own
//! (core/cargo-tests.cmake).
//!
//! [`write_file`] does the same for a plain file: a test that asks which
//! processes hold its files (`scratch::holders`) would otherwise find such a
//! child holding one that the test itself has closed (mitcad#7040).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `text` into the file `path` (created or replaced) through `sh`'s
/// `printf`.
pub(crate) fn write_file(path: &Path, text: &str) {
    let status = Command::new("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh", text])
        .arg(path)
        .stdin(Stdio::null())
        .status()
        .unwrap_or_else(|e| panic!("cannot start sh to write {}: {e}", path.display()));
    assert!(
        status.success(),
        "cannot write {}: {status}",
        path.display()
    );
}

/// Writes `text` into the program `path` (`write_file`) and makes it
/// executable.
pub(crate) fn write_program(path: &Path, text: &str) {
    write_file(path, text);
    // chmod opens nothing for writing.
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    /// The case of mitcad#5265: programs written and started at once while
    /// other threads keep starting processes, as the crate's other unit
    /// tests do. Each starts and runs as written.
    #[test]
    fn a_written_program_starts_while_other_threads_start_processes() {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-written-program-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let starters: Vec<_> = (0..4)
            .map(|_| {
                let stop = Arc::clone(&stop);
                thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        let _ = Command::new("true").stdin(Stdio::null()).status();
                    }
                })
            })
            .collect();
        let mut failures = Vec::new();
        for n in 0..40 {
            let program = dir.join(format!("program-{n}"));
            write_program(&program, &format!("#!/bin/sh\necho \"{n} $1\"\n"));
            match Command::new(&program)
                .arg("ran")
                .stdin(Stdio::null())
                .output()
            {
                Ok(output) => {
                    let said = String::from_utf8_lossy(&output.stdout).into_owned();
                    if !output.status.success() || said != format!("{n} ran\n") {
                        failures.push(format!("{n}: {} said {said:?}", output.status));
                    }
                }
                Err(e) => failures.push(format!("{n}: cannot start: {e}")),
            }
        }
        stop.store(true, Ordering::SeqCst);
        for starter in starters {
            starter.join().unwrap();
        }
        assert_eq!(failures, Vec::<String>::new());
        // Replacing a program keeps it a program and its new text.
        let program = dir.join("program-0");
        write_program(&program, "#!/bin/sh\nexit 7\n");
        assert_eq!(
            Command::new(&program).status().unwrap().code(),
            Some(7),
            "{}",
            program.display()
        );
        assert_eq!(
            fs::metadata(&program).unwrap().permissions().mode() & 0o777,
            0o755
        );
        let _ = scratch::remove_tree(&dir);
    }
}
