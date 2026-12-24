// SPDX-License-Identifier: MIT
//! One project of the corpus, read once for all the checks of it: reading
//! the largest one takes most of a check's time, and each test runs in a
//! process of its own (mitcad#6058).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Instant;

use mitcad_rvt::RvtFile;
use mitcad_rvt::elements::Model;

/// A project read from the corpus.
pub struct Project {
    /// The start of its content id, as the checks name it.
    pub id: &'static str,
    /// The corpus folder.
    pub dir: PathBuf,
    /// The file's path in it.
    pub path: String,
    pub model: Model,
}

/// A check of a project: its name and the function, which panics when it
/// fails.
pub type Check = (&'static str, fn(&Project));

/// Functions as [`Check`]s, each with its name.
macro_rules! checks {
    ($($module:ident :: $check:ident),+ $(,)?) => {
        &[$((stringify!($check), $module::$check as fn(&$crate::project::Project))),+]
    };
}

/// A corpus file by the start of its content id: the corpus folder and the
/// file's path there; `None` without the corpus or the file.
fn corpus_file(id: &str) -> Option<(PathBuf, String)> {
    let dir = PathBuf::from(std::env::var_os("MITCAD_RVT_CORPUS")?);
    let index = std::fs::read_to_string(dir.join("index.tsv")).ok()?;
    let path = index.lines().find_map(|line| {
        let mut cols = line.split('\t');
        let path = cols.next()?;
        cols.next()?.starts_with(id).then(|| path.to_string())
    })?;
    dir.join(&path).is_file().then_some((dir, path))
}

/// Reads the project once and runs every check on it, also after one has
/// failed; prints how long each step took and fails with the names of the
/// checks that failed. Skipped without the file.
pub fn run(id: &'static str, checks: &[Check]) {
    let Some((dir, path)) = corpus_file(id) else {
        eprintln!("MITCAD_RVT_CORPUS has no {id}: skipped");
        return;
    };
    let started = Instant::now();
    let file = RvtFile::open(&dir.join(&path)).unwrap();
    let schema = file.schema().unwrap();
    let model = Model::read(&file, &schema).unwrap();
    let project = Project {
        id,
        dir,
        path,
        model,
    };
    eprintln!("{id}: read in {:.1} s", started.elapsed().as_secs_f64());
    let mut failed = Vec::new();
    for (name, check) in checks {
        let started = Instant::now();
        // (The project is only read; the panic's message is printed as it
        // happens.)
        let passed = catch_unwind(AssertUnwindSafe(|| check(&project))).is_ok();
        eprintln!(
            "{id}: {name}: {} in {:.1} s",
            if passed { "passed" } else { "FAILED" },
            started.elapsed().as_secs_f64()
        );
        if !passed {
            failed.push(*name);
        }
    }
    assert!(failed.is_empty(), "{id}: failed: {}", failed.join(", "));
}
