// SPDX-License-Identifier: MIT
//! Deburr: the bodies, the fixtures and the holder as the engine reads
//! them, the edges picked, and in words what was left.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::{Computed, SetupFrame, outline};
use crate::Document;
use crate::cam::engine::collision::TriMesh;
use crate::cam::engine::ops::{DeburrHolder, DeburrOp, DeburrPart, Left, Why, deburr_uncovered};
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::playback::Meant;
use crate::cam::engine::spindle::PartShape;
use crate::cam::engine::stock::{HeightMap, simulate};
use crate::cam::engine::tool::{Tool, ToolShape};
use crate::cam::engine::toolpath::Toolpath;
use crate::cam::{
    CamInput, CamMachine, CamOperation, CamSetup, DeburrEdges, DeburrOnly, OperationKind, ValueKind,
};
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

pub(crate) mod below;

/// The Break Width when left out (mm).
const WIDTH: f64 = 0.5;
/// How far a sharp tip goes below the break when left out (mm); a flat one
/// not at all, and a ball has no such value.
const TIP_OFFSET: f64 = 0.5;
/// The Minimum Edge Angle when left out (degrees).
const MIN_ANGLE: f64 = 40.0;
/// The Clearance when left out (mm).
const CLEARANCE: f64 = 1.0;
/// Exclude Circular Holes from and to, when left out (mm).
const HOLES: [f64; 2] = [0.0, 10.0];
/// How far the tool comes in from the side (mm).
const LEAD: f64 = 1.0;
/// How fine the stock over the edges is looked at (mm), and its most nodes.
const STOCK_STEP: f64 = 0.2;
const STOCK_NODES: usize = 1_000_000;
/// The shortest stock over an edge worth telling (mm).
const UNCOVERED: f64 = 1.0;
/// How far a picked arc's points may leave it (mm).
const ARC: f64 = 0.003;

/// A Deburr's values, the left out ones by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DeburrValues {
    pub width: f64,
    pub tip_offset: f64,
    pub min_angle: f64,
    pub clearance: f64,
    pub no_holes: Option<[f64; 2]>,
}

/// What a Deburr reads of its setup.
pub(crate) struct DeburrSetup<'a> {
    pub setup: &'a CamSetup,
    pub sf: &'a SetupFrame,
    pub machine: &'a CamMachine,
    /// The operations computed so far.
    pub done: &'a [Computed],
}

/// The tool in the words for what it leaves.
#[derive(Debug, Clone, Copy)]
struct Told {
    /// The chamfer mill's angle; none, another tool.
    angle: Option<f64>,
    /// It cuts from below.
    below: bool,
}

/// Whether the tool's edge is a ball's: it has no Tip Offset.
fn is_ball(tool: &Tool) -> bool {
    matches!(
        tool.shape,
        ToolShape::BallEndMill | ToolShape::Lollipop { .. }
    )
}

/// Millimetres in words, to the tenth.
fn mm(v: f64) -> String {
    format!("{} mm", (v * 10.0).round() / 10.0)
}

/// What was left, in words; none for the edges on the side the tool does
/// not cut from.
fn left_in_words(l: &Left, tool: Told) -> Option<String> {
    let angle = tool.angle;
    let many = |one: &str, more: &str| {
        if l.places == 1 {
            format!("1 {one}")
        } else {
            format!("{} {more}", l.places)
        }
    };
    let length = mm(l.length);
    Some(match l.why {
        Why::Upright => format!(
            "{} left: a tool that comes straight down cannot break an upright edge.",
            many("upright corner is", "upright corners are")
        ),
        Why::Underside => return None,
        Why::Angle(_) if tool.below => format!(
            "{} left ({length}): the cutter's side does not lie between the edge's faces. A lollipop mill breaks edges of more angles.",
            many("edge is", "edges are")
        ),
        Why::Angle(Some(a)) => format!(
            "{} left ({length}): the side of a {}° tool does not lie between the edge's faces. A tool of {a}° or {} breaks it, or a ball end mill.",
            many("edge is", "edges are"),
            angle.unwrap_or_default(),
            if angle.is_none_or(|now| a > now) {
                "a little more"
            } else {
                "less"
            }
        ),
        Why::Angle(None) => format!(
            "{} left ({length}): no tool from above lies between the edge's faces.",
            many("edge is", "edges are")
        ),
        Why::Part => format!(
            "{length} of edge is left: the tool would touch the part beside it. {}",
            match angle {
                _ if tool.below => "A smaller cutter gets closer.",
                Some(_) => "A smaller chamfer mill or tip offset gets closer.",
                None => "A smaller ball gets closer.",
            }
        ),
        Why::Fixture => format!("{length} of edge is left: a fixture is in the way."),
        Why::Holder => format!(
            "{length} of edge is left: the holder would touch. Let the tool stick out farther."
        ),
        Why::Shank => format!(
            "{length} of edge is left: the tool's shank would touch the part beside it. A tool with a longer neck or a thinner shank gets there."
        ),
        Why::NoRoom => format!(
            "{} left ({length}): the tool does not fit in.",
            many("rim is", "rims are")
        ),
        Why::Below if tool.below => {
            format!("{length} of edge is left: the tool would go below the Bottom.")
        }
        Why::Below => format!("{length} of edge is left: it lies below the Bottom."),
        Why::Narrow => format!(
            "{length} of edge is broken less than half as wide as asked: the part holds the tool up there. {}",
            match angle {
                _ if tool.below => "A smaller cutter gets closer.",
                Some(_) => "A smaller chamfer mill or tip offset gets closer.",
                None => "A smaller ball gets closer.",
            }
        ),
        Why::Head => format!(
            "{} left ({length}): the tool's head does not go through. A smaller one does.",
            many("rim is", "rims are")
        ),
        Why::Neck => format!(
            "{length} of edge is left: the tool's neck would touch the part. A thinner neck reaches farther under it."
        ),
        Why::ShortNeck(neck) => format!(
            "{length} of edge is left: the tool's shank would touch the part. The neck has to be {neck} mm long."
        ),
        Why::Stock => format!(
            "{length} of edge is left: there is stock under it, which nothing cuts from above. Let the Stock end where the part does, or pick the finished part as the Stock."
        ),
    })
}

/// All that was left, in words, the upright corners last: they are left on
/// every part. The edge of a round end needs another tool angle at every
/// place: more than two of them are told as one. So are the necks that are
/// too short, by the longest one needed.
fn told(left: &[Left], tool: Told) -> Vec<String> {
    let angle = tool.angle;
    let (mut angles, mut length) = (Vec::new(), 0.0);
    let mut shank: Option<Left> = None;
    for l in left {
        match l.why {
            Why::Angle(Some(a)) => {
                angles.push(a);
                length += l.length;
            }
            Why::ShortNeck(neck) => {
                let so_far = shank.get_or_insert(Left { length: 0.0, ..*l });
                so_far.length += l.length;
                if let Why::ShortNeck(longest) = so_far.why {
                    so_far.why = Why::ShortNeck(longest.max(neck));
                }
            }
            _ => {}
        }
    }
    let many = angles.len() > 2;
    let mut out = Vec::new();
    if many && tool.below {
        out.push(format!(
            "{} of edge is left: the cutter's side does not lie between the edge's faces there. A lollipop mill breaks edges of more angles.",
            mm(length)
        ));
    } else if many {
        let low = angles.iter().copied().fold(f64::INFINITY, f64::min);
        let high = angles.iter().copied().fold(0.0, f64::max);
        out.push(format!(
            "{} of edge is left: the side of a {}° tool does not lie between the edge's faces there. A ball end mill breaks edges of any angle; chamfer mills would have to be of {low}° to {high}°.",
            mm(length),
            angle.unwrap_or_default()
        ));
    }
    let upright = |l: &&Left| l.why == Why::Upright;
    let alone = |l: &&Left| match l.why {
        Why::Upright | Why::ShortNeck(_) => false,
        Why::Angle(Some(_)) => !many,
        _ => true,
    };
    out.extend(
        left.iter()
            .filter(alone)
            .chain(&shank)
            .chain(left.iter().filter(upright))
            .filter_map(|l| left_in_words(l, tool)),
    );
    out
}

/// The points along a segment, close enough together on an arc.
fn points(seg: &outline::Seg) -> Vec<[f64; 3]> {
    if seg.bulge.abs() < 1e-9 {
        return vec![seg.a, seg.b];
    }
    let sweep = 4.0 * seg.bulge.atan();
    let chord = [seg.b[0] - seg.a[0], seg.b[1] - seg.a[1]];
    let half = sweep / 2.0;
    let radius = chord[0].hypot(chord[1]) / (2.0 * half.sin().abs()).max(1e-12);
    // The center is left of the chord on an arc counter-clockwise.
    let d = 1.0 / (2.0 * half.tan());
    let center = [
        (seg.a[0] + seg.b[0]) / 2.0 - chord[1] * d,
        (seg.a[1] + seg.b[1]) / 2.0 + chord[0] * d,
    ];
    let start = (seg.a[1] - center[1]).atan2(seg.a[0] - center[0]);
    let one = 2.0 * (1.0 - (ARC / radius).min(1.0)).acos().max(1e-3);
    let n = ((sweep.abs() / one).ceil() as usize).clamp(2, 4096);
    (0..=n)
        .map(|k| {
            let s = k as f64 / n as f64;
            let a = start + sweep * s;
            [
                center[0] + radius * a.cos(),
                center[1] + radius * a.sin(),
                seg.a[2] + (seg.b[2] - seg.a[2]) * s,
            ]
        })
        .collect()
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDeburrOps<K: Kernel> {
    /// A Deburr's values with `tool`; the refusal of one that is out of
    /// range.
    fn cam_deburr_values(&self, op: &CamOperation, tool: &Tool) -> Result<DeburrValues, String>;

    /// The edges a Deburr picked as lines of points in the work
    /// coordinates.
    fn cam_deburr_lines(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<Vec<Vec<[f64; 3]>>, String>;

    /// The holder of the operation's tool, else the spindle's nose, as
    /// cylinders over the tip.
    fn cam_deburr_holder(&self, machine: &CamMachine, tool: &Tool) -> Option<DeburrHolder>;

    /// The setup's bodies a Deburr of picked bodies leaves, as one mesh: they
    /// are in its way as those picked are. None without picked bodies.
    fn cam_deburr_others(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<TriMesh>, String>;

    /// The setup's stock as the operations before `op` leave it (at a
    /// pattern's copies its own operations alone); none when one of them
    /// fails and it can't be told.
    fn cam_deburr_stock(&self, on: &DeburrSetup, op: &CamOperation) -> Option<HeightMap>;

    /// The setup's fixtures as one mesh, as seen from every copy of the
    /// operation's pattern; none without fixtures.
    fn cam_deburr_fixtures(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<TriMesh>, String>;

    /// A Deburr's toolpath and what to tell of it: `heights` and `cutting`
    /// as the engine reads them, `bottom` when it is set.
    fn cam_deburr(
        &self,
        on: &DeburrSetup,
        op: &CamOperation,
        tool: &Tool,
        heights: &Value,
        cutting: &Value,
        bottom: Option<f64>,
    ) -> Result<(Toolpath, Vec<String>), String>;

    /// The bodies a Deburr works on without picks of its own: the setup's,
    /// or its stock body when the design has no other. That is a finished
    /// part, picked as the stock so that only its edges are cut.
    fn cam_deburr_bodies(&self, setup: &CamSetup) -> Result<Vec<(BodyUid, Transform)>, String>;

    /// The part the operations `ids` are held against: the setup's bodies,
    /// or a Deburr's when they are all of that kind.
    fn cam_part_bodies(
        &self,
        setup: &CamSetup,
        ids: &[u32],
    ) -> Result<Vec<(BodyUid, Transform)>, String>;

    /// How deep into the part a Deburr cuts on purpose, straight down: a
    /// chamfer mill's break at the edge; a ball's, which lies steeper on
    /// some edges, twice its width at the most.
    fn cam_deburr_meant(&self, op: &CamOperation, tool: &Tool) -> Vec<Meant>;

    /// A Deburr's values for its panel (`deburr_width`,
    /// `deburr_tip_offset`, `deburr_min_angle`, `deburr_clearance`): set,
    /// or by default (the tip offset `sharp_tip` or `flat_tip`; a ball's is
    /// always 0, `ball`).
    fn cam_deburr_auto(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        values: &mut Map<String, Value>,
    );

    /// Follows a Deburr's fixtures and holder in its fingerprint: it keeps
    /// clear of them.
    fn cam_deburr_fingerprint(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        f: &mut Fingerprint,
        version: &dyn Fn(BodyUid) -> Option<u128>,
    );
}

impl<K: Kernel> CamDeburrOps<K> for Document<K> {
    fn cam_deburr_values(&self, op: &CamOperation, tool: &Tool) -> Result<DeburrValues, String> {
        let OperationKind::Deburr {
            width,
            tip_offset,
            min_angle,
            clearance,
            exclude_holes,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Deburr.".to_owned());
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        let sharp = matches!(tool.shape, ToolShape::VBit { tip_diameter, .. } if tip_diameter <= 0.0)
            || matches!(tool.shape, ToolShape::Dovetail { .. });
        let ball = is_ball(tool);
        let out = DeburrValues {
            width: length(width)?.unwrap_or(WIDTH),
            tip_offset: length(tip_offset)?.unwrap_or(if sharp { TIP_OFFSET } else { 0.0 }),
            min_angle: self
                .cam_value(min_angle, ValueKind::Angle)?
                .unwrap_or(MIN_ANGLE),
            clearance: length(clearance)?.unwrap_or(CLEARANCE),
            no_holes: match exclude_holes {
                Some(h) => Some([
                    length(&h.min)?.unwrap_or(HOLES[0]),
                    length(&h.max)?.unwrap_or(HOLES[1]),
                ]),
                None => None,
            },
        };
        let zero_or_more = |v: f64| v.is_finite() && v >= 0.0;
        if !(out.width.is_finite() && out.width > 0.0) {
            return Err("The Break Width must be more than 0.".to_owned());
        }
        if !ball && !zero_or_more(out.tip_offset) {
            return Err("The Tip Offset must be 0 or more.".to_owned());
        }
        if !(out.min_angle.is_finite() && out.min_angle > 0.0 && out.min_angle < 180.0) {
            return Err(
                "The Minimum Edge Angle must be more than 0 and less than 180 degrees.".to_owned(),
            );
        }
        if !zero_or_more(out.clearance) {
            return Err("The Clearance must be 0 or more.".to_owned());
        }
        if out
            .no_holes
            .is_some_and(|[lo, hi]| !(zero_or_more(lo) && zero_or_more(hi) && lo <= hi))
        {
            return Err(
                "Exclude Circular Holes goes from a diameter to one as large or larger.".to_owned(),
            );
        }
        Ok(DeburrValues {
            tip_offset: if ball { 0.0 } else { out.tip_offset },
            ..out
        })
    }

    fn cam_deburr_lines(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<Vec<Vec<[f64; 3]>>, String> {
        let mut out = Vec::new();
        for input in &op.inputs {
            let CamInput::Edges { body, edges, .. } = input else {
                continue;
            };
            let picked = self.cam_input_placement(input)?;
            for moved in self.cam_nest_moves(sf, input)? {
                let segs =
                    self.cam_edge_segments(*body, edges, &moved.after(&picked), &sf.frame)?;
                // (An edge's pieces one line: a piece of the mesh's edge may
                // run over the end of one.)
                for seg in &segs {
                    let more = points(seg);
                    let joins = out
                        .last()
                        .and_then(|l: &Vec<[f64; 3]>| l.last())
                        .is_some_and(|p| p.iter().zip(&more[0]).all(|(a, b)| (a - b).abs() < 1e-6));
                    match out.last_mut() {
                        Some(line) if joins => line.extend_from_slice(&more[1..]),
                        _ => out.push(more),
                    }
                }
            }
        }
        Ok(out)
    }

    fn cam_deburr_holder(&self, machine: &CamMachine, tool: &Tool) -> Option<DeburrHolder> {
        let model = self.cam_spindle_model(machine, tool.number);
        let mut cylinders = Vec::new();
        for part in &model.parts {
            let PartShape::Revolved { sections } = &part.shape else {
                continue;
            };
            for s in sections {
                // A taper in four steps, each as wide as its widest.
                let steps = if (s.r1 - s.r0).abs() < 1e-6 { 1 } else { 4 };
                for k in 0..steps {
                    let at = |j: i32| f64::from(j) / f64::from(steps);
                    let r = |t: f64| s.r0 + (s.r1 - s.r0) * t;
                    cylinders.push([
                        r(at(k)).max(r(at(k + 1))) + part.margin,
                        tool.length + s.z0 + (s.z1 - s.z0) * at(k),
                    ]);
                }
            }
        }
        cylinders.retain(|c| c.iter().all(|v| v.is_finite()) && c[0] > 0.0);
        (!cylinders.is_empty()).then_some(DeburrHolder { cylinders })
    }

    fn cam_deburr_others(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<TriMesh>, String> {
        let mut picked: Vec<(BodyUid, Transform)> = Vec::new();
        for input in &op.inputs {
            if let CamInput::Body { body, .. } = input {
                let placed = self.cam_input_placement(input)?;
                for moved in self.cam_nest_moves(sf, input)? {
                    picked.push((*body, moved.after(&placed)));
                }
            }
        }
        if picked.is_empty() {
            return Ok(None);
        }
        let numbers = |t: &Transform| -> Vec<f64> {
            let linear = t.linear.iter().flatten();
            linear.chain(&t.translation).copied().collect()
        };
        let same = |a: &Transform, b: &Transform| {
            let (a, b) = (numbers(a), numbers(b));
            a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
        };
        let mut others = self.cam_setup_bodies(setup)?;
        others.retain(|(uid, at)| !picked.iter().any(|(p, on)| p == uid && same(at, on)));
        if others.is_empty() {
            return Ok(None);
        }
        let mesh = self.cam_work_mesh(&others, sf, super::CAM_SURFACE_DEVIATION)?;
        Ok((!mesh.triangles.is_empty()).then_some(mesh))
    }

    fn cam_deburr_stock(&self, on: &DeburrSetup, op: &CamOperation) -> Option<HeightMap> {
        let copied = on.setup.copied_with(op.id);
        let only = copied.map(|p| p.operations.as_slice());
        let program = self
            .cam_program_before(on.setup, on.sf, on.machine, op, only, on.done)
            .ok()?;
        let stock = self
            .cam_stock_map(on.setup, on.sf, STOCK_STEP, STOCK_NODES)
            .ok()?;
        Some(simulate(&program, stock, None, |_, _| {}).stock)
    }

    fn cam_deburr_fixtures(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<TriMesh>, String> {
        if setup.fixtures.is_empty() {
            return Ok(None);
        }
        let mut all = TriMesh::default();
        for f in self.cam_fixture_meshes(setup, sf)? {
            let base = all.vertices.len() as u32;
            all.vertices.extend(f.mesh.vertices);
            all.triangles
                .extend(f.mesh.triangles.iter().map(|t| t.map(|i| i + base)));
        }
        let seen_from: Vec<CopyPlace> = self
            .cam_own_places(setup, sf, op)?
            .iter()
            .map(CopyPlace::back)
            .collect();
        let all = super::patterns::placed_mesh(&all, &seen_from);
        Ok((!all.triangles.is_empty()).then_some(all))
    }

    fn cam_deburr(
        &self,
        on: &DeburrSetup,
        op: &CamOperation,
        tool: &Tool,
        heights: &Value,
        cutting: &Value,
        bottom: Option<f64>,
    ) -> Result<(Toolpath, Vec<String>), String> {
        let OperationKind::Deburr {
            edges,
            passes,
            only,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Deburr.".to_owned());
        };
        let values = self.cam_deburr_values(op, tool)?;
        let lines = self.cam_deburr_lines(op, on.sf)?;
        let mut value = json!({
            "width": values.width, "tip_offset": values.tip_offset,
            "min_angle": values.min_angle, "passes": passes.unwrap_or(1),
            "direction": op.direction, "heights": heights, "cutting": cutting,
            "no_holes": values.no_holes, "only": only,
            "bottom": bottom, "lead": LEAD, "clearance": values.clearance,
            "holder": self.cam_deburr_holder(on.machine, tool),
        });
        // (Picks of whole bodies only are every edge of theirs.)
        if !lines.is_empty() {
            let field = match edges {
                DeburrEdges::Picked => "picked",
                DeburrEdges::AllBut => "left_out",
            };
            value[field] = json!(lines);
        }
        let engine_op: DeburrOp = super::read(value, &Map::new())?;
        let bodies = self.cam_surface_mesh(on.setup, on.sf, op)?;
        let others = self.cam_deburr_others(on.setup, on.sf, op)?;
        let fixtures = self.cam_deburr_fixtures(on.setup, on.sf, op)?;
        // From below the stock counts too: before anything is cut, and as
        // the earlier operations leave it.
        let below = tool.undercut().is_some();
        let stock = if below {
            Some(self.cam_deburr_uncut(on.setup, on.sf)?)
        } else {
            None
        };
        let part = DeburrPart {
            bodies: &bodies,
            others: others.as_ref(),
            fixtures: fixtures.as_ref(),
            stock: stock.as_ref(),
        };
        let mut found = crate::cam::engine::ops::deburr(&engine_op, tool, part)
            .map_err(|e| super::placed_refusal(e, Some(&on.sf.frame)))?;
        let mut notes = Vec::new();
        if let Some(stock) = &stock {
            let whole: Vec<&TriMesh> = std::iter::once(&bodies).chain(&others).collect();
            notes = self.cam_deburr_open(on, op, tool, &whole, stock, &mut found)?;
        }
        let angle = match tool.shape {
            ToolShape::VBit { angle, .. } => Some((angle * 10.0).round() / 10.0),
            _ => None,
        };
        notes.extend(told(&found.left, Told { angle, below }));
        let (path, mut told) = (found.path.clone(), notes);
        if path.moves.is_empty() {
            return Err(match told.first() {
                Some(why) => format!("Deburr breaks no edge. {why}"),
                None if below => {
                    "Deburr found no sharp edge under the part that the tool reaches from below: pick others, or make the Minimum Edge Angle smaller."
                        .to_owned()
                }
                None if *only == Some(DeburrOnly::Holes) => {
                    "Deburr found no rim of a round hole on top of the part: choose All Sharp Edges, or make the Minimum Edge Angle smaller."
                        .to_owned()
                }
                None => "Deburr found no sharp edge on top of the part: pick others, or make the Minimum Edge Angle smaller."
                    .to_owned(),
            });
        }
        if below {
            told.splice(0..0, self.cam_deburr_under(on, tool, &bodies, &found));
            return Ok((path, told));
        }
        // Stock no operation has cut yet over the edges: a thin break's feed
        // is too fast in it.
        if let Some(stock) = self.cam_deburr_stock(on, op)
            && let Ok(length) = deburr_uncovered(&engine_op, tool, part, &stock, &path)
            && length > UNCOVERED
        {
            told.insert(
                0,
                format!(
                    "Stock that no operation of this setup has cut before it stands over {} of its path, higher than the break is deep: the tool goes into it at the full feed. Clear the faces beside the edges first, or choose the part as it is now as the setup's stock.",
                    mm(length)
                ),
            );
        }
        Ok((path, told))
    }

    fn cam_deburr_bodies(&self, setup: &CamSetup) -> Result<Vec<(BodyUid, Transform)>, String> {
        let bodies = self.cam_setup_bodies(setup)?;
        match setup.stock.body() {
            Some(stock) if bodies.is_empty() => Ok(vec![self.cam_body_placed(&stock)?]),
            _ => Ok(bodies),
        }
    }

    fn cam_part_bodies(
        &self,
        setup: &CamSetup,
        ids: &[u32],
    ) -> Result<Vec<(BodyUid, Transform)>, String> {
        let deburr = |id: &u32| {
            let op = setup.operations.iter().find(|o| o.id == *id);
            op.is_some_and(|o| matches!(o.kind, OperationKind::Deburr { .. }))
        };
        if !ids.is_empty() && ids.iter().all(deburr) {
            self.cam_deburr_bodies(setup)
        } else {
            self.cam_setup_bodies(setup)
        }
    }

    fn cam_deburr_meant(&self, op: &CamOperation, tool: &Tool) -> Vec<Meant> {
        // (From below nothing is seen cut from above.)
        let values = self.cam_deburr_values(op, tool);
        let (Ok(values), None) = (values, tool.undercut()) else {
            return Vec::new();
        };
        let depth = match tool.shape {
            ToolShape::VBit { angle, .. } => values.width / (angle / 2.0).to_radians().tan(),
            _ => 2.0 * values.width,
        };
        vec![Meant {
            depth,
            top: f64::INFINITY,
        }]
    }

    fn cam_deburr_auto(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        values: &mut Map<String, Value>,
    ) {
        let OperationKind::Deburr {
            width,
            tip_offset,
            min_angle,
            clearance,
            ..
        } = &op.kind
        else {
            return;
        };
        let engine_tool = if tool.cuts_from_below() {
            tool.engine_undercut()
        } else {
            tool.engine()
        };
        let Ok(engine_tool) = engine_tool else {
            return;
        };
        let Ok(found) = self.cam_deburr_values(op, &engine_tool) else {
            return;
        };
        let ball = is_ball(&engine_tool);
        let tip = if ball {
            "ball"
        } else if found.tip_offset > 0.0 {
            "sharp_tip"
        } else {
            "flat_tip"
        };
        let tip_offset = if ball { &None } else { tip_offset };
        for (name, value, given, default) in [
            ("deburr_width", found.width, width, "default"),
            ("deburr_tip_offset", found.tip_offset, tip_offset, tip),
            ("deburr_min_angle", found.min_angle, min_angle, "default"),
            ("deburr_clearance", found.clearance, clearance, "default"),
        ] {
            let source = if given.is_some() { "set" } else { default };
            values.insert(name.into(), json!({"value": value, "source": source}));
        }
    }

    fn cam_deburr_fingerprint(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        f: &mut Fingerprint,
        version: &dyn Fn(BodyUid) -> Option<u128>,
    ) {
        if !matches!(op.kind, OperationKind::Deburr { .. }) {
            return;
        }
        self.cam_fixtures_fingerprint(setup, f, version);
        // The stock over its edges is looked at.
        if let Some(stock) = setup.stock.body() {
            f.option(version(stock.body), |f, v| {
                f.u128(v);
            });
        }
        let tool = machine.and_then(|m| m.tools.get(op.tool));
        if tool.is_some_and(|t| t.cuts_from_below()) {
            self.cam_deburr_stock_fingerprint(setup, f);
        }
        if let Some(machine) = machine {
            for part in &self.cam_spindle_model(machine, op.tool).parts {
                f.str(&serde_json::to_string(&part.shape).unwrap_or_default());
                f.f64(part.margin);
            }
        }
    }
}
