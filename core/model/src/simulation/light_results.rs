// SPDX-License-Identifier: MIT
//! Results of a study that has no finite element mesh (mitcad#6074): a
//! small JSON file of the study kind's own form, named by the results key
//! as the others are (`<key>.propeller.json`), kept, counted and cleared
//! in the same folder ([`ResultsFolder`]), and the last results of each
//! study in the session.
//!
//! A kind of study gives its results type [`LightResults`] and its file
//! ending a line in [`SUFFIXES`].

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::cache::ResultsFolder;
use super::study_identity::StudyId;

/// The endings of the files, each after the key and a full stop.
pub const SUFFIXES: &[&str] = &[
    super::propeller::RESULTS_SUFFIX,
    super::wind_turbine::RESULTS_SUFFIX,
    super::fan::RESULTS_SUFFIX,
    super::pump::RESULTS_SUFFIX,
    super::aerodynamics::RESULTS_SUFFIX,
    // A loudspeaker study's two solves, which write their own files
    // (mitcad#7998).
    super::loudspeaker_inside::RESULTS_SUFFIX,
    super::loudspeaker_outside::RESULTS_SUFFIX,
];

/// The results of a kind of study without a finite element mesh.
pub trait LightResults: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// The file's ending, one of [`SUFFIXES`].
    const SUFFIX: &'static str;

    /// The key of what they were computed from.
    fn key(&self) -> &str;
}

/// The last results of each study in this session, by its identity
/// (mitcad#7414), current or not (their key tells).
pub struct SessionResults<T> {
    by_study: Mutex<HashMap<StudyId, Arc<T>>>,
}

impl<T> Default for SessionResults<T> {
    fn default() -> Self {
        Self {
            by_study: Mutex::default(),
        }
    }
}

impl<T> SessionResults<T> {
    /// The last results of a study.
    pub fn get(&self, study: StudyId) -> Option<Arc<T>> {
        let map = self.by_study.lock().unwrap_or_else(PoisonError::into_inner);
        map.get(&study).cloned()
    }

    /// Keeps a study's results.
    pub fn put(&self, study: StudyId, results: Arc<T>) {
        let mut map = self.by_study.lock().unwrap_or_else(PoisonError::into_inner);
        map.insert(study, results);
    }

    /// Puts back what a study had before, or nothing.
    pub fn restore(&self, study: StudyId, before: Option<Arc<T>>) {
        let mut map = self.by_study.lock().unwrap_or_else(PoisonError::into_inner);
        match before {
            Some(results) => map.insert(study, results),
            None => map.remove(&study),
        };
    }
}

impl ResultsFolder {
    /// The file of a key's results of the kind `T`.
    pub fn light_path<T: LightResults>(&self, key: &str) -> PathBuf {
        self.folder().join(format!("{key}.{}", T::SUFFIX))
    }

    /// The results of a key, None when the folder has none. A damaged file
    /// is an error in words.
    pub fn read_light<T: LightResults>(&self, key: &str) -> io::Result<Option<T>> {
        let text = match fs::read_to_string(self.light_path::<T>(key)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let damaged = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
        let results: T = serde_json::from_str(&text)
            .map_err(|e| damaged(format!("the results file of {key} is damaged: {e}")))?;
        if results.key() != key {
            return Err(damaged(format!(
                "the results file of {key} holds the results of {}",
                results.key()
            )));
        }
        Ok(Some(results))
    }

    /// Writes results under their key, whole or not at all (a temporary
    /// file renamed into place).
    pub fn write_light<T: LightResults>(&self, results: &T) -> io::Result<PathBuf> {
        fs::create_dir_all(self.folder())?;
        let path = self.light_path::<T>(results.key());
        let temporary = self
            .folder()
            .join(format!(".{}.{}.tmp", results.key(), T::SUFFIX));
        fs::write(&temporary, serde_json::to_vec(results)?)?;
        fs::rename(&temporary, &path)?;
        Ok(path)
    }
}
