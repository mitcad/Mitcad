// SPDX-License-Identifier: MIT
//! What a drilling's hops between holes must clear (B1, docs/cam.md
//! "Drilling"): the tool goes from hole to hole along the retract height
//! only where the stock as it is before anything is cut (the drilling may
//! run on its own, and stock only loses material), at every copy of the
//! setup's patterns, and the fixtures keep away from the tool and its
//! holder; elsewhere up to the clearance height as before. A Trace asks
//! the same between the letters of a text.

#[allow(unused_imports)]
use crate::ops::*;

use super::super::Document;
use super::SetupFrame;
use crate::cam::engine::TriMesh;
use crate::cam::engine::ops::HopCheck;
use crate::cam::{CamBody, CamMachine, CamOperation, CamSetup, Stock, engine};
use crate::kernel::Kernel;

type P3 = [f64; 3];

/// The deviation a stock body is meshed with for the check (mm): well
/// inside the check's own margin.
const STOCK_DEVIATION: f64 = 0.05;

fn triangles(mesh: &TriMesh) -> impl Iterator<Item = [P3; 3]> + '_ {
    mesh.triangles
        .iter()
        .map(|t| t.map(|i| mesh.vertices[i as usize]))
}

fn shifted(t: &[P3; 3], s: [f64; 2]) -> [P3; 3] {
    t.map(|p| [p[0] + s[0], p[1] + s[1], p[2]])
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDrillHopsOps<K: Kernel> {
    /// Where `op` cuts: at its own place, and shifted to every copy of its
    /// pattern.
    fn cam_own_shifts(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Vec<[f64; 2]>, String>;

    /// The hop check of a drilling or a trace `op` with `tool` (the machine's tool
    /// number `number`) in a mill setup.
    fn cam_drill_hops(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        number: u32,
        tool: &engine::Tool,
    ) -> Result<HopCheck, String>;
}

impl<K: Kernel> CamDrillHopsOps<K> for Document<K> {
    fn cam_own_shifts(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Vec<[f64; 2]>, String> {
        let mut own = vec![[0.0, 0.0]];
        for pattern in setup
            .patterns
            .iter()
            .filter(|p| !p.suppressed && p.operations.contains(&op.id))
        {
            let copies = self
                .cam_engine_pattern(pattern, Some(sf))?
                .copies()
                .map_err(|e| e.message)?;
            own.extend(copies.iter().map(|c| c.shift));
        }
        own.dedup();
        Ok(own)
    }

    fn cam_drill_hops(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        number: u32,
        tool: &engine::Tool,
    ) -> Result<HopCheck, String> {
        // The stock before the cut: a box's top, or a stock body's
        // surface.
        let stock: Vec<[P3; 3]> = match &setup.stock {
            Stock::Body { body, occurrence } if sf.nest.is_none() => {
                let placed = self.cam_body_placed(&CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                triangles(&self.cam_work_mesh(&[placed], sf, STOCK_DEVIATION)?).collect()
            }
            _ => {
                let (a, b) = (sf.stock_min, sf.stock_max);
                let z = b[2];
                vec![
                    [[a[0], a[1], z], [b[0], a[1], z], [b[0], b[1], z]],
                    [[a[0], a[1], z], [b[0], b[1], z], [a[0], b[1], z]],
                ]
            }
        };
        // Around the part: the stock at every copy of the setup's
        // patterns, and the fixtures.
        let mut around: Vec<[P3; 3]> = Vec::new();
        for s in self.cam_stock_shifts(setup, sf)? {
            around.extend(stock.iter().map(|t| shifted(t, s)));
        }
        for fixture in self.cam_fixture_meshes(setup, sf)? {
            around.extend(triangles(&fixture.mesh));
        }
        // The drilling cuts at each copy of its own pattern: all of it as
        // seen from each.
        let own = self.cam_own_shifts(setup, sf, op)?;
        let mut obstacles = Vec::with_capacity(around.len() * own.len());
        for s in &own {
            obstacles.extend(around.iter().map(|t| shifted(t, [-s[0], -s[1]])));
        }
        let model = self.cam_spindle_model(machine, number);
        Ok(HopCheck::new(obstacles, &model, tool))
    }
}
