// SPDX-License-Identifier: MIT
//! The results cache of simulation studies (mitcad#1335, section 5):
//! solved results are kept as files in a folder (a project's
//! `.mitcad/cache/simulation`, or a temporary folder for an untitled
//! design), each named by the key of its inputs. The key is a fingerprint
//! of what is solved of the study's definition, the versions of its
//! bodies' shapes, the materials' values, the results format and the code
//! the results come from (the mesher's and the solver's sources,
//! [`SOURCE`]): any change of them gives another key, so results of other
//! inputs are out of date and never taken for current ones.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mitcad_fea::store::{self, StoredResults};

use super::{SimulationStudy, light_results};
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::transform::Transform;

/// The extension of a results file.
pub const EXTENSION: &str = "fea";
/// The extension of an airflow study's results file (mitcad#6076).
pub const AIRFLOW_EXTENSION: &str = "airflow";
/// The extension of a cooling study's results file (mitcad#6431).
pub const COOLING_EXTENSION: &str = "cooling";
/// The cache's folder in a project, relative to its root.
pub const PROJECT_FOLDER: &str = ".mitcad/cache/simulation";

/// What a study's results depend on, per body: its uid, its shape's
/// version and the material values the study uses for it.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyBody {
    pub body: BodyUid,
    pub version: u128,
    pub material: mitcad_fea::Material,
}

/// The fingerprint of the code the results come from: the model's
/// simulation code, the analysis mesher and the solver (`build.rs`). Part of
/// every key, so results kept from an earlier mesher or solver are out of
/// date.
pub const SOURCE: &str = env!("MITCAD_SIMULATION_SOURCE");

/// The key of a study's results: 32 hexadecimal digits. It follows the part
/// of the study that is solved ([`SimulationStudy::solved_part`]), so a
/// renamed study and a copy have the key of the same inputs (mitcad#7419).
///
/// Results kept under a key of another form are not looked for: [`SOURCE`]
/// is in every key, so a version that forms the key differently cannot tell
/// the keys an earlier one gave. They are out of date once, as after any
/// change of the solver.
pub fn results_key(study: &SimulationStudy, bodies: &[KeyBody]) -> String {
    let mut fingerprint = Fingerprint::new("simulation study");
    fingerprint.u64(u64::from(store::VERSION));
    fingerprint.str(SOURCE);
    let definition =
        serde_json::to_string(&study.solved_part()).expect("a study always serializes");
    fingerprint.str(&definition);
    fingerprint.u64(bodies.len() as u64);
    for body in bodies {
        fingerprint.str(&body.body.to_string());
        fingerprint.bytes(&body.version.to_le_bytes());
        let m = &body.material;
        fingerprint.str(&m.name);
        for value in [
            m.youngs_modulus,
            m.poisson_ratio,
            m.density,
            m.yield_strength,
        ] {
            match value {
                Some(v) => fingerprint.u8(1).bytes(&v.to_bits().to_le_bytes()),
                None => fingerprint.u8(0),
            };
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// A study's key with where its bodies are in the design (mitcad#3883):
/// `base` as it is while every body is where its component's own
/// coordinates put it (the keys of such studies stay as they were), else
/// a key that follows each body's placement, so moving an occurrence makes
/// the results out of date.
pub fn placements_key(base: &str, placements: &[Transform]) -> String {
    if placements.iter().all(Transform::is_identity) {
        return base.to_owned();
    }
    let mut fingerprint = Fingerprint::new("simulation-placements-v1");
    fingerprint.str(base);
    fingerprint.u64(placements.len() as u64);
    for placement in placements {
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// The key of a study with beams or shells (mitcad#4809): its joints of
/// BUILD (how each joins its bodies) and its shells' sheet metal
/// mid-surfaces make results out of date when they change.
pub fn structural_key(
    base: &str,
    joints: &[super::structural::StudyJoint],
    sheets: &[Option<super::structural::SheetMidSurface>],
) -> String {
    if joints.is_empty() && sheets.iter().all(Option::is_none) {
        return base.to_owned();
    }
    let mut fingerprint = Fingerprint::new("simulation-structural-v1");
    fingerprint.str(base);
    fingerprint.u64(joints.len() as u64);
    for joint in joints {
        fingerprint.u64(joint.bodies[0] as u64);
        fingerprint.u64(joint.bodies[1] as u64);
        fingerprint.str(&joint.joint);
        fingerprint.str(joint.connection.as_str());
    }
    let mut number = |value: f64| {
        fingerprint.bytes(&value.to_bits().to_le_bytes());
    };
    for sheet in sheets {
        let Some(sheet) = sheet else {
            number(0.0);
            continue;
        };
        number(sheet.thickness);
        for (point, normal) in &sheet.panels {
            point.iter().chain(normal).for_each(|v| number(*v));
        }
        for (centre, axis, radius) in &sheet.bends {
            centre.iter().chain(axis).for_each(|v| number(*v));
            number(*radius);
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// A folder of results files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultsFolder {
    folder: PathBuf,
}

impl ResultsFolder {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The cache folder of a project's root.
    pub fn of_project(root: &Path) -> Self {
        Self::new(root.join(PROJECT_FOLDER))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The file of a key.
    pub fn path(&self, key: &str) -> PathBuf {
        self.folder.join(format!("{key}.{EXTENSION}"))
    }

    /// The results of a key, None when the folder has none. A damaged file
    /// is an error in words.
    pub fn read(&self, key: &str) -> io::Result<Option<StoredResults>> {
        let bytes = match fs::read(self.path(key)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let results = store::decode(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        if results.key != key {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the results file of {key} holds the results of {}",
                    results.key
                ),
            ));
        }
        Ok(Some(results))
    }

    /// Writes results under their key, whole or not at all (a temporary
    /// file renamed into place).
    pub fn write(&self, results: &StoredResults) -> io::Result<PathBuf> {
        let written = self.write_until(results, &|| false)?;
        Ok(written.expect("nothing stops it"))
    }

    /// The same, made and written in blocks, unless `stop` says so before
    /// one of them (mitcad#6426): then None, with no part of the file left
    /// and an earlier file of the key as it was.
    pub fn write_until(
        &self,
        results: &StoredResults,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<Option<PathBuf>> {
        fs::create_dir_all(&self.folder)?;
        let path = self.path(&results.key);
        let temporary = self
            .folder
            .join(format!(".{}.{EXTENSION}.tmp", results.key));
        let mut stopped = false;
        let written = fs::File::create(&temporary).and_then(|mut file| {
            store::encode_to(results, &mut |block| {
                stopped = stop();
                if stopped {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                file.write_all(block)
            })
        });
        let done = written.and_then(|()| {
            stopped = stop();
            if stopped {
                return Err(io::ErrorKind::Interrupted.into());
            }
            fs::rename(&temporary, &path)
        });
        match done {
            Ok(()) => Ok(Some(path)),
            Err(e) => {
                // What was written of it, if anything.
                let _ = fs::remove_file(&temporary);
                if stopped { Ok(None) } else { Err(e) }
            }
        }
    }

    /// A file written beside its place and renamed into it.
    fn put(&self, key: &str, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let path = self.folder.join(format!("{key}.{extension}"));
        let temporary = self.folder.join(format!(".{key}.{extension}.tmp"));
        fs::write(&temporary, bytes)?;
        fs::rename(&temporary, &path)?;
        Ok(path)
    }

    /// The airflow results of a key (mitcad#6076), None when the folder has
    /// none. A damaged file is an error in words.
    pub fn read_airflow(&self, key: &str) -> io::Result<Option<mitcad_flow::Results>> {
        let path = self.folder.join(format!("{key}.{AIRFLOW_EXTENSION}"));
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let damaged = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
        let (found, results) =
            mitcad_flow::store::decode(&bytes).map_err(|e| damaged(e.to_string()))?;
        if found != key {
            return Err(damaged(format!(
                "the results file of {key} holds the results of {found}"
            )));
        }
        Ok(Some(results))
    }

    /// Writes airflow results under their key, whole or not at all.
    pub fn write_airflow(&self, key: &str, results: &mitcad_flow::Results) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.folder)?;
        self.put(
            key,
            AIRFLOW_EXTENSION,
            &mitcad_flow::store::encode(key, results),
        )
    }

    /// The cooling results of a key (mitcad#6431), None when the folder has
    /// none. A damaged file is an error in words.
    pub fn read_cooling(&self, key: &str) -> io::Result<Option<mitcad_flow::CoolingResults>> {
        let path = self.folder.join(format!("{key}.{COOLING_EXTENSION}"));
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let damaged = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
        let (found, results) =
            mitcad_flow::cooling_store::decode(&bytes).map_err(|e| damaged(e.to_string()))?;
        if found != key {
            return Err(damaged(format!(
                "the results file of {key} holds the results of {found}"
            )));
        }
        Ok(Some(results))
    }

    /// Writes cooling results under their key, whole or not at all.
    pub fn write_cooling(
        &self,
        key: &str,
        results: &mitcad_flow::CoolingResults,
    ) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.folder)?;
        self.put(
            key,
            COOLING_EXTENSION,
            &mitcad_flow::cooling_store::encode(key, results),
        )
    }

    /// The results files and their sizes in bytes.
    pub fn files(&self) -> io::Result<Vec<(PathBuf, u64)>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // Those without a mesh too (mitcad#6074).
            let light = |suffix: &&str| {
                name.strip_suffix(*suffix)
                    .is_some_and(|key| key.ends_with('.'))
            };
            let is_results = !name.starts_with('.')
                && (path.extension().is_some_and(|e| {
                    e == EXTENSION || e == AIRFLOW_EXTENSION || e == COOLING_EXTENSION
                }) || light_results::SUFFIXES.iter().any(light));
            if is_results && entry.file_type()?.is_file() {
                files.push((path, entry.metadata()?.len()));
            }
        }
        files.sort();
        Ok(files)
    }

    /// The bytes the results files take.
    pub fn size(&self) -> io::Result<u64> {
        Ok(self.files()?.iter().map(|(_, size)| size).sum())
    }

    /// Removes every results file; returns how many there were.
    pub fn clear(&self) -> io::Result<usize> {
        let files = self.files()?;
        for (path, _) in &files {
            fs::remove_file(path)?;
        }
        Ok(files.len())
    }
}
