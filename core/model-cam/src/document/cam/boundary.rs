// SPDX-License-Identifier: MIT
//! A 3-axis operation's Boundary: edges picked round it at any height,
//! seen from above; the tool inside it, on it or outside it with an
//! additional offset; and an operation of several areas of which some have
//! nothing to cut.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;

use mitcad_cam as engine;
use mitcad_cam::CamError;
use mitcad_cam::containment::contained;
use mitcad_cam::geom::{Contour, Region};
use mitcad_cam::toolpath::Toolpath;

use super::{AreaSource, Outlines};
use crate::cam::outline::{self, Seg};
use crate::cam::{CamInput, CamOperation, ValueKind};
use crate::document::Document;
use crate::kernel::Kernel;

/// Said when the edges picked leave the boundary open.
const OPEN_EDGES: &str = "The edges picked as the Boundary do not close seen from above: pick the edges still missing round the area, or use Select Chain on one of them.";

/// Said when what is picked as the Boundary bounds nothing: edges that run
/// straight up, an outline that goes back along itself. It is not the same
/// as none picked, which is the whole stock.
const NO_AREA: &str = "The Boundary picked closes no area seen from above: pick the edges round it, or use Select Chain on one of them.";

/// The least area an outline closes (mm²).
const LEAST_AREA: f64 = 1e-6;

/// The segments that differ seen from above: of the upper and the lower
/// edge of an upright wall one, the first.
fn seen_once(around: Vec<Seg>) -> Vec<Seg> {
    /// The cells the segments' middles are looked up in (mm).
    const CELL: f64 = 0.01;
    let apart = |p: [f64; 3], q: [f64; 3]| (p[0] - q[0]).hypot(p[1] - q[1]);
    let same = |s: &Seg, t: &Seg| {
        let near = outline::JOIN.min(0.1 * apart(s.a, s.b));
        let on = |a, b, bulge: f64| {
            apart(s.a, a) <= near && apart(s.b, b) <= near && (s.bulge - bulge).abs() <= 1e-6
        };
        on(t.a, t.b, t.bulge) || on(t.b, t.a, -t.bulge)
    };
    let mut out: Vec<Seg> = Vec::new();
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for s in around {
        let [i, j] = [0, 1].map(|k| ((s.a[k] + s.b[k]) / 2.0 / CELL).floor() as i64);
        let known = (i - 1..=i + 1)
            .flat_map(|i| (j - 1..=j + 1).map(move |j| (i, j)))
            .filter_map(|cell| cells.get(&cell))
            .flatten()
            .any(|&k| same(&s, &out[k]));
        if !known {
            cells.entry((i, j)).or_default().push(out.len());
            out.push(s);
        }
    }
    out
}

/// Said when the whole tool has no place inside the boundary.
const TOO_NARROW: &str = "The tool does not fit inside the Boundary: use a smaller tool, a smaller Additional Offset, or set the Tool Containment to Tool Center on Boundary.";

impl Outlines {
    /// The areas the picked edges `around` close seen from above, whatever
    /// their heights: an edge that runs straight up is a point there, and
    /// edges over each other are one.
    pub(super) fn add_edges_round(&mut self, mut around: Vec<Seg>) -> Result<(), String> {
        around.retain(|s| {
            s.bulge != 0.0 || (s.a[0] - s.b[0]).hypot(s.a[1] - s.b[1]) > outline::JOIN * 1e-3
        });
        if around.is_empty() {
            return Ok(());
        }
        let top = around
            .iter()
            .flat_map(|s| [s.a[2], s.b[2]])
            .fold(f64::NEG_INFINITY, f64::max);
        let chains = outline::chains(seen_once(around));
        if chains.iter().any(|c| !c.contour.closed) {
            return Err(OPEN_EDGES.to_owned());
        }
        // Two loops on one line would be inside each other and give none.
        // All run the same way round, as a sketch's areas do: whether a
        // place on the line itself counts as inside goes by the way it
        // runs, and with it whether the tool stays down from row to row.
        let mut loops: Vec<Contour> = Vec::new();
        for contour in chains.into_iter().map(|c| c.contour.oriented(true)) {
            let known = |c: &Contour| c.same_outline(&contour, outline::JOIN);
            if contour.area().abs() > LEAST_AREA && !loops.iter().any(known) {
                loops.push(contour);
            }
        }
        self.add_loops(loops, top, AreaSource::Edges);
        Ok(())
    }
}

/// One of an operation's areas: where the tool's center goes, and the
/// area picked it comes from, by its index.
pub(crate) struct Within {
    pub(super) region: Region,
    pub(super) picked: usize,
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamBoundaryOps<K: Kernel> {
    /// The areas the center of `tool` goes in: the regions of `outlines`
    /// by the operation's Tool Containment and Additional Offset; empty
    /// only when no boundary is picked, refused when what is picked closes
    /// no area or has no place for the tool. Of several areas those too
    /// narrow for it are counted in `notes`.
    fn cam_within(
        &self,
        op: &CamOperation,
        outlines: &Outlines,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Vec<Within>, String>;
}

impl<K: Kernel> CamBoundaryOps<K> for Document<K> {
    fn cam_within(
        &self,
        op: &CamOperation,
        outlines: &Outlines,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Vec<Within>, String> {
        let picked = |i: &CamInput| {
            matches!(
                i,
                CamInput::Face { .. } | CamInput::Region { .. } | CamInput::Edges { .. }
            )
        };
        if outlines.regions.is_empty() && op.inputs.iter().any(picked) {
            return Err(NO_AREA.to_owned());
        }
        let more = self
            .cam_value(&op.boundary_offset, ValueKind::Length)?
            .unwrap_or(0.0);
        let reach = op
            .tool_containment
            .unwrap_or_default()
            .reach(tool.diameter / 2.0, more);
        let mut out = Vec::new();
        let mut narrow = 0;
        for (picked, (region, _)) in outlines.regions.iter().enumerate() {
            let regions = contained(region, reach).map_err(|e| e.message)?;
            narrow += usize::from(regions.is_empty());
            out.extend(regions.into_iter().map(|region| Within { region, picked }));
        }
        if out.is_empty() && !outlines.regions.is_empty() {
            return Err(TOO_NARROW.to_owned());
        }
        match narrow {
            0 => {}
            1 => notes.push(
                "1 area of the Boundary is too narrow for the tool and is left out.".to_owned(),
            ),
            n => notes.push(format!(
                "{n} areas of the Boundary are too narrow for the tool and are left out."
            )),
        }
        Ok(out)
    }
}

/// The areas of an operation cut one after another: one with nothing to
/// cut in it is passed over and counted, unless none has anything.
#[derive(Default)]
pub(super) struct Areas {
    cut: usize,
    empty: Vec<String>,
}

impl Areas {
    /// The toolpath in one area: none where it has nothing to cut.
    pub(super) fn take(&mut self, made: Result<Toolpath, CamError>) -> Result<Toolpath, CamError> {
        match made {
            Err(e) if e.nothing => {
                self.empty.push(e.message);
                Ok(Toolpath::default())
            }
            Err(e) => Err(e),
            Ok(path) => {
                self.cut += 1;
                Ok(path)
            }
        }
    }

    /// Said on the operation when areas were passed over; refused when all
    /// were.
    pub(super) fn done(self) -> Result<Option<String>, String> {
        let all = self.cut + self.empty.len();
        match self.empty.into_iter().next() {
            Some(why) if self.cut == 0 => Err(why),
            Some(_) => Ok(Some(format!(
                "{} of the {all} areas of the Boundary have nothing to cut and are left out.",
                all - self.cut
            ))),
            None => Ok(None),
        }
    }
}
