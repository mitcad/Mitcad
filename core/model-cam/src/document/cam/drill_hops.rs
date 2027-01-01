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
use super::patterns::placed_point;
use crate::cam::engine::TriMesh;
use crate::cam::engine::ops::HopCheck;
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::{CamBody, CamMachine, CamOperation, CamSetup, OperationKind, Stock, engine};
use crate::kernel::Kernel;

type P3 = [f64; 3];

/// The deviation a stock body or a round bar is meshed with for the check (mm): well
/// inside the check's own margin.
const STOCK_DEVIATION: f64 = 0.05;

fn triangles(mesh: &TriMesh) -> impl Iterator<Item = [P3; 3]> + '_ {
    mesh.triangles
        .iter()
        .map(|t| t.map(|i| mesh.vertices[i as usize]))
}

fn placed(t: &[P3; 3], at: impl Fn([f64; 2]) -> [f64; 2]) -> [P3; 3] {
    t.map(|p| placed_point(&at, p))
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDrillHopsOps<K: Kernel> {
    /// Where `op` cuts: at its own place, and at every copy of its pattern.
    fn cam_own_places(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Vec<CopyPlace>, String>;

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
    fn cam_own_places(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Vec<CopyPlace>, String> {
        let mut own = vec![CopyPlace::default()];
        for pattern in setup
            .patterns
            .iter()
            .filter(|p| !p.suppressed && p.operations.contains(&op.id))
        {
            let copies = self
                .cam_engine_pattern(setup, pattern, Some(sf))?
                .copies()
                .map_err(|e| e.message)?;
            own.extend(copies.iter().map(|c| c.place()));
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
        // The stock before the cut: a box's top, or a round bar's or a stock
        // body's surface.
        let stock: Vec<[P3; 3]> = match (&setup.stock, sf.round_bar()) {
            (_, Some(bar)) => triangles(&bar.mesh(STOCK_DEVIATION)).collect(),
            (Stock::Body { body, occurrence }, None) if sf.nest.is_none() => {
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
        // A Texture goes low across the part: over a body that stands up out
        // of the stock too.
        let mut stock = stock;
        if matches!(op.kind, OperationKind::Texture { .. })
            && sf.bodies_top > sf.stock_max[2] + 1e-6
        {
            let bodies = self.cam_setup_bodies(setup)?;
            stock.extend(triangles(&self.cam_work_mesh(
                &bodies,
                sf,
                STOCK_DEVIATION,
            )?));
        }
        for place in self.cam_stock_places(setup, sf)? {
            around.extend(stock.iter().map(|t| placed(t, place.at())));
        }
        for fixture in self.cam_fixture_meshes(setup, sf)? {
            around.extend(triangles(&fixture.mesh));
        }
        // The drilling cuts at each copy of its own pattern: all of it as
        // seen from each.
        let own = self.cam_own_places(setup, sf, op)?;
        let mut obstacles = Vec::with_capacity(around.len() * own.len());
        for place in &own {
            let back = place.back().at();
            obstacles.extend(around.iter().map(|t| placed(t, back)));
        }
        let model = self.cam_spindle_model(machine, number);
        Ok(HopCheck::new(obstacles, &model, tool))
    }
}
