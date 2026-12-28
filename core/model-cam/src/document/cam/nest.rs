// SPDX-License-Identifier: MIT
//! Nests in the document (mitcad#3362, [`crate::cam::nest`]): a nest kept
//! with its layout, a milling setup per sheet, and where a nest setup's
//! bodies, stock and operation inputs lie.
//!
//! A nest setup machines the copies on its sheet: each copy's body where
//! the layout places it ([`crate::cam::nest::NestCopy::placement`]). An
//! operation's input is picked on a part's source (its face, edges,
//! sketch or point where the design has it); on the sheet it stands for
//! every copy of that source there, moved from where the source lies to
//! where each copy lies. An input of a source with no copy on the sheet
//! adds nothing to that sheet, so that one operation suits every sheet.
//! A point goes with every body of its component; one that became fixed
//! when a component took its part in keeps the part's bodies
//! ([`CamInput::copies_of`], mitcad#6681).

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::{Document, ModelError, SetupFrame, invalid};
use crate::cam::copied::NewIds;
use crate::cam::nest::{CamNest, NestSheetRef};
use crate::cam::outline::WorkFrame;
use crate::cam::{CamInput, CamSetup, MAX_SETUPS, SetupRef, Stock, Wcs, WcsOrigin};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// A nest setup whose nest or sheet is gone.
const SHEET_GONE: &str = "The nest sheet the setup machines is gone: nest the parts again.";

/// The name of a sheet's setup: the nest's and the sheet's id.
fn nest_setup_name(nest: &CamNest, sheet: &str) -> String {
    format!("{} {sheet}", nest.name.trim())
}

/// Commands and queries of this file, on a document.
pub trait CamNestCommands<K: Kernel> {
    /// Keeps a nest with its layout (`nest_parts`, the api's
    /// `cam_nest.rs`): a new one when its id is 0, else in place of the one
    /// of its id. Each sheet gets a milling setup named by the nest and
    /// the sheet's id (`Nest 1 S03`): a sheet's setup that is there keeps
    /// its operations, a new one copies `template`'s machine, post settings
    /// and operations (none: a new setup's defaults), and the setups of
    /// sheets no longer there are deleted. One undo step; the nest's id
    /// and its setups' ids, in the order of its sheets.
    fn put_cam_nest(
        &mut self,
        nest: CamNest,
        template: Option<&SetupRef>,
    ) -> Result<(u32, Vec<u32>), ModelError>;

    /// Deletes a nest with its sheets' setups (`delete_nest`).
    fn delete_cam_nest(&mut self, id: u32) -> Result<(), ModelError>;

    /// The `cam_nests` query: every nest as kept, each sheet with the id
    /// and name of its setup (none when it was deleted).
    fn cam_nests_json(&self) -> Value;
}

impl<K: Kernel> CamNestCommands<K> for Document<K> {
    fn put_cam_nest(
        &mut self,
        nest: CamNest,
        template: Option<&SetupRef>,
    ) -> Result<(u32, Vec<u32>), ModelError> {
        let mut nest = nest;
        nest.check().map_err(invalid)?;
        let mut cam = self.state().cam.clone();
        if nest.id == 0 {
            nest.id = cam.nests.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        } else if cam.nest(nest.id).is_none() {
            return Err(invalid("There is no such nest."));
        }
        if cam
            .nests
            .iter()
            .any(|n| n.id != nest.id && n.name.trim().eq_ignore_ascii_case(nest.name.trim()))
        {
            return Err(invalid("Another nest has that name."));
        }
        let template = match template {
            Some(t) => Some(cam.setups[self.cam_setup_index(t)?].clone()),
            None => None,
        };
        if template.as_ref().is_some_and(|t| self.cam_on_lathe(t)) {
            return Err(invalid(
                "A nest's sheets are machined on a mill, not on a lathe.",
            ));
        }
        // The setups of sheets no longer there go, with their programs last
        // posted.
        let id = nest.id;
        let gone: Vec<u32> = cam
            .setups
            .iter()
            .filter(|s| {
                s.nest
                    .as_ref()
                    .is_some_and(|r| r.nest == id && nest.sheet(&r.sheet).is_none())
            })
            .map(|s| s.id)
            .collect();
        cam.setups.retain(|s| !gone.contains(&s.id));
        cam.posted.retain(|p| !gone.contains(&p.setup));
        match cam.nests.iter().position(|n| n.id == id) {
            Some(i) => cam.nests[i] = nest.clone(),
            None => cam.nests.push(nest.clone()),
        }
        let mut ids = Vec::new();
        for sheet in &nest.layout.sheets {
            let name = nest_setup_name(&nest, &sheet.id);
            if let Some(setup) = cam.setups.iter_mut().find(|s| {
                s.nest
                    .as_ref()
                    .is_some_and(|r| r.nest == id && r.sheet == sheet.id)
            }) {
                setup.name = name;
                ids.push(setup.id);
                continue;
            }
            if cam.setups.len() >= MAX_SETUPS {
                return Err(invalid(format!(
                    "A design has at most {MAX_SETUPS} setups: the nest has too many sheets."
                )));
            }
            let setup_id = cam.take_id();
            let mut setup = match &template {
                Some(t) => {
                    let mut setup = t.clone();
                    setup.id = setup_id;
                    setup.bodies.clear();
                    setup.stock = Stock::default();
                    setup.placement = None;
                    setup.lathe = None;
                    // The sheet's own axes, the design's; of the work
                    // zero only a stock corner, which every sheet has (a
                    // point or an axis picked on the design is not on the
                    // sheet).
                    let origin = match &t.wcs.origin {
                        origin @ WcsOrigin::Stock { .. } => origin.clone(),
                        _ => WcsOrigin::default(),
                    };
                    setup.wcs = Wcs {
                        origin,
                        ..Wcs::default()
                    };
                    // Its operations with ids of their own; what names one
                    // of them (a rest machining, a V-Carve Clearance, its
                    // manual G-code) names its copy.
                    let mut ids = NewIds::default();
                    for op in &mut setup.operations {
                        let new = cam.take_id();
                        ids.add(op.id, new);
                        op.id = new;
                        op.generated = None;
                        op.threads_told = op.kind.selects_by_thread();
                    }
                    for op in &mut setup.operations {
                        ids.follow(op, |_| false);
                    }
                    ids.bring_patterns_and_code(t, &mut setup);
                    setup
                }
                None => Self::new_cam_setup(&cam, setup_id),
            };
            setup.name = name;
            setup.visible = true;
            setup.nest = Some(NestSheetRef {
                nest: id,
                sheet: sheet.id.clone(),
            });
            self.check_cam_setup(&cam, &setup)?;
            cam.setups.push(setup);
            ids.push(setup_id);
        }
        self.commit_cam(cam, "Nest Parts", (id, ids))
    }

    fn delete_cam_nest(&mut self, id: u32) -> Result<(), ModelError> {
        let mut cam = self.state().cam.clone();
        let Some(i) = cam.nests.iter().position(|n| n.id == id) else {
            return Err(invalid("There is no such nest."));
        };
        cam.nests.remove(i);
        let gone: Vec<u32> = cam
            .setups
            .iter()
            .filter(|s| s.nest.as_ref().is_some_and(|r| r.nest == id))
            .map(|s| s.id)
            .collect();
        cam.setups.retain(|s| !gone.contains(&s.id));
        cam.posted.retain(|p| !gone.contains(&p.setup));
        self.commit_cam(cam, "Delete Nest", ())
    }

    fn cam_nests_json(&self) -> Value {
        let cam = &self.state().cam;
        let nests: Vec<Value> = cam
            .nests
            .iter()
            .map(|nest| {
                let mut value = json!(nest);
                let setups: Vec<Value> = nest
                    .layout
                    .sheets
                    .iter()
                    .map(|sheet| {
                        let setup = cam.setups.iter().find(|s| {
                            s.nest
                                .as_ref()
                                .is_some_and(|r| r.nest == nest.id && r.sheet == sheet.id)
                        });
                        json!({
                            "sheet": sheet.id,
                            "setup": setup.map(|s| s.id),
                            "setup_name": setup.map(|s| s.name.clone()),
                        })
                    })
                    .collect();
                value["setups"] = json!(setups);
                value
            })
            .collect();
        json!({ "nests": nests })
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamNestOps<K: Kernel> {
    /// The indices of the nest and of its sheet a setup machines; none for
    /// a setup of no nest.
    fn cam_nest_sheet(&self, setup: &CamSetup) -> Result<Option<(usize, usize)>, String>;

    /// The copies on a nest's sheet, each body where the layout places it.
    fn cam_nest_bodies(&self, arg_1: (usize, usize)) -> Vec<(BodyUid, Transform)>;

    /// A nest sheet's stock: the box of its contour from its underside up
    /// by the job's thickness, in the axes of `axes`.
    fn cam_nest_stock_box(&self, arg_1: (usize, usize), axes: &WorkFrame) -> ([f64; 3], [f64; 3]);

    /// The moves from where an input's source lies in the design to each
    /// of its copies on the nest's sheet `sf` machines (see the module's
    /// text); one move that changes nothing outside nests and for the
    /// stock, none for a source with no copy on the sheet.
    fn cam_nest_moves(&self, sf: &SetupFrame, input: &CamInput) -> Result<Vec<Transform>, String>;

    /// Where an input lies for its heights and directions: on a nest's
    /// sheet where its first copy there lies (every copy lies on the same
    /// face), else where its occurrence places it.
    fn cam_nest_placement(&self, sf: &SetupFrame, input: &CamInput) -> Result<Transform, String>;
}

impl<K: Kernel> CamNestOps<K> for Document<K> {
    fn cam_nest_sheet(&self, setup: &CamSetup) -> Result<Option<(usize, usize)>, String> {
        let Some(at) = &setup.nest else {
            return Ok(None);
        };
        let cam = &self.state().cam;
        let n = cam
            .nests
            .iter()
            .position(|n| n.id == at.nest)
            .ok_or_else(|| SHEET_GONE.to_owned())?;
        let s = cam.nests[n]
            .layout
            .sheets
            .iter()
            .position(|s| s.id == at.sheet)
            .ok_or_else(|| SHEET_GONE.to_owned())?;
        Ok(Some((n, s)))
    }

    fn cam_nest_bodies(&self, (n, s): (usize, usize)) -> Vec<(BodyUid, Transform)> {
        let nest = &self.state().cam.nests[n];
        let sheet = &nest.layout.sheets[s];
        nest.copies_on(&sheet.id)
            .map(|c| (c.body, c.placement))
            .collect()
    }

    fn cam_nest_stock_box(&self, (n, s): (usize, usize), axes: &WorkFrame) -> ([f64; 3], [f64; 3]) {
        let nest = &self.state().cam.nests[n];
        let sheet = &nest.layout.sheets[s];
        let (lo, hi) = sheet.bounds();
        let o = sheet.origin;
        let t = nest.layout.thickness;
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for x in [lo[0], hi[0]] {
            for y in [lo[1], hi[1]] {
                for z in [0.0, t] {
                    let w = axes.to_work([o[0] + x, o[1] + y, o[2] + z]);
                    for k in 0..3 {
                        min[k] = min[k].min(w[k]);
                        max[k] = max[k].max(w[k]);
                    }
                }
            }
        }
        (min, max)
    }

    fn cam_nest_moves(&self, sf: &SetupFrame, input: &CamInput) -> Result<Vec<Transform>, String> {
        let Some((n, s)) = sf.nest else {
            return Ok(vec![Transform::IDENTITY]);
        };
        let Some(occurrence) = input.occurrence() else {
            return Ok(vec![Transform::IDENTITY]);
        };
        let nest = &self.state().cam.nests[n];
        let sheet = &nest.layout.sheets[s];
        let (body, sketch) = input.source();
        // (A fixed point has no component of its own.)
        let copies_of = input.copies_of();
        let owner = match input {
            CamInput::Point { at, .. } | CamInput::Text { at, .. } => self.cam_ref_owner(at),
            _ => match (body, sketch) {
                (Some(body), _) => self.body_component(body),
                (_, Some(sketch)) => self.feature(sketch).map(|f| f.component),
                _ => None,
            },
        };
        let path = self.cam_path(owner, occurrence)?;
        let back = crate::assembly::inverse(&self.path_transform(&path));
        let mut moves = Vec::new();
        for copy in nest.copies_on(&sheet.id) {
            let copy_owner = self.body_component(copy.body);
            let goes_with = if copies_of.is_empty() {
                body.is_none_or(|b| b == copy.body) && copy_owner == owner
            } else {
                copies_of.contains(&copy.body)
            };
            if !goes_with {
                continue;
            }
            if self
                .cam_path(copy_owner, &copy.occurrence)
                .is_ok_and(|p| p == path)
            {
                moves.push(copy.placement.after(&back));
            }
        }
        Ok(moves)
    }

    fn cam_nest_placement(&self, sf: &SetupFrame, input: &CamInput) -> Result<Transform, String> {
        let picked = self.cam_input_placement(input)?;
        Ok(match self.cam_nest_moves(sf, input)?.first() {
            Some(moved) => moved.after(&picked),
            None => picked,
        })
    }
}
