// SPDX-License-Identifier: MIT
//! Frames along sketch lines (mitcad#5579; `reference/build.md`, "BUILD:
//! profile assemblies", *A frame along sketch lines*): the members
//! `build_place` with `lines` makes are one frame, named `Frame 1`,
//! `Frame 2`, ...
//!
//! - **One component.** The members are placed in a component of the
//!   frame's own, named after it, in the BUILD host. Its occurrence is
//!   grounded where the host's coordinates are and flexible with free parts
//!   (mitcad#2016): each member's edge frame, bound length and joint stay
//!   the host's features, so that the edge frame still names its sketch
//!   line through its occurrence path from the host and the member follows
//!   the line, and the host's joint places the member in the frame's
//!   component alone (a path through a flexible occurrence moves the part
//!   inside it, `joints.rs`).
//! - **One timeline group.** The frame's features (edge frames, bound
//!   lengths, derived parts and joints) are one timeline group named after
//!   the frame, shown folded at first (`TimelineGroup::folded`).
//! - **One record.** The lead member's record keeps the frame
//!   ([`LinesFrameDef`] as its `framing`); every member's names the lead
//!   (`frame`) and its line (`member`: `line.1`, `line.2`, ...), as a
//!   timber frame's members do (`frames.rs`), so that the cut list groups
//!   them by frame and `build_remove` with `set` takes the frame whole,
//!   its component with it.
//! - **One edit.** `build_edit` with `set` on any member, or on the
//!   frame's component, makes every member in another row (`config`), of
//!   another part (`part`) or with other option values (`parameters`):
//!   each one as a single member's edit does it (`edge.rs`), kept along
//!   its line with its alignment, turn and direction, then the joints'
//!   sections kept anew (`conditions.rs`), all in one undo step. A source
//!   no part uses any more goes with that step. With `corners`
//!   (mitcad#5893) every joint is treated anew in the same step, as the
//!   placing treats it, and the treatment recorded with the frame; without
//!   it the joints stay as they are, mixed ones too. What the treatment
//!   cannot make comes back in words, as the placing's `warnings` say it
//!   (mitcad#5983).
//!
//! Members placed along sketch lines before (flat in the host, no frame
//! record) keep working as they were: each is edited and removed alone.

use serde::{Deserialize, Serialize};

use crate::BuildRole;
use crate::conditions::Corners;
use crate::lines::AlongLines;
use crate::place::{EditInput, refuse};
use crate::prelude::*;
use mitcad_model::assembly::Flex;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};

/// The start of a member's place in a frame along sketch lines: `line.1`
/// is the member along the first line.
pub const LINE_MEMBER: &str = "line";

/// What the lead member's record keeps of a frame along sketch lines (its
/// `framing`). It has no `frame`: that is a timber frame's definition
/// (`frames.rs`), so that neither is read as the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinesFrameDef {
    /// The sketch lines picked, as `build_place` took them.
    pub lines: AlongLines,
    pub name: String,
    /// How many members it was made with.
    pub count: usize,
    /// The frame's own component in the BUILD host; None when it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<ComponentUid>,
}

/// A frame along sketch lines `build_place` made (mitcad#5579).
#[derive(Debug, Clone, PartialEq)]
pub struct LinesFrame {
    pub name: String,
    /// Its first member, whose record keeps the frame.
    pub lead: ComponentUid,
    /// Its own component and that component's occurrence in the host.
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
    /// The timeline group of its features; None when they could not be
    /// grouped (said in the warnings).
    pub group: Option<String>,
}

/// The document's public BUILD methods of frames along sketch lines.
pub trait LineFrameBuild<K: Kernel> {
    /// The frame along sketch lines a component is a member of, or whose
    /// own component it is: its lead and what the lead keeps of it.
    fn lines_frame(&self, component: ComponentUid) -> Option<(ComponentUid, LinesFrameDef)>;

    /// The members of the frame along sketch lines `lead` leads, in the
    /// order of their lines.
    fn lines_frame_members(&self, lead: ComponentUid) -> Vec<ComponentUid>;

    /// How every joint of the frame `lead` leads is treated now
    /// (mitcad#5893): `mitre`, `butt` or `none` when each joint is as
    /// `corners` makes it (the treatment recorded with the frame tried
    /// first), `custom` when they are mixed or changed one by one; None
    /// for no such frame.
    fn lines_frame_corners(&self, lead: ComponentUid) -> Option<&'static str>;
}

impl<K: Kernel> LineFrameBuild<K> for Document<K> {
    fn lines_frame(&self, component: ComponentUid) -> Option<(ComponentUid, LinesFrameDef)> {
        let lead = self.frame_lead(component)?;
        let framing = self
            .assembly()
            .component(lead)?
            .build
            .as_ref()?
            .framing
            .clone()?;
        let def: LinesFrameDef = serde_json::from_value(framing).ok()?;
        Some((lead, def))
    }

    fn lines_frame_members(&self, lead: ComponentUid) -> Vec<ComponentUid> {
        let mut members: Vec<(usize, ComponentUid)> = self
            .assembly()
            .components
            .iter()
            .filter_map(|c| {
                let record = c.build.as_ref()?;
                if record.frame != Some(lead) {
                    return None;
                }
                let place = record
                    .member
                    .as_deref()
                    .and_then(|m| m.strip_prefix(LINE_MEMBER))
                    .and_then(|m| m.strip_prefix('.'))
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                Some((place, c.uid))
            })
            .collect();
        members.sort();
        members.into_iter().map(|(_, c)| c).collect()
    }

    fn lines_frame_corners(&self, lead: ComponentUid) -> Option<&'static str> {
        let (lead, def) = self.lines_frame(lead)?;
        let members = self.lines_frame_members(lead);
        let first = def.lines.corners.unwrap_or_default();
        Some(
            match crate::conditions::ConditionsCrateOps::line_corners_now(self, &members, first) {
                Some(Corners::Mitre) => "mitre",
                Some(Corners::Butt) => "butt",
                Some(Corners::None) => "none",
                None => "custom",
            },
        )
    }
}

/// A frame's `build_edit`: what changed, and the warnings of the joints
/// its `corners` treated anew, in words (mitcad#5983).
pub(crate) type FrameEdited = (Vec<String>, Vec<String>);

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub(crate) trait LineFrameCrateOps<K: Kernel> {
    /// The next free frame name, `Frame <n>`: no component, timeline group
    /// or frame has it.
    fn free_lines_frame_name(&self) -> String;

    /// Makes the frame's own component, named after it, in the BUILD host:
    /// its occurrence grounded at the host's origin and flexible with free
    /// parts. One undo step, which the caller merges into its own.
    fn make_lines_frame_component(
        &mut self,
        name: &str,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError>;

    /// Records the frame on its members (the first the lead) and groups
    /// `features` (the run from the first of them in the timeline to the
    /// last) as one folded timeline group named after it. Returns the
    /// group's name, or why the features were not grouped (a warning: the
    /// frame stays as it is made).
    fn record_lines_frame(
        &mut self,
        def: &LinesFrameDef,
        members: &[ComponentUid],
        features: &[FeatureUid],
        label: &str,
    ) -> Result<Result<String, String>, ModelError>;

    /// `build_edit` of a frame along sketch lines as one: with `set` on a
    /// member, or on the frame's own component. None for another edit
    /// (a single member's, or a part in no such frame without `set`).
    /// What changed, and the warnings of the joints `corners` treated
    /// anew, in words, as the placing gives them (mitcad#5983).
    fn edit_lines_frame(
        &mut self,
        component: ComponentUid,
        input: &EditInput,
    ) -> Result<Option<FrameEdited>, ModelError>;
}

impl<K: Kernel> LineFrameCrateOps<K> for Document<K> {
    fn free_lines_frame_name(&self) -> String {
        let a = self.assembly();
        // The names frames already have (a timber frame's too).
        let framed: Vec<String> = a
            .components
            .iter()
            .filter_map(|c| {
                let framing = c.build.as_ref()?.framing.as_ref()?;
                framing
                    .get("name")
                    .or_else(|| framing.get("frame").and_then(|f| f.get("name")))
                    .and_then(|n| n.as_str())
                    .map(str::to_owned)
            })
            .collect();
        (1..)
            .map(|n| format!("Frame {n}"))
            .find(|name| {
                !a.components.iter().any(|c| &c.name == name)
                    && !self.timeline_groups().iter().any(|g| &g.name == name)
                    && !framed.contains(name)
            })
            .expect("a free name")
    }

    fn make_lines_frame_component(
        &mut self,
        name: &str,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        let host = self.build_host();
        self.state().editable(host)?;
        let label = format!("Place {name}");
        self.apply(|state| {
            let named = state.free_component_name(name);
            let c = state.assembly.create(Some(&named), None);
            let o = state.assembly.place(c, host, Transform::IDENTITY);
            if let Some(occurrence) = state.assembly.occurrence_mut(o) {
                // Where the host's coordinates are, so that the members'
                // placements are the host's; its free parts (the members)
                // placed by the host's joints alone.
                occurrence.grounded = true;
                occurrence.flexible = Some(Flex::new());
            }
            Ok((label, (c, o)))
        })
    }

    fn record_lines_frame(
        &mut self,
        def: &LinesFrameDef,
        members: &[ComponentUid],
        features: &[FeatureUid],
        label: &str,
    ) -> Result<Result<String, String>, ModelError> {
        let Some(&lead) = members.first() else {
            return Err(refuse("no member was placed"));
        };
        let value = serde_json::to_value(def).map_err(|e| refuse(e.to_string()))?;
        let members = members.to_vec();
        self.apply(|state| {
            for (i, c) in members.iter().enumerate() {
                if let Some(record) = state
                    .assembly
                    .component_mut(*c)
                    .and_then(|c| c.build.as_mut())
                {
                    record.frame = Some(lead);
                    record.member = Some(format!("{LINE_MEMBER}.{}", i + 1));
                    record.framing = (*c == lead).then(|| value.clone());
                }
            }
            Ok((label.to_owned(), ()))
        })?;
        // The run of the frame's features in the timeline.
        let order: Vec<FeatureUid> = self.features().map(|e| e.uid).collect();
        let at: Vec<usize> = features
            .iter()
            .filter_map(|f| order.iter().position(|o| o == f))
            .collect();
        let (Some(&first), Some(&last)) = (at.iter().min(), at.iter().max()) else {
            return Ok(Err("the frame has no features to group".to_owned()));
        };
        let run = order[first..=last].to_vec();
        Ok(self
            .group_features_folded(&run, Some(&def.name), true)
            .map_err(|e| format!("the frame's features were not grouped in the timeline: {e}")))
    }

    fn edit_lines_frame(
        &mut self,
        component: ComponentUid,
        input: &EditInput,
    ) -> Result<Option<FrameEdited>, ModelError> {
        let own_component = self.part_info(component).is_none();
        let Some((lead, def)) = self.lines_frame(component) else {
            if input.set {
                return Err(refuse(format!(
                    "{} is in no frame along sketch lines: `set` edits the members of such a frame together",
                    self.assembly().name(component)
                )));
            }
            if input.corners.is_some() {
                return Err(refuse(format!(
                    "{} is in no frame along sketch lines: `corners` treats every joint of such a frame; \
                     change one joint with `joint`",
                    self.assembly().name(component)
                )));
            }
            return Ok(None);
        };
        if !input.set && !own_component {
            if input.corners.is_some() {
                return Err(refuse(format!(
                    "`corners` treats every joint of {}: give `set`, or change one joint with `joint`",
                    def.name
                )));
            }
            return Ok(None);
        }
        let other = [
            ("at", input.at.is_some()),
            ("rotate", input.rotate.is_some()),
            ("flip", input.flip.is_some()),
            ("length", input.length.is_some()),
            ("ends", input.ends.is_some()),
            ("tilt", input.tilt.is_some()),
            ("machining", input.machining.is_some()),
            ("spacing", input.spacing.is_some()),
            ("grade", input.grade.is_some()),
            ("cuts", input.cuts.is_some()),
            ("to", input.to.is_some()),
            ("lie", input.lie.is_some()),
            ("frame", input.frame.is_some()),
            ("along", input.along.is_some()),
            ("shared_mitre", input.shared_mitre.is_some()),
            ("limits", input.limits.is_some()),
            ("joint", input.joint.is_some()),
            ("grain", input.grain.is_some()),
            ("edge_banding", input.edge_banding.is_some()),
            ("slot", input.slot.is_some()),
        ];
        if let Some((field, _)) = other.iter().find(|(_, given)| *given) {
            return Err(refuse(format!(
                "the members of {} are edited together in their part and size: edit `{field}` on one member",
                def.name
            )));
        }
        let swap = input.part.is_some() || input.config.is_some() || !input.parameters.is_empty();
        if !swap && input.corners.is_none() {
            return Err(refuse(format!(
                "name the part (`part`), the size (`config`) or the corners (`corners`) of the members of {}",
                def.name
            )));
        }
        // The other part checked before anything changes: a profile cut
        // to length, in the row named.
        if let Some(part) = &input.part {
            let mut part = part.clone();
            if input.config.is_some() {
                part.config = input.config.clone();
            }
            let source = self.source_use(&part)?;
            if source.meta.role != BuildRole::Profile || source.meta.length.is_none() {
                return Err(refuse(format!(
                    "{} is no profile cut to length: the members of {} are",
                    source.def.label(),
                    def.name
                )));
            }
        }
        let members = self.lines_frame_members(lead);
        let label = format!("Edit {}", def.name);
        let depth = self.undo_depth();
        // Back to before the command.
        let back = |doc: &mut Document<K>| {
            if doc.undo_depth() > depth {
                doc.merge_undo(depth, &label);
                let _ = doc.undo();
            }
        };
        for member in members.iter().filter(|_| swap) {
            let one = EditInput {
                component: member.to_string(),
                config: input.config.clone(),
                part: input.part.clone(),
                parameters: input.parameters.clone(),
                ..EditInput::default()
            };
            match crate::edge::AlongEditCrateOps::edit_along(self, *member, &one) {
                Ok(Some(_)) => {}
                Ok(None) => {
                    let name = self.assembly().name(*member);
                    back(self);
                    return Err(refuse(format!(
                        "{name} is no longer along its sketch line: edit it on its own"
                    )));
                }
                Err(e) => {
                    back(self);
                    return Err(e);
                }
            }
        }
        // The joints keep the members' sections anew (mitcad#2200,
        // mitcad#2234), each member's once all of them changed.
        for member in members.iter().filter(|_| swap) {
            if let Err(e) =
                crate::conditions::ConditionsCrateOps::refresh_joints(self, *member, false)
            {
                back(self);
                return Err(e);
            }
        }
        // Every joint treated anew (mitcad#5893), in the same undo step,
        // at the members' sizes after the swap: as the placing treats
        // them, the joints kept now left square first; the treatment
        // recorded with the frame. What it cannot make (a miter of members
        // that do not meet in a corner, three ends whose stopping members
        // would still overlap) said as the placing says it (mitcad#5983).
        let mut warnings = Vec::new();
        if let Some(corners) = input.corners {
            let treated = crate::conditions::ConditionsCrateOps::set_line_corners(
                self, &members, corners, &label,
            )
            .and_then(|said| {
                warnings = said;
                let mut kept = def.clone();
                kept.lines.corners = Some(corners);
                let value = serde_json::to_value(&kept).map_err(|e| refuse(e.to_string()))?;
                self.apply(|state| {
                    if let Some(record) = state
                        .assembly
                        .component_mut(lead)
                        .and_then(|c| c.build.as_mut())
                    {
                        record.framing = Some(value);
                    }
                    Ok((label.clone(), ()))
                })
            });
            if let Err(e) = treated {
                back(self);
                return Err(e);
            }
        }
        if self.undo_depth() > depth {
            self.merge_undo(depth, &label);
        }
        let mut changed = vec!["frame".to_owned()];
        if input.part.is_some() {
            changed.push("part".to_owned());
        }
        if input.config.is_some() {
            changed.push("config".to_owned());
        }
        if !input.parameters.is_empty() {
            changed.push("parameters".to_owned());
        }
        if input.corners.is_some() {
            changed.push("corners".to_owned());
        }
        Ok(Some((changed, warnings)))
    }
}
