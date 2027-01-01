// SPDX-License-Identifier: MIT
//! Texture (GitHub #2036; docs/cam.md, "Texture"): what the engine's strokes
//! are made from ([`crate::cam::engine::ops::texture`]). The areas (the
//! stock's outline when nothing is picked) or the picked curves, the values
//! or what they are when left out, and what the tool must keep clear of: the
//! bodies and fixtures that stand over the strokes, the holder, and on the
//! ways between strokes the stock at every copy of the setup's patterns.

#[allow(unused_imports)]
use crate::ops::*;

use std::sync::Arc;

use super::patterns::{ProgramPlace, placed_mesh};
use super::{Outlines, SetupFrame, default_stepover, placed_refusal};
use crate::cam::engine::TriMesh;
use crate::cam::engine::covered::covered_regions;
use crate::cam::engine::ops::texture::{
    self as strokes, DEFAULT_MAX_DEPTH, DEFAULT_MAX_LENGTH, DEFAULT_MAX_OVERLAP, DEFAULT_MIN_DEPTH,
    DEFAULT_MIN_LENGTH, DEFAULT_TOLERANCE, DEFAULT_VARIATION, texture_refusal,
};
use crate::cam::engine::ops::{Heights, Surface, TextureOp, TextureSite, texture};
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::playback::Meant;
use crate::cam::engine::stock::{Grid, HeightMap};
use crate::cam::engine::tool::{Cutting, Tool};
use crate::cam::engine::toolpath::Toolpath;
use crate::cam::{
    CamBody, CamInput, CamMachine, CamOperation, CamSetup, CamTool, CamValue, OperationKind, Stock,
    ToolKind, ValueKind,
};
use crate::document::Document;
use crate::kernel::Kernel;
use mitcad_cam::geom::{Contour, Region};
use serde_json::{Map, Value, json};

/// How finely the outline of a stock body or a round bar is read (mm).
const STOCK_DEVIATION: f64 = 0.01;

const NOT_TEXTURE: &str = "The operation is not a Texture.";
const NO_CURVES: &str = "The Texture has no curves: pick sketch curves, edges, a sketch or a text to cut along, or choose Rows.";
const NO_BODIES: &str = "Follow Surface needs a body: the setup has none to follow. Choose the setup's Bodies, or turn Follow Surface off.";
const WALLS_ASSUMED: &str = "The Top is under the stock's top and the setup has no bodies: the stock is taken to stand all round the picked areas, and the strokes keep the tool and its holder clear of it.";
const OVER_STOCK: &str = "The Top is under the stock's top: the tool goes down to each stroke through what stands over it at the Plunge Feedrate. Clear that first, or tick Skip Strokes in Air to go by what earlier operations left.";
const OVER_SURFACE: &str = "The bodies' surfaces are under the stock's top: the tool goes down to each stroke through what stands over it at the Plunge Feedrate. Clear that first, or tick Skip Strokes in Air to go by what earlier operations left.";
/// The stock's nodes for telling whether it stands over a surface (mm).
const STOCK_STEP: f64 = 0.5;
const STOCK_NODES: usize = 400_000;
/// A Texture's open outlines, which bound no area.
pub(super) const TEXTURE_OPEN_LEFT_OUT: &str = "An open chain of the picked curves is left out, as rows fill closed areas only: close it with Join Open Ends in its sketch, or choose Picked Curves to cut along it.";

/// What a Texture's toolpath is made on.
pub(crate) struct TextureOn<'a> {
    pub setup: &'a CamSetup,
    pub sf: &'a SetupFrame,
    pub machine: &'a CamMachine,
    /// The stock earlier operations left, with Skip Strokes in Air.
    pub stock: Option<&'a HeightMap>,
    pub outlines: &'a Outlines,
    pub top: f64,
    pub step_down: f64,
    pub heights: &'a Value,
    pub cutting: &'a Value,
}

/// Whether its strokes run along the picked curves, not in rows.
fn picks_curves(op: &CamOperation) -> bool {
    matches!(
        op.kind,
        OperationKind::Texture {
            picked_curves: true,
            ..
        }
    )
}

/// Whether its strokes go down from the bodies' surfaces, not from its Top.
pub(super) fn follows_surface(op: &CamOperation) -> bool {
    matches!(
        op.kind,
        OperationKind::Texture {
            follow_surface: true,
            ..
        }
    )
}

fn joined(meshes: impl IntoIterator<Item = TriMesh>) -> TriMesh {
    let mut all = TriMesh::default();
    for mesh in meshes {
        let base = all.vertices.len() as u32;
        all.vertices.extend(mesh.vertices);
        all.triangles
            .extend(mesh.triangles.iter().map(|t| t.map(|i| i + base)));
    }
    all
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTextureOps<K: Kernel> {
    /// A Texture's values, each its own or what it is when left out, as the
    /// engine takes them; its areas, curves, heights and feeds left empty.
    /// The rows' own values are the usual ones where it has no rows.
    fn cam_texture_values(
        &self,
        op: &CamOperation,
        tool: Option<&Tool>,
    ) -> Result<TextureOp, String>;

    /// The areas of a Texture and the curves it runs along: one of the two.
    /// With nothing picked the stock's outline.
    fn cam_texture_picks(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        outlines: &Outlines,
    ) -> Result<(Vec<Region>, Vec<Contour>), String>;

    /// The toolpath of a Texture and what to tell about it.
    fn cam_texture(
        &self,
        on: &TextureOn,
        op: &CamOperation,
        tool: &CamTool,
        engine_tool: &Tool,
    ) -> Result<(Toolpath, Vec<String>), String>;

    /// The values a Texture takes (`texture_…`): set, or by default.
    fn cam_texture_auto(&self, op: &CamOperation, values: &mut Map<String, Value>);

    /// What is wrong with a Texture's values, and what it does not take.
    fn cam_check_texture(&self, op: &CamOperation) -> Result<(), String>;

    /// How deep into the part a Texture cuts on purpose.
    fn cam_texture_meant(&self, op: &CamOperation, sf: &SetupFrame) -> Vec<Meant>;

    /// Where on `grid` each operation of a program is to cut into the part:
    /// a Texture inside its areas or along its curves, where its copy is.
    /// None for the others, which cut so wherever they cut.
    fn cam_meant_within(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        placed: &[ProgramPlace],
        program: &crate::cam::engine::Program,
        grid: &Grid,
    ) -> Vec<Option<Arc<Vec<bool>>>>;
}

impl<K: Kernel> CamTextureOps<K> for Document<K> {
    fn cam_texture_values(
        &self,
        op: &CamOperation,
        tool: Option<&Tool>,
    ) -> Result<TextureOp, String> {
        let OperationKind::Texture {
            min_depth,
            max_depth,
            min_length,
            max_length,
            max_overlap,
            variation,
            angle,
            boundary_offset,
            seed,
            picked_curves,
            follow_surface: _,
            skip_air: _,
        } = &op.kind
        else {
            return Err(NOT_TEXTURE.to_owned());
        };
        let value = |v: &Option<CamValue>, kind: ValueKind, usual: f64| {
            self.cam_value(v, kind).map(|v| v.unwrap_or(usual))
        };
        let length = |v: &Option<CamValue>, usual: f64| value(v, ValueKind::Length, usual);
        let mut out = TextureOp {
            areas: Vec::new(),
            curves: Vec::new(),
            top: 0.0,
            depth: [
                length(min_depth, DEFAULT_MIN_DEPTH)?,
                length(max_depth, DEFAULT_MAX_DEPTH)?,
            ],
            length: [
                length(min_length, DEFAULT_MIN_LENGTH)?,
                length(max_length, DEFAULT_MAX_LENGTH)?,
            ],
            max_overlap: DEFAULT_MAX_OVERLAP,
            variation: DEFAULT_VARIATION,
            stepover: 1.0,
            angle: 0.0,
            boundary_offset: 0.0,
            seed: *seed,
            step_down: 0.0,
            stock_bottom: 0.0,
            edge_walls: 0.0,
            heights: Heights {
                clearance: 0.0,
                retract: 0.0,
                feed: None,
            },
            cutting: Cutting {
                spindle_rpm: 0.0,
                feed: 0.0,
                plunge_feed: 0.0,
                ramp_feed: None,
            },
            tolerance: DEFAULT_TOLERANCE,
        };
        if !*picked_curves {
            out.max_overlap = value(max_overlap, ValueKind::Number, DEFAULT_MAX_OVERLAP)?;
            out.variation = value(variation, ValueKind::Number, DEFAULT_VARIATION)?;
            out.angle = value(angle, ValueKind::Angle, 0.0)?;
            out.boundary_offset = length(boundary_offset, 0.0)?;
            let usual = tool.and_then(|t| default_stepover(&op.kind, t));
            out.stepover = length(&op.stepover, usual.map_or(1.0, |share| share.value))?;
        }
        Ok(out)
    }

    fn cam_texture_picks(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        outlines: &Outlines,
    ) -> Result<(Vec<Region>, Vec<Contour>), String> {
        let areas = |outlines: &Outlines| outlines.regions.iter().map(|(r, _)| r.clone()).collect();
        if picks_curves(op) {
            if outlines.contours.is_empty() {
                return Err(NO_CURVES.to_owned());
            }
            let curves = outlines.contours.iter().map(|(c, _)| c.clone()).collect();
            return Ok((Vec::new(), curves));
        }
        if !op.inputs.is_empty() {
            return match (outlines.regions.is_empty(), outlines.left_out.first()) {
                (false, _) => Ok((areas(outlines), Vec::new())),
                (true, Some(why)) => Err(why.clone()),
                (true, None) => Err(TEXTURE_OPEN_LEFT_OUT.to_owned()),
            };
        }
        // The stock as it is seen from above.
        let mesh = match (&setup.stock, sf.round_bar()) {
            (_, Some(bar)) => Some(bar.mesh(STOCK_DEVIATION)),
            (Stock::Body { body, occurrence }, None) if sf.nest.is_none() => {
                let placed = self.cam_body_placed(&CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                Some(self.cam_work_mesh(&[placed], sf, STOCK_DEVIATION)?)
            }
            _ => None,
        };
        let regions = match mesh {
            Some(mesh) => {
                let corner = |i: u32| mesh.vertices[i as usize];
                let triangles: Vec<[[f64; 3]; 3]> =
                    mesh.triangles.iter().map(|t| t.map(corner)).collect();
                covered_regions(&triangles)
            }
            None => vec![Region {
                outer: Contour::rectangle(
                    [sf.stock_min[0], sf.stock_min[1]],
                    [sf.stock_max[0], sf.stock_max[1]],
                ),
                islands: Vec::new(),
            }],
        };
        Ok((regions, Vec::new()))
    }

    fn cam_texture(
        &self,
        on: &TextureOn,
        op: &CamOperation,
        tool: &CamTool,
        engine_tool: &Tool,
    ) -> Result<(Toolpath, Vec<String>), String> {
        let (setup, sf) = (on.setup, on.sf);
        // (A countersink has a V-bit's shape, but does not cut sideways.)
        if matches!(tool.shape, ToolKind::Countersink { .. }) {
            return Err(
                "A Texture needs a ball end mill, an engraving cutter or a chamfer mill: a countersink does not cut along a line."
                    .to_owned(),
            );
        }
        let mut made = self.cam_texture_values(op, Some(engine_tool))?;
        (made.areas, made.curves) = self.cam_texture_picks(setup, sf, op, on.outlines)?;
        made.top = on.top;
        made.step_down = on.step_down;
        made.stock_bottom = sf.stock_min[2];
        let read = |e: serde_json::Error| e.to_string();
        made.heights = serde_json::from_value(on.heights.clone()).map_err(read)?;
        made.cutting = serde_json::from_value(on.cutting.clone()).map_err(read)?;
        // What stands over the strokes: the bodies' walls and bosses, and the
        // fixtures as seen from each copy of its own.
        let placed = |e| placed_refusal(e, Some(&sf.frame));
        let own: Vec<CopyPlace> = self
            .cam_own_places(setup, sf, op)?
            .iter()
            .map(CopyPlace::back)
            .collect();
        let fixtures = placed_mesh(
            &joined(
                self.cam_fixture_meshes(setup, sf)?
                    .into_iter()
                    .map(|f| f.mesh),
            ),
            &own,
        );
        let follows = follows_surface(op);
        let has_bodies = !self.cam_setup_bodies(setup)?.is_empty();
        if follows && !has_bodies {
            return Err(NO_BODIES.to_owned());
        }
        let bodies = if has_bodies {
            self.cam_surface_mesh(setup, sf, op)?
        } else {
            TriMesh::default()
        };
        let (surface, walls) = if follows {
            let walls = match fixtures.triangles.is_empty() {
                true => None,
                false => Some(Surface::new(&fixtures).map_err(placed)?),
            };
            (Some(Surface::new(&bodies).map_err(placed)?), walls)
        } else {
            let walls = strokes::raised(&joined([bodies, fixtures]), on.top).map_err(placed)?;
            (None, walls)
        };
        let mut notes = Vec::new();
        let over = sf.stock_max[2] - on.top;
        if over > 1e-6 && !follows {
            if !has_bodies && !op.inputs.is_empty() && !picks_curves(op) {
                made.edge_walls = over;
                notes.push(WALLS_ASSUMED.to_owned());
            }
            if on.stock.is_none() {
                notes.push(OVER_STOCK.to_owned());
            }
        }
        let model = self.cam_spindle_model(on.machine, tool.number);
        let holder = crate::cam::engine::ops::drill::reach_over_flutes(&model, engine_tool);
        let ways = self.cam_drill_hops(setup, sf, on.machine, op, tool.number, engine_tool)?;
        let site = TextureSite {
            surface: surface.as_ref(),
            walls: walls.as_ref(),
            holder: &holder,
            ways: Some(&ways),
            stock: on.stock,
            skip_air: on.stock.is_some(),
        };
        let found = texture(&made, &site, engine_tool).map_err(placed)?;
        // A stroke starts and ends on the surface: is there stock over it?
        let ends: Vec<[f64; 3]> = (found.strokes.iter())
            .flat_map(|s| [s.from, s.to])
            .filter(|p| sf.stock_max[2] - p[2] > STOCK_DEVIATION)
            .collect();
        if follows
            && on.stock.is_none()
            && !ends.is_empty()
            && let Ok(stock) = self.cam_stock_map(setup, sf, STOCK_STEP, STOCK_NODES)
        {
            let g = stock.grid;
            // Between its nodes a stock that is no box is known to a step.
            let sure = match &setup.stock {
                Stock::Round { .. } | Stock::Body { .. } if sf.nest.is_none() => {
                    g.step[0].max(g.step[1])
                }
                _ => STOCK_DEVIATION,
            };
            if ends.iter().any(|p| {
                g.nearest(p[0], p[1])
                    .is_some_and(|(i, j)| stock.at(i, j) - p[2] > sure)
            }) {
                notes.push(OVER_SURFACE.to_owned());
            }
        }
        notes.extend(found.notes);
        Ok((found.toolpath, notes))
    }

    fn cam_texture_auto(&self, op: &CamOperation, values: &mut Map<String, Value>) {
        let OperationKind::Texture {
            min_depth,
            max_depth,
            min_length,
            max_length,
            max_overlap,
            variation,
            angle,
            boundary_offset,
            ..
        } = &op.kind
        else {
            return;
        };
        for (key, value, kind, usual) in [
            ("min_depth", min_depth, ValueKind::Length, DEFAULT_MIN_DEPTH),
            ("max_depth", max_depth, ValueKind::Length, DEFAULT_MAX_DEPTH),
            (
                "min_length",
                min_length,
                ValueKind::Length,
                DEFAULT_MIN_LENGTH,
            ),
            (
                "max_length",
                max_length,
                ValueKind::Length,
                DEFAULT_MAX_LENGTH,
            ),
            (
                "max_overlap",
                max_overlap,
                ValueKind::Number,
                DEFAULT_MAX_OVERLAP,
            ),
            ("variation", variation, ValueKind::Number, DEFAULT_VARIATION),
            ("angle", angle, ValueKind::Angle, 0.0),
            ("boundary_offset", boundary_offset, ValueKind::Length, 0.0),
        ] {
            let Ok(given) = self.cam_value(value, kind) else {
                continue;
            };
            let source = if given.is_some() { "set" } else { "default" };
            values.insert(
                format!("texture_{key}"),
                json!({"value": given.unwrap_or(usual), "source": source}),
            );
        }
    }

    fn cam_check_texture(&self, op: &CamOperation) -> Result<(), String> {
        if op
            .inputs
            .iter()
            .any(|i| matches!(i, CamInput::Point { .. }))
        {
            return Err(
                "A Texture fills areas or runs along curves: a point is neither.".to_owned(),
            );
        }
        if let Some(why) = texture_refusal(&self.cam_texture_values(op, None)?) {
            return Err(why);
        }
        if op.depths.bottom.is_some() || op.stock_to_leave.is_some() {
            return Err(
                "A Texture has no Bottom or Stock to Leave: its Cut Depths set how deep it goes."
                    .to_owned(),
            );
        }
        Ok(())
    }

    fn cam_texture_meant(&self, op: &CamOperation, sf: &SetupFrame) -> Vec<Meant> {
        let (Ok(values), Ok(levels)) = (
            self.cam_texture_values(op, None),
            self.cam_op_levels(op, sf),
        ) else {
            return Vec::new();
        };
        let deepest = values.depth[1];
        if follows_surface(op) {
            return vec![Meant {
                depth: deepest,
                top: f64::INFINITY,
            }];
        }
        // Down from its Top, which may be over the part's.
        let top = levels.top;
        let depth = top.min(sf.bodies_top) - (top - deepest);
        if depth > 0.0 {
            vec![Meant { depth, top }]
        } else {
            Vec::new()
        }
    }

    fn cam_meant_within(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        placed: &[ProgramPlace],
        program: &crate::cam::engine::Program,
        grid: &Grid,
    ) -> Vec<Option<Arc<Vec<bool>>>> {
        let nodes = |place: &ProgramPlace, tool: &Tool| -> Option<Arc<Vec<bool>>> {
            let op = setup.operations.iter().find(|o| o.id == place.id)?;
            if !matches!(op.kind, OperationKind::Texture { .. }) {
                return None;
            }
            // (Unread, nothing of it is meant.)
            let found = || -> Result<Vec<bool>, String> {
                let at = self.cam_place_of(setup, sf, place)?.at();
                let values = self.cam_texture_values(op, Some(tool))?;
                let outlines = self.cam_outlines(op, sf)?;
                let (areas, curves) = self.cam_texture_picks(setup, sf, op, &outlines)?;
                let moved =
                    |line: Vec<[f64; 2]>| -> Vec<[f64; 2]> { line.into_iter().map(at).collect() };
                let areas: Vec<Vec<Vec<[f64; 2]>>> = areas
                    .iter()
                    .map(|a| strokes::area_points(a, values.tolerance))
                    .map(|a| a.into_iter().map(moved).collect())
                    .collect();
                let curves: Vec<Vec<[f64; 2]>> = curves
                    .iter()
                    .map(|c| moved(strokes::curve_points(c, values.tolerance)))
                    .collect();
                let reach = if follows_surface(op) {
                    tool.radius()
                } else {
                    strokes::half_width(tool, values.depth[1]).map_err(|e| e.message)?
                };
                Ok(strokes::texture_nodes(grid, &areas, &curves, reach))
            };
            Some(Arc::new(
                found().unwrap_or_else(|_| vec![false; grid.nx * grid.ny]),
            ))
        };
        placed
            .iter()
            .zip(&program.operations)
            .map(|(place, made)| nodes(place, &made.tool))
            .collect()
    }
}
