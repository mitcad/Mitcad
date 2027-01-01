// SPDX-License-Identifier: MIT
//! All the welds of a frame at once (mitcad#7286; `reference/build.md`,
//! "All welds of a frame"): `build_weld_frame` makes a Weld feature
//! (`features/weld.rs`) where two of a frame's components meet: members,
//! base plates, end plates, splice plates, gussets and end caps. A corner
//! takes a fillet, flush ends a groove, the size worked out from the thinner
//! wall or given; all of them get the same bead, process and
//! length.
//!
//! A bolted joint gets none between its two sides, and a pair welded
//! already is left alone; what cannot be welded is listed with the reason
//! and the others are made. The features are one folded group of the
//! timeline and one undo step, each an ordinary Weld that follows its
//! parts.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use serde::Deserialize;

use crate::BuildRole;
use crate::conditions::{Box3, box_placed, overlap};
use crate::junctions::{Junction, JunctionSide};
use crate::place::{add_feature, refuse};
use crate::prelude::*;
use mitcad_model::expr::Unit;
use mitcad_model::features::frame_plate::{FramePlateNow, PlateKind};
use mitcad_model::features::weld::between::{NoWeld, WeldFound};
use mitcad_model::features::{
    FeatureDef, OccurrencePath, ValueInput, WeldBead, WeldDef, WeldSides, WeldType,
};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::kernel::Kernel;
use mitcad_model::links::OccurrenceLink;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};

/// How near (mm) the boxes of two components come for the two to be looked
/// at.
const NEAR_BOX: f64 = 0.05;

/// `build_weld_frame`'s fields.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameWeldInput {
    /// Members of the frame (uids or names); a frame's own component is its
    /// members.
    pub members: Vec<String>,
    /// The whole frame they are in: the members of a frame along sketch
    /// lines, else all that are joined to them end to side.
    #[serde(default)]
    pub frame: bool,
    /// The welds' size; from the thinner wall of each joint when left out.
    #[serde(default)]
    pub size: Option<ValueInput>,
    #[serde(default)]
    pub bead: WeldBead,
    #[serde(default)]
    pub process: Option<String>,
    /// An intermittent weld's each weld's length and pitch.
    #[serde(default)]
    pub length: Option<ValueInput>,
    #[serde(default)]
    pub pitch: Option<ValueInput>,
}

/// A weld a frame gets.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameWeld {
    /// The components it joins: the one whose edges are welded first.
    pub components: [ComponentUid; 2],
    /// The weld, its lines in the design's coordinates.
    pub weld: WeldFound,
}

/// Two components that meet and get no weld: why, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct NoFrameWeld {
    pub components: [ComponentUid; 2],
    pub reason: String,
}

/// What welding a frame does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameWeldPlan {
    /// The frame's members, plates and caps.
    pub components: Vec<ComponentUid>,
    pub welds: Vec<FrameWeld>,
    /// The pairs welded already and those bolted, left alone.
    pub welded: usize,
    pub bolted: usize,
    pub left_out: Vec<NoFrameWeld>,
    pub warnings: Vec<String>,
}

/// What `build_weld_frame` made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameWeldsMade {
    pub welds: Vec<(FeatureUid, FrameWeld)>,
    /// The timeline group of the welds.
    pub group: Option<String>,
    pub welded: usize,
    pub bolted: usize,
    pub left_out: Vec<NoFrameWeld>,
    pub warnings: Vec<String>,
}

/// The document's methods of a frame's welds, as an extension trait
/// (mitcad#777).
pub trait FrameWeldsBuild<K: Kernel> {
    /// The welds `build_weld_frame` would make.
    fn plan_frame_welds(&self, input: &FrameWeldInput) -> Result<FrameWeldPlan, ModelError>;

    /// Welds a frame (`build_weld_frame`), one undo step.
    fn build_weld_frame(&mut self, input: &FrameWeldInput) -> Result<FrameWeldsMade, ModelError>;

    /// Where a frame's plates meet the members they are welded to, as joints
    /// of the kind `plate` (of `only` when given); a bolted plate's joint
    /// with what it is bolted to is none. `build_junctions` has profiles
    /// alone, which connectors join.
    fn plate_joints(&self, only: Option<&[ComponentUid]>) -> Vec<Junction>;
}

/// A component of the frame as the welds see it.
struct Piece {
    component: ComponentUid,
    body: BodyUid,
    path: OccurrencePath,
    world: Transform,
    shell: Box3,
}

/// The planning's own methods of the document.
trait FrameWeldsCrateOps<K: Kernel> {
    fn weld_piece(&self, component: ComponentUid) -> Option<Piece>;
    fn weld_members(&self, input: &FrameWeldInput) -> Result<Vec<ComponentUid>, ModelError>;
}

fn is_member(role: BuildRole, cut_to_length: bool) -> bool {
    role == BuildRole::Profile && cut_to_length
}

/// The pairs of parts a bolted plate holds together.
fn bolted_pairs(
    plates: &[FramePlateNow],
    lead: &dyn Fn(ComponentUid) -> ComponentUid,
) -> BTreeSet<(ComponentUid, ComponentUid)> {
    let mut out = BTreeSet::new();
    let mut add = |a: ComponentUid, b: ComponentUid| {
        out.insert((a.min(b), a.max(b)));
    };
    for plate in plates.iter().filter(|p| p.def.holes > 0) {
        let Some(other) = plate.other else {
            continue;
        };
        match plate.def.kind {
            PlateKind::End => {
                // On the other member's side; two end plates face each
                // other.
                if plate.def.other_end.is_none() {
                    add(plate.component, other);
                }
                add(plate.member, other);
                for second in plates {
                    if second.component != plate.component
                        && lead(second.component) == lead(plate.component)
                    {
                        add(plate.component, second.component);
                    }
                }
            }
            PlateKind::Splice => {
                add(plate.component, plate.member);
                add(plate.component, other);
                add(plate.member, other);
            }
            PlateKind::Base | PlateKind::Gusset => {}
        }
    }
    out
}

impl<K: Kernel> FrameWeldsCrateOps<K> for Document<K> {
    fn weld_piece(&self, component: ComponentUid) -> Option<Piece> {
        // The record's: a plate's and a cap's own feature is no library
        // part, which is all that `PartInfo::part` gives.
        let info = self.part_info(component)?;
        let body = BodyUid::new(info.record.part?, 0);
        let bounds = self.kernel().bounding_box(self.body_shape(body)?).ok()??;
        let mut path =
            mitcad_model::internal::links::first_path(self.assembly(), self.build_host(), None)
                .ok()?;
        path.extend(self.placed_in_host(component)?);
        let world = self.path_transform(&path);
        let mut near = bounds;
        for i in 0..3 {
            near.min[i] -= NEAR_BOX;
            near.max[i] += NEAR_BOX;
        }
        Some(Piece {
            component,
            body,
            path: OccurrencePath(path),
            world,
            shell: box_placed(&near, &world),
        })
    }

    /// The members meant, in the order the frame's were made.
    fn weld_members(&self, input: &FrameWeldInput) -> Result<Vec<ComponentUid>, ModelError> {
        let all: Vec<ComponentUid> = self
            .build_parts_info()
            .into_iter()
            .filter(|i| is_member(i.meta.role, i.is_cut_to_length()))
            .map(|i| i.component)
            .collect();
        let mut picked: BTreeSet<ComponentUid> = BTreeSet::new();
        let mut frames: BTreeSet<ComponentUid> = BTreeSet::new();
        for text in &input.members {
            let c = self.component_by_ref(text)?;
            // A plate or a cap picked: its member.
            let c = self
                .frame_plates()
                .iter()
                .find(|p| p.component == c)
                .map(|p| p.member)
                .or_else(|| {
                    self.end_caps()
                        .iter()
                        .find(|p| p.component == c)
                        .map(|p| p.member)
                })
                .unwrap_or(c);
            if all.contains(&c) {
                picked.insert(c);
                if input.frame
                    && let Some(lead) = self.frame_lead(c)
                {
                    frames.insert(lead);
                }
            } else if let Some(lead) = self.frame_lead(c) {
                frames.insert(lead);
            } else {
                return Err(refuse(format!(
                    "{} is no frame and no member of one",
                    self.assembly().name(c)
                )));
            }
        }
        for lead in frames {
            picked.extend(
                self.frame_members(lead)
                    .into_iter()
                    .filter(|c| all.contains(c)),
            );
        }
        if input.frame {
            // All that hang together with them: what touches a member of
            // the frame is one too.
            let pieces: Vec<Piece> = all.iter().filter_map(|c| self.weld_piece(*c)).collect();
            // And what a plate joins to it: a bolted end plate stands
            // between its member and the other.
            let joined: Vec<[ComponentUid; 2]> = self
                .frame_plates()
                .iter()
                .filter_map(|p| Some([p.member, p.other?]))
                .collect();
            let mut todo: Vec<ComponentUid> = picked.iter().copied().collect();
            while let Some(c) = todo.pop() {
                for [a, b] in &joined {
                    let other = if *a == c {
                        *b
                    } else if *b == c {
                        *a
                    } else {
                        continue;
                    };
                    if all.contains(&other) && picked.insert(other) {
                        todo.push(other);
                    }
                }
                let Some(at) = pieces.iter().find(|p| p.component == c) else {
                    continue;
                };
                for p in &pieces {
                    if !picked.contains(&p.component) && overlap(&at.shell, &p.shell) {
                        picked.insert(p.component);
                        todo.push(p.component);
                    }
                }
            }
        }
        Ok(all.into_iter().filter(|c| picked.contains(c)).collect())
    }
}

impl<K: Kernel> FrameWeldsBuild<K> for Document<K> {
    fn plate_joints(&self, only: Option<&[ComponentUid]>) -> Vec<Junction> {
        let plates = self.frame_plates();
        let bolted = bolted_pairs(&plates, &|c| self.frame_plate_lead(c));
        let active = self.host_placement();
        let side = |component: ComponentUid, at: &str| -> Option<JunctionSide> {
            let occurrence = self.placed_in_host(component)?;
            Some(JunctionSide {
                component,
                frame: active.after(&self.path_transform(&occurrence)),
                occurrence,
                at: at.to_owned(),
            })
        };
        let mut out = Vec::new();
        for plate in &plates {
            let lead = self.frame_plate_lead(plate.component);
            // The second of two end plates that face each other.
            let second = plates
                .iter()
                .filter(|p| {
                    p.component > plate.component && self.frame_plate_lead(p.component) == lead
                })
                .map(|p| (p.component, "plate"));
            let met = std::iter::once(plate.member)
                .chain(plate.other)
                .map(|m| (m, "member"))
                .chain(second);
            for (other, at) in met {
                let pair = (plate.component.min(other), plate.component.max(other));
                if bolted.contains(&pair)
                    || only.is_some_and(|only| {
                        !only.contains(&plate.component) && !only.contains(&other)
                    })
                {
                    continue;
                }
                let (Some(p), Some(q)) = (self.weld_piece(plate.component), self.weld_piece(other))
                else {
                    continue;
                };
                if !overlap(&p.shell, &q.shell) {
                    continue;
                }
                let (Some(p), Some(q)) = (side(plate.component, "plate"), side(other, at)) else {
                    continue;
                };
                // The member's end stands on a base or an end plate; a splice
                // plate and a gusset stand on the members.
                let on_end = matches!(plate.def.kind, PlateKind::Base | PlateKind::End)
                    && other == plate.member;
                let (a, b) = if on_end { (q, p) } else { (p, q) };
                out.push(Junction {
                    id: format!("{}:{}|{}:{}", a.component, a.at, b.component, b.at),
                    kind: "plate",
                    a,
                    b,
                    angle: FRAC_PI_2,
                    systems: [None, None],
                    space: [0.0; 3],
                    connectors: Vec::new(),
                    b_axis: [0.0, 0.0, 1.0],
                });
            }
        }
        out
    }

    fn plan_frame_welds(&self, input: &FrameWeldInput) -> Result<FrameWeldPlan, ModelError> {
        if input.members.is_empty() {
            return Err(refuse("pick a frame, or its members"));
        }
        let size = input
            .size
            .as_ref()
            .map(|s| value_in(self, s, Unit::MM))
            .transpose()?;
        if size.is_some_and(|s| s.is_nan() || s <= 0.0) {
            return Err(refuse("the welds' size must be greater than zero"));
        }
        if input.length.is_some() != input.pitch.is_some() {
            return Err(refuse("intermittent welds have both a length and a pitch"));
        }
        let members = self.weld_members(input)?;
        let plates = self.frame_plates();
        let mut components = members.clone();
        components.extend(
            plates
                .iter()
                .filter(|p| {
                    members.contains(&p.member) && p.other.is_none_or(|o| members.contains(&o))
                })
                .map(|p| p.component),
        );
        components.extend(
            self.end_caps()
                .iter()
                .filter(|c| members.contains(&c.member))
                .map(|c| c.component),
        );
        if components.len() < 2 {
            return Err(refuse(
                "a weld joins two components: pick another member, or the whole frame",
            ));
        }
        let pieces: Vec<Piece> = components
            .iter()
            .filter_map(|c| self.weld_piece(*c))
            .collect();
        let bolted = bolted_pairs(&plates, &|c| self.frame_plate_lead(c));
        // The pairs of bodies welded already.
        let welded: BTreeSet<(BodyUid, BodyUid)> = self
            .features()
            .filter_map(|f| match &f.def {
                FeatureDef::Weld(w) => Some((w.body.min(w.other), w.body.max(w.other))),
                _ => None,
            })
            .collect();
        let gaps: BTreeSet<(ComponentUid, ComponentUid)> = self
            .copes()
            .iter()
            .filter(|c| c.gap > 0.01)
            .flat_map(|c| {
                let own = c.component;
                c.to.clone()
                    .into_iter()
                    .map(move |to| (own.min(to), own.max(to)))
            })
            .collect();
        let mut plan = FrameWeldPlan {
            components,
            ..FrameWeldPlan::default()
        };
        for (i, a) in pieces.iter().enumerate() {
            for b in &pieces[i + 1..] {
                let pair = (a.component.min(b.component), a.component.max(b.component));
                // A cope's gap may leave the boxes apart too: it is said.
                if !overlap(&a.shell, &b.shell) && !gaps.contains(&pair) {
                    continue;
                }
                if bolted.contains(&pair) {
                    plan.bolted += 1;
                    continue;
                }
                if welded.contains(&(a.body.min(b.body), a.body.max(b.body))) {
                    plan.welded += 1;
                    continue;
                }
                let components = [a.component, b.component];
                match self.welds_between((a.body, a.world), (b.body, b.world), size) {
                    Ok(found) => {
                        for weld in found {
                            let first = if weld.body == a.body {
                                components
                            } else {
                                [b.component, a.component]
                            };
                            plan.welds.push(FrameWeld {
                                components: first,
                                weld,
                            });
                        }
                    }
                    Err(NoWeld::Apart) if gaps.contains(&pair) => {
                        plan.left_out.push(NoFrameWeld {
                            components,
                            reason: "the cope leaves a gap between them, and a weld needs them \
                                     to touch"
                                .to_owned(),
                        });
                    }
                    Err(NoWeld::Apart) => {}
                    Err(NoWeld::Unsuited(reason)) => {
                        plan.left_out.push(NoFrameWeld { components, reason })
                    }
                }
            }
        }
        // A solid groove cuts both parts, which are components of their own.
        if input.bead == WeldBead::Solid
            && plan.welds.iter().any(|w| w.weld.kind == WeldType::Groove)
        {
            plan.warnings.push(
                "groove welds are drawn as cosmetic welds: a solid one would cut its two \
                 components"
                    .to_owned(),
            );
        }
        Ok(plan)
    }

    fn build_weld_frame(&mut self, input: &FrameWeldInput) -> Result<FrameWeldsMade, ModelError> {
        let plan = self.plan_frame_welds(input)?;
        if plan.welds.is_empty() {
            let why = plan.left_out.first().map(|l| {
                format!(
                    ": {} and {}: {}",
                    self.assembly().name(l.components[0]),
                    self.assembly().name(l.components[1]),
                    l.reason
                )
            });
            return Err(refuse(match (why, plan.welded, plan.bolted) {
                (Some(why), _, _) => format!("no joint can be welded{why}"),
                (None, 0, 0) => "none of the components meet: there is nothing to weld".to_owned(),
                (None, 0, _) => "every joint is bolted: there is nothing to weld".to_owned(),
                _ => "every joint is welded already".to_owned(),
            }));
        }
        let host = self.build_host();
        self.state().editable(host)?;
        let target = OccurrencePath(
            mitcad_model::internal::links::first_path(self.assembly(), host, None)
                .map_err(refuse)?,
        );
        let mut paths: BTreeMap<BodyUid, OccurrencePath> = BTreeMap::new();
        for c in &plan.components {
            if let Some(piece) = self.weld_piece(*c) {
                paths.insert(piece.body, piece.path);
            }
        }
        let name = plan
            .welds
            .first()
            .and_then(|w| self.frame_name_of(w.components[0]))
            .map_or_else(|| "Welds".to_owned(), |n| format!("{n} Welds"));
        let taken = |n: &str| self.state().groups.iter().any(|g| g.name == n);
        let name = if taken(&name) {
            (2..)
                .map(|n| format!("{name} {n}"))
                .find(|n| !taken(n))
                .unwrap_or(name)
        } else {
            name
        };
        let label = "Weld Frame".to_owned();
        let defs: Vec<WeldDef<ValueInput>> = plan
            .welds
            .iter()
            .map(|w| {
                let found = &w.weld;
                let groove = found.kind == WeldType::Groove;
                WeldDef {
                    kind: found.kind,
                    body: found.body,
                    other: found.other,
                    // A fillet finds its edges anew at every change; a
                    // groove would find only the longest.
                    edges: if groove {
                        found.edges.clone()
                    } else {
                        Vec::new()
                    },
                    links: [found.body, found.other]
                        .into_iter()
                        .map(|body| {
                            (
                                body,
                                OccurrenceLink {
                                    source: paths.get(&body).cloned().unwrap_or_default(),
                                    target: target.clone(),
                                    position: None,
                                },
                            )
                        })
                        .collect(),
                    other_link: None,
                    size: input.size.clone().unwrap_or(ValueInput::Number(found.size)),
                    leg2: None,
                    penetration: None,
                    angle: None,
                    bevel1: None,
                    bevel2: None,
                    root_gap: None,
                    root_gap1: None,
                    root_gap2: None,
                    bevel_height: None,
                    gap_height: None,
                    gap_depth: None,
                    fill_gap: true,
                    contour: None,
                    contour_height: None,
                    cap_overlap: None,
                    length: input.length.clone(),
                    pitch: input.pitch.clone(),
                    side: WeldSides::Arrow,
                    process: input.process.clone().filter(|p| !p.trim().is_empty()),
                    bead: if groove {
                        WeldBead::Cosmetic
                    } else {
                        input.bead
                    },
                }
            })
            .collect();
        self.taken_back_if_failed(|doc| {
            let depth = doc.undo_depth();
            let made = doc.apply(|state| {
                let mut made = Vec::new();
                for def in defs {
                    made.push(add_feature(state, FeatureDef::Weld(def), host)?);
                }
                Ok((label.clone(), made))
            })?;
            let mut out = FrameWeldsMade {
                welded: plan.welded,
                bolted: plan.bolted,
                left_out: plan.left_out.clone(),
                warnings: plan.warnings.clone(),
                ..FrameWeldsMade::default()
            };
            // One that fails after all is left out with its reason.
            let mut failed = BTreeSet::new();
            for (uid, weld) in made.into_iter().zip(plan.welds) {
                match doc.status(uid).and_then(|s| s.failure()) {
                    Some(error) => {
                        failed.insert(uid);
                        out.left_out.push(NoFrameWeld {
                            components: weld.components,
                            reason: error.message.clone(),
                        });
                    }
                    None => out.welds.push((uid, weld)),
                }
            }
            if out.welds.is_empty() {
                return Err(refuse(format!(
                    "no joint can be welded: {}",
                    out.left_out.last().map_or("", |l| l.reason.as_str())
                )));
            }
            if !failed.is_empty() {
                doc.apply(|state| {
                    state.remove_features(&failed);
                    Ok((label.clone(), ()))
                })?;
            }
            let run: Vec<FeatureUid> = out.welds.iter().map(|(uid, _)| *uid).collect();
            match doc.group_features_folded(&run, Some(&name), true) {
                Ok(group) => out.group = Some(group),
                Err(e) => out
                    .warnings
                    .push(format!("the welds are not grouped in the timeline: {e}")),
            }
            doc.merge_undo(depth, &label);
            Ok(out)
        })
    }
}
