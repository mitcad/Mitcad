// SPDX-License-Identifier: MIT
//! The `cam_table` query (FX1, docs/cam.md "The machine's table"): the
//! table of a milling setup's machine in the setup's work coordinates, as
//! Simulate draws it, and the `cam_table_from_file` query (FX2): the table
//! a part file makes. Only a tool that cuts from below is checked against a
//! table ([`dives`]): it goes under the part on purpose.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{NO_MACHINE, drilled_first};
use crate::cam::engine::Program;
use crate::cam::engine::machine::{Bounds, Placement};
use crate::cam::engine::table::{PartUp, Table, TableKind, table_from_mesh};
use crate::cam::engine::toolpath::Move;
use crate::cam::{CamMachine, CamSetup, SetupRef, part_table};
use crate::exchange::{MeshTolerance, ReadOptions};
use crate::kernel::Kernel;

/// How finely a part's table is meshed (mm and degrees), finest first: the
/// first with at most [`AIM`] triangles, else the last. It is a picture,
/// and every machine file and design with the machine keeps it.
const FINENESS: [(f64, f64); 5] = [
    (0.05, 15.0),
    (0.1, 20.0),
    (0.2, 30.0),
    (0.5, 45.0),
    (1.0, 60.0),
];
/// The triangles a part's table aims at.
const AIM: usize = 6_000;

/// The table's material as boxes in the work coordinates, when the table's
/// and the work zero's places on the machine are known; none otherwise.
pub(crate) fn known_boxes(machine: &CamMachine, setup: &CamSetup, stock: &Bounds) -> Vec<Bounds> {
    let placement = setup.placement.map(|work_origin| Placement { work_origin });
    let Some(table) = &machine.machine.table else {
        return Vec::new();
    };
    let (o, true) = table.origin_in_work(placement.as_ref(), stock) else {
        return Vec::new();
    };
    let at = |p: [f64; 3]| [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
    let boxes = table.boxes().into_iter();
    boxes
        .map(|b| Bounds {
            min: at(b.min),
            max: at(b.max),
        })
        .collect()
}

/// The first of `moves` that takes a tool of `radius` into one of the
/// `boxes`, and where it ends.
pub(crate) fn first_into(
    boxes: &[Bounds],
    radius: f64,
    moves: &[Move],
) -> Option<(usize, [f64; 3])> {
    let mut at = moves.first()?.to();
    moves.iter().enumerate().find_map(|(k, m)| {
        let to = m.to();
        let (lo, hi) = drilled_first::reach(at, m, radius);
        let lowest = at[2].min(to[2]);
        at = to;
        let hits = boxes.iter().any(|b| {
            lowest < b.max[2] - 1e-6 && (0..2).all(|i| lo[i] < b.max[i] && hi[i] > b.min[i])
        });
        hits.then_some((k, to))
    })
}

/// An operation that goes into the table: which of the program's, its first
/// move there and where that ends.
pub(super) type Dive = (usize, usize, [f64; 3]);

/// The operations of `program` with a tool that cuts from below whose tool
/// goes into the machine's table, where the place of that is known: which,
/// its first move there and where that ends. The other operations are not
/// looked at, as a router's bed is cut into on purpose.
pub(super) fn dives(
    machine: &CamMachine,
    setup: &CamSetup,
    stock: &Bounds,
    program: &Program,
) -> Vec<Dive> {
    let boxes = known_boxes(machine, setup, stock);
    if boxes.is_empty() {
        return Vec::new();
    }
    let below = program.operations.iter().enumerate();
    below
        .filter(|(_, op)| op.tool.undercut().is_some())
        .filter_map(|(k, op)| {
            let (index, at) = first_into(&boxes, op.tool.radius(), &op.toolpath.moves)?;
            Some((k, index, at))
        })
        .collect()
}

/// Commands and queries of this file, on a document.
pub trait CamTableCommands<K: Kernel> {
    /// The `cam_table` query (the module's documentation): `table` null
    /// when the machine has none.
    fn cam_table_json(&self, setup: &SetupRef) -> Result<Value, ModelError>;

    /// The `cam_table_from_file` query: the table a part file makes
    /// ([`table_from_mesh`]), as the machine keeps it: a MitCad design's
    /// visible bodies, or a STEP, IGES, BRep, STL or OBJ file's. Nothing
    /// changes.
    fn cam_table_from_file_json(&self, path: &str, up: PartUp) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamTableCommands<K> for Document<K> {
    fn cam_table_json(&self, setup: &SetupRef) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| invalid(NO_MACHINE))?;
        let Some(table) = &machine.machine.table else {
            return Ok(json!({"setup": setup.id, "table": null}));
        };
        let sf = self.cam_setup_frame(setup).map_err(invalid)?;
        let stock = Bounds {
            min: sf.stock_min,
            max: sf.stock_max,
        };
        let placement = setup.placement.map(|work_origin| Placement { work_origin });
        let (o, placed) = table.origin_in_work(placement.as_ref(), &stock);
        let at = |p: [f64; 3]| [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
        let boxes: Vec<Value> = table
            .boxes()
            .iter()
            .map(|b| json!({"min": at(b.min), "max": at(b.max)}))
            .collect();
        let holes: Vec<Value> = table
            .holes()
            .iter()
            .map(|h| json!({"name": h.name, "at": [h.at[0] + o[0], h.at[1] + o[1]]}))
            .collect();
        let (hole_diameter, counterbore) = match &table.kind {
            TableKind::GridPlate {
                hole_diameter,
                counterbore,
                ..
            } => (Some(*hole_diameter), *counterbore),
            _ => (None, None),
        };
        // A part's own shape, moved to where the table is.
        let mesh = match &table.kind {
            TableKind::Part { mesh, .. } => {
                let (vertices, triangles) = part_table::unpack(mesh).map_err(invalid)?;
                let moved: Vec<f64> = vertices
                    .iter()
                    .enumerate()
                    .map(|(i, c)| f64::from(*c) + o[i % 3])
                    .collect();
                Some(json!({"vertices": moved, "triangles": triangles}))
            }
            _ => None,
        };
        Ok(json!({
            "setup": setup.id,
            "table": {
                "kind": table.kind.id(),
                "origin": o,
                "placed": if placed { "position" } else { "under_stock" },
                "boxes": boxes,
                "holes": holes,
                "hole_diameter": hole_diameter,
                "counterbore": counterbore,
                "mesh": mesh,
            },
        }))
    }

    fn cam_table_from_file_json(&self, path: &str, up: PartUp) -> Result<Value, ModelError> {
        let file = std::path::Path::new(path);
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path)
            .to_owned();
        let design = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mitcad"));
        let bodies = if design {
            let text = std::fs::read_to_string(file)
                .map_err(|e| invalid(format!("{name} cannot be read: {e}")))?;
            let (source, _) = crate::file::load_state_at(&text, file)
                .map_err(|e| invalid(format!("{name} cannot be read: {e}")))?;
            self.design_shapes(&source, &name)?.0
        } else {
            self.read_stoppable(|kernel| kernel.read_file(path, &ReadOptions::default()))?
        };
        if bodies.is_empty() {
            return Err(invalid(format!("{name} has no bodies.")));
        }
        for (k, (deviation, angle)) in FINENESS.into_iter().enumerate() {
            let tolerance = MeshTolerance {
                deviation,
                angle: angle.to_radians(),
                face_triangles: 0,
                max_edge: 0.0,
            };
            let mut vertices = Vec::new();
            let mut triangles: Vec<[u32; 3]> = Vec::new();
            for body in &bodies {
                let mesh = self
                    .kernel()
                    .triangle_mesh(&body.shape, &tolerance)
                    .map_err(|_| invalid(format!("A body of {name} cannot be meshed.")))?;
                let first = u32::try_from(vertices.len())
                    .map_err(|_| invalid(format!("{name} has too much detail for a table.")))?;
                vertices.extend(mesh.vertices);
                triangles.extend(mesh.triangles.iter().map(|t| t.map(|i| i + first)));
            }
            if triangles.len() > AIM && k + 1 < FINENESS.len() {
                continue;
            }
            let (size, moved) =
                table_from_mesh(&vertices, &triangles, up).map_err(|e| invalid(e.to_string()))?;
            let table = Table {
                size,
                kind: TableKind::Part {
                    file: name,
                    mesh: part_table::pack(&moved, &triangles),
                },
                position: None,
            };
            return Ok(json!({"table": table, "bodies": bodies.len(),
                             "triangles": triangles.len()}));
        }
        unreachable!("the last fineness is taken")
    }
}
