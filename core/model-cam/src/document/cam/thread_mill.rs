// SPDX-License-Identifier: MIT
//! Thread Milling in the document (docs/cam.md, "Thread Milling"): the
//! thread, from the picks' own (the design's, `model_threads.rs`), from the
//! thread table, or of a diameter and pitch typed; where it goes on each hole or
//! boss; and how deep, in how many passes.
//!
//! The crest it starts from and its depth are Turn Threading's
//! ([`crate::cam::threading`]): the same form, the same correction for a
//! partial-profile cutter's tip radius, so that a thread milled and one
//! turned come out alike.
//!
//! A thread mill cuts nothing but the thread: inside, the hole must be
//! drilled to the thread's bottom by the operations before it; outside,
//! the room round the boss must be cut free. Both are looked up in the
//! stock as those operations leave it, unless Already Drilled says so.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::bore::{Circle, Picked, at_hole};
use super::holes::{FoundHole, FoundThread, HoleBottom, SAME, same_axis};
use super::{Computed, Document, SetupFrame, placed_refusal};
use crate::cam::engine::cutting_data::WorkMaterial;
use crate::cam::engine::ops::{ThreadMillOp, ThreadPlace, ThreadSchedule, thread_mill};
use crate::cam::engine::{Program, ProgramOp};
use crate::cam::threading::{Form, ThreadCut, auto_depth, effective_tip};
use crate::cam::{
    CamInput, CamMachine, CamOperation, CamSetup, CamTool, CamValue, OperationKind, ToolKind,
    TurnSide, ValueKind,
};
use crate::features::geom_ref::GeomRef;
use crate::features::thread_table::{self, ThreadData};
use crate::kernel::Kernel;

const NO_PLACES: &str =
    "The thread milling has no holes: pick holes' walls, round edges, sketch circles or bosses.";
const NO_THREAD: &str =
    "A picked hole has no thread of its own: choose the Thread, or type its Diameter and Pitch.";
const NO_BOSS_THREAD: &str =
    "A picked boss has no thread of its own: choose the Thread, or type its Diameter and Pitch.";
const NO_COPY_THREAD: &str = "A picked hole is a copy at another size, which no size of its thread's series suits: choose the Thread, or type its Diameter and Pitch.";
const BOTH: &str = "Diameter and Pitch go together: give both, or neither.";
const MIXED: &str = "The picks have holes and bosses: thread them in two operations.";
const TAPERED: &str =
    "Thread Milling cuts straight threads: a taper pipe thread is not milled yet.";
const NO_BOTTOM: &str =
    "The pick does not tell how deep the thread goes: set Bottom for this selection.";
const NARROWER: &str = "A narrower step is over the thread: the thread mill would cut into it.";
const NOT_SQUARE: &str = "A picked boss does not stand along the tool.";

/// A mill's angle this close to the thread's (degrees) is the thread's.
const ANGLE_TOLERANCE: f64 = 0.5;
/// The rows of a mill's teeth this close to the thread's pitch (mm) fit it.
const PITCH_TOLERANCE: f64 = 0.005;
/// A hole this much (of the pitch) off the thread's own is told of.
const HOLE_OFF: f64 = 0.35;
/// How deep, of the mill's diameter, a pass goes in by default: by the
/// stock's material.
const STEEL_SHARE: f64 = 0.04;
/// A hole this much wider than the mill (mm), or less, is told of: it goes
/// down with next to no room.
const TIGHT_FIT: f64 = 0.2;

/// A thread to mill, whatever told it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThreadSpec {
    pub(super) name: String,
    form: Option<Form>,
    /// The diameter it starts from: the minor inside, the major outside.
    pub(super) crest: f64,
    pub(super) major: f64,
    pub(super) pitch: f64,
    starts: u32,
    left_hand: bool,
}

/// Where its values come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Told {
    Model,
    Standard,
    Typed,
}

/// The holes or bosses of a Thread Milling, all of one thread.
pub(crate) struct ThreadPlaces {
    pub(super) inside: bool,
    pub(super) thread: ThreadSpec,
    told: Told,
    pub(super) places: Vec<Placed>,
}

/// One of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub(super) place: ThreadPlace,
    /// The highest Z of the hole or boss, for how deep the tool reaches.
    mouth: f64,
    /// As drawn.
    diameter: f64,
}

/// How far up from its end a thread mill's teeth and neck go; the shank is
/// above them.
fn reach(tool: &CamTool) -> f64 {
    tool.flute_length.max(0.0) + tool.neck.map_or(0.0, |n| n.length)
}

/// The places on the circle of `full` round `center` where a tool of the
/// radius `r` is looked at: so near each other that what stands between two
/// of them is within one.
fn places_round(center: [f64; 2], full: f64, r: f64) -> impl Iterator<Item = [f64; 2]> {
    let round = std::f64::consts::TAU * full;
    let n = (round / (0.5 * r)).ceil().clamp(8.0, 360.0) as u32;
    (0..n).map(move |i| {
        let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        [center[0] + full * a.cos(), center[1] + full * a.sin()]
    })
}

/// A Thread Milling worked out.
pub(crate) struct ThreadMade {
    pub(super) path: crate::cam::engine::toolpath::Toolpath,
    /// What goes round, as the simulation has it.
    pub(super) tool: crate::cam::engine::Tool,
    /// The spindle turns counter-clockwise.
    pub(super) left_cut: bool,
}

/// How deep and in how many passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ThreadDepth {
    pub(super) depth: f64,
    typed: bool,
    pub(super) passes: u32,
    passes_typed: bool,
    /// The mill's angle is not the thread's.
    wrong_angle: Option<f64>,
}

/// The thread of `data` on the wanted side, from Turn Threading's numbers.
fn spec_of(data: &ThreadData, inside: bool, left_hand: bool) -> Result<ThreadSpec, String> {
    if data.taper.is_some() {
        return Err(TAPERED.to_owned());
    }
    // (Turn Threading cuts one start; a mill cuts each on its own helix. A
    // size of its own has the profile of the standard it is based on.)
    let single = ThreadData {
        standard: data.family,
        starts: 1,
        ..data.clone()
    };
    let cut = ThreadCut::of(&single, inside, None)?;
    Ok(ThreadSpec {
        name: data.designation.clone(),
        form: Some(cut.form),
        crest: cut.diameter,
        major: data.major,
        pitch: cut.pitch,
        starts: data.starts.max(1),
        left_hand,
    })
}

fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_owned()
}

/// How deep a pass goes in by default, of the mill's diameter.
pub(super) fn pass_share(material: Option<WorkMaterial>) -> f64 {
    match material {
        None
        | Some(WorkMaterial::Steel1040 | WorkMaterial::Steel4140 | WorkMaterial::CastIronGray) => {
            STEEL_SHARE
        }
        Some(
            WorkMaterial::Stainless304 | WorkMaterial::Stainless316 | WorkMaterial::Titanium6Al4V,
        ) => 0.035,
        Some(_) => 0.08,
    }
}

/// A thread mill is the same tool in all the operations of `program`: its
/// core ([`CamTool::engine_thread_mill`]) as thin as its deepest thread
/// makes it, so that one cutter mills threads of several sizes. The
/// program lists it with its own diameter.
pub(super) fn same_thread_mills(program: &mut Program, machine: &CamMachine) {
    for tool in &machine.tools.tools {
        if !matches!(tool.shape, ToolKind::ThreadMill { .. }) {
            continue;
        }
        let cuts = |op: &&mut ProgramOp| op.tool.number == tool.number;
        let core = program
            .operations
            .iter_mut()
            .filter(cuts)
            .map(|op| op.tool.diameter)
            .reduce(f64::min);
        let Some(core) = core else { continue };
        for op in program.operations.iter_mut().filter(cuts) {
            op.tool.diameter = core;
        }
        program.own_diameters.push((tool.number, tool.diameter));
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamThreadMillOps<K: Kernel> {
    /// The thread the operation gives itself: chosen from the table or
    /// typed; none, the picks' own.
    fn cam_given_thread(
        &self,
        op: &CamOperation,
        inside: bool,
    ) -> Result<Option<(ThreadSpec, Told)>, String>;

    /// A picked boss: its axis, radius and two ends, when the input is one.
    fn cam_boss(&self, sf: &SetupFrame, input: &CamInput) -> Result<Option<Circle>, String>;

    /// The holes or bosses `op` threads, each with its ends, and their
    /// thread (the module's text). `top` is the operation's.
    fn cam_thread_places(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        top: f64,
    ) -> Result<ThreadPlaces, String>;

    /// The design's own thread, in a hole (`inside`) or on a boss, as the
    /// lathe's numbers have it.
    fn cam_own_thread(
        &self,
        own: &FoundThread,
        inside: bool,
        left_hand: Option<bool>,
    ) -> Result<ThreadSpec, String>;

    /// The two ends of the thread on a hole or a boss.
    #[allow(clippy::type_complexity)]
    fn cam_thread_place(
        &self,
        sf: &SetupFrame,
        c: &Circle,
        step: Option<(&FoundHole, usize)>,
        own: Option<&FoundThread>,
        spec: &ThreadSpec,
        arg_1: (f64, Option<f64>, Option<f64>, Option<f64>),
    ) -> Result<Placed, String>;

    /// How deep the thread is cut with `tool`, as Turn Threading works it
    /// out, and in how many passes (by the stock's material when none is
    /// typed).
    fn cam_thread_depth(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        tool: &CamTool,
        inside: bool,
        thread: &ThreadSpec,
    ) -> Result<ThreadDepth, String>;

    /// The toolpath, after its checks; what to tell goes to `notes`.
    #[allow(clippy::too_many_arguments)]
    fn cam_thread_mill_path(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        top: f64,
        arg_1: (&Value, &Value),
        done: &[Computed],
        notes: &mut Vec<String>,
    ) -> Result<ThreadMade, String>;

    /// Refuses a thread the tool does not reach: deeper than it sticks out
    /// of its holder, or than its teeth and neck when the shank above them
    /// is as wide as the hole (`narrow` across) and would hit its mouth, or
    /// wider than the cutter and would cut into the thread.
    fn cam_thread_reach(
        sf: &SetupFrame,
        tool: &CamTool,
        p: &Placed,
        narrow: f64,
    ) -> Result<(), String>;

    /// Whether the tool finds the room it needs cut by the operations
    /// before: the drilled hole inside; outside where it comes down and
    /// round the boss.
    #[allow(clippy::too_many_arguments)]
    fn cam_thread_room(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        cutter: &crate::cam::engine::Tool,
        mill: &ThreadMillOp,
        done: &[Computed],
    ) -> Result<(), String>;

    /// What is worth telling, none of it a refusal.
    fn cam_thread_notes(
        &self,
        tool: &CamTool,
        inside: bool,
        thread: &ThreadSpec,
        places: &[Placed],
        depth: &ThreadDepth,
        notes: &mut Vec<String>,
    );

    /// A Thread Milling's thread (`thread_name`, `thread_crest`,
    /// `thread_pitch`), its depth (`thread_depth`) and passes
    /// (`thread_passes`): set, or where they come from.
    fn cam_thread_auto(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: Option<&CamTool>,
        top: f64,
        values: &mut Map<String, Value>,
    );
}

impl<K: Kernel> CamThreadMillOps<K> for Document<K> {
    fn cam_given_thread(
        &self,
        op: &CamOperation,
        inside: bool,
    ) -> Result<Option<(ThreadSpec, Told)>, String> {
        let OperationKind::ThreadMill {
            thread,
            diameter,
            pitch,
            starts,
            left_hand,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Thread Milling.".to_owned());
        };
        let left = left_hand.unwrap_or(false);
        if let Some(t) = thread {
            let data = thread_table::lookup(t.standard, &t.designation)
                .map_err(|_| "The thread's size is not in the thread table.".to_owned())?;
            return Ok(Some((spec_of(&data, inside, left)?, Told::Standard)));
        }
        let length = |v: &Option<CamValue>| self.cam_value(v, ValueKind::Length);
        match (length(diameter)?, length(pitch)?) {
            (None, None) => Ok(None),
            (Some(major), Some(pitch)) => {
                let data = ThreadData::custom(major, pitch)?;
                let mut spec = spec_of(&data, inside, left)?;
                // Of no standard: Turn Threading's rule from the pitch.
                spec.form = None;
                spec.starts = starts.unwrap_or(1).max(1);
                spec.name = format!("{} x {}", mm(major), mm(pitch));
                Ok(Some((spec, Told::Typed)))
            }
            _ => Err(BOTH.to_owned()),
        }
    }

    fn cam_boss(&self, sf: &SetupFrame, input: &CamInput) -> Result<Option<Circle>, String> {
        let CamInput::Point {
            at: GeomRef::Face { body, face },
            ..
        } = input
        else {
            return Ok(None);
        };
        // (A groove of a modelled thread is its shaft, mitcad#7221.)
        let Some(wall) = self
            .cam_grooved_wall(*body, face)
            .or_else(|| {
                let shape = self.body_shape(*body)?;
                self.kernel().face_cylinder(shape, face).ok()
            })
            .filter(|c| !c.internal && c.radius > 0.0 && c.length > 0.0)
        else {
            return Ok(None);
        };
        let placement = self.cam_input_placement(input)?;
        let work = |along: f64| {
            let p = std::array::from_fn(|i| wall.axis.origin[i] + wall.axis.direction[i] * along);
            sf.frame.to_work(placement.apply_point(p))
        };
        let (a, b) = (work(0.0), work(wall.length));
        if ((a[2] - b[2]) / wall.length).abs() < super::bore::ALONG_Z {
            return Err(NOT_SQUARE.to_owned());
        }
        Ok(Some(Circle {
            center: [a[0], a[1]],
            radius: wall.radius,
            picked: Picked::Wall {
                top: a[2].max(b[2]),
                bottom: a[2].min(b[2]),
            },
        }))
    }

    fn cam_thread_places(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        top: f64,
    ) -> Result<ThreadPlaces, String> {
        let OperationKind::ThreadMill {
            side,
            left_hand,
            break_through,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Thread Milling.".to_owned());
        };
        let found = self.cam_holes(setup, sf)?;
        let mut circles: Vec<Circle> = Vec::new();
        let (mut holes, mut bosses) = (false, false);
        for input in &op.inputs {
            let picked = match self.cam_boss(sf, input)? {
                Some(boss) => {
                    bosses = true;
                    vec![boss]
                }
                None => {
                    let picked = self.cam_bore_circles(sf, op, input, &found)?;
                    holes |= picked
                        .iter()
                        .any(|c| matches!(c.picked, Picked::Wall { .. }));
                    picked
                }
            };
            for c in picked {
                // The two halves of a split wall, a wall and its edge.
                match circles
                    .iter_mut()
                    .find(|o| same_axis(o.center, c.center) && (o.radius - c.radius).abs() < SAME)
                {
                    Some(old) => {
                        if !matches!(old.picked, Picked::Wall { .. }) {
                            *old = c;
                        }
                    }
                    None => circles.push(c),
                }
            }
        }
        if circles.is_empty() {
            return Err(NO_PLACES.to_owned());
        }
        if holes && bosses {
            return Err(MIXED.to_owned());
        }
        let inside = match side {
            Some(TurnSide::Inside) if bosses => {
                return Err("The pick is a boss: set Side to Outside or Auto.".to_owned());
            }
            Some(TurnSide::Outside) if holes => {
                return Err("The pick is a hole: set Side to Inside or Auto.".to_owned());
            }
            Some(side) => *side == TurnSide::Inside,
            None => !bosses,
        };
        let given = self.cam_given_thread(op, inside)?;
        let set_top = self.cam_value(&op.depths.top, ValueKind::Length)?;
        let set_bottom = self.cam_value(&op.depths.bottom, ValueKind::Length)?;
        let beyond = self.cam_value(break_through, ValueKind::Length)?;
        if beyond.is_some_and(|b| !(b.is_finite() && b >= 0.0)) {
            return Err("The Break-Through Depth must be zero or more.".to_owned());
        }
        let mut thread = given.clone();
        let mut places = Vec::new();
        for c in &circles {
            let refuse = |z: f64, words: &str| Err(at_hole(sf, c.center, z, words));
            let step = found.iter().filter(|h| h.hole == inside).find_map(|h| {
                let (low, high) = match c.picked {
                    Picked::Wall { top, bottom } => (bottom, top),
                    Picked::Edge { z } => (z, z),
                    Picked::Sketch => return None,
                };
                let k = h.steps.iter().position(|s| {
                    (s.diameter - 2.0 * c.radius).abs() < SAME
                        && s.bottom <= high + SAME
                        && s.top >= low - SAME
                })?;
                same_axis(h.center, c.center).then_some((h, k))
            });
            let own = step.and_then(|(h, k)| h.step_threads[k].as_ref());
            if given.is_none() {
                let own = match own {
                    Some(own) => self.cam_own_thread(own, inside, *left_hand)?,
                    None => {
                        let resized = step.is_some_and(|(h, _)| h.thread_problem.is_some());
                        let words = match (inside, resized) {
                            (_, true) => NO_COPY_THREAD,
                            (true, _) => NO_THREAD,
                            (false, _) => NO_BOSS_THREAD,
                        };
                        return refuse(top, words);
                    }
                };
                match &thread {
                    None => thread = Some((own, Told::Model)),
                    Some((first, _)) if *first != own => {
                        return Err(if inside {
                            format!(
                                "The picked holes have different threads ({} and {}): mill each thread in an operation of its own.",
                                first.name, own.name
                            )
                        } else {
                            format!(
                                "The picked bosses have different threads ({} and {}): mill each thread in an operation of its own.",
                                first.name, own.name
                            )
                        });
                    }
                    Some(_) => {}
                }
            }
            let Some((spec, _)) = &thread else {
                return refuse(top, NO_THREAD);
            };
            places.push(self.cam_thread_place(
                sf,
                c,
                step,
                own.filter(|_| given.is_none()),
                spec,
                (top, set_top, set_bottom, beyond),
            )?);
        }
        let Some((thread, told)) = thread else {
            return Err(NO_THREAD.to_owned());
        };
        Ok(ThreadPlaces {
            inside,
            thread,
            told,
            places,
        })
    }

    fn cam_own_thread(
        &self,
        own: &FoundThread,
        inside: bool,
        left_hand: Option<bool>,
    ) -> Result<ThreadSpec, String> {
        if own.tapers {
            return Err(TAPERED.to_owned());
        }
        let mut spec = spec_of(&own.data, inside, left_hand.unwrap_or(!own.right_handed))?;
        spec.name.clone_from(&own.designation);
        Ok(spec)
    }

    #[allow(clippy::type_complexity)]
    fn cam_thread_place(
        &self,
        sf: &SetupFrame,
        c: &Circle,
        step: Option<(&FoundHole, usize)>,
        own: Option<&FoundThread>,
        spec: &ThreadSpec,
        (op_top, set_top, set_bottom, beyond): (f64, Option<f64>, Option<f64>, Option<f64>),
    ) -> Result<Placed, String> {
        let refuse = |z: f64, words: &str| Err(at_hole(sf, c.center, z, words));
        let (mut top, mut bottom, mut mouth) = match (step, c.picked) {
            (Some((h, k)), _) => (h.steps[k].top, Some(h.steps[k].bottom), h.top),
            (None, Picked::Wall { top, bottom }) => (top, Some(bottom), top),
            (None, Picked::Edge { z }) => (z, None, z),
            (None, Picked::Sketch) => (op_top, None, op_top),
        };
        if let Some((h, k)) = step {
            // The teeth stand out over the crest by the thread's depth.
            let wide = spec.major.max(spec.crest);
            if h.hole && h.steps[..k].iter().any(|s| s.diameter < wide - SAME) {
                return refuse(h.top, NARROWER);
            }
            // From where to where the design has the thread.
            if let Some(from) = own.and_then(|t| t.from) {
                top = h.top - from;
            }
            let whole = h.steps[k].bottom;
            let end = own
                .and_then(|t| t.depth)
                .map_or(whole, |d| (h.top - d).max(whole));
            let through = h.hole
                && end - whole < SAME
                && k + 1 == h.steps.len()
                && h.end == Some(HoleBottom::Through);
            // Past the exit of a through hole, so that its last thread is
            // whole.
            bottom = Some(if through {
                end - beyond.unwrap_or(spec.pitch)
            } else {
                end
            });
        }
        if let Some(z) = set_top {
            top = z;
            mouth = mouth.max(z);
        }
        let Some(bottom) = set_bottom.or(bottom) else {
            return refuse(top, NO_BOTTOM);
        };
        if bottom >= top - 1e-9 {
            return refuse(top, "The thread's Bottom must be below its Top.");
        }
        Ok(Placed {
            place: ThreadPlace {
                center: c.center,
                top,
                bottom,
            },
            mouth,
            diameter: 2.0 * c.radius,
        })
    }

    fn cam_thread_depth(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        tool: &CamTool,
        inside: bool,
        thread: &ThreadSpec,
    ) -> Result<ThreadDepth, String> {
        let OperationKind::ThreadMill {
            depth,
            tip_radius,
            passes,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Thread Milling.".to_owned());
        };
        let ToolKind::ThreadMill {
            angle,
            pitch,
            tip_radius: tool_tip,
            ..
        } = &tool.shape
        else {
            return Err(
                "Thread Milling cuts with a thread mill: choose one as the tool.".to_owned(),
            );
        };
        if let Some(rows) = pitch
            && (rows - thread.pitch).abs() > PITCH_TOLERANCE
        {
            return Err(format!(
                "Tool {}'s teeth are {} mm apart, the thread's pitch is {} mm: choose a thread mill of that pitch, or one with a single row of teeth.",
                tool.number,
                mm(*rows),
                mm(thread.pitch)
            ));
        }
        let op_tip = match self.cam_value(tip_radius, ValueKind::Length)? {
            Some(r) if !(r.is_finite() && r >= 0.0) => {
                return Err("The Insert Tip Radius must be zero or more.".to_owned());
            }
            r => r,
        };
        let tip = effective_tip(op_tip, *tool_tip, thread.form.is_some(), true);
        let typed = self.cam_value(depth, ValueKind::Length)?;
        let asked = thread.form.map_or(60.0, Form::angle);
        let wrong_angle = ((angle - asked).abs() > ANGLE_TOLERANCE
            // A 55-degree cutter without a standard: a Whitworth thread
            // typed, which the depth's rule knows.
            && !(thread.form.is_none()
                && tip.is_some()
                && (angle - Form::Whitworth.angle()).abs() <= ANGLE_TOLERANCE))
            .then_some(asked);
        let depth = match typed {
            Some(d) if d.is_finite() && d > 0.0 => d,
            Some(_) => return Err("The Thread Depth must be more than zero.".to_owned()),
            None => match auto_depth(thread.form, thread.pitch, inside, *angle, tip) {
                Ok(d) => d,
                // Not known for this cutter: the full profile's, told.
                Err(_) => auto_depth(thread.form, thread.pitch, inside, *angle, None)?,
            },
        };
        let share = pass_share(self.stock_cut(setup).group) * tool.diameter;
        let auto = (depth / share - 1e-6).ceil().clamp(1.0, 50.0) as u32;
        Ok(ThreadDepth {
            depth,
            typed: typed.is_some(),
            passes: passes.unwrap_or(auto),
            passes_typed: passes.is_some(),
            wrong_angle,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn cam_thread_mill_path(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        top: f64,
        (heights, cutting): (&Value, &Value),
        done: &[Computed],
        notes: &mut Vec<String>,
    ) -> Result<ThreadMade, String> {
        let OperationKind::ThreadMill {
            constant_area,
            spring_passes,
            already_drilled,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a Thread Milling.".to_owned());
        };
        if machine.machine.lathe.is_some() {
            return Err("A Thread Milling is cut on a mill.".to_owned());
        }
        let ThreadPlaces {
            inside,
            thread,
            places,
            ..
        } = self.cam_thread_places(setup, sf, op, top)?;
        let depth = self.cam_thread_depth(setup, op, tool, inside, &thread)?;
        let ToolKind::ThreadMill {
            pitch: rows,
            left_hand: left_cut,
            ..
        } = &tool.shape
        else {
            return Err(
                "Thread Milling cuts with a thread mill: choose one as the tool.".to_owned(),
            );
        };
        let engine_tool = tool.engine_thread_mill(depth.depth)?;
        let mill = ThreadMillOp {
            places: places.iter().map(|p| p.place).collect(),
            inside,
            crest: thread.crest,
            depth: depth.depth,
            pitch: thread.pitch,
            starts: thread.starts,
            left_hand: thread.left_hand,
            passes: depth.passes,
            schedule: if *constant_area {
                ThreadSchedule::ConstantArea
            } else {
                ThreadSchedule::Equal
            },
            spring_passes: *spring_passes,
            allowance: self
                .cam_value(&op.stock_to_leave, ValueKind::Length)?
                .unwrap_or(0.0),
            heights: serde_json::from_value(heights.clone())
                .map_err(|_| "The operation's heights cannot be read.".to_owned())?,
            cutting: serde_json::from_value(cutting.clone())
                .map_err(|_| "The operation's speeds cannot be read.".to_owned())?,
            direction: op.direction,
            teeth: rows.map(|_| tool.flute_length),
            left_cut: *left_cut,
        };
        for p in &places {
            let narrow = if inside {
                thread.crest.min(p.diameter)
            } else {
                f64::INFINITY
            };
            if tool.diameter >= narrow - 1e-9 {
                return Err(at_hole(
                    sf,
                    p.place.center,
                    p.place.top,
                    &format!(
                        "The Ø{} thread mill does not go into the Ø{} hole: choose a narrower one.",
                        mm(tool.diameter),
                        mm(narrow)
                    ),
                ));
            }
            Self::cam_thread_reach(sf, tool, p, narrow)?;
        }
        let cutter = crate::cam::engine::Tool {
            diameter: tool.diameter,
            ..engine_tool.clone()
        };
        if !already_drilled {
            self.cam_thread_room(setup, sf, machine, op, tool, &cutter, &mill, done)?;
        }
        self.cam_thread_notes(tool, inside, &thread, &places, &depth, notes);
        let path = thread_mill(&mill, &cutter).map_err(|e| placed_refusal(e, Some(&sf.frame)))?;
        Ok(ThreadMade {
            path,
            tool: engine_tool,
            left_cut: *left_cut,
        })
    }

    fn cam_thread_reach(
        sf: &SetupFrame,
        tool: &CamTool,
        p: &Placed,
        narrow: f64,
    ) -> Result<(), String> {
        let refuse = |words: String| Err(at_hole(sf, p.place.center, p.place.top, &words));
        let deep = p.mouth - p.place.bottom;
        if deep > tool.length + 1e-6 {
            return refuse(format!(
                "The thread's bottom is {} mm below its top, but the tool sticks out {} mm: its holder would touch the part.",
                mm(deep),
                mm(tool.length)
            ));
        }
        // From the thread's own top: a counterbore over it may be wide
        // enough for the shank.
        let deep = p.place.top - p.place.bottom;
        let shank = tool.shank_diameter.unwrap_or(tool.diameter);
        if deep <= reach(tool) + 1e-6 {
            return Ok(());
        }
        if shank >= narrow - 1e-9 {
            return refuse(format!(
                "The Ø{} shank does not go into the Ø{} hole, and the thread's bottom is {} mm deep, past the tool's {} mm of teeth and neck: choose a thread mill with a longer neck or a thinner shank.",
                mm(shank),
                mm(narrow),
                mm(deep),
                mm(reach(tool))
            ));
        }
        // It goes round as the cutter does: a wider one cuts in deeper than
        // the thread is.
        if shank > tool.diameter + 1e-6 {
            return refuse(format!(
                "The Ø{} shank is wider than the Ø{} thread mill, and the thread's bottom is {} mm deep, past the tool's {} mm of teeth and neck: the shank would cut into the thread. Choose a thread mill with a longer neck or a thinner shank.",
                mm(shank),
                mm(tool.diameter),
                mm(deep),
                mm(reach(tool))
            ));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn cam_thread_room(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        cutter: &crate::cam::engine::Tool,
        mill: &ThreadMillOp,
        done: &[Computed],
    ) -> Result<(), String> {
        // Below the stock there is nothing to drill.
        let low = |p: &ThreadPlace| p.bottom.max(sf.stock_min[2]);
        if mill.inside {
            let holes: Vec<_> = mill.places.iter().map(|p| (p.center, low(p))).collect();
            // The tap drill, or for a flat form its own hole.
            let major = mill.crest + 2.0 * mill.depth;
            let drill = mill
                .crest
                .min(thread_table::straight_tap_drill(major, mill.pitch));
            return self.cam_check_room(
                setup,
                sf,
                machine,
                op,
                tool.number,
                (drill, tool.diameter),
                &holes,
                done,
                &|z| {
                    let wide = mm(drill);
                    (
                        format!("Drill Ø{wide} below Z{z} mm first, in an earlier operation of this setup, or tick Already Drilled."),
                        format!("Drill Ø{wide} below Z{z} first, in an earlier operation of this setup, or tick Already Drilled."),
                    )
                },
            );
        }
        let full = mill.crest / 2.0 + tool.diameter / 2.0;
        let down = mill.comes_down_at(cutter);
        let mut around = Vec::new();
        for p in &mill.places {
            around.extend(down.map(|d| ([p.center[0] + d, p.center[1]], low(p))));
            around.extend(places_round(p.center, full, tool.diameter / 2.0).map(|at| (at, low(p))));
        }
        self.cam_check_room(
            setup,
            sf,
            machine,
            op,
            tool.number,
            (tool.diameter, 0.0),
            &around,
            done,
            &|z| {
                (
                    format!("Clear the stock round the boss down to Z{z} mm first, in an earlier operation of this setup, or tick Already Drilled."),
                    format!("Clear the stock round the boss down to Z{z} first, in an earlier operation of this setup, or tick Already Drilled."),
                )
            },
        )
    }

    fn cam_thread_notes(
        &self,
        tool: &CamTool,
        inside: bool,
        thread: &ThreadSpec,
        places: &[Placed],
        depth: &ThreadDepth,
        notes: &mut Vec<String>,
    ) {
        if let (Some(asked), ToolKind::ThreadMill { angle, .. }) = (depth.wrong_angle, &tool.shape)
        {
            notes.push(format!(
                "Tool {}'s thread angle is {}°, {} has {}°: the thread's flanks come out wrong.{}",
                tool.number,
                mm(*angle),
                thread.name,
                mm(asked),
                if depth.typed {
                    ""
                } else {
                    " Its depth is a full-profile cutter's: type the Thread Depth to correct it."
                }
            ));
        }
        // The hole (or the boss) as drawn is not the thread's.
        if let Some(p) = places
            .iter()
            .find(|p| (p.diameter - thread.crest).abs() > HOLE_OFF * thread.pitch)
        {
            notes.push(if inside {
                format!(
                    "The picked hole is Ø{} mm, {} wants Ø{} mm: drill it to that before the thread.",
                    mm(p.diameter),
                    thread.name,
                    mm(thread.crest)
                )
            } else {
                format!(
                    "The picked boss is Ø{} mm, {} wants Ø{} mm.",
                    mm(p.diameter),
                    thread.name,
                    mm(thread.crest)
                )
            });
        }
        // Little room for the mill on its way down.
        let narrow = places.iter().map(|p| p.diameter.min(thread.crest));
        let room = narrow.fold(f64::INFINITY, f64::min) - tool.diameter;
        if inside && room <= TIGHT_FIT + 1e-9 {
            notes.push(format!(
                "The thread mill goes into the hole with only {} mm to spare across: a hole drilled a little too small or out of its place would hold it. Check the hole first, or choose a narrower thread mill.",
                mm(room)
            ));
        }
        // The shank over the teeth and the neck, where it is as wide as the
        // hole or, beside a boss, wider than the cutter's core.
        let reach = reach(tool);
        let shank = tool.shank_diameter.unwrap_or(tool.diameter);
        let wide = shank > tool.diameter - 2.0 * depth.depth + 1e-6;
        let deepest = places
            .iter()
            .map(|p| p.mouth - p.place.bottom)
            .fold(0.0, f64::max);
        if wide && deepest > reach + 1e-6 {
            notes.push(format!(
                "The thread's bottom is {} mm below its top, past the tool's {} mm of teeth and neck: its shank can rub on the thread.",
                mm(deepest),
                mm(reach)
            ));
        }
    }

    fn cam_thread_auto(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: Option<&CamTool>,
        top: f64,
        values: &mut Map<String, Value>,
    ) {
        let Ok(found) = self.cam_thread_places(setup, sf, op, top) else {
            return;
        };
        let source = match found.told {
            Told::Model => "model",
            Told::Standard => "table",
            Told::Typed => "set",
        };
        let mut put = |key: &str, value: Value| {
            values.insert(key.to_owned(), value);
        };
        let t = &found.thread;
        put(
            "thread_name",
            json!({"value": t.name, "source": source, "inside": found.inside,
                   "left_hand": t.left_hand}),
        );
        put("thread_crest", json!({"value": t.crest, "source": source}));
        put("thread_pitch", json!({"value": t.pitch, "source": source}));
        put(
            "thread_diameter",
            json!({"value": t.major, "source": source}),
        );
        let bottoms = found.places.iter().map(|p| p.place.bottom);
        let low = bottoms.clone().fold(f64::INFINITY, f64::min);
        let high = bottoms.fold(f64::NEG_INFINITY, f64::max);
        put(
            "bottom",
            if op.depths.bottom.is_some() {
                json!({"value": low, "source": "set"})
            } else if high - low < 1e-6 {
                json!({"value": low, "source": "thread"})
            } else {
                json!({"min": low, "max": high, "source": "picks_by_hole"})
            },
        );
        let Some(tool) = tool else {
            return;
        };
        let Ok(d) = self.cam_thread_depth(setup, op, tool, found.inside, t) else {
            return;
        };
        put(
            "thread_depth",
            json!({"value": d.depth, "source": if d.typed { "set" } else { "thread" }}),
        );
        put(
            "thread_passes",
            json!({"value": d.passes, "each": d.depth / f64::from(d.passes.max(1)),
                   "source": if d.passes_typed { "set" } else { "material" }}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 40 mm boss with a 10 mm mill: eight places were 19 mm apart, wider
    /// than the mill.
    #[test]
    fn what_stands_round_a_boss_is_within_a_place_looked_at() {
        let (full, r) = (25.0, 5.0);
        let places: Vec<[f64; 2]> = places_round([3.0, 4.0], full, r).collect();
        for k in 0..720 {
            let a = f64::from(k).to_radians() / 2.0;
            let p = [3.0 + full * a.cos(), 4.0 + full * a.sin()];
            let near = places
                .iter()
                .map(|q| (q[0] - p[0]).hypot(q[1] - p[1]))
                .fold(f64::INFINITY, f64::min);
            assert!(near < 0.3 * r, "{near} at {a}");
        }
        // Never fewer than before.
        assert_eq!(places_round([0.0; 2], 2.0, 4.0).count(), 8);
    }
}
