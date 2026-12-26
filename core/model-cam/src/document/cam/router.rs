// SPDX-License-Identifier: MIT
//! Router Edge milling (mitcad#2604, step 7; docs/cam.md, "Router Edge
//! milling"): the cut of a Router Edge feature run with the same router
//! bit. Its bit and centre lines come from the feature's last build
//! ([`crate::features::RouterRun`]), placed where the occurrence its body
//! was picked in places it and taken into the work coordinates: the face
//! the router sits on must face up the setup's Z, and the operation's tool
//! must be that bit (the same profile and sizes), so nothing is chosen
//! twice.
//!
//! On a nest's sheet (mitcad#3698) the Router Edge's body stands for its
//! copies there: its centre lines are run where each copy lies, as the
//! other operations' picks are (`nest.rs`, `cam_nest_moves`).

#[allow(unused_imports)]
use crate::ops::*;

use std::sync::Arc;

use mitcad_cam::geom::{Contour, Vertex};
use mitcad_vec3::{cross, dot, norm, sub};

use super::super::Document;
use super::SetupFrame;
use crate::cam::outline;
use crate::cam::{CamInput, CamMachine, CamTool, ToolKind};
use crate::features::{FeatureDef, OccurrencePath, RouterRun};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;

const NOT_ROUTER_EDGE: &str = "The feature the operation runs is gone or is not a Router Edge.";
const NOT_BUILT: &str = "The Router Edge the operation runs is not built or failed: fix it or move the timeline marker past it.";
const OTHER_BIT: &str = "The operation's tool is not the router bit its Router Edge cuts with: choose a router bit of the same profile and sizes.";
const NOT_UP: &str = "The face the Router Edge's router sits on does not face up the setup's Z axis: set the setup's work axes so that the router comes down onto it.";
const NO_BIT: &str = "The setup's machine has no router bit like the one the Router Edge cuts with: add it to the machine's tool library.";
const NOT_ON_SHEET: &str = "No part on this nest sheet has the Router Edge the operation runs: its part is on other sheets.";

/// Adds `seg` to the end of a centre line: a straight one that goes on in
/// line with the straight one before it (a run on past a free end, the
/// edge after it) lengthens that one, so the bit cuts it as one move.
fn join_straight(segs: &mut Vec<outline::Seg>, seg: outline::Seg) {
    if let Some(last) = segs.last_mut()
        && last.bulge == 0.0
        && seg.bulge == 0.0
    {
        let (u, v) = (sub(last.b, last.a), sub(seg.b, seg.a));
        let (lu, lv) = (norm(u), norm(v));
        let joined = norm(sub(last.b, seg.a)) <= 1e-9;
        let along = lu > 0.0 && lv > 0.0 && dot(u, v) > 0.0;
        // In line: the sideways offset of the new end within 1e-9 mm.
        if joined && along && norm(cross(u, v)) / lu <= 1e-9 * (1.0 + lv) {
            last.b = seg.b;
            return;
        }
    }
    segs.push(seg);
}

/// What Router Edge milling runs, in the work coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RouterPaths {
    /// The bit's centre lines, each run from its first vertex.
    pub paths: Vec<Contour>,
    /// The face's height: the cut's top.
    pub top: f64,
    /// The cutter's lowest point at the cut's depth.
    pub bottom: f64,
    /// The bit narrows going up: it cuts in one pass at its full depth.
    pub one_pass: bool,
}

/// Commands and queries of this file, on a document.
pub trait CamRouterCommands<K: Kernel> {
    /// A Router Edge's bit and centre lines as its last build left them
    /// (mitcad#2604, step 7); none when it was not built (after the
    /// timeline marker, suppressed) or failed.
    fn router_run(&self, feature: FeatureUid) -> Option<Arc<RouterRun>>;
}

impl<K: Kernel> CamRouterCommands<K> for Document<K> {
    fn router_run(&self, feature: FeatureUid) -> Option<Arc<RouterRun>> {
        let output = self.feature_result(feature)?.output.as_deref()?;
        if output.result.is_err() {
            return None;
        }
        output.extras.router.clone()
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamRouterOps<K: Kernel> {
    /// The Router Edge `feature`'s body and its run, refused in words.
    fn cam_router_feature(&self, feature: FeatureUid) -> Result<(BodyUid, Arc<RouterRun>), String>;

    /// What Router Edge milling's fingerprint follows: the Router Edge's
    /// last build (its bit and centre lines), where the occurrence places
    /// its body and, on a nest's sheet, where its copies there lie
    /// (mitcad#3698: nesting again moves the cut), or why there is none.
    fn cam_router_fingerprint(
        &self,
        feature: FeatureUid,
        occurrence: &OccurrencePath,
        sf: Option<&SetupFrame>,
        f: &mut Fingerprint,
    );

    /// What Router Edge milling of `feature` with `tool` runs in the
    /// setup's work coordinates, its body placed by `occurrence`; on a
    /// nest's sheet where each copy of that body there lies (mitcad#3698),
    /// the copies in the sheet's order.
    fn cam_router_paths(
        &self,
        feature: FeatureUid,
        occurrence: &OccurrencePath,
        sf: &SetupFrame,
        tool: &CamTool,
    ) -> Result<RouterPaths, String>;

    /// The tool of `machine` that cuts as the Router Edge `feature`'s bit:
    /// a new Router Edge milling's tool when none is given. Of several, one
    /// whose cutting length reaches the cut's depth, the lowest number.
    fn cam_router_tool(
        &self,
        feature: FeatureUid,
        machine: Option<&CamMachine>,
    ) -> Result<u32, String>;
}

impl<K: Kernel> CamRouterOps<K> for Document<K> {
    fn cam_router_feature(&self, feature: FeatureUid) -> Result<(BodyUid, Arc<RouterRun>), String> {
        let entry = self
            .feature(feature)
            .ok_or_else(|| NOT_ROUTER_EDGE.to_owned())?;
        let FeatureDef::RouterEdge(def) = &entry.def else {
            return Err(NOT_ROUTER_EDGE.to_owned());
        };
        let run = self
            .router_run(feature)
            .ok_or_else(|| NOT_BUILT.to_owned())?;
        Ok((def.body, run))
    }

    fn cam_router_fingerprint(
        &self,
        feature: FeatureUid,
        occurrence: &OccurrencePath,
        sf: Option<&SetupFrame>,
        f: &mut Fingerprint,
    ) {
        let (body, run) = match self.cam_router_feature(feature) {
            Ok(found) => found,
            Err(e) => {
                f.str(&e);
                return;
            }
        };
        let _ = serde_json::to_writer(&mut *f, &*run);
        let input = CamInput::Body {
            body,
            occurrence: occurrence.clone(),
        };
        match self.cam_input_placement(&input) {
            Ok(placement) => {
                for c in placement
                    .linear
                    .iter()
                    .flatten()
                    .chain(&placement.translation)
                {
                    f.f64(*c);
                }
            }
            Err(e) => {
                f.str(&e);
            }
        }
        if let Some(sf) = sf
            && sf.nest.is_some()
        {
            match self.cam_nest_moves(sf, &input) {
                Ok(moves) => {
                    f.u64(moves.len() as u64);
                    for m in moves {
                        for c in m.linear.iter().flatten().chain(&m.translation) {
                            f.f64(*c);
                        }
                    }
                }
                Err(e) => {
                    f.str(&e);
                }
            }
        }
    }

    fn cam_router_paths(
        &self,
        feature: FeatureUid,
        occurrence: &OccurrencePath,
        sf: &SetupFrame,
        tool: &CamTool,
    ) -> Result<RouterPaths, String> {
        let (body, run) = self.cam_router_feature(feature)?;
        let ToolKind::Router { bit } = &tool.shape else {
            return Err(OTHER_BIT.to_owned());
        };
        if !run.bit.can_machine_with(bit) {
            return Err(OTHER_BIT.to_owned());
        }
        let input = CamInput::Body {
            body,
            occurrence: occurrence.clone(),
        };
        let picked = self.cam_input_placement(&input)?;
        // One move outside nests; one per copy on a nest's sheet, none
        // when the sheet has no copy of the body.
        let moves = self.cam_nest_moves(sf, &input)?;
        if moves.is_empty() {
            return Err(NOT_ON_SHEET.to_owned());
        }
        let mut paths = Vec::with_capacity(run.chains.len() * moves.len());
        let mut bottom = None;
        for moved in &moves {
            let placement = moved.after(&picked);
            let axis = sf.frame.direction(placement.apply_vector(run.axis));
            if axis[2] < (1.0 - 1e-6) * norm(axis) {
                return Err(NOT_UP.to_owned());
            }
            for chain in &run.chains {
                let mut segs: Vec<outline::Seg> = Vec::new();
                for curve in &chain.curves {
                    if let Some(piece) = outline::piece_of_curve(curve) {
                        for seg in outline::work_segments(&piece.placed(&placement), &sf.frame) {
                            join_straight(&mut segs, seg);
                        }
                    }
                }
                let (Some(first), Some(last)) = (segs.first(), segs.last()) else {
                    continue;
                };
                bottom.get_or_insert(first.a[2]);
                let mut vertices: Vec<Vertex> = segs
                    .iter()
                    .map(|s| Vertex::new(s.a[0], s.a[1], s.bulge))
                    .collect();
                paths.push(if chain.closed {
                    Contour::closed(vertices)
                } else {
                    vertices.push(Vertex::line(last.b[0], last.b[1]));
                    Contour::open(vertices)
                });
            }
        }
        let bottom = bottom.ok_or_else(|| "The Router Edge has nothing to cut.".to_owned())?;
        Ok(RouterPaths {
            paths,
            top: bottom + run.depth,
            bottom,
            one_pass: !run.bit.widens_upwards(),
        })
    }

    fn cam_router_tool(
        &self,
        feature: FeatureUid,
        machine: Option<&CamMachine>,
    ) -> Result<u32, String> {
        let (_, run) = self.cam_router_feature(feature)?;
        let machine = machine.ok_or_else(|| {
            "Give the setup a machine: Router Edge milling takes the router bit from its tool library."
                .to_owned()
        })?;
        let same: Vec<&CamTool> = machine
            .tools
            .tools
            .iter()
            .filter(
                |t| matches!(&t.shape, ToolKind::Router { bit } if run.bit.can_machine_with(bit)),
            )
            .collect();
        same.iter()
            .find(|t| t.flute_length >= run.depth - 1e-9)
            .or(same.first())
            .map(|t| t.number)
            .ok_or_else(|| NO_BIT.to_owned())
    }
}
