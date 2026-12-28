// SPDX-License-Identifier: MIT
//! The fixture library (FX2, docs/cam.md "The fixture library"), the
//! user's and the project's (mitcad#7226): a
//! fixture is a design file of its own in the CAM library's folder
//! `cam/fixtures`, named as its file. Save as Fixture… writes bodies of a
//! design there as they are, without their features; any design put in the
//! folder is a fixture too. Inserting one copies it into the design (no
//! link, so the job stays as it was made) and can add it to a setup's
//! fixtures.
//!
//! Where a fixture sits is its file's origin. Bodies saved out of a setup
//! that has them as fixtures keep their place to the stock: the middle of
//! the stock's underside is the origin and the setup's axes are the axes.
//! Other bodies keep their component's coordinates. Inserted for a setup,
//! the origin goes to the middle of that setup's stock's underside, along
//! its axes, so that a vise saved from one job holds the next one's stock
//! in the same way.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use super::super::{Document, InsertOptions, ModelError, invalid};
use super::SetupFrame;
use crate::cam::library::{self, CamLibrary, FixtureFile, HolderFile};
use crate::cam::places;
use crate::cam::{CamBody, CamSetup, CamSetupInput, SetupRef};
use crate::exchange::{BodyKind, ImportBody, MeshTolerance};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The deviation of a library fixture's picture (mm).
const PICTURE_DEVIATION: f64 = 0.2;

/// Why a lathe setup takes none.
pub(super) const ON_LATHE: &str =
    "Fixtures are for mill setups: a lathe holds the stock in its chuck.";

/// From a fixture's coordinates to the design's, at a setup's stock: the
/// middle of its underside, along the setup's axes.
fn seat(sf: &SetupFrame) -> Transform {
    let f = &sf.frame;
    let at = [
        f64::midpoint(sf.stock_min[0], sf.stock_max[0]),
        f64::midpoint(sf.stock_min[1], sf.stock_max[1]),
        sf.stock_min[2],
    ];
    Transform {
        linear: [0, 1, 2].map(|i| [f.x[i], f.y[i], f.z[i]]),
        translation: [0, 1, 2]
            .map(|i| f.origin[i] + f.x[i] * at[0] + f.y[i] * at[1] + f.z[i] * at[2]),
    }
}

/// Commands and queries of this file, on a document.
pub trait CamFixtureLibraryCommands<K: Kernel> {
    /// Saves bodies as a fixture of a library
    /// (`cam_fixture_save`): `bodies`, and every visible body under
    /// the occurrences `components`. A fixture of that name is replaced
    /// only with `replace`, and not when its file changed since the
    /// revision `expected` was read. The design is unchanged.
    fn save_cam_fixture(
        &self,
        bodies: &[CamBody],
        components: &[Vec<OccurrenceUid>],
        name: &str,
        to: LibrarySaveTo<'_>,
    ) -> Result<Value, ModelError>;

    /// The `cam_fixture_library` query: the fixtures by name, of the
    /// project's library and then the user's (`library`: that one's
    /// alone), `shadowed` those whose name the project has too; and
    /// with `name` that one's size and bodies with their meshes, in its
    /// own coordinates.
    fn cam_fixture_library_json(
        &self,
        name: Option<&str>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Puts a fixture of a library into the design
    /// (`cam_fixture_insert`): a copy, a component of its own; without
    /// `library` the project's of the name, else the user's. With
    /// `setup` it sits at that setup's stock (the module's documentation)
    /// and is added to the setup's fixtures; without, at the design's
    /// origin. One undo step.
    fn insert_cam_fixture(
        &mut self,
        name: &str,
        setup: Option<&SetupRef>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamFixtureLibraryCommands<K> for Document<K> {
    fn save_cam_fixture(
        &self,
        bodies: &[CamBody],
        components: &[Vec<OccurrenceUid>],
        name: &str,
        to: LibrarySaveTo<'_>,
    ) -> Result<Value, ModelError> {
        let name = library::fixture_name(name).map_err(invalid)?;
        let mut all = bodies.to_vec();
        for path in components {
            all.extend(self.cam_bodies_under(path));
        }
        let mut placed: Vec<(BodyUid, Vec<OccurrenceUid>)> = Vec::new();
        for b in &all {
            let path = self
                .cam_path(self.body_component(b.body), &b.occurrence)
                .map_err(invalid)?;
            if !placed.contains(&(b.body, path.clone())) {
                placed.push((b.body, path));
            }
        }
        if placed.is_empty() {
            return Err(invalid("There is no solid body to save as a fixture."));
        }
        let into = crate::assembly::inverse(&self.cam_fixture_origin(&placed));
        let mut shapes = Vec::with_capacity(placed.len());
        for (body, path) in &placed {
            let own = self.body_name(*body);
            let shape = self.body_shape(*body).ok_or_else(|| {
                invalid("A body to save as a fixture is not in the design at the timeline marker.")
            })?;
            let kind = self.kernel().body_kind(shape);
            if !matches!(kind, Ok(BodyKind::Solid | BodyKind::Mesh)) {
                return Err(invalid(format!(
                    "{own} is no solid body: a fixture is made of solid bodies."
                )));
            }
            let to = into.after(&self.path_transform(path));
            let shape = if to.is_identity() {
                shape.clone()
            } else {
                self.kernel()
                    .transform_shape(shape, &to, None)
                    .map_err(|e| invalid(format!("{own} could not be placed: {e}")))?
            };
            shapes.push(ImportBody {
                name: Some(own),
                color: None,
                shape,
                face_colors: Vec::new(),
            });
        }
        let project = self.cam_project(to.project);
        let folder = library::library_folder(to.library, project.as_deref()).map_err(invalid)?;
        let same = library::find_fixture(&folder, &name);
        if let Some(same) = &same {
            if !to.replace {
                return Err(invalid(match to.library {
                    CamLibrary::User => format!(
                        "Your library has a fixture named {name}: replace it, or give this one another name."
                    ),
                    CamLibrary::Project => format!(
                        "The project's library has a fixture named {name}: replace it, or give this one another name."
                    ),
                }));
            }
            places::check_revision(&name, to.expected, &same.path).map_err(invalid)?;
        }
        let path = match &same {
            Some(f) => f.path.clone(),
            None => library::fixture_path(&folder, &name),
        };
        let design = self.design_of_bodies(&shapes, &self.state().assembly.root_name)?;
        library::write_fixture(&path, &crate::file::single_file(&design)).map_err(invalid)?;
        Ok(json!({
            "name": same.as_ref().map_or(&name, |f| &f.name),
            "library": to.library.id(),
            "path": path.display().to_string(),
            "revision": places::revision(&path),
            "bodies": shapes.len(),
            "replaced": same.is_some(),
        }))
    }

    fn cam_fixture_library_json(
        &self,
        name: Option<&str>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let shown = library.unwrap_or(CamLibrary::User);
        let folder = library::library_folder(shown, project).ok();
        let mut fixtures: Vec<Value> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        // (Without a user library there is none to list, no refusal.)
        for (place, folder) in places::places_named(library, project).unwrap_or_default() {
            for f in library::read_fixtures(&folder) {
                let key = HolderFile::key(&f.name);
                fixtures.push(json!({
                    "name": f.name,
                    "library": place.id(),
                    "path": f.path.display().to_string(),
                    "revision": places::revision(&f.path),
                    "shadowed": keys.contains(&key),
                }));
                keys.push(key);
            }
        }
        let mut out = json!({
            "folder": folder.map(|f| f.join(library::FIXTURES_DIR).display().to_string()),
            "fixtures": fixtures,
        });
        let Some(name) = name else {
            return Ok(out);
        };
        let (place, fixture) = self.cam_library_fixture(name, library, project)?;
        let text = library::fixture_text(&fixture).map_err(invalid)?;
        let (source, _) = crate::file::load_state_at(&text, &fixture.path)
            .map_err(|e| invalid(format!("The fixture {} cannot be read: {e}", fixture.name)))?;
        let (bodies, _) = self.design_shapes(&source, &fixture.name)?;
        let tolerance = MeshTolerance {
            deviation: PICTURE_DEVIATION,
            angle: 15.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut shown = Vec::new();
        for body in &bodies {
            let mesh = self
                .kernel()
                .triangle_mesh(&body.shape, &tolerance)
                .map_err(|_| invalid(format!("The fixture {} cannot be meshed.", fixture.name)))?;
            for p in &mesh.vertices {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            let vertices: Vec<f32> = mesh.vertices.iter().flatten().map(|c| *c as f32).collect();
            let triangles: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
            shown.push(json!({
                "name": body.name,
                "mesh": {"vertices": vertices, "triangles": triangles},
            }));
        }
        out["fixture"] = json!({
            "name": fixture.name,
            "library": place.id(),
            "min": lo,
            "max": hi,
            "bodies": shown,
        });
        Ok(out)
    }

    fn insert_cam_fixture(
        &mut self,
        name: &str,
        setup: Option<&SetupRef>,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let (_, fixture) = self.cam_library_fixture(name, library, project.as_deref())?;
        let text = library::fixture_text(&fixture).map_err(invalid)?;
        let (source, _) = crate::file::load_state_at(&text, &fixture.path)
            .map_err(|e| invalid(format!("The fixture {} cannot be read: {e}", fixture.name)))?;
        let index = setup.map(|s| self.cam_setup_index(s)).transpose()?;
        let placed = match index {
            Some(i) => {
                let setup = &self.state().cam.setups[i];
                if self.cam_setup_on_lathe(setup) {
                    return Err(invalid(ON_LATHE));
                }
                seat(&self.cam_setup_frame(setup).map_err(invalid)?)
            }
            None => Transform::IDENTITY,
        };
        // In the active component, where every insert goes.
        let active = self.state().assembly.active;
        let mut parent = if active.is_root() {
            Vec::new()
        } else {
            let mut paths = self.state().assembly.paths_to(active);
            if paths.len() != 1 {
                return Err(invalid(
                    "Activate the design's root to insert a fixture: the active component is not placed once.",
                ));
            }
            paths.remove(0)
        };
        let transform = crate::assembly::inverse(&self.path_transform(&parent)).after(&placed);
        // Nothing of a refused one stays, not even a step to redo.
        let (component, occurrence, bodies) = self.all_or_nothing(|doc| {
            let depth = doc.undo_depth();
            let before: BTreeSet<FeatureUid> = doc.state().features.iter().map(|f| f.uid).collect();
            let path = fixture.path.display().to_string();
            let (component, occurrence) = doc.insert_component(
                &path,
                &InsertOptions {
                    link: false,
                    transform,
                    show_origins: Some(false),
                    ..InsertOptions::default()
                },
            )?;
            // Its bodies keep their names ("Fixed jaw"): the copy has the
            // file's features in their order.
            let copied: Vec<FeatureUid> = doc
                .state()
                .features
                .iter()
                .map(|f| f.uid)
                .filter(|uid| !before.contains(uid))
                .collect();
            let names: Vec<(BodyUid, String)> = if copied.len() == source.features.len() {
                source
                    .body_names
                    .iter()
                    .filter_map(|(body, name)| {
                        let at = source.features.iter().position(|f| f.uid == body.feature)?;
                        Some((BodyUid::new(copied[at], body.index), name.clone()))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if !names.is_empty() {
                doc.apply(|state| {
                    state.body_names.extend(names);
                    Ok(("Insert Fixture".to_owned(), ()))
                })?;
            }
            parent.push(occurrence);
            let bodies = doc.cam_bodies_under(&parent);
            if bodies.is_empty() {
                return Err(invalid(format!(
                    "The fixture {} shows no solid body.",
                    fixture.name
                )));
            }
            if let Some(i) = index {
                let setup = &doc.state().cam.setups[i];
                let id = setup.id;
                let mut fixtures = setup.fixtures.clone();
                fixtures.extend(bodies.iter().cloned());
                doc.edit_cam_setup(
                    &SetupRef::Id(id),
                    CamSetupInput {
                        fixtures: Some(fixtures),
                        ..CamSetupInput::default()
                    },
                )?;
            }
            doc.merge_undo(depth, &format!("Insert Fixture {}", fixture.name));
            Ok((component, occurrence, bodies))
        })?;
        // A setup that names no bodies machines every body: the fixture too.
        let takes: Vec<&str> = self
            .state()
            .cam
            .setups
            .iter()
            .enumerate()
            .filter(|(i, s): &(usize, &CamSetup)| {
                Some(*i) != index && !self.cam_setup_on_lathe(s) && s.bodies.is_empty()
            })
            .map(|(_, s)| s.name.as_str())
            .collect();
        Ok(json!({
            "name": fixture.name,
            "component": component,
            "component_name": self.state().assembly.name(component),
            "occurrence": occurrence,
            "bodies": bodies,
            "setup": index.map(|i| self.state().cam.setups[i].id),
            "machined_by": takes,
        }))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamFixtureLibraryOps<K: Kernel> {
    /// Whether a setup's machine is a lathe.
    fn cam_setup_on_lathe(&self, setup: &CamSetup) -> bool;

    /// The visible solid and mesh bodies under an occurrence path, as a
    /// setup names them.
    fn cam_bodies_under(&self, path: &[OccurrenceUid]) -> Vec<CamBody>;

    /// From a fixture's own coordinates to the design's, for bodies about
    /// to be saved (the module's documentation).
    fn cam_fixture_origin(&self, bodies: &[(BodyUid, Vec<OccurrenceUid>)]) -> Transform;

    /// The fixture of a name in `library`, else the project's, else the
    /// user's, with the library it is in.
    fn cam_library_fixture(
        &self,
        name: &str,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<(CamLibrary, FixtureFile), ModelError>;
}

impl<K: Kernel> CamFixtureLibraryOps<K> for Document<K> {
    fn cam_setup_on_lathe(&self, setup: &CamSetup) -> bool {
        setup
            .machine
            .as_ref()
            .and_then(|m| self.state().cam.machine(m))
            .is_some_and(|m| m.machine.lathe.is_some())
    }

    fn cam_bodies_under(&self, path: &[OccurrenceUid]) -> Vec<CamBody> {
        self.instances()
            .into_iter()
            .filter(|i| i.visible && i.path.starts_with(path))
            // A wing that is only a reference holds nothing (mitcad#7196).
            .filter(|i| !self.is_reference_body(i.body))
            .filter(|i| {
                self.body_shape(i.body).is_some_and(|shape| {
                    matches!(
                        self.kernel().body_kind(shape),
                        Ok(BodyKind::Solid | BodyKind::Mesh)
                    )
                })
            })
            .map(|i| CamBody {
                body: i.body,
                occurrence: OccurrencePath(i.path),
            })
            .collect()
    }

    fn cam_fixture_origin(&self, bodies: &[(BodyUid, Vec<OccurrenceUid>)]) -> Transform {
        let held = self.state().cam.setups.iter().find_map(|setup| {
            let paths = self.cam_fixture_paths(setup).ok()?;
            paths
                .iter()
                .any(|f| bodies.contains(f))
                .then(|| self.cam_setup_frame(setup).ok())
                .flatten()
        });
        if let Some(sf) = held {
            return seat(&sf);
        }
        let path = &bodies[0].1;
        if bodies.iter().all(|(_, p)| p == path) {
            self.path_transform(path)
        } else {
            Transform::IDENTITY
        }
    }

    fn cam_library_fixture(
        &self,
        name: &str,
        library: Option<CamLibrary>,
        project: Option<&Path>,
    ) -> Result<(CamLibrary, FixtureFile), ModelError> {
        let looked_in = places::places_named(library, project).map_err(invalid)?;
        looked_in
            .into_iter()
            .find_map(|(place, folder)| {
                library::find_fixture(&folder, name).map(|fixture| (place, fixture))
            })
            .ok_or_else(|| {
                invalid(match library {
                    Some(CamLibrary::Project) => format!(
                        "The project's library has no fixture named {}.",
                        name.trim()
                    ),
                    _ => format!("Your library has no fixture named {}.", name.trim()),
                })
            })
    }
}
