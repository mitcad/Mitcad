// SPDX-License-Identifier: MIT
//! What the Manufacturing Check asks of CAM (mitcad#7292): the milling
//! setups that machine a body, with where their tools come from, their
//! machine and its end mills; and the end mills of the tool libraries, for
//! a body in no setup.

#[allow(unused_imports)]
use crate::ops::*;

use std::path::Path;

use super::super::Document;
use crate::cam::library::{self, CamLibrary};
use crate::cam::tool_library;
use crate::cam::{CamTool, ToolKind};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// An end mill as the check needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndMill {
    /// Its cutting diameter, mm.
    pub diameter: f64,
    /// How deep beside a wall it goes: as far as nothing above its cutting
    /// end is wider, mm.
    pub reach: f64,
    /// It cuts a flat floor to its full width (a flat end mill).
    pub flat: bool,
}

/// A milling setup that machines a body.
#[derive(Debug, Clone, PartialEq)]
pub struct MillingSetup {
    pub name: String,
    /// The work +Z in design coordinates: towards the tool.
    pub up: [f64; 3],
    /// The work X and Y in design coordinates.
    pub across: [[f64; 3]; 2],
    /// Where the setup places the body.
    pub placement: Transform,
    /// The machine's name and how far it travels along X, Y and Z, when the
    /// setup has one.
    pub machine: Option<(String, [f64; 3])>,
    /// The machine's end mills; none when it has none.
    pub mills: Vec<EndMill>,
}

/// An end mill (flat, bull nose or ball) of a tool; none for another tool.
fn end_mill(tool: &CamTool) -> Option<EndMill> {
    let flat = match tool.shape {
        ToolKind::Flat => true,
        ToolKind::Bull { .. } | ToolKind::Ball => false,
        _ => return None,
    };
    let narrow = |diameter: f64| diameter <= tool.diameter + 1e-9;
    let reach = if tool.shank_diameter.is_none_or(narrow) {
        // Nothing is wider up to the holder.
        tool.length.max(tool.flute_length)
    } else {
        tool.flute_length + tool.neck.map_or(0.0, |neck| neck.length)
    };
    (tool.diameter > 0.0 && reach > 0.0).then_some(EndMill {
        diameter: tool.diameter,
        reach,
        flat,
    })
}

/// The Manufacturing Check's questions of CAM.
pub trait CamPartCheckCommands<K: Kernel> {
    /// The milling setups that machine a body, in order, or why one's work
    /// coordinates cannot be found.
    fn milling_setups(&self, body: BodyUid) -> Result<Vec<MillingSetup>, String>;

    /// The end mills of the tool libraries: the user's and the project's
    /// standard libraries and machines, and the design's own machines.
    fn library_end_mills(&self, project: Option<&Path>) -> Vec<EndMill>;
}

impl<K: Kernel> CamPartCheckCommands<K> for Document<K> {
    fn milling_setups(&self, body: BodyUid) -> Result<Vec<MillingSetup>, String> {
        let cam = &self.state().cam;
        let mut out = Vec::new();
        for setup in &cam.setups {
            if cam.is_turned(setup) {
                continue;
            }
            // A setup that lost another body still says where it is.
            let Ok(bodies) = self.cam_setup_bodies(setup) else {
                continue;
            };
            let Some((_, placement)) = bodies.into_iter().find(|(uid, _)| *uid == body) else {
                continue;
            };
            let [x, y, up] = self.cam_work_axes(&setup.wcs)?;
            let machine = setup.machine.as_deref().and_then(|id| cam.machine(id));
            out.push(MillingSetup {
                name: setup.name.clone(),
                up,
                across: [x, y],
                placement,
                machine: machine.map(|m| {
                    let travel = &m.machine.travel;
                    let along = |k: usize| travel.max[k] - travel.min[k];
                    (m.machine.name.clone(), [along(0), along(1), along(2)])
                }),
                mills: machine
                    .map(|m| m.tools.tools.iter().filter_map(end_mill).collect())
                    .unwrap_or_default(),
            });
        }
        Ok(out)
    }

    fn library_end_mills(&self, project: Option<&Path>) -> Vec<EndMill> {
        let mut out: Vec<EndMill> = self
            .state()
            .cam
            .machines
            .iter()
            .flat_map(|m| m.tools.tools.iter().filter_map(end_mill))
            .collect();
        for kind in CamLibrary::ALL {
            let Ok(folder) = library::library_folder(kind, project) else {
                continue;
            };
            let (libraries, _) = tool_library::read_tool_libraries(kind, &folder);
            out.extend(
                libraries
                    .iter()
                    .flat_map(|l| l.tools.iter().filter_map(|t| end_mill(&t.tool))),
            );
            let (machines, _) = library::read_library(kind, &folder);
            out.extend(
                machines
                    .iter()
                    .flat_map(|m| m.tools.tools.iter().filter_map(end_mill)),
            );
        }
        out
    }
}
