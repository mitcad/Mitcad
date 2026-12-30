// SPDX-License-Identifier: MIT
//! Wing Structure (mitcad#7196; `docs/wings.md`, reference/solid-features.md
//! "Wing Structure"): the ribs and spars of a wing, made to its shape.
//!
//! The source is an earlier Wing of the same component. The structure reads
//! the wing's definition, values and place ([`source`]), not its body, and
//! asks the evaluated wing (`mitcad_wing`) where its surface is. What the
//! structure is on it, without a kernel, is [`fit`]'s; the solids are
//! [`solids`]'.
//!
//! Every body has a number made of what it is, a rib's key or its spar
//! (docs/wings.md, "Body numbers"), so that a material, a name or a later
//! feature stays with its rib when others come and go.
//!
//! What does not fit is a warning with its places; what cannot be made is an
//! error, and the design stays as it was.

/// Edge stock, skins, joints and control surfaces on the evaluated wing.
pub mod assembly;
/// Their definitions, with the lightening openings'.
pub mod built;
/// Their values in the crate's terms.
pub mod built_settings;
/// The structure on the evaluated wing, without a kernel.
pub mod fit;
/// The ids, and what the definition names by them.
pub mod ids;
/// The parts of the definition.
pub mod parts;
/// What the document knows of the structure's bodies.
pub mod record;
/// The values in the crate's terms.
pub mod settings;
mod solids;
/// The wing the structure is made in.
pub mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mitcad_vec3::{cross, norm, sub};
use mitcad_wing::joints::JointPart;
use mitcad_wing::spars::Member;
use mitcad_wing::{Boundary, RibOrigin, Wing};
use serde::{Deserialize, Serialize};

use super::extrude::{check_profiles, profile_references, profile_regions};
use super::mapping::map_params;
use super::path::{self, CurvePath};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    ProfileRef, References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::sweeps::PathCurve;
use assembly::Named;
use built::{
    ControlDef, EdgeSectionDef, EdgeStockDef, HoleShapeDef, JointDef, LighteningDef, SkinPartDef,
    map_controls, map_edges, map_joints, map_lightening, map_skins,
};
use built_settings::outline_of;
use fit::{Fit, STOPPED, Structure};
use parts::{
    RibGroupDef, RibOverrideDef, SkinAllowance, SourceUse, SparDef, SparPathDef, StructureOutput,
    StructureSides, map_overrides, map_ribs, map_skin, map_spars,
};
use record::{PartKind, PartSide, PathRecord, StockForm, StructurePart, WingStructureRecord};
use settings::Settings;
use solids::{Joined, Maker, Tools, mirrored_path};
use source::{Site, Source};

/// How far the line through the points of a spar's own path is from its
/// curve at most, mm: as near as the wing's own sections are to theirs.
/// Openings, checks and the cuts in conforming ribs follow that line.
const PATH_TOLERANCE: f64 = 0.000_5;

/// The part of it that the points taken from the curve use; the rest is for
/// leaving out those of them that are not needed.
const TAKEN: f64 = 0.1;

/// The same for the line of a path that is only shown, mm.
const SHOWN_TOLERANCE: f64 = 0.002;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct WingStructureDef<P = ParamId> {
    /// The Wing.
    pub source: FeatureUid,
    /// The ids of the sections it reaches over; empty: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<String>,
    /// Left out: the halves the wing has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<StructureSides>,
    #[serde(default, skip_serializing_if = "SourceUse::is_reference")]
    pub source_use: SourceUse,
    /// Left out: no skin.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub skin: Option<SkinAllowance<P>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub ribs: Vec<RibGroupDef<P>>,
    /// Single ribs' own values.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<RibOverrideDef<P>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub spars: Vec<SparDef<P>>,
    /// What an opening leaves to the edge at least before it is told; left
    /// out: [`settings::MINIMUM_MATERIAL`].
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub minimum_material: Option<P>,
    #[serde(default, skip_serializing_if = "StructureOutput::is_bodies")]
    pub output: StructureOutput,
    /// Leading and trailing edge stock.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeStockDef<P>>,
    /// Sheeting, D-boxes and hollow shells; `skin` only keeps room.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub skins: Vec<SkinPartDef<P>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub lightening: Vec<LighteningDef<P>>,
    /// Where the wing comes apart.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<JointDef<P>>,
    /// Ailerons and flaps.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<ControlDef<P>>,
}

impl<P> WingStructureDef<P> {
    pub const TYPE: &'static str = "wing_structure";
    pub const BASE_NAME: &'static str = "Wing Structure";

    map_params! {
        WingStructureDef {
            source: copy,
            panels: clone,
            sides: copy,
            source_use: copy,
            skin: with(map_skin),
            ribs: with(map_ribs),
            overrides: with(map_overrides),
            spars: with(map_spars),
            minimum_material: option,
            output: copy,
            edges: with(map_edges),
            skins: with(map_skins),
            lightening: with(map_lightening),
            joints: with(map_joints),
            controls: with(map_controls),
        }
    }

    /// The profiles of sketches that edge stock and openings have.
    pub fn sketch_profiles(&self) -> impl Iterator<Item = &ProfileRef> {
        let sections = self.edges.iter().filter_map(|edge| match &edge.section {
            EdgeSectionDef::Sketch { profile } => Some(profile),
            _ => None,
        });
        let openings = self.lightening.iter().filter_map(|one| match &one.shape {
            HoleShapeDef::Sketch { profile } => Some(profile),
            _ => None,
        });
        sections.chain(openings)
    }

    /// The spars' own paths, with the spar's number.
    pub fn custom_paths(&self) -> impl Iterator<Item = (u32, &CurvePath)> {
        self.spars.iter().filter_map(|spar| match &spar.path {
            SparPathDef::Custom { curves } => Some((ids::spar_number(&spar.id).ok()?, curves)),
            _ => None,
        })
    }

    pub(crate) fn custom_paths_mut(&mut self) -> impl Iterator<Item = &mut CurvePath> {
        self.spars
            .iter_mut()
            .filter_map(|spar| match &mut spar.path {
                SparPathDef::Custom { curves } => Some(curves),
                _ => None,
            })
    }
}

impl FeatureInfo for WingStructureDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.features.insert(self.source);
        for (_, path) in self.custom_paths() {
            path.add_references(&mut references);
        }
        for profile in self.sketch_profiles() {
            profile_references(std::slice::from_ref(profile), &mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Which panels the wing has is asked where the structure itself is
        // added or edited (`DocState::settle_structure`) and evaluated:
        // an edit of the wing that takes one away is not refused.
        source::definition(ctx, self.source)?;
        ids::check(self, &ids::named_panels(self))?;
        for (_, path) in self.custom_paths() {
            path.check(ctx)?;
        }
        for profile in self.sketch_profiles() {
            if profile.link.is_some() {
                return Err(
                    "a section or an opening of a wing structure is drawn in a sketch of the \
                     wing's own component: choose one"
                        .to_owned(),
                );
            }
            check_profiles(ctx, std::slice::from_ref(profile))?;
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let values = self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        // The wing's own panels are `DocState::settle_structure`'s; the
        // paths have no points and the profiles no outline before they are
        // evaluated.
        Settings::new(
            &values,
            &ids::named_panels(&values),
            &mut |_, _| Ok(Vec::new()),
            &mut |_| Ok(Vec::new()),
        )?;
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        true
    }
}

/// A spar's own path as it was evaluated.
struct SparCurve {
    curves: Vec<PathCurve>,
    /// It is on the side against the root's normal.
    against: bool,
    record: PathRecord,
}

impl SparCurve {
    fn new(root: &SketchFrame, path: &CurvePath, curves: Vec<PathCurve>) -> Self {
        let (points, against) = path_points(root, &curves);
        Self {
            curves,
            against,
            record: PathRecord {
                path: path.clone(),
                points,
            },
        }
    }

    /// The path on a side of the root.
    fn on(&self, root: &SketchFrame, against: bool) -> Result<Vec<PathCurve>, String> {
        if against == self.against {
            Ok(self.curves.clone())
        } else {
            mirrored_path(root, &self.curves)
        }
    }
}

/// The points along a spar's own path in the wing's coordinates, and whether
/// it is on the side against the root's normal.
pub(crate) fn path_points(root: &SketchFrame, curves: &[PathCurve]) -> (Vec<[f64; 3]>, bool) {
    let along = Site {
        root: *root,
        against: false,
    };
    let mut points: Vec<[f64; 3]> = Vec::new();
    for piece in curves {
        let line: Vec<[f64; 3]> = path::line_within(&piece.curve, TAKEN * PATH_TOLERANCE)
            .into_iter()
            .map(|at| along.inside(at))
            .collect();
        // A piece starts where the one before ends.
        let skipped = usize::from(!points.is_empty());
        let kept = thinned(&line, (1.0 - TAKEN) * PATH_TOLERANCE);
        points.extend(kept.into_iter().skip(skipped));
    }
    let against = points.iter().map(|at| at[2]).sum::<f64>() < 0.0;
    if against {
        for at in &mut points {
            at[2] = -at[2];
        }
    }
    (points, against)
}

/// The line a member's axis is shown with, in the wing's coordinates: of
/// one on a path of its own without the points that only its openings need.
pub fn shown_axis(member: &Member) -> Vec<[f64; 3]> {
    let line: Vec<[f64; 3]> = member
        .runs
        .first()
        .map(|run| run.from)
        .into_iter()
        .chain(member.runs.iter().map(|run| run.to))
        .collect();
    if member.swept {
        thinned(&line, SHOWN_TOLERANCE)
    } else {
        line
    }
}

/// The points of `line` that keep it within `tolerance`, its ends among
/// them.
fn thinned(line: &[[f64; 3]], tolerance: f64) -> Vec<[f64; 3]> {
    let Some(first) = line.first() else {
        return Vec::new();
    };
    let mut out = vec![*first];
    let mut start = 0;
    while start + 1 < line.len() {
        let mut end = start + 1;
        while end + 1 < line.len() && follows(&line[start..=end + 1], tolerance) {
            end += 1;
        }
        out.push(line[end]);
        start = end;
    }
    out
}

/// Whether a straight line from the first to the last of the points passes
/// all of them within `tolerance`.
fn follows(points: &[[f64; 3]], tolerance: f64) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return true;
    };
    let chord = sub(*last, *first);
    let length = norm(chord);
    points.iter().all(|at| {
        let from = sub(*at, *first);
        let off = if length > tolerance {
            norm(cross(from, chord)) / length
        } else {
            norm(from)
        };
        off <= tolerance
    })
}

/// The bodies made, before they are changes of the document.
struct Made<S> {
    part: StructurePart,
    shape: S,
}

impl<K: Kernel> Evaluate<K> for WingStructureDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let source = source::read(ctx, self.source, self.sides)?;
        let values = self.map_params(&mut |_, id| ctx.param(*id))?;
        let mut paths = BTreeMap::new();
        for (spar, path) in self.custom_paths() {
            let curves = path.resolve(ctx)?;
            paths.insert(spar, SparCurve::new(&source.frame, path, curves));
        }
        let settings = Settings::new(
            &values,
            &source.panels,
            &mut |spar, _| {
                paths
                    .get(&spar)
                    .map(|path| path.record.points.clone())
                    .ok_or_else(|| "a spar's own path is not there".to_owned())
            },
            &mut |profile| {
                let (_, regions) = profile_regions(ctx, std::slice::from_ref(profile))?;
                outline_of(&regions)
            },
        )?;
        let wing = fit::evaluated(&source.spec)?;
        let kernel = ctx.kernel;
        let halves: Vec<_> = source.sides.iter().map(|side| side.half).collect();
        let structure = fit::structure(&wing, &source.spec, self, &settings, &halves, &|| {
            kernel.stop_requested()
        })?;
        self.tell(ctx, &source, &structure);
        let mut made = Vec::new();
        for (side, half) in source.sides.iter().zip(&structure.halves) {
            let maker = Maker {
                kernel,
                feature: ctx.uid,
                site: Site {
                    root: source.frame,
                    against: side.against,
                },
            };
            let shapes = self.half(&maker, &wing, half, (&settings, &paths), &mut made)?;
            self.others(&maker, &wing, half, (&settings, &shapes), &mut made)?;
        }
        if made.is_empty() {
            return Err(
                "the wing structure has no parts: add a rib, a spar, a skin or edge stock, or \
                 leave fewer ribs out"
                    .to_owned(),
            );
        }
        if self.output == StructureOutput::Joined {
            let maker = Maker {
                kernel,
                feature: ctx.uid,
                site: Site {
                    root: source.frame,
                    against: false,
                },
            };
            made = joined(&maker, made)?;
        }
        let mut output = FeatureOutput::default();
        let mut parts = Vec::with_capacity(made.len());
        for one in made {
            output
                .changes
                .push(BodyChange::Set(one.part.body, one.shape));
            parts.push(one.part);
        }
        output.extras.wing_structure = Some(Arc::new(WingStructureRecord {
            source: self.source,
            source_use: self.source_use,
            output: self.output,
            parts,
            paths: paths.into_values().map(|path| path.record).collect(),
        }));
        Ok(output)
    }
}

impl WingStructureDef {
    /// What does not fit, as warnings with their places.
    fn tell<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        source: &Source,
        structure: &Structure,
    ) {
        let first = source.sides.first().map(|side| (side, &structure.findings));
        let halves = source
            .sides
            .iter()
            .zip(structure.halves.iter().map(|half| &half.findings));
        for (side, findings) in halves.chain(first) {
            let site = Site {
                root: source.frame,
                against: side.against,
            };
            for finding in findings {
                let places = finding
                    .points
                    .iter()
                    .map(|at| NoticePlace::point(site.point(*at)))
                    .collect();
                ctx.warn_at(finding.message.clone(), places);
            }
        }
    }

    /// The solids of one half: its ribs from the root, then its spars. What
    /// the other parts need of them is given back.
    fn half<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        wing: &Wing,
        half: &Fit,
        (settings, paths): (&Settings, &BTreeMap<u32, SparCurve>),
        made: &mut Vec<Made<K::Shape>>,
    ) -> Result<Tools<K::Shape>, String> {
        let tools = maker.tools(half)?;
        for rib in &half.ribs {
            stopped(maker)?;
            let boundary = matches!(
                rib.place.key.origin,
                RibOrigin::Boundary(Boundary::Root | Boundary::Tip)
            );
            made.push(Made {
                shape: maker
                    .rib_with_seats(wing, rib, (half, settings, &tools))
                    .map_err(|e| format!("{}: {e}", rib.name))?,
                part: StructurePart {
                    body: BodyUid::new(maker.feature, rib.place.body),
                    kind: PartKind::Rib,
                    key: rib.place.key.to_string(),
                    name: rib.name.clone(),
                    material: rib.material.clone(),
                    thickness: Some(rib.seat.thickness),
                    panel: wing
                        .panels()
                        .get(rib.place.panel)
                        .filter(|_| !boundary)
                        .map(|panel| panel.number),
                    mirrored: half.half.mirrored,
                    side: maker.site.side(rib.seat.shared),
                    section: half.section(rib.seat.at[2]),
                    stock: Some(rib.stock.clone()),
                },
            });
        }
        for spar in &half.spars {
            stopped(maker)?;
            let member = &spar.member;
            let path = paths
                .get(&member.spar)
                .filter(|_| member.swept)
                .map(|path| path.on(&maker.site.root, maker.site.against))
                .transpose()?;
            let [from, to] = member.span();
            made.push(Made {
                shape: maker
                    .member(member, spar.body, path.as_deref())
                    .and_then(|shape| maker.spar_with_recesses(shape, member, &tools))
                    .map_err(|e| format!("{}: {e}", spar.name))?,
                part: StructurePart {
                    body: BodyUid::new(maker.feature, spar.body),
                    kind: PartKind::Spar,
                    key: spar.key(half.half.mirrored),
                    name: spar.name.clone(),
                    material: spar.material.clone(),
                    thickness: None,
                    panel: (member.panel != 0).then_some(member.panel),
                    mirrored: half.half.mirrored,
                    side: maker.site.side(false),
                    section: half.section(0.5 * (from + to)),
                    stock: Some(spar.stock.clone()),
                },
            });
        }
        Ok(tools)
    }

    /// The solids of one half that are neither ribs nor spars.
    fn others<K: Kernel>(
        &self,
        maker: &Maker<'_, K>,
        wing: &Wing,
        half: &Fit,
        (settings, tools): (&Settings, &Tools<K::Shape>),
        made: &mut Vec<Made<K::Shape>>,
    ) -> Result<(), String> {
        let with = (half, settings, tools);
        let part = |kind: PartKind, named: &Named, panel: Option<u32>, middle: f64| StructurePart {
            body: BodyUid::new(maker.feature, named.body),
            kind,
            key: named.key.clone(),
            name: named.name.clone(),
            material: named.material.clone(),
            thickness: named
                .stock
                .thickness
                .filter(|_| named.stock.form == StockForm::Sheet),
            panel,
            mirrored: half.half.mirrored,
            side: maker.site.side(false),
            section: half.section(middle),
            stock: Some(named.stock.clone()),
        };
        for one in &half.parts.edges {
            stopped(maker)?;
            let piece = &one.piece;
            let section = settings.built.sections.get(&piece.edge).map(Vec::as_slice);
            let shape = maker
                .edge(wing, one, section, with)
                .map_err(|e| format!("{}: {e}", one.named.name))?;
            let middle = 0.5 * (piece.from + piece.to);
            made.extend(shape.map(|shape| Made {
                part: part(PartKind::Edge, &one.named, Some(piece.panel), middle),
                shape,
            }));
        }
        for one in &half.parts.skins {
            stopped(maker)?;
            let piece = &one.piece;
            let shape = maker
                .skin(one, with)
                .map_err(|e| format!("{}: {e}", one.named.name))?;
            let middle = 0.5 * (piece.from + piece.to);
            made.extend(shape.map(|shape| Made {
                part: part(PartKind::Skin, &one.named, Some(piece.panel), middle),
                shape,
            }));
        }
        for one in &half.parts.joint_bodies {
            stopped(maker)?;
            let mut part = part(PartKind::Joint, &one.named, None, one.member.span()[0]);
            let joint = half.parts.joints.iter().find(|j| j.number == one.joint);
            let through = matches!(one.part, JointPart::Joiner | JointPart::Pin(_));
            part.side = maker
                .site
                .side(through && joint.is_some_and(|joint| joint.shared));
            made.push(Made {
                shape: maker
                    .member(&one.member, one.named.body, None)
                    .map_err(|e| format!("{}: {e}", one.named.name))?,
                part,
            });
        }
        for one in &half.parts.controls {
            stopped(maker)?;
            let control = &one.control;
            let middle = 0.5 * (control.span[0] + control.span[1]);
            made.push(Made {
                shape: maker
                    .control(one)
                    .map_err(|e| format!("{}: {e}", one.named.name))?,
                part: part(PartKind::Control, &one.named, Some(control.panel), middle),
            });
            for (hinge, names) in control.hinges.iter().zip(&one.hinges) {
                let shapes = maker
                    .hinge(one, hinge, [0, 1, 2].map(|i: usize| names[i].body))
                    .map_err(|e| format!("{}: {e}", names[0].name))?;
                for (shape, named) in shapes.into_iter().zip(names) {
                    made.push(Made {
                        part: part(PartKind::Hinge, named, Some(control.panel), hinge.at[2]),
                        shape,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Gives up when nobody wants the result any more.
fn stopped<K: Kernel>(maker: &Maker<'_, K>) -> Result<(), String> {
    if maker.kernel.stop_requested() {
        Err(STOPPED.to_owned())
    } else {
        Ok(())
    }
}

/// What several joined parts are called.
const JOINED_NAME: &str = "Ribs and Spars";

/// The parts made one where they touch, each piece the wing comes apart into
/// by itself. What moves or comes off stays a body of its own.
fn joined<K: Kernel>(
    maker: &Maker<'_, K>,
    made: Vec<Made<K::Shape>>,
) -> Result<Vec<Made<K::Shape>>, String> {
    let mut apart = Vec::new();
    let mut sections: BTreeMap<u32, Vec<Made<K::Shape>>> = BTreeMap::new();
    for one in made {
        if one.part.kind.apart() {
            apart.push(one);
        } else {
            sections.entry(one.part.section).or_default().push(one);
        }
    }
    let several = sections.len() > 1;
    let mut out = Vec::new();
    for (i, (_, section)) in sections.into_iter().enumerate() {
        let mut solids = joined_section(maker, section, i == 0)?;
        if several {
            for one in &mut solids {
                one.part.name = format!("{} (section {})", one.part.name, i + 1);
            }
        }
        out.extend(solids);
    }
    out.extend(apart);
    Ok(out)
}

/// `first`: its first solid is the structure's one body.
fn joined_section<K: Kernel>(
    maker: &Maker<'_, K>,
    made: Vec<Made<K::Shape>>,
    first: bool,
) -> Result<Vec<Made<K::Shape>>, String> {
    let (parts, shapes): (Vec<StructurePart>, Vec<K::Shape>) =
        made.into_iter().map(|one| (one.part, one.shape)).unzip();
    let solids = maker.joined(&shapes, first)?;
    let several = solids.iter().filter(|solid| solid.parts.len() > 1).count() > 1;
    let mut count = 0;
    solids
        .into_iter()
        .map(|solid| {
            let Joined {
                body,
                parts: of,
                shape,
            } = solid;
            let own: Vec<&StructurePart> = parts
                .iter()
                .filter(|part| of.contains(&part.body.index))
                .collect();
            let first = own
                .first()
                .ok_or("the joined wing structure does not tell its parts apart")?;
            let name = if own.len() == 1 {
                first.name.clone()
            } else {
                count += 1;
                if several {
                    format!("{JOINED_NAME} {count}")
                } else {
                    JOINED_NAME.to_owned()
                }
            };
            // One material for one body: the parts', when it is one.
            let materials: BTreeSet<Option<&str>> =
                own.iter().map(|part| part.material.as_deref()).collect();
            Ok(Made {
                part: StructurePart {
                    body: BodyUid::new(maker.feature, body),
                    kind: PartKind::Joined,
                    key: first.key.clone(),
                    name,
                    material: first.material.clone().filter(|_| materials.len() == 1),
                    thickness: first.thickness.filter(|_| own.len() == 1),
                    panel: first.panel.filter(|_| own.len() == 1),
                    mirrored: own.iter().all(|part| part.mirrored),
                    side: if own.iter().all(|part| part.side == first.side) {
                        first.side
                    } else {
                        PartSide::Both
                    },
                    section: first.section,
                    stock: first.stock.clone().filter(|_| own.len() == 1),
                },
                shape,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
    use mitcad_wing::envelope::flat_outline;
    use mitcad_wing::layout::{Plane, Seat};
    use mitcad_wing::openings::openings;
    use mitcad_wing::spars::{Allowances, members};
    use mitcad_wing::{
        Along, ChordLaw, Cutout, CutoutKind, Orientation, PanelSpec, RibMode, RibShape, SparEnd,
        SparPath, SparSection, SparSpec, Station, TipSpec, VerticalReference, WingSpec,
    };

    use super::*;
    use crate::kernel::Curve3;

    /// An arc in the plane of x and z about `[center, 0, 300]`, half of
    /// `angle` to both sides of x.
    fn arc(center: f64, radius: f64, angle: f64) -> PathCurve {
        PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Conic {
                center: [center, 0.0, 300.0],
                normal: [0.0, -1.0, 0.0],
                x_axis: [1.0, 0.0, 0.0],
                major: radius,
                minor: radius,
                start: -0.5 * angle,
                end: 0.5 * angle,
                closed: false,
            },
        }
    }

    /// A quarter circle of radius 50 needs arcs of at most
    /// 2·acos(1 − 0.0005/50) = 0.008944 rad, 176 of them. The points are on
    /// it, and midway between two the line is nearest to the middle.
    #[test]
    fn a_path_keeps_the_points_it_needs() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let (points, against) = path_points(&SketchFrame::XY, &[arc(0.0, 50.0, quarter)]);
        assert!(!against);
        assert!((177..=220).contains(&points.len()), "{}", points.len());
        let from_middle = |x: f64, z: f64| x.hypot(z - 300.0);
        for w in points.windows(2) {
            assert!((from_middle(w[1][0], w[1][2]) - 50.0).abs() < 1e-9);
            let middle = [0, 2].map(|k: usize| 0.5 * (w[0][k] + w[1][k]));
            let sag = 50.0 - from_middle(middle[0], middle[1]);
            assert!(sag <= 0.0005 + 1e-9, "{sag}");
        }
        let end = 50.0 * std::f64::consts::FRAC_1_SQRT_2;
        for (point, z) in [
            (points[0], 300.0 - end),
            (points[points.len() - 1], 300.0 + end),
        ] {
            assert!((point[0] - end).abs() < 1e-9 && (point[2] - z).abs() < 1e-9);
        }
    }

    /// A spline of one span is as long as a spar: its line is as near.
    #[test]
    fn a_spline_of_one_span_gets_as_many_points_as_it_needs() {
        let poles = [
            [0.0, 0.0, 0.0],
            [60.0, 0.0, 300.0],
            [-20.0, 10.0, 700.0],
            [40.0, 0.0, 1000.0],
        ];
        let spline = PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::BSpline {
                degree: 3,
                poles: poles.to_vec(),
                weights: Vec::new(),
                knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            },
        };
        let (points, _) = path_points(&SketchFrame::XY, &[spline]);
        // The line bends by no more than one of 1000 mm with 1 / 1000 mm.
        assert!((50..=600).contains(&points.len()), "{}", points.len());
        let mut piece = 0;
        for i in 0..=5000 {
            let t = f64::from(i) / 5000.0;
            let u = 1.0 - t;
            let parts = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let on: [f64; 3] =
                std::array::from_fn(|k| (0..4).map(|j| parts[j] * poles[j][k]).sum());
            // Both go on along z.
            while piece + 2 < points.len() && points[piece + 1][2] < on[2] {
                piece += 1;
            }
            let chord = sub(points[piece + 1], points[piece]);
            let off = norm(cross(sub(on, points[piece]), chord)) / norm(chord);
            assert!(off <= 0.0005 + 1e-9, "{off} at {t}");
        }
    }

    #[test]
    fn a_straight_path_is_its_two_ends() {
        let line: Vec<[f64; 3]> = (0..=10).map(|i| [f64::from(i), 0.0, 0.0]).collect();
        assert_eq!(thinned(&line, PATH_TOLERANCE), [line[0], line[10]]);
    }

    fn station() -> Station {
        Station {
            name: "Station".to_owned(),
            chord: 300.0,
            incidence: 0.0,
            pivot_ratio: 0.25,
            profile: AirfoilProfile::from_designation("0012").unwrap(),
            trailing_edge: TrailingEdge::Standard,
        }
    }

    /// 0012 on 300 mm all along 600 mm.
    fn wing() -> Wing {
        Wing::new(&WingSpec {
            root: station(),
            panels: vec![PanelSpec {
                number: 1,
                name: "Panel".to_owned(),
                span: 600.0,
                sweep: 0.0,
                sweep_reference_ratio: 0.25,
                dihedral: 0.0,
                chord_law: ChordLaw::Linear,
                outer: station(),
            }],
            tip: TipSpec::Flat,
        })
        .unwrap()
    }

    /// A rod of 6 mm along an arc of 1000 mm, 0.15 mm round it: every place
    /// of the opening is 3.15 mm from the arc itself, all through a rib of
    /// 2 mm. What the line through the path's points may take of it is
    /// 0.0005 mm. A rib square to the rod's direction nowhere, and one that
    /// leans by 30° more.
    #[test]
    fn the_openings_clear_the_curve_itself() {
        const CLEAR: f64 = 3.15;
        let wing = wing();
        let (points, _) = path_points(
            &SketchFrame::XY,
            &[arc(-970.0, 1000.0, 2.0 * 0.2f64.asin())],
        );
        let end = |at: f64| SparEnd {
            panel: 1,
            at: Along::Ratio(at),
            chord: Along::Ratio(0.35),
        };
        let cutout = Cutout {
            kind: CutoutKind::Hole,
            clearance: 0.15,
        };
        let spar = SparSpec {
            number: 1,
            section: SparSection::Rod { diameter: 6.0 },
            start: end(0.0),
            end: end(1.0),
            reference: VerticalReference::Chord,
            offset: 0.0,
            rotation: 0.0,
            path: SparPath::Custom(points),
            cutout,
        };
        let members = members(&wing, &[], &spar, Allowances::default()).unwrap();
        // What is shown needs no more points than its own tolerance.
        let shown = shown_axis(&members[0]).len();
        assert!(2 * shown <= members[0].runs.len() + 20, "{shown}");
        let shape = RibShape {
            thickness: 2.0,
            mode: RibMode::Flat,
            orientation: Orientation::Root,
            chord_start_ratio: 0.0,
            chord_end_ratio: 1.0,
            leading_edge_setback: 0.0,
            trailing_edge_setback: 0.0,
            upper_allowance: 0.0,
            lower_allowance: 0.0,
            clearance: 0.0,
        };
        for (z, lean, more) in [
            (160.0, 0.0, 0.001),
            (300.0, 0.0, 0.001),
            (160.0, 30.0, 0.012),
        ] {
            let (sin, cos) = f64::to_radians(lean).sin_cos();
            let seat = Seat {
                plane: Plane {
                    origin: [0.0, 0.0, z],
                    x_axis: [cos, 0.0, sin],
                    y_axis: [0.0, 1.0, 0.0],
                },
                normal: [-sin, 0.0, cos],
                at: [0.0, 0.0, z],
                thickness: shape.thickness,
                shared: false,
            };
            let outline = flat_outline(&wing, &seat, &shape).unwrap();
            let found = openings(&seat, &outline, shape.mode, &members, &|_| cutout).unwrap();
            assert_eq!(found.len(), 1);
            for p in fit::drawn(&found[0].outline) {
                let nearest = (-20..=20)
                    .map(|i| {
                        let deep = f64::from(i) / 20.0;
                        let [x, y, z]: [f64; 3] = std::array::from_fn(|k| {
                            seat.plane.origin[k]
                                + p[0] * seat.plane.x_axis[k]
                                + p[1] * seat.plane.y_axis[k]
                                + deep * seat.normal[k]
                        });
                        ((x + 970.0).hypot(z - 300.0) - 1000.0).hypot(y)
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    (CLEAR - 0.000_51..=CLEAR + more).contains(&nearest),
                    "{nearest} at {z} mm, leaning by {lean}"
                );
            }
        }
    }
}
