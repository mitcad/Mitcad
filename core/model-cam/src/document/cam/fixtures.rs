// SPDX-License-Identifier: MIT
//! A setup's fixtures (FX2, docs/cam.md "Fixtures"): the bodies of the
//! design that hold the stock (a vise, clamps, a plate with dowels). They
//! are steel: never machined, drawn by Simulate (`cam_fixtures`), and the
//! whole tool is checked against them by Generate and Simulate
//! ([`crate::cam::engine::collision::fixtures`]). No toolpath goes round
//! them and no program changes with them, but a Deburr's and the low ways
//! between holes and letters.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{SetupFrame, SetupRun};
use crate::cam::engine::collision::fixtures::{Fixture, fixture_collisions};
use crate::cam::engine::{Collision, Program, SpindleModel};
use crate::cam::{CamMachine, CamSetup, SetupRef};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The deviation a fixture's body is meshed with (mm).
const DEVIATION: f64 = 0.01;
/// The deviation of the picture Simulate draws (mm).
const PICTURE_DEVIATION: f64 = 0.1;

/// A fixture as the design places it.
pub(crate) struct Placed {
    body: BodyUid,
    placement: Transform,
    name: String,
}

/// Commands and queries of this file, on a document.
pub trait CamFixturesCommands<K: Kernel> {
    /// The `cam_fixtures` query: a setup's fixtures as Simulate draws them,
    /// each with its mesh in the design's coordinates.
    fn cam_fixtures_json(&self, setup: &SetupRef) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamFixturesCommands<K> for Document<K> {
    fn cam_fixtures_json(&self, setup: &SetupRef) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        let tolerance = crate::exchange::MeshTolerance {
            deviation: PICTURE_DEVIATION,
            angle: 10.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut out = Vec::new();
        for f in self.cam_fixtures_placed(setup).map_err(invalid)? {
            let Some(shape) = self.body_shape(f.body) else {
                continue;
            };
            let mesh = self
                .kernel()
                .triangle_mesh(shape, &tolerance)
                .map_err(|_| invalid(format!("The fixture {} cannot be meshed.", f.name)))?;
            let vertices: Vec<f32> = mesh
                .vertices
                .iter()
                .flat_map(|p| f.placement.apply_point(*p))
                .map(|c| c as f32)
                .collect();
            let triangles: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
            out.push(json!({
                "body": f.body.to_string(),
                "name": f.name,
                "mesh": {"vertices": vertices, "triangles": triangles},
            }));
        }
        Ok(json!({"setup": setup.id, "fixtures": out}))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamFixturesOps<K: Kernel> {
    /// Each fixture's body with the path of the placement it is in.
    fn cam_fixture_paths(
        &self,
        setup: &CamSetup,
    ) -> Result<Vec<(BodyUid, Vec<OccurrenceUid>)>, String>;

    /// Follows the fixtures' bodies and where they stand in the fingerprint
    /// of an operation that keeps clear of them, the bodies' versions as
    /// `version` gives them.
    fn cam_fixtures_fingerprint(
        &self,
        setup: &CamSetup,
        f: &mut Fingerprint,
        version: &dyn Fn(BodyUid) -> Option<u128>,
    );

    /// The fixtures placed and named for the messages: by the component's
    /// placement ("Vise:1", with the body's name when several of its
    /// bodies are fixtures), in the design itself by the body.
    fn cam_fixtures_placed(&self, setup: &CamSetup) -> Result<Vec<Placed>, String>;

    /// The setup's fixtures by the names the messages give them (the
    /// setup sheet); a fixture not in the design by its body's name.
    fn cam_fixture_names(&self, setup: &CamSetup) -> Vec<String>;

    /// The setup's fixtures meshed in its work coordinates, named.
    fn cam_fixture_meshes(&self, setup: &CamSetup, sf: &SetupFrame)
    -> Result<Vec<Fixture>, String>;

    /// Where the tools of a program run into the setup's fixtures: the
    /// cutter, the shank, the holder or the spindle, at any speed.
    fn cam_fixture_hits(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        sf: &SetupFrame,
        program: &Program,
    ) -> Result<Vec<Collision>, String>;

    /// The fixtures' findings of Generate, before the others (a hit is a
    /// crash, and the app's message tells the first): per operation
    /// the first hit of each part in each fixture (`{kind: fixture,
    /// message, operation (its index in the program), move, at}`), or why
    /// they could not be checked.
    fn cam_fixture_findings(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        program: &Program,
        findings: &mut Value,
    );
}

impl<K: Kernel> CamFixturesOps<K> for Document<K> {
    fn cam_fixture_paths(
        &self,
        setup: &CamSetup,
    ) -> Result<Vec<(BodyUid, Vec<OccurrenceUid>)>, String> {
        setup
            .fixtures
            .iter()
            .map(|f| {
                if self.body_shape(f.body).is_none() {
                    return Err(
                        "A fixture of the setup is not in the design at the timeline marker."
                            .to_owned(),
                    );
                }
                self.cam_path(self.body_component(f.body), &f.occurrence)
                    .map(|path| (f.body, path))
            })
            .collect()
    }

    fn cam_fixtures_fingerprint(
        &self,
        setup: &CamSetup,
        f: &mut Fingerprint,
        version: &dyn Fn(BodyUid) -> Option<u128>,
    ) {
        let placed = match self.cam_fixtures_placed(setup) {
            Ok(placed) => placed,
            Err(why) => {
                f.str(&why);
                return;
            }
        };
        for fixture in &placed {
            f.option(version(fixture.body), |f, v| {
                f.u128(v);
            });
            for row in &fixture.placement.linear {
                for c in row {
                    f.f64(*c);
                }
            }
            for c in &fixture.placement.translation {
                f.f64(*c);
            }
        }
    }

    fn cam_fixtures_placed(&self, setup: &CamSetup) -> Result<Vec<Placed>, String> {
        let paths = self.cam_fixture_paths(setup)?;
        setup
            .fixtures
            .iter()
            .zip(&paths)
            .map(|(fixture, (body, path))| {
                let own = self.body_name(*body);
                let name = match path.last() {
                    None => own,
                    Some(last) => {
                        let placed = self.assembly().occurrence_name(*last);
                        if paths.iter().filter(|(_, p)| p == path).count() > 1 {
                            format!("{placed} {own}")
                        } else {
                            placed
                        }
                    }
                };
                let (body, placement) = self.cam_body_placed(fixture)?;
                Ok(Placed {
                    body,
                    placement,
                    name,
                })
            })
            .collect()
    }

    fn cam_fixture_names(&self, setup: &CamSetup) -> Vec<String> {
        match self.cam_fixtures_placed(setup) {
            Ok(placed) => placed.into_iter().map(|f| f.name).collect(),
            Err(_) => setup
                .fixtures
                .iter()
                .map(|f| self.body_name(f.body))
                .collect(),
        }
    }

    fn cam_fixture_meshes(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<Fixture>, String> {
        self.cam_fixtures_placed(setup)?
            .into_iter()
            .map(|f| {
                let mesh = self
                    .cam_work_mesh(&[(f.body, f.placement)], sf, DEVIATION)
                    .map_err(|_| format!("The fixture {} cannot be meshed.", f.name))?;
                Ok(Fixture { name: f.name, mesh })
            })
            .collect()
    }

    fn cam_fixture_hits(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        sf: &SetupFrame,
        program: &Program,
    ) -> Result<Vec<Collision>, String> {
        let Some(machine) = machine.filter(|_| !setup.fixtures.is_empty()) else {
            return Ok(Vec::new());
        };
        let fixtures = self.cam_fixture_meshes(setup, sf)?;
        let models: Vec<SpindleModel> = self.cam_spindle_models(machine, program);
        Ok(fixture_collisions(program, &models, &fixtures))
    }

    fn cam_fixture_findings(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        program: &Program,
        findings: &mut Value,
    ) {
        let (Ok(sf), Some(list)) = (&run.frame, findings.as_array_mut()) else {
            return;
        };
        let found: Vec<Value> = match self.cam_fixture_hits(setup, run.machine, sf, program) {
            Ok(hits) => hits
                .into_iter()
                .map(|hit| {
                    json!({
                        "kind": "fixture",
                        "message": hit.message,
                        "operation": hit.operation,
                        "move": hit.move_index,
                        "at": hit.at,
                    })
                })
                .collect(),
            Err(e) => vec![json!({
                "kind": "fixture",
                "message": format!("The fixtures are not checked: {e}"),
            })],
        };
        list.splice(0..0, found);
    }
}
