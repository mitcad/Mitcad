// SPDX-License-Identifier: MIT
//! Profiles along sketch lines (mitcad#1965; `reference/build.md`, "BUILD: profile
//! assemblies", *Along sketch lines*): `build_place` with `lines` places one
//! member of the chosen part along each straight line picked (lines of one
//! or more sketches, whole sketches, `chain` adding the lines joined to
//! them end to end), each a member along an edge (`edge.rs`) whose edge is
//! the sketch line: it follows the line when the sketch changes. The
//! joints get their conditions as `corners` says (mitcad#2200,
//! `conditions.rs`): an L a shared miter (`mitre`, the default) or a butt
//! (`butt`), a T its stem to the other member's near side, three or more
//! ends at a point the first line's member running through; `none` leaves
//! them square. The conditions are kept with the joints. Arcs, circles and
//! splines are refused in words: members go along straight lines only. The
//! members are one frame (mitcad#5579, `line_frame.rs`): placed in a
//! component of its own, their features one folded timeline group. All of
//! it is one undo step.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::conditions::{
    ConditionsCrateOps, Corners, LineJoint, LineMemberEnds, PlannedMember, line_joints,
    line_member_ends,
};
use crate::edge::{Align, AlongCrateOps, AlongEdge, line_shift, line_turn};
use crate::end_meets::Standing;
use crate::geometry::{V3, dot, norm, scale, sub, unit};
use crate::line_frame::{LinesFrame, LinesFrameDef};
use crate::line_join::{ExistingMember, LineJoinOps, joined};
use crate::place::{Plan, refuse};
use crate::prelude::*;
use crate::{PlaceInput, Placed};
use mitcad_model::features::edge_frame::{
    LINE_ELSEWHERE, LineFrame, SketchLine, line_frame, sketch_line,
};
use mitcad_model::features::{FeatureDef, GeomRef};
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::notice::Notice;
use mitcad_model::notice::said;
use mitcad_model::{Document, ModelError};

/// How near two line ends must be to meet, mm.
pub(crate) const MEET: f64 = 1e-3;

/// Where members along sketch lines go (`build_place`'s `lines`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlongLines {
    /// A path from the BUILD host to the component the sketches are in;
    /// empty for its own.
    #[serde(default)]
    pub occurrence: String,
    /// Sketch lines (`{"sketch", "curve"}`), curves of a sketch
    /// (`{"sketch", "curves"}`) or whole sketches (`{"sketch"}`).
    pub curves: Vec<GeomRef>,
    /// The lines joined end to end to the picked ones, in their sketch,
    /// too: the chain they are in.
    #[serde(default)]
    pub chain: bool,
    /// How each member's section sits on its line; centered when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// The joints' conditions (mitcad#2200): `mitre` (the default) or
    /// `butt` at the L's, the T's to the near side; `none` square. `true`
    /// and `false` read as `mitre` and `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<Corners>,
    /// Joins the members placed earlier along lines of the same sketch, as
    /// `corners` says (mitcad#7751, `line_join.rs`); a whole sketch's and a
    /// chain's lines that have a member already get no other.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub existing: bool,
}

/// A sketch line a member goes along, in the BUILD host's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub sketch: FeatureUid,
    pub curve: EntityUid,
    pub start: V3,
    pub end: V3,
}

impl Line {
    fn edge(&self) -> GeomRef {
        GeomRef::SketchCurves {
            sketch: self.sketch,
            curves: vec![self.curve],
        }
    }

    fn length(&self) -> f64 {
        norm(sub(self.end, self.start))
    }

    /// Whether `p` is on the line between its ends, not at them.
    pub(crate) fn holds_inside(&self, p: V3) -> bool {
        let d = sub(self.end, self.start);
        let length = norm(d);
        let Some(u) = unit(d) else {
            return false;
        };
        let along = dot(sub(p, self.start), u);
        along > MEET
            && along < length - MEET
            && norm(sub(sub(p, self.start), scale(u, along))) <= MEET
    }
}

fn near(a: V3, b: V3) -> bool {
    norm(sub(a, b)) <= MEET
}

/// Refuses sketch lines that are not of the component the path from the
/// BUILD host leads to (mitcad#7778), in the words the edge frame a placing
/// makes would be refused with, so that the preview refuses them too.
pub(crate) fn of_component<K: Kernel>(
    doc: &Document<K>,
    path: &[OccurrenceUid],
    pick: &GeomRef,
) -> Result<(), ModelError> {
    let GeomRef::SketchCurves { sketch, .. } = pick else {
        return Ok(());
    };
    let a = doc.assembly();
    let at = mitcad_model::internal::joints::path_component(a, doc.build_host(), path)
        .map_err(refuse)?;
    match doc.feature(*sketch) {
        Some(entry) if entry.component != at => Err(refuse(said(
            LINE_ELSEWHERE,
            format!(
                "{} is in {}, not in {}",
                entry.name,
                a.name(entry.component),
                a.name(at)
            ),
        ))),
        _ => Ok(()),
    }
}

/// The straight curves of a sketch a whole-sketch pick takes: its curves
/// that are no construction, no reference geometry and no axis.
fn sketch_curves<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
) -> Result<Vec<EntityUid>, ModelError> {
    let entry = doc
        .feature(sketch)
        .ok_or_else(|| refuse("the sketch is gone: pick it again"))?;
    match &entry.def {
        FeatureDef::Sketch(def) => {
            let left_out: BTreeSet<EntityUid> = def
                .entities
                .iter()
                .filter(|e| e.construction || e.reference || e.axis.is_some())
                .map(|e| e.id)
                .collect();
            let output =
                mitcad_model::features::geom_ref::Resolver::sketch(&mut doc.resolver(), sketch)
                    .map_err(refuse)?;
            Ok(output
                .solved
                .curves
                .keys()
                .filter(|c| !left_out.contains(c))
                .copied()
                .collect())
        }
        FeatureDef::SpatialSketch(def) => Ok(def
            .curves
            .iter()
            .filter(|c| !c.construction)
            .map(|c| c.id)
            .collect()),
        _ => Err(refuse(format!(
            "{} is no sketch: pick sketch lines or a sketch",
            entry.name
        ))),
    }
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub(crate) trait LinesCrateOps<K: Kernel> {
    /// The sketch lines `lines` picks, in order, each once; refused in
    /// words when one is not straight. With them how many lines of a whole
    /// sketch or a chain `existing` left out: each has a member already
    /// (mitcad#7751).
    fn plan_lines(&self, lines: &AlongLines) -> Result<(Vec<Line>, usize), ModelError>;

    /// One member's `build_place` input along a line.
    fn line_input(&self, input: &PlaceInput, lines: &AlongLines, line: &Line) -> PlaceInput;

    /// The plans of the members along the lines, their corners square
    /// (for the preview).
    fn preview_lines(&self, input: &PlaceInput) -> Result<Vec<Plan>, ModelError>;

    /// Each member's `build_place` input along the lines `input.lines`
    /// picks, as [`LinesBuild::line_inputs`].
    fn member_inputs(&self, input: &PlaceInput) -> Result<Vec<PlaceInput>, ModelError>;

    /// Places a member along each line and treats the corners
    /// (`build_place` with `lines`), in one undo step.
    fn build_place_lines(&mut self, input: &PlaceInput) -> Result<Placed, ModelError>;

    /// The steps of [`Self::build_place_lines`] along the planned lines
    /// `found`, which takes back what a failure leaves; `plan` with
    /// `existing`: the joints with members placed earlier too (mitcad#7751).
    fn place_lines(
        &mut self,
        input: &PlaceInput,
        lines: &AlongLines,
        found: &[Line],
        plan: Option<&LinePlan>,
    ) -> Result<Placed, ModelError>;
}

impl<K: Kernel> LinesCrateOps<K> for Document<K> {
    fn plan_lines(&self, lines: &AlongLines) -> Result<(Vec<Line>, usize), ModelError> {
        if lines.curves.is_empty() {
            return Err(refuse("pick the sketch lines the members go along"));
        }
        let path = self.path_from_host(&lines.occurrence)?;
        for pick in &lines.curves {
            of_component(self, &path, pick)?;
        }
        let placement = self.path_transform(&path);
        let mut resolver = self.resolver();
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        let mut sketches: Vec<FeatureUid> = Vec::new();
        // The lines that have a member already, whichever way a whole sketch
        // or a chain reaches them.
        let mut taken: BTreeSet<(FeatureUid, EntityUid)> = BTreeSet::new();
        if lines.existing {
            let picked: Vec<FeatureUid> = lines
                .curves
                .iter()
                .filter_map(|pick| match pick {
                    GeomRef::SketchCurves { sketch, .. } => Some(*sketch),
                    _ => None,
                })
                .collect();
            taken.extend(
                self.earlier_members(&picked, &path)
                    .iter()
                    .map(|m| (m.line.sketch, m.line.curve)),
            );
        }
        let mut left_out: BTreeSet<(FeatureUid, EntityUid)> = BTreeSet::new();
        let mut line_of = |sketch: FeatureUid,
                           curve: EntityUid|
         -> Result<Option<Line>, ModelError> {
            match sketch_line(&mut resolver, sketch, curve).map_err(refuse)? {
                SketchLine::Line { start, end, .. } => Ok(Some(Line {
                    sketch,
                    curve,
                    start: placement.apply_point(start),
                    end: placement.apply_point(end),
                })),
                SketchLine::Curved(what) => Err(refuse(format!(
                    "a picked sketch curve is {what}: members go along straight lines only; leave it out"
                ))),
            }
        };
        for pick in &lines.curves {
            let GeomRef::SketchCurves { sketch, curves } = pick else {
                return Err(refuse(
                    "members go along sketch lines: pick lines of a sketch, or a whole sketch",
                ));
            };
            if !sketches.contains(sketch) {
                sketches.push(*sketch);
            }
            let whole = curves.is_empty();
            let curves = if whole {
                sketch_curves(self, *sketch)?
            } else {
                curves.clone()
            };
            for curve in curves {
                if whole && taken.contains(&(*sketch, curve)) {
                    left_out.insert((*sketch, curve));
                    continue;
                }
                if seen.insert((*sketch, curve))
                    && let Some(line) = line_of(*sketch, curve)?
                {
                    found.push(line);
                }
            }
        }
        // The chain: the straight lines of those sketches joined end to
        // end to what is found, over and over.
        if lines.chain {
            let mut others = Vec::new();
            for sketch in &sketches {
                for curve in sketch_curves(self, *sketch)? {
                    if seen.contains(&(*sketch, curve)) {
                        continue;
                    }
                    if let Ok(SketchLine::Line { start, end, .. }) =
                        sketch_line(&mut resolver, *sketch, curve)
                    {
                        others.push(Line {
                            sketch: *sketch,
                            curve,
                            start: placement.apply_point(start),
                            end: placement.apply_point(end),
                        });
                    }
                }
            }
            loop {
                let joined = others.iter().position(|o| {
                    found.iter().any(|f| {
                        f.sketch == o.sketch
                            && [f.start, f.end]
                                .iter()
                                .any(|p| near(*p, o.start) || near(*p, o.end))
                    })
                });
                match joined {
                    Some(i) => found.push(others.remove(i)),
                    None => break,
                }
            }
            // The chain runs on through a line that has a member already,
            // which gets no other one (mitcad#7751).
            found.retain(|line| {
                let key = (line.sketch, line.curve);
                let keep = seen.contains(&key) || !taken.contains(&key);
                if !keep {
                    left_out.insert(key);
                }
                keep
            });
        }
        if found.is_empty() && !left_out.is_empty() {
            return Err(refuse(
                "every line of the sketch has a profile already: pick a line without one",
            ));
        }
        if found.is_empty() {
            return Err(refuse(
                "the sketch has no straight lines to place members along",
            ));
        }
        if found.iter().any(|l| l.length() <= MEET) {
            return Err(refuse("a picked sketch line has no length"));
        }
        let left_out = left_out
            .iter()
            .filter(|key| !found.iter().any(|l| (l.sketch, l.curve) == **key))
            .count();
        Ok((found, left_out))
    }

    fn line_input(&self, input: &PlaceInput, lines: &AlongLines, line: &Line) -> PlaceInput {
        PlaceInput {
            lines: None,
            along: Some(AlongEdge {
                occurrence: lines.occurrence.clone(),
                edge: line.edge(),
                face: None,
                align: lines.align,
                inset: None,
                start: None,
                end: None,
                lift: None,
            }),
            ..input.clone()
        }
    }

    fn preview_lines(&self, input: &PlaceInput) -> Result<Vec<Plan>, ModelError> {
        self.member_inputs(input)?
            .iter()
            .map(|member| self.plan_place(member))
            .collect()
    }

    fn member_inputs(&self, input: &PlaceInput) -> Result<Vec<PlaceInput>, ModelError> {
        let lines = input
            .lines
            .as_ref()
            .ok_or_else(|| refuse("no sketch lines"))?;
        check_lines(input)?;
        Ok(self
            .plan_lines(lines)?
            .0
            .iter()
            .map(|line| self.line_input(input, lines, line))
            .collect())
    }

    fn build_place_lines(&mut self, input: &PlaceInput) -> Result<Placed, ModelError> {
        let lines = input
            .lines
            .clone()
            .ok_or_else(|| refuse("no sketch lines"))?;
        check_lines(input)?;
        let (found, _) = self.plan_lines(&lines)?;
        // Every member planned before anything changes: a line one cannot
        // go along refuses the whole command.
        for line in &found {
            self.plan_place(&self.line_input(input, &lines, line))?;
        }
        // The joints with members placed earlier, as the preview shows them
        // (mitcad#7751).
        let plan = if lines.existing {
            Some(self.line_plan(input)?)
        } else {
            None
        };
        // Back to before the command when a member or a joint of the frame
        // fails (mitcad#6778).
        self.taken_back_if_failed(|doc| doc.place_lines(input, &lines, &found, plan.as_ref()))
    }

    fn place_lines(
        &mut self,
        input: &PlaceInput,
        lines: &AlongLines,
        found: &[Line],
        plan: Option<&LinePlan>,
    ) -> Result<Placed, ModelError> {
        let depth = self.undo_depth();
        // The frame's own component (mitcad#5579, `line_frame.rs`): the
        // members are placed in it.
        let frame_name = self.free_lines_frame_name();
        let (frame_component, frame_occurrence) = self.make_lines_frame_component(&frame_name)?;
        let mut placed: Option<Placed> = None;
        let mut members: Vec<(ComponentUid, Line)> = Vec::new();
        let mut label = String::new();
        for line in found {
            let member = self.line_input(input, lines, line);
            let along = member.along.clone().expect("along a line");
            let made = self.build_place_along_in(&member, &along, Some(frame_occurrence))?;
            if label.is_empty() {
                label = self.undo_label().unwrap_or("Place").to_owned();
            }
            if let Some(c) = made.component {
                members.push((c, line.clone()));
            }
            match &mut placed {
                None => placed = Some(made),
                Some(p) => {
                    p.features.extend(made.features);
                    p.warnings.extend(made.warnings);
                }
            }
        }
        let mut placed = placed.ok_or_else(|| refuse("no member was placed"))?;
        let count = members.len();
        let label = format!("{label} along sketch lines: {count}");
        // The joints' conditions, kept with them (mitcad#2200).
        let joints = match plan {
            Some(plan) => plan.joints.clone(),
            None => {
                let lines_placed: Vec<Line> = members.iter().map(|(_, l)| l.clone()).collect();
                line_joints(&lines_placed, input.flip, lines.corners.unwrap_or_default())
            }
        };
        if !joints.is_empty() {
            let mut components: Vec<ComponentUid> = members.iter().map(|(c, _)| *c).collect();
            // The members placed earlier come after the new ones in the
            // joints (mitcad#7751); they stay in the frames they are in.
            if let Some(plan) = plan {
                components.extend(plan.existing.iter().map(|m| m.component));
            }
            let left = self.treat_line_joints(&joints, &components, &label)?;
            placed.warnings.extend(left);
        }
        if let Some(plan) = plan {
            placed
                .warnings
                .extend(plan.notes.iter().map(|n| n.message.clone()));
            placed.notices.extend(plan.notes.iter().cloned());
            placed.existing = plan.existing.iter().map(|m| m.component).collect();
        }
        // One frame (mitcad#5579): recorded on its members, its features
        // one folded timeline group.
        let components: Vec<ComponentUid> = members.iter().map(|(c, _)| *c).collect();
        let def = LinesFrameDef {
            // What was joined is kept with the joints, not with the frame.
            lines: AlongLines {
                existing: false,
                ..lines.clone()
            },
            name: frame_name.clone(),
            count,
            component: Some(frame_component),
        };
        let group = self.record_lines_frame(&def, &components, &placed.features, &label)?;
        let group = match group {
            Ok(name) => Some(name),
            Err(why) => {
                placed.warnings.push(why);
                None
            }
        };
        self.merge_undo(depth, &label);
        placed.members = components;
        placed.place = "lines";
        placed.frame = Some(LinesFrame {
            name: frame_name,
            lead: placed.members[0],
            component: frame_component,
            occurrence: frame_occurrence,
            group,
        });
        Ok(placed)
    }
}

/// The document's public BUILD methods of members along sketch lines.
pub trait LinesBuild<K: Kernel> {
    /// Each member's `build_place` input along the lines `input.lines`
    /// picks (a member along an edge whose edge is the line), in order;
    /// for the preview, whose members' corners are square.
    fn line_inputs(&self, input: &PlaceInput) -> Result<Vec<PlaceInput>, ModelError>;

    /// What a placing along the lines `input.lines` picks makes: each
    /// member with its plan and its ends as its joints make them once
    /// placed (mitcad#5893), the joints, and with `existing` the members
    /// placed earlier that it joins (mitcad#7751). The preview shows it and
    /// the placing with `existing` makes its joints. Refused in words as the
    /// placing refuses a member with no length left at its joints.
    fn line_plan(&self, input: &PlaceInput) -> Result<LinePlan, ModelError>;
}

/// What a placing along sketch lines makes ([`LinesBuild::line_plan`]).
#[derive(Debug, Clone)]
pub struct LinePlan {
    /// The new members, in the lines' order.
    pub members: Vec<LineMember>,
    /// The joints and the conditions `corners` gives them (mitcad#2200):
    /// their `members` by index, the new ones first, then `existing`.
    pub joints: Vec<LineJoint>,
    /// The members placed earlier in those joints (mitcad#7751).
    pub existing: Vec<ExistingMember>,
    /// Why members placed earlier that meet the new ones are not joined, in
    /// words: each reason once, the occurrences of the members it is about
    /// its places (mitcad#7888).
    pub notes: Vec<Notice>,
    /// How many lines of a whole sketch or a chain were left out: each has a
    /// member already.
    pub left_out: usize,
}

/// A member along a sketch line as the preview shows it (mitcad#5893).
#[derive(Debug, Clone)]
pub struct LineMember {
    /// Its `build_place` input along its line.
    pub input: PlaceInput,
    /// Its plan, square at its line's ends.
    pub plan: Plan,
    /// Its ends as its joints make them.
    pub ends: LineMemberEnds,
    /// Its length between its ends so made, mm.
    pub length: f64,
    /// For each alignment, where the point of its section that would then
    /// lie on its line is now, in the host (mitcad#7752): on the section as
    /// the preview shows it, a little in from its end A; the present
    /// alignment's own point is on the line.
    pub align_points: [(Align, V3); 7],
}

/// How far in from its end A a member's `align_points` are (mitcad#7752):
/// past a square corner's miter where the member is long enough, short of
/// its middle, where the preview has its length.
fn align_station(section: &BoundingBox, length: f64) -> f64 {
    let size = (section.max[0] - section.min[0]).max(section.max[1] - section.min[1]);
    (1.5 * size).min(0.4 * length)
}

impl<K: Kernel> LinesBuild<K> for Document<K> {
    fn line_inputs(&self, input: &PlaceInput) -> Result<Vec<PlaceInput>, ModelError> {
        self.member_inputs(input)
    }

    fn line_plan(&self, input: &PlaceInput) -> Result<LinePlan, ModelError> {
        let lines = input
            .lines
            .as_ref()
            .ok_or_else(|| refuse("no sketch lines"))?;
        check_lines(input)?;
        let (found, left_out) = self.plan_lines(lines)?;
        let path = self.path_from_host(&lines.occurrence)?;
        let placement = self.path_transform(&path);
        let mut members = Vec::new();
        let mut planned = Vec::new();
        for line in &found {
            let member = self.line_input(input, lines, line);
            let plan = self.plan_place(&member)?;
            let local = line_frame(&mut self.resolver(), &line.edge()).map_err(refuse)?;
            let host = LineFrame {
                start: placement.apply_point(local.start),
                end: placement.apply_point(local.end),
                x: placement.apply_vector(local.x),
                n: placement.apply_vector(local.n),
                z: placement.apply_vector(local.z),
            };
            let bounds = plan.bounds.ok_or_else(|| {
                refuse(format!(
                    "{} has no shape: its section is unknown",
                    plan.designation
                ))
            })?;
            planned.push(PlannedMember {
                edge: line.edge(),
                reversed: input.flip,
                host,
                world: plan.placement,
                bounds,
            });
            let turn = match &member.along {
                Some(along) => line_turn(&member, along, self)?.unwrap_or_default(),
                None => Default::default(),
            };
            members.push((member, plan, line.length(), host, bounds, turn));
        }
        let corners = lines.corners.unwrap_or_default();
        // The members placed earlier that these join (mitcad#7751).
        let mut notes = Vec::new();
        let mut earlier = Vec::new();
        let joints = if lines.existing && corners != Corners::None {
            let (mut standing, same) = self.joinable_members(&found, &path);
            // From each member's end A to its end B.
            let runs: Vec<Line> = found
                .iter()
                .map(|l| {
                    let mut run = l.clone();
                    if input.flip {
                        std::mem::swap(&mut run.start, &mut run.end);
                    }
                    run
                })
                .collect();
            let stands: Vec<Standing> = members
                .iter()
                .zip(&planned)
                .map(|((_, plan, length, ..), p)| {
                    let a = plan.mounts.get("end_a").map_or([0.0; 3], |t| t.translation);
                    Standing {
                        world: p.world,
                        bounds: p.bounds,
                        ends: [a, [a[0], a[1], a[2] + length]],
                    }
                })
                .collect();
            // An earlier member stays within the lengths its part is made
            // in: the ends that would take it past them are held, and the
            // joints worked out again without them.
            let made = loop {
                let made = joined(&runs, &stands, &standing, corners);
                let mut all = planned.clone();
                all.extend(made.earlier.iter().map(|i| standing[*i].planned.clone()));
                let ends = line_member_ends(self, &all, &made.joints)?;
                let mut held = false;
                for (i, ends) in made.earlier.iter().zip(&ends[members.len()..]) {
                    held |= standing[*i].hold_outside(ends.offsets);
                }
                if !held {
                    break made;
                }
            };
            notes.extend(same);
            notes.extend(
                made.notes
                    .iter()
                    .map(|(why, of)| self.not_joined(why, of.iter().map(|i| &standing[*i]))),
            );
            earlier = standing
                .into_iter()
                .enumerate()
                .filter(|(i, _)| made.earlier.contains(i))
                .map(|(_, m)| m)
                .collect();
            made.joints
        } else {
            line_joints(&found, input.flip, corners)
        };
        let mut components = Vec::new();
        for m in earlier {
            components.push(m.component);
            planned.push(m.planned);
        }
        let mut ends = line_member_ends(self, &planned, &joints)?;
        let of_existing = ends.split_off(members.len());
        let mut existing = Vec::new();
        for (i, (component, ends)) in components.into_iter().zip(of_existing).enumerate() {
            let index = members.len() + i;
            let joined = [false, true].map(|b| {
                joints
                    .iter()
                    .flat_map(|j| &j.ends)
                    .any(|e| e.member == index && e.end_b == b)
            });
            existing.push(self.existing_member(component, ends.offsets, &ends.cuts, joined)?);
        }
        let members = members
            .into_iter()
            .zip(ends)
            .map(
                |((input, plan, length, host, bounds, (angle, align)), ends)| {
                    let left = length - ends.offsets[0] - ends.offsets[1];
                    if left <= 1e-6 {
                        return Err(refuse(format!(
                            "{} would have no length left at its joints: leave an end square",
                            plan.name.as_deref().unwrap_or(&plan.designation)
                        )));
                    }
                    // The member's own axes on its line: run the other way by
                    // Flip, as its edge frame is.
                    let (origin, way) = if input.flip {
                        (host.end, -1.0)
                    } else {
                        (host.start, 1.0)
                    };
                    let along = way * (ends.offsets[0] + align_station(&bounds, left));
                    let now = line_shift(Some(&bounds), angle, align);
                    let align_points = Align::ALL.map(|to| {
                        let then = line_shift(Some(&bounds), angle, to);
                        let across = way * (now[0] - then[0]);
                        let up = now[1] - then[1];
                        let at: V3 = std::array::from_fn(|i| {
                            origin[i] + host.x[i] * across + host.n[i] * up + host.z[i] * along
                        });
                        (to, at)
                    });
                    Ok(LineMember {
                        input,
                        plan,
                        ends,
                        length: left,
                        align_points,
                    })
                },
            )
            .collect::<Result<Vec<_>, ModelError>>()?;
        Ok(LinePlan {
            members,
            joints,
            existing,
            notes,
            left_out,
        })
    }
}

/// Refuses the fields members along sketch lines do not take: the lines
/// give their places and lengths.
pub(crate) fn check_lines(input: &PlaceInput) -> Result<(), ModelError> {
    let refused = [
        ("at", input.at.is_some()),
        ("to", input.to.is_some()),
        ("length", input.length.is_some()),
        ("spacing", input.spacing.is_some()),
        ("mitre", input.mitre.is_some()),
        ("tilt", input.tilt.is_some()),
        ("along", input.along.is_some()),
        ("lie", input.lie.is_some()),
    ];
    match refused.iter().find(|(_, given)| *given) {
        Some((field, _)) => Err(refuse(format!(
            "members along sketch lines take their places and lengths from the lines: leave out `{field}`"
        ))),
        None => Ok(()),
    }
}
