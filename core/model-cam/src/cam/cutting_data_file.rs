// SPDX-License-Identifier: MIT
//! The shop's cutting data (calculator C1): one file in
//! the user's CAM library folder (`cam/cutting-data.json`, a folder the
//! shop may share), and one in a project's (mitcad#7226), shared by every
//! machine:
//!
//! `{"format": "mitcad-cam-cutting-data", "version": N, "mill_materials":
//! ["steel_1040", …], "router_materials": [...], "shop": {"steel_1040":
//! {"carbide_vc": 150, …}}}`.
//!
//! The material lists are what the pickers offer on a mill and on a router
//! (a machine whose rigidity is Router); `shop` holds the shop's own
//! numbers, each one given replacing the calculator's table. No file: the
//! default lists and no shop numbers. The file's `version` counts its saves;
//! a save names the version it read and is refused when another save came
//! in between (as the tool libraries').
//!
//! In a project with a file of its own the project's numbers count first,
//! one by one, then the user's, then the calculator's table
//! ([`UsedCuttingData`]); its material lists are the project's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_cam::cutting_data::{ShopNumbers, WorkMaterial};
use serde::{Deserialize, Serialize};

use super::library::CamLibrary;
use super::places::reading_places;
use super::tool_library::{check_expected, current_version};

pub const CUTTING_DATA_FORMAT: &str = "mitcad-cam-cutting-data";
/// The file in the user's CAM library folder.
pub const CUTTING_DATA_FILE: &str = "cam/cutting-data.json";

/// The materials a mill offers by default: the 8 most shops cut.
pub const DEFAULT_MILL_MATERIALS: &[WorkMaterial] = &[
    WorkMaterial::Steel1040,
    WorkMaterial::Steel4140,
    WorkMaterial::Stainless304,
    WorkMaterial::Stainless316,
    WorkMaterial::Aluminium6061,
    WorkMaterial::Aluminium7075,
    WorkMaterial::BrassC360,
    WorkMaterial::Plastic,
];

/// The materials a router offers by default.
pub const DEFAULT_ROUTER_MATERIALS: &[WorkMaterial] = &[
    WorkMaterial::Softwood,
    WorkMaterial::Hardwood,
    WorkMaterial::Mdf,
    WorkMaterial::Plywood,
    WorkMaterial::Plastic,
    WorkMaterial::Aluminium6061,
];

/// The shop's cutting data as the file holds it (version 0: no file).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CuttingData {
    #[serde(default)]
    pub version: u32,
    pub mill_materials: Vec<WorkMaterial>,
    pub router_materials: Vec<WorkMaterial>,
    /// By material; a material without numbers is left out.
    #[serde(default)]
    pub shop: BTreeMap<WorkMaterial, ShopNumbers>,
}

impl Default for CuttingData {
    fn default() -> Self {
        CuttingData {
            version: 0,
            mill_materials: DEFAULT_MILL_MATERIALS.to_vec(),
            router_materials: DEFAULT_ROUTER_MATERIALS.to_vec(),
            shop: BTreeMap::new(),
        }
    }
}

impl CuttingData {
    /// The shop's numbers for a material, none when it has none.
    pub fn shop_numbers(&self, material: WorkMaterial) -> Option<ShopNumbers> {
        self.shop.get(&material).copied()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CuttingDataFile {
    format: String,
    version: u32,
    mill_materials: Vec<WorkMaterial>,
    router_materials: Vec<WorkMaterial>,
    #[serde(default)]
    shop: BTreeMap<WorkMaterial, ShopNumbers>,
}

/// Checks a cutting data's lists and numbers, in words.
pub fn check_cutting_data(data: &CuttingData) -> Result<(), String> {
    for (what, list) in [
        ("mill", &data.mill_materials),
        ("router", &data.router_materials),
    ] {
        if list.is_empty() {
            return Err(format!(
                "The {what} materials list is empty: keep at least one material."
            ));
        }
        for (i, m) in list.iter().enumerate() {
            if list[..i].contains(m) {
                return Err(format!(
                    "{} is twice in the {what} materials list.",
                    m.label()
                ));
            }
        }
    }
    for (material, numbers) in &data.shop {
        let values = [
            numbers.carbide_vc,
            numbers.carbide_fz10,
            numbers.hss_vc,
            numbers.hss_fz10,
            numbers.carbide_drill_vc,
            numbers.carbide_drill_f10,
            numbers.hss_drill_vc,
            numbers.hss_drill_f10,
            numbers.tap_vc,
        ];
        if values
            .iter()
            .flatten()
            .any(|v| !(v.is_finite() && *v > 0.0 && *v < 10_000.0))
        {
            return Err(format!(
                "A shop number for {} is not a number above zero.",
                material.label()
            ));
        }
    }
    Ok(())
}

/// The file read: refused in words when it is damaged.
pub fn parse_cutting_data(text: &str) -> Result<CuttingData, String> {
    let file: CuttingDataFile = serde_json::from_str(text)
        .map_err(|e| format!("The cutting data file cannot be read: {e}"))?;
    if file.format != CUTTING_DATA_FORMAT {
        return Err("The cutting data file is not a MitCad cutting data file.".to_owned());
    }
    let data = CuttingData {
        version: file.version,
        mill_materials: file.mill_materials,
        router_materials: file.router_materials,
        shop: file.shop,
    };
    check_cutting_data(&data)?;
    Ok(data)
}

/// The file's text for `data` at `version`.
pub fn cutting_data_text(data: &CuttingData, version: u32) -> String {
    let file = CuttingDataFile {
        format: CUTTING_DATA_FORMAT.to_owned(),
        version,
        mill_materials: data.mill_materials.clone(),
        router_materials: data.router_materials.clone(),
        shop: data
            .shop
            .iter()
            .filter(|(_, n)| **n != ShopNumbers::default())
            .map(|(m, n)| (*m, *n))
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
    text.push('\n');
    text
}

/// The cutting data of a library folder: the defaults when it has no file.
pub fn read_cutting_data(folder: &Path) -> Result<CuttingData, String> {
    match std::fs::read_to_string(folder.join(CUTTING_DATA_FILE)) {
        Ok(text) => parse_cutting_data(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(CuttingData::default()),
        Err(e) => Err(format!("The cutting data file cannot be read: {e}")),
    }
}

/// Writes the cutting data as the next version of the folder's file;
/// refused when the file's version is no longer `expected` (0: there must
/// be none yet). Returns the file and its new version.
pub fn write_cutting_data(
    folder: &Path,
    data: &CuttingData,
    expected: Option<u32>,
) -> Result<(PathBuf, u32), String> {
    check_cutting_data(data)?;
    let path = folder.join(CUTTING_DATA_FILE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("The library folder cannot be made: {e}"))?;
    }
    let now = current_version(&path, |t| parse_cutting_data(t).ok().map(|d| d.version));
    check_expected("The cutting data", expected, now)?;
    let version = now + 1;
    crate::file::write_atomically(&path, cutting_data_text(data, version).as_bytes())
        .map_err(|e| format!("The cutting data cannot be written: {e}"))?;
    Ok((path, version))
}

/// The cutting data as the calculator uses it (mitcad#7226): the project's
/// numbers, then the user's, each with the library it is from; a number in
/// neither is the calculator's own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsedCuttingData {
    pub data: CuttingData,
    /// By material and number (`carbide_vc`…): the library it is from.
    pub from: BTreeMap<WorkMaterial, BTreeMap<String, CamLibrary>>,
    /// The library the material lists are from; None: MitCad's.
    pub lists_from: Option<CamLibrary>,
    /// The files that could not be read, in words: left out.
    pub problems: Vec<String>,
}

/// A material's numbers by their names, those not given left out.
fn numbers_by_name(numbers: &ShopNumbers) -> serde_json::Map<String, serde_json::Value> {
    match serde_json::to_value(numbers) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

/// Several libraries' cutting data together, the first given counting
/// first, number by number. The version is the first file's.
pub fn used_of(files: &[(CamLibrary, CuttingData)]) -> UsedCuttingData {
    let mut used = UsedCuttingData::default();
    let mut together: BTreeMap<WorkMaterial, serde_json::Map<String, serde_json::Value>> =
        BTreeMap::new();
    for (library, data) in files {
        if data.version == 0 {
            continue; // no file
        }
        if used.lists_from.is_none() {
            used.lists_from = Some(*library);
            used.data.version = data.version;
            used.data.mill_materials.clone_from(&data.mill_materials);
            used.data
                .router_materials
                .clone_from(&data.router_materials);
        }
        for (material, numbers) in &data.shop {
            for (name, value) in numbers_by_name(numbers) {
                let kept = together.entry(*material).or_default();
                if !kept.contains_key(&name) {
                    kept.insert(name.clone(), value);
                    used.from
                        .entry(*material)
                        .or_default()
                        .insert(name, *library);
                }
            }
        }
    }
    used.data.shop = together
        .into_iter()
        .filter_map(|(material, map)| {
            serde_json::from_value(serde_json::Value::Object(map))
                .ok()
                .map(|numbers| (material, numbers))
        })
        .collect();
    used
}

/// The cutting data used in a project (None: outside one), a damaged file
/// left out and told.
pub fn used_cutting_data(project: Option<&Path>) -> UsedCuttingData {
    let mut files = Vec::new();
    let mut problems = Vec::new();
    for (library, folder) in reading_places(project) {
        match read_cutting_data(&folder) {
            Ok(data) => files.push((library, data)),
            Err(e) => problems.push(e),
        }
    }
    let mut used = used_of(&files);
    used.problems = problems;
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(version: u32, vc: Option<f64>, fz: Option<f64>) -> CuttingData {
        CuttingData {
            version,
            mill_materials: vec![WorkMaterial::Steel1040],
            shop: BTreeMap::from([(
                WorkMaterial::Steel1040,
                ShopNumbers {
                    carbide_vc: vc,
                    carbide_fz10: fz,
                    ..ShopNumbers::default()
                },
            )]),
            ..CuttingData::default()
        }
    }

    #[test]
    fn the_projects_numbers_count_first_one_by_one() {
        let used = used_of(&[
            (CamLibrary::Project, data(3, Some(150.0), None)),
            (CamLibrary::User, data(7, Some(120.0), Some(0.05))),
        ]);
        let numbers = used.data.shop_numbers(WorkMaterial::Steel1040).unwrap();
        assert_eq!(numbers.carbide_vc, Some(150.0));
        assert_eq!(numbers.carbide_fz10, Some(0.05));
        assert_eq!(numbers.hss_vc, None);
        let from = &used.from[&WorkMaterial::Steel1040];
        assert_eq!(from["carbide_vc"], CamLibrary::Project);
        assert_eq!(from["carbide_fz10"], CamLibrary::User);
        assert_eq!(from.len(), 2);
        assert_eq!(used.lists_from, Some(CamLibrary::Project));
        assert_eq!(used.data.mill_materials, vec![WorkMaterial::Steel1040]);
    }

    #[test]
    fn a_place_without_a_file_gives_nothing() {
        let used = used_of(&[
            (CamLibrary::Project, CuttingData::default()),
            (CamLibrary::User, data(1, Some(120.0), None)),
        ]);
        assert_eq!(used.lists_from, Some(CamLibrary::User));
        assert_eq!(
            used.from[&WorkMaterial::Steel1040]["carbide_vc"],
            CamLibrary::User
        );
        let none = used_of(&[(CamLibrary::User, CuttingData::default())]);
        assert_eq!(none, UsedCuttingData::default());
    }
}
