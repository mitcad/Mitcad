// SPDX-License-Identifier: MIT
//! Holders of the user's own made from a part (TL6b, docs/cam.md "Tool
//! holders"): a body modelled as the holder sits in the spindle (its axis
//! on Z, the gauge line on the XY plane, the holder hanging down) saved
//! into the user's library as a holder file
//! ([`crate::cam::library::HolderFile`]): its revolved outline below the
//! gauge line for the checks and the body's mesh for the picture. A tool
//! whose holder names it uses it before the library's generated holders;
//! the design keeps a copy ([`crate::cam::DesignHolder`]) once one of its
//! tools names it, so it simulates the same elsewhere. The simulation never
//! opens the part.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::engine::holder::{PartHolder, holder_from_mesh};
use crate::cam::library::{self, CamLibrary, HOLDER_FORMAT, HolderFile, HolderSource};
use crate::cam::{CamState, DesignHolder};
use crate::exchange::MeshTolerance;
use crate::ids::BodyUid;
use crate::kernel::Kernel;

/// The deviations a holder's body is meshed with (mm), finest first: the
/// first whose mesh has at most [`PICTURE_TRIANGLES`] triangles is kept.
const DEVIATIONS: [f64; 5] = [0.01, 0.02, 0.05, 0.1, 0.2];
/// The triangles a holder's picture aims at.
const PICTURE_TRIANGLES: usize = 20_000;

/// A holder file's id from its name: lower-case letters and digits with
/// hyphens.
fn id_of(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    let id: String = id.trim_end_matches('-').chars().take(56).collect();
    if id.is_empty() {
        "holder".to_owned()
    } else {
        id
    }
}

/// The largest radius of an outline.
fn radius(outline: &[[f64; 2]]) -> f64 {
    outline.iter().map(|p| p[0]).fold(0.0, f64::max)
}

/// Commands and queries of this file, on a design's CAM.
pub trait CamPartHoldersCamStateCommands {
    /// The design's holder of the user's own a tool's holder text names
    /// (case and spaces free), read.
    fn holder_named(&self, name: &str) -> Option<HolderFile>;
}

impl CamPartHoldersCamStateCommands for CamState {
    fn holder_named(&self, name: &str) -> Option<HolderFile> {
        let key = HolderFile::key(name);
        self.holders
            .iter()
            .filter_map(|h| h.read().ok())
            .find(|h| HolderFile::key(&h.name) == key)
    }
}

/// Commands and queries of this file, on a document.
pub trait CamPartHoldersCommands<K: Kernel> {
    /// The `cam_holder_from_body` query: the holder a body would save as
    /// (Save as Holder… shows it before OK), refused in words when it makes
    /// none.
    fn cam_holder_from_body_json(
        &self,
        body: BodyUid,
        deviation: Option<f64>,
    ) -> Result<Value, ModelError>;

    /// Saves a body as a holder of the user's own into the user's library
    /// (`cam_holder_save`): named `name`, its file's id made from the name.
    /// A holder of that name in the library is replaced only with
    /// `replace`; refused in words otherwise. The design is unchanged.
    fn save_cam_holder(
        &self,
        body: BodyUid,
        name: &str,
        deviation: Option<f64>,
        replace: bool,
    ) -> Result<Value, ModelError>;

    /// The holders of the user's own (`cam_holders`' `own`): the design's,
    /// then the user's library's not in the design, by name; each `{name,
    /// id, gauge_length, diameter, in_design, library}`.
    fn cam_own_holders_json(&self) -> Vec<Value>;

    /// A milling tool's holder as the pictures draw it and the tool
    /// editor's note on it: a holder of the user's own its text names
    /// (with its mesh when `mesh`), else the holder library's (TL6a).
    fn cam_tool_holder(&self, tool: &crate::cam::CamTool, mesh: bool) -> (Value, Option<String>);

    /// The holder of the user's own a tool's holder text names: the
    /// design's, else the user's library's.
    fn cam_own_holder(&self, name: &str) -> Option<HolderFile>;
}

impl<K: Kernel> CamPartHoldersCommands<K> for Document<K> {
    fn cam_holder_from_body_json(
        &self,
        body: BodyUid,
        deviation: Option<f64>,
    ) -> Result<Value, ModelError> {
        let holder = self.cam_holder_of_body(body, deviation)?;
        Ok(json!({
            "name": self.body_name(body),
            "gauge_length": holder.gauge_length,
            "diameter": 2.0 * radius(&holder.outline),
            "outline": holder.outline,
            "triangles": holder.mesh.triangles.len(),
        }))
    }

    fn save_cam_holder(
        &self,
        body: BodyUid,
        name: &str,
        deviation: Option<f64>,
        replace: bool,
    ) -> Result<Value, ModelError> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err(invalid("Name the holder."));
        }
        let holder = self.cam_holder_of_body(body, deviation)?;
        let folder = library::library_folder(CamLibrary::User, None).map_err(invalid)?;
        let (found, _) = library::read_holders(CamLibrary::User, &folder);
        let key = HolderFile::key(&name);
        let same = found
            .iter()
            .find(|h| HolderFile::key(&h.holder.name) == key);
        if same.is_some() && !replace {
            return Err(invalid(format!(
                "Your library has a holder named {name}: replace it, or give this one another name."
            )));
        }
        let id = match same {
            Some(h) => h.id.clone(),
            None => {
                let base = id_of(&name);
                let mut id = base.clone();
                let mut n = 2;
                while found.iter().any(|h| h.id == id) {
                    id = format!("{base}-{n}");
                    n += 1;
                }
                id
            }
        };
        let file = HolderFile {
            format: HOLDER_FORMAT.to_owned(),
            version: 1,
            name: name.clone(),
            gauge_length: holder.gauge_length,
            outline: holder.outline,
            mesh: holder.mesh,
            source: Some(HolderSource {
                file: None,
                body: self.body_name(body),
            }),
        };
        let path = library::write_holder(&folder, &id, &file).map_err(invalid)?;
        Ok(json!({
            "id": id,
            "name": name,
            "path": path.display().to_string(),
            "gauge_length": file.gauge_length,
            "diameter": 2.0 * radius(&file.outline),
            "replaced": same.is_some(),
        }))
    }

    fn cam_own_holders_json(&self) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        for kept in &self.state().cam.holders {
            if let Ok(h) = kept.read() {
                keys.push(HolderFile::key(&h.name));
                out.push(
                    json!({"name": h.name, "id": kept.id, "gauge_length": h.gauge_length,
                                "diameter": 2.0 * radius(&h.outline), "in_design": true,
                                "library": "design"}),
                );
            }
        }
        if let Ok(folder) = library::library_folder(CamLibrary::User, None) {
            for h in library::read_holders(CamLibrary::User, &folder).0 {
                if keys.contains(&HolderFile::key(&h.holder.name)) {
                    continue;
                }
                out.push(json!({"name": h.holder.name, "id": h.id,
                                "gauge_length": h.holder.gauge_length,
                                "diameter": 2.0 * radius(&h.holder.outline), "in_design": false,
                                "library": "user", "path": h.path.display().to_string()}));
            }
        }
        out
    }

    fn cam_tool_holder(&self, tool: &crate::cam::CamTool, mesh: bool) -> (Value, Option<String>) {
        if !tool.shape.is_turning()
            && let Some(own) = tool.holder.as_deref().and_then(|n| self.cam_own_holder(n))
        {
            let mut value = json!({
                "name": own.name,
                "profile": own.outline,
                "gauge_length": own.gauge_length,
                "nose_length": 0.0,
                "own": true,
            });
            if mesh {
                let vertices: Vec<f32> = own.mesh.vertices.iter().flatten().copied().collect();
                let triangles: Vec<u32> = own.mesh.triangles.iter().flatten().copied().collect();
                value["mesh"] = json!({"vertices": vertices, "triangles": triangles});
            }
            return (value, None);
        }
        (
            json!(tool.library_holder().and_then(Result::ok)),
            tool.holder_note(),
        )
    }

    fn cam_own_holder(&self, name: &str) -> Option<HolderFile> {
        if name.trim().is_empty() {
            return None;
        }
        self.state().cam.holder_named(name).or_else(|| {
            let folder = library::library_folder(CamLibrary::User, None).ok()?;
            let key = HolderFile::key(name);
            library::read_holders(CamLibrary::User, &folder)
                .0
                .into_iter()
                .find(|h| HolderFile::key(&h.holder.name) == key)
                .map(|h| h.holder)
        })
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPartHoldersOps<K: Kernel> {
    /// The holder a body makes (the module's documentation), meshed within
    /// `deviation` mm or else the finest of [`DEVIATIONS`] whose mesh is
    /// small enough for the picture.
    fn cam_holder_of_body(
        &self,
        body: BodyUid,
        deviation: Option<f64>,
    ) -> Result<PartHolder, ModelError>;
}

impl<K: Kernel> CamPartHoldersOps<K> for Document<K> {
    fn cam_holder_of_body(
        &self,
        body: BodyUid,
        deviation: Option<f64>,
    ) -> Result<PartHolder, ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid("There is no such body to make a holder of."))?;
        let deviations: Vec<f64> = match deviation {
            Some(d) if d.is_finite() && d > 0.0 => vec![d],
            Some(_) => return Err(invalid("The mesh's deviation must be more than zero.")),
            None => DEVIATIONS.to_vec(),
        };
        let mut last = None;
        for (k, &d) in deviations.iter().enumerate() {
            let tolerance = MeshTolerance {
                deviation: d,
                angle: 15.0_f64.to_radians(),
                face_triangles: 0,
                max_edge: 0.0,
            };
            let mesh = self
                .kernel()
                .triangle_mesh(shape, &tolerance)
                .map_err(|_| invalid("The body cannot be meshed to make a holder of."))?;
            if mesh.triangles.len() <= PICTURE_TRIANGLES || k + 1 == deviations.len() {
                last = Some(
                    holder_from_mesh(&mesh.vertices, &mesh.triangles, d)
                        .map_err(|e| invalid(e.to_string())),
                );
                break;
            }
        }
        last.unwrap_or_else(|| Err(invalid("The body cannot be meshed to make a holder of.")))
    }
}

/// Into `cam`: the user's library's holder `name` names when the design
/// keeps none of that name yet (a tool was given it). Nothing when the
/// library has none.
pub(super) fn bring_cam_holder(cam: &mut CamState, name: &str) {
    if name.trim().is_empty() || cam.holder_named(name).is_some() {
        return;
    }
    let Ok(folder) = library::library_folder(CamLibrary::User, None) else {
        return;
    };
    let key = HolderFile::key(name);
    let Some(found) = library::read_holders(CamLibrary::User, &folder)
        .0
        .into_iter()
        .find(|h| HolderFile::key(&h.holder.name) == key)
    else {
        return;
    };
    let Ok(value) = serde_json::to_value(&found.holder) else {
        return;
    };
    let mut id = found.id.clone();
    let mut n = 2;
    while cam.holders.iter().any(|h| h.id == id) {
        id = format!("{}-{n}", found.id);
        n += 1;
    }
    cam.holders.push(DesignHolder { id, holder: value });
}
